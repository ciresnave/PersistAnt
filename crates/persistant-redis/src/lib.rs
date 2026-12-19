// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's key-value backend for Redis and Valkey (ROADMAP row 32).
//!
//! [`RedisKv`] implements [`KvBackend`]. What it can do is decided by the same tests as every other
//! backend (`persistant_kv::conformance`), not by this text.
//!
//! # How a store is laid out
//!
//! With the namespace `ns` (default `persistant:`):
//!
//! - `ns` + `d:` + key: a string holding the value, with Redis's own time to live.
//! - `ns` + `i`: a sorted set of every key, all with score 0, so Redis keeps them in byte order.
//!   That is what makes [`KvBackend::ordered_scan`] ordered and bounded; `KEYS` and `SCAN` are
//!   neither and are not used.
//!
//! Every write is one Lua script that changes both, so they cannot disagree. An entry that expired
//! leaves its name in the index until it is written again, deleted or removed by
//! [`KvBackend::purge_expired`]; listing and counting skip it. A program that writes many
//! short-lived keys should call `purge_expired` now and then, or the index keeps growing.
//!
//! # Limits
//!
//! - **One server (or a primary with replicas), not Redis Cluster:** the scripts touch keys they
//!   work out themselves.
//! - **Redis or Valkey 7 or later.**
//! - For a `rediss://` URL, if the program has installed no rustls `CryptoProvider`, this crate
//!   installs `ring` for the whole process. A program that wants another installs it first.
//! - A server that may evict keys when memory is full is refused at open: it would drop
//!   acknowledged writes without an error.
//! - **What survives a server crash is the server's setting, not this crate's.** With
//!   `appendonly yes`, acknowledged writes survived the server process being killed
//!   (`appendfsync` `always` and `everysec`); with no persistence they were all lost
//!   (`tests/durability.rs`). A power cut or an operating system crash has not been tested.
//! - [`KvBackend::count`] and a scan with a very large limit run as one script, which holds the
//!   server for as long as they take.
//! - No `delete_erased` and no per-call bound (`kv.bounded_call`): Redis may still run a command
//!   after the client stopped waiting for it.

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

pub use persistant_core::{Redacted, Secret, SecretError, SecretSource};
use persistant_kv::{BatchOp, KeyPage, KvBackend, KvError, ValuePage};
use redis::aio::{ConnectionManager, ConnectionManagerConfig};
use redis::{ConnectionAddr, IntoConnectionInfo, Script, ScriptInvocation};
use std::time::Duration;

/// How to open a [`RedisKv`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct RedisOptions {
    namespace: String,
    allow_plaintext: bool,
    response_timeout: Duration,
    root_certificate: Option<Vec<u8>>,
}

impl Default for RedisOptions {
    fn default() -> Self {
        RedisOptions {
            namespace: "persistant:".to_string(),
            allow_plaintext: false,
            response_timeout: Duration::from_secs(30),
            root_certificate: None,
        }
    }
}

impl RedisOptions {
    /// The defaults: namespace `persistant:`, TLS required, 30 seconds for a reply.
    pub fn new() -> Self {
        RedisOptions::default()
    }

    /// The text put in front of every Redis key this store uses. Two stores with different
    /// namespaces do not see each other, provided neither namespace begins with the other.
    pub fn namespace(mut self, namespace: impl Into<String>) -> Self {
        self.namespace = namespace.into();
        self
    }

    /// Accept a connection that is not encrypted (`redis://`), or one that does not check the
    /// server's certificate. Without this, only `rediss://` and Unix sockets open.
    pub fn allow_plaintext(mut self) -> Self {
        self.allow_plaintext = true;
        self
    }

    /// Trust the CA certificates in `pem` for a `rediss://` URL **instead of** the public ones:
    /// for a server whose certificate a private CA signed. Opening a URL that is not
    /// `rediss://` with this set fails.
    pub fn root_certificate(mut self, pem: impl Into<Vec<u8>>) -> Self {
        self.root_certificate = Some(pem.into());
        self
    }

    /// How long to wait for a reply. A write that ran out of time **may or may not** have been
    /// applied, so it is reported as [`KvError::Backend`], not [`KvError::TimedOut`].
    pub fn response_timeout(mut self, timeout: Duration) -> Self {
        self.response_timeout = timeout;
        self
    }
}

/// A key-value store on a Redis or Valkey server. Cheap to clone; clones share one connection.
#[derive(Clone)]
pub struct RedisKv {
    connection: ConnectionManager,
    backend: &'static str,
    version: String,
    namespace: String,
}

impl std::fmt::Debug for RedisKv {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RedisKv")
            .field("backend", &self.backend)
            .field("version", &self.version)
            .field("namespace", &self.namespace)
            .finish_non_exhaustive()
    }
}

fn backend_error(e: redis::RedisError) -> KvError {
    KvError::Backend(e.to_string())
}

/// Whether the connection is encrypted and checks who it is talking to, or never leaves the machine.
fn is_protected(addr: &ConnectionAddr) -> bool {
    match addr {
        ConnectionAddr::TcpTls { insecure, .. } => !insecure,
        ConnectionAddr::Unix(_) => true,
        _ => false,
    }
}

/// `redis` asks rustls for the process's default crypto provider and panics if there is none to
/// pick. If the program has not installed one, install `ring`.
fn use_a_crypto_provider() {
    if rustls::crypto::CryptoProvider::get_default().is_none() {
        // `ring`, as every TLS connection in this workspace uses.
        #[expect(deprecated, reason = "ring is the provider the whole workspace uses")]
        let provider = rustls::crypto::ring::default_provider();
        // An error means another thread installed one first, which serves as well.
        let _ = provider.install_default();
    }
}

/// The value of `field` in the reply to `INFO`.
fn info_field<'a>(info: &'a str, field: &str) -> Option<&'a str> {
    info.lines()
        .find_map(|l| l.strip_prefix(field)?.strip_prefix(':'))
        .map(str::trim)
}

/// Which server this is and its version, refusing one that is too old or may evict keys.
fn check_server(info: &str) -> Result<(&'static str, String), KvError> {
    let (backend, version) = match info_field(info, "valkey_version") {
        Some(v) => ("valkey", v),
        None => (
            "redis",
            info_field(info, "redis_version").ok_or_else(|| {
                KvError::Unsupported("the server does not report its version".to_string())
            })?,
        ),
    };
    let major: u32 = version
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);
    if major < 7 {
        return Err(KvError::Unsupported(format!(
            "{backend} {version}: version 7 or later is needed"
        )));
    }
    let limit = info_field(info, "maxmemory");
    let policy = info_field(info, "maxmemory_policy");
    if limit != Some("0") && policy != Some("noeviction") {
        return Err(KvError::Unsupported(format!(
            "the server may evict keys when memory is full (maxmemory-policy {}), which would lose \
             acknowledged writes; set maxmemory-policy noeviction",
            policy.unwrap_or("unknown")
        )));
    }
    Ok((backend, version.to_string()))
}

/// A time to live in the whole milliseconds Redis takes, rounded up; 0 means none.
fn millis(ttl: Option<Duration>) -> u64 {
    // Far beyond any real expiry, and small enough that Redis can add it to its clock.
    const MOST: u128 = 1 << 53;
    ttl.map_or(0, |d| {
        d.as_nanos().div_ceil(1_000_000).clamp(1, MOST) as u64
    })
}

// Every script starts with `#!lua`, so a server out of memory refuses a script that writes before
// it starts instead of failing part way through.

/// KEYS: data, index. ARGV: key, value, ttl in ms.
const PUT: &str = r"#!lua
if ARGV[3] == '0' then redis.call('SET', KEYS[1], ARGV[2])
else redis.call('SET', KEYS[1], ARGV[2], 'PX', ARGV[3]) end
redis.call('ZADD', KEYS[2], 0, ARGV[1])
return 1";

/// KEYS: data, index. ARGV: key, value, ttl in ms.
const PUT_IF_ABSENT: &str = r"#!lua
if redis.call('EXISTS', KEYS[1]) == 1 then return 0 end
if ARGV[3] == '0' then redis.call('SET', KEYS[1], ARGV[2])
else redis.call('SET', KEYS[1], ARGV[2], 'PX', ARGV[3]) end
redis.call('ZADD', KEYS[2], 0, ARGV[1])
return 1";

/// KEYS: data, index. ARGV: key, new value, ttl in ms, expected value.
const COMPARE_AND_SWAP: &str = r"#!lua
if redis.call('GET', KEYS[1]) ~= ARGV[4] then return 0 end
if ARGV[3] == '0' then redis.call('SET', KEYS[1], ARGV[2])
else redis.call('SET', KEYS[1], ARGV[2], 'PX', ARGV[3]) end
redis.call('ZADD', KEYS[2], 0, ARGV[1])
return 1";

/// KEYS: data, index. ARGV: key.
const DELETE: &str = r"#!lua
redis.call('DEL', KEYS[1])
redis.call('ZREM', KEYS[2], ARGV[1])
return 1";

/// KEYS: data, index. ARGV: key, expected value.
const COMPARE_AND_DELETE: &str = r"#!lua
if redis.call('GET', KEYS[1]) ~= ARGV[2] then return 0 end
redis.call('DEL', KEYS[1])
redis.call('ZREM', KEYS[2], ARGV[1])
return 1";

/// KEYS: data, index. ARGV: key.
const TAKE: &str = r"#!lua
local value = redis.call('GET', KEYS[1])
if value then
  redis.call('DEL', KEYS[1])
  redis.call('ZREM', KEYS[2], ARGV[1])
end
return value";

/// KEYS: index. ARGV: data prefix, then four per operation: kind, key, value, ttl in ms.
/// Every precondition is checked before anything is changed.
const BATCH: &str = r"#!lua
for i = 2, #ARGV, 4 do
  local kind, data = ARGV[i], ARGV[1] .. ARGV[i + 1]
  if kind == 'absent' and redis.call('EXISTS', data) == 1 then return 0 end
  if kind == 'equals' and redis.call('GET', data) ~= ARGV[i + 2] then return 0 end
end
for i = 2, #ARGV, 4 do
  local kind, key, data = ARGV[i], ARGV[i + 1], ARGV[1] .. ARGV[i + 1]
  if kind == 'put' then
    if ARGV[i + 3] == '0' then redis.call('SET', data, ARGV[i + 2])
    else redis.call('SET', data, ARGV[i + 2], 'PX', ARGV[i + 3]) end
    redis.call('ZADD', KEYS[1], 0, key)
  elseif kind == 'delete' then
    redis.call('DEL', data)
    redis.call('ZREM', KEYS[1], key)
  end
end
return 1";

/// KEYS: index. ARGV: data prefix, range start, range end, limit, whether to return values.
/// Returns whether more live keys follow, and the keys (each followed by its value if asked).
/// The server's clock stands still inside a script, so this is one snapshot.
const SCAN: &str = r"#!lua flags=no-writes
local from, limit, with_values = ARGV[2], tonumber(ARGV[4]), ARGV[5] == '1'
local out, found = {}, 0
while true do
  local names = redis.call('ZRANGEBYLEX', KEYS[1], from, ARGV[3], 'LIMIT', 0, 256)
  if #names == 0 then return {0, out} end
  for _, name in ipairs(names) do
    local value = false
    if with_values then value = redis.call('GET', ARGV[1] .. name)
    elseif redis.call('EXISTS', ARGV[1] .. name) == 1 then value = true end
    if value then
      if found == limit then return {1, out} end
      found = found + 1
      out[#out + 1] = name
      if with_values then out[#out + 1] = value end
    end
  end
  from = '(' .. names[#names]
end";

/// KEYS: index. ARGV: data prefix, range start, range end.
const COUNT: &str = r"#!lua flags=no-writes
local from, n = ARGV[2], 0
while true do
  local names = redis.call('ZRANGEBYLEX', KEYS[1], from, ARGV[3], 'LIMIT', 0, 256)
  if #names == 0 then return n end
  for _, name in ipairs(names) do
    n = n + redis.call('EXISTS', ARGV[1] .. name)
  end
  from = '(' .. names[#names]
end";

/// KEYS: index. ARGV: data prefix, range start. Looks at one page of the index and removes the
/// names whose value has expired. Returns how many, and where the next page starts ('' at the end).
/// It frees memory, so it may run on a full server.
const PURGE: &str = r"#!lua flags=allow-oom
local names = redis.call('ZRANGEBYLEX', KEYS[1], ARGV[2], '+', 'LIMIT', 0, 256)
local removed = 0
for _, name in ipairs(names) do
  if redis.call('EXISTS', ARGV[1] .. name) == 0 then
    redis.call('ZREM', KEYS[1], name)
    removed = removed + 1
  end
end
if #names < 256 then return {removed, ''} end
return {removed, '(' .. names[#names]}";

/// The `ZRANGEBYLEX` bounds of the keys that begin with `prefix` and sort after `after`.
fn range(prefix: &str, after: Option<&str>) -> (Vec<u8>, Vec<u8>) {
    let from = match after {
        Some(a) if a >= prefix => [b"(", a.as_bytes()].concat(),
        _ => [b"[", prefix.as_bytes()].concat(),
    };
    // No UTF-8 text contains the byte 0xFF, so this is above every key with the prefix.
    let to = [b"(", prefix.as_bytes(), &[0xFF]].concat();
    (from, to)
}

fn text(bytes: Vec<u8>) -> Result<String, KvError> {
    String::from_utf8(bytes)
        .map_err(|_| KvError::Corrupt("a key in the index is not UTF-8".to_string()))
}

impl RedisKv {
    /// Connect to `url` (`rediss://[user:password@]host:port[/db]`) with the default options.
    pub async fn open(url: &str) -> Result<Self, KvError> {
        Self::open_with(url, RedisOptions::default()).await
    }

    /// As [`RedisKv::open`], with the URL held as a [`Secret`]: resolved here, never printed.
    pub async fn open_secret(url: &Secret) -> Result<Self, KvError> {
        Self::open_secret_with(url, RedisOptions::default()).await
    }

    /// As [`RedisKv::open_with`], with the URL held as a [`Secret`]. A secret that cannot be
    /// resolved is [`KvError::Backend`], naming the variable or file.
    pub async fn open_secret_with(url: &Secret, options: RedisOptions) -> Result<Self, KvError> {
        Self::open_with(url.resolve()?.expose(), options).await
    }

    /// Connect to `url` with `options`.
    ///
    /// Refused with [`KvError::Unsupported`]: a connection that is not protected (see
    /// [`RedisOptions::allow_plaintext`]), a server older than version 7, and a server that may
    /// evict keys.
    pub async fn open_with(url: &str, options: RedisOptions) -> Result<Self, KvError> {
        // The text of a parse error is dropped: the URL may hold a password.
        let info = url
            .into_connection_info()
            .map_err(|_| KvError::Backend("the Redis URL cannot be read".to_string()))?;
        if !options.allow_plaintext && !is_protected(info.addr()) {
            return Err(KvError::Unsupported(
                "an unprotected connection: use rediss://, or allow it with \
                 RedisOptions::allow_plaintext"
                    .to_string(),
            ));
        }
        if matches!(info.addr(), ConnectionAddr::TcpTls { .. }) {
            use_a_crypto_provider();
        }
        let client = match options.root_certificate {
            None => redis::Client::open(info),
            Some(pem) => redis::Client::build_with_tls(
                info,
                redis::TlsCertificates {
                    client_tls: None,
                    root_cert: Some(pem),
                },
            ),
        }
        .map_err(backend_error)?;
        let config = ConnectionManagerConfig::new()
            .set_response_timeout(Some(options.response_timeout))
            .set_number_of_retries(2);
        let mut connection = ConnectionManager::new_with_config(client, config)
            .await
            .map_err(backend_error)?;
        let mut info = String::new();
        for section in ["server", "memory"] {
            let part: String = redis::cmd("INFO")
                .arg(section)
                .query_async(&mut connection)
                .await
                .map_err(backend_error)?;
            info.push_str(&part);
            info.push('\n');
        }
        let (backend, version) = check_server(&info)?;
        Ok(RedisKv {
            connection,
            backend,
            version,
            namespace: options.namespace,
        })
    }

    fn data_prefix(&self) -> String {
        format!("{}d:", self.namespace)
    }

    fn data(&self, key: &str) -> String {
        format!("{}d:{key}", self.namespace)
    }

    fn index(&self) -> String {
        format!("{}i", self.namespace)
    }

    async fn run<T: redis::FromRedisValue>(
        &self,
        call: &mut ScriptInvocation<'_>,
    ) -> Result<T, KvError> {
        let mut connection = self.connection.clone();
        call.invoke_async(&mut connection)
            .await
            .map_err(backend_error)
    }

    /// Run a script whose keys are the data key of `key` and the index, with `key` and then
    /// `args` as its arguments.
    async fn on_key<T: redis::FromRedisValue>(
        &self,
        script: &str,
        key: &str,
        args: &[&[u8]],
    ) -> Result<T, KvError> {
        let script = Script::new(script);
        let mut call = script.prepare_invoke();
        call.key(self.data(key)).key(self.index()).arg(key);
        for a in args {
            call.arg(*a);
        }
        self.run(&mut call).await
    }

    /// One page of live keys, each followed by its value when `with_values`.
    async fn scan(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
        with_values: bool,
    ) -> Result<(bool, Vec<Vec<u8>>), KvError> {
        let (from, to) = range(prefix, after);
        let script = Script::new(SCAN);
        let mut call = script.prepare_invoke();
        call.key(self.index())
            .arg(self.data_prefix())
            .arg(from)
            .arg(to)
            .arg(limit)
            .arg(u8::from(with_values));
        self.run(&mut call).await
    }
}

impl KvBackend for RedisKv {
    fn backend(&self) -> &str {
        self.backend
    }

    fn version(&self) -> &str {
        &self.version
    }

    async fn get(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        let mut connection = self.connection.clone();
        redis::cmd("GET")
            .arg(self.data(key))
            .query_async(&mut connection)
            .await
            .map_err(backend_error)
    }

    async fn put(&self, key: &str, value: Vec<u8>, ttl: Option<Duration>) -> Result<(), KvError> {
        let ttl = millis(ttl).to_string();
        let _: bool = self.on_key(PUT, key, &[&value, ttl.as_bytes()]).await?;
        Ok(())
    }

    async fn delete(&self, key: &str) -> Result<(), KvError> {
        let _: bool = self.on_key(DELETE, key, &[]).await?;
        Ok(())
    }

    async fn put_if_absent(
        &self,
        key: &str,
        value: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        let ttl = millis(ttl).to_string();
        self.on_key(PUT_IF_ABSENT, key, &[&value, ttl.as_bytes()])
            .await
    }

    async fn compare_and_swap(
        &self,
        key: &str,
        expected: &[u8],
        new: Vec<u8>,
        ttl: Option<Duration>,
    ) -> Result<bool, KvError> {
        let ttl = millis(ttl).to_string();
        self.on_key(COMPARE_AND_SWAP, key, &[&new, ttl.as_bytes(), expected])
            .await
    }

    async fn compare_and_delete(&self, key: &str, expected: &[u8]) -> Result<bool, KvError> {
        self.on_key(COMPARE_AND_DELETE, key, &[expected]).await
    }

    async fn take(&self, key: &str) -> Result<Option<Vec<u8>>, KvError> {
        self.on_key(TAKE, key, &[]).await
    }

    async fn ttl_remaining(&self, key: &str) -> Result<Option<Duration>, KvError> {
        let mut connection = self.connection.clone();
        // -2: no such key. -1: no time to live.
        let ms: i64 = redis::cmd("PTTL")
            .arg(self.data(key))
            .query_async(&mut connection)
            .await
            .map_err(backend_error)?;
        Ok(u64::try_from(ms)
            .ok()
            .filter(|ms| *ms > 0)
            .map(Duration::from_millis))
    }

    async fn prefix_list(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        self.ordered_scan(prefix, after, limit).await
    }

    async fn ordered_scan(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<KeyPage, KvError> {
        let (more, names) = self.scan(prefix, after, limit, false).await?;
        let keys = names.into_iter().map(text).collect::<Result<Vec<_>, _>>()?;
        let next = if more { keys.last().cloned() } else { None };
        Ok(KeyPage::new(keys, next))
    }

    async fn ordered_scan_values(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<ValuePage, KvError> {
        let (more, flat) = self.scan(prefix, after, limit, true).await?;
        let mut flat = flat.into_iter();
        let mut entries = Vec::new();
        while let (Some(name), Some(value)) = (flat.next(), flat.next()) {
            entries.push((text(name)?, value));
        }
        let next = if more {
            entries.last().map(|(k, _)| k.clone())
        } else {
            None
        };
        Ok(ValuePage::new(entries, next))
    }

    async fn count(&self, prefix: &str) -> Result<u64, KvError> {
        let (from, to) = range(prefix, None);
        let script = Script::new(COUNT);
        let mut call = script.prepare_invoke();
        call.key(self.index())
            .arg(self.data_prefix())
            .arg(from)
            .arg(to);
        self.run(&mut call).await
    }

    async fn purge_expired(&self) -> Result<u64, KvError> {
        let script = Script::new(PURGE);
        let mut from = b"-".to_vec();
        let mut removed = 0;
        loop {
            let mut call = script.prepare_invoke();
            call.key(self.index()).arg(self.data_prefix()).arg(&from);
            let (n, next): (u64, Vec<u8>) = self.run(&mut call).await?;
            removed += n;
            if next.is_empty() {
                return Ok(removed);
            }
            from = next;
        }
    }

    async fn batch(&self, ops: &[BatchOp]) -> Result<bool, KvError> {
        let script = Script::new(BATCH);
        let mut call = script.prepare_invoke();
        call.key(self.index()).arg(self.data_prefix());
        for op in ops {
            let (kind, key, value, ttl): (&str, &str, &[u8], u64) = match op {
                BatchOp::Put { key, value, ttl } => ("put", key, value, millis(*ttl)),
                BatchOp::Delete { key } => ("delete", key, &[], 0),
                BatchOp::Require {
                    key,
                    expected: None,
                } => ("absent", key, &[], 0),
                BatchOp::Require {
                    key,
                    expected: Some(v),
                } => ("equals", key, v, 0),
                // `DeleteErased`, and any operation added later: refused before anything changes.
                _ => {
                    return Err(KvError::Unsupported("batch with delete_erased".to_string()));
                }
            };
            call.arg(kind).arg(key).arg(value).arg(ttl);
        }
        self.run(&mut call).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_server_that_may_evict_or_is_too_old_is_refused() {
        let info = |version: &str, limit: &str, policy: &str| {
            format!(
                "redis_version:{version}\r\nmaxmemory:{limit}\r\nmaxmemory_human:1M\r\nmaxmemory_policy:{policy}\r\n"
            )
        };
        assert_eq!(
            check_server(&info("8.0.1", "0", "allkeys-lru")),
            Ok(("redis", "8.0.1".to_string()))
        );
        assert!(check_server(&info("8.0.1", "1000", "noeviction")).is_ok());
        assert!(check_server(&info("8.0.1", "1000", "allkeys-lru")).is_err());
        assert!(check_server(&info("8.0.1", "1000", "volatile-ttl")).is_err());
        assert!(check_server(&info("6.2.14", "0", "noeviction")).is_err());
        assert!(check_server("").is_err());
        let valkey = "redis_version:7.2.4\r\nvalkey_version:8.1.0\r\nmaxmemory:0\r\n";
        assert_eq!(check_server(valkey), Ok(("valkey", "8.1.0".to_string())));
    }

    #[test]
    fn only_a_checked_tls_connection_or_a_unix_socket_is_protected() {
        let protected = |url: &str| is_protected(url.into_connection_info().unwrap().addr());
        assert!(protected("rediss://h:1"));
        assert!(!protected("redis://h:1"));
        assert!(!protected("redis://127.0.0.1:1"));
        assert!(!protected("rediss://h:1/#insecure"));
    }

    #[test]
    fn a_time_to_live_is_rounded_up_and_never_becomes_forever() {
        assert_eq!(millis(None), 0);
        assert_eq!(millis(Some(Duration::ZERO)), 1);
        assert_eq!(millis(Some(Duration::from_micros(1500))), 2);
        assert_eq!(millis(Some(Duration::MAX)), 1 << 53);
    }
    #[test]
    fn a_unix_socket_is_protected_and_a_plain_tcp_address_is_not() {
        assert!(is_protected(&ConnectionAddr::Unix(
            "/tmp/redis.sock".into()
        )));
        assert!(!is_protected(&ConnectionAddr::Tcp("h".into(), 1)));
    }

    #[test]
    fn version_seven_is_accepted_and_the_server_info_is_read_exactly() {
        let info = |v: &str| format!("redis_version:{v}\r\nmaxmemory:0\r\n");
        assert_eq!(
            check_server(&info("7.0.0")),
            Ok(("redis", "7.0.0".to_string()))
        );
        assert!(check_server(&info("6.9.9")).is_err());
    }

    #[test]
    fn the_index_range_starts_after_the_last_name_seen_and_never_before_the_prefix() {
        let s = |(a, b): (Vec<u8>, Vec<u8>)| (String::from_utf8_lossy(&a).into_owned(), b);
        let end = [b"(".as_slice(), b"p:", &[0xFF]].concat();
        // the first page
        assert_eq!(s(range("p:", None)), ("[p:".to_string(), end.clone()));
        // after a name inside the prefix: exclusive of it
        assert_eq!(
            s(range("p:", Some("p:m"))),
            ("(p:m".to_string(), end.clone())
        );
        // after the prefix itself
        assert_eq!(s(range("p:", Some("p:"))), ("(p:".to_string(), end.clone()));
        // a name before the prefix cannot move the start earlier
        assert_eq!(s(range("p:", Some("a"))), ("[p:".to_string(), end));
    }

    #[test]
    fn index_names_must_be_utf8() {
        assert_eq!(text(b"abc".to_vec()), Ok("abc".to_string()));
        assert!(matches!(text(vec![0xFF, 0xFE]), Err(KvError::Corrupt(_))));
    }

    #[test]
    fn the_options_remember_the_certificate_and_the_timeout() {
        let o = RedisOptions::new();
        assert!(o.root_certificate.is_none());
        let pem = b"-----BEGIN CERTIFICATE-----".to_vec();
        assert_eq!(o.root_certificate(pem.clone()).root_certificate, Some(pem));
        let d = RedisOptions::new().response_timeout;
        let t = d + Duration::from_secs(7);
        assert_eq!(RedisOptions::new().response_timeout(t).response_timeout, t);
        assert_ne!(t, d);
    }

    #[test]
    fn a_crypto_provider_is_installed() {
        use_a_crypto_provider();
        assert!(rustls::crypto::CryptoProvider::get_default().is_some());
    }
}
