// SPDX-License-Identifier: MIT OR Apache-2.0
//! The relational kind (`docs/DESIGN-BINDINGS.md` 6): values cross as the kind they have in
//! [`Value`], and statements are passed on as written.

use crate::{block, fail, invalid, open};
use persistant::registry;
use persistant::relational::{
    Isolation, RelError, RelationalBackend, RelationalTx, Row, Value as Sql,
};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyFloat, PyInt, PyList, PyString, PyTuple};
use serde_json::json;
use std::sync::Arc;
use tokio::sync::{mpsc, oneshot};

fn rel_error(e: RelError) -> PyErr {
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
    fail(fields)
}

fn done() -> PyErr {
    fail(json!({"kind": "transactionDone", "message": "the transaction has already ended"}))
}

fn param(i: usize, v: &Bound<'_, PyAny>) -> PyResult<Sql> {
    let n = i + 1;
    if v.is_none() {
        return Ok(Sql::Null);
    }
    // `bool` first: it is a subclass of `int`.
    if let Ok(b) = v.cast::<PyBool>() {
        return Ok(Sql::Bool(b.is_true()));
    }
    if v.cast::<PyInt>().is_ok() {
        return v
            .extract::<i64>()
            .map(Sql::Int)
            .map_err(|_| invalid(format!("parameter {n}: an int does not fit 64 bits")));
    }
    if let Ok(f) = v.cast::<PyFloat>() {
        return Ok(Sql::Float(f.value()));
    }
    if let Ok(s) = v.cast::<PyString>() {
        return s
            .to_str()
            .map(|s| Sql::Text(s.to_owned()))
            .map_err(|_| invalid(format!("parameter {n}: a str with an unpaired surrogate")));
    }
    if let Ok(b) = v.cast::<PyBytes>() {
        return Ok(Sql::Bytes(b.as_bytes().to_vec()));
    }
    Err(invalid(format!(
        "parameter {n} is not None, bool, int, float, str or bytes"
    )))
}

/// Parameters are a list or a tuple: any other iterable (a `str` above all) is a mistake.
fn params(values: &Bound<'_, PyAny>) -> PyResult<Vec<Sql>> {
    let items: Vec<Bound<'_, PyAny>> = if let Ok(list) = values.cast::<PyList>() {
        list.iter().collect()
    } else if let Ok(tuple) = values.cast::<PyTuple>() {
        tuple.iter().collect()
    } else {
        return Err(invalid("parameters are a list or a tuple"));
    };
    items.iter().enumerate().map(|(i, v)| param(i, v)).collect()
}

fn rows(py: Python<'_>, found: Vec<Row>) -> PyResult<Bound<'_, PyList>> {
    let rows = PyList::empty(py);
    for row in found {
        let cells = row
            .values
            .into_iter()
            .map(|v| {
                Ok(match v {
                    Sql::Null => py.None().into_bound(py),
                    Sql::Bool(b) => PyBool::new(py, b).to_owned().into_any(),
                    Sql::Int(n) => n.into_pyobject(py)?.into_any(),
                    Sql::Float(f) => PyFloat::new(py, f).into_any(),
                    Sql::Text(s) => PyString::new(py, &s).into_any(),
                    Sql::Bytes(b) => PyBytes::new(py, &b).into_any(),
                    _ => {
                        return Err(fail(json!({
                            "kind": "unsupported",
                            "message": "a column holds a value this binding cannot carry",
                        })));
                    }
                })
            })
            .collect::<PyResult<Vec<_>>>()?;
        rows.append(PyTuple::new(py, cells)?)?;
    }
    Ok(rows)
}

/// An open relational database.
#[pyclass(frozen)]
pub struct Rel {
    handle: Arc<registry::Handle>,
}

fn db(handle: &registry::Handle) -> PyResult<&registry::AnyRel> {
    handle
        .rel()
        .ok_or_else(|| invalid("`needs` names no `rel.*` capability"))
}

#[pymethods]
impl Rel {
    #[getter]
    fn dialect(&self) -> PyResult<String> {
        Ok(db(&self.handle)?.dialect().to_string())
    }

    fn execute(&self, py: Python<'_>, sql: &str, values: &Bound<'_, PyAny>) -> PyResult<u64> {
        let values = params(values)?;
        let db = db(&self.handle)?;
        block(py, async {
            db.execute(sql, &values).await.map_err(rel_error)
        })
    }

    fn execute_erased(
        &self,
        py: Python<'_>,
        sql: &str,
        values: &Bound<'_, PyAny>,
    ) -> PyResult<u64> {
        let values = params(values)?;
        let db = db(&self.handle)?;
        block(py, async {
            db.execute_erased(sql, &values).await.map_err(rel_error)
        })
    }

    fn query<'py>(
        &self,
        py: Python<'py>,
        sql: &str,
        values: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyList>> {
        let values = params(values)?;
        let db = db(&self.handle)?;
        let found = block(py, async {
            db.query(sql, &values).await.map_err(rel_error)
        })?;
        rows(py, found)
    }

    /// `isolation` has no default, as in Rust.
    fn begin(&self, py: Python<'_>, isolation: &str) -> PyResult<Tx> {
        let isolation = match isolation {
            "read_committed" => Isolation::ReadCommitted,
            "repeatable_read" => Isolation::RepeatableRead,
            "serializable" => Isolation::Serializable,
            _ => {
                return Err(invalid(
                    "isolation is `read_committed`, `repeatable_read` or `serializable`",
                ));
            }
        };
        let (commands, received) = mpsc::unbounded_channel();
        let (begun, started) = oneshot::channel();
        let handle = self.handle.clone();
        block(py, async move {
            tokio::spawn(run(handle, isolation, begun, received));
            // The task only drops `begun` unsent if it panicked.
            started
                .await
                .map_err(|_| fail(json!({"kind": "panicked", "message": "the call panicked"})))?
        })?;
        Ok(Tx { commands })
    }
}

/// `open_named` for the relational kind. `needs` must name a `rel.*` id.
#[pyfunction]
pub fn open_rel(
    py: Python<'_>,
    backend: String,
    needs: Vec<String>,
    durability: &str,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> PyResult<Rel> {
    let handle = Arc::new(open(py, backend, needs, durability, path, url, url_env)?);
    db(&handle)?;
    Ok(Rel { handle })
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
#[pyclass(frozen)]
pub struct Tx {
    commands: mpsc::UnboundedSender<Command>,
}

async fn run(
    handle: Arc<registry::Handle>,
    isolation: Isolation,
    begun: oneshot::Sender<PyResult<()>>,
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

impl Tx {
    /// Send one command and wait for its reply.
    fn ask<T: Send>(
        &self,
        py: Python<'_>,
        command: impl FnOnce(Reply<T>) -> Command + Send,
    ) -> PyResult<T> {
        let (reply, answer) = oneshot::channel();
        self.commands.send(command(reply)).map_err(|_| done())?;
        block(py, async {
            answer.await.map_err(|_| done())?.map_err(rel_error)
        })
    }
}

#[pymethods]
impl Tx {
    fn execute(&self, py: Python<'_>, sql: String, values: &Bound<'_, PyAny>) -> PyResult<u64> {
        let values = params(values)?;
        self.ask(py, |r| Command::Execute(sql, values, r))
    }

    fn query<'py>(
        &self,
        py: Python<'py>,
        sql: String,
        values: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyList>> {
        let values = params(values)?;
        let found = self.ask(py, |r| Command::Query(sql, values, r))?;
        rows(py, found)
    }

    fn erase_on_commit(&self, py: Python<'_>) -> PyResult<()> {
        self.ask(py, Command::Erase)
    }

    fn commit(&self, py: Python<'_>) -> PyResult<()> {
        self.ask(py, Command::Commit)
    }

    fn rollback(&self, py: Python<'_>) -> PyResult<()> {
        self.ask(py, Command::Rollback)
    }
}
