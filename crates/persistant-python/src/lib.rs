// SPDX-License-Identifier: MIT OR Apache-2.0
//! The native half of the Python binding (`docs/DESIGN-BINDINGS.md`): the registry's key-value
//! surface and nothing else, as blocking calls. It calls the Rust code; refusal and the capability
//! matrix are the registry's own. An error crosses as a JSON object with a `kind`, which
//! `persistant/__init__.py` turns into a `PersistAntError`; a panic is caught and crosses the same way.

use futures_util::FutureExt;
use persistant::capability::choose::Durability;
use persistant::capability::provider::{DurabilityShortfall, ProviderNeeds, Unmet};
use persistant::capability::{CapabilityId, Lookup};
use persistant::kv::{KvBackend, KvError};
use persistant::registry::{self, AnyKv, Endpoint, OpenError};
use persistant::relational::ConnectionSecret;
use pyo3::exceptions::PyException;
use pyo3::prelude::*;
use pyo3::types::PyBytes;
use serde_json::{Value, json};
use std::future::Future;
use std::panic::AssertUnwindSafe;
use std::sync::OnceLock;
use std::time::Duration;
use tokio::runtime::Runtime;

pyo3::create_exception!(_persistant, NativeError, PyException);

fn fail(error: Value) -> PyErr {
    NativeError::new_err(error.to_string())
}

fn invalid(message: impl Into<String>) -> PyErr {
    fail(json!({"kind": "invalidArgument", "message": message.into()}))
}

/// Runs `work` to the end with the interpreter released, so other Python threads go on.
fn block<T: Send>(py: Python<'_>, work: impl Future<Output = PyResult<T>> + Send) -> PyResult<T> {
    static RUNTIME: OnceLock<std::io::Result<Runtime>> = OnceLock::new();
    py.detach(|| {
        let runtime = RUNTIME.get_or_init(Runtime::new).as_ref().map_err(|e| {
            fail(json!({"kind": "open", "message": format!("no async runtime: {e}")}))
        })?;
        runtime
            .block_on(AssertUnwindSafe(work).catch_unwind())
            .unwrap_or_else(|_| {
                Err(fail(
                    json!({"kind": "panicked", "message": "the call panicked"}),
                ))
            })
    })
}

fn kv_error(e: KvError) -> PyErr {
    let message = e.to_string();
    fail(match e {
        KvError::Backend(_) => json!({"kind": "backend", "message": message}),
        KvError::Unsupported(_) => json!({"kind": "unsupported", "message": message}),
        KvError::Corrupt(_) => json!({"kind": "corrupt", "message": message}),
        KvError::TimedOut(after) => {
            json!({"kind": "timedOut", "message": message, "after_ms": after.as_millis() as u64})
        }
        _ => json!({"kind": "unknown", "message": message}),
    })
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

fn open_error(e: OpenError) -> PyErr {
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
#[pyclass(frozen)]
struct Kv {
    inner: AnyKv,
}

#[pymethods]
impl Kv {
    fn get<'py>(&self, py: Python<'py>, key: &str) -> PyResult<Option<Bound<'py, PyBytes>>> {
        let value = block(py, async { self.inner.get(key).await.map_err(kv_error) })?;
        Ok(value.map(|v| PyBytes::new(py, &v)))
    }

    #[pyo3(signature = (key, value, ttl_ms=None))]
    fn put(&self, py: Python<'_>, key: &str, value: Vec<u8>, ttl_ms: Option<i64>) -> PyResult<()> {
        let ttl = ttl_ms
            .map(|ms| u64::try_from(ms).map_err(|_| invalid("ttl_ms is negative")))
            .transpose()?
            .map(Duration::from_millis);
        block(py, async {
            self.inner.put(key, value, ttl).await.map_err(kv_error)
        })
    }

    fn delete(&self, py: Python<'_>, key: &str) -> PyResult<()> {
        block(py, async { self.inner.delete(key).await.map_err(kv_error) })
    }
}

/// `open_named` for the key-value kind. `needs` and `durability` have no default: the caller states
/// them. At most one of `path`, `url` and `url_env` is given.
#[pyfunction]
fn open_kv(
    py: Python<'_>,
    backend: String,
    needs: Vec<String>,
    durability: &str,
    path: Option<String>,
    url: Option<String>,
    url_env: Option<String>,
) -> PyResult<Kv> {
    let ids = needs
        .into_iter()
        .map(|s| CapabilityId::new(s).map_err(|e| invalid(format!("capability id: {e}"))))
        .collect::<PyResult<Vec<_>>>()?;
    let durability = match durability {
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
        _ => return Err(invalid("give one of `path`, `url` and `url_env`")),
    };
    let needs = ProviderNeeds::new(ids, durability);
    block(py, async move {
        let handle = registry::open_named(&backend, &endpoint, &needs)
            .await
            .map_err(open_error)?;
        Ok(Kv {
            inner: handle.into_kv(),
        })
    })
}

#[pymodule]
fn _persistant(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("NativeError", m.py().get_type::<NativeError>())?;
    m.add_class::<Kv>()?;
    m.add_function(wrap_pyfunction!(open_kv, m)?)
}
