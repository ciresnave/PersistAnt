// SPDX-License-Identifier: MIT OR Apache-2.0
//! Stage 3 of backend benchmarking: **speed**, as data, with the environment recorded.
//!
//! Rules this module is built around:
//!
//! - **Speed ranks only what passes the contract.** [`run`] first asks [`contract::check`] for the
//!   leaf each workload depends on. A backend that fails it gets an [`Outcome::Excluded`] row with
//!   the reason: it is listed, never given a number, never ranked.
//! - **No constant rankings.** A [`SpeedRow`] carries its [`Environment`] (machine, OS, architecture,
//!   date, the server's image digest if the caller has one) and the command that re-runs it.
//!   [`compare`] orders backends only *within one environment*; rows from different machines are
//!   never put in one list.
//! - **Results are data files.** [`SpeedTable`] reads and writes a tab-separated file, one row per
//!   `(workload, backend, config, environment)`, like the capability matrix.
//!
//! Timing is wall-clock, one operation at a time, from the caller's side of the trait (so a network
//! database includes its round trip, which is the cost a consumer pays). Percentiles are nearest-rank.
//! A figure is a measurement of that run on that machine, not a property of the backend.

use crate::conformance::Leaf;
use crate::contract::{self, Eligibility};
use crate::{BatchOp, KvBackend};
use persistant_core::{Config, Reason};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;
use tokio::sync::Barrier;
use tokio::task::JoinSet;

/// One thing worth timing, with the contract leaf it depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum Workload {
    /// `put` of a 256-byte value (or the size given to [`run_sized`]) to a fresh key.
    Put,
    /// `get` of one present key.
    Get,
    /// `put_if_absent` of a fresh key (the claim succeeds).
    PutIfAbsent,
    /// `compare_and_swap` of one key, each swap expecting the last value.
    CompareAndSwap,
    /// `batch` of two `Put`s guarded by a `Require`-absent on a fresh key.
    Batch,
    /// `ordered_scan` pages of 50 keys over 100 keys.
    OrderedScan,
    /// `ordered_scan_values` pages of 50 entries over 100 keys.
    ScanValues,
}

impl Workload {
    /// Every workload.
    pub const ALL: [Workload; 7] = [
        Workload::Put,
        Workload::Get,
        Workload::PutIfAbsent,
        Workload::CompareAndSwap,
        Workload::Batch,
        Workload::OrderedScan,
        Workload::ScanValues,
    ];

    /// The id used in data files.
    pub fn id(self) -> &'static str {
        match self {
            Workload::Put => "speed.kv.put",
            Workload::Get => "speed.kv.get",
            Workload::PutIfAbsent => "speed.kv.put_if_absent",
            Workload::CompareAndSwap => "speed.kv.compare_and_swap",
            Workload::Batch => "speed.kv.batch",
            Workload::OrderedScan => "speed.kv.ordered_scan",
            Workload::ScanValues => "speed.kv.ordered_scan_values",
        }
    }

    /// The id of this workload at `value_bytes`-byte values. The default size
    /// ([`DEFAULT_VALUE_BYTES`]) keeps the plain [`id`](Workload::id), so existing data files stay
    /// valid; any other size gets a `.v<bytes>` suffix. The size is part of the id, so [`compare`]
    /// never ranks backends measured at different sizes in one list.
    pub fn id_at(self, value_bytes: usize) -> String {
        if value_bytes == DEFAULT_VALUE_BYTES {
            self.id().to_string()
        } else {
            format!("{}.v{value_bytes}", self.id())
        }
    }

    /// The id at `value_bytes`-byte values with `tasks` concurrent tasks: [`id_at`](Workload::id_at),
    /// plus `.c<tasks>` when more than one task runs. One task keeps the id of the lone-caller run.
    pub fn id_with(self, value_bytes: usize, tasks: usize) -> String {
        if tasks > 1 {
            format!("{}.c{tasks}", self.id_at(value_bytes))
        } else {
            self.id_at(value_bytes)
        }
    }

    /// The contract leaf the workload needs: no pass, no number.
    pub fn required(self) -> Leaf {
        match self {
            Workload::Put => Leaf::Put,
            Workload::Get => Leaf::Get,
            Workload::PutIfAbsent => Leaf::PutIfAbsent,
            Workload::CompareAndSwap => Leaf::CompareAndSwap,
            Workload::Batch => Leaf::BatchRollback,
            Workload::OrderedScan => Leaf::OrderedScan,
            Workload::ScanValues => Leaf::ScanValues,
        }
    }
}

pub use persistant_core::bench::{
    Comparison, Environment, Left, Outcome, Position, Profile, Ranked,
    SpeedParseError as ParseError, SpeedRow, SpeedTable, Stats, compare, compare_across,
    host_snapshot,
};

/// The value size, in bytes, [`run`] times with.
pub const DEFAULT_VALUE_BYTES: usize = 256;

/// Time `workloads` on `target`, `iterations` operations each, with [`DEFAULT_VALUE_BYTES`]-byte
/// values. A workload whose leaf the target does not pass gets an excluded row and no timing.
pub async fn run<K: KvBackend>(
    target: &K,
    config: &Config,
    env: &Environment,
    workloads: &[Workload],
    iterations: u32,
) -> Vec<SpeedRow> {
    run_sized(
        target,
        config,
        env,
        workloads,
        iterations,
        DEFAULT_VALUE_BYTES,
    )
    .await
}

/// [`run`] with `value_bytes`-byte values (at least 1). Rows carry [`Workload::id_at`], so each size
/// is its own workload in the data file.
pub async fn run_sized<K: KvBackend>(
    target: &K,
    config: &Config,
    env: &Environment,
    workloads: &[Workload],
    iterations: u32,
    value_bytes: usize,
) -> Vec<SpeedRow> {
    let value_bytes = value_bytes.max(1);
    let mut out = Vec::with_capacity(workloads.len());
    for w in workloads.iter().copied() {
        let leaf = w.required();
        let outcome = match contract::check(target, &[leaf]).await {
            Eligibility::Eligible => match time(target, w, iterations, value_bytes).await {
                Ok(Some(s)) => Outcome::Measured(s),
                Ok(None) => Outcome::Excluded {
                    leaf: leaf.id().to_string(),
                    reason: Reason::Untested,
                    note: "no operations were timed".to_string(),
                },
                Err(e) => Outcome::Excluded {
                    leaf: leaf.id().to_string(),
                    reason: Reason::Missing,
                    note: format!("the workload failed on a backend that passed the leaf: {e}"),
                },
            },
            Eligibility::Excluded(ex) => {
                let e = &ex[0];
                Outcome::Excluded {
                    leaf: e.leaf.id().to_string(),
                    reason: e.reason,
                    note: e.note.clone(),
                }
            }
        };
        out.push(SpeedRow {
            workload: w.id_at(value_bytes),
            backend: target.backend().to_string(),
            version: target.version().to_string(),
            config: config.clone(),
            env: env.clone(),
            outcome,
        });
    }
    out
}

/// [`run_sized`] with `tasks` tasks hitting `target` at once, `ops_per_task` operations each (so
/// `tasks * ops_per_task` samples per workload). This changes what is measured: a figure here is the
/// per-operation latency *under that load* and the aggregate throughput, not the latency of a lone
/// caller, so it is its own workload in the data file (`speed.kv.put.c8`; with a non-default size,
/// `speed.kv.put.v4096.c8`). One task is exactly [`run_sized`].
///
/// - **No two tasks share a key** (each has its own prefix), so this measures what the backend does
///   with concurrent callers, not how it resolves a conflict.
/// - Every task finishes its setup, then all start together; `ops_per_sec` is the total operations over
///   the wall-clock time from the first start to the last finish (not the sum of operation times).
/// - `probe` describes the host (load, available RAM; see [`host_snapshot`]). It is called before
///   and after each workload, outside the timed region, and the pair is recorded in the row's
///   environment so a figure taken on a busy machine says so.
///
/// Only meaningful on a machine otherwise idle: it is a benchmark of the machine as much as the backend.
#[allow(
    clippy::too_many_arguments,
    reason = "a benchmark entry point whose knobs (workload, bounds, concurrency, durations) are independent and read at the call site"
)]
pub async fn run_concurrent<K: KvBackend + 'static>(
    target: Arc<K>,
    config: &Config,
    env: &Environment,
    workloads: &[Workload],
    ops_per_task: u32,
    tasks: usize,
    value_bytes: usize,
    probe: &dyn Fn() -> String,
) -> Vec<SpeedRow> {
    let tasks = tasks.max(1);
    let value_bytes = value_bytes.max(1);
    let mut out = Vec::with_capacity(workloads.len());
    for w in workloads.iter().copied() {
        let leaf = w.required();
        let before = probe();
        let outcome = match contract::check(target.as_ref(), &[leaf]).await {
            Eligibility::Eligible => {
                match time_concurrent(&target, w, ops_per_task, value_bytes, tasks).await {
                    Ok(Some(s)) => Outcome::Measured(s),
                    Ok(None) => Outcome::Excluded {
                        leaf: leaf.id().to_string(),
                        reason: Reason::Untested,
                        note: "no operations were timed".to_string(),
                    },
                    Err(e) => Outcome::Excluded {
                        leaf: leaf.id().to_string(),
                        reason: Reason::Missing,
                        note: format!("the workload failed on a backend that passed the leaf: {e}"),
                    },
                }
            }
            Eligibility::Excluded(ex) => {
                let e = &ex[0];
                Outcome::Excluded {
                    leaf: e.leaf.id().to_string(),
                    reason: e.reason,
                    note: e.note.clone(),
                }
            }
        };
        let after = probe();
        let mut env = env.clone();
        env.host = Some(format!("start[{before}] end[{after}]"));
        out.push(SpeedRow {
            workload: w.id_with(value_bytes, tasks),
            backend: target.backend().to_string(),
            version: target.version().to_string(),
            config: config.clone(),
            env,
            outcome,
        });
    }
    out
}

async fn time_concurrent<K: KvBackend + 'static>(
    b: &Arc<K>,
    w: Workload,
    ops_per_task: u32,
    value_bytes: usize,
    tasks: usize,
) -> Result<Option<Stats>, crate::KvError> {
    let gate = Arc::new(Barrier::new(tasks));
    let mut set = JoinSet::new();
    for t in 0..tasks {
        let (b, gate) = (Arc::clone(b), Arc::clone(&gate));
        set.spawn(async move {
            let base = format!("persistant-speed/{}/t{t}/", w.id());
            let passed = AtomicBool::new(false);
            let run = drive(
                b.as_ref(),
                w,
                ops_per_task,
                value_bytes,
                &base,
                Some(&gate),
                &passed,
            )
            .await;
            match run {
                Ok(r) => {
                    cleanup(b.as_ref(), &r.keys).await;
                    Ok(r)
                }
                Err(e) => {
                    // A task that failed in setup still owes the others its place at the gate, or
                    // they would wait for it forever.
                    if !passed.load(Ordering::SeqCst) {
                        gate.wait().await;
                    }
                    Err(e)
                }
            }
        });
    }
    let mut samples = Vec::new();
    let mut window: Option<(Instant, Instant)> = None;
    let mut failure = None;
    while let Some(joined) = set.join_next().await {
        match joined {
            Ok(Ok(r)) => {
                samples.extend(r.samples);
                window = Some(match window {
                    None => (r.start, r.end),
                    Some((s, e)) => (s.min(r.start), e.max(r.end)),
                });
            }
            Ok(Err(e)) => failure = failure.or(Some(e)),
            Err(e) => {
                failure = failure.or(Some(crate::KvError::Backend(format!("task failed: {e}"))));
            }
        }
    }
    if let Some(e) = failure {
        return Err(e);
    }
    let total = samples.len() as u64;
    let Some(mut stats) = Stats::from_samples(samples) else {
        return Ok(None);
    };
    if let Some((start, end)) = window {
        let wall = u64::try_from(end.duration_since(start).as_nanos()).unwrap_or(u64::MAX);
        stats.ops_per_sec = total
            .saturating_mul(1_000_000_000)
            .checked_div(wall)
            .unwrap_or(0);
    }
    Ok(Some(stats))
}

async fn cleanup<K: KvBackend>(b: &K, keys: &[String]) {
    for k in keys {
        let _ = b.delete(k).await; // best effort: leave a shared target as found
    }
}

/// What one task did: the operation durations, the keys to clean up, and when its timed loop ran.
struct Driven {
    samples: Vec<u64>,
    keys: Vec<String>,
    start: Instant,
    end: Instant,
}

async fn time<K: KvBackend>(
    b: &K,
    w: Workload,
    iterations: u32,
    value_bytes: usize,
) -> Result<Option<Stats>, crate::KvError> {
    let base = format!("persistant-speed/{}/", w.id());
    let passed = AtomicBool::new(false);
    let run = drive(b, w, iterations, value_bytes, &base, None, &passed).await?;
    cleanup(b, &run.keys).await;
    Ok(Stats::from_samples(run.samples))
}

/// One task's setup, then (after `gate`, when given) its timed loop. `passed` is set just before the
/// task waits at the gate, so a caller can tell a setup failure from a failure in the loop.
async fn drive<K: KvBackend>(
    b: &K,
    w: Workload,
    iterations: u32,
    value_bytes: usize,
    base: &str,
    gate: Option<&Barrier>,
    passed: &AtomicBool,
) -> Result<Driven, crate::KvError> {
    let base = base.to_string();
    let value = vec![0x5A_u8; value_bytes];
    let mut us: Vec<u64> = Vec::with_capacity(iterations as usize);
    let mut keys: Vec<String> = Vec::new();
    macro_rules! timed {
        ($e:expr) => {{
            let t = Instant::now();
            let r = $e;
            us.push(u64::try_from(t.elapsed().as_nanos()).unwrap_or(u64::MAX));
            r
        }};
    }
    let start: Instant;
    // Called once, after setup and before the timed loop: wait for the other tasks, then start the clock.
    macro_rules! gate {
        () => {{
            passed.store(true, Ordering::SeqCst);
            if let Some(g) = gate {
                g.wait().await;
            }
            start = Instant::now();
        }};
    }
    match w {
        Workload::Put | Workload::PutIfAbsent | Workload::Batch => {
            gate!();
            for i in 0..iterations {
                let k = format!("{base}{i:08}");
                keys.push(k.clone());
                match w {
                    Workload::Put => timed!(b.put(&k, value.clone(), None).await?),
                    Workload::PutIfAbsent => {
                        let won = timed!(b.put_if_absent(&k, value.clone(), None).await?);
                        if !won {
                            return Err(crate::KvError::Backend(
                                "put_if_absent on a fresh key did not store".to_string(),
                            ));
                        }
                    }
                    _ => {
                        let second = format!("{k}b");
                        keys.push(second.clone());
                        let applied = timed!(
                            b.batch(&[
                                BatchOp::require(&k, None),
                                BatchOp::put(&k, value.clone()),
                                BatchOp::put(&second, value.clone()),
                            ])
                            .await?
                        );
                        if !applied {
                            return Err(crate::KvError::Backend(
                                "a batch guarded by Require-absent on a fresh key was refused"
                                    .to_string(),
                            ));
                        }
                    }
                }
            }
        }
        Workload::Get => {
            let k = format!("{base}k");
            keys.push(k.clone());
            b.put(&k, value.clone(), None).await?;
            gate!();
            for _ in 0..iterations {
                timed!(b.get(&k).await?);
            }
        }
        Workload::CompareAndSwap => {
            let k = format!("{base}k");
            keys.push(k.clone());
            let mut cur = value.clone();
            b.put(&k, cur.clone(), None).await?;
            gate!();
            for i in 0..iterations {
                let mut next = value.clone();
                next[0] = (i % 251) as u8 + 1;
                let swapped = timed!(b.compare_and_swap(&k, &cur, next.clone(), None).await?);
                if !swapped {
                    return Err(crate::KvError::Backend(
                        "a swap expecting the current value was refused".to_string(),
                    ));
                }
                cur = next;
            }
        }
        Workload::OrderedScan | Workload::ScanValues => {
            for i in 0..100 {
                let k = format!("{base}{i:04}");
                keys.push(k.clone());
                b.put(&k, value.clone(), None).await?;
            }
            gate!();
            for _ in 0..iterations {
                if w == Workload::OrderedScan {
                    timed!(b.ordered_scan(&base, None, 50).await?);
                } else {
                    timed!(b.ordered_scan_values(&base, None, 50).await?);
                }
            }
        }
    }
    let end = Instant::now();
    Ok(Driven {
        samples: us,
        keys,
        start,
        end,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Defect, KvOnBlob, MemoryKv};
    use persistant_blob::MemoryBlob;

    fn env(machine: &str) -> Environment {
        Environment {
            machine: machine.to_string(),
            os: "linux".to_string(),
            arch: "x86_64".to_string(),
            date: "2026-10-16".to_string(),
            digest: Some("sha256:abc".to_string()),
            rerun: "cargo run --example speed".to_string(),
            host: None,
        }
    }

    #[tokio::test]
    async fn a_correct_backend_is_measured_for_every_workload_and_the_file_round_trips() {
        let e = Environment::detect("cargo run --example speed", None);
        let rows = run(&MemoryKv::new(), &Config::new(), &e, &Workload::ALL, 20).await;
        assert_eq!(rows.len(), Workload::ALL.len());
        for r in &rows {
            let Outcome::Measured(s) = &r.outcome else {
                panic!("{}: {:?}", r.workload, r.outcome)
            };
            assert_eq!(s.n, 20);
            assert!(s.p50_ns <= s.p95_ns && s.p95_ns <= s.p99_ns && s.p99_ns <= s.max_ns);
        }
        let t = SpeedTable::from_rows(rows);
        assert_eq!(SpeedTable::parse(&t.to_tsv()).unwrap(), t);
    }

    #[tokio::test]
    async fn value_size_is_part_of_the_workload_id_and_never_shares_a_ranking() {
        let e = env("m");
        let kv = MemoryKv::new();
        let small = run_sized(&kv, &Config::new(), &e, &[Workload::Put], 5, 64).await;
        let default = run(&kv, &Config::new(), &e, &[Workload::Put], 5).await;
        let big = run_sized(&kv, &Config::new(), &e, &[Workload::Put], 5, 4096).await;
        assert_eq!(default[0].workload, "speed.kv.put");
        assert_eq!(small[0].workload, "speed.kv.put.v64");
        assert_eq!(big[0].workload, "speed.kv.put.v4096");
        let mut rows = small;
        rows.extend(default);
        rows.extend(big);
        let t = SpeedTable::from_rows(rows);
        let cmp = compare(&t);
        // Control: one backend at one size is one comparison; three sizes are three.
        assert_eq!(cmp.len(), 3);
        assert!(cmp.iter().all(|c| c.ranked.len() == 1));
        assert_eq!(SpeedTable::parse(&t.to_tsv()).unwrap(), t);
    }

    #[tokio::test]
    async fn concurrent_runs_are_their_own_workload_and_record_the_host() {
        let e = env("m");
        let kv = Arc::new(MemoryKv::new());
        let probe = || "cpu_load_pct:3,ram_available_mb:1000".to_string();
        let one = run_concurrent(
            kv.clone(),
            &Config::new(),
            &e,
            &[Workload::Put],
            5,
            1,
            256,
            &probe,
        )
        .await;
        let many = run_concurrent(
            kv.clone(),
            &Config::new(),
            &e,
            &Workload::ALL,
            10,
            4,
            256,
            &probe,
        )
        .await;
        // One task is the lone-caller id; four tasks are a different workload.
        assert_eq!(one[0].workload, "speed.kv.put");
        assert_eq!(many[0].workload, "speed.kv.put.c4");
        assert_eq!(Workload::Put.id_with(4096, 8), "speed.kv.put.v4096.c8");
        assert_eq!(many.len(), Workload::ALL.len());
        for r in &many {
            let Outcome::Measured(s) = &r.outcome else {
                panic!("{}: {:?}", r.workload, r.outcome)
            };
            assert_eq!(
                s.n, 40,
                "{}: every task's operations are sampled",
                r.workload
            );
            assert!(s.ops_per_sec > 0);
            let host = r.env.host.as_deref().unwrap();
            assert_eq!(
                host,
                "start[cpu_load_pct:3,ram_available_mb:1000] end[cpu_load_pct:3,ram_available_mb:1000]"
            );
        }
        // The host facts survive the data file, and the tasks left nothing behind.
        let t = SpeedTable::from_rows(many);
        assert_eq!(SpeedTable::parse(&t.to_tsv()).unwrap(), t);
        assert!(
            kv.get("persistant-speed/speed.kv.put/t0/00000000")
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn a_backend_that_fails_the_contract_gets_no_number() {
        // No batch on a blob store: excluded as Missing, not timed.
        let e = env("m");
        let kv = KvOnBlob::new(MemoryBlob::new());
        let rows = run(
            &kv,
            &Config::new(),
            &e,
            &[Workload::Put, Workload::Batch],
            5,
        )
        .await;
        assert!(matches!(rows[0].outcome, Outcome::Measured(_)));
        assert!(
            matches!(
                &rows[1].outcome,
                Outcome::Excluded {
                    reason: Reason::Missing,
                    ..
                }
            ),
            "{:?}",
            rows[1].outcome
        );
        // A backend that loses puts is Wrong for put, whatever its speed.
        let lossy = MemoryKv::with_defect(Defect::PutIsLost);
        let rows = run(&lossy, &Config::new(), &e, &[Workload::Put], 5).await;
        assert!(matches!(
            &rows[0].outcome,
            Outcome::Excluded {
                reason: Reason::Wrong,
                ..
            }
        ));
        // Control: the same workload on a correct backend is measured.
        let rows = run(&MemoryKv::new(), &Config::new(), &e, &[Workload::Put], 5).await;
        assert!(matches!(rows[0].outcome, Outcome::Measured(_)));
    }
}

#[cfg(test)]
mod mutation_survivor_tests {
    use super::*;
    use crate::stats::Instrumented;
    use crate::{Faulty, KvError, MemoryKv};

    fn env() -> Environment {
        Environment::detect("cargo test", None)
    }

    /// How many calls of `op` the leaf's own eligibility check makes (the part of the count that is
    /// not the timed loop).
    async fn contract_calls(w: Workload, op: &'static str) -> u64 {
        let kv = MemoryKv::new();
        let ix = Instrumented::new(&kv);
        let _ = contract::check(&ix, &[w.required()]).await;
        ix.counts().get(op).map_or(0, |c| c.calls)
    }

    #[tokio::test]
    async fn each_workload_times_its_own_operation() {
        for (w, op, other) in [
            (Workload::PutIfAbsent, "put_if_absent", "batch"),
            (Workload::OrderedScan, "ordered_scan", "ordered_scan_values"),
            (Workload::ScanValues, "ordered_scan_values", "ordered_scan"),
            (Workload::Batch, "batch", "put_if_absent"),
        ] {
            let before = contract_calls(w, op).await;
            let before_other = contract_calls(w, other).await;
            let kv = MemoryKv::new();
            let ix = Instrumented::new(&kv);
            let rows = run(&ix, &Config::new(), &env(), &[w], 7).await;
            assert!(matches!(rows[0].outcome, Outcome::Measured(_)), "{w:?}");
            let counts = ix.counts();
            let calls = |o: &str| counts.get(o).map_or(0, |c| c.calls);
            assert_eq!(
                calls(op),
                before + 7,
                "{w:?} times `{op}` once per iteration"
            );
            assert_eq!(calls(other), before_other, "{w:?} must not time `{other}`");
        }
    }

    #[test]
    fn a_task_that_fails_in_setup_does_not_leave_the_others_waiting_at_the_gate() {
        // Run on its own thread with a deadline: the broken behaviour is a deadlock, which must
        // fail this test, not hang the suite.
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .build()
                .expect("runtime");
            let out = rt.block_on(async {
                // The first `put` after the eligibility check fails: one task's setup breaks while
                // the other two reach the gate.
                let probe = Faulty::new(MemoryKv::new());
                let _ = contract::check(&probe, &[Workload::Get.required()]).await;
                let n = probe.calls("put");
                let faulty = Faulty::new(MemoryKv::new()).fail_nth(
                    Some("put"),
                    n + 1,
                    KvError::Backend("setup broke".to_string()),
                );
                let rows = run_concurrent(
                    Arc::new(faulty),
                    &Config::new(),
                    &env(),
                    &[Workload::Get],
                    3,
                    3,
                    16,
                    &|| String::new(),
                )
                .await;
                rows.into_iter().next().map(|r| r.outcome)
            });
            let _ = tx.send(out);
        });
        let out = rx
            .recv_timeout(std::time::Duration::from_secs(60))
            .expect("the concurrent run deadlocked at the gate")
            .expect("one row");
        match out {
            Outcome::Excluded { note, .. } => assert!(note.contains("setup broke"), "{note}"),
            other => panic!("a failed task must exclude the workload, got {other:?}"),
        }
    }
}
