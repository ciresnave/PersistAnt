// SPDX-License-Identifier: MIT OR Apache-2.0
//! Time `RedisKv` and print the speed data file on stdout (`persistant_kv::speed`).
//!
//! `PERSISTANT_TEST_REDIS_URL=redis://127.0.0.1:6379 cargo run -q --release -p persistant-redis --example redis_speed > bench/redis-speed.tsv`
//!
//! `PERSISTANT_TEST_VALKEY_URL` adds a Valkey server. `PERSISTANT_SPEED_REDIS_DIGEST` and
//! `PERSISTANT_SPEED_VALKEY_DIGEST` record the image a server in a container runs from. The figures
//! include the round trip to the server and depend on its persistence settings, which are recorded
//! as `appendfsync`: set `PERSISTANT_SPEED_APPENDFSYNC` to what the servers run with.

use persistant_core::Config;
use persistant_kv::speed::{Environment, SpeedTable, Workload, run};
use persistant_redis::{RedisKv, RedisOptions};

const ITERATIONS: u32 = 100;

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let env = Environment::detect(
        "cargo run -q --release -p persistant-redis --example redis_speed > bench/redis-speed.tsv",
        None,
    );
    let fsync =
        std::env::var("PERSISTANT_SPEED_APPENDFSYNC").expect("PERSISTANT_SPEED_APPENDFSYNC");
    let mut table = SpeedTable::default();
    for (url, digest) in [
        ("PERSISTANT_TEST_REDIS_URL", "PERSISTANT_SPEED_REDIS_DIGEST"),
        (
            "PERSISTANT_TEST_VALKEY_URL",
            "PERSISTANT_SPEED_VALKEY_DIGEST",
        ),
    ] {
        let Ok(url) = std::env::var(url) else {
            continue;
        };
        let options = RedisOptions::new()
            .allow_plaintext()
            .namespace("persistant-speed:");
        let kv = RedisKv::open_with(&url, options).await.expect("open");
        let env = Environment {
            digest: std::env::var(digest).ok(),
            ..env.clone()
        };
        let cfg = Config::new().with("appendfsync", &fsync);
        table.merge(SpeedTable::from_rows(
            run(&kv, &cfg, &env, &Workload::ALL, ITERATIONS).await,
        ));
    }
    print!("{}", table.to_tsv());
}
