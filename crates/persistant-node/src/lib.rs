// SPDX-License-Identifier: MIT OR Apache-2.0
//! The native half of the Node.js binding (`docs/DESIGN-BINDINGS.md`): the registry's key-value
//! surface and nothing else. It calls the Rust code; refusal and the capability matrix are the
//! registry's own. An error crosses as a JSON object with a `kind`, which `index.mjs` turns into a
//! `PersistAntError`; a panic is caught and crosses the same way.

use futures_util::FutureExt;
use napi::bindgen_prelude::Buffer;
use napi_derive::napi;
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
        let handle = registry::open_named(&backend, &endpoint, &needs)
            .await
            .map_err(open_error)?;
        Ok(Kv {
            inner: handle.into_kv(),
        })
    })
    .await
}
