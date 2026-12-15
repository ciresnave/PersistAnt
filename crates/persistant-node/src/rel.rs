// SPDX-License-Identifier: MIT OR Apache-2.0
//! The relational kind (`docs/DESIGN-BINDINGS.md` 6): values cross as the kind they have in
//! [`Value`], and statements are passed on as written.

use crate::{fail, guard, invalid, open};
use napi::bindgen_prelude::{BigInt, Buffer, Either6, Null, spawn};
use napi_derive::napi;
use persistant::registry;
use persistant::relational::{
    Isolation, RelError, RelationalBackend, RelationalTx, Row, Value as Sql,
};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

type Cell = Either6<Null, bool, BigInt, f64, String, Buffer>;
type Rows = Vec<Vec<Cell>>;

fn rel_error(e: RelError) -> napi::Error {
    let mut fields = json!({"message": e.to_string()});
    fields["kind"] = match &e {
        RelError::UniqueViolation { .. } => "uniqueViolation",
        RelError::ForeignKeyViolation { .. } => "foreignKeyViolation",
        RelError::CheckViolation { .. } => "checkViolation",
        RelError::NotNullViolation { .. } => "notNullViolation",
        RelError::Serialization => "serialization",
        RelError::Deadlock => "deadlock",
        RelError::Unavailable(_) => "unavailable",
        RelError::Unsupported(_) => "unsupported",
        RelError::Timeout { .. } => "timedOut",
        RelError::Database { .. } => "database",
        RelError::Backend(_) => "backend",
        _ => "unknown",
    }
    .into();
    if let RelError::Timeout { after } = &e {
        fields["afterMs"] = (after.as_millis() as u64).into();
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
    fail(fields)
}

fn done() -> napi::Error {
    fail(json!({"kind": "transactionDone", "message": "the transaction has already ended"}))
}

fn params(cells: Vec<Cell>) -> napi::Result<Vec<Sql>> {
    cells
        .into_iter()
        .map(|c| {
            Ok(match c {
                Either6::A(_) => Sql::Null,
                Either6::B(b) => Sql::Bool(b),
                Either6::C(n) => {
                    let (n, exact) = n.get_i64();
                    if !exact {
                        return Err(invalid("a bigint parameter does not fit 64 bits"));
                    }
                    Sql::Int(n)
                }
                Either6::D(f) => Sql::Float(f),
                Either6::E(s) => Sql::Text(s),
                Either6::F(b) => Sql::Bytes(b.to_vec()),
            })
        })
        .collect()
}

fn rows(found: Vec<Row>) -> napi::Result<Rows> {
    found
        .into_iter()
        .map(|r| {
            r.values
                .into_iter()
                .map(|v| {
                    Ok(match v {
                        Sql::Null => Either6::A(Null),
                        Sql::Bool(b) => Either6::B(b),
                        Sql::Int(n) => Either6::C(BigInt::from(n)),
                        Sql::Float(f) => Either6::D(f),
                        Sql::Text(s) => Either6::E(s),
                        Sql::Bytes(b) => Either6::F(b.into()),
                        _ => {
                            return Err(fail(json!({
                                "kind": "unsupported",
                                "message": "a column holds a value this binding cannot carry",
                            })));
                        }
                    })
                })
                .collect()
        })
        .collect()
}

/// An open relational database.
#[napi]
pub struct Rel {
    handle: Arc<registry::Handle>,
}

fn db(handle: &registry::Handle) -> napi::Result<&registry::AnyRel> {
    handle
        .rel()
        .ok_or_else(|| invalid("`needs` names no `rel.*` capability"))
}

/// `open_named` for the relational kind. `needs` must name a `rel.*` id.
#[napi]
pub async fn open_rel(
    backend: String,
    needs: Vec<String>,
    durability: String,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> napi::Result<Rel> {
    guard(async move {
        let handle = Arc::new(open(backend, needs, durability, path, url, url_env).await?);
        db(&handle)?;
        Ok(Rel { handle })
    })
    .await
}

#[napi]
pub fn rel_dialect(rel: &Rel) -> napi::Result<String> {
    Ok(db(&rel.handle)?.dialect().to_string())
}

#[napi]
pub async fn rel_execute(rel: &Rel, sql: String, values: Vec<Cell>) -> napi::Result<BigInt> {
    let values = params(values)?;
    guard(async {
        let n = db(&rel.handle)?.execute(&sql, &values).await;
        n.map(BigInt::from).map_err(rel_error)
    })
    .await
}

#[napi]
pub async fn rel_execute_erased(rel: &Rel, sql: String, values: Vec<Cell>) -> napi::Result<BigInt> {
    let values = params(values)?;
    guard(async {
        let n = db(&rel.handle)?.execute_erased(&sql, &values).await;
        n.map(BigInt::from).map_err(rel_error)
    })
    .await
}

#[napi]
pub async fn rel_query(rel: &Rel, sql: String, values: Vec<Cell>) -> napi::Result<Rows> {
    let values = params(values)?;
    let found = guard(async {
        let found = db(&rel.handle)?.query(&sql, &values).await;
        found.map_err(rel_error)
    })
    .await?;
    rows(found)
}

type Reply<T> = oneshot::Sender<Result<T, RelError>>;

enum Command {
    Execute(String, Vec<Sql>, Reply<u64>),
    Query(String, Vec<Sql>, Reply<Vec<Row>>),
    Erase(Reply<()>),
    Commit(Reply<()>),
    Rollback(Reply<()>),
}

/// A transaction. One task owns the Rust transaction, which borrows the handle it also holds; this
/// is the channel to it. Dropping the channel ends the task, which drops and so rolls back.
#[napi]
pub struct Tx {
    commands: mpsc::UnboundedSender<Command>,
}

async fn run(
    handle: Arc<registry::Handle>,
    isolation: Isolation,
    begun: oneshot::Sender<napi::Result<()>>,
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

/// Send one command and wait for its reply. The command is queued before the first await, so calls
/// run in the order made.
async fn ask<T>(tx: &Tx, command: impl FnOnce(Reply<T>) -> Command) -> napi::Result<T> {
    let (reply, answer) = oneshot::channel();
    tx.commands.send(command(reply)).map_err(|_| done())?;
    answer.await.map_err(|_| done())?.map_err(rel_error)
}

/// `isolation` has no default, as in Rust.
#[napi]
pub async fn rel_begin(rel: &Rel, isolation: String) -> napi::Result<Tx> {
    let isolation = match isolation.as_str() {
        "readCommitted" => Isolation::ReadCommitted,
        "repeatableRead" => Isolation::RepeatableRead,
        "serializable" => Isolation::Serializable,
        _ => {
            return Err(invalid(
                "isolation is `readCommitted`, `repeatableRead` or `serializable`",
            ));
        }
    };
    let (commands, received) = mpsc::unbounded_channel();
    let (begun, started) = oneshot::channel();
    let handle = rel.handle.clone();
    guard(async move {
        spawn(run(handle, isolation, begun, received));
        // The task only drops `begun` unsent if it panicked.
        started
            .await
            .map_err(|_| fail(json!({"kind": "panicked", "message": "the call panicked"})))??;
        Ok(())
    })
    .await?;
    Ok(Tx { commands })
}

#[napi]
pub async fn tx_execute(tx: &Tx, sql: String, values: Vec<Cell>) -> napi::Result<BigInt> {
    let values = params(values)?;
    guard(async {
        ask(tx, |r| Command::Execute(sql, values, r))
            .await
            .map(BigInt::from)
    })
    .await
}

#[napi]
pub async fn tx_query(tx: &Tx, sql: String, values: Vec<Cell>) -> napi::Result<Rows> {
    let values = params(values)?;
    let found = guard(ask(tx, |r| Command::Query(sql, values, r))).await?;
    rows(found)
}

#[napi]
pub async fn tx_erase_on_commit(tx: &Tx) -> napi::Result<()> {
    guard(ask(tx, Command::Erase)).await
}

#[napi]
pub async fn tx_commit(tx: &Tx) -> napi::Result<()> {
    guard(ask(tx, Command::Commit)).await
}

#[napi]
pub async fn tx_rollback(tx: &Tx) -> napi::Result<()> {
    guard(ask(tx, Command::Rollback)).await
}
