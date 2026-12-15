// SPDX-License-Identifier: MIT OR Apache-2.0
//! The guest side of the `blob.durable` power-loss test (`scripts/machine-durability/`): run **inside**
//! a Linux VM that the host then powers off with `Stop-VM -TurnOff`. The blob counterpart of
//! `machine_vm` (the kv test); same protocol, same exit codes.
//!
//! ```text
//! machine_vm_blob write <backend> <dir>           put numbered files, print "acked N" after each put returns
//! machine_vm_blob check <backend> <dir> <count>   files 0..count must all be present with their value
//! machine_vm_blob row backend=<b> cycles=N held=N errors=N acked=N synced_cycles=N synced_held=N
//!                     unsynced_cycles=N unsynced_lost=N
//!                                                 print the matrix row for what the host measured
//! ```
//!
//! `<backend>` is
//!
//! - `opendal-fs`: `OpendalBlob::fs` (no scratch directory), `write`: **the target**.
//! - `opendal-fs-atomic`: `OpendalBlob::fs` with `atomic_write_dir` (a directory next to `<dir>`),
//!   `replace_atomic`: the target's other write path.
//! - `opendal-fs-create`: `OpendalBlob::fs` with `atomic_write_dir` and `sync_directories()`,
//!   `create_exclusive` of keys in new subdirectories (ROADMAP row 33). Measured.
//! - `opendal-fs-sync-write`, `opendal-fs-sync-replace`, `opendal-fs-sync-delete`: the same store as
//!   `opendal-fs-create` (`atomic_write_dir` and `sync_directories()`, keys in new subdirectories) cut
//!   during `write`, `replace_atomic` and `delete`. For `delete` each file is first written (not
//!   counted), then deleted, and the acknowledgement is the delete's: `check` wants the file ABSENT.
//!   Measured, as `opendal-fs-create` is.
//! - `opendal-fs-sync-append`: the same store cut during `append`: every 20 records go to one new file
//!   in new subdirectories, so both the append that creates a file and the appends to an existing one
//!   are cut. `check` wants every acknowledged record whole at its place in its file. Measured.
//! - `opendal-fs-sync-kv`: the key-value store (`KvOnBlob`) over that same store, cut during `put`.
//!   The keys are long enough that every put makes new directories. Measured
//!   (`kv.durability.machine`).
//! - `std-synced`: **the positive control**: write a temp file, `fsync` it, rename it, `fsync` the
//!   parent directory. It must HOLD every acknowledged file, or the harness cannot show a pass.
//! - `std-unsynced`: **the known-bad control**: a plain `std::fs::write`, no sync of any kind, with the
//!   guest's dirty-page timers raised. It must LOSE files, or the harness cannot show a loss.
//!
//! Exit codes: 0 done; 1 an acknowledged file is missing or holds another value; 2 usage or cannot
//! open; 3 a put failed; 6 `check` could not read (errors, not losses).

use persistant_blob::BlobBackend;
use persistant_kv::durability::value;
use persistant_kv::{KvBackend, KvOnBlob};
use persistant_opendal::OpendalBlob;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// How many files `write` tries before giving up (the host cuts power long before).
const BUDGET: u32 = 1_000_000;

fn name(n: u32) -> String {
    format!("blob-{n:06}")
}

/// `create_exclusive`'s keys: a new two-level directory every 20 files, so the cut also tests that
/// the directory entries leading to a key survive, not only the key's own.
fn nested(n: u32) -> String {
    let d = n / 20;
    format!("d{d:05}/e/{}", name(n))
}

/// The records one `append` file takes, and the file the `n`th record goes to (with its offset).
const PER_FILE: u32 = 20;

fn appended(n: u32) -> (String, usize) {
    let key = nested(n / PER_FILE * PER_FILE);
    (key, (n % PER_FILE) as usize * value(n).len())
}

/// The `n`th key-value key: 56 bytes, so the hex layout puts it two directories down, the first
/// new every 20 keys and the second new for every key.
fn kv_key(n: u32) -> String {
    format!("{:050}{n:06}", n / PER_FILE)
}

/// What `Store::Sync` does for each number.
#[derive(Clone, Copy)]
enum Op {
    Write,
    Replace,
    Delete,
    Append,
}

/// The store the commands run on.
enum Store {
    Opendal(OpendalBlob, bool),
    Create(OpendalBlob),
    Sync(OpendalBlob, Op),
    Kv(KvOnBlob<OpendalBlob>),
    Std(PathBuf, bool),
}

/// `OpendalBlob::fs` with a scratch directory next to `dir`.
fn with_scratch(dir: &Path) -> Result<OpendalBlob, String> {
    let scratch = dir.with_extension("scratch");
    std::fs::create_dir_all(&scratch).map_err(|e| format!("create {}: {e}", scratch.display()))?;
    OpendalBlob::fs(dir, Some(&scratch)).map_err(|e| format!("{e:?}"))
}

impl Store {
    fn open(backend: &str, dir: &Path) -> Result<Store, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("create {}: {e}", dir.display()))?;
        match backend {
            "opendal-fs" => OpendalBlob::fs(dir, None)
                .map(|b| Store::Opendal(b, false))
                .map_err(|e| format!("{e:?}")),
            "opendal-fs-atomic" => with_scratch(dir).map(|b| Store::Opendal(b, true)),
            "opendal-fs-create" => with_scratch(dir).map(|b| Store::Create(b.sync_directories())),
            "opendal-fs-sync-write" => {
                with_scratch(dir).map(|b| Store::Sync(b.sync_directories(), Op::Write))
            }
            "opendal-fs-sync-replace" => {
                with_scratch(dir).map(|b| Store::Sync(b.sync_directories(), Op::Replace))
            }
            "opendal-fs-sync-delete" => {
                with_scratch(dir).map(|b| Store::Sync(b.sync_directories(), Op::Delete))
            }
            "opendal-fs-sync-append" => {
                with_scratch(dir).map(|b| Store::Sync(b.sync_directories(), Op::Append))
            }
            "opendal-fs-sync-kv" => {
                with_scratch(dir).map(|b| Store::Kv(KvOnBlob::new(b.sync_directories())))
            }
            "std-synced" => Ok(Store::Std(dir.to_path_buf(), true)),
            "std-unsynced" => Ok(Store::Std(dir.to_path_buf(), false)),
            other => Err(format!("unknown backend {other}")),
        }
    }

    async fn put(&self, n: u32) -> Result<(), String> {
        match self {
            Store::Opendal(b, atomic) => {
                let r = if *atomic {
                    b.replace_atomic(&name(n), value(n)).await
                } else {
                    b.write(&name(n), value(n)).await
                };
                r.map_err(|e| format!("{e:?}"))
            }
            Store::Create(b) => match b.create_exclusive(&nested(n), value(n)).await {
                Ok(true) => Ok(()),
                Ok(false) => Err(format!("{} was already there", nested(n))),
                Err(e) => Err(format!("{e:?}")),
            },
            Store::Sync(b, op) => {
                let key = nested(n);
                let r = match op {
                    Op::Write => b.write(&key, value(n)).await,
                    Op::Replace => b.replace_atomic(&key, value(n)).await,
                    Op::Delete => {
                        // The file the delete will remove: written first, and not what is measured.
                        b.write(&key, value(n))
                            .await
                            .map_err(|e| format!("{e:?}"))?;
                        b.delete(&key).await
                    }
                    Op::Append => b.append(&appended(n).0, value(n)).await,
                };
                r.map_err(|e| format!("{e:?}"))
            }
            Store::Kv(kv) => kv
                .put(&kv_key(n), value(n), None)
                .await
                .map_err(|e| format!("{e:?}")),
            Store::Std(dir, synced) => {
                let path = dir.join(name(n));
                if !synced {
                    return std::fs::write(&path, value(n)).map_err(|e| e.to_string());
                }
                let tmp = dir.join(format!("{}.tmp", name(n)));
                let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
                f.write_all(&value(n)).map_err(|e| e.to_string())?;
                f.sync_all().map_err(|e| e.to_string())?;
                drop(f);
                std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
                // The parent directory entry is what the rename changed.
                sync_dir(dir).map_err(|e| e.to_string())
            }
        }
    }

    async fn get(&self, n: u32) -> Result<Option<Vec<u8>>, String> {
        match self {
            Store::Opendal(b, _) => b.read(&name(n)).await.map_err(|e| format!("{e:?}")),
            Store::Sync(b, Op::Append) => {
                let (key, at) = appended(n);
                let file = b.read(&key).await.map_err(|e| format!("{e:?}"))?;
                // A file too short to hold the record (or torn in it) has lost it.
                Ok(file.and_then(|f| f.get(at..at + value(n).len()).map(<[u8]>::to_vec)))
            }
            Store::Create(b) | Store::Sync(b, _) => {
                b.read(&nested(n)).await.map_err(|e| format!("{e:?}"))
            }
            Store::Kv(kv) => kv.get(&kv_key(n)).await.map_err(|e| format!("{e:?}")),
            Store::Std(dir, _) => match std::fs::read(dir.join(name(n))) {
                Ok(v) => Ok(Some(v)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e.to_string()),
            },
        }
    }
}

/// The control's own directory flush, written out here rather than borrowed from the library under
/// test.
fn sync_dir(dir: &Path) -> std::io::Result<()> {
    let mut o = std::fs::OpenOptions::new();
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        // FILE_FLAG_BACKUP_SEMANTICS opens a directory; FlushFileBuffers needs write access.
        o.write(true).custom_flags(0x0200_0000);
    }
    #[cfg(not(windows))]
    o.read(true);
    o.open(dir)?.sync_all()
}

async fn write(store: &Store) -> ExitCode {
    for n in 0..BUDGET {
        if let Err(e) = store.put(n).await {
            eprintln!("put {n} failed: {e}");
            return ExitCode::from(3);
        }
        // The host reads this over the serial port and cuts power right after seeing it.
        println!("acked {n}");
        let _ = std::io::stdout().flush();
    }
    ExitCode::SUCCESS
}

async fn check(store: &Store, count: u32) -> ExitCode {
    // LOST only when the store answers and the answer is "absent" or another value (an empty or torn
    // file included); a read that errors is UNREADABLE and proves nothing either way (exit 6).
    let mut lost = Vec::new();
    let mut unreadable: Vec<(u32, String)> = Vec::new();
    let mut held = 0_u32;
    for n in 0..count {
        let deleted = matches!(store, Store::Sync(_, Op::Delete));
        match store.get(n).await {
            // An acknowledged delete must stay done: the file must still be absent.
            Ok(None) if deleted => held += 1,
            Ok(Some(v)) if !deleted && v == value(n) => held += 1,
            Ok(_) => lost.push(n),
            Err(e) => unreadable.push((n, e)),
        }
        if unreadable.len() >= 5 {
            break;
        }
    }
    if !lost.is_empty() {
        println!(
            "lost {} of {count} (held {held}, unreadable {}); first missing files {:?}",
            lost.len(),
            unreadable.len(),
            &lost[..lost.len().min(8)]
        );
        ExitCode::from(1)
    } else if !unreadable.is_empty() {
        println!(
            "unreadable: {} errors at files {:?} (held {held} of {count}, none proven lost); first error: {}",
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

/// `row key=value ...`: the host measured; this prints the matrix row (or nothing, if nothing was
/// measured) through the same function the matrix test checks. Exit 2 on a bad argument.
fn row(args: &[String]) -> ExitCode {
    let get = |k: &str| {
        args.iter()
            .find_map(|a| a.strip_prefix(&format!("{k}=")))
            .map(str::to_string)
    };
    let num = |k: &str| get(k).and_then(|v| v.parse::<u32>().ok());
    let (Some(backend), Some(cycles), Some(held), Some(errors), Some(acked)) = (
        get("backend"),
        num("cycles"),
        num("held"),
        num("errors"),
        num("acked"),
    ) else {
        eprintln!("row: backend, cycles, held, errors and acked are required");
        return ExitCode::from(2);
    };
    let (Some(synced_cycles), Some(synced_held), Some(unsynced_cycles), Some(unsynced_lost)) = (
        num("synced_cycles"),
        num("synced_held"),
        num("unsynced_cycles"),
        num("unsynced_lost"),
    ) else {
        eprintln!("row: the control counts are required");
        return ExitCode::from(2);
    };
    let m = persistant_opendal::machine::Measured {
        backend,
        cycles,
        held,
        errors,
        acked,
        synced_cycles,
        synced_held,
        unsynced_cycles,
        unsynced_lost,
    };
    if let Some(r) = persistant_opendal::machine::blob_durable_row(&m, opendal::raw::VERSION) {
        // Rows only: the host writes the file's header and joins the backends.
        print!("{}", persistant_core::Matrix::from_rows(vec![r]).to_tsv());
    }
    ExitCode::SUCCESS
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.first().map(String::as_str) == Some("row") {
        return row(&a[1..]);
    }
    let usage = "usage: machine_vm_blob <write|check> <backend> <dir> [count]";
    let (Some(cmd), Some(backend), Some(dir)) = (a.first(), a.get(1), a.get(2)) else {
        eprintln!("{usage}");
        return ExitCode::from(2);
    };
    let count = a.get(3).and_then(|c| c.parse().ok()).unwrap_or(0);
    if !(cmd == "write" || (cmd == "check" && count > 0)) {
        eprintln!("{usage}");
        return ExitCode::from(2);
    }
    let store = match Store::open(backend, Path::new(dir)) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot open {backend} at {dir}: {e}");
            return ExitCode::from(2);
        }
    };
    if cmd == "write" {
        write(&store).await
    } else {
        check(&store, count).await
    }
}
