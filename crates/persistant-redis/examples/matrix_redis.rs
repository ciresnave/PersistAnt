// SPDX-License-Identifier: MIT OR Apache-2.0
//! Certify `RedisKv` against a real server and print the matrix file on stdout.
//!
//! `PERSISTANT_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo run -q -p persistant-redis --example matrix_redis`
//!
//! The URL is used for testing only: an unencrypted one is accepted here.

use persistant_core::{Config, Matrix};
use persistant_redis::{RedisKv, RedisOptions};

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let url = std::env::var("PERSISTANT_TEST_REDIS_URL").expect("PERSISTANT_TEST_REDIS_URL");
    let options = RedisOptions::new()
        .allow_plaintext()
        .namespace("persistant-matrix:");
    let kv = RedisKv::open_with(&url, options).await.expect("open");
    let env = Config::new()
        .with("os", std::env::consts::OS)
        .with("arch", std::env::consts::ARCH);
    let rows = persistant_kv::conformance::certify(&kv, &Config::new(), &env)
        .await
        .into_iter()
        .map(|c| c.row)
        .collect();
    print!("{}", Matrix::from_rows(rows).to_tsv());
}
