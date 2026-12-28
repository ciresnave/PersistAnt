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
## persistant-macros (`--all-features`): 447 mutants, first pass 94 missed, after the tests 11 missed

Run: `cargo mutants -p persistant-macros --all-features --timeout-multiplier 3 --minimum-test-timeout 120 -j1`, the crate's own unit tests as the test command, `-j1`, one run at a time.
A first attempt with `--test-package persistant` was stopped and is not a result: compiling the root crate's tests exceeds the 180 s test timeout, so every mutant timed out.

| Run | Target dir | Mutants | Missed | Caught | Unviable | Timeouts |
|---|---|---|---|---|---|---|
| first pass, 2026-12-18 | `C:/cb/mmac2` | 447 | 94 | 314 | 30 | 9 |
| confirm after the tests, 2026-12-18 | `C:/cb/mmac3` | 447 | 13 | 395 | 30 | 9 |
| scoped confirm of `sqlx_bridge.rs:533:25` (`--file sqlx_bridge.rs --re assemble`) | `C:/cb/mmac4` | 4 | 0 | 4 | 0 | 0 |
| scoped confirm of `sqlx_bridge.rs:240:36` (`--re "replace \+ with - in rewrite_params"`) | `C:/cb/mmac4` | 8 | 0 | 8 | 0 | 0 |

The 83 killed survivors (the confirm run left 13; the last two, `sqlx_bridge.rs:533:25` and `:240:36`, were killed after it and checked by the scoped runs above) are in the `survivors` test modules of `sqlx_bridge.rs`, `sqlx_offline.rs`, `imp.rs` and `rows.rs`.

| Survivor | Why it stays |
|---|---|
| `lib.rs:34`, `:43`, `:57`, `:63`, `:69` and `sqlx_bridge.rs:48` (each proc-macro entry point returns an empty `TokenStream`) | A `proc_macro::TokenStream` exists only while the compiler runs the macro, so no unit test can call these. The `persistant-sqlx` integration tests expand them, and those need a live PostgreSQL; this run did not include them. |
| `checker.rs:162` delete the string-literal arm of `operand` | Equivalent: the arm returns `Untyped`, the fall-through returns `Unknown`, and the comparison rule treats both the same (neither is a `Class`). |
| `imp.rs:395` `args.sql.is_none()` guard to `true` | Equivalent: the statement must be the last argument, so a second one is refused earlier and the guard cannot see one. |
| `sqlx_bridge.rs:262:21` the digit guard on `$` to `true` | Equivalent: with no digit after `$` the number reads as 0, nothing is rewritten and the scan moves on by one, as the default arm does. |
| `rows.rs:36:42` and `rows.rs:108:46` the `#` guards to `true` | Not killed, not claimed equivalent: they only change how stray punctuation before `struct` or before a field is read, and the compiler rejects such input before a derive runs. |

The 9 timeouts are `+=`, `<` and `!=` mutants in `rewrite_params` (`sqlx_bridge.rs:241`, `:247`, `:251`, `:252`, `:258`, `:265`, `:279`): the scan index never advances, so the loop never ends. Classified from reading the code, not from re-running each one.

## persistant-redis (`--all-features`): 105 mutants, first pass 12 missed, after the tests 1 missed

Run: `cargo mutants -p persistant-redis --all-features --timeout-multiplier 3 --minimum-test-timeout 120 -j1` with `PERSISTANT_TEST_REDIS_URL` pointing at a `redis:8` container started for the run and removed after it (the live tests return at once without it; the baseline log shows `tests/live.rs` really ran, 4 tests in 32 s). `tests/durability.rs` needs `PERSISTANT_TEST_REDIS_IMAGE` and Docker control, so it was NOT part of any run here. `-j1`, one run at a time.

| Run | Target dir | Mutants | Missed | Caught | Unviable | Timeouts |
|---|---|---|---|---|---|---|
| first pass, 2026-12-19 | `C:/cb/mred` | 105 | 12 | 77 | 11 | 5 |
| scoped confirm of the survivors and timeouts (`--file lib.rs --re <function names>`) | `C:/cb/mred` | 46 | 1 | 41 | 2 | 2 |

Killed with tests: the options builders, `Debug`, `backend` and `version` (`tests/live.rs`, `the_store_names_its_backend_version_and_namespace`), the Unix-socket arm of `is_protected`, the version 7 boundary of `check_server`, `use_a_crypto_provider`, and the index `range` and `text` helpers (unit tests in `src/lib.rs`).

| Survivor | Why it stays |
|---|---|
| `lib.rs:536:30` `ttl_remaining`: `> 0` to `>= 0` | The two differ only when the server reports exactly 0 ms left, the last millisecond of a key's life; a test cannot hold a key there. |

Two timeouts remain: `lib.rs:407` `data_prefix` replaced by an empty string and by `"xyzzy"`. The data keys then no longer match the names in the index and the live test that purges expired names does not finish within 120 s (it takes about 30 s unmutated); the mutant is detected by the test timeout, and the cause was not traced further. The first pass's other three timeouts (`lib.rs:320` twice and `:329`) are now caught by the unit tests.

## persistant-opendal (`--all-features`): 330 mutants, first pass 14 missed, after the tests 6 missed (all justified)

Run: `cargo mutants -p persistant-opendal --all-features --timeout-multiplier 3 --minimum-test-timeout 180 -j1`, target dir `C:/cb/mop`, on Windows (the tests use the filesystem only; no containers). One run at a time.

| Run | Mutants | Missed | Caught | Unviable | Timeouts |
|---|---|---|---|---|---|
| first pass, 2026-12-19 | 330 | 14 | 258 | 53 | 5 |
| scoped, `--re sync_directories\|create_in_place\|precreate\|write_whole` | 15 | 4 | 10 | 1 | 0 |
| scoped, `--re precreate\|create_in_place` after the directory test | 10 | 0 | 10 | 0 | 0 |

New tests (`tests/mutation_survivors.rs`): `sync_directories` is recorded in the config only with a scratch directory; `create_exclusive` in place reports the second attempt; a write to an existing key on a driver that makes its own files; and, on Windows, a directory at the key is an error ("access denied"), not an existing key.

| Survivor | Why it stays |
|---|---|
| `lib.rs:94:50` (two mutants) and `:95:68` (two), `FileMode::create_new` mode bits | `#[cfg(unix)]` code: not compiled on Windows, so the run counts them missed. `tests/file_mode.rs` covers them on Linux CI. |
| `lib.rs:235:23` `executable`, `&&` to `\|\|` | `cfg!(unix)` is false on Windows and the driver then behaves the same: no observable difference here. |
| `lib.rs:335:12` and `:335:33` `write_whole` | Both survive `tests/replace_failure_cleanup.rs`: OpenDAL's own writer removes its scratch file when the final rename fails, so the explicit `abort` changes nothing observable. Equivalent as measured. |

Five timeouts are hangs (`delete_erased` at `lib.rs:466:28` and `:469:26` twice, `list` at `:513:25` and `:513:30`): the mutant loops forever and the test timeout detects it.

Rerun note: a path-escape mutant of the first run wrote a file named `escape` in the system temp directory. `a_key_outside_the_root_is_refused` catches the mutant but then fails on the leftover file, so delete `%TEMP%/escape` before rerunning.

## persistant-sqlx (`--all-features`): 575 mutants, first pass 116 missed, after the tests 11 missed and 2 timeouts (each reasoned, not proven; 2 timeouts unconfirmed)

Run: `cargo mutants -p persistant-sqlx --all-features --timeout-multiplier 3 --minimum-test-timeout 300 -j1 --file <file>... -- --lib --test <58 targets>`, jobs=1, target dir `C:/cb/msq`, on Windows, in ten runs (one per source file or file pair, one build-slot call each, the slot released between them; 2026-12-19 to 2026-12-21). Each run started its own containers: `postgres:17` (`POSTGRES_DB=persistant`, `?sslmode=disable`) and `mariadb:11.4` (database `persistant`, `PERSISTANT_TEST_MYSQL_FLAVOR=mariadb`), removed afterwards.

| Run (file) | Mutants | Caught | Missed | Timeouts | Unviable |
|---|---|---|---|---|---|
| `dump.rs` | 93 | 57 | 16 | 0 | 20 |
| `native.rs` | 74 | 58 | 4 | 0 | 12 |
| `mysql.rs` | 67 | 20 | 25 | 2 | 20 |
| `sqlite.rs` | 65 | 23 | 26 | 0 | 16 |
| `testdb.rs` | 61 | 38 | 14 | 0 | 9 |
| `migrate.rs` | 52 | 38 | 2 | 0 | 12 |
| `pg.rs` | 38 | 12 | 7 | 1 | 18 |
| `native/copy.rs`, `native/copy_conformance.rs` | 47 | 25 | 3 | 0 | 19 |
| `options.rs` | 28 | 20 | 4 | 2 | 2 |
| `bridge.rs`, `lib.rs`, `advisory.rs`, `decode.rs`, `array.rs` | 50 | 29 | 13 | 0 | 8 |
| **Total** | **575** | **320** | **116** | **5** | **134** |

(The `mysql.rs` row's missed column counts the two timeouts separately in `timeout.txt`; its missed list has 27 lines including them.)

Not run, by name, so that mutants only they reach are **not exercised by this run, not missed**: the three key-value suites `kv_on_postgres`, `kv_on_mysql` and `kv_on_sqlite` (about 21 minutes a pass; a per-suite run is the follow-up), `sqlx_checked_dates` (needs `sqlx/macros`, `sqlx/uuid` and `persistant-macros/sqlx-check`, which this package's `--all-features` does not turn on), and the TLS tests (`PERSISTANT_TEST_TLS_*`, `MYSQL_TLS`; they skip without their servers).

Starts that failed and what they taught: the first baseline failed because `native_tx.rs` asserts the database is called `persistant`; `--additional-cargo-test-args` is not a cargo-mutants flag (arguments go after `--`); naming a test target whose `required-features` are unsatisfiable (`sqlx_checked_dates`) is an error, and excluding every target with any `required-features` made `dump.rs` look wholly missed, so the list was rebuilt from `Cargo.toml` (58 targets). The first `mysql.rs` run died after 3 of 67 mutants (cut off mid-build by something outside it) and was rerun in full; the table is the rerun.

New tests (`tests/mutation_survivors_{sqlite,pg,mysql,bridge,testdb,native,options,dump}.rs`, a pair in `tests/sqlite_file_acl.rs`, a stronger abort check in `tests/native_copy.rs`, a `Display` unit test in `src/migrate.rs`): error classes of each backend and the shared PostgreSQL `classify`; the ledger reads; rollback on a connection the server ended; the profile accessors and builders; `PgSession` setters; the `testdb` sweep, template name (a pinned value worked out independently) and retry; the dump's ledger, row count, passphrase length, inheritance, file-name, replace and trigger-state checks; the plain `Runner` methods; the Windows `-wal`/`-shm` rules.

| Run | Mutants | Caught | Missed | Timeouts | Unviable |
|---|---|---|---|---|---|
| every survivor and timeout location above, new tests only | 139 | 119 | 14 | 2 | 4 |
| `testdb.rs:253` and `:255` again, after the copy-wait test was lengthened (it must outlast the server's own 5 s wait) | 9 | 6 | 3 | 0 | 0 |

So the survivors after the tests are 14 - 3 = 11 missed, and the 2 timeouts.

| Survivor | Why it stays |
|---|---|
| `array.rs:24:9` and `pg.rs:25:9`, `compatible -> false` | `Type::compatible` is called by sqlx only when it decodes a column; sqlx-postgres 0.9.1 and sqlx-core 0.9.1 never call it on bind (searched both source trees: only `array_compatible` in `bind_iter.rs`, a different method). These types are bound only. Equivalent. |
| `pg.rs:198:53`, `\|\|` to `&&` in `PgBackend::connect` | Only a Unix-socket host takes this branch; no socket server on this box. Needs Linux CI. |
| `options.rs:212:9`, `PgBackend::connection_is_encrypted -> Ok(false)` | **Not exercised**: no TLS PostgreSQL in this run. `Ok(true)` is killed (plain connection), and the MySQL forms are killed (TLS required vs disabled). |
| `sqlite.rs:571:9`, `SqliteTx::rollback -> Ok(())` | Equivalent: dropping the transaction rolls it back, and sqlx's rollback of an already-ended SQLite transaction is `Ok`, so neither the effect nor the result differs. |
| `testdb.rs:306:44`, `>` to `>=` in `sweep` | Differs only when a database's age equals the bound to the nanosecond against the wall clock. Not observable. |
| `testdb.rs:253:72` `<` to `<=` | 101 retries instead of 100. Not observable. (`==` and `>` there, and the guard replaced by `false`, are caught after the test was lengthened.) |
| `testdb.rs:255:29` `+=` to `-=` / `*=` | The retry bound then never ends; the server itself waits about 5 s per attempt, so showing it takes 100 attempts, minutes. Not tested. |
| `native/copy_conformance.rs:148:19` guard to `true` and `:148:35` `&&` to `\|\|` | Reached only when a control did not hold, which cannot happen against a correct server (the arm would then panic at its `expect`). |

The 2 timeouts are in `options.rs` (`:68:19` and `:72:19` in `decode`). They are **unconfirmed**: the loop reads as one that never advances, but no longer-limit rerun was made. Baseline of that run: 124 s build + 266 s test, test limit set to 801 s (`--timeout-multiplier 3 --minimum-test-timeout 300`).

Status of the word "justified": each equivalence above is reasoned from the code and, for `compatible`, from a search of the sqlx sources; none is proven. The three "needs a server" rows are not justified so much as **not exercised yet**: a follow-up row writes the tests that run `kv_on_*` and `sqlx_checked_dates` against containers (behind an environment variable, on the self-hosted runner) and a TLS path test with a generated certificate, so those lines become mutation-tested.

Rerun note: the same-named databases of the suites (`persistant_test_*`, `pa_mut_*`) are removed by the tests; the two containers are the lane's own and are removed after each run.

## persistant-kv (`--all-features`): first pass over 23 files, tests for the survivors so far; the row is still NOT finished

**State at 2026-12-24, ref `origin/main` bf30ec1 plus this PR (earlier state: 2026-12-23, 7353c64 plus #348). Open: read this as a partial record.** `jobs=1`, target dirs `C:/cb/mkv` (own tests) and `C:/cb/mkv2` (container run), `cargo mutants -p persistant-kv --all-features --timeout-multiplier 3 --minimum-test-timeout 180 -j1 --file crates/persistant-kv/src/<file>.rs`, one build-slot call per file, Windows.

First pass with **persistant-kv's own tests only** (84 unit tests; it has no `tests/` directory). Valid for that question; it says nothing about code that only other crates' tests reach.

| File | Caught | Missed | Timeouts | Unviable |
|---|---|---|---|---|
| `conformance.rs` | 193 | 65 | 1 | 9 |
| `memory.rs` | 97 | 11 | 0 | 22 |
| `on_blob.rs` | 82 | 12 | 2 | 7 |
| `tx_conformance.rs` | 57 | 37 | 0 | 18 |
| `stats.rs` | 40 | 46 | 0 | 7 |
| `copy.rs` | 41 | 13 | 14 | 2 |
| `rate.rs` | 42 | 2 | 0 | 7 |
| `fault.rs` | 25 | 17 | 0 | 12 |
| `traced.rs` | 7 | 24 | 0 | 7 |
| `index.rs` | 23 | 0 | 0 | 3 |
| `speed.rs` | 22 | 5 | 0 | 7 |
| `lease.rs` | 20 | 6 | 0 | 7 |
| `durability.rs` | 13 | 15 | 0 | 2 |
| `choose.rs` | 12 | 1 | 0 | 6 |
| `translate.rs` | 9 | 1 | 0 | 3 |
| `backend.rs` | 5 | 1 | 0 | 6 |
| `cas.rs` | 4 | 1 | 0 | 1 |
| `contract.rs` | 4 | 2 | 0 | 2 |
| `kv_tx.rs`, `text.rs`, `text_conformance.rs`, `text_tokenizer.rs`, `on_relational.rs` | no valid result from this pass (see below) | | | |

**A failed method, kept in the record.** The first `on_relational.rs` run (34 caught, 106 missed) and the first `kv_tx`/`text*` runs were **invalid**: they used `--test-package persistant-sqlx` and `-- --test ...` to bring in the sqlx test targets that exercise those files, but cargo-mutants 27.1.0 ignored both (its baseline log showed `cargo test --package=persistant-kv` with 84 tests and no sqlx target). The numbers were discarded. The rerun uses a **throwaway dev-dependency shim** in a scratch worktree, never committed: `persistant-sqlx` and the extra dev-dependencies added to `crates/persistant-kv/Cargo.toml`, empty `sqlite`/`mysql`/`postgres`/`bridge` features (the sqlx test files are `#![cfg(feature = ...)]`), and one `[[test]]` entry per sqlx target pointing at `../persistant-sqlx/tests/<name>.rs`. Its baseline log lists the sqlx tests by name: the text/tx run executes `kv_in_tx_sqlite` (1 test) and `sqlite_text_erased_retry` (4); the `on_relational` run executes 19 targets (`bounded_sqlite`, `kv_batch_stripes`, `kv_batch_stripes_mysql`, `kv_on_{postgres,mysql,sqlite}`, the `kv_*_parity` set, ...) against `postgres:17` and `mariadb:11.4` containers with `PERSISTANT_REQUIRE_DATABASE=1` and `PERSISTANT_REQUIRE_MYSQL=1`. **A second failed method:** the first rerun of the `durability.rs` lines with the shim (13 mutants, 12 missed, 1 caught) was **invalid**: the shim's `[[test]]` entry for `durability_sqlite` lacked `harness = false`, so the test binary's own `main` (which starts the writer child) never ran and the target passed with no tests; the numbers were discarded and the rerun above uses the entry with `harness = false`.

Rerun with the shim (jobs=1, target `C:/cb/mkv`, `C:/cb/mkv2`; **each measured WITHOUT the tests added in this PR**):

- `kv_tx.rs` + `text.rs` + `text_conformance.rs` + `text_tokenizer.rs`: 240 mutants, **finished**: 71 caught, 142 missed, 27 unviable, 0 timeouts (about 4 h; the baseline ran kv's 84 unit tests plus `kv_in_tx_sqlite` and `sqlite_text_erased_retry`). The 142 missed were **not** each read by name; the new tests below are the response for `kv_tx` and `text`, and **the rest of these 142 are queued, not caught.** A rerun of those four files with the current tests is queued.
- `on_relational.rs`: **stopped at 98 of 165 mutants** (stopped by me to free a shared build slot, not a failure): 69 caught, 7 missed, 7 timeouts, 15 unviable. Missed, by name: `:176:64` (`/` to `%` in `ttl_ms`; now has a test), `:300:28`, `:300:24` (two), `:300:44` (two) (the SQLite version gate in `open`; now has a test) and `:322:39` (`==` to `!=` in `open`). Seen as missed or timed out later in the file and not yet read: `qry` 395, `tx_exec` 405, `tx_qry` 415, `claim_two_step` 434 and 460, `apply_ops` 552 and 561. **67 mutants were never run** (listed in the lane's scratch file `mkv-or-remaining.txt`); they are queued, not caught, and will be rerun in bounded passes.

**`text.rs` with its own tests (from committed SHA `0c8ffa43`, `cargo mutants --list` for that file gave 107, so the run was not empty):** 107 mutants, 89 caught, 7 missed, 0 timeouts, 11 unviable (kv's own lib tests only). Missed, by name: `:321:48` and `:444:48` (`==` to `!=` where damaged totals are told from a lost race), `:639:26` and `:647:19` (`+=` to `-=` and to `*=`) in `remove_prefix_erased`, `:669:30` in `search` and `:718:30` in `search_patterns` (`wanted.is_empty() || limit == 0`, `||` to `&&`). The first four were then targeted by a test each (a corrupt-totals test in kv; two `persistant-sqlx` tests over SQLite for `remove_prefix_erased`) and **a scoped rerun of exactly those five mutants, with those tests, caught all 5** (`--re 'text.rs:(321|444|639|647):'`, `--list` control 5, jobs=1, target `C:/cb/mkv3`, shim worktree, 9 min). `:669:30` and `:718:30` are **equivalent by reading the code (reasoned, not proven)**: when the term or pattern set is empty, or `limit` is 0, the loops that follow run no reads that matter and `best(.., limit)` returns an empty list, so the result is the same.

**New tests** (`mod mutation_survivor_tests` in each file): `backend` (a backend with no configured timeout has no call bound), `cas` (`UpdateError` text), `choose` (`need_sized` ranks by the id at the asked size), `contract` (`is_eligible`, a leaf listed twice is excluded once), `lease` (counter key, `key()`, `owner()`), `memory` (version, the inclusive-cursor defect, exact-limit pages, `BoundIgnored`, `purge_expired` count, batch `Require` and expiry on both paths), `on_blob` (hex segmenting, `unhex` canonical spelling, short envelopes are `Corrupt`, `key_of`, version, erased delete refusal, `put_if_absent` on an expired entry), `rate` (`now_ms`), `translate` (the PostgreSQL table), `kv_tx` (a fake transaction behind a recording wrapper: every call passes through with its operation and capability names; `KvTxError` text and source), `text_conformance` (`run` passes on the reference and fails on each known-bad backend; the certified row's state and metadata; the erased probe leaves nothing), `on_relational` (`ttl_ms`). All 26 pass; their mutation effect has **not** been re-measured.

**Added by this PR:** `text.rs` `mod behaviour_tests` (10 tests on `MemoryKv`: stored postings, length and totals; equal terms add up; a replacement moves the totals by the difference; names, terms and frequencies are checked, including the 512-byte term limit; removal counts only present documents and leaves an empty index with no keys; erased removal is refused on `MemoryKv` and changes nothing; postings pages and cursors; prefix postings ordering and case; document listing by cursor and prefix; search ranking, ties by id, `Any`/`All`, repeated terms; pattern search; damaged totals are `Corrupt`, not retried), `persistant-sqlx` `sqlite_text_remove_prefix` (250 documents removed across rounds and counted, the rest left; a repeat after a held reader finishes the erasure), `kv_open_version_gate` (a real SQLite with a forged version string: 3.41.9, 3.0.0, 2.99.99, `3`, empty and text are refused naming 3.42; 3.42.0 up to 10.1 open), and in `kv_in_tx_sqlite` a bound `KvTx` names the store's backend and prints as `KvTx { .. }` (`kv_tx.rs:154`, `:169`). Their effect on `on_relational.rs:300` and `kv_tx.rs:154`/`:169` has **not** been re-measured by a mutation run; only the `text.rs` rows above have.

**Added by the follow-up PR (tests only; every number below is a scoped rerun from a committed SHA, `cargo mutants --list` with the same arguments as the positive control, jobs=1, own target dir `C:/cb/mkv5-*`, kv's own tests, no shim):** `stats.rs` (4 tests: error counts, the note and `Around` columns, `TimedOut` and `Timeout` mapping, passthrough of every operation), `speed.rs` (each workload times its own operation; a deadlock check with `Faulty`), `durability.rs` (the child loop writes 5000 keys; cleanup in rounds of 500 leaves other keys), `fault.rs` and `traced.rs` (every operation passes through; the call bound is the wrapped backend's), `copy.rs` (error text; a target with no key scan; pairs kept by `allow_existing`; differing keys and the sample cap; an inclusive cursor), `tx_conformance.rs` (`live`, the reference's time to live, the outside check, cleanup), `conformance.rs` (the `trials`, `wall_clock` and `defects` tables; a `MemoryKv` wrapper that lies in one chosen way, used to show that `get`, `put`, `take`, `compare_and_swap`, `ttl_remaining`, `purge_expired`, `batch` and the time-to-live window each turn their leaf off).

Scoped reruns of the survivors listed above, with these tests: `stats.rs` **47 of 47 caught** (list 47); `copy.rs` **25 of 25** (list 25; the 14 `read_page` timeouts were not rerun, see below); `fault.rs` **17 of 17**; `traced.rs` **24 of 24**; `durability.rs` **2 of 2** (the two lines kv's own tests can reach); `speed.rs` 5 caught, 2 missed (`:454:43` and `:454:30` in `(i % 251) as u8 + 1`: equivalent, **reasoned not proven**, the output byte is only a payload); `conformance.rs` (from `281117f`, list 49 + 40 = 89 for the 65 survivor locations) **22 caught, 65 missed, 2 unviable before the new tests**; with them, a rerun of 45 mutants (lines 159-174, 184, 214, 355, 381, 749, 768, 1129, 1134) caught 40 and missed 4 (`:355:26`, `:749:20`, `:1134:20`, `:1134:22`), the lying backend was then narrowed so it breaks only that check; a second rerun of 28 (355, 420, 670, 749, 1134, 1171, 1182, 1203-1205, 1222, 1223, 1233) caught 25 and missed `:420:20`, `:1204:9`, `:1205:9`; the last two were then reworked and a rerun of 1204 and 1205 caught **3 of 3**. `:420:20` (`<` to `<=` where `elapsed` is compared to the window) is **equivalent, reasoned not proven**: it differs only if the elapsed time equals the window to the nanosecond.

**Not run, or run and still missed (the row stays open for these):**

- `conformance.rs`, missed in the first pass: see "persistant-kv `conformance.rs` rerun" below; the earlier "killer not yet written" list is superseded by it.
- `copy.rs`: the 14 `read_page` timeouts are **unconfirmed**, not caught: a cursor that never advances makes the loop run until the timeout, which is how such a mutant is detected by construction; they were not rerun.
- `durability.rs` `:73`, `:168`, `:169`, `:182`, `:184`, `:262`, `:264`, `:266` (reached only by the harness-less `durability_sqlite` target of `persistant-sqlx`), **shim rerun, 13 mutants** (`--list` control 13, jobs=1, target `C:/cb/mkv5-durshim3`, shim at SHA `e913eb6` with `harness = false` on that `[[test]]` entry, baseline ran the kv lib tests and `durability_sqlite`, 25 min): **9 caught, 3 missed, 1 timeout, 0 unviable.** Missed, by name: `:184:27` (`>=` to `<` in `verify`, the cap of 8 on the list of lost keys: **killer written** in `durability_sqlite`: the in-memory run through `verify` must list exactly the first 8 lost keys; it passes on unmutated code, the mutation effect **not re-measured**), `:264:43` (`&&` to `||`) and `:264:39` (`>` to `>=`) in `certify_process` (`lying.acked > 0 && !lying.lost.is_empty()`: a non-empty `lost` is a subset of `0..acked`, so it implies `acked > 0`; both are **equivalent, reasoned not proven**). Timeout: `:73:5` (`maybe_run_child` replaced with `()`: the writer child never starts and the run hangs; detected by the timeout, **unconfirmed** as a catch).
- `tx_conformance.rs` `:103`-`:179` (the `Joined` implementation for `KvOnRelational`), `:650`, `:680` (`certify`), **shim rerun, 29 mutants** (`--list` control 29, jobs=1, target `C:/cb/mkv5-txshim`, shim at SHA `e913eb6`, `--lib` plus `--test kv_in_tx_sqlite`, 35 min): **25 caught, 4 missed.** Missed, by name: `:106:9` (`rollback` replaced with `Ok(())`: dropping an sqlx transaction rolls it back anyway; **equivalent, reasoned not proven**), `:179:9` (`outside_delete` replaced with `Ok(())`: **killer written**, `the_leaf_clears_keys_an_earlier_run_left_behind` in `kv_in_tx_sqlite` seeds stale `new` and `claimed` keys; it passes on unmutated code, the mutation effect **not re-measured**), `:680:19` (match guard `positive_passed && known_bad_failed` to `true`) and `:680:35` (`&&` to `||`) in `certify` (differ only if the reference or a known-bad control is itself broken, which the `Ok(()) =>` arm after them reports anyway; **equivalent in practice, reasoned not proven**).
- `kv_tx.rs`, `text.rs`, `text_conformance.rs`, `text_tokenizer.rs`: the 142 survivors of the shim run without the new tests were not read by name; a rerun with the current tests is **queued**; until then these are **queued, not caught**. The forged-version gate in `on_relational.rs` (`:300`) is **tested with a forged version; its mutation effect has not been re-measured**, and the same is true of `kv_tx.rs:154` and `:169`, **and of the 15 `kv_tx` mutants of the 169 that were not run**.
- `on_relational.rs`: **98 of 165 run; 67 queued, not caught, no result** (neither a caught nor a missed total is claimed for the 165). The 67 are queued as one ticket per file on a committed SHA, each with its own target dir, in bounded passes.
- `memory.rs`, `on_blob.rs`, `lease.rs`, `choose.rs`, `translate.rs`, `backend.rs`, `cas.rs`, `contract.rs`, `rate.rs`: the survivors listed in the first-pass table have tests (see "New tests"); **this record holds no rerun for them**, so their numbers above are first-pass numbers.


**Equivalent, by reading the code (reasoned, not proven):** `memory.rs:77` `<` to `<=` in `live` (two `Instant`s equal to the nanosecond); `on_blob.rs` `unhex` `|` to `^` (the shifted nibble has zero low bits) and its `body.is_empty()` guard to `true` (the canonical-spelling filter rejects the same inputs); `on_blob.rs` `remaining` `>` to `>=` (needs the expiry to equal the clock to the millisecond).

## persistant-relational (`--all-features`): first pass, 815 mutants, 391 missed, 302 caught, 122 unviable, 0 timeouts; the row is NOT finished

Command: `python C:/Projects/tools/build-slot.py -- cargo mutants -p persistant-relational --all-features -j1 --timeout-multiplier 3 --minimum-test-timeout 120 --output C:/cb/rel-out`, at `main` 006f650 (0.30.32), **jobs=1, target dir C:/cb/rel**. Positive control: `--list` printed 815 mutants. Baseline 34 s build + 2 s test; test limit 120 s (the minimum). 391 + 302 + 122 = 815. No mutant timed out, so none is counted as caught for that reason. It took about 2 hours.

**What this run can and cannot say.** `-p persistant-relational` runs only this crate's own tests (unit tests in `src`, no `tests/` directory until this PR). Most of the crate is exercised by the database suites in `persistant-sqlx` and `persistant-kv` (SQLite, PostgreSQL, MySQL), which this command does not run. A "missed" below therefore usually means **not exercised by this run, no result**, not "no test anywhere would notice". Neither a caught nor a missed claim is made for those.

Missed, by file: `conformance.rs` 152, `catalog.rs` 55, `migrate_conformance.rs` 40, `bounded.rs` 23, `sweep.rs` 15, `speed.rs` 15, `pg_wire.rs` 15, `value.rs` 14, `advisory.rs` 14, `row.rs` 12, `fault.rs` 11, `traced.rs` 10, `error.rs` 6, `bound.rs` 4, `require.rs` 2, `migrate.rs`, `contract.rs`, `backend.rs` 1 each (391).

**Killers written (this PR):** `tests/mutation_survivors.rs`: `Row::bytes`, `Row::int`, `Row::text` (`value.rs:92`-`:109`) and `RelError::constraint`, `RelError::server_error` (`error.rs:170`-`:185`). They pass on unmutated code; **the mutation effect was not re-measured**.

**Not killed, the row stays open:** every other survivor. Next steps: rerun `conformance.rs`, `catalog.rs`, `migrate_conformance.rs`, `bounded.rs`, `sweep.rs`, `speed.rs`, `advisory.rs`, `fault.rs`, `traced.rs` against the `persistant-sqlx` SQLite tests (a throwaway shim, never committed), then read the survivors by name; `pg_wire.rs` and the PostgreSQL-only code need a server. The remaining small ones (`row.rs` 12, `bound.rs` 4, `require.rs` 2, `contract.rs`, `backend.rs`, `migrate.rs`) have **no killer yet**.

**Added after the first pass:** the 152 `conformance.rs` survivors were reached by no `cargo test` on a real backend before: only the matrix examples (`sqlx_matrix`) run `certify`, and `rel_speed_choose` uses `Defective` alone. New `persistant-sqlx/tests/rel_certify_sqlite.rs` runs `certify` on a SQLite file and pins all 24 rows: 12 leaves on (`values`, `transaction`, `error.unique`, `foreign_key`, `check_constraint`, `isolation.no_dirty_read`, `savepoint`, `upsert_where`, `trigger`, `unique_index.partial`, `unique_index.expression`, `error.not_null`) and 12 off as missing ("database does not support"). It passes on unmutated code; **the mutation effect was not re-measured**. The leaves only PostgreSQL or MySQL can run stay unexercised by any test here.

**Rerun of `conformance.rs` with the SQLite certify test:** `python C:/Projects/tools/build-slot.py -- cargo mutants -p persistant-relational --all-features --file crates/persistant-relational/src/conformance.rs -j1 --timeout-multiplier 3 --minimum-test-timeout 120 --output C:/cb/rel2-out`, at `lane/mutation-rel` 24d58b5 plus a **throwaway shim, never committed** (`sqlite = []` feature and a `[[test]]` entry in `persistant-relational/Cargo.toml` pointing at `persistant-sqlx/tests/rel_certify_sqlite.rs`, with `persistant-sqlx[sqlite]` as a dev-dependency), **jobs=1, target dir C:/cb/rel2**. `--list` control 173. Baseline 64 s build + 3 s test; test limit 120 s (the minimum; 40 times the baseline test time). **173 tested in 67 minutes: 64 caught, 88 missed, 19 unviable, 2 timeouts** (64 + 88 + 19 + 2 = 173). The two timeouts (`:348:20` match guard to `false`, `:349:21` `||` to `&&`, both in `DefectiveTx::execute`) are counted neither as caught nor as missed: the savepoint statements stop being recognised, so the suite most likely waits, but that was not confirmed. The first pass over the same file (without this test) had 152 missed.

Missed, by what the leaf is: most of the 88 sit in leaves **SQLite refuses** (the certify test runs them to "database does not support" and no further): `serializable` 10, `json` 7, `session_setting` 5, `constraint_name` 5, `repeatable_read` 4, `catalog` 4, `unavailable` 3, `skip_locked` 3, `row_lock` 3, `advisory_lock` 3, `array` 1. Those need a PostgreSQL or MySQL server and are **not exercised by this run**, not proven missed. The rest are the known-bad control plumbing (`Leaf::defects` and `has_unconstrained_control` returning nothing; the `Defect` wrappers), which the certify test cannot see because a leaf stays on when no defect is tried. The killer would assert, per leaf, that each defect is refused; it is **not yet written**.

**Unit tests added after the rerun:** `conformance.rs` `mod mutation_survivor_tests` pins the defect list of every leaf (`Leaf::defects`) and the list of leaves with an unconstrained control (`has_unconstrained_control`). They pass on unmutated code; **the mutation effect was not re-measured**.

**Remeasure with the new tests** (`lane/mutation-rel` 0db95d3, same command and same throwaway shim as the rerun above, `--list` control 173, **jobs=1, target dir C:/cb/rel3**, baseline 69 s build + 4 s test, limit 120 s): **173 tested in 63 minutes: 66 caught, 86 missed, 19 unviable, 2 timeouts** (66 + 86 + 19 + 2 = 173). Against the rerun (64 / 88 / 19 / 2): exactly two survivors are now caught, `Leaf::defects` replaced by an empty list (`:179:9`) and `Leaf::has_unconstrained_control` replaced by `false` (`:209:9`), the two the new unit tests were written for; no new survivor. The same two timeouts as before (`:348:20`, `:349:21`, `DefectiveTx::execute`); the limit is 120 s against a baseline of 73 s (ratio 1.6), they stay counted neither as caught nor as missed. The 86 that remain are in the control plumbing and in leaves SQLite refuses.

**Rerun with the server tests** (this PR's head, same command and the same throwaway shim as the reruns above, plus the `postgres` and `mysql` features of `persistant-sqlx` and both `rel_certify_*` tests; `PERSISTANT_REQUIRE_DATABASE=1`, `PERSISTANT_REQUIRE_MYSQL=1`; `--list` control 173, **jobs=1, target dir C:/cb/rel4**, baseline 71 s build + 10 s test, limit 120 s). Servers, both started for this run as Docker containers on the same machine and removed afterwards: PostgreSQL 17 = `postgres@sha256:223efeb196329b55b3b9a13db144956411dbc18e727e59f681c3e0aede6475cf` (167 MB compressed, 671 MB on disk) and MariaDB 11.4 = `mariadb@sha256:5e73baf8179b29f115101bb102763a47a017361f3e9792daccba6646c3ab1532` (105 MB compressed, 467 MB on disk). **173 tested in 2 hours: 123 caught, 29 missed, 19 unviable, 2 timeouts** (123 + 29 + 19 + 2 = 173). Against the SQLite-only remeasure (66 / 86 / 19 / 2): 57 survivors are now caught and none is new. The same two timeouts (`:348:20`, `:349:21`, `DefectiveTx::execute`; limit 120 s against 81 s of baseline, ratio 1.5), counted neither caught nor missed.

Left (29, by name): the `Defective` wrapper's pass-through methods (`backend`, `version`, `execute`, `query`, `commit`, `rollback` on the backend and the transaction, `:279`-`:376`) and `lossy` (`:319`), which only matter when a defect makes a leaf lie and no test asserts the wrapper itself; `Sql::p` Sqlite arm (`:419`), `Sql::tail` (`:440`, `:441`), `supported` (`:453`); `serializable` (`:864`, `:899`); `trigger::clean` (`:1379`) and its `contains(WHY)` guard (`:1439`); `json` (`:1473`, `:1505`); `session_setting::clean` (`:1700`) and its guards (`:1737`, `:1758`); `certify_leaves` (`:2108`). **Killers not yet written**; the `clean` helpers and the `contains(WHY)` guards may be equivalent (a leftover table or a message check that always holds on these servers), but that is not shown.

### Killers for the wrapper and `Sql` survivors of `conformance.rs` (lane/mutation-kill-1)

Command: `python C:/Projects/tools/build-slot.py -- cargo mutants -p persistant-relational --all-features --file crates/persistant-relational/src/conformance.rs --re 'conformance.rs:(2[7-9][0-9]|3[0-9][0-9]|4[0-5][0-9]):' -j1 --timeout-multiplier 3 --minimum-test-timeout 120 --output C:/cb/kill2-out`, at the branch head `0bbc34c` plus a **throwaway shim, never committed** (`sqlite = []` feature, `persistant-sqlx[sqlite]` as a dev-dependency, `[[test]]` entries for `rel_certify_sqlite` and `rel_defective_sqlite`), SQLite only, **jobs=1, target dir C:/cb/kill2**. `--list` control 43; baseline 76 s build + 4 s test; limit 120 s. **43 tested: 27 caught, 3 missed, 11 unviable, 2 timeouts** (27 + 3 + 11 + 2 = 43). The red test of each mutant is read from that mutant's cargo-mutants log (`mutants.out/log/`), not counted:

| Mutant (`conformance.rs`) | Killed red by |
|---|---|
| `:279` `Defective::backend` to `""` / `"xyzzy"`; `:283` `version` to `""` / `"xyzzy"` | `the_wrapper_names_the_wrapped_backend` |
| `:291` `Defective::execute` to `Ok(0)` / `Ok(1)` | `statements_pass_through_with_their_counts_and_rows`, `lossy_bytes_cut_a_byte_parameter_to_its_first_byte_and_nothing_else`, `unclassified_errors_come_back_as_backend_errors_only_under_that_defect` |
| `:298` `Defective::query` to `Ok(vec![])` | `statements_pass_through_with_their_counts_and_rows` |
| `:319` `lossy` to `vec![]` | `lossy_bytes_cut_a_byte_parameter_to_its_first_byte_and_nothing_else` |
| `:340` `DefectiveTx::execute` to `Ok(0)` / `Ok(1)` | `a_real_transaction_commits_and_rolls_back_through_the_wrapper`, `without_transactions_statements_run_at_once_and_savepoints_are_no_ops` |
| `:348:20` guard to `true`; `:350:21` `\|\|` to `&&` | `without_transactions_statements_run_at_once_and_savepoints_are_no_ops` |
| `:359` `DefectiveTx::query` to `Ok(vec![])` | the same two tests as `:340` |
| `:369` `DefectiveTx::commit` to `Ok(())` | `a_real_transaction_commits_and_rolls_back_through_the_wrapper` |
| `:417`, `:418`, `:419` `Sql::p` (empty, `xyzzy`, the Postgres and the SQLite arm); `:440`, `:441` `Sql::tail` | `placeholders_and_table_options_follow_the_dialect` |
| `:453` `supported` to `Ok(())` | `only_the_four_known_dialects_are_supported` |
| `:425` `Sql::ty` to `""` / `"xyzzy"` | **missed in this run**: SQLite accepts any column type name. New unit test `column_types_follow_the_dialect` pins all twelve (dialect, type) strings; it passes on unmutated code; **re-measured** (second run below): both mutants caught, red by `column_types_follow_the_dialect`. |

Not killed by these tests: `:376` `DefectiveTx::rollback` to `Ok(())`: **equivalent, reasoned, not proven**: on a real transaction the mutant skips the call, and the transaction is then dropped, which rolls it back (the same effect); the test `a_real_transaction_commits_and_rolls_back_through_the_wrapper` does check the rolled-back row is absent. The two timeouts, `:348:20` (guard to `false`) and `:349:21` (`||` to `&&`, both in `DefectiveTx::execute`): with the guard off a `SAVEPOINT` runs on the pool and leaks a transaction, which blocks the next statement. **Counted as detected by timeout**, on the same-command baseline measured three times (second run below): 4.6 s, 4.3 s and 4.4 s of test, each exit 0 and none hanging, against a limit of 120 s (ratio 120 / 4.4 = 27); both mutants timed out at that limit again in the second run.

The leaf-internal survivors `serializable` (`:864`, `:899`), `trigger` (`:1379`, `:1439`), `json` (`:1473`, `:1505`), `session_setting` (`:1700`, `:1737`, `:1758`) and `certify_leaves` (`:2108`) are killed in the next section.

### Killers for the leaf-internal survivors of `conformance.rs` (lane/mutation-kill-1)

New test file `crates/persistant-sqlx/tests/rel_leaf_faults.rs`: a test-only wrapper over a real backend that alters one statement result per test (a hook), counts the faults that fired and the commits and rollbacks, and runs one leaf through it. Each fault test also states that the fault fired.

Command: `python C:/Projects/tools/build-slot.py -- cargo mutants -p persistant-relational --all-features --file crates/persistant-relational/src/conformance.rs --re 'conformance.rs:(864|899|1379|1439|1473|1505|1700|1737|1758|2108):' -j1 --timeout-multiplier 3 --minimum-test-timeout 120 --output C:/cb/kill4-out`, with `RUST_TEST_THREADS=1` (the tests share one server's tables; a first run without it failed its unmutated baseline and tested nothing), a **throwaway shim, never committed** (`sqlite`, `postgres`, `mysql` features, `persistant-sqlx` as a dev-dependency, `[[test]]` entries for `rel_leaf_faults`, `rel_certify_server` and `rel_certify_sqlite`), **jobs=1, target dir C:/cb/kill4**, PostgreSQL 17 and MariaDB 11.4 (the pinned digests above) in containers of the run's own, removed afterwards. `--list` control 18; baseline 206 s build + 20 s test; limit 120 s. **18 tested: 18 caught, 0 missed, 0 unviable, 0 timeouts** (18 + 0 + 0 + 0 = 18). The red tests of each mutant, read from its cargo-mutants log:

| Mutant (`conformance.rs`) | Killed red by |
|---|---|
| `1379:9: replace trigger::clean -> Result<(), RelError> with Ok(())` | `trigger_leaf_drops_what_it_made_and_what_an_earlier_run_left`, `trigger_leaf_reports_an_unrelated_error_instead_of_taking_it_for_a_refusal` |
| `1439:23: replace match guard e.to_string().contains(WHY) with true in trigger` | `trigger_leaf_reports_an_unrelated_error_instead_of_taking_it_for_a_refusal` |
| `1439:23: replace match guard e.to_string().contains(WHY) with false in trigger` | `every_leaf_is_decided_on_mysql`, `every_leaf_is_decided_on_postgres` |
| `1473:9: delete match arm Dialect::Postgres in json` | `json_unconstrained_control_on_postgres_is_decided_not_unsupported` |
| `1505:27: replace != with == in json` | `every_leaf_is_decided_on_mysql`, `every_leaf_is_decided_on_postgres` |
| `1505:32: replace || with && in json` | `json_filter_that_finds_the_wrong_row_is_wrong` |
| `1505:50: replace != with == in json` | `every_leaf_is_decided_on_mysql`, `every_leaf_is_decided_on_postgres` |
| `1700:9: replace session_setting::clean -> Result<(), RelError> with Ok(())` | `session_setting_leaf_commits_one_transaction_and_rolls_back_the_other`, `session_setting_leaf_drops_what_it_made_and_what_an_earlier_run_left`, `session_setting_leaf_reports_an_unrelated_error_instead_of_taking_it_for_a_refusal` |
| `1737:23: replace match guard e.to_string().contains(WHY) with true in session_setting` | `session_setting_leaf_reports_an_unrelated_error_instead_of_taking_it_for_a_refusal` |
| `1737:23: replace match guard e.to_string().contains(WHY) with false in session_setting` | `every_leaf_is_decided_on_postgres` |
| `1758:23: replace && with || in session_setting` | `session_setting_leaf_commits_one_transaction_and_rolls_back_the_other` |
| `2108:38: replace && with || in certify_leaves` | `a_leaf_whose_controls_do_not_hold_is_not_enabled` |
| `864:16: delete ! in serializable` | `every_leaf_is_decided_on_postgres` |
| `864:20: replace && with || in serializable` | `every_leaf_is_decided_on_postgres` |
| `864:23: delete ! in serializable` | `serializable_where_both_transactions_are_refused_is_wrong`, `serializable_where_one_transaction_is_refused_passes` |
| `899:29: replace match guard rows.len() == 1 with true in serializable` | `serializable_where_the_row_vanishes_from_a_lock_probe_is_wrong` |
| `899:29: replace match guard rows.len() == 1 with false in serializable` | `every_leaf_is_decided_on_mysql` |
| `899:40: replace == with != in serializable` | `every_leaf_is_decided_on_mysql` |

Mutants killed by `every_leaf_is_decided_on_*` were killed by the earlier whole-suite tests; the survivors of the first run among these lines are the ones whose killers are the `rel_leaf_faults` tests (`:864:23`, `:899:29` true, `:1379`, `:1439:23` true, `:1473`, `:1505:32`, `:1700`, `:1737:23` true, `:1758`, `:2108`). Not covered: the `Failure::Backend` arms of the same leaves on other dialects.

#### Second run: `Sql::ty` and the two timeouts

Same throwaway shim (SQLite, never committed; `rel_certify_sqlite`, `rel_defective_sqlite`), **jobs=1, target dir C:/cb/kill5**, `--re 'conformance.rs:(348|349|425):'`, `--list` control 5, limit 120 s. The same test command as the mutation run (`cargo test -p persistant-relational --all-features`), unmutated, three timed runs: **4.6 s, 4.3 s, 4.4 s**, all exit 0. **5 tested: 3 caught, 0 missed, 0 unviable, 2 timeouts** (3 + 0 + 0 + 2 = 5): `:348:20` guard to `true` red by `without_transactions_statements_run_at_once_and_savepoints_are_no_ops`; `:425` `Sql::ty` to `""` and to `"xyzzy"` red by `column_types_follow_the_dialect`; `:348:20` guard to `false` and `:349:21` timed out (ratio 27, above), detected by timeout.

Every missed mutant of the `conformance.rs` rerun that this branch took on (the 29 of the server rerun, plus `Sql::ty`, which the SQLite-only run showed) now has a named killer, except `:376`, which is equivalent, reasoned, not proven. The 2 timeouts are counted separately, as detected by timeout (above).

## persistant-kv `conformance.rs` rerun (killers written for the survivors)

Rerun on a clean checkout of `c20ed9fd1790a89409b059d4057fcdc5cefc70cc`, scoped to the survivor lines: `cargo mutants -p persistant-kv --all-features --file crates/persistant-kv/src/conformance.rs --re 'conformance.rs:(432|841|954|967|1024|1043|1114|1310|1311|1345|1346|1370|1443|1454|1499|1500|1516|1690|1694|1841|1865):'`, **jobs=1, target dir `C:/cb/kv1`**, `--timeout-multiplier 3 --minimum-test-timeout 120`. `--list` control: **47** mutants. The unmutated baseline (`cargo test -p persistant-kv --all-features`) ran three times at 32.0, 30.7 and 30.7 s, all exit 0. Result: **19 caught + 26 missed + 2 unviable + 0 timeouts = 47.** (The first pass counted by line, not by mutant; this is the per-mutant count.)

The 26 missed, each with its killer. The killers are in `mod mutation_survivor_tests` in `crates/persistant-kv/src/conformance.rs`. "Red" below is a separate red-first run: the single mutation applied by hand to the file, the named test run alone, the file restored (checked byte for byte), exit 101 with that test among the failed ones. It is not the scoped `cargo mutants` rerun; that rerun on the committed killers is listed at the end.

| Mutant (`conformance.rs`) | Killer test | Red-first |
|---|---|---|
| `:1310:25` `*` to `/` | `a_blocked_call_is_wrong_only_past_three_bounds_and_two_seconds` | red |
| `:1311:18` `>` to `==`, `>` to `>=` | same | red, red |
| `:1345:38`, `:1499:34` `+=` to `*=` | `a_commit_refused_for_ever_is_wrong_after_ten_thousand_tries` | red, red |
| `:1443:34` `*` to `/` | `a_scan_that_tears_a_batch_late_is_still_caught` | red |
| `:1841:30` `==` to `!=` | `only_the_bounded_call_row_carries_the_call_bound` | red |
| `:841:48` guard to `true` | `a_window_that_allows_with_the_wrong_count_left_is_wrong_at_that_request` | red |
| `:954:21` `||` to `&&` | `an_update_whose_absent_key_reads_as_present_is_wrong_at_the_first_update` | red |
| `:967:9` `||` to `&&` | `a_declined_update_after_which_the_key_reads_wrong_is_reported_as_such` | red |
| `:1043:44` `||` to `&&` | `a_refused_replace_that_took_an_entry_with_it_is_reported_as_such` | red |
| `:1114:36` `||` to `&&` | `a_remove_that_leaves_the_record_is_reported_as_such` | red |
| `:1690:30` `||` to `&&` | `a_renew_that_is_refused_is_reported_as_such` | red |
| `:1694:20` guard to `true`, `:1694:35` `&&` to `||` | `a_holder_read_back_with_the_wrong_token_is_reported_as_such` | red, red |

`:1024:9` (`||` to `&&`, killer `an_absent_index_entry_that_reads_as_present_is_reported_as_such`, red) was not among the 26 missed in this run; its killer is there because the first-pass record listed it. Each killer asserts the text of the leaf's failure, so a mutant that fails some other check does not count. The wrapper they share (`Tampers`) has a positive control, `the_tampering_wrapper_is_correct_until_it_tampers`: with its tamper aimed at a leaf it does not touch, the leaf passes. The whole module is green on unmutated code (70 tests).

**Not killed.** `:1346:41` and `:1500:37` `>` to `>=` (the retry limit of 10000): a test would need each of the eight racers refused exactly 9999 times and then granted, and the racers do not run in step. I wrote such a test, `a_commit_granted_on_the_ten_thousandth_try_is_within_the_limit`; it **failed on the unmutated code**, so it was wrong, a defect found before it was committed, and I deleted it. These two mutants have **no killer**.

**Equivalent, by reading the code (reasoned, not proven):** `:1346:41` and `:1500:37` `>` to `==` (the leaf is wrong either way, with the same message, once a commit is refused 10000 or more times); `:1443:34` `*` to `+` (the readers stop when the writer is done, after about 60 scans each, before 80); `:1370:44` and `:1516:40` `+` to `*` (the numbers handed out are only checked to be distinct, and shifting them by one keeps them distinct); `:1454:46` `==` to `!=` (the page holds only the two keys, so the swapped lookup compares the same two values); `:1865:38` `&&` to `||` (every leaf has a known-bad control that fails and a reference that passes, so both controls hold for all of them); `:432:19` `*=` to `+=` and `/=` (only changes how long a stalled machine is retried; reached only on a stall).

**Tool rerun on the committed killers** (commit `3b2301afb7307a580e8dfb4f0ea168909fb74f1f`, same `--re`, `--list` control 47, jobs=1, target `C:/cb/kv2`, unmutated baseline passed): **34 caught + 11 missed + 2 unviable + 0 timeouts = 47**. The 11 missed are `:432:19` (two), `:1346:41` (two), `:1370:44`, `:1443:34` `*` to `+`, `:1454:46`, `:1500:37` (two), `:1516:40` and `:1865:38`: the two with no killer (`:1346:41` and `:1500:37` `>` to `>=`) and the nine reasoned equivalent above. A second version of the 10000th-try test (8 x 9992 refusals) also failed on the unmutated code, three runs out of three, and was not committed.

## persistant-kv `on_relational.rs`: all 165 mutants run (replaces the stopped 98-of-165 pass)

Run on `99f0c69` (`on_relational.rs` is the same in this PR), with the throwaway shim described above extended to every `persistant-sqlx` test file that names the relational store (21 targets, never committed), features `text-index,sqlite,mysql,postgres`, PostgreSQL 17 and MariaDB 11.4 containers, `PERSISTANT_REQUIRE_DATABASE=1`, `PERSISTANT_REQUIRE_MYSQL=1`, `--file crates/persistant-kv/src/on_relational.rs -j 1 --minimum-test-timeout 120` (automatic limit 3892 s; unmutated baseline 778 s). **165 tested in 19 hours: 122 caught, 8 missed, 10 timeouts, 25 unviable.**

Missed, by name (**killers not yet written, none claimed equivalent**): `:322:39` (`==` to `!=` in `open`), `:655:9` (`lock_clause` to `""`), `:766:9` twice (`batch_retries` to `0` and `1`), `:792:9` twice (`version` to `""` and `"xyzzy"`), `:796:9` (`call_bound` to `Some(Default::default())`), `:826:33` (`+` to `-` in `bounded_call_probe`).

Timeouts, counted neither caught nor missed: `:405:9` (`tx_exec`), `:415:9` (`tx_qry`), `:434:9` and `:460:27` (`claim_two_step`), `:552:32`, `:561:25`, `:563:28`, `:584:63`, `:584:68` (`apply_ops`), `:883:9` (`delete`). In the one log read (`:460:27`) tests of `kv_batch_stripes_mysql` were still running when the limit was reached; the other nine logs were not read.
