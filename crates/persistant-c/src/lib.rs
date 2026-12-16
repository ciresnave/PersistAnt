// SPDX-License-Identifier: MIT OR Apache-2.0
//! The C ABI (`include/persistant.h`, `docs/DESIGN-BINDINGS.md`): the registry's key-value,
//! whole-value blob and relational (`rel.rs`) surfaces and nothing else, as blocking calls. It calls the Rust code; refusal and the capability matrix
//! are the registry's own. An error crosses as a status plus a JSON object; a panic is caught.
//!
//! # Safety
//!
//! Every function here trusts its caller as the header says: a non-null pointer is valid for what
//! the function does with it, strings are NUL-terminated, a handle or buffer came from this library
//! and has not been freed. Null where a pointer is required is refused, not dereferenced.

mod rel;

use persistant::blob::{BlobBackend, BlobError, BlobSink, Entry};
use persistant::capability::choose::Durability;
use persistant::capability::provider::{DurabilityShortfall, ProviderNeeds, Unmet};
use persistant::capability::{CapabilityId, Lookup};
use persistant::kv::{KvBackend, KvError};
use persistant::registry::{self, AnyKv, Endpoint, OpenError};
use persistant::relational::ConnectionSecret;
use serde_json::{Value, json};
use std::ffi::{CStr, CString, c_char};
use std::future::Future;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::time::Duration;
use tokio::runtime::Runtime;

/// `persistant_status` in the header; the numbers must match it.
#[repr(C)]
#[derive(Clone, Copy)]
pub enum Status {
    Ok = 0,
    Unknown = 1,
    InvalidArgument = 2,
    Panicked = 3,
    UnknownBackend = 10,
    WrongEndpoint = 11,
    Unmet = 12,
    BoundRequired = 13,
    ServerMismatch = 14,
    OpenFailed = 15,
    Backend = 20,
    Unsupported = 21,
    Corrupt = 22,
    TimedOut = 23,
    Changed = 24,
    UniqueViolation = 30,
    ForeignKeyViolation = 31,
    CheckViolation = 32,
    NotNullViolation = 33,
    Serialization = 34,
    Deadlock = 35,
    Unavailable = 36,
    Database = 37,
    TransactionDone = 38,
}

/// An open key-value store (`persistant_kv`).
pub struct Kv {
    inner: AnyKv,
}

/// An open blob store (`persistant_blob`).
pub struct Blob {
    handle: registry::Handle,
}

/// A streamed write in progress (`persistant_blob_writer`). `None` once it is finished or aborted.
pub struct BlobWriter {
    sink: Option<Box<dyn BlobSink>>,
}

/// `persistant_buf`.
#[repr(C)]
pub struct Buf {
    data: *mut u8,
    len: usize,
}

struct Failure {
    status: Status,
    fields: Value,
}

fn failure(status: Status, kind: &str, message: impl Into<String>, mut fields: Value) -> Failure {
    fields["kind"] = kind.into();
    fields["message"] = message.into().into();
    Failure { status, fields }
}

fn invalid(message: impl Into<String>) -> Failure {
    failure(
        Status::InvalidArgument,
        "invalidArgument",
        message,
        json!({}),
    )
}

fn kv_error(e: KvError) -> Failure {
    let message = e.to_string();
    let (status, kind, fields) = match e {
        KvError::Backend(_) => (Status::Backend, "backend", json!({})),
        KvError::Unsupported(_) => (Status::Unsupported, "unsupported", json!({})),
        KvError::Corrupt(_) => (Status::Corrupt, "corrupt", json!({})),
        KvError::TimedOut(after) => (
            Status::TimedOut,
            "timedOut",
            json!({"after_ms": after.as_millis() as u64}),
        ),
        _ => (Status::Unknown, "unknown", json!({})),
    };
    failure(status, kind, message, fields)
}

fn blob_error(e: BlobError) -> Failure {
    let message = e.to_string();
    let (status, kind) = match e {
        BlobError::Backend(_) | BlobError::Io { .. } => (Status::Backend, "backend"),
        BlobError::Unsupported(_) => (Status::Unsupported, "unsupported"),
        BlobError::Changed(_) => (Status::Changed, "changed"),
        _ => (Status::Unknown, "unknown"),
    };
    failure(status, kind, message, json!({}))
}

fn unmet(u: &Unmet) -> Value {
    u.providers
        .iter()
        .map(|p| {
            let missing: Vec<Value> = p
                .missing
                .iter()
                .map(|(id, l)| {
                    let state = if matches!(l, Lookup::Off(_)) {
                        "off"
                    } else {
                        "unverified"
                    };
                    json!({"id": id.as_str(), "state": state})
                })
                .collect();
            let durability = p.durability.map(|d| match d {
                DurabilityShortfall::Below(class) => class.as_str(),
                DurabilityShortfall::Unknown => "unknown",
            });
            json!({"provider": p.provider, "missing": missing, "durability": durability})
        })
        .collect()
}

fn open_error(e: OpenError) -> Failure {
    let message = e.to_string();
    let (status, kind, fields) = match e {
        OpenError::UnknownBackend { id, known } => (
            Status::UnknownBackend,
            "unknownBackend",
            json!({"id": id, "known": known}),
        ),
        OpenError::WrongEndpoint { id, got, .. } => (
            Status::WrongEndpoint,
            "wrongEndpoint",
            json!({"id": id, "got": got}),
        ),
        OpenError::Unmet(u) => (Status::Unmet, "unmet", json!({"providers": unmet(&u)})),
        OpenError::BoundRequired { id } => {
            (Status::BoundRequired, "boundRequired", json!({"id": id}))
        }
        OpenError::ServerMismatch { id, found } => (
            Status::ServerMismatch,
            "serverMismatch",
            json!({"id": id, "found": found}),
        ),
        OpenError::Open(_) => (Status::OpenFailed, "open", json!({})),
        // The other variants belong to options this binding does not offer.
        _ => (Status::Unknown, "unknown", json!({})),
    };
    failure(status, kind, message, fields)
}

/// Runs the body of one exported function: catches a panic, and writes the error out.
unsafe fn guard(error: *mut *mut c_char, body: impl FnOnce() -> Result<(), Failure>) -> Status {
    if !error.is_null() {
        unsafe { *error = std::ptr::null_mut() };
    }
    let result = catch_unwind(AssertUnwindSafe(body)).unwrap_or_else(|_| {
        Err(failure(
            Status::Panicked,
            "panicked",
            "the call panicked",
            json!({}),
        ))
    });
    match result {
        Ok(()) => Status::Ok,
        Err(f) => {
            if !error.is_null() {
                // JSON text escapes NUL, so this cannot fail.
                let text = CString::new(f.fields.to_string()).unwrap_or_default();
                unsafe { *error = text.into_raw() };
            }
            f.status
        }
    }
}

fn block<T>(work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    static RUNTIME: OnceLock<std::io::Result<Runtime>> = OnceLock::new();
    let runtime = RUNTIME.get_or_init(Runtime::new).as_ref().map_err(|e| {
        failure(
            Status::OpenFailed,
            "open",
            format!("no async runtime: {e}"),
            json!({}),
        )
    })?;
    runtime.block_on(work)
}

unsafe fn text<'a>(p: *const c_char, name: &str) -> Result<&'a str, Failure> {
    if p.is_null() {
        return Err(invalid(format!("{name} is NULL")));
    }
    unsafe { CStr::from_ptr(p) }
        .to_str()
        .map_err(|_| invalid(format!("{name} is not UTF-8")))
}

unsafe fn handle<'a>(kv: *const Kv) -> Result<&'a Kv, Failure> {
    unsafe { kv.as_ref() }.ok_or_else(|| invalid("kv is NULL"))
}

/// A value passed in as pointer and length, copied.
unsafe fn bytes(value: *const u8, len: usize) -> Result<Vec<u8>, Failure> {
    if len == 0 {
        Ok(Vec::new())
    } else if value.is_null() {
        Err(invalid("value is NULL and len is not 0"))
    } else {
        Ok(unsafe { std::slice::from_raw_parts(value, len) }.to_vec())
    }
}

/// `v` as a buffer the caller frees with `persistant_buf_free`.
fn buf(v: Vec<u8>) -> Buf {
    let len = v.len();
    let data = Box::into_raw(v.into_boxed_slice()).cast::<u8>();
    Buf { data, len }
}

/// The `options` JSON of `persistant_kv_open` and `persistant_blob_open`.
fn parse_options(options: &str) -> Result<(String, Endpoint, ProviderNeeds), Failure> {
    let value: Value =
        serde_json::from_str(options).map_err(|e| invalid(format!("options is not JSON: {e}")))?;
    let object = value
        .as_object()
        .ok_or_else(|| invalid("options is not a JSON object"))?;
    const KNOWN: [&str; 6] = ["backend", "needs", "durability", "path", "url", "url_env"];
    // A misspelt member must not be silently dropped.
    if let Some(k) = object.keys().find(|k| !KNOWN.contains(&k.as_str())) {
        return Err(invalid(format!("unknown option `{k}`")));
    }
    let string = |name: &str| match object.get(name) {
        None => Ok(None),
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(invalid(format!("`{name}` is not a string"))),
    };
    let backend = string("backend")?.ok_or_else(|| invalid("`backend` is required"))?;
    let needs = object
        .get("needs")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("`needs` is required: an array of capability ids"))?
        .iter()
        .map(|v| {
            let s = v
                .as_str()
                .ok_or_else(|| invalid("a need is not a string"))?;
            CapabilityId::new(s.to_string()).map_err(|e| invalid(format!("capability id: {e}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let durability = match string("durability")?.as_deref() {
        Some("volatile") => Durability::Volatile,
        Some("process") => Durability::Process,
        Some("machine") => Durability::Machine,
        _ => {
            return Err(invalid(
                "`durability` is required: `volatile`, `process` or `machine`",
            ));
        }
    };
    let endpoint = match (string("path")?, string("url")?, string("url_env")?) {
        (None, None, None) => Endpoint::None,
        (Some(p), None, None) => Endpoint::path(p),
        (None, Some(u), None) => Endpoint::Secret(ConnectionSecret::literal(u)),
        (None, None, Some(name)) => Endpoint::url_env(name),
        _ => return Err(invalid("give one of `path`, `url` and `url_env`")),
    };
    Ok((backend, endpoint, ProviderNeeds::new(needs, durability)))
}

/// The version of this C ABI: `PERSISTANT_ABI_VERSION` in the header. A binding in another language (Go, .NET) reads
/// it before anything else and refuses a library whose number it was not written for. It rises when a function
/// signature, a struct layout or a `persistant_status` value changes in a way an older caller would misread; adding a
/// function or a status value an older caller can treat as `PERSISTANT_UNKNOWN` does not raise it. `tests/header_matches_library.rs`
/// fails when the header and this crate disagree on a signature, a struct field, a status number or this number.
pub const ABI_VERSION: u32 = 1;

/// The ABI version this library was built with (`PERSISTANT_ABI_VERSION`). Cannot fail, allocates nothing.
#[unsafe(no_mangle)]
pub extern "C" fn persistant_abi_version() -> u32 {
    ABI_VERSION
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_kv_open(
    options: *const c_char,
    out: *mut *mut Kv,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("out is NULL"));
            }
            *out = std::ptr::null_mut();
            let (backend, endpoint, needs) = parse_options(text(options, "options")?)?;
            let inner = block(async {
                registry::open_named(&backend, &endpoint, &needs)
                    .await
                    .map(|h| h.into_kv())
                    .map_err(open_error)
            })?;
            *out = Box::into_raw(Box::new(Kv { inner }));
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_kv_get(
    kv: *const Kv,
    key: *const c_char,
    value: *mut Buf,
    found: *mut bool,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if value.is_null() || found.is_null() {
                return Err(invalid("value or found is NULL"));
            }
            value.write(Buf {
                data: std::ptr::null_mut(),
                len: 0,
            });
            *found = false;
            let kv = handle(kv)?;
            let key = text(key, "key")?;
            if let Some(v) = block(async { kv.inner.get(key).await.map_err(kv_error) })? {
                value.write(buf(v));
                *found = true;
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_kv_put(
    kv: *const Kv,
    key: *const c_char,
    value: *const u8,
    len: usize,
    ttl_ms: i64,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let kv = handle(kv)?;
            let key = text(key, "key")?;
            let value = bytes(value, len)?;
            let ttl = u64::try_from(ttl_ms).ok().map(Duration::from_millis);
            block(async { kv.inner.put(key, value, ttl).await.map_err(kv_error) })
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_kv_delete(
    kv: *const Kv,
    key: *const c_char,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let kv = handle(kv)?;
            let key = text(key, "key")?;
            block(async { kv.inner.delete(key).await.map_err(kv_error) })
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_kv_close(kv: *mut Kv) {
    if !kv.is_null() {
        // A panic in a destructor must not cross the boundary.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(kv) })));
    }
}

unsafe fn blob_store<'a>(blob: *const Blob) -> Result<&'a registry::AnyBlob, Failure> {
    unsafe { blob.as_ref() }
        .ok_or_else(|| invalid("blob is NULL"))?
        .handle
        .blob()
        .ok_or_else(|| invalid("`needs` names no `blob.*` capability"))
}

fn entry(e: &Entry) -> Value {
    json!({"key": e.key, "len": e.len, "tag": e.tag})
}

/// JSON text as a string the caller frees with `persistant_string_free`.
fn json_string(value: &Value) -> *mut c_char {
    // JSON text escapes NUL, so this cannot fail.
    CString::new(value.to_string())
        .unwrap_or_default()
        .into_raw()
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_open(
    options: *const c_char,
    out: *mut *mut Blob,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("out is NULL"));
            }
            *out = std::ptr::null_mut();
            let (backend, endpoint, needs) = parse_options(text(options, "options")?)?;
            let handle = block(async {
                registry::open_named(&backend, &endpoint, &needs)
                    .await
                    .map_err(open_error)
            })?;
            if handle.blob().is_none() {
                return Err(invalid("`needs` names no `blob.*` capability"));
            }
            *out = Box::into_raw(Box::new(Blob { handle }));
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_read(
    blob: *const Blob,
    key: *const c_char,
    value: *mut Buf,
    found: *mut bool,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if value.is_null() || found.is_null() {
                return Err(invalid("value or found is NULL"));
            }
            value.write(Buf {
                data: std::ptr::null_mut(),
                len: 0,
            });
            *found = false;
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            if let Some(v) = block(async { store.read(key).await.map_err(blob_error) })? {
                value.write(buf(v));
                *found = true;
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_read_range(
    blob: *const Blob,
    key: *const c_char,
    offset: u64,
    len: u64,
    value: *mut Buf,
    found: *mut bool,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if value.is_null() || found.is_null() {
                return Err(invalid("value or found is NULL"));
            }
            value.write(Buf {
                data: std::ptr::null_mut(),
                len: 0,
            });
            *found = false;
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            if let Some(v) =
                block(async { store.read_range(key, offset, len).await.map_err(blob_error) })?
            {
                value.write(buf(v));
                *found = true;
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_read_range_if(
    blob: *const Blob,
    key: *const c_char,
    offset: u64,
    len: u64,
    tag: *const c_char,
    value: *mut Buf,
    found: *mut bool,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if value.is_null() || found.is_null() {
                return Err(invalid("value or found is NULL"));
            }
            value.write(Buf {
                data: std::ptr::null_mut(),
                len: 0,
            });
            *found = false;
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            let tag = text(tag, "tag")?;
            if let Some(v) = block(async {
                store
                    .read_range_if(key, offset, len, tag)
                    .await
                    .map_err(blob_error)
            })? {
                value.write(buf(v));
                *found = true;
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_write_stream(
    blob: *const Blob,
    key: *const c_char,
    atomic: bool,
    out: *mut *mut BlobWriter,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("out is NULL"));
            }
            *out = std::ptr::null_mut();
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            let sink = block(async {
                if atomic {
                    store.write_stream_atomic(key).await
                } else {
                    store.write_stream(key).await
                }
                .map_err(blob_error)
            })?;
            *out = Box::into_raw(Box::new(BlobWriter { sink: Some(sink) }));
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_writer_write(
    writer: *mut BlobWriter,
    value: *const u8,
    len: usize,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let writer = writer.as_mut().ok_or_else(|| invalid("writer is NULL"))?;
            let chunk: &[u8] = if len == 0 {
                &[]
            } else if value.is_null() {
                return Err(invalid("value is NULL and len is not 0"));
            } else {
                std::slice::from_raw_parts(value, len)
            };
            let sink = writer
                .sink
                .as_mut()
                .ok_or_else(|| invalid("the writer is already finished or aborted"))?;
            block(async { sink.write(chunk).await.map_err(blob_error) })
        })
    }
}

/// Takes the writer's sink and frees the writer: `finish` and `abort` consume the handle.
unsafe fn take_sink(writer: *mut BlobWriter) -> Result<Box<dyn BlobSink>, Failure> {
    if writer.is_null() {
        return Err(invalid("writer is NULL"));
    }
    unsafe { Box::from_raw(writer) }
        .sink
        .ok_or_else(|| invalid("the writer is already finished or aborted"))
}

/// # Safety
/// See the module docs. The writer is freed whatever the result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_writer_finish(
    writer: *mut BlobWriter,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let sink = take_sink(writer)?;
            block(async { sink.finish().await.map_err(blob_error) })
        })
    }
}

/// # Safety
/// See the module docs. The writer is freed whatever the result.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_writer_abort(
    writer: *mut BlobWriter,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let sink = take_sink(writer)?;
            block(async { sink.abort().await.map_err(blob_error) })
        })
    }
}

/// # Safety
/// See the module docs. Frees a writer that was neither finished nor aborted: nothing is published.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_writer_free(writer: *mut BlobWriter) {
    if !writer.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(writer) })));
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_write(
    blob: *const Blob,
    key: *const c_char,
    value: *const u8,
    len: usize,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            let value = bytes(value, len)?;
            block(async { store.write(key, value).await.map_err(blob_error) })
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_delete(
    blob: *const Blob,
    key: *const c_char,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            block(async { store.delete(key).await.map_err(blob_error) })
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_create_exclusive(
    blob: *const Blob,
    key: *const c_char,
    value: *const u8,
    len: usize,
    created: *mut bool,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if created.is_null() {
                return Err(invalid("created is NULL"));
            }
            *created = false;
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            let value = bytes(value, len)?;
            *created =
                block(async { store.create_exclusive(key, value).await.map_err(blob_error) })?;
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_replace_atomic(
    blob: *const Blob,
    key: *const c_char,
    value: *const u8,
    len: usize,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            let value = bytes(value, len)?;
            block(async { store.replace_atomic(key, value).await.map_err(blob_error) })
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_append(
    blob: *const Blob,
    key: *const c_char,
    value: *const u8,
    len: usize,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            let value = bytes(value, len)?;
            block(async { store.append(key, value).await.map_err(blob_error) })
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_stat(
    blob: *const Blob,
    key: *const c_char,
    out: *mut *mut c_char,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("entry is NULL"));
            }
            *out = std::ptr::null_mut();
            let store = blob_store(blob)?;
            let key = text(key, "key")?;
            if let Some(e) = block(async { store.stat(key).await.map_err(blob_error) })? {
                *out = json_string(&entry(&e));
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_list(
    blob: *const Blob,
    prefix: *const c_char,
    after: *const c_char,
    limit: u32,
    out: *mut *mut c_char,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("page is NULL"));
            }
            *out = std::ptr::null_mut();
            let store = blob_store(blob)?;
            let prefix = text(prefix, "prefix")?;
            let after = if after.is_null() {
                None
            } else {
                Some(text(after, "after")?)
            };
            let page = block(async {
                store
                    .list(prefix, after, limit as usize)
                    .await
                    .map_err(blob_error)
            })?;
            let entries: Vec<Value> = page.entries.iter().map(entry).collect();
            *out = json_string(&json!({"entries": entries, "next": page.next}));
            Ok(())
        })
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_blob_close(blob: *mut Blob) {
    if !blob.is_null() {
        // A panic in a destructor must not cross the boundary.
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(blob) })));
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_buf_free(buf: Buf) {
    if !buf.data.is_null() {
        drop(unsafe { Box::from_raw(std::ptr::slice_from_raw_parts_mut(buf.data, buf.len)) });
    }
}

/// # Safety
/// See the module docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_string_free(s: *mut c_char) {
    if !s.is_null() {
        drop(unsafe { CString::from_raw(s) });
    }
}
