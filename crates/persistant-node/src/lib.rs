// SPDX-License-Identifier: MIT OR Apache-2.0
//! The native half of the Node.js binding (`docs/DESIGN-BINDINGS.md`): the registry's key-value,
//! whole-value blob and relational surfaces and nothing else. It calls the Rust code; refusal and the capability matrix are the
//! registry's own. An error crosses as a JSON object with a `kind`, which `index.mjs` turns into a
//! `PersistAntError`; a panic is caught and crosses the same way.

pub mod rel;

use futures_util::FutureExt;
use napi::bindgen_prelude::{BigInt, Buffer};
use napi_derive::napi;
use persistant::blob::{BlobBackend, BlobError, BlobSink, Entry};
use persistant::capability::choose::Durability;
use persistant::capability::provider::{DurabilityShortfall, ProviderNeeds, Unmet};
use persistant::capability::{CapabilityId, Lookup};
use persistant::kv::{KvBackend, KvError};
use persistant::registry::{self, AnyKv, Endpoint, OpenError};
use persistant::relational::ConnectionSecret;
use serde_json::{Value, json};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::time::Duration;

fn fail(error: Value) -> napi::Error {
    napi::Error::from_reason(error.to_string())
}

fn invalid(message: impl Into<String>) -> napi::Error {
    fail(json!({"kind": "invalidArgument", "message": message.into()}))
}

async fn guard<T>(work: impl Future<Output = napi::Result<T>>) -> napi::Result<T> {
    AssertUnwindSafe(work)
        .catch_unwind()
        .await
        .unwrap_or_else(|_| {
            Err(fail(
                json!({"kind": "panicked", "message": "the call panicked"}),
            ))
        })
}

fn kv_error(e: KvError) -> napi::Error {
    let message = e.to_string();
    fail(match e {
        KvError::Backend(_) => json!({"kind": "backend", "message": message}),
        KvError::Unsupported(_) => json!({"kind": "unsupported", "message": message}),
        KvError::Corrupt(_) => json!({"kind": "corrupt", "message": message}),
        KvError::TimedOut(after) => {
            json!({"kind": "timedOut", "message": message, "afterMs": after.as_millis() as u64})
        }
        _ => json!({"kind": "unknown", "message": message}),
    })
}

fn blob_error(e: BlobError) -> napi::Error {
    let message = e.to_string();
    let kind = match e {
        BlobError::Backend(_) | BlobError::Io { .. } => "backend",
        BlobError::Unsupported(_) => "unsupported",
        BlobError::Changed(_) => "changed",
        _ => "unknown",
    };
    fail(json!({"kind": kind, "message": message}))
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

fn open_error(e: OpenError) -> napi::Error {
    let message = e.to_string();
    let (kind, mut fields) = match e {
        OpenError::UnknownBackend { id, known } => {
            ("unknownBackend", json!({"id": id, "known": known}))
        }
        OpenError::WrongEndpoint { id, got, .. } => {
            ("wrongEndpoint", json!({"id": id, "got": got}))
        }
        OpenError::Unmet(u) => ("unmet", json!({"providers": unmet(&u)})),
        OpenError::BoundRequired { id } => ("boundRequired", json!({"id": id})),
        OpenError::ServerMismatch { id, found } => {
            ("serverMismatch", json!({"id": id, "found": found}))
        }
        OpenError::Open(_) => ("open", json!({})),
        // The other variants belong to options this binding does not offer.
        _ => ("unknown", json!({})),
    };
    fields["kind"] = kind.into();
    fields["message"] = message.into();
    fail(fields)
}

/// An open key-value store.
#[napi]
pub struct Kv {
    inner: AnyKv,
}

// Free functions, not `#[napi] impl` methods: napi requires methods to be `pub`, and CodeRipper's
// dead-code rule (MOD-011) narrows `pub` and then cannot build the crate.
#[napi]
pub async fn kv_get(kv: &Kv, key: String) -> napi::Result<Option<Buffer>> {
    guard(async {
        let value = kv.inner.get(&key).await.map_err(kv_error)?;
        Ok(value.map(Buffer::from))
    })
    .await
}

#[napi]
pub async fn kv_put(kv: &Kv, key: String, value: Buffer, ttl_ms: Option<i64>) -> napi::Result<()> {
    let value = value.to_vec();
    guard(async {
        let ttl = ttl_ms
            .map(|ms| u64::try_from(ms).map_err(|_| invalid("ttlMs is negative")))
            .transpose()?
            .map(Duration::from_millis);
        kv.inner.put(&key, value, ttl).await.map_err(kv_error)
    })
    .await
}

#[napi]
pub async fn kv_delete(kv: &Kv, key: String) -> napi::Result<()> {
    guard(async { kv.inner.delete(&key).await.map_err(kv_error) }).await
}

/// `open_named` for the key-value kind. `needs` and `durability` have no default: the caller states
/// them. At most one of `path`, `url` and `url_env` is given.
#[napi]
pub async fn open_kv(
    backend: String,
    needs: Vec<String>,
    durability: String,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> napi::Result<Kv> {
    guard(async move {
        let handle = open(backend, needs, durability, path, url, url_env).await?;
        Ok(Kv {
            inner: handle.into_kv(),
        })
    })
    .await
}

async fn open(
    backend: String,
    needs: Vec<String>,
    durability: String,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> napi::Result<registry::Handle> {
    let ids = needs
        .into_iter()
        .map(|s| CapabilityId::new(s).map_err(|e| invalid(format!("capability id: {e}"))))
        .collect::<napi::Result<Vec<_>>>()?;
    let durability = match durability.as_str() {
        "volatile" => Durability::Volatile,
        "process" => Durability::Process,
        "machine" => Durability::Machine,
        _ => return Err(invalid("durability is `volatile`, `process` or `machine`")),
    };
    let endpoint = match (path, url, url_env) {
        (None, None, None) => Endpoint::None,
        (Some(p), None, None) => Endpoint::path(p),
        (None, Some(u), None) => Endpoint::Secret(ConnectionSecret::literal(u)),
        (None, None, Some(name)) => Endpoint::url_env(name),
        _ => return Err(invalid("give one of `path`, `url` and `urlEnv`")),
    };
    let needs = ProviderNeeds::new(ids, durability);
    registry::open_named(&backend, &endpoint, &needs)
        .await
        .map_err(open_error)
}

/// An open blob store.
#[napi]
pub struct Blob {
    handle: registry::Handle,
}

fn store(blob: &Blob) -> napi::Result<&registry::AnyBlob> {
    blob.handle
        .blob()
        .ok_or_else(|| invalid("`needs` names no `blob.*` capability"))
}

/// `open_named` for the blob kind. As for [`open_kv`], and `needs` must name a `blob.*` id.
#[napi]
pub async fn open_blob(
    backend: String,
    needs: Vec<String>,
    durability: String,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> napi::Result<Blob> {
    guard(async move {
        let blob = Blob {
            handle: open(backend, needs, durability, path, url, url_env).await?,
        };
        store(&blob)?;
        Ok(blob)
    })
    .await
}

#[napi]
pub async fn blob_read(blob: &Blob, key: String) -> napi::Result<Option<Buffer>> {
    guard(async {
        let value = store(blob)?.read(&key).await.map_err(blob_error)?;
        Ok(value.map(Buffer::from))
    })
    .await
}

/// `offset` and `len` are BigInt: a JavaScript number cannot carry every u64.
#[napi]
pub async fn blob_read_range(
    blob: &Blob,
    key: String,
    offset: BigInt,
    len: BigInt,
) -> napi::Result<Option<Buffer>> {
    guard(async {
        let as_u64 = |n: BigInt, what: &str| match n.get_u64() {
            (false, v, true) => Ok(v),
            _ => Err(invalid(format!(
                "{what} must be a non-negative integer below 2^64"
            ))),
        };
        let (offset, len) = (as_u64(offset, "offset")?, as_u64(len, "len")?);
        let value = store(blob)?
            .read_range(&key, offset, len)
            .await
            .map_err(blob_error)?;
        Ok(value.map(Buffer::from))
    })
    .await
}

enum WriterState {
    Open(Box<dyn BlobSink>),
    /// A call is running on the sink; a second one is refused, not queued.
    Busy,
    Done,
}

/// A streamed write in progress. Only `finish` publishes; `abort`, or dropping the writer, leaves the
/// key as it was.
#[napi]
pub struct BlobWriter {
    state: std::sync::Mutex<WriterState>,
}

impl BlobWriter {
    /// Takes the sink out for one call, leaving `Busy`.
    fn take(&self) -> napi::Result<Box<dyn BlobSink>> {
        let mut state = self.state.lock().expect("writer state");
        match std::mem::replace(&mut *state, WriterState::Busy) {
            WriterState::Open(sink) => Ok(sink),
            WriterState::Busy => Err(invalid("another call on this writer is still running")),
            WriterState::Done => {
                *state = WriterState::Done;
                Err(invalid("this writer is already finished or aborted"))
            }
        }
    }

    fn set(&self, next: WriterState) {
        *self.state.lock().expect("writer state") = next;
    }
}

/// Begin a streamed write of `key` (`blob.write_stream`; `atomic` asks for `blob.write_stream.atomic`).
#[napi]
pub async fn blob_write_stream(blob: &Blob, key: String, atomic: bool) -> napi::Result<BlobWriter> {
    guard(async {
        let store = store(blob)?;
        let sink = if atomic {
            store.write_stream_atomic(&key).await
        } else {
            store.write_stream(&key).await
        }
        .map_err(blob_error)?;
        Ok(BlobWriter {
            state: std::sync::Mutex::new(WriterState::Open(sink)),
        })
    })
    .await
}

#[napi]
pub async fn writer_write(writer: &BlobWriter, chunk: Buffer) -> napi::Result<()> {
    let chunk = chunk.to_vec();
    let mut sink = writer.take()?;
    let done = guard(async {
        let r = sink.write(&chunk).await;
        Ok((sink, r))
    })
    .await;
    match done {
        Ok((sink, result)) => {
            writer.set(WriterState::Open(sink));
            result.map_err(blob_error)
        }
        // A panic loses the sink: the writer is finished.
        Err(e) => {
            writer.set(WriterState::Done);
            Err(e)
        }
    }
}

#[napi]
pub async fn writer_finish(writer: &BlobWriter) -> napi::Result<()> {
    let sink = writer.take()?;
    writer.set(WriterState::Done);
    guard(async { sink.finish().await.map_err(blob_error) }).await
}

#[napi]
pub async fn writer_abort(writer: &BlobWriter) -> napi::Result<()> {
    let sink = writer.take()?;
    writer.set(WriterState::Done);
    guard(async { sink.abort().await.map_err(blob_error) }).await
}

/// As `blob_read_range`, only if the stored value still has `tag`; otherwise the kind is `changed`.
#[napi]
pub async fn blob_read_range_if(
    blob: &Blob,
    key: String,
    offset: BigInt,
    len: BigInt,
    tag: String,
) -> napi::Result<Option<Buffer>> {
    guard(async {
        let as_u64 = |n: BigInt, what: &str| match n.get_u64() {
            (false, v, true) => Ok(v),
            _ => Err(invalid(format!(
                "{what} must be a non-negative integer below 2^64"
            ))),
        };
        let (offset, len) = (as_u64(offset, "offset")?, as_u64(len, "len")?);
        let value = store(blob)?
            .read_range_if(&key, offset, len, &tag)
            .await
            .map_err(blob_error)?;
        Ok(value.map(Buffer::from))
    })
    .await
}

#[napi]
pub async fn blob_write(blob: &Blob, key: String, value: Buffer) -> napi::Result<()> {
    let value = value.to_vec();
    guard(async { store(blob)?.write(&key, value).await.map_err(blob_error) }).await
}

#[napi]
pub async fn blob_delete(blob: &Blob, key: String) -> napi::Result<()> {
    guard(async { store(blob)?.delete(&key).await.map_err(blob_error) }).await
}

#[napi]
pub async fn blob_create_exclusive(blob: &Blob, key: String, value: Buffer) -> napi::Result<bool> {
    let value = value.to_vec();
    guard(async {
        store(blob)?
            .create_exclusive(&key, value)
            .await
            .map_err(blob_error)
    })
    .await
}

#[napi]
pub async fn blob_replace_atomic(blob: &Blob, key: String, value: Buffer) -> napi::Result<()> {
    let value = value.to_vec();
    guard(async {
        store(blob)?
            .replace_atomic(&key, value)
            .await
            .map_err(blob_error)
    })
    .await
}

#[napi]
pub async fn blob_append(blob: &Blob, key: String, value: Buffer) -> napi::Result<()> {
    let value = value.to_vec();
    guard(async { store(blob)?.append(&key, value).await.map_err(blob_error) }).await
}

fn entry(e: &Entry) -> Value {
    json!({"key": e.key, "len": e.len, "tag": e.tag})
}

/// The entry as JSON text, or `None` if the key is absent.
#[napi]
pub async fn blob_stat(blob: &Blob, key: String) -> napi::Result<Option<String>> {
    guard(async {
        let found = store(blob)?.stat(&key).await.map_err(blob_error)?;
        Ok(found.map(|e| entry(&e).to_string()))
    })
    .await
}

/// One page as JSON text: `entries`, and `next` (`null` when the listing is complete).
#[napi]
pub async fn blob_list(
    blob: &Blob,
    prefix: String,
    after: Option<String>,
    limit: u32,
) -> napi::Result<String> {
    guard(async {
        let page = store(blob)?
            .list(&prefix, after.as_deref(), limit as usize)
            .await
            .map_err(blob_error)?;
        let entries: Vec<Value> = page.entries.iter().map(entry).collect();
        Ok(json!({"entries": entries, "next": page.next}).to_string())
    })
    .await
}
