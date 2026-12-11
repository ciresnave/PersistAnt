// SPDX-License-Identifier: MIT OR Apache-2.0
//! Opening with a `Secret`. None of these needs a server.

use persistant_kv::KvError;
use persistant_redis::{RedisKv, Secret};

#[tokio::test]
async fn an_unset_variable_is_named_in_the_error() {
    let secret = Secret::Env("PERSISTANT_TEST_SURELY_UNSET_REDIS_URL".to_string());
    let e = RedisKv::open_secret(&secret).await.unwrap_err();
    assert!(matches!(e, KvError::Backend(_)), "{e:?}");
    let shown = format!("{e} {e:?}");
    assert!(
        shown.contains("PERSISTANT_TEST_SURELY_UNSET_REDIS_URL"),
        "{shown}"
    );
}

#[tokio::test]
async fn the_resolved_url_is_used_and_its_password_is_not_printed() {
    // An unencrypted URL is refused only after it has been resolved and read, so this refusal
    // shows that the secret's text reached the connection code.
    let secret = Secret::literal("redis://u:hunter2@127.0.0.1:1");
    let e = RedisKv::open_secret(&secret).await.unwrap_err();
    assert!(matches!(e, KvError::Unsupported(_)), "{e:?}");
    let shown = format!("{e} {e:?} {secret:?}");
    assert!(!shown.contains("hunter2"), "{shown}");
}
