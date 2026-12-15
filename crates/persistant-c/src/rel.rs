// SPDX-License-Identifier: MIT OR Apache-2.0
//! The relational kind (`docs/DESIGN-BINDINGS.md` 6): values cross as the kind they have in
//! [`persistant::relational::Value`], and statements are passed on as written.

use crate::{Failure, Status, block, failure, guard, invalid, open_error, parse_options, text};
use persistant::registry;
use persistant::relational::{
    Isolation, RelError, RelationalBackend, RelationalTx, Row, Value as Sql,
};
use serde_json::json;
use std::ffi::{CString, c_char, c_int};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

/// `persistant_value_kind`; the numbers must match the header. A plain integer on the C side of
/// [`Value`], because a number not listed here must be refused and not be undefined behaviour.
const NULL: c_int = 0;
const BOOL: c_int = 1;
const INT: c_int = 2;
const FLOAT: c_int = 3;
const TEXT: c_int = 4;
const BYTES: c_int = 5;

/// `persistant_value`. Only the member its `kind` names is read or set.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    kind: c_int,
    boolean: bool,
    integer: i64,
    number: f64,
    data: *const u8,
    len: usize,
}

impl Value {
    const EMPTY: Value = Value {
        kind: NULL,
        boolean: false,
        integer: 0,
        number: 0.0,
        data: std::ptr::null(),
        len: 0,
    };
}

fn rel_error(e: RelError) -> Failure {
    let message = e.to_string();
    let (status, kind) = match &e {
        RelError::UniqueViolation { .. } => (Status::UniqueViolation, "uniqueViolation"),
        RelError::ForeignKeyViolation { .. } => {
            (Status::ForeignKeyViolation, "foreignKeyViolation")
        }
        RelError::CheckViolation { .. } => (Status::CheckViolation, "checkViolation"),
        RelError::NotNullViolation { .. } => (Status::NotNullViolation, "notNullViolation"),
        RelError::Serialization => (Status::Serialization, "serialization"),
        RelError::Deadlock => (Status::Deadlock, "deadlock"),
        RelError::Unavailable(_) => (Status::Unavailable, "unavailable"),
        RelError::Unsupported(_) => (Status::Unsupported, "unsupported"),
        RelError::Timeout { .. } => (Status::TimedOut, "timedOut"),
        RelError::Database { .. } => (Status::Database, "database"),
        RelError::Backend(_) => (Status::Backend, "backend"),
        _ => (Status::Unknown, "unknown"),
    };
    let mut fields = json!({});
    if let RelError::Timeout { after } = &e {
        fields["after_ms"] = (after.as_millis() as u64).into();
    }
    if let Some(c) = e.constraint() {
        fields["constraint"] = c.into();
    }
    if let Some(s) = e.server_error() {
        fields["server"] = json!({
            "sqlstate": s.sqlstate, "message": s.message, "table": s.table,
            "column": s.column, "detail": s.detail,
        });
    }
    failure(status, kind, message, fields)
}

fn done() -> Failure {
    failure(
        Status::TransactionDone,
        "transactionDone",
        "the transaction has already ended",
        json!({}),
    )
}

/// `count` parameters at `values`, copied.
unsafe fn params(values: *const Value, count: usize) -> Result<Vec<Sql>, Failure> {
    if count == 0 {
        return Ok(Vec::new());
    }
    if values.is_null() {
        return Err(invalid("params is NULL and count is not 0"));
    }
    unsafe { std::slice::from_raw_parts(values, count) }
        .iter()
        .enumerate()
        .map(|(i, v)| {
            let number = i + 1;
            let bytes = || {
                if v.len == 0 {
                    Ok(Vec::new())
                } else if v.data.is_null() {
                    Err(invalid(format!(
                        "parameter {number}: data is NULL and len is not 0"
                    )))
                } else {
                    Ok(unsafe { std::slice::from_raw_parts(v.data, v.len) }.to_vec())
                }
            };
            Ok(match v.kind {
                NULL => Sql::Null,
                BOOL => Sql::Bool(v.boolean),
                INT => Sql::Int(v.integer),
                FLOAT => Sql::Float(v.number),
                TEXT => Sql::Text(
                    String::from_utf8(bytes()?)
                        .map_err(|_| invalid(format!("parameter {number}: text is not UTF-8")))?,
                ),
                BYTES => Sql::Bytes(bytes()?),
                k => {
                    return Err(invalid(format!(
                        "parameter {number}: {k} is not a value kind"
                    )));
                }
            })
        })
        .collect()
}

/// The rows of one query (`persistant_rows`). Pointers read from it live until it is freed.
pub struct Rows {
    rows: Vec<Row>,
}

/// A value from a newer library with no kind here is an error when the query is made, so that
/// reading a row cannot meet one.
fn carried(rows: Vec<Row>) -> Result<Rows, Failure> {
    let known = |v: &Sql| {
        matches!(
            v,
            Sql::Null | Sql::Bool(_) | Sql::Int(_) | Sql::Float(_) | Sql::Text(_) | Sql::Bytes(_)
        )
    };
    if !rows.iter().all(|r| r.values.iter().all(known)) {
        return Err(failure(
            Status::Unsupported,
            "unsupported",
            "a column holds a value this binding cannot carry",
            json!({}),
        ));
    }
    Ok(Rows { rows })
}

fn view(v: &Sql) -> Value {
    let mut out = Value::EMPTY;
    match v {
        Sql::Bool(b) => (out.kind, out.boolean) = (BOOL, *b),
        Sql::Int(n) => (out.kind, out.integer) = (INT, *n),
        Sql::Float(f) => (out.kind, out.number) = (FLOAT, *f),
        Sql::Text(s) => (out.kind, out.data, out.len) = (TEXT, s.as_ptr(), s.len()),
        Sql::Bytes(b) => (out.kind, out.data, out.len) = (BYTES, b.as_ptr(), b.len()),
        _ => {} // `NULL`; `carried` let nothing else through.
    }
    out
}

/// An open relational database (`persistant_rel`).
pub struct Rel {
    handle: Arc<registry::Handle>,
}

fn db(handle: &registry::Handle) -> Result<&registry::AnyRel, Failure> {
    handle
        .rel()
        .ok_or_else(|| invalid("`needs` names no `rel.*` capability"))
}

unsafe fn rel_handle<'a>(rel: *const Rel) -> Result<&'a Arc<registry::Handle>, Failure> {
    unsafe { rel.as_ref() }
        .map(|r| &r.handle)
        .ok_or_else(|| invalid("rel is NULL"))
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_open(
    options: *const c_char,
    out: *mut *mut Rel,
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
            db(&handle)?;
            let handle = Arc::new(handle);
            *out = Box::into_raw(Box::new(Rel { handle }));
            Ok(())
        })
    }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_dialect(
    rel: *const Rel,
    out: *mut *mut c_char,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("dialect is NULL"));
            }
            *out = std::ptr::null_mut();
            let name = db(rel_handle(rel)?)?.dialect().to_string();
            *out = CString::new(name).unwrap_or_default().into_raw();
            Ok(())
        })
    }
}

/// The body of `persistant_rel_execute` and `persistant_rel_execute_erased`.
unsafe fn execute(
    rel: *const Rel,
    sql: *const c_char,
    values: *const Value,
    count: usize,
    affected: *mut u64,
    erased: bool,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if !affected.is_null() {
                *affected = 0;
            }
            let db = db(rel_handle(rel)?)?;
            let sql = text(sql, "sql")?;
            let values = params(values, count)?;
            let n = block(async {
                let n = if erased {
                    db.execute_erased(sql, &values).await
                } else {
                    db.execute(sql, &values).await
                };
                n.map_err(rel_error)
            })?;
            if !affected.is_null() {
                *affected = n;
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_execute(
    rel: *const Rel,
    sql: *const c_char,
    values: *const Value,
    count: usize,
    affected: *mut u64,
    error: *mut *mut c_char,
) -> Status {
    unsafe { execute(rel, sql, values, count, affected, false, error) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_execute_erased(
    rel: *const Rel,
    sql: *const c_char,
    values: *const Value,
    count: usize,
    affected: *mut u64,
    error: *mut *mut c_char,
) -> Status {
    unsafe { execute(rel, sql, values, count, affected, true, error) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_query(
    rel: *const Rel,
    sql: *const c_char,
    values: *const Value,
    count: usize,
    out: *mut *mut Rows,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("rows is NULL"));
            }
            *out = std::ptr::null_mut();
            let db = db(rel_handle(rel)?)?;
            let sql = text(sql, "sql")?;
            let values = params(values, count)?;
            let found = block(async { db.query(sql, &values).await.map_err(rel_error) })?;
            *out = Box::into_raw(Box::new(carried(found)?));
            Ok(())
        })
    }
}

type Reply<T> = oneshot::Sender<Result<T, RelError>>;

enum Command {
    Execute(String, Vec<Sql>, Reply<u64>),
    Query(String, Vec<Sql>, Reply<Vec<Row>>),
    Erase(Reply<()>),
    Commit(Reply<()>),
    Rollback(Reply<()>),
}

/// A transaction (`persistant_tx`). One task owns the Rust transaction, which borrows the handle it
/// also holds; this is the channel to it. Dropping the channel ends the task, which drops and so
/// rolls back.
pub struct Tx {
    commands: mpsc::UnboundedSender<Command>,
}

async fn run(
    handle: Arc<registry::Handle>,
    isolation: Isolation,
    begun: oneshot::Sender<Result<(), Failure>>,
    mut commands: mpsc::UnboundedReceiver<Command>,
) {
    let tx = match db(&handle) {
        Ok(db) => db.begin(isolation).await.map_err(rel_error),
        Err(e) => Err(e),
    };
    let mut tx = match tx {
        Ok(tx) => tx,
        Err(e) => {
            let _ = begun.send(Err(e));
            return;
        }
    };
    if begun.send(Ok(())).is_err() {
        return;
    }
    // A reply nobody waits for is not an error: the caller is gone.
    while let Some(command) = commands.recv().await {
        match command {
            Command::Execute(sql, values, reply) => {
                let _ = reply.send(tx.execute(&sql, &values).await);
            }
            Command::Query(sql, values, reply) => {
                let _ = reply.send(tx.query(&sql, &values).await);
            }
            Command::Erase(reply) => {
                let _ = reply.send(tx.erase_on_commit().await);
            }
            Command::Commit(reply) => {
                commands.close();
                let _ = reply.send(tx.commit().await);
                return;
            }
            Command::Rollback(reply) => {
                commands.close();
                let _ = reply.send(tx.rollback().await);
                return;
            }
        }
    }
}

/// Send one command and wait for its reply.
unsafe fn ask<T>(tx: *const Tx, command: impl FnOnce(Reply<T>) -> Command) -> Result<T, Failure> {
    let tx = unsafe { tx.as_ref() }.ok_or_else(|| invalid("tx is NULL"))?;
    let (reply, answer) = oneshot::channel();
    tx.commands.send(command(reply)).map_err(|_| done())?;
    block(async { answer.await.map_err(|_| done())?.map_err(rel_error) })
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_begin(
    rel: *const Rel,
    isolation: c_int,
    out: *mut *mut Tx,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("tx is NULL"));
            }
            *out = std::ptr::null_mut();
            let handle = rel_handle(rel)?.clone();
            // `persistant_isolation`. 0 is none of them: there is no default, as in Rust.
            let isolation = match isolation {
                1 => Isolation::ReadCommitted,
                2 => Isolation::RepeatableRead,
                3 => Isolation::Serializable,
                k => return Err(invalid(format!("{k} is not an isolation level"))),
            };
            let (commands, received) = mpsc::unbounded_channel();
            let (begun, started) = oneshot::channel();
            block(async move {
                tokio::spawn(run(handle, isolation, begun, received));
                // The task only drops `begun` unsent if it panicked.
                started.await.map_err(|_| {
                    failure(Status::Panicked, "panicked", "the call panicked", json!({}))
                })?
            })?;
            *out = Box::into_raw(Box::new(Tx { commands }));
            Ok(())
        })
    }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_tx_execute(
    tx: *const Tx,
    sql: *const c_char,
    values: *const Value,
    count: usize,
    affected: *mut u64,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if !affected.is_null() {
                *affected = 0;
            }
            let sql = text(sql, "sql")?.to_owned();
            let values = params(values, count)?;
            let n = ask(tx, |r| Command::Execute(sql, values, r))?;
            if !affected.is_null() {
                *affected = n;
            }
            Ok(())
        })
    }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_tx_query(
    tx: *const Tx,
    sql: *const c_char,
    values: *const Value,
    count: usize,
    out: *mut *mut Rows,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("rows is NULL"));
            }
            *out = std::ptr::null_mut();
            let sql = text(sql, "sql")?.to_owned();
            let values = params(values, count)?;
            let found = ask(tx, |r| Command::Query(sql, values, r))?;
            *out = Box::into_raw(Box::new(carried(found)?));
            Ok(())
        })
    }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_tx_erase_on_commit(
    tx: *const Tx,
    error: *mut *mut c_char,
) -> Status {
    unsafe { guard(error, || ask(tx, Command::Erase)) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_tx_commit(tx: *const Tx, error: *mut *mut c_char) -> Status {
    unsafe { guard(error, || ask(tx, Command::Commit)) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_tx_rollback(tx: *const Tx, error: *mut *mut c_char) -> Status {
    unsafe { guard(error, || ask(tx, Command::Rollback)) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rows_count(rows: *const Rows) -> usize {
    unsafe { rows.as_ref() }.map_or(0, |r| r.rows.len())
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rows_columns(rows: *const Rows, row: usize) -> usize {
    unsafe { rows.as_ref() }
        .and_then(|r| r.rows.get(row))
        .map_or(0, |r| r.values.len())
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rows_value(
    rows: *const Rows,
    row: usize,
    column: usize,
    out: *mut Value,
    error: *mut *mut c_char,
) -> Status {
    unsafe {
        guard(error, || {
            if out.is_null() {
                return Err(invalid("value is NULL"));
            }
            out.write(Value::EMPTY);
            let rows = rows.as_ref().ok_or_else(|| invalid("rows is NULL"))?;
            let cell = rows.rows.get(row).and_then(|r| r.values.get(column));
            let cell = cell.ok_or_else(|| invalid("no such row or column"))?;
            out.write(view(cell));
            Ok(())
        })
    }
}

/// Drops what `p` points at; a panic in a destructor must not cross the boundary.
unsafe fn close<T>(p: *mut T) {
    if !p.is_null() {
        let _ = catch_unwind(AssertUnwindSafe(|| drop(unsafe { Box::from_raw(p) })));
    }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rel_close(rel: *mut Rel) {
    unsafe { close(rel) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_tx_free(tx: *mut Tx) {
    unsafe { close(tx) }
}

/// # Safety
/// See the crate docs.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn persistant_rows_free(rows: *mut Rows) {
    unsafe { close(rows) }
}
