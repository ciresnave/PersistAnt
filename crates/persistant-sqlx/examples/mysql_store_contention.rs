// SPDX-License-Identifier: MIT OR Apache-2.0
//! ROADMAP row 47: "store token" (a `get`, then one `Indexed::replace` batch) on MySQL and MariaDB at
//! W = 1, 2, 4, 8 workers. Design: `bench/mysql-store-lock-design.md`. Build once per variant and
//! alternate the two binaries.
//!
//! `PERSISTANT_TEST_MYSQL_URL=mysql://... cargo run -q --release -p persistant-sqlx --features mysql --example mysql_store_contention`
//!
//! `control` is `SELECT 1` on the same pool, which no batch lock touches: it shows what the box was doing.

use persistant_kv::index::Indexed;
use persistant_kv::{KvBackend, KvOnRelational};
use persistant_relational::RelationalBackend;
use persistant_sqlx::MysqlBackend;
use std::sync::Arc;
use std::time::Instant;

const CALLS: usize = 100;
const ROUNDS: usize = 7;

fn value(i: usize) -> Vec<u8> {
    format!(r#"{{"token":{i},"pad":"{}"}}"#, "x".repeat(480)).into_bytes()
}

async fn store(kv: &KvOnRelational<MysqlBackend>, i: usize) {
    let primary = format!("tok:{i}");
    let idx = [format!("tokacc:{i}"), format!("tokuser:{}:{i}", i % 500)];
    let idx = [idx[0].as_str(), idx[1].as_str()];
    let old = kv.get(&primary).await.unwrap().expect("seeded");
    assert!(
        Indexed::new(kv)
            .replace(&primary, &old, value(i), &idx, &idx, None)
            .await
            .unwrap()
    );
}

#[tokio::main]
async fn main() {
    let url = std::env::var("PERSISTANT_TEST_MYSQL_URL").expect("set PERSISTANT_TEST_MYSQL_URL");
    let db = MysqlBackend::connect(&url).await.expect("connect");
    let version = db.version().to_string();
    let kv = Arc::new(KvOnRelational::open(db).await.expect("open"));
    for i in 0..800 {
        let primary = format!("tok:{i}");
        let idx = [format!("tokacc:{i}"), format!("tokuser:{}:{i}", i % 500)];
        kv.delete(&primary).await.unwrap();
        for k in &idx {
            kv.delete(k).await.unwrap();
        }
        assert!(
            Indexed::new(&*kv)
                .insert(
                    &primary,
                    value(i),
                    &[idx[0].as_str(), idx[1].as_str()],
                    None
                )
                .await
                .unwrap()
        );
    }
    println!("# server {version}; median of {ROUNDS} rounds, {CALLS} calls per worker per round");
    for w in [1usize, 2, 4, 8] {
        for control in [false, true] {
            let before = kv.batch_retries();
            let mut ns = Vec::new();
            for round in 0..=ROUNDS {
                let start = Instant::now();
                let tasks: Vec<_> = (0..w)
                    .map(|k| {
                        let kv = kv.clone();
                        tokio::spawn(async move {
                            for c in 0..CALLS {
                                if control {
                                    kv.backend_handle().query("SELECT 1", &[]).await.unwrap();
                                } else {
                                    store(&kv, k * CALLS + c).await;
                                }
                            }
                        })
                    })
                    .collect();
                for t in tasks {
                    t.await.unwrap();
                }
                // The first round warms the pool up.
                if round > 0 {
                    ns.push(start.elapsed().as_nanos() as f64 / (w * CALLS) as f64);
                }
            }
            ns.sort_by(f64::total_cmp);
            println!(
                "W={w}\t{}\tns_per_call={:.0}\tretries={}",
                if control { "control" } else { "store" },
                ns[ROUNDS / 2],
                kv.batch_retries() - before
            );
        }
    }
}
