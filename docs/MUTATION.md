# Mutation testing

`cargo mutants` changes the code one small way at a time and runs the tests; a change the tests
do not notice (a *survivor*) names a behaviour nothing checks. Each survivor is either killed by a
test or listed below with why it cannot or need not be.

## Run it

```
python C:/Projects/tools/build-slot.py --big -- cargo mutants -p persistant-core \
    --timeout-multiplier 3 --minimum-test-timeout 120 -j1 --output <dir>
```

Needs `cargo install cargo-mutants` (27.1.0 was used). `-p persistant-core` is 382 mutants and took
61 minutes on a Windows machine at `main` 0.30.10; survivors are in `<dir>/mutants.out/missed.txt`.

## persistant-core, first run: 77 missed, 258 caught, 43 unviable, 4 timeouts

Killed by tests (the survivor text is in `missed.txt` of that run):

- `secret.rs` `Secret::eq` arms and `Redacted` Debug/Display: `secret.rs` tests.
- `adapter.rs` `lines_of`, `error_from`, `row_from`, `row_to`: `tests/adapter_matrix.rs`.
- `provider.rs` accessors, `unmet_of` reasons, `rank` declared lookup: `provider.rs` tests.
- `matrix.rs` `eq` and the `untested` lookup arm; `erased.rs` controls text; the `Display` bodies of
  `ConfigError`, `IdError`, `ParseError`, `ControlsNotRun`, `SpeedParseError`: one test each.
- `bench.rs` (`civil_from_days`, `today_utc`, `clean`, `host_snapshot`, `machine`, the exclusion
  reasons of `SpeedRow::from_line`, `SpeedTable::merge`, ties in `compare_across`).
- `owner_only.rs` `create_dir_all`; `owner_only_win.rs` `restrict_to_current_user` (reads the ACL with
  `icacls`: one entry, nothing inherited, with an ordinary file as the control): `tests/owner_only.rs`.
- `atomic_file.rs` `rename_retrying` (Windows): a rename refused for 200 ms succeeds, one refused for
  1.5 s gives up with `PermissionDenied` after at least 400 ms, another error is not retried.

Justified, not killed:

| Survivor | Why |
|---|---|
| `atomic_file.rs:54` (three, in `publish`) | Inside `#[cfg(unix)]`: not compiled on Windows, so a Windows run cannot measure it. Run the same command on Linux. |
| `atomic_file.rs:90:78` `<` to `<=` | One extra 10 ms retry. No test can tell 50 retries from 51. |
| 4 timeouts, `atomic_file.rs:90` and `:91` (`guard` to `true`, `&&` to `||`, `+=` to `-=` / `*=`) | The loop counter no longer reaches its bound, so a rename that keeps failing loops forever. The tests above would hang, which is how the run counts them. The bound itself is checked (give-up after about half a second). |
| `owner_only_win.rs:41`, `:51` (`Drop` of `Handle`, `LocalAcl`) | A leaked token handle or ACL allocation; nothing a test can read without counting OS handles. |
| `owner_only_win.rs:112:39` `\|` to `^` | The two flags are disjoint bits, so `\|` and `^` give the same value. |
| `bench.rs:184:78` `n - 1` | The index is already at most `n - 1`; the `min` only guards. |
| `provider.rs:367:39` guard `t == "untested"` to `true` | Unreachable: this crate reads only `missing`, `wrong` and `untested` as reasons, so no other `no` text reaches that arm. |

## persistant-migrate (`--all-features`): 87 mutants, 1 missed, 77 caught, 9 unviable, 0 timeouts

First pass: 9 missed, 69 caught. Confirm run 2026-12-18 on main 95f177f (jobs=1, target dir `C:/cb/migconfirm`, `-j1`, 28 minutes, nothing else running in that target):
77 caught, 1 missed, 9 unviable. The first confirm (target `C:/cb/mig`) overlapped a `cargo test -p persistant-migrate` and said all nine were killed; the clean run says eight.

Killed: `snapshot_from_files` newline joining (`tests/cli_from_files.rs`), the exit codes 3 to 7 and both PostgreSQL URL spellings (`main.rs` tests), and the snapshot-only flags refused for the other subcommands (`tests/cli_basics.rs`, `tests/cli_sqlite.rs`).

| Survivor | Why it stays |
|---|---|
| `main.rs:331:31` `--from-files` guard `cmd == "snapshot"` to `true` | Equivalent: `status --from-files` exits 2 with the usage text either way, refused at once by the fall-through arm or at the `cmd != "snapshot"` check a few lines later. No exit code, output or side effect differs. |

## persistant-c: not measurable by `cargo mutants`

A run over `persistant-c` with `--all-features` caught 0 of the first 40 mutants it tested (the rest was stopped,
with the same result expected): the crate is a `cdylib` with `test = false`, and the only `cargo test` over it
(`tests/header_matches_library.rs`, `tests/header_ownership.rs`) reads the header and the source as text. What checks the
behaviour is `tests/smoke.c` and `tests/rel.c` (compiled with sanitizers in the `C binding` CI job) and
`scripts/wrapper-check` (Go and .NET callers); `cargo mutants` runs none of them, and this machine has no C compiler.
Every mutant in `lib.rs` and `rel.rs` therefore survives here and says nothing. To measure the crate, the C and wrapper
programs would have to be the test command (`cargo mutants --test-tool`-style wrapper script) on a host with a C compiler.

## persistant-blob (`--all-features`): 533 mutants, 95 missed, 317 caught, 115 unviable, 6 timeouts (first pass)

Run: `cargo mutants -p persistant-blob --all-features`, 4 hours. **Always pass `--all-features`**: a default-features run
never compiles the feature-gated modules and reports every mutant in them as missed.

Killed by tests: `backend.rs` `io_kind` and the default `max_value_size`; `choose.rs` `declared_durability_with`;
`memory.rs` key layout, the tag hash, the pattern-listing defect and the streaming defects; `stats.rs`
`OpCount::errors`; `Instrumented` and `Traced` forwarding and counts and `Workload::id` (`tests/wrappers.rs`).

Justified, not killed:

| Survivor | Why |
|---|---|
| `stream.rs:57` `ChunkReader::next` replaced by `Ok(Some(vec![]))`, `Ok(Some(vec![0]))`, `Ok(Some(vec![1]))` (3 timeouts) | Each is an **infinite-loop mutant**, not a slow test: `next` never returns `None`, so every reader loop over it never ends, and the run's timeout is what catches it. Read from the code, not by running each mutant alone. |
| `stream.rs:80:29` `+=` to `*=` (timeout) | **Infinite-loop mutant**: `offset` stays 0, so `next` hands out the first chunk forever. Caught by the timeout. |
| `stream.rs:116:23` guard `Interrupted` to `true` and `stream.rs:116:32` `==` to `!=` (2 timeouts) | **Infinite-loop mutants**: a source whose `read` keeps failing is retried forever (every error treated as `Interrupted`, or every error but `Interrupted`), so `copy_in_with_progress` never returns for a failing source. Caught by the timeout. |
| `conformance.rs:90-94`, `:100` (`Leaf::trials`, `Leaf::defects`) | The text recorded in a row (`contenders=16;rounds=20;...`) and the list of known-bad defects per leaf. A test that repeats the literal text only restates it; the defects list is exercised end to end by `crates/persistant-blob`'s own known-bad runs. |
| `conformance.rs:182`, `:192`, `:436`, `:448`, `:533`, `:562-568`, `:747`, `:766` (arithmetic and boundaries inside the conformance leaves: `*` to `+`, `%` to `/`, `>` to `>=`) | These size and index the trial values (rounds, payload sizes, range offsets). A mutant that changes them runs a different trial that still passes on a correct backend; telling them apart needs a backend wrong only for that size. |
| `conformance.rs:258`, `:285`, `:290`, `:410`, `:608`, `:626`, `:678` (guard `== expected` to `true`) | The guard turns a wrong value into a counted "wrong" row instead of an error; with `true` a wrong value is accepted, which only a defective backend reveals, and `Defect` covers one defect per leaf, not one per comparison. |
| `conformance.rs:340`, `:662`, `:711`, `:747`, `:878`, `contract.rs:18:38` | Boolean joins and comparisons in the leaf runner and the eligibility check; no backend in the tree makes the changed branch differ. |
| `speed.rs:151`, `:169`, `:172`, `:175` | Which timed operation runs for a workload; the timings are not asserted, only that a number exists. |

## persistant-tokio-postgres (`--all-features`): 138 mutants, first pass 7 missed, after the tests 2 missed

Run: `cargo mutants -p persistant-tokio-postgres --all-features --timeout-multiplier 3 --minimum-test-timeout 180 -j1` with `PERSISTANT_TEST_DATABASE_URL` pointing at a `postgres:17` container started for the run and removed after it, URL ending `?sslmode=disable` (the driver refuses a plain connection otherwise; a first start without it failed its unmutated baseline on 11 live tests and was discarded). The baseline passed (15 live tests, 125 s). The TLS tests need `PERSISTANT_TEST_TLS_DATABASE_URL` and `PERSISTANT_TEST_TLS_CA` and were NOT part of any run here. `-j1`, one run at a time.

| Run | Target dir | Mutants | Missed | Caught | Unviable | Timeouts |
|---|---|---|---|---|---|---|
| first pass, 2026-12-19 | `C:/cb/mtp` | 138 | 7 | 96 | 34 | 1 |
| scoped, survivors and timeouts (`--file lib.rs --re classify\|fmt\|rollback\|execute\|connection_is_encrypted`) | `C:/cb/mtp` | 22 | 4 | 15 | 1 | 2 |
| scoped, after two more tests (`--re classify\|rollback`) | `C:/cb/mtp` | 12 | 0 | 11 | 1 | 0 |

Killed with live tests (`tests/live.rs`): the `Debug` output of the backend and the transaction, an explicit `rollback` and `commit` (and the row count `execute` reports), `classify` for SQLSTATE classes 08 and 57P (raised with `RAISE .. USING ERRCODE`), and a `rollback` on a connection the server has ended, which must report the failure.

| Survivor | Why it stays |
|---|---|
| `lib.rs:257` `connection_is_encrypted` returns `Ok(false)` | Only a TLS server answers `true`; the test servers here have no TLS and the TLS tests were not run. |
| `tls.rs:79` `supported_verify_schemes` returns an empty list | Reached only during a TLS handshake; same reason. |

Two timeouts: `lib.rs:270` `run_execute` and `lib.rs:422` `TokioPgTx::execute` replaced by `Ok(0)`. The row-count test fails at once, but other live tests then hang and the suite ran to its 392 s timeout, so these were detected by the timeout, not by a clean failure.
