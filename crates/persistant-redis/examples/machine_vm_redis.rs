// SPDX-License-Identifier: MIT OR Apache-2.0
//! The guest side of the Redis power-cut test (`scripts/machine-durability/`): run **inside** a Linux VM
//! that the host then powers off with `Stop-VM -TurnOff`. The same writer and checker as `machine_vm`
//! (`crates/persistant-sqlx/examples/machine_vm.rs`), over `RedisKv`.
//!
//! ```text
//! machine_vm_redis write <backend> <url>            put numbered keys, print "acked N" after each put returns
//! machine_vm_redis check <backend> <url> <count>    keys 0..count must all be present with their value
//! ```
//!
//! `<backend>` is a label only (the host's `redis` or `redis-off`); what differs is the **server's**
//! configuration, set by the host before the run: `appendonly yes` with `appendfsync always` (must HOLD)
//! or `appendfsync no` (the known-bad control: Redis acknowledges before the data is on stable storage,
//! so it must LOSE keys in at least one cycle, or the run proves nothing). `<url>` is `redis://127.0.0.1:6379`.
//! The keys and values are those of `kv.durability.process` (`persistant_kv::durability`).
//!
//! Exit codes, as `machine_vm`: 0 done; 1 an acknowledged key is missing or holds another value; 2 usage or
//! cannot open; 3 a put failed; 5 `check` could not connect (retried for two minutes); 6 `check` could
//! not read (errors, not losses).

use persistant_kv::KvBackend;
use persistant_kv::durability::{Mode, key, value};
use persistant_redis::{RedisKv, RedisOptions};
use std::io::Write;
use std::process::ExitCode;
use std::time::Duration;

/// How many keys `write` tries before giving up (the host cuts power long before).
const BUDGET: u32 = 1_000_000;

/// How long `check` waits for one read before calling it unreadable.
const STALL: Duration = Duration::from_secs(60);

async fn open(url: &str, retry: bool) -> Result<RedisKv, String> {
    let tries = if retry { 120 } else { 1 };
    let mut last = String::new();
    for _ in 0..tries {
        match RedisKv::open_with(url, RedisOptions::new().allow_plaintext()).await {
            Ok(kv) => return Ok(kv),
            Err(e) => last = e.to_string(),
        }
        if retry {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
    }
    Err(last)
}

async fn write(kv: &RedisKv) -> ExitCode {
    for n in 0..BUDGET {
        if let Err(e) = kv.put(&key(Mode::Honest, n), value(n), None).await {
            eprintln!("put {n} failed: {e}");
            return ExitCode::from(3);
        }
        // The host reads this over the serial port and cuts power right after seeing it.
        println!("acked {n}");
        let _ = std::io::stdout().flush();
    }
    ExitCode::SUCCESS
}

async fn check(kv: &RedisKv, count: u32) -> ExitCode {
    // LOST only when the server answers and the answer is "absent" or another value; a read that errors or
    // does not answer is UNREADABLE and proves nothing (exit 6), exactly as in `machine_vm`.
    let mut lost = Vec::new();
    let mut unreadable: Vec<(u32, String)> = Vec::new();
    let mut held = 0_u32;
    for n in 0..count {
        match tokio::time::timeout(STALL, kv.get(&key(Mode::Honest, n))).await {
            Ok(Ok(Some(v))) if v == value(n) => held += 1,
            Ok(Ok(_)) => lost.push(n),
            Ok(Err(e)) => unreadable.push((n, e.to_string())),
            Err(_) => unreadable.push((n, format!("no answer in {STALL:?}"))),
        }
        if unreadable.len() >= 5 {
            break;
        }
    }
    if !lost.is_empty() {
        println!(
            "lost {} of {count} (held {held}, unreadable {}); first missing keys {:?}",
            lost.len(),
            unreadable.len(),
            &lost[..lost.len().min(8)]
        );
        ExitCode::from(1)
    } else if !unreadable.is_empty() {
        println!(
            "unreadable: {} errors at keys {:?}, stopped there (held {held} of {count}, none proven lost); first error: {}",
            unreadable.len(),
            unreadable.iter().map(|(n, _)| *n).collect::<Vec<_>>(),
            unreadable[0].1
        );
        ExitCode::from(6)
    } else {
        println!("held {count}");
        ExitCode::SUCCESS
    }
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let usage = "usage: machine_vm_redis write <backend> <url> | check <backend> <url> <count>";
    let (Some(mode), Some(_backend), Some(url)) = (args.get(1), args.get(2), args.get(3)) else {
        eprintln!("{usage}");
        return ExitCode::from(2);
    };
    match mode.as_str() {
        "write" => match open(url, false).await {
            Ok(kv) => write(&kv).await,
            Err(e) => {
                eprintln!("cannot open {url}: {e}");
                ExitCode::from(2)
            }
        },
        "check" => {
            let Some(count) = args.get(4).and_then(|c| c.parse::<u32>().ok()) else {
                eprintln!("{usage}");
                return ExitCode::from(2);
            };
            match open(url, true).await {
                Ok(kv) => check(&kv, count).await,
                Err(e) => {
                    eprintln!("cannot connect to {url}: {e}");
                    ExitCode::from(5)
                }
            }
        }
        _ => {
            eprintln!("{usage}");
            ExitCode::from(2)
        }
    }
}
