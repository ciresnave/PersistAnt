// SPDX-License-Identifier: MIT OR Apache-2.0
//! `RedisKv` over TLS against a real server whose certificate a private CA signed. Needs
//! `PERSISTANT_TEST_REDIS_TLS_URL` (`rediss://127.0.0.1:6380`) and `PERSISTANT_TEST_REDIS_TLS_CA`
//! (the CA certificate file); `.github/scripts/redis-tls.sh` starts such a server. Without the URL
//! the test returns at once.

use persistant_kv::KvBackend;
use persistant_redis::{RedisKv, RedisOptions};

#[tokio::test]
async fn tls_opens_only_with_the_ca_that_signed_the_server() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_REDIS_TLS_URL") else {
        eprintln!("skipped: PERSISTANT_TEST_REDIS_TLS_URL is not set");
        return;
    };
    let ca = std::fs::read(std::env::var("PERSISTANT_TEST_REDIS_TLS_CA").unwrap()).unwrap();
    let options = || RedisOptions::new().namespace("persistant-test:tls:");

    // No `allow_plaintext`: this is a connection the default options accept.
    let kv = RedisKv::open_with(&url, options().root_certificate(ca))
        .await
        .unwrap();
    kv.put("k", b"v".to_vec(), None).await.unwrap();
    assert_eq!(kv.get("k").await.unwrap(), Some(b"v".to_vec()));
    kv.delete("k").await.unwrap();

    // The control: the public certificate authorities did not sign this server.
    let untrusted = RedisKv::open_with(&url, options()).await;
    assert!(untrusted.is_err(), "{untrusted:?}");
}
