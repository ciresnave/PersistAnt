# Changelog

## 0.30.35 — test: persistant-kv `conformance.rs` survivors of a scoped `cargo mutants` rerun have named killers (13 tests in `mutation_survivor_tests`), two survivors are recorded as not killed, the rest as equivalent by reasoning

The rerun of `crates/persistant-kv/src/conformance.rs` at `c20ed9f` listed 47 mutants: 19 caught, 26 missed, 2 unviable, 0 timeouts. New tests for the survivors use a counted fault in a correct `MemoryKv` and assert the failure text; each was run red against its mutant by hand. `docs/MUTATION.md` has the record, including the one test that was wrong and was deleted before it was committed.

## 0.30.34 — test: persistant-relational mutation run recorded, with named killers for its survivors (wrapper, SQL helpers, leaf-internal faults on SQLite, PostgreSQL 17 and MariaDB 11.4); docs: the hello example says what a capability is; docs: README corrections from a claims census, a glossary of its undefined terms, the erased-delete detail moved to docs/ERASED-DELETE.md

First `cargo mutants` pass over `persistant-relational` (815 mutants, 391 missed, most not exercised by that crate's own tests), recorded in `docs/MUTATION.md` with a scoped rerun of `conformance.rs` against SQLite, PostgreSQL 17 and MariaDB 11.4 (jobs=1; image digests in the record). New tests: `tests/mutation_survivors.rs` (`Row::bytes`, `int`, `text`; `RelError::constraint`, `server_error`), unit tests pinning each leaf's known-bad controls, `rel_certify_sqlite` and `rel_certify_server` (the conformance suite on a real backend, rows pinned; the server one fails instead of skipping when `PERSISTANT_REQUIRE_*` is 1).
`examples/hello.rs` now says in a comment what a capability is (a cold reader of the hub card found the word undefined), and the README copy matches (`tests/readme_hello.rs`). No behaviour change.
The CI `portfolio` job's reusable CodeRipper workflow pin moves to 0.52.7 (`28e8dec`), which no longer reports WSP-013 falsely.
The record then lists, for each survivor of the `conformance.rs` rerun, the test that kills it and the mutant it fails on: `rel_defective_sqlite` (the `Defective` wrapper), unit tests for the SQL helpers, and `rel_leaf_faults` (a wrapper that alters one statement result, with the fault counted). One survivor (`DefectiveTx::rollback`) is argued equivalent, reasoned, not proven; two timeouts are counted as detected, with a three-run baseline stated.
In 0.20.0 to 0.30.21 the README said the key-value leases are `kv.lease`; that was incorrect: the capability id is `lock.lease`. In 0.18.12 to 0.30.21 it said the matrix has no `kv.batch_atomic.*` rows for `KvOnBlob`; that was incorrect: the matrix records every one as `no` (missing). It now says both correctly. It also tells how to run the Hello example from a checkout, and says the blocking-facade cost figures were measured once by hand and are not re-run by CI.
A cold reader of the README could not tell what a capability, leaf, kind, matrix, `Endpoint`, `ProviderNeeds`, fencing token, `unverified(no row)`, canary or `sqlite-full` is. A "Terms used in this file" section now says. The 300-word erased-delete bullet is in `docs/ERASED-DELETE.md` with the wording unchanged; the README keeps a short bullet and a link. The power-loss sentence now says it is about this `Store` and points to `fs-durable`. The Hello section now says it needs Rust 1.95, shows what a refusal and a failed assert look like (taken from a real run), and the registry section says how atomic replace is asked for (`blob.replace_atomic`) and that `fs` sets up its own scratch directory. "No SQL, yet" now says the `Store` has none.
Version numbers and commit ids in README prose now point to `CHANGELOG.md`, so they cannot go stale there.

## 0.30.33 — test: persistant-sqlx tests for two persistant-kv mutation survivors (the lost-key cap in durability verify, stale keys in the transaction leaf)

Adds a `durability_sqlite` assertion that `verify` lists exactly the first eight lost keys of a run that loses more, and a `kv_in_tx_sqlite` test that the transaction leaf passes when an earlier run left `new` and `claimed` behind. Both pass on unmutated code; the mutation effect was not re-measured (no new mutation runs were queued). `docs/MUTATION.md` says so.

## 0.30.32 — test: persistant-kv tests for the mutation survivors in stats, speed, fault, traced, copy, durability, tx_conformance and conformance

Adds unit tests in `persistant-kv` for the survivors of the mutation run in `stats.rs`, `speed.rs`, `fault.rs`, `traced.rs`, `copy.rs`, `durability.rs`, `tx_conformance.rs` and `conformance.rs` (the last with a `MemoryKv` wrapper that lies in one chosen way). `docs/MUTATION.md` records the scoped reruns with their `--list` controls, the survivors that remain and why, and what is still queued (`on_relational.rs`: 98 of 165 run, 67 queued, no result).

Dependencies moved to their newest crates.io versions, one commit each with `Cargo.lock`: tokio 1.55.0, uuid 1.30.0, napi 3.18.0, napi-derive 3.9.0, napi-build 2.8.0 and capant 0.1.38 (a patch release; the later breaking `Config::with` change is not applied). Each bump passed `cargo check --workspace --all-targets --all-features`.

## 0.30.31 — test: persistant-kv TextIndex tests, SQLite version-gate test, bound-transaction test; mutation record updated

Adds unit tests for `TextIndex` (`text.rs` had none), a `persistant-sqlx` test that `KvOnRelational::open` refuses SQLite older than 3.42, tests for `remove_prefix_erased` over SQLite, and a test for a bound `KvTx`. `docs/MUTATION.md` records the `text.rs` mutation run (107 mutants, a scoped rerun caught the 5 targeted survivors) and the partial shim runs, saying which mutants were queued and not run.

## 0.30.30 — persistant-kv mutation run: tests for the survivors so far, the rest listed with reasons

persistant-kv mutation run (first pass over 23 files) and tests for the survivors so far; the survivors still open, and the text index's missing unit tests, are listed by name in `docs/MUTATION.md`. Tests and docs only.

## 0.30.29 — persistant-sqlx mutation run: tests for the survivors, the rest listed with reasons

`cargo mutants -p persistant-sqlx --all-features` run in ten file groups (575 mutants; 320 caught, 116 missed, 5 timeouts, 134 unviable; `docs/MUTATION.md`). New tests kill most survivors: error classes of the three backends and the shared PostgreSQL `classify`, the migration ledger reads, rollback on a connection the server ended, the profile accessors and builders, `PgSession` setters, the `testdb` sweep, template name and retry paths, dump ledger/row/trigger/file-name/passphrase checks, the plain `Runner` methods of the bridge, and the Windows `-wal`/`-shm` ACL rules. The rest are listed with reasons. Tests only; no code or version change.

## 0.30.28 — persistant-opendal mutation run: tests for the survivors, the rest listed with reasons

Tests and documentation only. A `cargo mutants --all-features` run over `persistant-opendal` (330 mutants, `-j1`) left 14 missed; new tests in `tests/mutation_survivors.rs` kill 8 of them. The other 6 are Unix-only code that Windows does not compile, or equivalent as measured, and are listed with reasons in `docs/MUTATION.md`, together with the 5 timeouts.

## 0.30.27 — persistant-tokio-postgres mutation run: tests for the survivors

Tests and documentation only. A `cargo mutants --all-features` run over `persistant-tokio-postgres` (138 mutants, `-j1`, against a `postgres:17` container) left 7 missed; new live tests in `tests/live.rs` (Debug output, explicit rollback and commit with the reported row count, SQLSTATE classes 08 and 57P, a rollback on a connection the server ended) kill 5 of them. The two that remain need a TLS server and are listed in `docs/MUTATION.md`; the TLS tests were not part of the run.

## 0.30.26 — persistant-redis mutation run: tests for the survivors

Tests and documentation only. A `cargo mutants --all-features` run over `persistant-redis` (105 mutants, `-j1`, against a `redis:8` container) left 12 missed and 5 timeouts; new unit tests in `src/lib.rs` and a live test in `tests/live.rs` kill 11 of the misses and 3 of the timeouts. What remains is listed in `docs/MUTATION.md`: one mutant that differs only at the last millisecond of a key's life, and two `data_prefix` mutants detected by the test timeout. The durability test (needs Docker control) was not part of the run.

## 0.30.25 — persistant-macros mutation run: 81 survivors killed with tests, the rest listed with reasons

Tests and documentation only; no change to what the macros expand to. A `cargo mutants --all-features` run over `persistant-macros` (447 mutants, `-j1`) left 94 missed; `survivors` test modules in `sqlx_bridge.rs`, `sqlx_offline.rs`, `imp.rs` and `rows.rs` kill 83 of them. The 11 that remain are listed in `docs/MUTATION.md` by name: the proc-macro entry points (only the PostgreSQL integration tests run them), three equivalent mutants, and two guards on stray punctuation. The nine timeouts are `rewrite_params` loop mutants.

## 0.30.24 — cargo doc job back on the newest nightly

CI only. The "cargo doc (stable, and as docs.rs builds it)" job no longer pins `nightly-2026-12-17`: the Rust revert (rust-lang/rust#167808) is in nightly-2026-12-19, on which `opendal-core` 0.60.0 compiles again and the workspace `cargo doc` with `--cfg docsrs` and every feature passes (checked locally on that nightly). ROADMAP row 71 records the result.

## 0.30.23 — persistant-migrate mutation confirm run, persistant-kv doc note

Documentation only. `docs/MUTATION.md` records the clean `-j1` confirm run over persistant-migrate (87 mutants: 77 caught, 1 missed as an equivalent mutant, 9 unviable), correcting the earlier "all nine killed". ROADMAP row 71 notes that `cargo doc -p persistant-kv --all-features` also fails on nightly-2026-12-18 (E0311 in `tx_conformance.rs`) and passes on the pinned nightly-2026-12-17.

## 0.30.22 — row 47 quiet-box result, cargo doc job pinned to nightly-2026-12-17

Documentation and CI only; no crate code changes. `bench/mysql-store-lock-quiet.txt` records the quiet-box MySQL and MariaDB run of the striped batch locks (store ms per call at 8 workers: 7.60 to 2.34 on MySQL, 7.54 to 2.32 on MariaDB; median of 3 runs). The CI job "cargo doc (stable, and as docs.rs builds it)" now uses `nightly-2026-12-17`, because later nightlies do not compile `opendal-core` 0.60.0 (apache/opendal#9836); the comment in `ci.yml` names the removal trigger. `docs/MUTATION.md` records that every run used `-j1` and notes the one run to be repeated.

## 0.30.21 — typed records on the blocking registry handle

`blocking::registry::KvHandle::put_record` and `get_record`: the typed record of `persistant::put_record` for synchronous callers, on the handle's own worker (no thread or runtime per call, no compare-and-swap). Same `{kind, schema, data}` envelope as `Store`. It moves the typing, not the data.

## 0.30.20 — typed records with schema versions over any key-value backend: `put_record` and `get_record` (ROADMAP row 70)

`persistant::put_record(kv, key, ttl, &record)` and `persistant::get_record::<_, R>(kv, key)` store and read a `Record` in the same `{kind, schema, data}` envelope as `Store::put_record`, over any `KvBackend`, so a program on the registry (`Handle::kv()`) has them on `fs` and `memory` too, where `update_record` (which needs compare-and-swap) is refused. An older schema goes through `Record::upgrade`; a newer one, another kind or damaged bytes are refused. Error type `RecordError`. It moves the typing, not the data: `Store` and the registry lay keys out differently on `fs`. `tests/kv_records.rs`: the bytes equal `Store`'s both ways, upgrade, the three refusals, a ttl with a no-ttl control, and a backend without compare-and-swap. `docs/REGISTRY-FOR-STORE-USERS.md` gains the row.

## 0.30.19 — tests for survivors of cargo-mutants runs over persistant-migrate, persistant-relational and persistant-blob; docs/MUTATION.md lists the rest (tests and docs only)

New tests kill survivors of `cargo mutants` runs: the snapshot-only flags of `persistant-migrate`, `parse_bound` and MariaDB's declared durability in `persistant-relational`, and in `persistant-blob` the error kind, the default ceiling, `declared_durability_with`, the key layout, the tag hash, the pattern-listing and streaming defects, `OpCount::errors`, and the `Instrumented` and `Traced` wrappers. `docs/MUTATION.md` gains the `persistant-blob` result with its justified survivors by name, a note that `persistant-c` cannot be measured by `cargo mutants`, and the rule to pass `--all-features`. No library code changed.

## 0.30.18 — CI

The `deny` job's cargo-deny action is repinned to the fix that restores the Docker action's `--all-features` default (coderipper 0.52.7); the job name, the checks and `deny.toml` are unchanged.

## 0.30.17 — tests for the survivors of a cargo-mutants run over persistant-migrate; one more justified row in docs/MUTATION.md (tests and docs only)

A `cargo mutants` run over `persistant-migrate` (87 mutants) missed nine. New tests pin the exit codes 3 to 7, both PostgreSQL URL spellings, the refusal of the snapshot-only flags by `up`, `status` and `verify-fresh`, and the newline joining of migration files that end without one. `docs/MUTATION.md` gains the `persistant-migrate` result and the one `persistant-core` survivor that cannot be reached. No library code changed.

## 0.30.16 — tests for the survivors of a first cargo-mutants run over persistant-core; docs/MUTATION.md lists the rest with reasons (tests and docs only)

A first `cargo mutants` run over `persistant-core` found 77 changes the tests did not notice. New tests kill them (secret equality and redaction, the matrix text adapter, provider selection text and ranking, benchmark date and parsing helpers, the owner-only ACL on Windows, the rename retry); `docs/MUTATION.md` says how to run it and lists the survivors that stay, each with its reason. No library code changed.

## 0.30.15 — CI

The `deny` job runs cargo-deny from the checksummed release binary of CodeRipper's composite action (cargo-deny 0.20.2, SHA-256 checked, no Docker Hub pull, which throttles) instead of the EmbarkStudios Docker image. The job name, the checks and `deny.toml` are unchanged.

— lane: coderipper

## 0.30.14 — the Go and .NET callers of persistant-c also make the relational calls on SQLite (scripts only)

`scripts/wrapper-check/run.py` now has each of the Go and .NET callers open a new SQLite file through `persistant_rel_open`, create a table, insert a row with an integer and a text parameter, query it and read both values back through `persistant_rows_value` (the `persistant_value` struct crosses by pointer), and compare the id with the one it was told to expect; told a wrong one, each must fail. No library change; nothing public changes.

## 0.30.13 — ROADMAP row 39 no longer says "unreleased"; the OpenDAL matrix comments say how they differ from SQLite (docs and comments only)

`ROADMAP.md` row 39: the text-index steps are released (they said "unreleased at writing"); the prefix queries are 0.28.0. A comment in `tests/checked_in_matrix_opendal.rs` and the OpenDAL compare step of `ci.yml` now say that older OpenDAL rows stay, unlike SQLite since 0.30.0, and point at row 69. No behaviour change.

## 0.30.12 — Redis power-cut harness written, not run (scripts and an example only)

`scripts/machine-durability/run.ps1 -RedisBinary` now has a Redis step: `redis` (`appendonly yes`, `appendfsync always`, must HOLD every acknowledged key) and `redis-off` (`appendfsync no`, the known-bad control, must LOSE in at least one cycle or the step fails), with a new guest example `crates/persistant-redis/examples/machine_vm_redis.rs` (the same keys and values as `machine_vm`) and `redis-server` in `guest-user-data.yaml`. **Nothing was run**: the base image needs rebuilding and a person runs it first; the workflow does not pass `-RedisBinary` yet, so no push triggers it. No `kv.durability.machine` claim for Redis is made or changed. Nothing public changes.

## 0.30.11 — CI runs the Node.js, Python and C bindings on Windows and macOS, and the Go and .NET callers of persistant-c (CI and scripts only)

New CI jobs `bindings-os` (Node.js and Python on windows-latest and macos-latest, the C smoke program with sanitizers on macOS) and `wrapper-check` (the Go and .NET callers of the built `persistant_c.dll` on windows-latest, with Go and .NET 11 from the setup actions). The existing binding jobs and their names are unchanged (branch protection requires them). `scripts/wrapper-check/run.py` now prefers the per-user toolchain directory only when it exists, so a runner with Go and .NET on PATH works. Nothing public changes.

## 0.30.10 — README brought up to 0.30.x (docs only)

`README.md`: the OpenDAL version in the `fs` create-if-absent paragraph is 0.60 (was 0.59.4) and says the registry's `fs` blob driver creates exclusively under `atomic_write_dir`; the feature list names `registry-redis`, `registry-tokio-postgres`, the SQL and record features and `text-index`; `sqlx-driver` no longer claims PostgreSQL (its own feature since 0.30.0); the backend names include `tokio-postgres`, `redis` and `valkey`. Nothing else changes.

## 0.30.9 — docs.rs builds with feature badges; CI builds the documentation with warnings as errors (docs and CI only)

Every library crate now has `[package.metadata.docs.rs]` (`all-features`, `--cfg docsrs`) and `#![cfg_attr(docsrs, feature(doc_cfg))]`, so docs.rs shows which feature gates an item. A new CI job `docs` runs `cargo doc` on stable and as docs.rs builds it (nightly) with `-D warnings`; it found five broken intra-doc links, now fixed (a private constant in `persistant-opendal`, `Migrates::migrate` and `TlsPolicy::Require` in `persistant-sqlx`, `Workload::id` and a `durability` link in `persistant-core`). No code change.

## 0.30.8 — capant 0.1.27; UPGRADING headings name the real versions (docs and a dependency bump)

`capant` goes from 0.1.20 to 0.1.27 (the only dependency behind; no code change was needed, the capant view and gate tests are run before this merges). `docs/UPGRADING.md`: the headings that said "Next breaking release" and "The release after 0.20.0" now say 0.30.0, 0.29.0, 0.25.0 and 0.21.0, in descending order.

## 0.30.7 — DESIGN-BINDINGS 7.2 points at the Go and .NET wrapper check (docs only)

`docs/DESIGN-BINDINGS.md` 7.2 now names `scripts/wrapper-check/`: a Go caller and a .NET caller of the built C library that check `persistant_abi_version()` against the header, run on Windows with per-user toolchains and not in CI. Documentation only; nothing public changes.

## 0.30.6 — Go and .NET callers of persistant-c check the ABI version (scripts only)

`scripts/wrapper-check/run.py <persistant_c.dll>` runs a Go program and a .NET program that each load the built C library and compare `persistant_abi_version()` with `PERSISTANT_ABI_VERSION` in `persistant.h`; a wrong expected number must fail each, and a missing Go or .NET fails the check instead of skipping it. Run locally on Windows with per-user toolchains (CireSnave approved the install in the lane session, 2026-12-16); not in CI. Verified: both callers read 1 and refused 2, and a toolchain directory with no Go fails the check. Nothing public changes.

## 0.30.5 — C header ownership rules are checked by a test (tests and docs only)

`crates/persistant-c/tests/header_ownership.rs` reads `include/persistant.h` as text and checks that every out-parameter that hands the caller something to free (`char **`, `persistant_buf *`, `persistant_T **`) has a release function in one table, that each release function is declared as `void f(T)`, and that the header's rules comment names them. Four known-bad copies of the header (a new handle with no release function, a removed release function, a release function returning `int`, a name missing from the comment) each fail it. `docs/DESIGN-BINDINGS.md` 7.2 says what it covers and what it does not (no sanitizer run). Nothing public changes.

## 0.30.4 — `delete_erased` shares the pinned `delete` statement; ROADMAP row 59 says which side moves (tests and docs only)

`KvOnRelational::delete_erased` now sends the crate-private `DELETE_SQL` constant that `delete` sends, instead of its own copy of the text, so the per-dialect pin in `translate.rs` (`delete_translates_to_the_pinned_text_per_dialect`) covers it too; the statement is unchanged. ROADMAP row 59 records which side moves for each of the three SQLite DDL differences between UniSQL's output and the hand-written table. Verified: `persistant-kv` lib tests and the `kv_delete_parity` SQLite test pass; no server run here.

## 0.30.3 — the expiry/count parity test no longer shares a database file between parallel tests (test only)

`persistant-sqlx/tests/kv_expiry_count_parity.rs` named its temporary database by the clock in nanoseconds; on macOS the clock ticks in microseconds, so two of its three parallel tests could pick the same file and the second `INSERT` failed with a unique violation (seen on #320's macOS SQLite job, which is not a required check, after #319 merged). The name now also carries a per-process counter. Nothing public changes.

## 0.30.2 — UniSQL parity pins for `ttl_remaining`, `purge_expired` and `count` (tests only)

The statements behind `KvOnRelational::ttl_remaining`, `purge_expired` and `count` are now named functions (`ttl_remaining_sql`, `purge_expired_sql`, `count_query`; crate-private, same text as before) and are pinned per dialect: PostgreSQL unchanged, SQLite and MySQL/MariaDB as UniSQL 0.36.2 writes them, with a known-bad control. `persistant-sqlx/tests/kv_expiry_count_parity.rs` runs each translated statement on live SQLite beside an independent hand-written one over the same rows (live, expired, no-expiry, binary key, two prefixes). Mutations seen red: the TTL comparison reversed, the purge comparison reversed, the count's upper bound dropped. No MySQL or MariaDB server run here; the translated text is pinned only.

## 0.30.1 — persistant-c: `persistant_abi_version()`, and a test that keeps the header and the library in step

The C ABI reports its version: `persistant_abi_version()` returns `ABI_VERSION` (1), and `persistant.h` carries the same number as `PERSISTANT_ABI_VERSION`, so a wrapper in another language (Go over cgo, .NET over `DllImport`) can refuse a library built for another number before it calls anything. The number rises when an older caller would misread a signature, a struct layout or a `persistant_status` value; adding a function does not raise it. `crates/persistant-c/tests/header_matches_library.rs` reads the header and `src/lib.rs` and `src/rel.rs` as text, with no C compiler, and fails on a differing function signature, a differing field of `persistant_buf` or `persistant_value`, a differing `persistant_status` number, or a differing version. It found no difference in the current header. Checked: known-bad controls inside the test for each kind of fault (a parameter type, a return type, a missing function in each direction, a status number, a struct field, the version), and a mutation of the real header (a dropped `const` on `persistant_kv_delete`) seen red and restored; the built DLL returns 1, the number in the header. `smoke.c` gains one case for it that has not been compiled here: CI is its first run.

## 0.30.0 — **BREAKING**: PostgreSQL is its own feature of `persistant-sqlx`

`sqlx`'s `postgres` driver is no longer compiled into every build of `persistant-sqlx`. `PgBackend`, `PgTx`, `TestDb`, `persistant_sqlx::native` and `persistant_sqlx::advisory` are behind the new feature `postgres`; `dump` and `bridge` switch it on themselves. At the root, `registry-postgres` enables it and `registry-sqlite`, `registry-mysql` and `sqlx-driver` do not, so a file-store, SQLite or MySQL build no longer compiles `sqlx-postgres` (Synapse ROADMAP row 44). A program that named `persistant::sqlx_driver::PgBackend` with only `sqlx-driver` on, or `persistant_sqlx::PgBackend` with default features, must turn the feature on: `docs/UPGRADING.md` has the steps. `persistant-migrate` and `persistant-tokio-postgres` enable it for themselves. The crate's own tests and examples turn it on through a dev-dependency on itself, which adds one line to `Cargo.lock`. No stored data changes.

**Also Breaking: `matrix/sqlx-sqlite.tsv` records only the bundled SQLite of this release (3.54.1).** The rows for 3.51.3 are gone, and the promise that older bundled SQLite versions stay in the file ("a lockfile that still resolves them is served") is withdrawn (pm-ants ruling, 2026-12-16; CireSnave's rule that every dependency is on its latest version). A program whose lockfile still resolves SQLite 3.51.3 now gets no matrix row, so a provider that needs a certified leaf on SQLite is reported unmet until it updates `libsqlite3-sys`; it is not answered from another version's rows. `tests/checked_in_matrix_sqlite.rs` (`an_older_bundled_sqlite_gets_no_row`) and `src/registry.rs` pin that. The OpenDAL matrix keeps its own policy (older versions stay).

Checked: `tests/driver_features.rs` reads which sqlx features each persistant-sqlx feature enables and asks `cargo tree -i sqlx-postgres` through the root crate (positive control `registry-postgres`; two mutations seen red). `persistant-sqlx` passes clippy with `-D warnings` for no features, `sqlite`, `mysql`, `postgres` and all together (libraries, tests, examples); not run against a server here, so the PostgreSQL, MySQL and MariaDB jobs are the first run of its tests.

## 0.29.10 — MariaDB declares the `Process` durability class

`kv-on-relational:mariadb` (registry id `mariadb`) now declares `Process` in `persistant-kv` and `persistant-relational`, where it declared nothing and so was refused by any need above `Volatile`. The evidence is `persistant-sqlx/tests/durability_mysql.rs`, which kills a client process after it acknowledged writes and requires every key afterwards; the CI job `mariadb` now runs it against MariaDB 11.4 (it already ran against MySQL). It is not `Machine`: no power-loss run exists for MariaDB, and that run needs a guest image with MariaDB. A need for `Process` that named MariaDB and was refused now opens it; the binding tests (C, Node, Python) ask for `process` on MySQL and MariaDB alike. This text is true only when the PR's own `mariadb` job is green; the declaration was written before that run.

## 0.29.9 — Bindings: streamed blob writes and `read_range_if` in Python, Node and C

The blob kind of the three bindings gains the two calls they lacked. A streamed write opens a writer on a key: `Blob.write_stream(key, atomic=False)` in Python (a context manager: leaving it normally finishes, an exception aborts), `writeStream(key, {atomic})` in Node (`write`, `finish`, `abort`, and `await using` aborts), and `persistant_blob_write_stream` with `persistant_blob_writer_write`, `_finish`, `_abort` and `_free` in C (`finish` and `abort` consume the writer; a second call at once on one writer is refused with `invalidArgument` in Python and Node). `read_range_if` (Python `read_range_if`, Node `readRangeIf`, C `persistant_blob_read_range_if`) reads a byte range only while the stored value still has a given tag; a value that changed is the new error kind `changed` (`PERSISTANT_CHANGED = 24` in C, `"changed"` in Node's `ErrorKind`). The registry refuses a backend without the capability when the store is opened, as for every other call.

Checked: Python and Node tests for the writers, each with a known-bad control and a mutation seen red (an exception that finishes instead of aborting; disposal that finishes), and the Node `readRange` and streamed-write tests run on Windows (9 of 9 blob tests). The C functions were exercised through the built DLL with `ctypes`. `read_range_if` has no backend that declares `blob.read_range.consistent`, so only its `unsupported` refusal is tested; the `changed` path has no registry backend to run on. The new cases in `crates/persistant-c/tests/smoke.c` have not been compiled here: CI is their first run.

## 0.29.8 — Tests: the SQL `kv-on-relational` sends is pinned, per dialect, against what UniSQL translates it to

The statements `KvOnRelational` runs (get, put, delete, put-if-absent, compare-and-swap, compare-and-delete, the ordered and prefix scans, count, the TTL sweep, the MySQL and MariaDB two-step claim, and `batch`'s locking read) are now pinned as text for PostgreSQL, SQLite, MySQL and MariaDB, including the order MySQL's positional parameters are bound in. UniSQL's SQLite DDL for the table is probed against the hand-written one: it differs in three documented ways (`STRICT`, `NOT NULL` on `k`, quoted identifiers). Live SQLite tests run each operation against an independent statement or a Rust model on twin databases (`kv_get_parity`, `kv_put_parity`, `kv_delete_parity`, `kv_conditional_parity`, `kv_scan_parity`). `claim_two_step` and `batch` now build their statements from the same functions the pins cover; the SQL text is unchanged. Each test has a known-bad control and a mutation seen red. MySQL and MariaDB are text pins only here; their live runs are CI's.

## 0.29.7 — ranged reads in the C, Python and Node bindings; the driver features are tested; dependencies refreshed

`persistant-c`, `persistant-python` and `persistant-node` (none published) gain a ranged read of a blob: `persistant_blob_read_range`, `Blob.read_range` and `readRange` (BigInt offsets, so an offset above 2^53 is exact; a negative or 2^64 value is refused). A range past the end returns the bytes that exist; an absent key is not found. Python and Node ran locally on Windows, each with its mutations seen red; the C function and its `smoke.c` cases have not been compiled where this was written, so CI is their first run.

`persistant-sqlx` has a test that `sqlite` and `mysql` are separate driver features (the default build has neither). `examples/matrix_mysql.rs` runs its generator on a 64 MB stack thread, as `matrix_sqlite` does; it compiles and has not been run here. `cargo update` moved five packages (`autocfg`, `hpke`, `tracing`, `tracing-subscriber`, `rustc-hash`); afterwards `cargo update --dry-run` locks nothing further. `capant` is required at 0.1.20.

Docs: `fs-durable` on Windows in UPGRADING, the `mysql` and `mariadb` ids refusing each other's server, the README hello program's output, `docs/DESIGN-CAPANT-TYPES.md` (CapAnt chose to keep the two type sets), and a design note for streamed writes and for Go and .NET. ROADMAP rows 15, 53 and 68 and the dependency table are brought up to date.

## 0.29.6 — `fs-durable` on Windows, with a power-cut proof on NTFS

`OpendalBlob::sync_directories` was a no-op on Windows. With a scratch directory it now flushes every directory from the
key's own up to the root (`FlushFileBuffers` on a handle opened with `FILE_FLAG_BACKUP_SEMANTICS`) before a change
returns, and a directory that cannot be flushed is an error (tested by denying the user write access to the root). The registry id `fs-durable` is now offered on Windows too, declaring `Machine` for the blob and key-value leaves at the scope its power-cut rows prove: `create_exclusive`, `write`, `replace_atomic`, `delete`, `append` and the key-value `put` each survived 3 of 3 cuts of a Windows Server 2025 guest on NTFS under Hyper-V (`matrix/opendal-machine-windows.tsv`, `scripts/machine-durability/run-windows.ps1`), with the known-bad control (an unflushed write) losing every file. The stores without the directory flush held too, so that run does not show what the flush adds on NTFS. Unverified: host power loss, the disk's cache, other filesystems.

## 0.29.5 — the MySQL and MariaDB driver keeps the server's SQLSTATE and message

`persistant-sqlx` (feature `mysql`): `UniqueViolation`, `ForeignKeyViolation`, `CheckViolation` and `NotNullViolation` now carry a `ServerError` with `sqlstate` and `message` (`RelError::server_error()`, and `server` in the bindings). MySQL reports no table, column or detail, and the driver reports no constraint name. The message can quote row values. An error the driver does not classify is still `Backend`. Tested on MySQL 8.4 and MariaDB 11.4 (`tests/server_error_mysql.rs`).

## 0.29.4 — relational bindings in Python and C, and on MySQL and MariaDB

`crates/persistant-python` (not published) gains `open_rel`: `execute`, `execute_erased`, `query` and transactions (`begin`, and `transaction`, which commits when the block ends and rolls back when it raises). `crates/persistant-node` now opens `mysql` and `mariadb` as well. The C ABI (`crates/persistant-c`, not published) gains `persistant_rel_*`, `persistant_tx_*` and `persistant_rows_*`, with tagged values, result handles and a status per kind of `RelError`. CI runs the three bindings' relational tests against PostgreSQL, MySQL and MariaDB. `docs/DESIGN-BINDINGS.md` section 6 is corrected on two points the tests found: a `TINYINT(1)` holding 0 or 1 reads as a boolean on MySQL and MariaDB, and their driver reports an error's kind without server fields.

## 0.29.3 — relational kind in the Node.js binding

`crates/persistant-node` (not published) gains `openRel`: `execute`, `executeErased`, `query` and transactions, with values crossing as the kind the library has and errors as one kind per `RelError` variant (`docs/DESIGN-BINDINGS.md` section 6). Built for SQLite and PostgreSQL; MySQL, MariaDB, Python and C do not have it.

## 0.29.2 — fresh-lock issue text fixed; wrong-password tests against real servers

The weekly fresh-lock workflow wrote "a consumer on a fresh lockfile is refused at `open_named`" into its issue even when it had found no new rows. It now says that only when there are rows to record; otherwise it names what did not finish and asks for the run to be read (#307: the macOS job never got a hosted runner, and Linux and Windows found no new row).

Tests only: `open_named` given the wrong password by a real PostgreSQL (`postgres` and `tokio-postgres` ids) or MySQL/MariaDB returns the server's refusal without the password in `Display`, `Debug` or `source()` (ROADMAP row 24).

## 0.29.1 — `KvOnRelational` creates its MySQL and MariaDB table through UniSQL

`persistant_kv` on MySQL and MariaDB is now UniSQL's translation of one PostgreSQL `CREATE TABLE` with a
bounded `bytea` key, instead of a hand-written statement. The columns are unchanged (compared on each server
through `information_schema`); existing tables are left alone. SQLite stays hand-written, because UniSQL writes a
`STRICT` table there. ROADMAP row 59.

## 0.29.0 — **BREAKING**: minimum Rust 1.95; `unisql` 0.36 and OpenDAL 0.60

Dependencies moved to their latest versions: `unisql` 0.29.1 to 0.36.2, `opendal` 0.59 to 0.60.0 (which needs
Rust 1.95, so every crate here now does), `windows-sys` 0.61 to 0.101, and the lockfile's compatible updates.

## 0.28.11 — `fs-durable` declares `Machine` for the key-value store

- `fs-durable` declares `Machine` for the key-value leaves too, not only the blob leaves. `put` of the key-value store over it was power-cut in a Hyper-V guest (ext4) and held 3 of 3 cuts, 300 acknowledged keys each (run 48947245435; row `kv.durability.machine`, backend `opendal-fs-sync-kv`, in `matrix/opendal-machine.tsv`); `delete` and `put_if_absent` rest on the blob `delete` and `create_exclusive` rows beneath it. New `persistant_kv::choose::declared_durability_with`. NTFS, macOS, host power loss and the disk cache stay unverified. ROADMAP row 33.

## 0.28.10 — `fs-durable` covers `append`

`append` on `OpendalBlob::fs` with `sync_directories` was power-cut in a Hyper-V guest (ext4) and held 3 of 3 cuts, 300 acknowledged records each, 20 records to a file in new subdirectories (run 48939302518; row `opendal-fs-sync-append` in `matrix/opendal-machine.tsv`). The `Machine` claim of `fs-durable` for the blob leaves now covers `append`, and says so in the listing and the docs. New machine-test target `opendal-fs-sync-append`; `persistant_opendal::machine::blob_durable_row` gives it a row with `op=append`. The key-value store over `fs-durable` stays at `Process`. ROADMAP row 33.

## 0.28.9 — power-cut rows for write, replace_atomic and delete under sync_directories

The machine-durability test (`scripts/machine-durability/`) now also cuts the power of its Hyper-V guest during `write`, `replace_atomic` and `delete` on an `fs` store opened with `sync_directories()` (targets `opendal-fs-sync-write`, `-sync-replace`, `-sync-delete`; for delete, every acknowledged file must stay absent). Run 48883562824: each held 3 of 3 cycles (300 acknowledged each) with both controls passing, on ext4 under Hyper-V; the rows are in `matrix/opendal-machine.tsv` under the config fact `op=<operation>`. The registry id `fs-durable` now states its Machine claim for `create_exclusive`, `write`, `replace_atomic` and `delete`; `append` has no power-cut row of its own, and NTFS, other filesystems, macOS, host power loss and the disk's cache stay unverified.

## 0.28.8 — registry id fs-durable (Unix)

New registry id `fs-durable` (Unix only): `fs` opened with `OpendalBlob::sync_directories`, so the file and every directory up to the root are synced before a change returns. It is listed at `Machine` for the blob leaves, scoped to what one power-cut row proves (`create_exclusive` of keys in new subdirectories, 3 of 3 cuts of a Hyper-V guest on ext4); `write`, `replace_atomic`, `append` and `delete` have no power-cut row of their own, and NTFS, macOS, host power loss and the disk's cache are stated unverified in the id's notes. The key-value store over it stays at `Process`. `fs` is unchanged. `OpendalBlob::sync_directories` now adds the config fact `sync_directories=on`, under which new matrix rows are recorded; `persistant_blob::choose::declared_durability_with` reads it.

## 0.28.7 — registry ids for Redis, Valkey and tokio-postgres

New feature `registry-redis` (part of `all-backends`) adds the registry ids `redis` and `valkey`, and re-exports
`persistant-redis` as `persistant::redis`. They open from a URL; a connection without TLS is refused unless
`OpenOptions::with_redis` allows it, which also sets the key namespace, a private CA and the reply timeout
(`OpenError::RedisOptionsUnsupported` on any other id). No durability class is declared, since what survives a crash is the
server's setting, so a need above Volatile does not list them. A newer patch of a recorded server version opens and says
so in `Handle::version_notes`. `RedisOptions` now implements `PartialEq` and `Eq`. Tested against Redis 8 and Valkey 8
(`tests/registry_redis.rs`, run by the CI `redis` job).

New feature `registry-tokio-postgres` (part of `all-backends`) adds the registry id `tokio-postgres`: PostgreSQL through
`persistant-tokio-postgres`, with no sqlx needed, re-exported as `persistant::tokio_postgres_driver`. It offers what
`postgres` offers except `rel.bulk_copy`. TLS policy and pool bounds come from `OpenOptions::with_tokio_postgres`
(`OpenError::TokioPostgresOptionsUnsupported` on any other id). Tested against a real PostgreSQL
(`tests/registry_tokio_postgres.rs`, run by the CI `postgres` job).

## 0.28.6 — matrix rows for Redis and Valkey

`matrix/redis-redis.tsv` (Redis 8.12.2) and `matrix/redis-valkey.tsv` (Valkey 8.1.13) are checked in from the CI `redis`
job's artifacts, unedited; the job now fails if a fresh run differs. Every key-value leaf is on except `kv.bounded_call`
(no call timeout configured). The registry has no id for either yet.

## 0.28.5 — blob store in the C ABI

`persistant-c` (not published) gains `persistant_blob_open` and `persistant_blob_read`, `_write`, `_delete`, `_stat`,
`_list`, `_create_exclusive`, `_replace_atomic`, `_append` and `_close`, through the registry, so needs are refused as
in Rust. `needs` must name a `blob.*` capability. Ranged reads and streamed writes are not bound (`tests/smoke.c`).

## 0.28.4 — blob store in the Python binding; sqlx check with date and time values

Fixed: with feature `sqlx-query-checked`, `sqlx_query!`, `sqlx_query_as!` and `sqlx_query_scalar!` did not compile
when a parameter or column was a date or time, because sqlx's macros do not know `jiff`. In the never-run check only:
a date or time argument is not type-checked by sqlx (the others still are), and a statement with a date or time column
is checked by `query_as_unchecked!`, which verifies the SQL, the parameter count and the column names but no types.
The bridge now looks for `.sqlx` data where sqlx does, not only in `SQLX_OFFLINE_DIR`
(`crates/persistant-sqlx/tests/sqlx_checked_dates.rs`).

`persistant-python` (not published) gains `open_blob`: `read`, `write`, `delete`, `stat`, `list`, `create_exclusive`,
`replace_atomic` and `append`, through the registry, so needs are refused as in Rust. `needs` must name a `blob.*`
capability. Ranged reads and streamed writes are not bound (`tests/test_blob.py`).

## 0.28.3 — blob store in the Node.js binding; array parameters can be assigned to a column

`persistant-node` (not published) gains `openBlob`: `read`, `write`, `delete`, `stat`, `list`, `createExclusive`,
`replaceAtomic` and `append`, through the registry, so needs are refused as in Rust. `needs` must name a `blob.*`
capability. Ranged reads and streamed writes are not bound (`test/blob.test.mjs`).

Fixed: `sqlx_query!` with an array parameter used as a plain value (`SET tags = $1`) compiled and then failed at run
time with "parameter $1 is an array, but the statement uses it as a single value". On PostgreSQL it now runs when sqlx
describes the parameter as an array. `persistant_relational::prepare_hinted` is new.

## 0.28.2 — `blob.durable` row for `opendal-fs-create`; machine test removes VMs left by dead runs

A reboot in the middle of `scripts/machine-durability/run.ps1` left its `pa-durability-run-<PID>` VM registered, and once that
VM's configuration was gone every `Get-VM` threw, so later runs failed at preflight. The script now first removes, through
WMI, any such VM whose PID is not a running PowerShell. Checked by hand on Hyper-V with three throwaway VMs: the one with a
dead PID was removed; the one with a live PID and the one with a different name stayed. The wiped-configuration state itself
was not reproduced.

`persistant_opendal::machine::blob_durable_row` now also gives a row for `opendal-fs-create` (`atomic_write_dir` and
`sync_directories()`, measured with `create_exclusive` of keys in new subdirectories), and `run.ps1` writes it to the
generated matrix.
Power-cut in run 48724425638 it held 3 of 3 cycles with both controls as required, and the row is in
`matrix/opendal-machine.tsv`.

## 0.28.1 — Added

`kv.in_relational_transaction`, work order 3: the trait `KvTransaction`, from `KvOnRelational::within(&mut tx)`, so code that is generic over the key-value operations can run them inside a relational transaction. Its error, `KvTxError`, holds the `RelError` or `KvError` unchanged, and `is_retryable()` is true for a deadlock or serialisation victim. `Faulty`, `Instrumented` and `Traced` each have `wrap_tx`, which puts the same faults, counts or spans around the calls inside a transaction. The conformance leaf now runs through the trait. The `*_in` methods are unchanged.

Work order 4: `registry::Handle::transaction()` returns a `HandleTx`, one transaction for the program's own SQL and its keys (it is both a `KvTransaction` and a `RelationalTx`). A handle has it when its needs name `kv.in_relational_transaction`. Tested on SQLite, plain and bounded, and on PostgreSQL 16.

`persistant_sqlx::dump` (feature `dump`, PostgreSQL): `dump` writes every table of the current schema, read in one snapshot, to a directory encrypted with `age` under a passphrase (plaintext only when asked for by name). `restore` loads it into a database with the same migrations and empty tables, and reads every table and trigger state back before it commits, so a difference rolls everything back. `check` verifies a directory without a database, and `table_digests` gives a row count and SHA-256 per table to compare two databases. Limits are in `docs/DESIGN-DUMP.md`.

## 0.28.0 — **BREAKING**: the secret handle moved to `persistant-core`; `SecretSource::resolve` and `ConnectionSecret::resolve` return `SecretError`

The secret handle is now `persistant_core::Secret`, so every kind of store takes the same one (ROADMAP row 9, option D; Redis is its second user). `persistant_relational::ConnectionSecret` is the same type under its old name, and `Redacted` and `SecretSource` are still exported there, so code that builds or matches a secret compiles unchanged.

**BREAKING:** `resolve` returns `Result<Redacted, SecretError>`, where it returned `RelError`: an implementation of `SecretSource` changes its return type, and builds the error with `SecretError::new`. `?` still turns it into `RelError::Backend` or `KvError::Backend`. Because `RelError` now has a `From` conversion, a block that used `?` on a `RelError` without naming its error type may need `Ok::<_, RelError>(..)`. `Debug` prints `Secret::Env(..)` where it printed `ConnectionSecret::Env(..)`, and an unreadable file is reported as `secret file ...`.

`persistant-redis`: `RedisKv::open_secret` and `open_secret_with` take a `Secret` holding the URL.

`persistant-tokio-postgres`: a migration that committed is no longer reported as failed when only the time it took could not be written to the ledger.

`text-index`: prefix queries. `TextIndex::postings_with_prefix` reads the postings of every term that starts with a prefix (one range scan, paged by `(term, doc_id)`), and `TextIndex::search_patterns` searches for any mix of whole terms and prefixes (`Pattern::Term`, `Pattern::Prefix`), counting a term that two patterns match once. The blocking `TextHandle` has both. The `text.index` conformance test now checks them.

## 0.27.0 — **BREAKING**: a `NOT NULL` violation is `RelError::NotNullViolation`, no longer `CheckViolation`; two relational error leaves

**BREAKING:** every driver (sqlx PostgreSQL, MySQL, MariaDB and SQLite, and tokio-postgres) now reports `NULL` for a `NOT NULL` column as the new variant `RelError::NotNullViolation`. Code that matched `CheckViolation` to catch it needs a `NotNullViolation { .. }` arm. A driver outside this project builds it with `RelError::not_null_violation`. On MySQL and MariaDB, leaving out a `NOT NULL` column with no default (error 1364), until now `Backend`, is this variant too.

**BREAKING:** relational capability leaves `rel.error.not_null` and `rel.error.unavailable` (after the server kills a transaction's connection, its next statement is `RelError::Unavailable`; missing on SQLite). `conformance::Leaf` has two new variants and `Leaf::ALL` is now `[Leaf; 24]`. Run on SQLite, PostgreSQL 16 (both drivers), MySQL 8.4 and MariaDB 11.4; two mutations of the drivers' classification caught.

New crate `persistant-c` (`publish = false`): a C ABI over the registry's key-value surface (`include/persistant.h`): `persistant_kv_open` takes its options as JSON, with no default for needs or durability; every failure is a status code plus a JSON object with a `kind`. Verified by a C program (CI job `c`, AddressSanitizer and UndefinedBehaviorSanitizer on Linux; MSVC on Windows by hand).

`persistant-tokio-postgres` has migrations (`Migrates`), kept in sqlx's `_sqlx_migrations` table under sqlx's advisory lock, so both drivers can share a database, and `Bounded`, the per-call timeout, which moved to `persistant-relational` (feature `bounded`; `persistant_sqlx::Bounded` is the same type). Verified on PostgreSQL 16 by running both drivers against one schema.

## 0.26.2 — New crate `persistant-tokio-postgres` (PostgreSQL over tokio-postgres)

`persistant_tokio_postgres::TokioPgBackend` implements `RelationalBackend` on a `deadpool-postgres` pool, for a program
that already uses `tokio-postgres`. It returns the same values and error classes as `PgBackend` in `persistant-sqlx`; the
code that reads PostgreSQL's wire forms is now shared by both (`persistant-relational`, feature `pg-wire`). TLS is required
unless the URL says `sslmode=disable`; `TlsPolicy::VerifyFull` checks the certificate. It has no migration runner, and the
registry does not offer it yet. Verified by `crates/persistant-tokio-postgres/tests/live.rs` against PostgreSQL 16, which
runs both drivers on one server and requires every relational and key-value leaf to come out the same.

## 0.26.1 — New crate `persistant-redis` (key-value on Redis and Valkey)

`persistant_redis::RedisKv` implements `KvBackend` over Redis or Valkey 7 or later, with ordered scans from a sorted-set
index and multi-key operations as single Lua scripts. It refuses an unencrypted connection unless
`RedisOptions::allow_plaintext` is set, and a server that may evict keys. Not for Redis Cluster; durability after a server
crash is not claimed; the registry does not offer it yet. Verified by `crates/persistant-redis/tests/live.rs` (every
conformance leaf on except `kv.bounded_call`) on Redis 8 and Valkey 8, CI job `redis`.

A `rediss://` connection no longer panics for want of a rustls crypto provider: the crate builds with `ring` and installs it
for the process if the program has installed none. New `RedisOptions::root_certificate` for a server whose certificate a
private CA signed. Verified on Redis 8 and Valkey 8: TLS with the right CA works and without it is refused
(`tests/tls.rs`); with `appendonly yes` acknowledged writes survive the server process being killed, and with no
persistence they are all lost (`tests/durability.rs`). A power cut is not tested.

## 0.26.0 — **BREAKING**: six relational capability leaves (two unique-index, one transaction-local setting, one JSON column, one array column, one catalog read) and one key-value leaf (`kv.prefix_list.exactly_once`); a `create_exclusive` power-cut target

**Machine test only:** a new power-cut target, `opendal-fs-create` (`create_exclusive` on `fs` with `atomic_write_dir` and `sync_directories()`, keys in new subdirectories; ROADMAP row 33 step 2). No matrix row for it until a run has measured it.

**BREAKING:** six relational capability leaves with their contract tests: `rel.unique_index.partial` (missing on MySQL and MariaDB), `rel.unique_index.expression` (missing on MariaDB) and `rel.session_setting` (a transaction-local setting a trigger reads; PostgreSQL only), `rel.json` (a JSON column that refuses non-JSON text and is filtered by field; missing on SQLite), `rel.array` (a text array column filtered by element; PostgreSQL only) and `rel.catalog` (triggers and stored functions are listed by name; missing on SQLite). `conformance::Leaf` has six new variants and `Leaf::ALL` is now `[Leaf; 21]` (was `[Leaf; 15]`). Run on SQLite, PostgreSQL 16, MySQL 8.4 and MariaDB 11.4; two mutations of the index probes caught on SQLite and two each of the setting, array and catalog probes on PostgreSQL.

**BREAKING:** the key-value leaf `kv.prefix_list.exactly_once` (`kv.prefix_list`, and no key comes back twice, also when keys are written between pages) has its contract test. `persistant_kv::conformance::Leaf` has a new variant and its `Leaf::ALL` is now `[Leaf; 25]` (was `[Leaf; 24]`); `Defect::ListCursorIsInclusive` is its new known-bad control.

New: `persistant_relational::require_dialect(&backend, &Dialect::Postgres, &[16])` refuses a server of another dialect or an older version (`rel.dialect(d, min)`; MariaDB is not MySQL).

New: `persistant_sqlx::native::certify_bulk_copy` decides the leaf `rel.bulk_copy` (`COPY FROM STDIN` and `COPY TO STDOUT` keep quotes, line breaks, NULL and the empty string; PostgreSQL only).

**BREAKING:** relational capability leaf `rel.error.constraint_name` (a unique, a foreign-key and a check violation each report the declared constraint name): PostgreSQL only; missing on SQLite, MySQL and MariaDB, whose driver reports no name. `conformance::Leaf` has one more variant and `Leaf::ALL` is now `[Leaf; 22]`.

New crate `persistant-python` (`publish = false`): `open_kv(backend, needs=..., durability=..., path | url | url_env)` returns blocking `get`, `put` and `delete` over the registry; errors cross as `PersistAntError` with a `kind`; `decode_record` and `encode_record` read the same schema files and fixtures as the Node binding. Python 3.10 or later (PyO3 0.30.1, stable ABI). Verified by `python -m unittest` (CI job `python`).

## 0.25.0 — **BREAKING.** `chrono` features removed; Node.js key-value binding; `record_schema`; std-only atomic replace

The deprecated `persistant` feature `sql-chrono` and `persistant-relational` feature `chrono`
are removed, and `sqlx_query!` date and time columns are now `jiff` types (`jiff::Timestamp`,
`jiff::civil::{DateTime, Date, Time}`). `docs/UPGRADING.md` says how to move.

New crate `persistant-node` (`publish = false`): `openKv(backend, { needs, durability, path | url | urlEnv })` returns `get`, `put` and `delete` over the registry, so refusal is the registry's own. Errors cross as a `PersistAntError` with a `kind`; `parseJson` and `stringifyJson` keep 64-bit integers. Needs Node 24 or later. Verified by `npm test` (CI job `node`). New feature `record-schema`: `record_schema::<R>()` returns the JSON Schema of a `Record`'s data (adds `schemars`). The Node binding (not published) gains `decodeRecord` and `encodeRecord`, which read that file and carry 64-bit fields as `bigint`, and `types.mjs`, which prints TypeScript types from that file. Verified by `tests/record_schema.rs` and `npm test` over shared fixtures.

`persistant_core::atomic_file`: `replace` and `replace_owner_only` write a temporary file beside the target, sync it and rename it over the target (retried on `PermissionDenied`; the temporary file is removed on error). No OpenDAL or tokio in the dependency tree. Permissions and links of the old file are not carried over, and a killed process can leave a temporary file.

`OpendalBlob::sync_directories()` (Unix, `fs` with a scratch directory): `write`, `replace_atomic`, `create_exclusive`, `append`, `delete` and a streamed write sync the key's directories before they return. Opt-in, and not a certified power-loss capability.

serde 1.0.230 in the lockfile (1.0.229 is yanked).

## 0.24.1 — Fixed: the opendal crash test no longer works in the system temp directory

`persistant-opendal`'s crash test (`tests/replace_crash.rs`) and the `opendal_matrix` example now make
the crash test's work directories under Cargo's target directory instead of the system temp directory.
No behavior or API change.

## 0.24.0 — **BREAKING**: more OpenDAL errors are `BlobError::Io`; one statement for a batch's stripe locks; `SecretSource`; `rel.trigger`; `ops.pitr`

A key-value batch on PostgreSQL, MySQL and MariaDB takes all its stripe locks with one statement, in ascending order, instead of one statement per stripe. No speed change is claimed. Verified: the row 47 tests on PostgreSQL 16 and MySQL 8.4, and a new ordering test that fails when the sort is reversed.

**BREAKING:** an OpenDAL `IsADirectory`, `NotADirectory` or `AlreadyExists` that is returned as an error is now `BlobError::Io`, as `NotFound` and `PermissionDenied` already were, and so is any OpenDAL error whose direct source is an I/O error (on Unix a read of a directory); a caller matching `Backend` for these must also match `Io`. Fixed: an executable file whose metadata cannot be read after creation is removed (not covered by a test: the failure cannot be induced). `BlobError::io_kind` documents that `Store` errors do not carry the kind.

**BREAKING:** `ConnectionSecret` is now `#[non_exhaustive]` and has a `Custom` variant for a program's own `SecretSource` (`ConnectionSecret::custom`); an exhaustive `match` needs a wildcard arm. `Debug` prints the source's label only, and two custom secrets are equal when their labels are. Verified: unit tests in `persistant-relational`.

New capability leaf `rel.trigger` (row 12), and `conformance::Leaf::ALL` has 15 entries. Verified on SQLite, PostgreSQL 16, MySQL 8.4 and MariaDB 11.4, with the schema without the trigger as the known-bad control.

`ops.pitr` (row 5) is measured: on for PostgreSQL 16 (base backup and archived WAL) MariaDB 11.4 and MySQL 8.4 (dump and binary log), in `matrix/sqlx-pitr-*.tsv`. It says the method restores to an instant, not that your deployment takes backups.

## 0.23.0 — **BREAKING**: `fs` I/O failures are `BlobError::Io`, not `Backend`; owner-only and executable files through the registry

A write or replace on `fs` that fails at the final rename no longer leaves its staging file in `atomic_write_dir` (`Store::replace`, `OpendalBlob::write` and `replace_atomic`).

**BREAKING:** a failed filesystem operation of the `fs` driver, and an OpenDAL `NotFound` or `PermissionDenied` that is returned as an error, is now `BlobError::Io { kind, message }` instead of `BlobError::Backend`; its `Display` text is as before. A caller matching `Backend` for these must also match `Io`. `BlobError::io_kind()` returns the `std::io::ErrorKind`.

Added: `OpenOptions::with_owner_only()` (field `owner_only`) makes the `fs` provider's blob and key-value files owner-only, through the async and blocking registry; `OpendalBlob::executable()` and `OpenOptions::with_executable()` (field `executable`, blob files only) make files executable on Unix before they are visible at the key (`0700` with owner-only), a no-op on Windows. Other ids refuse both with `OpenError::OwnerOnlyUnsupported` / `ExecutableUnsupported`.

Fixed: a `blob.file_mode` need is now met by `fs` opened with `OpenOptions::with_owner_only()` (it was refused as "no row" before the store was opened).

## 0.22.1 — URL handling in `Endpoint` and `persistant-migrate` made stricter

Fixed: from `persistant` 0.16.4 until this release `Endpoint`'s `Debug` output could show part of a password holding an unencoded `#` or `?`, and from `persistant-migrate` 0.8.3 until this release `describe_target` could print a password holding an unencoded `/` or `?` and could report a remote host as local, skipping the `--allow-remote` check (RUN: the functions' text and 0.21.3; READ, not run as whole releases: that the other releases carry the same text).

## 0.22.0 — **BREAKING**: `unisql` 0.29 (its types are re-exported from `persistant::relational`); lockfile and CI pins current

`unisql`, `unisql-core`, `unisql-embed` and `unisql-macro-core` go from 0.28.0 to 0.29.1 (`persistant::relational` re-exports unisql types, so a consumer pinned to unisql 0.28 must move too). `cargo check` and `cargo test --workspace --all-features` pass at the bump (no database servers run). `Cargo.lock` is refreshed to the current compatible versions, and the GitHub Actions pins are current: `actions/checkout` v4 to v7.0.1, `cargo-deny-action` v2.1.1 to v2.1.5, the coderipper portfolio workflow 0.48.1 to v0.48.20. Not changed: the PostgreSQL 16, MySQL 8.4 and MariaDB 11.4 test images, and the MSRV (1.94, which unisql 0.29.1 also needs). The matrices are regenerated for 0.22 from CI output; the SQLite 3.51.3 rows were measured with `libsqlite3-sys` pinned to 0.37.0 (run 47822368002) and now include `rel.skip_locked`, `storage.no_plaintext_at_rest` and `kv.in_relational_transaction`.

## 0.21.3 — `kv.in_relational_transaction`: `batch` and the scans in a transaction

- `KvOnRelational::batch_in`, `ordered_scan_in` and `ordered_scan_values_in` run on the caller's transaction,
  like the six `*_in` methods before them. `batch_in` runs under a savepoint: a failed `Require`, or a put that
  required absence and lost, returns `Ok(false)` and the caller's transaction is as it was before the call. It
  takes no stripe locks and never retries (an error is returned unchanged), so it can be a deadlock victim.
- The leaf now checks all three, with two new known-bad controls (a failed batch that leaves its writes; a
  scan that ignores the transaction's rows). Mutation: removing the `ROLLBACK TO SAVEPOINT` fails the leaf on
  SQLite ("a failed batch leaves no write behind"). Run on SQLite, PostgreSQL 17 and MySQL 8.4; MariaDB in CI.
- Additive; no change to `KvBackend`.

## 0.21.2 — opening a store no longer blocks batches on MySQL and MariaDB

- `KvOnRelational::open` first counts the lock rows with a plain read and inserts only when one is missing.
  Before, every open ran `INSERT IGNORE` over all of them: while a batch held one, the open waited and kept
  locks on the rows below it, so batches on those stripes waited too (reproduced on MariaDB 11.4.13 and
  MySQL 8.4.13). Seeding a database that is short of rows is unchanged and can still wait the same way.

## 0.21.1 — `rel.skip_locked` leaf; `storage.no_plaintext_at_rest` is tested on SQLite's files

- New leaf `rel.skip_locked` (`persistant_relational::conformance::Leaf::SkipLocked`): `SELECT .. FOR UPDATE
  SKIP LOCKED` on another connection returns, without waiting, exactly the rows no open transaction holds
  locked, and all of them once it ends. Recorded on for PostgreSQL, MySQL and MariaDB, off for SQLite, which
  has no row locks.
- The `sqlite` matrix records `storage.no_plaintext_at_rest` off (`missing`) on `sqlite`,
  `sqlite-full` and the secure profile: a canary written through the layer is found raw in the
  database and in the rollback journal or the WAL, read while a transaction is open. `secure_delete`
  does not change this: it is not encryption. No behaviour changes.
- `persistant-sqlx` 0.8.3 to 0.18.39 are yanked for returning a wrong MySQL TIMESTAMP on a non-UTC session;
  `persistant` and `persistant-migrate` 0.8.3 to 0.17.12 are yanked because they can only resolve to those
  `persistant-sqlx` versions.

## 0.21.0 — **BREAKING**: `unisql` 0.28.0; `OpenOptions::with_tls`; MySQL batch stripes; docs

**`unisql` 0.28.0.** `persistant::relational::embed` (a re-export of `unisql-embed`) gains `Binding::EpochSeconds` and `Binding::JsonText`,
and `Rendered` gains `epoch_columns` and `json_columns`. A `Sql` that asks for a column codec is refused with
`RelError::Unsupported`.

**`registry::OpenOptions::with_tls`: a TLS policy for `open_named_with`.** `OpenOptions::with_tls(TlsPolicy)` (with `registry-postgres` or `registry-mysql`) secures every server connection a
registry open makes and overrides the URL's `sslmode`, so a program can require `VerifyFull` whatever URL it was
configured with. Any other backend refuses it (`OpenError::TlsUnsupported`) before touching anything. Tested against
loopback servers that offer no TLS, each with the same URL opened without the policy as the control
(`tests/registry_tls.rs`).

**MySQL and MariaDB key-value batches lock per-key stripes.** `KvOnRelational` on MySQL and MariaDB now locks one `persistant_kv_batch` row per stripe of the keys a batch names, as on PostgreSQL, in place of the one global row; `open` inserts rows 2..=256 (`INSERT IGNORE`). Measured with 8 workers on MySQL 8.4 and MariaDB 11.4: "store token" 2.7 to 3.0 times faster; with 1 or 2 workers up to 30 percent slower (`bench/mysql-store-lock-stripes.txt`). New tests `kv_batch_stripes_mysql` (6, in both CI server jobs); locking everything on stripe 1, and locking in operation order, each fail them on both servers.

Mixed versions on one store: an older process locks row 1 and a newer one locks stripes, so they do not exclude each other on that row and the deadlock it prevented can return; the retry is the backstop. A mixed run (8 workers each, the same three keys, 3 runs per server) lost no update and saw no error or retry.

**crate READMEs, documented public items, three examples.** Every published member crate has a `README.md` (its crates.io page). Every library crate warns on `missing_docs`, which CI's `-D warnings` turns into a failure; the 18 undocumented fields in `persistant-core` and `persistant-opendal` are documented.
New examples `relational`, `migrations` and `lease` (feature `registry-sqlite`), each run in CI.

**docs: upgrade guide (ROADMAP row 50) and a design note for non-Rust bindings (row 15).** New `docs/UPGRADING.md`: the code change at each breaking release from 0.5.0 on, and what happens to data an earlier version wrote (key-value tables, batch lock rows, typed records, leases, generated matrices). The stored-data statements come from reading the source; no old release was run against a new one.

New `docs/DESIGN-BINDINGS.md` (row 15): a design note only, nothing built; the record-schema question is proposed, not decided.

## 0.20.0 — **BREAKING**: `persistant-sqlx` no longer depends on `chrono`; `connection()` added on its transactions

- `persistant-sqlx` no longer depends on `chrono` or enables sqlx's `chrono` feature (the
  `RUSTSEC-2026-0543` unmaintained notice, ROADMAP row 54). Its row decoder reads dates and times
  into `jiff` types.
  - **If your `sqlx::query!` sites return chrono types**, enable sqlx's `chrono` feature in your own
    `Cargo.toml`: `sqlx = { version = "0.9", features = ["chrono"] }`. Nothing else here provided it
    on purpose.
  - Date and time columns decode to the same canonical `Value::Text` as before: `2026-10-17`,
    `12:34:56.789`, `2026-10-17T12:34:56.789`, and with a trailing `Z` for `timestamptz` and MySQL
    `TIMESTAMP`; MySQL `TIME` as `-838:59:59`.
  - **One difference:** a PostgreSQL `date`, `timestamp` or `timestamptz` in year 10000 or later
    was text and is now an error naming the range (`jiff` ends at 9999). Select it as `::text`, or
    use `PgBackend::pool`. `infinity`, `-infinity` and `24:00:00` were errors and still are; only
    the wording of the error changed.

Added:

- `persistant-relational` feature `jiff` and `persistant` feature `sql-jiff`: `FromValue` / `ToValue`
  for `jiff::Timestamp`, `jiff::civil::{DateTime, Date, Time}`, reading and writing the same text as
  the `chrono` ones.
  - **They do not pass sqlx's own check.** With sqlx 0.9.1, a `jiff` value as a checked parameter or
    `query_as!` field does not compile, `as _` included. Under `sqlx-query-checked`, such a call needs
    the option `sqlx = none,` written inside the macro call, before the SQL string
    (`sqlx_query!(sqlx = none, "SELECT ..", value)`); that call then gets no sqlx check.
    `sqlx_query!` still gives date and time columns `chrono` types;
    name a `jiff` type in the column to change that.
- `PgTx::connection`, `MysqlTx::connection` and `SqliteTx::connection`: the transaction's own sqlx
  connection, so `sqlx::query!` and other sqlx statements run inside a PersistAnt transaction.

Deprecated:

- `persistant` feature `sql-chrono` and `persistant-relational` feature `chrono`
  (`RUSTSEC-2026-0543`). They work as before and will be removed in a later breaking release, no
  later than 2027-01-09.

## 0.19.0 — **BREAKING**, security: a connection string that names no TLS mode now requires TLS

**Security.** In `persistant-sqlx` 0.4.23 through 0.18.40, `connect` and `connect_secret` applied no TLS policy, and so
did the `persistant` registry (`open_named`) from 0.9.10 through 0.18.40 and `persistant-migrate`. This was checked by
running 0.9.10 and 0.18.40 against servers with TLS off; the others by reading the source. A connection string with no
`sslmode` got sqlx's default (`prefer`), and `prefer` falls back to plain text, so against a server that offered no TLS
the connection was made unencrypted without an error. Queries and data travelled in clear, and so did the password
where the server asked for it in clear. `connect_with` was not affected.

Now such a connection string gets `Require`: encrypted, or an error. **`Require` does not check the server's
certificate**, so an impostor server that offers TLS is still accepted; use `sslmode=verify-full`
(MySQL `ssl-mode=VERIFY_IDENTITY`) over an untrusted network.

**What breaks, and the opt-out:** a server without TLS (local development, a compose network, a CI service container)
is now refused with "server does not support TLS". To keep a plain connection, say so in the URL: `?sslmode=disable`,
or `?ssl-mode=DISABLED` for MySQL and MariaDB. A mode already written in the URL is obeyed as before, `PGSSLMODE` is
honoured, Unix sockets are unchanged, and so is `connect_with`.

On earlier versions, put `sslmode=require` or stronger (`ssl-mode=REQUIRED`) in the connection string.

Also: `SECURITY.md` now says what is and is not protected (network, secrets, files, plaintext at rest, erasure, SQL).

Verified by `tests/connect_requires_tls.rs`: loopback PostgreSQL and MySQL greetings that offer no TLS; red before the
change and red again with the default set back to `prefer`.

## 0.18.40 — `persistant-sqlx`: a MySQL `TIMESTAMP` is given as UTC or refused

- `persistant-sqlx` (MySQL and MariaDB), 0.8.3 to 0.18.39: under a session `time_zone` other than
  UTC (set by the URL's `timezone` parameter or by `SET time_zone`), a `TIMESTAMP` was returned as
  that zone's wall clock labelled `Z`, a wrong instant. Reading one under such a session is now an
  `Unsupported` error; set `time_zone` to `+00:00` (sqlx's default) or select it as text with
  `CAST(.. AS CHAR)`. A query that returns a `TIMESTAMP` now asks the session for its zone, one
  more round trip.
- **A write that returns a `TIMESTAMP`** (MariaDB `RETURNING`) under a non-UTC session. Before: the
  row was stored and the call succeeded, with the wrong instant. Now: the call returns the
  `Unsupported` error and, outside a transaction, the row is **not** stored (the statement runs in
  one and is rolled back).
- The refusal comes after the statement ran: a stored procedure that writes and returns a `TIMESTAMP`
  keeps what it wrote. Inside your own transaction, roll it back. Statements run directly on
  `MysqlBackend::pool` are sqlx's own and are not checked. A procedure that changes `time_zone` and
  restores it while returning rows is not detected, and after a refused or accepted `TIMESTAMP`
  query `FOUND_ROWS()` answers for the zone check.

## 0.18.39 — key-value operations inside the caller's relational transaction

`KvOnRelational` gains `get_in`, `put_in`, `delete_in`, `put_if_absent_in`, `compare_and_swap_in` and `compare_and_delete_in`, which run on a transaction the caller began, so the program's own rows and its keys commit or roll back together. They never commit, roll back or retry, return `RelError` unchanged, and do not take the lock `batch` takes; nothing checks that the transaction came from this database. New leaf `kv.in_relational_transaction` (`persistant_kv::tx_conformance`), with three known-bad controls (autocommit inside the transaction, own writes not visible, rollback swallowed), recorded for PostgreSQL, MySQL, MariaDB and SQLite. Additive.

PersistAnt now takes `capant` 0.1.15, whose `write` no longer turns a fact map holding a semicolon, tab or line break into a file that reads back as something else: it writes `!unwritable` in its place, so a matrix with such a caller-supplied value is refused with an error when it is read, instead of being silently mis-read. The `RUSTSEC-2026-0543` (chrono) ignore is renewed once, to 2027-01-16; ROADMAP row 54 removes `chrono` from the `persistant-sqlx` decoder.

ROADMAP: tier-0 row order (PM, 2026-12-04), completeness rows 48 to 53 from a by-reading audit at `d3c8fe4`, and row 15 (bindings) reopened.

## 0.18.38 — Changed: the portfolio workflow pin in ci.yml moves to coderipper 467fd25 (0.48.1)

The `portfolio` job in `.github/workflows/ci.yml` now calls coderipper's `portfolio.yml` at `467fd259d6d062cba4c5683d310f1a6f2b66e763` (coderipper#375, which installs 0.48.1) in place of `dc45e36` (0.47.21). CI configuration only: no code, test, dependency or version change. The PR's own `portfolio` check is the evidence that the new pin runs.

## 0.18.37 — Added: the five PostgreSQL benchmark result files that 0.18.36's notes cite

Adds `bench/pg-store-contention.txt`, `bench/pg-store-lock-variant.txt`, `bench/pg-store-lock-stripes.txt`, `bench/pg-vs-auth-sql.txt` and `bench/pg-vs-auth-sql-concurrent.txt`: the recorded runs behind the row 30 and row 47 numbers in the 0.18.36 entry, which named them before they were in the tree. Result text only, no code, no test and no dependency change.

What the files show (one run each, on a loaded box, a private `postgres:16` container): the first run (`pg-store-lock-variant.txt`) priced the batch lock with workers on different keys, so by itself it does not show that removing the lock is safe; the safety evidence is the `kv_batch_stripes.rs` tests in 0.18.36 (same key, overlapping keys, absent keys in opposite order, rollback and cut-off). Striped locks (`pg-store-lock-stripes.txt`): token store against the direct upsert at 1, 2, 4 and 8 workers is 4.26, 4.43, 3.88 and 3.87 times (was 3.1, 3.7, 6.1 and 10.7); the predicted 2.7 to 3.0 at 8 workers was NOT met, because the striped path takes extra lock statements, consistently across worker counts. MySQL and MariaDB keep the one lock row and are unmeasured.

Mixed versions on one store: `open` in 0.18.36 inserts stripe rows 2..=256 into `persistant_kv_batch` (ON CONFLICT DO NOTHING). Reading the older code, an older persistant only touches row 1, so it should ignore the extra rows and a rollback leaves 255 harmless rows; this was NOT tested (no downgrade run). An older and a newer process on one store at the same time do not exclude each other (old locks row 1, new locks stripes), so the deadlock the single row prevented can return there; the deadlock retry is the backstop.

## 0.18.36 — Added: matrix/opendal-machine.tsv carries its first blob.durable rows (opendal-fs, opendal-fs-atomic)

`matrix/opendal-machine.tsv` now holds the `blob.durable` rows from the `machine-durability-matrix` artifact of push run 45302864576 (main `e1ca6b9`, OpenDAL 0.59.5): `opendal-fs` and `opendal-fs-atomic` are `yes`, 3 of 3 power-cut cycles held with 300 of 300 keys acked, controls as required. Scope as the file states: a Hyper-V guest power cut on ext4. UNVERIFIED: the physical disk's volatile cache and host power loss, NTFS and other filesystems, torn sector writes, remote object stores. The file is copied from the artifact, not edited. No code change.

The portfolio workflow pin in `ci.yml` moves to coderipper `dc45e36` (0.47.21).

`SqliteBackend::open_secure_wal` (ROADMAP row 38, opt-in; the default profiles are unchanged): WAL with `secure_delete` on and a truncating checkpoint after every write, so a plain delete leaves no bytes in the `-wal` file. Tested by raw-file read-back with the default WAL profile as the control (it keeps the canary) and a mutation that skips the checkpoint (the canary stays in the `-wal`). Cost measured once on a loaded box, interleaved: a median 0.31 of plain WAL's write rate (`bench/secure-wal-cost.txt`, `examples/secure_wal_cost.rs`). A reader holding the log defers the truncation to the next write; not registered as a profile id.

ROADMAP row 30, second half: `examples/pg_vs_auth_sql.rs` and `bench/pg-vs-auth-sql.txt` (in the next PR) (design note `bench/pg-vs-auth-sql-design.md`, committed first). The key-value layer against auth-framework's own PostgreSQL SQL, interleaved pairs on a loaded box (n=30): about 2.0x on a token check and about 2.9x on a token store (more statements, not slower statements); session read and kv get not separable from parity. Example and bench note only, no library change.

ROADMAP row 47 (row 30 follow-up): concurrency and its cause. `bench/pg-vs-auth-sql-concurrent.txt` (in the next PR): a token store costs about 10x the direct upsert at 8 workers, reads unchanged. `bench/pg-store-lock-variant.txt` (in the next PR) (with `bench/no-batch-lock.patch`, a measurement patch not in the tree): skipping only the global `persistant_kv_batch` lock row takes that from 12.5x to 2.9x, so the one lock row is the cause. The fix (striped per-key locks, design in `bench/pg-store-lock-design.md`) is built: on PostgreSQL `KvOnRelational::batch` now locks one stripe row per key (256 stripes, ascending order) in place of the one global `persistant_kv_batch` row, so batches on different keys run together; a token store at 8 workers falls from about 12x to 3.9x the direct upsert (`bench/pg-store-lock-stripes.txt` (in the next PR); the predicted 2.7 to 3.0 was not met). Tests in `kv_batch_stripes.rs` (red first, two mutations caught): same-key and overlapping-key workers lose no update and take no deadlock retry, a refused or cut-off batch leaves no partial rows. New: `batch_stripe`, `BATCH_STRIPES`, `KvOnRelational::batch_retries`; `open` adds stripe rows 2..=256 to `persistant_kv_batch` on PostgreSQL (existing rows kept). MySQL and MariaDB batches are unchanged (still one row). NOT Breaking: no signature, error or isolation guarantee changes (each batch is still one READ COMMITTED transaction, batches sharing a key still serialise); batches on disjoint keys no longer exclude each other, which was never promised.

## 0.18.35 — Added: `KvOnBlob::purge_prefix_older_than`; Ledger killed-process test; consumer_ci on PostgreSQL in CI

`KvOnBlob::purge_prefix_older_than(prefix, cutoff, period_of)` (ROADMAP row 19): the blob prefix sweep of 0.18.34, with the period read from the **kv key** (raw and hex layouts), keys that are not this store's records and keys `period_of` cannot read kept. Same key discipline and limit as the blob function (a key names its period and is never written again after it); it is not `kv.purge_expired`. Tests on both layouts with the at-cutoff control; mutation (pass the blob key to `period_of`) fails both.

`persistant_blob::ledger::Ledger` gets its killed-process test (`persistant-opendal/tests/ledger_killed.rs`): a child process killed inside a step leaves `.claim` without `.done`, the next run returns `Claimed("<when> <who>")` and does not run the step, and only after the operator removes the claim does it run; the control, the same child left to finish, records the step done. Test only, no behaviour change.

The Relational (PostgreSQL), MariaDB and MySQL CI jobs run the `consumer_ci` example on its service container (ROADMAP row 18): it must pass for `kv.get,kv.put,kv.put_if_absent,kv.ttl`, and the known-bad control (a leaf id that does not exist) must exit 2. Verified on a local PostgreSQL 16 first: exit 0 and exit 2. `consumer_ci` takes a `mysql://` URL (build with `--features mysql`) for MySQL and MariaDB.

`blob.durable` was measured twice on the Hyper-V guest (runs 45091758886 and, scheduled, 45181235222): `opendal-fs` and `opendal-fs-atomic` HELD 3 of 3 cycles each time, controls as required (`std-synced` HELD, `std-unsynced` LOST). The matrix row now has its path: `matrix/opendal-machine.tsv` (own file; the hosted-Linux `opendal.tsv` generator is untouched), written by the machine-durability run (`machine_vm_blob row`, `persistant_opendal::machine`: an `on` row needs every cycle held, the synced control held and the unsynced control lost; the file header names the machine and run), uploaded as artifact `machine-durability-matrix` and compared by `scripts/machine-durability/compare-matrix.ps1` (notice when a version has no recorded row, red when recorded rows differ). The file is empty of rows until a run with this code adds them; no capability change yet.

## 0.18.34 — Published versions resolve to a recorded OpenDAL; the OpenDAL key is the version that ran

Checked on 2026-11-22 against the crates.io tarballs: a fresh `cargo update` of a project depending on `persistant =0.18.28` and on `=0.18.30` (feature `registry`) resolves `opendal 0.59.5`, which `matrix/opendal.tsv` records, so both open without a refusal. `0.18.27` was never published (crates.io lists 0.18.30, 0.18.28, 0.18.23, ...), so there is nothing to check for it. The OpenDAL matrix key is the runtime `opendal::raw::VERSION` (the library that ran, `0.59.5`), not the `0.59.4` floor in `Cargo.toml`: the rows record the behaviour of the library that was exercised. `opendal_rows_are_keyed_by_the_version_that_ran` pins this with a known-bad control. No code change.

Also: `Cargo.lock` moves `url` 2.5.8 to 2.5.9 and `form_urlencoded` 1.2.2 to 1.2.3 (RUSTSEC-2026-0592, a stack overflow in `Url::origin()` on nested `blob:` URLs, reached through `opendal-core`; `cargo deny check advisories` failed on it). `deny.toml` drops the RUSTSEC-2026-0459 ignore (it no longer matches: the lock holds sqlx 0.9.1) and renews the RUSTSEC-2026-0543 (chrono) ignore with its reason, keeping the expiry 2026-12-17: moving `persistant-relational` off chrono alone does not clear it, because `persistant-sqlx` enables sqlx's `chrono` feature for chrono consumers.

Also: `blob.durable` gets its power-loss harness (ROADMAP row 4): the guest example `machine_vm_blob` and `run.ps1 -BlobBinary` cut power on a Hyper-V guest while files are being written through `std-synced` (must hold), `std-unsynced` (the known-bad control, must lose) and OpenDAL `fs` with and without `atomic_write_dir` (measured: held or lost is the finding). No matrix row and no capability changes until a run shows it; `blob.durable` stays off. Row 42 (chrono) closes as "stays ignored" with Humboldt's estimate recorded.

Also: a consumer-CI check (ROADMAP row 18): `cargo run -p persistant-sqlx --example consumer_ci` runs the key-value suite against the caller's own PostgreSQL (or SQLite) and exits non-zero when a leaf named in `PERSISTANT_NEEDS` is not there or is not a known leaf; recipe and a GitHub Actions job in `docs/CONSUMER-CI.md`. Tested on SQLite: pass (exit 0), a typo (exit 2), a leaf that is off (`kv.bounded_call`, reported MISSING). Not run against PostgreSQL here.

Also: ROADMAP row 13 answered in `docs/DESIGN-KINDS.md` §10: neither SQLite nor MySQL publishes a per-feature-code conformance list (surveyed from their documentation on 2026-11-22; PostgreSQL's states "at least 170 of 177" Core features). Their `rel.*` rows keep coming from tests.

Also: `docs/DESIGN-NONSQL-HELPERS.md` (ROADMAP row 19, design only): on blob stores `lock.lease`, `lock.fencing` and `kv.purge_expired` stay refused (no compare-and-delete, so a takeover or a purge can remove a fresh value); proposes a prefix sweep for keys that carry their time and a migration ledger of exclusive creates. No code or behaviour change.

Also: `persistant_blob::retention::purge_prefix_older_than` (ROADMAP row 19, slice 1): deletes the keys under a prefix whose period, read from the key by a caller-supplied parse, is strictly before a cutoff; unparsed keys and other prefixes are kept. Correct only when a key names its period and is never written again after it; the module says so first. Added API, no change to existing behaviour. Tests: the key at the cutoff survives (known-bad control: `<=` fails it, run), unparsed and foreign keys survive, more than one list page.

Also: `persistant_blob::ledger::Ledger` (ROADMAP row 19, slice 2): a migration ledger for non-SQL stores. Per step an exclusive `<id>.claim` and a `<id>.done` marker; four racing migrators run a step once; a failed step releases its claim; a claim with no done marker (a migrator that died) is reported by who and when, never taken over, because a blob store has no compare-and-delete. Added API. Tests include a known-bad control (the same race without the claim runs the step more than once) and a mutation (claim skipped: the race test and the held-claim test fail, run). The dead-migrator state is made directly in the test; a killed-process test is not built.

## 0.18.33 — A newer patch of a recorded server version opens, and says it is unverified

`open_named` now accepts a PostgreSQL, MySQL or MariaDB server that is a newer **patch** of a recorded version (PostgreSQL `16.16` after `16.15`; MySQL `8.4.12` after `8.4.11`), matching it against that version's rows, and reports it in the new `Handle::version_notes()` (and `KvHandle::version_notes()`): `postgres 16.16: unverified patch of verified 16.15`. A patch is per server family: PostgreSQL's series is the major number, MySQL's and MariaDB's is `major.minor`. A new minor or major, a patch older than every recorded one, an unparseable version and a different driver prefix stay refused, with the nearest recorded version named. Behaviour change: a server patch that was refused at open now opens (CireSnave 2026-11-21, ROADMAP row 46 option B). Tests: patch up, minor up, major up and patch down for each family, each boundary mutated (`<` to `<=`, `<` to `>`, PostgreSQL series 1 to 2, series check dropped, driver prefix check dropped) and caught.

## 0.18.32 — OpenDAL rows are recorded per version, and the fresh-lock job collects them

`matrix/opendal.tsv` is now compared per OpenDAL version in CI (the rows of the version a run built, as for SQLite), so a newer OpenDAL adds rows without rewriting older ones, and a lockfile that still resolves an older recorded OpenDAL stays served. The weekly `fresh-lock` job also generates the OpenDAL rows against a re-resolved lock, fails when no row names the OpenDAL it built, and puts the new rows in its issue ("Fresh lock: rows to record"). `tests/checked_in_matrix_opendal.rs` counts rows per OpenDAL version (159 for 0.59.5 plus the one process-lock row). Verified: the per-version filter against a file with extra older-version rows (the unfiltered diff shows them, the filtered one does not).

## 0.18.31 — `Matrix::lookup` honours `os` (row 44)

A row's `os` metadata key (set on the `sqlx-sqlite`, `sqlx-mysql` and `opendal` matrices) is now part of the match: when the `actual` `Config` names an `os`, only rows recorded on that OS, or naming none, match, so an `off` row recorded on windows no longer turns the leaf off on linux, and a `yes` recorded on linux no longer answers for windows. With no `os` in `actual` every row matches, as before; the signature is unchanged and no checked-in matrix changes its answer. Verified by a test written first and seen red (one leaf `yes` on linux and `no` on windows answers On for `os=linux`, Off for `os=windows`).

Also: `tests/registry_password_leak.rs` (row 24) asserts a canary password never appears in an `open_named` error (`Display`, `Debug`, every `source()`) for the postgres, mysql and mariadb ids through `Endpoint::Url`, `Secret::literal` and `url_env`, mutation-checked; the sqlx `sqlx_query!` rustdoc gains notes on reference arguments and `.sqlx` data.

## 0.18.30 — HOTFIX: `Lease::acquire` holds its claim for at least 10 s (BEHAVIOUR CHANGE); main was red on Windows

**BEHAVIOUR CHANGE in a locking primitive.** `Lease::acquire` claimed a key with the lease's own `ttl`, then took the fencing token from a counter and wrote it with a compare-and-swap. When the counter update outlasted a short `ttl` (a slow machine), the claim had lapsed, the swap found nothing and a key nobody held was refused. The claim is now held for at least 10 s and the real `ttl` is set by the write of the token, so a granted lease still lapses `ttl` after the grant. **Consequence: a caller that dies between the claim and the token write holds the key for 10 s whatever `ttl` it asked for (before: its `ttl`);** a zero `ttl` is refused at once (`Ok(None)`), and a counter update that outlasts the 10 s itself still ends in `Ok(None)`, never in two holders; nobody else is granted it meanwhile, and it holds token 0.

Why a hotfix: the Windows jobs of CI failed on `lock.fencing` in `cargo test` and, on main at e69a416, the regenerated `lock.lease` row came back wrong on `SQLite on windows-latest` ("a free lease was not granted before a race round") against the checked-in yes; the probe's `ttl_ms=200` is the same 200 ms claim that lapsed, so the checked-in Windows row is earned only when the probe runs without that lapse, which this fix makes true. Two tests, each red with the claim floor at zero: a free key is granted when `get` outlasts the `ttl`; a dying caller holds the key for the floor and no longer. The per-run lease keys added to the conformance runner in 0.18.29 as a mitigation did not help and are removed.

## 0.18.29 — HOTFIX: `open_named` on a SQLite newer than the recorded rows

**Published 0.18.28, 0.18.23 and 0.17.12 are refused on a fresh lockfile** (checked by `cargo generate-lockfile` on each published tarball; 0.18.27 was never published, and an earlier note that named "0.18.24 to 0.18.28" was wrong about which versions exist). The second gate in `open_named` matches rows on the version the opened backend reports at run time (`SELECT sqlite_version()`); a fresh lock resolves libsqlite3-sys 0.40.0 (SQLite 3.54.1) and the rows said 3.51.3, so every need was `unverified(no row)`. Reproduced on Windows x86_64 (not OS-specific): the same call opens with the committed lock and fails after `cargo update`. CI never saw it because every job is `--locked`. **Workaround for a consumer on an affected release: pin `libsqlite3-sys = "=0.37.0"` in its lockfile** (`cargo update -p libsqlite3-sys --precise 0.37.0`).

Fixed here: rows are recorded for SQLite 3.54.1 on linux, windows and macos (the 3.51.3 rows stay, for lockfiles that still resolve it); the open error now says, per need, which version was opened and the nearest recorded one (`kv.get unverified(no row for 0.18+3.54.1; nearest recorded 0.18+3.51.3)`; the provider's name is unchanged), tested red-first through an injected version; a scheduled job (not a required check) re-resolves the lock, runs the generators on three OS, fails loudly when no row exists for the newest bundled SQLite, uploads the new rows as an artifact and opens or updates an issue, so rows follow the lock. A SQLite or opendal or server version nobody recorded is still refused, by design: a `yes` for a version nobody ran is an unearned claim. The opendal rows are keyed by the version that ran (`opendal::raw::VERSION`, the resolved one), not the `Cargo.toml` floor; a test says so.

Also, a mitigation and not a fix: the `lease` and `lock.fencing` conformance leaves now use a key per run, because `lock.fencing` failed on Windows CI twice (4 of 5 and 1 of 5 runs wrong, "a free lease was not granted before a race round") and a failed best-effort cleanup is the suspected cause. The cause is unproven and the failure was not reproduced red; the flake is still open (ROADMAP row 45).

## 0.18.28 — SQLite certified on Windows and macOS (matrix rows per operating system)

`matrix/sqlx-sqlite.tsv` carried `os=linux` rows only, so a consumer reading the matrix on Windows or macOS got `unverified(no row)` for the SQLite key-value leaves. CI now runs the SQLite tests and the matrix generator on `windows-latest` and `macos-latest` (job `sqlite-os`), and a row is recorded for an operating system only from a green run of that test on it; each job diffs the rows of its own OS. A leaf that fails on an OS gets no row for it. The `matrix_sqlite` generator ran its certification on the main thread and overflowed a Windows stack; it now runs on a thread with a 64 MB stack. No library code changes.

## 0.18.27 — Added: `Lease::token()`, a fencing token strictly greater for each later holder of a key (leaf `lock.fencing`), and `Lease::holder`

**Compatibility note (not an API break; additive API):** the stored lease value changes from `owner` to `owner`, `\0#`, token. A mixed-version fleet fails safe, not silently: a pre-fencing holder or contender that meets a value with a token is refused by every call (its `put_if_absent` finds the key taken, its `compare_and_swap` renew and `compare_and_delete` release expect the bare owner and return `false`), so it neither takes the key over nor renews or releases it, and the new holder is untouched. A pre-fencing holder renewing means "I must stop acting as the holder", so an old holder that meets a new value stops. The reverse also fails safe: this version reads an old value as token 0 and takes the key over only after it expires. Upgrade every holder of a key together; code that reads the raw key and compares it to the owner name will see the suffix (use `Lease::holder`). Verified by emulating the old calls against a new value (`mixed_version_tests`), not by running an old binary: UNVERIFIED against a real old build.

`Lease::acquire` now takes a number from a never-expiring counter key (`<key>#fence`, bumped with `cas::update`) after it wins the lease, and writes it into the lease value; `Lease::token()` returns it. A later holder of the same key always gets a larger token, including after expiry and after a lost race (a loser takes no number); renew keeps the token. A resource that remembers the highest token it has seen and refuses a lower one is protected from a stale holder; the docs say the token protects nothing that does not check it, that its order does not depend on any clock, and that the clock (the database's on SQL, the host's on SQLite) only decides when a lease may be reclaimed. `Lease::holder(kv, key)` reads the owner and token; a value written before fencing reads as token 0.

`acquire` also confirms its win with a compare-and-swap, so `PutIfAbsentNotExclusive` no longer turns the lease leaves off (it still turns `kv.put_if_absent` off). New matrix leaf `lock.fencing` (24th kv/lock leaf), off with a typed refusal on a blob store, on for SQLite, PostgreSQL, MySQL and MariaDB. Verified: strictly increasing tokens across sequential, expired and 16-way racing holders; `CasIgnoresExpected` turns the leaf off; a counter that does not increment makes it fail ("a later holder got token 1 after 1"), reverted. The registry docs said `lock.*` is not offered; it is listed and gated like `kv.*` (read back with `tests/registry_lease.rs`), and the docs now say so. ROADMAP row 41 step 2.

## 0.18.26 — Added: `persistant_kv::cas::update` and `persistant::update_record`, a retried compare-and-swap read-modify-write (leaf `kv.cas_record`)

`cas::update(kv, key, ttl, f)` reads the live value, applies `f`, and commits with `compare_and_swap` (`put_if_absent` for an absent key), running `f` again after each lost race and returning `UpdateError::Contended` after 64. `persistant::update_record` is the typed form over a `Record` (same stored envelope as `Store`: kind, schema, upgrade). It is on exactly where `kv.compare_and_swap` is (SQLite, PostgreSQL, MySQL, MariaDB, the memory backend) and refused with `KvError::Unsupported` on a blob store, before anything is written. New matrix leaf `kv.cas_record` (23rd kv/lock leaf); the README no longer lists a stale set of published versions. Verified: 16 concurrent writers land exactly 16 updates on the memory backend and on SQLite through the conformance leaf; the `CasIgnoresExpected` and `CasNotAtomic` defects turn the leaf off; replacing the compare-and-swap with a plain put makes the leaf fail ("an update was lost"). Additive, no breaking change. ROADMAP row 41 step 1; step 2 (fencing token) follows.

## 0.18.25 — a reason on each lint allow

The seven `allow(...)` attributes CodeRipper's GOV-010 flagged now carry a `reason`. No behaviour change.

## 0.18.24 — CI: portfolio workflow moves to CodeRipper 0.47.5

The `portfolio` job's workflow pin moves from coderipper 0.43.49 to 0.47.5 (`c72a6e03`), and the `ci-security` rule id in `.coderipper.toml` becomes `SUP-017` (migrate-rule-ids.py). No code change.

## 0.18.23 — fix: `TextIndex::put` and `remove_many` no longer report `Corrupt` when a concurrent writer commits between their two reads

`put` read the totals record and then the document record without a snapshot, so a writer committing in between made the totals look lower than the document's length and `put` returned `Corrupt("the totals are below a document's length")` (`remove_many` had the same shape). The error is now raised only when the totals are unchanged on a re-read; otherwise the operation retries, and the batch's `require` ops still guard the write. Seen as `concurrent_writers_keep_the_totals_exact` failing on Windows CI runs (2026-11-15). Verified: the built test binary run 300 times fails 10/300 before the fix and 0/300 after.

## 0.18.22 — `KvHandle::text()`: the text index for blocking callers; `TextIndex::remove_prefix_erased`

- **Added (feature `text-index`):** `blocking::registry::KvHandle::text()` returns a `TextHandle` with `put`, `remove_many`, `remove_many_erased`, `remove_prefix_erased`, `postings`, `doc_len`, `stats`, `docs`, `docs_with_prefix` and `search`, each the blocking form of the `TextIndex` method (asked for by sageant, which is synchronous).
- **Added:** `TextIndex::docs_with_prefix` (the document ids under an id prefix, a range scan) and `TextIndex::remove_prefix_erased` (every document under a prefix, in rounds of 100, one atomic erased batch per round; a crash or error between rounds leaves the earlier rounds removed and none half-removed, and a repeat carries on).
- Tests: `tests/blocking_text.rs` on `sqlite-secure`: 250 versions under `a/` (more than two rounds), one under `ab/` and one under `b/`; the canary term is in none of the files after `remove_prefix_erased("a/")`, a plain `remove_many` is the control that leaves it, `ab/1` and `b/1` and the totals are intact, a repeat is 0.

## 0.18.21 — matrix leaf `text.index.erased` and its rows (row 39, step 5); `kv.delete_erased` and `text.index.erased` recorded off on `sqlite` and `sqlite-full`

The leaf that lets the gate see whether a store can forget a document's terms, and a correction to what the SQLite rows claim. **sageant measured (2026-11-15) that an erased delete on `sqlite` and `sqlite-full` leaves stale in-page fragments** of earlier writes (page splits and rebalancing while `secure_delete` was off): after forgetting 30 records of about 700 bytes some of the text stays in the files, while `sqlite-secure` keeps none. The earlier `kv.delete_erased` rows passed because they forgot one key. Both trials now forget thirty (a plain removal on a default-profile database is the control), so the rows read: `kv.delete_erased` and `text.index.erased` **off, wrong** on `sqlite` and `sqlite-full`, **on** on the secure profile (config `secure_delete=on`, which the `sqlite-secure` registry id reads); **off, missing** for PostgreSQL, MySQL, MariaDB (`erase_on_commit` is unsupported) and the four `KvOnBlob` configurations on OpenDAL (no atomic batch). A registry need for either leaf is now met by `sqlite-secure` only. The limit is stated in the README, the design note, the `delete_erased` and `remove_many_erased` docs and the `sqlite` and `sqlite-full` notes. New test `tests/text_erased_many.rs`: the plain removal finds the terms (control), `sqlite-secure` leaves none for the text index and for kv values, and `sqlite` and `sqlite-full` keep some (so a future fix shows as a failing test to update). `text.index.erased` is in the vocabulary; the `checked_in_matrix_*` counts move (+1 per server file, +4 for SQLite) and the server tests expect the leaf off as missing. The PostgreSQL, MySQL and MariaDB rows are written by hand to the generator's format and checked by the CI matrix diff against the real servers.

## 0.18.20 — a PostgreSQL `void` result reads as `()`: `FromValue for ()`, `FieldKind::Unit`, the driver carries `void` as NULL (issue #229)

`SELECT void_fn($1)` through `sqlx_query!` (Humboldt gap 3, issue #229) did not compile: sqlx describes a `void` column as `()` and `()` had no `FromValue` (`the trait bound (): FromValue is not satisfied`). Now `persistant_relational::FromValue` is implemented for `()` (it accepts only NULL; `FieldKind::Unit` is new and the enum is `#[non_exhaustive]`), and `PgBackend`'s decoder carries a `void` column, a zero-length datum that is not NULL on the wire, as `Value::Null` instead of refusing the type (`docs/DECODER-AUDIT.md` has the row). Because sqlx cannot say a void column is non-null, `sqlx_query!` types it `Option<()>`, which reads `None`; `Row::get::<()>` reads `()`. MySQL, MariaDB and SQLite have no void type and are unchanged.

Reproduced red first against a real PostgreSQL 16: a hand-written offline `.sqlx` entry for `SELECT persistant_void_fn($1)` (the shape Humboldt hit; the function inserts a row) failed to compile with exactly the reported error. Now the statement compiles, runs, and its side effect is there; the driver test reads `pg_sleep(0)` as `()` and `None`, and a non-NULL value is not a void. Removing the decoder arm fails the driver test.

## 0.18.19 — `TextIndex::remove_many_erased` (row 39, step 4)

`persistant_kv::text::TextIndex::remove_many_erased(index, doc_ids)` (feature `text-index`): as `remove_many`, with the postings (their keys hold the documents' terms) and the document records removed by `BatchOp::DeleteErased` in the **same atomic batch**, so on SQLite (`sqlite`, `sqlite-full` including its WAL, `sqlite-secure`) the terms are overwritten in the file and the write-ahead log is truncated after the commit; a backend that cannot erase inside a batch (memory, PostgreSQL, MySQL, MariaDB) returns `Unsupported` before anything changes. This is the whole-document forget SageAnt asked for; it is simpler than the tombstone-and-journal sequence the design note first drew, because the erased batch is atomic (the design note says so). If a reader keeps the log from being truncated the call returns an error after its batch has committed (the documents are gone, their terms may still be in the log); **calling it again with the same ids finishes the job**: documents already removed are ignored and a repeat still runs an erased step (a batch with an erased delete of a key that is not there), which truncates the log. Not covered, stated: a posting or record an earlier plain `put` replaced or a plain removal deleted, unless the store is `sqlite-secure`; copies a file system, snapshot or backup keeps.

Verified through the registry with raw-file read-back of a canary term on `sqlite` and `sqlite-full`: a plain `remove_many` leaves the term in the files (control), `remove_many_erased` leaves none, the rest of the index and the totals are right, an unknown id is ignored; memory refuses and changes nothing; with a reader holding the log the call reports it, and the repeat call leaves the term in none of the files. Two mutations each fail tests: treating the erased removal as plain, and dropping the repeat step. Not yet: the matrix leaf `text.index.erased` and its rows.

## 0.18.18 — `persistant_kv::text_tokenizer::tokenize`, feature `text-index-tokenizer` (row 39, step 3)

The helper that turns text into the `(term, frequency)` pairs `TextIndex::put` takes, behind the new cargo feature `text-index-tokenizer` of `persistant-kv` (root crate feature of the same name; it implies `text-index`). **New dependencies, only with the feature**, newest on crates.io at writing (PM ruling 2026-11-15): `unicode-segmentation` 1.13.3 (MSRV **1.85.0**, MIT OR Apache-2.0) and `unicode-normalization` 0.1.26 (MSRV **1.36**, (MIT OR Apache-2.0) AND Unicode-3.0, a term `deny.toml` already allows). **Effect on persistant's own MSRV: none**: both are below this workspace's 1.94, so it stays 1.94. `persistant-kv` without the feature pulls neither; `Cargo.lock` gains `unicode-segmentation` and two dependency edges (`unicode-normalization` was already locked).

`tokenize` does NFKC normalisation, lower-casing (not case folding: `Straße` stays `straße`), UAX #29 word boundaries (punctuation and white space dropped; `don't` and `3.14` stay whole; each Han ideograph is a word; a kana run is one word), and drops a word over 64 bytes; no stemming, stop words or language detection. The result is sorted by term with counts. Verified on a fixed corpus (words and counts, empty and punctuation-only input, apostrophes and numbers, composed versus decomposed é, full-width forms, the fi ligature, `Straße` versus `STRASSE` as a stated non-match, Han, katakana, mixed scripts, the 64-byte limit written out in the test and counted in bytes not characters) and end to end (text tokenised, put into a `TextIndex`, found by a query written composed, decomposed or full-width). Five mutations each fail a test: no NFKC, no lower-casing, a limit of 65, no length filter, a limit counted in characters.

## 0.18.17 — matrix leaf `text.index` and its rows (row 39, step 2)

`persistant_kv::text_conformance::certify(target, backend, version, config, env)` (feature `text-index`) records `text.index` for a kv backend: **on** only when the target passed and both controls behaved, **off as missing** where the backend says `Unsupported`, **off as wrong** where an operation answered otherwise. The checks run `TextIndex` against a plain map after every operation of a 30-step scripted sequence of puts, replaces and removals (totals, every document's length, every term's postings paged by two, the document list, Any and All searches, and the exact count of posting keys, so a stale posting is caught), then eight concurrent writers of different documents (totals exact) and of one document with eight texts (exactly one survives), five rounds each. The concurrent writers run on one task with a yield before every read and batch, so every writer reads before any writes: that is what makes a batch that ignores its `Require` visible. Controls: a correct memory kv passes; memory kvs whose batch ignores its `Require` or is not applied as a unit must fail (they do).

Rows: **on** for `sqlite`, `sqlite-full`, PostgreSQL, MySQL and MariaDB (`kv-on-relational:*`; the PostgreSQL, MySQL and MariaDB rows are written by hand to the generator's format and checked by the CI matrix diff against the real servers); **off, missing** for the four `KvOnBlob` configurations on OpenDAL (no `ordered_scan_values`). `text.index` is in the vocabulary. The `checked_in_matrix_*` counts move accordingly (+1 per server file, +2 for SQLite). Not yet: the tokenising helper (`text-index-tokenizer`) and erased removal.

## 0.18.16 — `BatchOp::DeleteErased`: an erased delete inside an atomic batch (SQLite); `RelationalTx::erase_on_commit`

New `BatchOp::DeleteErased { key }` (`BatchOp::delete_erased(key)`): as `BatchOp::Delete`, and where the backend can, the stored bytes are overwritten as part of the same atomic unit. SageAnt needs this for forgetting a whole lineage (documents, links, index postings) in one batch (relayed by the PM). On SQLite (`sqlite`, `sqlite-full` including its WAL, `sqlite-secure`) the batch is **one transaction** with `secure_delete` on, and the write-ahead log is truncated after the commit; on memory, and on any backend whose transaction cannot erase (PostgreSQL, MySQL, MariaDB; a blob store has no batch), the **whole batch is refused with `Unsupported` before anything runs**, never quietly done as a plain delete. New default method `RelationalTx::erase_on_commit` (default `Unsupported`; SQLite implements it; `Faulty`, `Traced`, `Bounded` and the registry's `AnyTx` forward it), used by `KvOnRelational::batch`.

Honest limit, tested: the log truncation is a step after the commit. If a reader holds a snapshot and the log cannot be truncated, the batch has committed (the keys are gone) and the call returns an error saying the write-ahead log could not be truncated, rather than `Ok`; calling it again is harmless. The truncating checkpoint now waits at most about a second for readers (it used the connection's 30-second busy timeout, five times over, in the first version of this change); `execute_erased` shares the helper and now reports the same condition instead of ignoring the checkpoint's busy flag.

Verified through the registry (async and blocking, bounded and not) with raw-file read-back: a plain batch delete leaves the canary in the files (control), the erased batch leaves none on `sqlite` and `sqlite-full`; a refused `Require` changes nothing; an erased delete mixes with puts and plain deletes in one batch; memory refuses the whole batch and applies nothing; a held reader makes the batch report the untruncated log (and the same batch without the reader completes). Three mutations each fail tests: no `secure_delete`, no truncation after commit, `KvOnRelational` not requesting the erasing transaction.

## 0.18.15 — fix: `open_named("sqlite-full", ..)` with a `rel.*` need answered `Unmet` / `NoRow`

**Defect in 0.18.12 (and earlier, since `sqlite-full` gained relational rows in 0.12.1): a patch release is warranted.** `registry::open_named` checks the gate twice, the second time against the backend it actually opened. For the relational surface it set the `dialect` fact from the backend's *name*, which is `sqlite-full` for the durable profile, while every recorded row says `dialect=sqlite`; so the second lookup found no row and `open_named("sqlite-full", .., rel.values)` (and every other `rel.*` need) was refused, although `providers` listed `sqlite-full` for the same need. `sqlite` worked only because its name equals its dialect, and the kv path is unaffected. The fact now comes from `RelationalBackend::dialect()`, which is `sqlite` for both profiles (and `postgres`, `mysql`, `mariadb` as before).

Found while testing `delete_erased` through the registry (the relational handle of `sqlite-full` could not be opened to test it). New tests, red before the fix (28 listings failed on the unfixed tree, all `sqlite-full` with a `rel.*` need): `tests/registry_listed_opens.rs` runs, for every id the local build offers and every capability in the vocabulary, alone and beside `kv.get`, `providers` then `open_named` and fails if a listed id is refused at open (the generic form of this defect), plus an end-to-end open of `sqlite-full` for `rel.values` and `rel.transaction` that runs a statement; `tests/registry_servers.rs` runs the same check on each server the CI jobs provide (the server ids are not opened locally: a port nothing listens on costs a connection timeout per listing).

## 0.18.14 — fix: `delete_erased` / `execute_erased` reach the registry's handles, bounded or not; blocking `KvHandle::delete_erased`, `BlobHandle::delete_erased`, `RelHandle::execute_erased`

0.18.12 added `delete_erased` and `execute_erased` to the backends, but the wrappers the registry builds did not forward them, so every call through a handle got the default `Unsupported`: `AnyKv`, `AnyBlob`, `AnyRel`, `persistant_sqlx::Bounded` (the call-bound wrapper) and the relational `Faulty` and `Traced` wrappers. They forward now, so `registry::open_named(..).kv().delete_erased(key)` works on `fs` and on SQLite (`sqlite`, `sqlite-full` including its WAL file, `sqlite-secure`), with or without a call bound; memory, PostgreSQL, MySQL and MariaDB still say `Unsupported`, honestly. The blocking facade gains `KvHandle::delete_erased`, `BlobHandle::delete_erased` and `RelHandle::execute_erased` (SageAnt's request, relayed by the PM).

Verified through the registry with raw-file read-back: a canary survives a plain delete on a WAL database (in the `-wal`, the control) and a file's bytes stay readable through a second hard link, and neither survives the erased call, async and blocking, bounded and not. Four mutations each fail a test: removing the forward in `AnyKv`, `AnyRel`, `AnyBlob` or `Bounded`. Not in this change: the batch form (`BatchOp::DeleteErased`, one atomic erased batch), which follows.

## 0.18.13 — `persistant_kv::text::TextIndex`, feature `text-index` (row 39, step 1)

A text index as a layer over any kv backend with atomic batches and snapshot scans (memory, SQLite, PostgreSQL, MySQL, MariaDB; `Unsupported` on a blob store), behind the new cargo feature `text-index` of `persistant-kv` (root crate feature `text-index`); **no new dependency**. It takes terms with frequencies, not text, and hands out integers so a consumer ranks with its own formula: `postings(index, term, after, limit)` (`doc_id`, tf, ascending, paged, one snapshot), `doc_len`, `stats` (documents, total length) and `docs` (all document ids). `put` replaces a document (stale postings removed, totals moved by the difference) and `remove_many` removes documents with all their postings, each in **one batch** with a `Require` on the corpus totals and the document's record; a lost race retries up to 64 times (yielding between tries; a test with 12 racing writers exhausted 16). `search` (Any / All, term-frequency order, ties by `doc_id`) is a convenience; there is no BM25 and no expiry in v1. The corpus totals are one record every writer requires, so writers serialise (stated in the module docs). Design: `docs/DESIGN-TEXT-INDEX.md`, accepted by the PM and SageAnt 2026-11-15.

Verified against a plain map held by the test after every operation of a 120-step scripted sequence of puts, replaces and removals (stats, every document's length, every term's postings paged by two, the document list, Any and All queries, and the exact set of keys, so a replace or removal leaves nothing stale), on memory and on a real SQLite file, with concurrent writers on both (different documents: totals exact; one document, eight texts: exactly one survives). Three mutations each fail a test: dropping the stale-posting cleanup, skipping the posting deletes of `remove_many`, dropping the `Require` on the totals. Not yet: the matrix leaf `text.index`, the tokenising helper (`text-index-tokenizer`) and erased removal.

## 0.18.12 — opt-in SQLite `secure_delete` profile, registry id `sqlite-secure`, capability `storage.secure_delete` (row 38 follow-up)

`SqliteBackend::open_secure(path)` opens with `secure_delete` on for every connection of the pool and the rollback journal named explicitly: content a statement frees or overwrites is zeroed in the database file as it goes, which closes the case `execute_erased` cannot reach afterwards (a value an earlier plain `put` overwrote or a plain `delete` removed). It reports as `sqlite`; `secure_delete()` says it was asked for. The registry offers it as the new id `sqlite-secure` (`known_ids` grows by one), listed with the recorded row `storage.secure_delete` (config `dialect=sqlite;secure_delete=on`), so a consumer names it as a **preference** in its needs (`prefer(vec![storage.secure_delete])`): it orders `sqlite-secure` first and never excludes `sqlite` or the others.

Verified by scanning the raw files: two canary values, one overwritten by a short value and one deleted by plain statements, leave a canary in the file on the default profile (the known-bad control) and none on the secure profile; the registry test repeats it through the handle; with the pragma turned off the test fails. **Not WAL:** measured, `secure_delete` does not reach a WAL file's earlier page images (the canary stayed in the `-wal`), so there is no durable form and `sqlite-full` does not claim the row; on a WAL database use `kv.delete_erased`, which checkpoints. Not covered: the rollback journal's pre-images (removed, not zeroed, at transaction end), and anything a file system, snapshot or backup keeps.

## 0.18.11 — docs: design note for a text index (ROADMAP row 39)

`docs/DESIGN-TEXT-INDEX.md`: a lexical-search layer over kv (leaf `text.index`, same contract on every backend with `kv.batch_atomic` and `kv.ordered_scan_values`) first, native engines later as a separate capability (PM ruling 2026-11-15). Shaped to SageAnt's reply: v1 hands out integers (postings with tf, document length, corpus totals, an all-documents scan) so a consumer ranks with its own BM25, plus an Any/All search in term-frequency order; takes terms, not text; erased removal that is atomic for the statistics and resumable for the postings, with its stated limits (including the SQLite free-space case row 38 leaves open); key layout; tests with controls; the dependencies' MSRVs. Documentation only; no code.

## 0.18.10 — docs: README limits for atomic batches and erased delete; ROADMAP rows 38, 39, 40

README "Limits" now says where `kv.batch_atomic` is available (SQLite, PostgreSQL, MySQL and MariaDB; not a blob store through `KvOnBlob`, so the matrix has no rows for memory or `fs`) and what `blob.delete_erased` / `kv.delete_erased` promise and do not (contents overwritten, not gone from the disk; per-backend state). ROADMAP row 38 records what is built, row 39 stays scheduled, row 40 records `Endpoint::fits` as done. Documentation only.

## 0.18.9 — matrix rows for `blob.delete_erased` and `kv.delete_erased` (row 38, slice 4)

`persistant_opendal::certify_delete_erased` records `blob.delete_erased` for `opendal-fs` (with and without `atomic_write_dir`: **on**, both controls held) and for `opendal-memory` (**off, missing**: no file to overwrite). The `opendal_matrix` example adds `kv.delete_erased` rows for `KvOnBlob` over the same configurations: on for `fs` in-place and `fs` with a scratch directory; off as missing for the memory service and for strict `fs` without a scratch directory (no `kv.put` there). Both ids are in the vocabulary with their contract. The reading is a second hard link to the file made before the delete: a plain delete leaves the canary readable through it (known-bad control), `delete_erased` does not; with the overwrite removed the certify test fails. `matrix/opendal.tsv` gains the 7 rows. `matrix/sqlx-sqlite.tsv` records `kv.delete_erased` **on** for `sqlite` and `sqlite-full` (the database file, `-wal` and `-journal` read back for a canary; a plain delete on another database is the known-bad control), and `matrix/sqlx-{postgres,mysql,mariadb}.tsv` record it **off, missing**, from the call (`KvOnRelational` returns `Unsupported`: those servers keep a deleted tuple until vacuum / purge, and the log and backups keep it). The shared `ErasedTrial` / `erased_row` live in `persistant_core::erased`; the PostgreSQL, MySQL and MariaDB rows were written by hand from that known result and are checked by the CI matrix diff.

## 0.18.8 — `Endpoint::fits` is public

`registry::Endpoint::fits(&self, &EndpointSpec) -> Result<bool, OpenError>` was private; a consumer choosing storage through `providers` could list each `Listing::endpoint` but not ask whether the endpoint it holds fits one (SageAnt's request). It is now public with the rules written down: `None`/`Path` match their spec; a URL (literal or read now from its environment variable or file) must carry a scheme the spec lists; an unreadable secret is an `Err` that never carries the URL. `open_named` already used it and is unchanged. Tested for each endpoint kind against each spec, a scheme-less URL, an unreadable variable (the error holds no password), and the `memory` listing through `providers`.

## 0.18.7 — `KvOnRelational::delete_erased` (row 38, slice 3b)

`KvOnRelational` implements `KvBackend::delete_erased` through `RelationalBackend::execute_erased`: erased on SQLite (`secure_delete` plus a truncating WAL checkpoint, see 0.18.6), `Unsupported` on PostgreSQL and MySQL/MariaDB, which have no such statement (a deleted tuple stays until vacuum / purge, and WAL and backups keep it).

Verified by scanning the raw database file, `-wal` and `-journal` for a canary value after the delete, on `open` and `open_durable`: plain `kv.delete` leaves it (the control), `kv.delete_erased` does not; routing it through plain `execute` fails the test. **Not covered:** a value an earlier plain `put` overwrote (old bytes may sit in free space inside a page), and anything a file system or backup keeps.

## 0.18.6 — `RelationalBackend::execute_erased`, SQLite (row 38, slice 3a)

New default method `RelationalBackend::execute_erased(sql, params)` (capability `relational.execute_erased`): run a deleting statement so the storage the old contents occupied is overwritten where the backend can. Default `Unsupported`, so PostgreSQL and MySQL are unchanged (a deleted tuple stays until vacuum / purge, and WAL and backups keep it: a limit, not a pass). `SqliteBackend` implements it on one connection: `PRAGMA secure_delete = ON`, the statement, `PRAGMA wal_checkpoint(TRUNCATE)`, then the earlier `secure_delete` setting is put back.

Verified by scanning the raw database file, `-wal` and `-journal` for a canary after the delete, on `open` and `open_durable`: a plain delete leaves it in the files (the control), the erased delete does not. Two mutations each fail the test: `secure_delete` left off (canary in `db.sqlite`), and a `PASSIVE` instead of `TRUNCATE` checkpoint (canary in `db.sqlite-wal`). **Not covered:** a value overwritten earlier while `secure_delete` was off, a crashed write's rollback journal, and anything a file system or backup keeps. `KvOnRelational::delete_erased` follows once the kv slice (#241) is in.

## 0.18.5 — `KvBackend::delete_erased` (row 38, slice 2)

New default method `KvBackend::delete_erased(key)` (capability `kv.delete_erased`): overwrite the bytes that stored the value, then remove the key. Default `Unsupported`, so no existing backend changes. `KvOnBlob` forwards to the blob's `delete_erased`, so it works over `OpendalBlob` on `fs` (zero-fill, sync, unlink) and is `Unsupported` over a blob that lacks it. `Instrumented`, `Traced` and the fault wrapper forward it. Same promise as the blob leaf: contents overwritten, not "gone from the disk".

Verified through a second hard link to the record file: plain `kv.delete` leaves the value readable there (control); `kv.delete_erased` does not. Not yet: SQLite (`secure_delete`, WAL checkpoint), PostgreSQL / MySQL, KvOnRelational, and the matrix rows.

## 0.18.4 — `BlobBackend::delete_erased` (row 38, first slice)

New default method `BlobBackend::delete_erased(key)` (capability `blob.delete_erased`): overwrite the stored bytes, then remove the key. The default returns `Unsupported`, so no existing backend changes. `OpendalBlob` on `fs` implements it (zero-fill in place, `sync_all`, unlink); the memory service stays `Unsupported`. `Instrumented` and `Traced` forward it. The promise is "contents overwritten before the name was removed", not "gone from the disk": journaling and copy-on-write file systems, SSD wear levelling, snapshots and backups can keep copies.

Verified by reading the file back through a second hard link to the same inode: plain `delete` leaves the canary readable there (the known-bad control), `delete_erased` leaves zeros; with the overwrite removed the test fails. Not yet done for row 38: `kv.delete_erased`, SQLite (`secure_delete`, WAL checkpoint), PostgreSQL / MySQL, and the matrix row.

## 0.18.3 — `TestDb::template` and `TestDb::create_from`

`TestDb::template(&admin, &migrations)` migrates once into a database named for a hash of the migrations (`persistant_template_<32 hex>`), under a server advisory lock and through a scratch database renamed into place when complete, so concurrent callers build it once and nobody sees a half-migrated template; `TestDb::create_from(&template)` (and `create_from_with`) is `CREATE DATABASE .. TEMPLATE ..`, retried while the server reports the source in use. New `TestTemplate` (`name`, `drop_database`); templates outlive the binary and `sweep` does not touch them. Additive; no new dependency. Verified against PostgreSQL 16: schema and seed rows present, a write to one copy reaches neither a sibling nor the template, eight racing callers give one template and eight copies, a failing migration leaves no template and no scratch database. Timing (one run, a 60-table stand-in schema, not Humboldt's): 19 databases by migrating each 36.8 s, by template 11.8 s (`bench/testdb-template.md`).

## 0.18.2 — feat: `sqlx_query!` binds `Vec<Uuid>`, `Vec<bool>`, `Vec<i64>`, `Vec<f64>` and `Vec<String>` array parameters

A parameter sqlx describes as `UuidArray`, `BoolArray`, `Int8Array`, `Float8Array`, `TextArray` or `VarcharArray` now carries its element type from the macro to the bind (`Bound::with_array_hints`), so `WHERE id = ANY($1)` with a `Vec<Uuid>` binds as `uuid[]`, and an empty array binds with its described type instead of having none to infer. A statement with no array parameter expands exactly as before. Verified on `OnConn` against PostgreSQL 16 by `tests/sqlx_bridge_array.rs` (values and empty), which fails with `operator does not exist: uuid = text` when the hint is not emitted; the macro's own unit tests cover the hint list and that an array placeholder gets no cast. An array parameter is accepted only in the `= ANY($n)` form (any other use is `Unsupported`, as for the other backends).

— lane: persistant

## 0.18.1 — ROADMAP rows 37 to 39

ROADMAP rows 37 (`PgSession::connect_with_options`, built in #235), 38 (a tested secure-delete capability) and 39 (a text-index capability), the last two requested by SageAnt through the PM. Documentation only.

## 0.18.0 — **BREAKING**: `RelError` keeps the server's SQLSTATE and message; new `RelError::Database`

**Breaking.** `RelError::UniqueViolation`, `ForeignKeyViolation` and `CheckViolation` gain a field `server: Option<Box<ServerError>>` (boxed so `RelError` stays small) and, with the new variant `RelError::Database { constraint, server }`, become `#[non_exhaustive]`. `ServerError` (`sqlstate`, `message`, `table`, `column`, `detail`; build with `ServerError::new(..).with_table(..)`) is new, as are `RelError::server_error() -> Option<&ServerError>` and `RelError::constraint() -> Option<&str>` (the name lives once, in the variant's `constraint`). Driver crates build the variants through `RelError::unique_violation(constraint, server)`, `foreign_key_violation`, `check_violation` and `database`.

A PostgreSQL database error with no category of its own (a trigger's `RAISE` with any SQLSTATE, a syntax error) is now `Database`, not `Backend(String)`: its code and message are in `server_error()`. `Backend` stays for failures that did not come from the server (decode, bind, protocol). The PostgreSQL driver and the `OnPool`/`OnConn` bridge fill `server`; SQLite and MySQL leave it `None` and keep `Backend` for unmapped errors.

Migration: add `..` to every pattern on those three variants (`UniqueViolation { constraint, .. }`), add a `Database { .. }` arm (or a wildcard) to an exhaustive match, and read a PostgreSQL error you matched as `Backend(text)` through `server_error()`. Verified against PostgreSQL 16: a trigger's `RAISE` with a custom SQLSTATE, one with `check_violation`, a UNIQUE and a CHECK violation each give their code and message through `PgBackend` and `OnConn`; a `Backend` error has none.

## 0.17.16 — `PgSession::connect_with_options`

`native::PgSession::connect_with_options(PgConnectOptions, SessionSettings)` connects from ready-made sqlx options, for a caller that holds options rather than a URL (the options of a test pool): options cannot be turned back into a URL without losing the password and TLS settings. `PgSession::connect` now builds its options and calls it, so the two share one path. Additive. Verified against PostgreSQL 16: the session carries the settings, and an error from a wrong password does not contain it.

## 0.17.15 — feat: `TestDb` can skip its per-test drop (`Cleanup::Defer`) and `TestDb::sweep` clears old test databases in one pass

`DROP DATABASE .. WITH (FORCE)` forces a checkpoint, so many `TestDb` drops at once queue behind it (Humboldt, ROADMAP row 36: 19 tests, 70 s with the drop against 15.7 s without; I did not repeat that measurement). `TestDb::create_with(&admin, TestDbOptions::default().cleanup(Cleanup::Defer))`, or `PERSISTANT_TESTDB_CLEANUP=defer` in the environment of `TestDb::create`, leaves the database when the handle goes out of scope; `TestDb::sweep(&admin, older_than)` drops, one at a time, every database named by this module (`persistant_test_<digits>_<digits>_<digits>`, the middle number being the creation time) that is older than the bound, and returns how many. Run it once at the start of the test binary or CI job with a bound longer than any test: a bound of zero also drops a parallel binary's live databases. Nothing else is touched: a database someone named `persistant_test_x` is left alone. `drop_database` still always drops, and the default mode is unchanged. Verified against PostgreSQL 16 by `tests/test_db.rs`: Defer leaves the database and the default drops it (control), an explicit `drop_database` drops a deferred one, and `sweep` drops an old name while keeping a younger one and two look-alike names; unit tests cover the name parser and the environment value. Additive.

— lane: persistant

## 0.17.14 — persistant_relational::Value::Array: PostgreSQL array parameters (= ANY($1)) with a described element type

Adds `Value::Array(Vec<Value>)` (PostgreSQL only), `ArrayElem` (the element type: `Bool`, `Int8`, `Float8`, `Text`, `Bytea`, `Uuid`), `ToValue` for slices and `Vec`s of `i64`, `i32`, `f64`, `bool`, `String`, `&str` and `Uuid`, `Bound::with_array_hints` and the provided `Runner::run_query_hinted` / `run_execute_hinted`. `persistant-sqlx` binds an array in the binary format with the element type in its header: from the elements when they show it (`Int` is `int8[]`, `Text` is `text[]`), or from the hint, which is how an empty array and a `uuid[]` (carried as text) get their type. `prepare` accepts an array for a native-array placeholder on PostgreSQL and refuses it for a scalar one. Nothing is cast: a mixed list, a nested array, an empty or all-NULL list with no described type, an element of the wrong kind, and a uuid that is not a uuid are `RelError::Unsupported`. SQLite and MySQL return `Unsupported` for an array (a test each). Verified on PostgreSQL 16: `int8[]`, `text[]`, `boolean[]`, `double precision[]`, a NULL element, an empty array and a `uuid[]` with their types, and the control that an unhinted uuid array is refused by the server as `uuid = text`. The `sqlx_query!` macro passing the hints is the next change; until then a `&[Uuid]` runs through `Bound` only with hints set by hand. Additive.

## 0.17.13 — feat: runtime SQL on a held sqlx connection or pool (`OnConn`/`OnPool::query`, `execute`) and a typed `Row::get`

`OnPool` and `OnConn` get `query`, `query_one`, `query_optional` and `execute`, each taking a statement text built or written at run time and `&[Value]` arguments: no build-time check and no `.sqlx` data, for the call sites that today use `sqlx::query(..).bind(..)` (ROADMAP row 35, Humboldt's about 250). The PostgreSQL text goes as written (no UniSQL translation, no cast added); arguments bind as the bridge binds them and rows decode as `PgBackend` decodes them. `Row::get::<T: FromValue>(i)` and `Row::get_opt::<T>(i)` read a column by index, the error naming the 1-based column. A `uuid`/`timestamptz`/`date`/`jsonb` argument needs a cast written through text (`CAST(CAST($1 AS text) AS uuid)`); a bare `$1::uuid` fails once a NULL has been bound first on the connection (the null-then-some bug of 0.17.7), which a test pins. Verified against PostgreSQL 16 by `tests/bridge_runtime_sql.rs` (execute, query, query_one on no rows, query_optional, NULL reads, a missing column, NULL then a value through the text cast, and a pool). Additive.

— lane: persistant

## 0.17.12 — docs: ROADMAP rows 34 to 36, the server's message and SQLSTATE kept on RelError

Adds rows 35 (runtime-SQL path on OnPool/OnConn plus `Row::get`) and 36 (TestDb without the per-test drop cost), and records the shape ruled for Humboldt's request (`ServerError` carried by the database-error variants and a new `Database` variant, `RelError::server_error()`, Breaking in 0.18.0) and its test plan. No code changes.

— lane: persistant

## 0.17.10 — persistant_sqlx::native: COPY out and in on a PgSession transaction (phase 3)

Adds `PgTx::copy_out` (a `Stream` of `Bytes`) and `copy_in` (a sink with `send`, `finish`, `abort`) with the closed `CopyFormat` (Text, Csv, Binary, PostgreSQL defaults), `Ident` table and column lists, and a static-template `SELECT` source (docs/DESIGN-PG-NATIVE-SESSION.md, phase 3). Only on a `PgSession` transaction: a COPY abandoned half way leaves its connection mid-protocol, which a pooled connection would hand to the next caller, so a pooled transaction returns `Unsupported`. `CopyOutStream::drain` discards an unread rest. Verified on PostgreSQL 16: each format's bytes and NULL form, chunks that split rows, row counts, a dropped or aborted sink leaving nothing behind, a drained and an abandoned stream, hostile identifiers, and a 1000-row binary transfer between two sessions arriving identical. Adds `bytes` and `futures-core` as dependencies. Additive.

## 0.17.9 — persistant_sqlx::native: PgSession, one dedicated connection with allow-listed session settings (phase 2)

Adds `native::PgSession` (docs/DESIGN-PG-NATIVE-SESSION.md, phase 2): one non-pooled PostgreSQL connection that keeps its session state, `SessionSettings` (a closed allow-list: `DateStyle` `ISO, MDY`, `TimeZone`, `extra_float_digits`, `IntervalStyle`, and statement/lock/idle-in-transaction timeouts that are off unless asked), `PgSession::begin(TxOptions)` returning the ordinary `PgTx`, and `show` for a `[a-z_.]` name. It never reconnects: a killed connection fails and keeps failing. `DateStyle` and `TimeZone` are set after connect with a parameterised `set_config` because sqlx fixes them in its startup packet; no SQL text is built from a value. Verified on PostgreSQL 16: settings arrive and the plain session has none (controls), state survives transactions, a terminated backend is an error and stays one, a connect failure does not carry the secret. Additive.

## 0.17.8 — fix: a test no longer trips clippy err_expect on Rust 1.100

`tests/blocking_registry.rs` used `r.err().expect(..)`, which `clippy::err_expect` (new in Rust 1.100) rejects under `--all-features`; it now matches `let Err(e) = r else { panic!(..) }` (the Ok type is not `Debug`, so `expect_err` does not apply). Test-only. Verified: `cargo +stable clippy --workspace --all-targets --all-features -- -D warnings` fails before on this line and is clean after.

## 0.17.7 — fix: a Uuid/timestamp/date/json parameter bound NULL first no longer breaks a later value on the same connection

`persistant::sqlx_query!` rewrites a parameter sqlx described as `Uuid`, `Timestamptz`, `Timestamp`, `Date`, `Time`, `Json` or `Jsonb` to `CAST($n AS type)`, and binds values as text. The server infers an untyped parameter's type from that cast, so a connection that ran the statement with NULL first cached it with the parameter typed `uuid`, and the next run binding `Some(value)` failed with "incorrect binary data format in bind parameter N" (the statement cache is per connection and keyed by text; a pool hits it whenever it hands back that connection). The cast is now `CAST(CAST($n AS text) AS type)`, which pins the parameter itself to text. Reproduced before the fix and passing after, on `OnConn`, by `tests/sqlx_bridge_null_then_some.rs` (NULL then value, with an always-a-value control). Only a statement run with NULL for such a parameter before a non-NULL one could fail; value-first or NULL-only sequences never did.

— lane: persistant

## 0.17.6 — fix: PostgreSQL and SQLite statements whose placeholders appear out of order bound the wrong values

`prepare` reordered the values by the order the placeholders appear in the text, but PostgreSQL text keeps its own `$n`, so `UPDATE t SET a = $2, b = $3 WHERE id = $1` bound the id to `$2` (Humboldt saw `email_verified is boolean but expression is text`, or `bigint = text`). On PostgreSQL the values now go as written, and so do SQLite's, whose text is numbered (`SELECT ?2, ?1` took its values by appearance); only positional dialects (MySQL) take `param_order`. Verified by unit tests (PostgreSQL and SQLite) that fail without the change and a bridge test against PostgreSQL 16 that updates the row and reads it back.

## 0.17.4 — persistant_sqlx::native: read-only transactions and identifier-safe statements (phase 1)

Adds the Postgres-only `persistant_sqlx::native` module (docs/DESIGN-PG-NATIVE-SESSION.md, phase 1): `TxOptions` (isolation, `READ ONLY`, `DEFERRABLE`, snapshot fixed at begin) with `PgBackend::begin_with`; `Ident` (validated, quoted) and `PgTx::query_ident` / `execute_ident`, whose template is a `&'static str` with `{n}` holes taking one identifier or a comma-joined list. Verified against PostgreSQL 16: a write in a READ ONLY transaction is refused, the snapshot ignores later commits (and, with `snapshot_now(false)`, does not), commit and rollback work after an error and after a long gap, hostile names are quoted in holes and lists, and the `setval($1::regclass,$2,$3)` and `pg_stat_activity` statements run. Additive; nothing existing changes.

## 0.17.2 — docs: design note for a single-connection Postgres session

Adds `docs/DESIGN-PG-NATIVE-SESSION.md`: whether and how `persistant-sqlx` offers one dedicated Postgres connection with
session state, read-only snapshot transactions, safe identifier quoting and COPY streaming, and the raw-`PgConnection`
alternative. No code change.

## 0.17.1 — **Fix**: a dropped `ProcessLock` is released even while a forked child holds a copy of the file

- **Fix (`persistant-opendal`, issue #220): `ProcessLock` unlocks explicitly on drop.** A `flock` belongs to the open file *description*, not the descriptor, so a child forked while the lock was held kept it held after the owner dropped it, until the child `exec`ed (close-on-exec, which `std` already sets, only acts at the `exec`). It showed as a flaky `process_lock.rs` test in CI (PR #219, run 43196444637, "a dropped lock was not released"). `Drop` now calls `File::unlock`, which acts on the description whoever else holds a descriptor to it. Born-red, then green on Linux (rust 1.98): a unit test where a duplicated descriptor stands in for the child's copy (failed deterministically before), and a stress test that spawns children from four threads while the lock is taken and dropped 4000 times (failed within 0.01 s before; green 5 runs of 5 after). A close-on-exec test (`/proc/self/fdinfo`) pins the part `O_CLOEXEC` does cover. Windows: `std` handles are not inheritable and the tests there pass; the new tests are Unix-only. No API change.

## 0.17.0 — **BREAKING**: `ConnectOptions` is `#[non_exhaustive]` and gains `application_name`

- **BREAKING (`persistant-sqlx`): `ConnectOptions` is `#[non_exhaustive]`** (PM ruling A, Humboldt stage 2), so a later setting is not breaking again. A struct literal from another crate (`ConnectOptions { tls, max_connections, acquire_timeout }`, with or without `..ConnectOptions::default()`) no longer compiles. Build one from `ConnectOptions::default()` and set what differs: new `with_tls`, `with_max_connections`, `with_acquire_timeout`, `with_application_name` (or assign the pub fields).
- **New: `ConnectOptions::application_name`** (`Option<String>`, default `None`): the name the server shows for the connection (`pg_stat_activity.application_name`). `Some` overrides the URL's own `application_name`; `None` leaves it alone. PostgreSQL only; `MysqlBackend::connect_with` ignores it. Verified against a real PostgreSQL 16 (`SHOW application_name`, three cases).
- **Not a gap, now said in the docs:** `acquire_timeout` has been configurable since 0.4.31 (default 10 s, sqlx's own is 30 s); `ConnectOptions` documents it and `with_acquire_timeout` sets it.
- **Deprecated: `persistant::registry::Endpoint::Url(String)`** (ROADMAP row 23, held for this release). Replace `Endpoint::Url(url)` with `Endpoint::Secret(ConnectionSecret::literal(url))`, or `Endpoint::url_env("NAME")` to read it from the environment at open. Matching on `Endpoint::Url` keeps working (with a deprecation warning); a build with `-D warnings` must change it.
- **Consumers that must repin (one line each):** Humboldt (`backend/src/db.rs:40`, pin 0.16.16): replace the `ConnectOptions { tls, max_connections, acquire_timeout }` literal with `ConnectOptions::default().with_tls(..).with_max_connections(..).with_acquire_timeout(..).with_application_name("db-wipe")`. lightbulb (`src/api/mod.rs:610`, pin 0.9.24, far behind): same literal-to-builder change when it next moves. configurant (`src/persistant/transfer.rs:93,297,492`): `Endpoint::Url` is only deprecated, so add `#[allow(deprecated)]` or move to `Endpoint::Secret`; needed before a `-D warnings` build on 0.17. agent-loop, auth-framework, synapse, agentlife, commy: no `ConnectOptions` literal and no `Endpoint::Url` found, so no source change; the pin moves when they next update.

- **A minor bump regenerates the matrices, and a check says so** (found when the 0.17.0 stamp turned CI red): the `kv-on-blob` / `kv-on-relational` rows of `matrix/*.tsv` record the crate's `MAJOR.MINOR`, so every row goes stale at a minor bump and the registry finds no row. `tools/check-matrix-version.py` (a step of the `spdx` job, with a self-test) fails with `regenerate matrix/*.tsv for <MAJOR.MINOR>` when they differ. The 0.17 matrices are the generator's own output from a run on the stamped head; only the `0.16+` to `0.17+` strings changed.

## 0.16.24 — **CI**

- **CI only:** the portfolio workflow caller is repinned to coderipper 0.43.49 (`33cc3b7e`, coderipper#307), replacing 0.43.41. No code change.

## 0.16.23 — **Tooling**

- **CHANGELOG fragments and a stamp tool** (CireSnave 2026-11-12: every PR stops editing version lines). A PR now adds one `changelog.d/<topic>.md` and never edits `CHANGELOG.md`, a `Cargo.toml` version or `Cargo.lock`; the PM allocates the number and runs `python tools/stamp-version.py <version>` at merge. `tools/check-fragment.py` and the `Changelog fragment` workflow enforce one fragment per PR (or a manual bump). The `VERSION` unit test in `src/lib.rs` no longer hard-codes the number. No library change.

## 0.16.22

- **Advisory locks on an sqlx connection, and a 64-bit key** (Humboldt stage 2). `persistant_sqlx::advisory::{lock, try_lock, lock64, try_lock64}` take a named transaction lock on a `&mut PgConnection` (`&mut *tx` of an `sqlx::Transaction` the program holds), so a module moving to persistant one statement at a time needs no `PgTx`. `persistant_relational::advisory::{lock64, try_lock64}` add the 64-bit key `hashtextextended(name, 0)` (PostgreSQL 11+) beside the existing `hashtext(name)` ones, which are **unchanged**. The two keys are different locks (a 32-bit and a 64-bit holder of one name do not contend): the module notes say when each is right. Additive.

## 0.16.21

- **CI only:** the portfolio workflow caller is repinned to coderipper 0.43.41 (`4bcf55e4`). No code change.

## 0.16.20

- **Docs only:** ROADMAP row 33, a gap: no blob backend declares `Durability::Machine` with `blob.create_exclusive` (agent-loop's run record needs it). No code change.

## 0.16.19

- **Live check at open, opt-in** (ROADMAP row 10, `DESIGN-KINDS` D3): `OpenOptions::with_live_check()` runs one transaction on the server before the handle is returned: create a temporary table, write a row, read it back, drop the table, roll back. It proves what the recorded matrix cannot know about a deployment: that **this role** holds the `TEMP` privilege and that transactions roll back. Off by default (the matrix lookup stays the gate). A failure is `OpenError::LiveCheck { id, reason }`; `memory` and `fs` have no relational layer and are refused before any I/O with `OpenError::LiveCheckUnsupported { id }`. The opt-in sits on `OpenOptions`, the program's own open call, because `Needs` carries capabilities only. Additive (`OpenError` and `OpenOptions` are `#[non_exhaustive]`).

## 0.16.18

- **`rel.error.deadlock`** (ROADMAP row 1, typed errors): a lock cycle between two transactions must end with exactly one `RelError::Deadlock` and one transaction that completes and commits, not an opaque backend error. On for PostgreSQL, MySQL and MariaDB; off on SQLite (one write lock, so no cycle). Known-bad controls: a backend without transactions (no cycle forms) and one that returns every error unclassified. Additive: a new `conformance::Leaf::DeadlockClassified` (the enum is `#[non_exhaustive]`; `Leaf::ALL` grows from 12 to 13) and one vocabulary id.

## 0.16.17

- Documentation only, no code change.

## 0.16.16

- **Fix: `persistant-sqlx` no longer turns on sqlx's `time` feature** (Humboldt: 39 `sqlx::query!` sites failed to compile in a chrono project). sqlx's macros return `time` types as soon as that feature is on anywhere in the build, and cargo unifies features, so enabling it here overrode a consumer's `chrono`. The driver now decodes `DATE`, `TIME`, `TIMESTAMP` and `TIMESTAMPTZ` through `chrono` (same text output, covered by the existing decode tests on PostgreSQL and SQLite); a consumer that wants `time` types turns on sqlx's `time` itself and the macros follow it. New `tests/sqlx_features.rs` reads sqlx's resolved features from `cargo tree` and fails if `time` is among them (re-enabling it fails both tests). `Cargo.lock` loses `time` and gains chrono's platform crates. Present since 0.16.8 at least; no API change.

## 0.16.15

- **`FromValue for Vec<String>`** (ROADMAP row 31, Humboldt's two `text[]` fields): the PostgreSQL driver now carries `text[]`, `varchar[]`, `name[]` and `char(n)[]` columns as **JSON array text** (`["a","b c"]`, a `NULL` element as `null`) instead of failing loud, and `Vec<String>` reads it (feature `json`; a `NULL` element is an error naming the type, `COALESCE` it away or read the text with `serde_json`). `uuid[]` and the other array types still fail loud, naming the type. The one behaviour change: a query that returned `Unsupported` for a text-array column now returns a value. Reading only; writing an array back is `ARRAY(SELECT jsonb_array_elements_text($1::jsonb))` in the statement. Additive otherwise.

## 0.16.14

- **PostgreSQL layer cost against direct sqlx measured** (ROADMAP row 30, auth-framework's throughput question): new example `persistant-sqlx/examples/pg_vs_sqlx.rs` times the same statements on the same pool through `PgBackend` and through `sqlx::query`; `bench/pg-vs-sqlx.txt` records three runs on a developer machine against PostgreSQL 16.15 in a container. p50 ratio persistant/direct lay between 0.969 and 1.053 with no workload consistently on one side of 1.0: at a 1.7 to 5.8 ms round trip the layer's cost cannot be told from zero. One connection, one operation at a time; concurrency, a same-host server and the key-value index layer's extra keys are not measured. No library change.

## 0.16.13

- **`persistant_sqlx::TestDb`** (ROADMAP row 29, Humboldt): a fresh PostgreSQL database for one test, in place of `#[sqlx::test]`. `TestDb::create(&admin)` makes `persistant_test_<unique>` and connects to it; `.backend()` is the `PgBackend` (its `.pool()` is the sqlx pool for `sqlx::query!`), `.migrate(&migrations)` applies the schema, `.drop_database()` drops it (`WITH (FORCE)`, so a leaked connection does not block it). A `TestDb` that goes out of scope, a panicking test included, is dropped from a helper thread with its own runtime and a connection of its own, so it works on a current-thread runtime too. Tests that run at once no longer share rows. `tokio` gains the `rt` feature. PostgreSQL only. Additive.

## 0.16.12

- **`rel.advisory_lock`** (ROADMAP row 28, Humboldt): `persistant_relational::advisory::{lock, try_lock}` take a named lock for the rest of a transaction (`pg_advisory_xact_lock(hashtext(name))`, so a trigger using `hashtext` of the same name contends with it); released at commit or rollback. PostgreSQL only: every other dialect returns `RelError::Unsupported` (SQLite has no named locks; MySQL's `GET_LOCK` is per connection and would outlive the work). New relational conformance leaf `rel.advisory_lock` (12 leaves): on for PostgreSQL, missing for SQLite, MySQL and MariaDB; known-bad control `NoTransactions`. Additive. The checked-in matrices gain the row.

## 0.16.11

- **`kv.rate_window`** (ROADMAP row 27): `persistant_kv::rate::RateWindow` keeps a sliding-window limit (`sliding_window`) and a token bucket (`token_bucket`) in one key each, updated with `compare_and_swap` (`put_if_absent` for the first write), so of any number of concurrent callers racing for the last slots exactly the limit are allowed; a refused request records nothing; the key's time to live is the window. `Decision::{Allowed{remaining}, Denied{retry_after}}`; `_at` variants take the clock. New conformance leaf `kv.rate_window` (22 leaves), on wherever `compare_and_swap` is on, missing on blob stores; known-bad controls: a CAS that ignores the expected value, a non-atomic CAS, a non-exclusive `put_if_absent`. Additive, no breaking change. The checked-in matrices gain the row.

## 0.16.10

- Test and example: `crates/persistant-sqlx/tests/rbac.rs` writes role-based access control (store a role, assign it to a user once, list a role's users and a user's roles, delete a role with its assignments in a transaction) on `RelationalBackend` and runs it on SQLite, PostgreSQL and MySQL/MariaDB. PersistAnt has no role API; this is the worked example (ROADMAP row 26). No library change.

## 0.16.9

- `deny.toml` ignores RUSTSEC-2026-0459 (libsqlite3-sys via sqlx-sqlite) until 2026-12-09 or the sqlx release that fixes it (PM 2026-11-09).
- Docs: ROADMAP rows 26 to 32 schedule the gaps auth-framework, Humboldt and Synapse raised after CireSnave's 2026-11-09 ruling (RBAC example, `kv.rate_window`, `rel.advisory_lock`, fresh-DB harness, Postgres throughput, `Vec<String>`, Redis backend). Order set by the PM.

## 0.16.8

- Docs only: ROADMAP rows 24 and 25 record what 0.16.6 and 0.16.7 left untested, as scheduled work (PM 2026-11-01): whether the registry's open errors show a connection password, and `storage.no_plaintext_at_rest` for SQLite files (database, journal, WAL). Nothing built or run.

## 0.16.7

- **A failed connect does not show the password** (PM [TASK] 2026-11-01; `docs/DESIGN-SECRET-HANDLE.md` 5.3). `crates/persistant-sqlx/tests/connect_error_leak.rs` gives `PgBackend` and `MysqlBackend` (`connect`, `connect_secret`, `connect_with`) a connection string with a canary password and a port nothing listens on, text that is not a connection string, and, where the CI servers exist, a real server with the wrong password; it asserts the canary is in no `Display`, `Debug`, `{:#?}` or `source()` of the error. **Result: no leak found, so no fix.** Mutation-checked: an error that includes the connect options, and one that includes the invalid string, each fail the test. Not covered: SQLite (no credential), the registry's own open errors, and what a server's own error text says.
- Docs: `docs/REGISTRY-FOR-STORE-USERS.md` says how to keep a server URL out of config and logs (`Endpoint::url_env`, and `with-secret` as the way to launch the program); ROADMAP row 9 records the PM's rulings (A confirmed; C and D scheduled for a consumer's request; B rejected; zeroize not now) and row 23 records deprecating `Endpoint::Url` with the next Breaking release.

## 0.16.6

- **`storage.no_plaintext_at_rest` has a test for the `fs` driver** (PM [TASK] 2026-11-01, ROADMAP "Portfolio adoption" row 5): `persistant_opendal::certify_no_plaintext_at_rest` writes a canary through `write`, `create_exclusive`, `append` and, with a scratch directory, `replace_atomic` and `write_stream`, then searches the data and scratch directories for the raw bytes (`find_canary`). The driver stores what it is given, so the canary is found and the row is **off, `missing`**, with the files that hold it in the note; the leaf can turn on only for a layer that really encrypts. The scanner is checked on a plaintext file (found) and a masked one (not found); `tests/plaintext_at_rest.rs` was mutation-checked (never matches, always matches: 2 tests fail each). **Not covered:** SQLite journal and WAL files, a canary the layer splits or encodes, page files and swap. New rows in `matrix/opendal.tsv`.

## 0.16.5

- Docs only: `docs/DESIGN-KV-IN-RELATIONAL-TX.md`, the design note for ROADMAP "Open items" row 6 (`kv.in_relational_transaction`): what exists, three API options (recommend B, starting from A), the semantics to decide (same instance, batch lock, retry, isolation, TTL clock), the leaf and its known-bad defects, what was not verified. No code; nothing built or run.

## 0.16.4

- **Fix: `Endpoint::Url` no longer prints its credentials in `Debug`** (PM ruling 2026-11-01: a bug). The derived `Debug` showed the whole URL, and a URL can carry `user:password@host` or a token in its query. `Debug` now replaces the userinfo (everything before the last `@`), every query value and the fragment with `<redacted>`, keeps scheme, host, port, path and query names, and hides text that is not `scheme://...` whole. `tests/endpoint_redaction.rs` fails on the derived `Debug` and was mutation-checked (query values kept, userinfo kept: both fail). **Not covered:** the URL is still plain text in memory and `Clone`s; error text from a failed connect was not checked for the password; `Endpoint` has no `Display`. Prefer `Endpoint::Secret` / `Endpoint::url_env`.

## 0.16.3

- Docs only: `docs/DESIGN-SECRET-HANDLE.md`, the design note for ROADMAP "Open items" row 9 (secret handle): `ConnectionSecret::Env` is already the `with-secret` path for a launched program; options A-D for a library-level reference; `Endpoint::Url` prints its URL. No code; nothing built or run.

## 0.16.2

- **`persistant_blob::stream::copy_in_with_progress`** (PM [TASK] 2026-10-31, the bytes half of the transfer progress callback; the pairs half is `persistant_kv::copy`, 0.16.1): as `copy_in`, calling a `FnMut(u64)` with the bytes written so far, once with 0 and then after every piece the sink took. Synchronous, cannot cancel, no total (the caller knows its source's length). `copy_in` is now this with a no-op callback; its behaviour is unchanged.

## 0.16.1

- **`persistant_kv::copy`** (PM [TASK] 2026-10-31, for configurant ROADMAP row 7): `copy_all` copies every pair of one `KvBackend` into another and reads the target back; `copy_all_with_progress` also calls a callback with a `Progress { phase, done, total }` at the start of each phase and after every source pair, in pairs. `total` is known with `CopyOptions::count_first`. The source is only read; a non-empty target is refused unless `allow_existing` (then no key of the target is overwritten); a ttl travels with its pair; a target that loses writes is `CopyError::Mismatch`. Errors carry the backend's `KvError` untouched (the caller scrubs secrets). The callback is synchronous and cannot cancel. A bytes callback on `blob::stream::copy_in` follows.

## 0.16.0

- **`blob.max_value_size` (ROADMAP "Open items" row 2):** `BlobBackend::max_value_size() -> Option<u64>` (default `None`: no ceiling advertised) and `conformance::Leaf::MaxValueSize` (**breaking** for code that matches `Leaf` exhaustively; `Leaf::ALL` is 14). A backend that advertises `n` must take a value of exactly `n` bytes whole and refuse `n + 1` by write, append, create and replace, leaving the earlier value (or no value) as it was. `MemoryBlob::with_ceiling(n)` is the capped store that tests it, with two known-bad defects (`CeilingIgnored`, `RefusalKeepsPrefix`); `Instrumented`, `Traced` and the registry's `AnyBlob` forward the ceiling. `memory` and `fs` advertise none, so their `blob.max_value_size` rows are off as `missing` ("no value ceiling is advertised").

## 0.15.0

- **`blob.file_mode` (ROADMAP "Open items" row 3):** `OpendalBlob::owner_only()` makes every file the `fs` driver creates owner-only: `0600` on Unix whatever the umask (a directory it creates is `0700`), a protected one-entry ACL for the current user on Windows. The file is created owner-only before any content is written. Writes and replaces under `atomic_write_dir` are staged by hand, an exclusive create links an owner-only scratch file, and an in-place write or append finds a file created owner-only first. A file that already exists keeps its mode. The matrix row is recorded under the config fact `file_mode=owner_only`, so a program that does not ask for it is not told it has it.
- **`persistant_core::owner_only`** (new): `create_new`, `create_dir_all`, and on Windows `restrict_to_current_user`, moved from `persistant-sqlx` (one copy, no new crate); `persistant-core` gains `windows-sys` on Windows only.
- New: `persistant_opendal::certify_file_mode` and the `blob.file_mode` rows in `matrix/opendal.tsv`.

## 0.14.3

- Docs only: ROADMAP row 4 marks work order 5 built. No code changes.

## 0.14.2

- Docs only: ROADMAP row 4 records work order 4 (0.14.1), the `capant::resolve` lookup (0.13.8) and the 0.14.0 gate change. No code changes.

## 0.14.1

- The registry blob handle serves the ranged and streamed operations on the blocking side too (WO4 of the blob-streams design). The async `AnyBlob` has forwarded `read_range`, `read_range_if`, `write_stream` and `write_stream_atomic` through the reserved-key check since 0.12.8; the blocking `BlobHandle` now has `read_range`, `read_range_if`, `write_stream` and `write_stream_atomic`, the last two returning a `BlobWriter` (`write`, `finish`, `abort`) whose calls run on the handle's own worker. A reserved key (`kv`, `kvx`, `kv/..`, `kvx/..`) is refused with the same message as on every other operation; lookalike names (`kvx2`) are ordinary keys. Additive; nothing existing changes.
- `examples/registry_blob_stream.rs` and a paragraph in `docs/REGISTRY-FOR-STORE-USERS.md`.

## 0.14.0

- **Breaking (behaviour): `Matrix::lookup` and `Matrix::enabled` no longer call a `yes` row on unless it earns it.** PM ruling 2026-10-31: *a probe-less `yes` row must answer Unverified, not On; claims must be earned.* The gate now answers exactly as selection through `capant::evaluate` already did (since 0.12.0): a matching `yes` row is `Lookup::On` only when `capant::resolve` calls it `Yes`. A `yes` row with no probe id (`probe=` in the file, the `test` metadata key on a `Row`), or whose evidence is from another environment or past its age, is now `Lookup::NoRow` (so `enabled` is `false`); before, it was `On`. Nothing else changes: `no` rows still win, and every row of the five checked-in matrices answers as before (each carries a probe id).
  - **Who sees it:** a caller that reads a hand-written or hand-edited matrix through `Matrix::parse`/`from_rows` and asks `lookup`/`enabled`, with `yes` rows lacking a probe id. The fix is to give each `yes` row the probe that earned it. Rows written by `conformance::certify` and the checked-in files already have one. Consumers checked at their `origin/main` (2026-10-31): configurant, synapse, agentlife, auth-framework, commy and lightbulb (the repos whose lock files name `persistant`) call neither `lookup` nor `enabled` nor `Matrix::parse`; selection is unchanged for everyone.
  - `tests/reexports.rs` now reads the checked-in `matrix/opendal.tsv` in place of a hand-written probe-less matrix; `tests/capant_view.rs` keeps the old scan as an independent oracle and asserts the one intended difference.

## 0.13.8

- `Matrix::lookup` is answered by `capant::resolve` over the matrix's capant view (built once per matrix), not by its own scan (capant ADOPTION R6, option B / step P-a). Types, `Lookup`, every public signature and every answer are unchanged: a `yes` row that `capant` distrusts (no probe id, other environment, past its age) is still `On` for the gate, as before, while selection through `capant::evaluate` stays stricter. `tests/capant_view.rs` now compares `lookup` and `resolve` against the old scan kept as an independent oracle, over every row of the five checked-in matrices.

## 0.13.7

- Blob streams, work order 3 follow-up 3e: `docs/DESIGN-KINDS.md` gains the ids `blob.read_range`, `blob.read_range.consistent`, `blob.write_stream` and `blob.write_stream.atomic` in its capability table, with what each is, who needs it, who gives it and what is refused. Docs only.

## 0.13.6

- Blob streams, work order 3 follow-up 3c: the old-value variant of crash test 4a (`crates/persistant-opendal/tests/stream_staging.rs`). A writer killed mid-stream into an existing key leaves its whole old value, and opening the store removes the staging. Test only.

## 0.13.5

- Blob streams, work order 3 follow-up 3d: bounded-memory test 6 (`crates/persistant-opendal/tests/bounded_memory.rs`). 256 MiB through `copy_in` with an 8 MiB chunk into an `fs` sink peaks under 24 MiB by the test's own counting allocator; the known-bad control that buffers the whole value must exceed the same limit. Test only.

## 0.13.4

- Blob streams, work order 3 follow-up 3b: crash test 4b (`crates/persistant-opendal/tests/crash_finish.rs`). A writer killed during `finish` of `write_stream_atomic` leaves the whole old value and a usable key; a known-bad in-place writer killed the same way leaves a partial value. Adds the test-only `failpoint` feature to `persistant-opendal` (a pause inside `finish`; off by default, enabled only by the crate's own dev-dependency).

## 0.13.3

- Dependencies to their latest: `sha2` 0.10.9 -> 0.11.1 (`persistant-macros`, `persistant-migrate`, `persistant-sqlx`; breaking upstream, our call sites only use `digest()` and need no change; SHA-256/SHA-384 outputs are unchanged and the existing checksum tests pin them). Lock-only: `ctutils` 0.4.7, `js-sys` 0.3.107, `log` 0.4.35, `utf8_iter` 1.1.0 (adds `utf_types` 1.0.0), `wasm-bindgen` and its macro/macro-support/shared crates 0.2.130, Held back, not by our manifests: `crypto-common` 0.1.6 (0.1.7 would downgrade `generic-array` 0.14.9 to 0.14.7, `cargo update -p crypto-common --precise 0.1.7`); `sha2` 0.10.9 remains in the lock only as `sqlx-core` 0.9.0's own dependency (sqlx 0.9.0 is the latest).

## 0.13.2

- Blob streams, work order 3 step 1: staging of streamed writes across processes (`docs/DESIGN-BLOB-STREAMS.md` 3.8). On `fs` with `atomic_write_dir`, `write_stream` and `write_stream_atomic` no longer go through OpenDAL's writer, whose scratch file OpenDAL names and owns (so nothing could tell a dead writer's file from a live one, and nothing ever cleaned them). The sink stages by hand: `<pid>-<seq>-<time>.part` in the scratch directory, held under an exclusive advisory lock (`File::try_lock`) while it lives, synced and renamed onto the key by `finish`; `abort` and drop remove it, with no runtime needed. A store removes `.part` files whose lock it can take when it is opened and before it starts a stream, so a killed writer's staging is cleaned and a live writer's (here or in another process) is left alone. The `memory` service keeps OpenDAL's writer. Tests: `crates/persistant-opendal/tests/stream_staging.rs` (killed writer cleaned at open, red before the sink was rewritten; live writer in a second process finishes with the whole value; a Unix-only known-bad control, a cleanup that removes every staging file, breaks it).
- Windows detail found by CI and fixed here: `LockFileEx` is mandatory, not advisory, so a file renamed onto the key with its lock still held refused every reader (os error 33). `finish` releases the lock and closes the handle before the rename; the price is a window in which another process's cleanup could remove the staging file, which makes `finish` return an error with the old value untouched. `finish` also retries a rename that fails with a sharing violation for about half a second.
- The conformance test summary now prints why a leaf is off, so a failure seen on one runner can be read from its log.
- Not in this change (named rows in `ROADMAP.md` 4): crash test 4b (kill during `finish`, with the in-place control), the old-value variant of 4a, the bounded-memory test, and the `docs/DESIGN-KINDS.md` section 3 ids.

## 0.13.1

- Fix a Windows CI flake: `persistant-opendal` and `persistant-sqlx` each had examples named `matrix` and `speed`, which share `target/<profile>/examples/<name>.exe`; cargo warned of an output filename collision and a parallel build then failed at random with `LNK1104: cannot open file ...\examples\matrix.exe`. The four examples are now `opendal_matrix`, `opendal_speed`, `sqlx_matrix`, `sqlx_speed`; the CI steps, the example doc comments and recorded rerun commands, and `matrix/README.md` follow. New `tests/example_names.rs` fails if two workspace members declare an example of the same name (its positive control feeds it the old names). Recorded history in `bench/*.tsv` and older CHANGELOG entries keeps the old command text. Anyone running these by hand: `--example opendal_matrix` etc.


## 0.13.0

- **Breaking:** `capant` 0.0.16 -> 0.1.0 (root dev-dependency and `persistant-core`). `Matrix::to_capant()` and `capant_provider(..)` are public and return capant types, so the change reaches this crate's API; capant 0.1.0 also makes its result types, `Role` and `Outcome` `#[non_exhaustive]`. **Migration:** depend on `capant = "0.1"` in your own crate (two capant versions in one build give two incompatible sets of types), and give any `match` on those enums a wildcard arm. No source change was needed in this repository.

## 0.12.9

- Dependency: `capant` 0.0.7 -> 0.0.16 (root dev-dependency and `persistant-core`). The 0.0.8 to 0.0.16 changelog entries are docs, examples and a CI-check example only; no API change, no source change here.

## 0.12.8

### Added
- Ranged and streamed blob I/O, work order 2 of `docs/DESIGN-BLOB-STREAMS.md`: `OpendalBlob` implements `read_range`, `write_stream` and `write_stream_atomic`. A range is clamped to the stored length by the driver (a range past the end returns what exists). A streamed write goes through OpenDAL's writer and is invisible until `finish` where the service stages it (the memory service, and `fs` with `atomic_write_dir`, which writes a scratch file and renames on close; `abort` removes it, and dropping an unfinished sink aborts it on the current runtime). **`fs` without `atomic_write_dir` refuses both streamed writes with `Unsupported`**, because OpenDAL writes the target in place there (visible before `finish`, no abort), as `replace_atomic` is refused. No version token from either service: `blob.read_range.consistent` stays off as missing (a coarse mtime cannot see a quick same-length replacement; an inode is not portable), so a caller reading in ranges there relies on `ChunkReader`'s length check or its own lock. Matrix rows for `opendal-memory` and `opendal-fs` are regenerated by CI.
- The registry's `AnyBlob` forwards `read_range`, `read_range_if`, `write_stream` and `write_stream_atomic`, each through the reserved-key check first (`kv`, `kvx`, `kv/…` are refused with the key-value-store message, not `Unsupported`); the contract test through the handle equals the driver's, and the reserved-key test covers the new operations. The blocking mirror, guide and example remain work order 4.

### Changed
- `SECURITY.md` "Supported versions" is now the portfolio's text: the latest release line receives security fixes; an older line gets a backport when it is small, and when it is not the advisory says that line is not fixed and recommends upgrading; no support period is promised (CireSnave 2026-10-29, PM [TASK]; bundled here because docs are not exempt from version bumps).

## 0.12.7

### Added
- Ranged and streamed blob I/O, work order 1 of `docs/DESIGN-BLOB-STREAMS.md` (ROADMAP "Portfolio adoption" row 4; additive, every new `BlobBackend` method defaults to `Unsupported`): `read_range`, `read_range_if` (with `Entry::tag`, the backend's version token, set by `stat` on `MemoryBlob`), `write_stream` and `write_stream_atomic` returning a boxed `BlobSink` (`write`, `finish`, `abort`; nothing is visible before `finish`, and abort or drop leaves the old value and no listed staging); `BlobError::Changed`. Four new capability ids and conformance leaves: `blob.read_range`, `blob.read_range.consistent`, `blob.write_stream`, `blob.write_stream.atomic`, each with known-bad `MemoryBlob` defects (`RangeIgnoresOffset`, `RangeShort`, `RangeIfIgnoresTag`, `TagIgnoresContent`, `StreamWritesThrough`, `StreamDropsTail`, `AbortLeavesStaging`, `StreamAtomicTears`) that must turn their leaf off. Helpers `persistant_blob::stream::{ChunkReader, copy_in}` (one chunk of memory; a replacement between chunks is `Changed`, with a tag; without one only a length change is seen). `Traced` and `Instrumented` forward the new operations (a span per sink open, write, finish and abort).
- Only `memory` implements them in this release: `opendal-memory` and `opendal-fs` get `off(missing)` rows for the four new ids until work order 2, and the matrices carry those rows. Not yet in the registry (`AnyBlob` still answers `Unsupported`; work order 4).

## 0.12.6

### Fixed
- `persistant-migrate`: `--help`/`-h` print the usage on stdout and `--version`/`-V` print `persistant-migrate <version>`, both exit 0, wherever they appear and before any other parsing (they were a usage error, exit 2); an unknown subcommand is refused (exit 2) before a URL is read or a connection tried. CodeRipper OPS-011 `cli-basics` (PM [TASK] 2026-10-29). Test `tests/cli_basics.rs` runs the real binary, with a URL-that-cannot-connect control for the ordering.

## 0.12.5

### Added
- `registry::explain(needs, id) -> Option<Vec<String>>` and `persistant_core::provider::explain`: `capant`'s own account of one provider against a need, one line per need exactly as `Evaluation::explain` renders it (`kv.ttl: yes (probe ..., ...)`, `kv.ttl: unverified ...`), whether or not the provider qualified; `None` for an id not offered. For callers that show a reason per backend (ConfigurAnt joins the lines with `"; "` into `Choice.reason`); `Unmet` and the listing text are unchanged. Additive. Tests: one line per need, an uncertified id is `unverified` not `yes`, an unknown id is `None`.

## 0.12.4

### Added
- `docs/DESIGN-BLOB-STREAMS.md`: design note (no code) for ranged and streamed blob I/O (ROADMAP "Portfolio adoption" row 4, blocks mlmf): three capabilities (`blob.read_range`, `blob.write_stream`, `blob.write_stream.atomic`), `BlobSink`, backends and tests with known-bad controls, five work orders, questions for the mlmf lane, three decisions asked of the PM. Docs only.

## 0.12.3

### Changed
- Docs only.

## 0.12.2

### Changed
- `README` opens with a 10-line hello-world (`cargo add`, then the registry opening `memory` and putting and getting one key) before the `Store` and `Record` example (ROADMAP row 22, portfolio rule 6.24 "Easy gets users"). The block is `examples/hello.rs`; CI builds and runs that file and `tests/readme_hello.rs` fails if the README block and the file differ.

## 0.12.1

### Fixed
- `sqlite-full` now has relational matrix rows: `matrix_sqlite` certifies the relational kind (17 rows) and the migration ledger on the durable profile (`open_durable`: WAL, `synchronous=FULL`) as well as the plain one, under the backend name `sqlite-full`. The registry therefore lists `sqlite-full` for `rel.*` needs (its `Machine` class is already declared) where it was listed for key-value only; this was the known gap recorded in 0.11.13 and `docs/DESIGN-REGISTRY-KINDS.md` 5.1. The test that pinned the gap now pins the fix. `matrix/sqlx-sqlite.tsv` regenerated by CI.

## 0.12.0

### Changed (breaking)
- CapAnt step 2, PR-b: `persistant_core::provider::{providers, sorted, select}` and so the registry's listing and `open_named` gates are decided by `capant::evaluate` over `Matrix::to_capant()` (capant 0.0.7), where they were decided by this crate's own lookup. Same answer for every checked-in row; what changes:
  - **A `yes` row needs its probe id.** A row with no `probe` (or `test`) metadata is *unverified* (`no evidence`), not on, so a hand-written matrix without probe ids no longer qualifies a provider. Every checked-in matrix and every `certify` output carries one.
  - **Unmet wording**: `kv.ttl no-row` is now `kv.ttl unverified(no row)` (capant DESIGN Q3); `ProviderUnmet` gains a public field `unverified: Vec<(CapabilityId, String)>`, the reason for each id that is `Lookup::NoRow` (`no row`, `no evidence`, ...), so code that builds or exhaustively destructures `ProviderUnmet` must add it.
  - **Durability is a capability** (`durability.process`, `durability.machine`): a provider that declares a class has a row for it and every lower class, its declared basis the evidence; a need for more than `Volatile` requires the id. The shortfall (`DurabilityShortfall`) is reported as before.
  - Two providers sharing a name no longer matter to selection (each is given to capant under its table position). `providers()` still returns table order; `sorted` orders by the preferred ids, then measured speed, then name, now through `Evaluation::reorder_satisfiers`.
- The recorded matrices (`matrix/*.tsv`) are regenerated at 0.12 (their rows carry the crate version's first two numbers, so evidence is earned per version); the registry refuses a provider whose rows are for another version.
- **Consumers** (read from each repository's `origin/main` on 2026-10-29): none of auth-framework (optional `persistant-storage` feature, depends on `persistant-kv` and `persistant-sqlx` only), lightbulb, commy or agentlife parses a matrix or builds `ProviderNeeds`, so none carries a hand-written matrix; a bump of their `persistant` requirement from 0.9/0.11 is a normal minor move. configurant (`src/persistant.rs`, the GUI and TUI transfer tests) and synapse (`synapse-mailbox-persistant/src/needs.rs`) build `ProviderNeeds` and call `registry::providers`: they get the new unmet wording (`unverified(no row)` for `no-row`), and must add `unverified` to any `ProviderUnmet` they construct or destructure exhaustively. Anyone with their own `Matrix::parse` of a hand-written file must add a `probe=<id>` metadata key to each `yes` row.
- Tests: a yes row without its probe is rejected where the same row with one qualifies; durability rests on the declared class (Process rejected for Machine, undeclared unknown, Volatile asks for nothing); the registry's unmet text says `unverified(no row)`.

## 0.11.17

### Added
- Registry, work order 4 of `docs/DESIGN-REGISTRY-KINDS.md` (audit row 11, now complete): the blocking mirror. `blocking::registry::KvHandle::blob()` returns a `BlobHandle` (all nine `BlobBackend` operations, blocking) and `rel()` a `RelHandle` (`execute`, `query`, `dialect`, `call_bound`, and `transaction(isolation, statements)`, which runs the statements in one transaction and rolls back if one fails); both borrow the `KvHandle`, so one worker serves every kind. A transaction held open across blocking calls is not offered (the async handle has `begin`).
- `examples/registry_blob.rs` (listing, `append`, `replace_atomic`, `stat`, `list`, a reserved key refused), run by CI. `docs/REGISTRY-FOR-STORE-USERS.md`: `Stat`, append, `replace_atomic` and listing now map to `blob()`, `rel()` is described, and the reserved-key limit is stated.

## 0.11.16

### Added
- `easyants-card.toml` (the EasyAnts hub card, read from this repository on every hub build) and `examples/hello.rs`, the 10-line program it shows (comments in it say what `Volatile` and the two `None`s mean): open `memory` through the registry, put and get one key. CI runs the example (`cargo run --example hello`), and `tests/easyants_card.rs` checks the card against the hub rules (sentence length, the example exists, at most 10 lines shown, the range is the whole program). The `coderipper` portfolio workflow pin moves to 0.9.24 (`ee9c395`).

## 0.11.15

### Added
- Registry, work order 3 of `docs/DESIGN-REGISTRY-KINDS.md` (audit row 11): `Handle::rel() -> Option<&AnyRel>`, `Some` exactly when the needs named a `rel.*` id. `AnyRel` is the enum of the built drivers (`sqlite`, `postgres`, `mysql`/`mariadb`, each plain and through `Bounded` when a call bound is given) and implements `RelationalBackend`; `AnyTx` implements `RelationalTx`. The second gate adds the relational surface from what was opened (backend, version, `dialect`). Tests: the relational contract through `AnyRel` equals the driver's on `sqlite`; statements, a rolled-back and a committed transaction, the call bound carried through; the same on each server in reach (CI containers).
- `OpenError::KindNotServed` is no longer returned (every kind a provider is listed for now opens); the variant stays so a `match` written against 0.11.13 or 0.11.14 compiles.
- Known gap, unchanged: `sqlite-full` has no relational matrix rows, so a `rel.*` need is not met by it.

## 0.11.14

### Added
- Registry, work order 2 of `docs/DESIGN-REGISTRY-KINDS.md` (audit row 11): `Handle::blob() -> Option<&AnyBlob>`, `Some` exactly when the needs named a `blob.*` id. `AnyBlob` wraps the OpenDAL store of `memory` / `fs` and implements `BlobBackend` (all nine operations and `key_layout`); `fs` opens the same directory the key-value store sits on. A needs list naming `blob.*` ids is no longer refused at open; one naming `rel.*` still is (`KindNotServed`, order 3). The second gate now builds one surface per kind from what was opened.
- Reserved keys: `kv`, `kvx` and anything under `kv/` or `kvx/` are refused by `AnyBlob` with `BlobError::Backend` naming the prefix (the key-value store keeps its files there on `fs`); a listing leaves them out. Applied on `memory` too, so a program does not behave differently by the id in its configuration. PM-approved 2026-10-28.
- Tests: the blob contract (`conformance::certify`) through `AnyBlob` gives the same leaves as the driver on `memory` and `fs`; reserved keys refused on every operation with lookalike names (`kvs/a`, `kvx2`) accepted as a control.

## 0.11.13

### Added
- Registry, work order 1 of `docs/DESIGN-REGISTRY-KINDS.md` (audit row 11): providers are **listed** on `blob.*` and `rel.*` capabilities as well as `kv.*`. Each provider has one matrix surface per kind it serves (`memory` and `fs` the blob store under their key-value store, `sqlite`, `postgres`, `mysql` and `mariadb` their relational database), the first kind a need names is the primary surface, and the durability shown is the weakest of the kinds the need names. A kind a provider does not serve is "no row" and unmet, never a closest match.
- `OpenError::KindNotServed`: a need on `blob.*` or `rel.*` that passes the gate is refused at open, before any I/O, until `Handle::blob()` / `rel()` exist (work orders 2 and 3). Until then the listing promises what open does not deliver for those kinds, and says so.
- Known gap, pinned by a test: `sqlite-full` has no relational matrix rows (only `sqlite` does), so it is not listed for `rel.*` needs.

## 0.11.12

### Added
- `docs/DESIGN-REGISTRY-KINDS.md`: design note (no code) for serving the blob and relational kinds through the registry (audit row 11): providers list one surface per kind, `Handle::blob()` / `rel()`, a shared-namespace rule for `fs` (`kv/`, `kvx/` reserved), the second gate per kind, weakest-class durability, four work orders, and one finding (`sqlite-full` has no relational matrix rows). Three decisions asked of the PM.

## 0.11.11

### Changed
- Dependencies to their latest (portfolio rule): `unisql`, `unisql-core`, `unisql-embed` and `unisql-macro-core` 0.27.0 to 0.27.10 (minimum raised in each crate; includes 0.27.6, which refuses `date_trunc('week'|'quarter', <param>)` on MySQL/MariaDB: PersistAnt uses no `date_trunc`), and the lockfile's `asyncband`, `ctutils`, `rustix`, `xattr`. No API change here.

## 0.11.10

### Added
- `persistant_relational::Faulty` and `FaultyTx` (audit row 7, relational part; completes row 7): the relational twin of `persistant_kv::Faulty`. `fail_nth` fails the Nth `execute`, `query`, `begin`, `tx.execute`, `tx.query`, `tx.commit` or `tx.rollback` (or the Nth call of any) before it runs; `interrupt_nth` runs it and then returns the error, so an interrupted `tx.commit` commits while the caller is told it failed; `mask` answers `Unsupported`. Counts span the backend and its transactions. Tests use a counting fake and read back what actually ran or committed; the unwrapped fake is the control. It is a wrapper, not a fake database.

## 0.11.9

### Changed
- Docs only.

## 0.11.8

### Added
- `persistant_kv::Faulty` (spec-to-roadmap audit row 7, kv part): wraps any `KvBackend` so a consumer can test its store misbehaving. `fail_nth` fails the Nth call (of one operation, or of any) before it runs; `interrupt_nth` runs the call and then returns the error, the ambiguous outcome of a lost reply; `mask` makes an operation answer `Unsupported`; `calls` counts. Rules fire once. Tests use `MemoryKv` and show the effect (or its absence) by reading back; the unwrapped backend is the control for the mask. The relational kind is not built (it needs the statement/commit boundary, `DESIGN-KINDS` section 5).

## 0.11.7

### Added
- `bench/opendal-speed-concurrent-64.tsv`: concurrent timings at value size 64 (`--tasks=1,4,16 --ops=50`), PM quiet window 2026-10-25 21:00-21:20Z (run 21:00:10-21:09:12Z), Windows, 32 threads, binary built from 0.11.6 at 20:52Z. 45 rows measured, 18 excluded (same split as the 256 and 4096 files); no row shows 50% or more CPU at either end of its `host=` reading. Data only, no code change.

## 0.11.6

### Added
- `persistant_relational::Traced` and `TracedTx` (feature `tracing`; facade feature `relational-tracing`): the relational counterpart of the kv and blob wrappers, same `persist.*` names with `persist.kind = "rel"`; spans for `execute`, `query`, `begin` and a transaction's statements, commit and rollback. The outcome is `ok` or the error kind; no SQL text, parameter, row or error text is a field. This completes audit row 8.

## 0.11.5

### Added
- `persistant_blob::Traced` (feature `tracing`; facade feature `blob-tracing`): the blob counterpart of the kv wrapper, same `persist.*` names with `persist.kind = "blob"`, outcome `ok`, `backend` or `unsupported`, no key, value or error text in any field. Relational wrapper not built yet (audit row 8).

## 0.11.4

### Added
- `persistant_core::telemetry`: the one set of `tracing` names (`persist` span; fields `persist.kind`, `persist.backend`, `persist.op`, `persist.capability`, `persist.outcome`) from `docs/DESIGN-KINDS.md` section 5 (spec-to-roadmap audit row 8).
- `persistant_kv::Traced` (feature `tracing`; facade feature `kv-tracing`): wraps any `KvBackend` and emits one `DEBUG` span per call. No key, value or error text is ever a field (the outcome is `ok` or the error kind). Tests capture the spans with a `tracing-subscriber` layer; a backend whose error quotes the key is the control that the leak check can fail. Blob and relational wrappers are not built yet.

## 0.11.3

### Added
- Docs only.

## 0.11.2

### Added
- Docs only.

## 0.11.1

### Added
- `bench/opendal-speed-concurrent.tsv` (value size 256) and `bench/opendal-speed-concurrent-4096.tsv`: first concurrent timings (`--tasks=1,4,16 --ops=50`), PM quiet window 2026-10-25 13:09-13:35Z, Windows, 32 threads, run with the 0.11.0 binary. Rows whose `host=` shows 50% or more CPU at either end are not evidence (one in the 256 file, six in the 4096 file, including some 16-task rows whose end load may be their own). Value size 64 not yet run.

## 0.11.0

### Added
- `speed::run_concurrent(target: Arc<K>, .., ops_per_task, tasks, value_bytes, probe)`: the key-value workloads with N tasks at once (each its own keys, started together after setup). Its own workload in the data file (`speed.kv.put.c8`, with a size `speed.kv.put.v4096.c8`); `ops_per_sec` is total operations over wall-clock time. One task is `run_sized`. `Workload::id_with`.
- `bench::host_snapshot()` (`cpu_load_pct`/`load1` and `ram_available_mb`), recorded at the start and end of every concurrent workload in the row's environment (`host=`), so a figure taken on a busy machine says so.
- Example `speed_concurrent` (persistant-opendal). No data file is committed: the timing runs wait for a quiet machine (PM window).

### Changed
- **Breaking:** `bench::Environment` gains `host: Option<String>`; struct literals must add `host: None`. `Environment::detect` is unchanged. Data files without `host=` still parse.
- `persistant-kv` depends on `tokio` (`rt`, `sync`) for the concurrent harness.

## 0.10.5

### Added
- `speed::compare_across(table, &[workload ids])` (`Profile`, `Position`): each backend's place in several workloads side by side, per environment, plus the backends another one beats on every workload (the Pareto front is whoever nobody beats). No combined score: how to weigh workloads is the consumer's call. `speed_report --across=ID,ID` prints it.

## 0.10.4

Published to crates.io (tag `v0.10.4`). 0.10.0 to 0.10.3 were never published (the latest before this was 0.9.42), so their changes (0.10.0 operand classes, 0.10.1 and 0.10.2 docs, 0.10.3 value-size axis) first reach crates.io here.

### Added
- `sql!(.., params = (i64, String), "..")`: the Rust type of each `$n`, checked against the plain column it meets in `WHERE col = $n`, `INSERT INTO t (cols) VALUES ($1, ..)` and `UPDATE t SET col = $n`. Text against a number or boolean (and the reverse) is a compile error naming `$n`, the type and the column; a boolean against a number only for a PostgreSQL source. Unknown types (`Uuid`, dates, JSON, aliases), expressions and joins pass; nullability is not checked; the count must equal the statement's parameters. Opt-in: a call without `params` is unchanged. `docs/COMPILE-TIME-SQL.md` 7b.

### Changed
- UniSQL 0.26.0 -> 0.27.0 (`CheckContext.param_types`). `persistant-relational` re-exports UniSQL types in its public API (`catalog::{Snapshot, SnapshotError, Column, ColumnClass, Schema}` with the `catalog` feature, and `embed` = `unisql_embed`), so a consumer that also depends on `unisql` should move to 0.27.0 together with this release.

## 0.10.3

### Added
- `persistant_kv::speed::run_sized` and `Workload::id_at`: time the key-value workloads at any value size. The default 256 bytes keeps its ids; another size is its own workload (`speed.kv.put.v4096`), so `compare` never ranks different sizes together. `choose::need_sized` ranks by a sized workload. The code half of the ROADMAP "value sizes other than 256 bytes" gap; no data file is regenerated yet (needs a quiet machine).

## 0.10.2

### Changed
- Docs: design for argument types in `sql!` (`docs/COMPILE-TIME-SQL.md` section 7b): opt-in `params = (i64, String)`, class-only check, agreed with the UniSQL lane; the build waits for UniSQL 0.27.0 (`CheckContext.param_types`).

## 0.10.1

### Changed
- Docs: stale text corrected (PM audit row 21). `README.md` no longer says nothing of the wider layer is implemented or that relational support is not built; `docs/DESIGN-KINDS.md` section 11 is marked as a 0.4.24 snapshot with corrections, and 11.3 lists only what is still not built; `ROADMAP.md` dates its two old version snapshots.

## 0.10.0

### Breaking
- `sql!` calls that compare a plain column with an operand PostgreSQL has no operator for (text against a number or boolean, a number against a boolean) no longer build; see below.

### Added
- **`sql!` checks comparison operand classes** (ROADMAP compile-time SQL row 6, PM [TASK] 2026-10-24): in the `WHERE` of a `SELECT`, `UPDATE` or `DELETE` over one table, a plain column compared with a literal or another column of the same table is a compile error when PostgreSQL has no operator for the two classes (text against a number, a number against a boolean). Only for `source = postgres` (SQLite and MySQL convert silently); a string literal against a numeric column is never reported (PostgreSQL converts it); joins, subqueries, CTEs, expressions and unknown columns pass. Tests `comparison_operand_classes_*` give each fault with a passing twin and the cases that must not be reported.

## 0.9.48

### Changed
- Dependencies: UniSQL 0.25.8 -> 0.26.0 (`unisql`, `unisql-core`, `unisql-embed`, `unisql-macro-core`; CireSnave: all dependencies on their latest). UniSQL 0.25.8 rejects a literal `NULL` for a `NOT NULL` column with no default, and 0.26.0 (Breaking) needs `source_collation_not_bytewise` for `LIKE`/`ILIKE` on a non-bytewise collation; both can add compile errors to a consumer's `sql!` calls. No call site in this repo changed.

## 0.9.47

### Changed
- Docs: spec-to-roadmap audit (PM [TASK] 2026-10-24): `ROADMAP.md` gains a section with 21 rows for work that a design doc or the README names and the roadmap did not (15 files read, one needs a CireSnave call). Nothing started.

## 0.9.46

### Changed
- Docs: the compile-time SQL interface with UniSQL is frozen (`docs/COMPILE-TIME-SQL.md` section 7; PM [TASK] 2026-10-24, ROADMAP row 1): `Snapshot` serde and format, `Column` detail fields, `Sql`, schema lookup and `Checker::check` are stable within a UniSQL `0.n` line, with a `[NOTICE]` before a breaking change. Records the checks UniSQL 0.25.8 and 0.26.0 added, which can add compile errors to existing `sql!` calls when the dependency is raised.

## 0.9.45

### Changed
- CI: the portfolio workflow is pinned to coderipper 0.9.14 (d14a22b), which installs coderipper 0.9.14 (the old pin installed 0.9.6).

## 0.9.44

### Added
- **`Matrix::to_capant()` and `capant_provider(..)`: the rows as a `capant` matrix** (PM [TASK] 2026-10-24, capant step 2, PR-a; no behaviour change, no call site uses them). `to_capant` turns every row into a `capability` row for `capant` (the lookup ignores `subject_kind` too), a `yes` row's probe id becoming its evidence and `Reason::Untested` becoming `No(Other("untested"))` so that "a `no` row wins" stays exact; `capant_provider(id, backend, version, actual)` is the one place `Matrix::lookup` is asked about, as a `capant` provider.
  - Test `tests/capant_view.rs`: for every row of the five checked-in matrices against every configuration they name (more than a thousand questions), `capant::resolve` gives the verdict the gate gives (`Yes` / `No(reason)` / `Unverified(no row)`), and `capant::evaluate` says a provider satisfies a need exactly when the gate turns every capability in it on (each capability alone and each backend's whole set). A control flips a verdict in the view (yes to no, no to yes) and the same comparison reports it.
  - **One intended difference, tested:** a `yes` row with no probe id is `Unverified(no evidence)` to `capant` and on to the gate. No checked-in row lacks one. Step 2's later PRs decide whether the gate adopts `capant`'s stricter reading.
  - `capant` is a dev-dependency of the root crate for the test (it was already a dependency of `persistant-core`).

## 0.9.43

### Added
- **SQLite databases are owner-only on Windows too** (PM [TASK] 2026-10-24, ROADMAP "File permissions"). `SqliteBackend::open` and `open_durable` create a new database file with a protected ACL holding one entry, full control for the user the process runs as, instead of the directory's inherited ACL (usually readable by other local users). It is set through the Win32 security API in one small Windows-only module of `persistant-sqlx` (`src/owner_only.rs`, dependency `windows-sys`, only on Windows); nothing changes on other platforms. If the file cannot be restricted the open fails and the new file is removed.
  - `open_durable` also creates the `-wal` and `-shm` files restricted, because SQLite does not copy a Windows ACL to them as it copies a Unix mode. The rollback `-journal` of `open` is created by SQLite on every transaction and still inherits the directory's ACL; restrict the directory, or use `open_durable`.
  - A database file that already exists keeps its ACL, as on Unix. Files written by the `fs` blob driver are not restricted on either OS.
  - Test: `crates/persistant-sqlx/tests/sqlite_file_acl.rs` reads the ACL back with `icacls`, with a control (an ordinary file is not owner-only by the same reading).

## 0.9.42

### Changed
- **The registry's `fs` keeps every key apart on any filesystem** (PM [TASK] 2026-10-24, ROADMAP consumer row 9). A key was a file path (`kv/<key>`), so on a case-insensitive filesystem (NTFS, APFS by default) `Key` and `key` were one file, a key such as `a` could not sit beside `a/b`, and a reserved name (`CON`) or `..` was a path. `BlobBackend` has a new provided method `key_layout()` (`KeyLayout::Raw` by default); `OpendalBlob::fs` returns `KeyLayout::HexPath`, and `KvOnBlob` then stores each key's bytes in lower-case hex, in path segments of at most 100 characters, under `kvx/` and ending in a `-` segment. Bytewise order and the prefix relation are kept, so `ordered_scan` and `prefix_list` behave as before; a store with the raw layout (`memory`, any other blob store) is unchanged.
  - **Migration:** a directory written by 0.9.41 or earlier holds `kv/<key>` files. `registry::open_named("fs", ..)` moves them to the new layout when it opens the directory, and `KvOnBlob::migrate_raw_layout()` does it for a program using the adapter itself (an exclusive copy, then a delete; a newer value at the new key is never overwritten; expired records are dropped; repeating it is harmless). A raw `fs` directory read by an older version after this one has moved it will not see its keys.
  - `open_named("fs", ..)` no longer refuses a directory on a case-insensitive filesystem, and `OpenError::CaseInsensitiveFilesystem` is no longer returned (the variant stays so `match` arms compile). The probe that fed it is removed.
  - Tests: `crates/persistant-kv/src/on_blob.rs` (round trip, no collision even ignoring case, no key a directory of another, order and prefixes over awkward keys and the segment boundary, a case-folding store as control, migration), `crates/persistant-opendal/tests/kv_on_fs_keys.rs` and `tests/registry_fs_case.rs` (a real directory; passes on NTFS), and the kv conformance for `fs` no longer expects `kv.get` off on a case-insensitive filesystem.
  - `MemoryBlob::with_hex_layout` exists to test the layout without a filesystem.
- The advisory `portfolio` CI job is pinned to coderipper `30e012b7` (concurrent-run install fix; was `a48fc6cc`).

## 0.9.41

### Added
- **`fs` with `atomic_write_dir` now creates exclusively** (PM [TASK] 2026-10-24, ROADMAP consumer row 8). `OpendalBlob::create_exclusive` under a scratch directory writes the whole value to a new scratch file, fsyncs it, and `hard_link`s it to the key: the link is atomic and fails if the key exists, so of many concurrent creators exactly one wins, and the value is whole the moment the key exists. OpenDAL's own create there is check-then-rename (README 0.4.6, 0.4.7). So `blob.create_exclusive` and, over `KvOnBlob`, `kv.put_if_absent` are on for the registry's `fs` (`atomic_write_dir=set; put_mode=atomic`), which now meets `CreateIfAbsent` together with an atomic `kv.put`.
  - Needs the scratch directory on the root's filesystem and a filesystem with hard links; where the link is refused the answer is `Unsupported` (the leaf is recorded off), never a fallback to check-then-write. A key that is not a plain relative path (`..`, empty) is refused.
  - Tests: `crates/persistant-opendal/tests/fs_create_exclusive.rs` (16 contenders x 30 rounds on a multi-thread runtime, the value checked whole, no scratch file left; a control where check-then-write lets all 16 win), and the two `fs` conformance tests that said `create_exclusive` was missing now say it is on.
  - `matrix/opendal.tsv` is regenerated for this (the `opendal-fs` `atomic_write_dir=set` rows of `blob.create_exclusive` and `kv.put_if_absent`).
  - Unchanged: `Store::create_if_absent` (the old facade) still refuses `atomic_write_dir`.

## 0.9.40

### Changed
- **The matrix file is read and written by `capant` 0.0.7** (PM [TASK], step 1 of the capant move; no behaviour change). `Matrix::parse` and `Matrix::to_tsv` delegate to `capant::parse` / `capant::write` through one adapter (`persistant-core/src/adapter.rs`); `Row`, `Reason`, `Config`, `Lookup`, `CapabilityId` and `Matrix::lookup` are as they were, and nothing selects, opens or ranks differently.
  - **The file spells the probe id `probe=`** where it said `test=`. Rows still carry it as the `test` metadata key (every producer and every `r.metadata.get("test")` is unchanged), and a file with the older `test=` spelling is still read. The five `matrix/*.tsv` are regenerated: each of their 292 rows changes in that one key (and its place among the sorted metadata keys) and nowhere else.
  - **Proof of no change:** `tests/matrix_reader_equivalence.rs` keeps the 0.9.39 reader and checks that it and the new one read all five checked-in files to equal rows, that the gate's `lookup` is equal for every row against every configuration the files name, and that each file is exactly the writer's text.
  - **`ParseError`** gained `DuplicateColumn`, `BadTimestamp` and `Other` (it is `#[non_exhaustive]`). A header naming a column twice is now refused; `capant`'s `UNVERIFIED: ` reasons are still refused as `BadReason`, with the reason as written.
  - The optional `capant` columns (`probed_at`, `tool_version`, `environment`, `inherited_from`) are read into `Row::extra` under their own names, so a rewrite keeps them. The `persistant-core` crate has one dependency now: `capant`.

## 0.9.39

### Changed
- **The `LICENSE-MIT` copyright holder is now "Eric Evans"** (was "CireSnave"), for the repositories under `ciresnave/EvansLaboratories` (CireSnave's ruling on board item 263, relayed by the PM 2026-10-24: "Go with your recommendations"). The year is kept (2026) and no other holder text changed. The licence terms are unchanged (`MIT OR Apache-2.0`).

## 0.9.38

### Fixed
- **The CodeRipper findings of the member crates, resolved** (the pin `a48fc6cc` sweeps each workspace member; PM decision 2026-10-23: resolve, not only record).
  - `lint-suppression` (4): every `allow` now carries a `reason` (`sqlx_bridge.rs` x2, `registry.rs` x2).
  - `unused-return-values` (2): the `persistant-macros` test helpers `ok` and `ok_in` returned the expansion that 10 of 13 callers threw away. The helpers that return it are now `expansion` and `expansion_in` (their six users), and `ok` / `ok_in` assert and return nothing.
  - `reachability` (9): nothing was removed. All nine are documented, tested, public items of published crates that nothing inside their own crate calls, and no portfolio project calls them either (`git grep` of eight repositories at `origin/main`, 2026-10-23); removing a public item is a breaking change, which here means 0.10 and a rewrite of every matrix row's version column. They are declared as public API with a reason and an owner, in `.coderipper.toml` for the root package (`VERSION`) and in a `.coderipper.toml` inside each member (`persistant-core`: `is_under`, `rank`, `SEED`, `seed`; `persistant-kv`: `count_prefix_paged`, `is_eligible`, `precision`; `persistant-sqlx`: `call_bound_from_env`), because CodeRipper reads a member's declarations from the member's own directory (tested with 0.8.19: a root file is ignored for a member). The three member files are excluded from the published packages. A crate-level form is being built by the CodeRipper lane and would replace them.
  - The `/// The crate version` doc comment of `persistant::VERSION` sat above `pub mod registry;`; it is above `VERSION` now.

## 0.9.37

### Added
- **`.coderipper.toml`: two `ci-security` waivers, each with its reason and owner** (PM decision 2026-10-23; CodeRipper lane: by design). The `power-loss` jobs of `machine-durability.yml` and `synapse-power-cut.yml` run on `[self-hosted, Windows, X64]` because they need the physical power-loss rig, which the rule reads, with the GPU as its proxy, as hardware only we have; they cannot run on a hosted runner. Neither workflow has a `pull_request` trigger. A waiver with a reason is the designed mechanism, not a silencing: the findings are still printed as `waived`. Checked locally with `coderipper sweep --profile portfolio --no-config` (0.8.19): both findings change from `Medium` to `waived`, nothing else changes.
- **The portfolio job is re-pinned to coderipper `a48fc6cc`** (was `789b0122`; PM notice 2026-10-23): that commit sweeps workspace members, which the earlier pin probably did not (this repository is a real package with eight member crates). New findings, if any, become ROADMAP rows, one per rule.

## 0.9.36

### Added
- **`Cargo.lock` is committed, and CI builds with `--locked`** (CodeRipper `SUP-001`, PM decision 2026-10-23: the `persistant-migrate` binary is an application, and every other repository of the portfolio commits its lock). `/Cargo.lock` leaves `.gitignore`; every `cargo build|test|clippy|check|run` step of `ci.yml` and the build of `machine-durability.yml` and `synapse-power-cut.yml` (Synapse commits its own lock) takes `--locked`. "Newest versions at all times" is kept by updating the lock (`cargo update`, then the tests), not by leaving it out. **A version bump now also moves the nine workspace packages in `Cargo.lock`** (`cargo update --workspace`, or any unlocked `cargo check`), or `--locked` fails.


### Fixed
- **A race between two tests of `tests/registry_servers.rs`**, found by the first CI run with `--locked`: every round trip used the key `registry-test/<pid>`, so two tests of one binary, against the same PostgreSQL, could delete each other's key between a put and a get. Each call now takes its own key.
## 0.9.35

### Fixed
- **The five checked-in matrix tests no longer read outside their crate** (CodeRipper `SUP-004`, PM decision 2026-10-23). `persistant-opendal/tests/checked_in_matrix.rs` and `persistant-sqlx/tests/checked_in_matrix{,_sqlite,_mysql,_mariadb}.rs` did `include_str!("../../../matrix/*.tsv")`, which a published crate cannot do. They now live in the root crate's `tests/` (`checked_in_matrix_{opendal,postgres,sqlite,mysql,mariadb}.rs`), which already carries `matrix/` in its package (`registry.rs` reads it), so there is still **one** copy of each file. They run under `cargo test -p persistant --all-features`; the two MariaDB and MySQL CI steps no longer name them. No test changed otherwise.

## 0.9.34

### Added
- **The advisory CodeRipper portfolio check in CI** (`portfolio` job of `.github/workflows/ci.yml`; PM [TASK] 2026-10-23, CireSnave: "Roll out advisory-only, non-blocking CodeRipper checks everywhere."). It calls `ciresnave/coderipper`'s reusable `portfolio.yml` at a pinned commit (`789b0122`) with a read-only token and no secrets. It is not a required check and no rule is silenced; its first run's findings (six rules, 15 findings) are recorded as ROADMAP rows, one per failing rule, in the new "CodeRipper baseline" section; none is silenced or scheduled.

## 0.9.33

### Fixed
- **`open_named("fs")` no longer aliases keys that differ only by case** (found while answering a review of the registry guide; measured on Windows/NTFS: `put("Key")`, `put("key")`, `get("Key")` returned the second value). 
  `open_named("fs", ..)` now probes the target directory (a probe file with both cases in its name, looked up with the case flipped, then removed) and on a filesystem that ignores case returns the new `OpenError::CaseInsensitiveFilesystem { id, path }`, whose message names the problem and the ids to choose instead. No key is written (the directory itself may have been created, and is left). The check is on the directory, not the operating system: macOS can have case-sensitive volumes, Linux can have case-insensitive directories. The `fs` listing carries the caveat as a note (`Listing::notes`). Red first on Windows (NTFS): the test failed with `get("Key")` returning the other key's value, and the real lookup is asserted to refuse there. The probe's decision is also tested with stand-ins for both answers, and an unwritable directory is an error, not "case-sensitive". Not done: a key encoding that would make `fs` work on such filesystems (ROADMAP row 9).

## 0.9.32

### Added
- **`persistant::blocking::registry`** (feature `registry`; ROADMAP "Portfolio adoption", the blocking wrapper): the registry for synchronous callers. `providers` is re-exported; `open_named` / `open_named_with` return a `KvHandle` whose methods (`get`, `put`, `delete`, `put_if_absent`, `prefix_list`, `ordered_scan`, `ordered_scan_values`, `compare_and_swap`, `compare_and_delete`, `take`, `count`, `ttl_remaining`, `purge_expired`, `batch`) block instead of returning futures. It uses the worker of `blocking::Store` (one thread, a private single-threaded runtime), so it is safe from plain code, from many threads at once, and from inside another runtime; keep one handle for the life of the program. A backend that cannot give a method returns `Unsupported` as the async handle does, and a need the backend does not meet is `OpenError::Unmet` at open. Tests: a plain thread, `Unsupported` kept honest on `fs`, `Unmet`, 8 threads racing `put_if_absent` (memory) and `take` (SQLite), a call from inside a tokio runtime.

## 0.9.31

### Added
- **`docs/REGISTRY-FOR-STORE-USERS.md` and `examples/registry_instead_of_config.rs`** (ROADMAP "Portfolio adoption" ask 1): how a program that names its backend in code (`Store` + `Config::Fs`: commy, agentlife, lightbulb's disk tier) moves to `registry::providers` / `open_named`, with the mapping from each `Need` to a capability id measured against the matrices. What does not map is stated: `CreateIfAbsent` is off on the registry's `fs` (its scratch-directory configuration makes the exclusive create check-then-rename), `Stat` and `MaxValueSize` have no key-value counterpart, and the registry serves the key-value kind only, so append, locks and a blocking call stay outside it. Found by running the example: asking `fs` for `put_if_absent` lists no provider at all.

## 0.9.30

### Documented
- **Pool options on `PgBackend` are not a gap** (`docs/CONSUMERS.md`, `ROADMAP.md` ask 3): lightbulb builds its own pool because its `Cargo.toml` says `PgBackend::connect` offers no acquire timeout, but `PgBackend::connect_with(&ConnectionSecret, &ConnectOptions { tls, max_connections, acquire_timeout })` has existed since 0.4.31. Its default TLS policy is `Require`.
- **A roadmap row for the registry's `fs` having `kv.put_if_absent` off** (ask 8): found by running the registry guide's example; the configuration with a scratch directory makes the exclusive create check-then-rename.
- **A roadmap row for the registry's `fs` aliasing keys that differ only by case** on a case-insensitive filesystem (ask 9; measured on Windows through `open_named`, and documented in the registry guide).

## 0.9.28

### Documented
- **`ROADMAP.md`: a "Portfolio adoption" section** (docs only) carrying the seven asks of `docs/CONSUMERS.md` section 5 as rows with their state (the `lock.process` row is built in 0.9.27; the rest unscheduled), and the adoption order the survey ranked.

## 0.9.27

### Added
- **A matrix row for `lock.process`** (`std-file-lock`, `File::try_lock`): `persistant_opendal::certify_process_lock` starts a child of the host's own executable that holds the lock, checks the parent is refused, kills the child hard and checks the parent is then granted it; the controls are the same observation on a live child and the known-bad marker file, which survives the same kill. `maybe_run_lock_child` is the child's entry; the `matrix` example calls both, so `matrix/opendal.tsv` now records it (it was implemented and tested but in no row).

### Fixed
- **A wrong claim in 0.9.26 / `docs/CONSUMERS.md`**: they said nothing in the vocabulary names encryption at rest. It is `storage.no_plaintext_at_rest` (a canary value written through the layer is not found as raw bytes in the data directory, log or temp files), reserved with no implementation or row. The search had been for the word "encrypt". Corrected in both places.

## 0.9.26

### Added
- **`docs/CONSUMERS.md`** (docs only; PM [TASK] 2026-10-23, CireSnave's 2026-10-21 standing order): a survey of how twelve projects store things, read at their `origin/main` with the method, positive controls and limits stated. Per project: what it stores, the backend it names today (registry, `Store` + `Config`, or a backend directly), the needs it declares, the PersistAnt capability each maps to, and what blocks it; a ranked adoption list (auth-framework, commy, agentlife, lightbulb, synapse, Humboldt; five projects are not candidates) and what it asks of PersistAnt. Found on the way: agentlife's `"0.4.4"` pin cannot take 0.9.x; `lock.process` is implemented but has no matrix row; `blob` has no streamed or ranged I/O. (It first said nothing in the vocabulary names encryption at rest; that was wrong, see 0.9.27: the leaf is `storage.no_plaintext_at_rest`.)

## 0.9.25

### Documented
- **`ROADMAP.md` brought up to date** (docs only): the fresh-install check and the migration loader (C2, C3) are marked built; new sections for the sqlx bridge (work orders A to D built, E not scheduled, F already built), the key-value additions for auth-framework (`take`, `count`, `Indexed`) and file permissions (SQLite `0600` on Unix; Windows open, with the scope question at CireSnave).

## 0.9.24

### Added
- **`persistant_kv::index::Indexed` (`kv.index`)**: secondary-key lookup as a layer over `batch` and `ordered_scan_values` (`docs/DESIGN-AUTH-STORAGE.md` section 4.3; last of its three steps). `insert`, `replace` (if the record still holds the expected value) and `remove` move a record and its index entries in one batch; `lookup` scans the entries under a prefix from one snapshot and reads each record, `lookup_one` follows a single entry. A backend without `batch` or `ordered_scan_values` (a blob store) returns `Unsupported` and the leaf is `no`: an index that can diverge from its records is worse than none. New conformance leaf (insert/replace/remove, stale expectations, eight contenders replacing one value ten times, entries matching the winner) with known-bad controls `BatchIgnoresRequire` and `BatchNotAtomic`; a vocabulary entry; one new matrix row per kv backend.

## 0.9.23

### Added
- **`KvBackend::count` (`kv.count`)**: the number of live keys beginning with a literal prefix, from one consistent snapshot (`docs/DESIGN-AUTH-STORAGE.md` section 4.2). Native on `MemoryKv` and on the SQL engines (one `SELECT count(*)` over the same key range as `prefix_list`); the default, and a blob store, is `Unsupported`, so the matrix says `no` there. New conformance leaf (neighbouring prefixes, `%` `_` `[` as literal characters, a delete, an expiry) with two known-bad controls (`CountIncludesExpired`, `CountIgnoresPrefix`). `persistant_kv::count_prefix_paged` counts by paging `prefix_list` for a backend without it and is documented as not a snapshot; the matrix does not claim `kv.count` for it. One new matrix row per kv backend.

## 0.9.22

### Fixed
- **UniSQL 0.25.8** (was 0.25.1; `unisql`, `unisql-embed`, `unisql-core`, `unisql-macro-core`). Its SQLite schema reader gave `INTEGER PRIMARY KEY` (SQLite's rowid alias) no default, so `sql!` rejected a valid `INSERT` that left the key out (`column `id` of `t` is NOT NULL with no default`). New test `a_sqlite_rowid_alias_may_be_left_out_of_an_insert`, red on 0.25.1 and green on 0.25.8, with a control that a NOT NULL column without a default is still caught. 0.25.8 also rejects a literal `NULL` into a NOT NULL column in UniSQL's own checker (not duplicated here).

## 0.9.21

### Fixed
- **`SqliteBackend::open` and `open_durable` create the database owner-only on Unix** (`0600`; its `-wal` and `-shm` files follow the database file). They were SQLite's default `0644` less the umask, world-readable under the usual `022`: found by the 0.9.20 check of the per-tenant open path. A file that already exists keeps the mode its owner gave it. On Windows nothing changes: the file inherits the directory's ACL, and restricting it needs the Win32 security API or a call to `icacls`, neither of which this crate takes on; restrict the directory the databases live in.

## 0.9.20

### Added
- **`KvBackend::take` (`kv.take`)**: remove a key and return the live value it held, to exactly one of any number of concurrent callers (`docs/DESIGN-AUTH-STORAGE.md` section 4.1). The provided body is `get` then `compare_and_delete` of what was read, so a backend has `take` exactly when it has `compare_and_delete` (memory and the SQL engines: on; the OpenDAL blob stores: off, as for compare-and-swap); a backend may override it natively. New conformance leaf with two known-bad controls (`TakeNotExclusive`, `TakeLeavesValue`) on `MemoryKv`, a native `MemoryKv::take`, delegation in `Instrumented` and the registry's `AnyKv`. One new matrix row per kv backend.

### Documented
- **`SqliteBackend::open` on a path that is not there yet** (the per-tenant case; new test `sqlite_open_path`): it creates the file and not the directory; the file's mode is SQLite's own default, `0644` less the umask (measured on Linux: `-rw-r--r--` under umask 022, `-rw-------` under 077), so a database that holds secrets should be opened under `077` or created beforehand. The docs of `open` say so.

## 0.9.19

### Added
- **`docs/DESIGN-AUTH-STORAGE.md`** (docs only; PM [TASK] 2026-10-23): what auth-framework's `AuthStorage` needs from persistant-kv, per backend (native, emulable, impossible). Corrects the lane's finding: compare-and-swap, atomic batch and `ttl_remaining` already exist on memory and the four SQL engines (matrix at `ccad2b4`); only `take` and `count` are missing, and secondary-key lookup is a layer over `batch`, not a backend method. Recommends three small PRs (`kv.take` with a default over `compare_and_delete`, `kv.count`, an `Indexed` layer) and says what is unverified (per-tenant file creation and permissions, throughput).

## 0.9.18

### Added
- **`persistant_sqlx::OnPool` and `OnConn`** (feature `bridge`; work order D of `docs/DESIGN-SQLX-BRIDGE.md`): `Runner`s for an sqlx `PgPool` and `PgConnection`, so `sqlx_query!` statements run on the pool or inside the sqlx transaction a program already holds (`.fetch_all(OnConn(&mut *tx))`), and a module can move to the macros one statement at a time. The translated PostgreSQL text runs with sqlx's own binds and decodes like `PgBackend`; a `Uuid` or `timestamptz` placeholder is cast from sqlx's recorded type. Tested on PostgreSQL: pool, in-transaction (seen by a plain sqlx query in the same transaction, undone by its rollback). `persistant_relational::prepare` is now public for driver crates.

## 0.9.17

### Added
- **`sqlx_query!`, `sqlx_query_as!` and `sqlx_query_scalar!`** (feature `sqlx-query` of `persistant`; work order C of `docs/DESIGN-SQLX-BRIDGE.md`). They take sqlx's arguments, read the result types from sqlx's offline data (`.sqlx/query-<sha256>.json`: a missing or stale file is a build error that says `cargo sqlx prepare`), translate the literal through UniSQL for `targets = [..]` (default PostgreSQL), cast each `Uuid`, `chrono` or `json` placeholder from sqlx's recorded parameter types, and return a `Bound` statement: `.fetch_one(&db)`, `.fetch_optional`, `.fetch_all`, `.execute`. `sqlx_query!` generates the record struct, `sqlx_query_as!` checks the caller's `FromRow` struct against the described columns (names, count, nullability) at build time. New in `persistant-relational` (feature `sql`): `Bound`, the `Runner` trait (implemented for `&backend`) and `InTx` for a transaction. With feature `sqlx-query-checked` every literal is also checked by sqlx's own macro in a closure that is never called, and when our side fails sqlx's error is emitted beside ours. Checked on SQLite and PostgreSQL (`crates/persistant-sqlx/tests/sqlx_query.rs`, with hand-made `.sqlx` files), and by hand against a live PostgreSQL with sqlx's check on (wrong column, wrong argument type, renamed field). Not yet: running on a sqlx pool or transaction (work order D).

## 0.9.16

### Changed
- **UniSQL 0.25.1** (`unisql`, `unisql-embed`, `unisql-core`, `unisql-macro-core`; was 0.24.17). It translates `LEFT JOIN LATERAL (subquery)` and the `::regclass` cast, the two statements Humboldt's `src/` had refused.

## 0.9.15

### Added
- **`persistant-macros`: a reader for sqlx's offline query data** (`.sqlx/query-<sha256>.json`; internal, work order B of `docs/DESIGN-SQLX-BRIDGE.md`, no macro uses it yet). It finds a statement's file by the same hash sqlx uses, reads the column names, PostgreSQL types, nullability and parameter types, maps them to Rust types the way sqlx's PostgreSQL macros do (`chrono`, `uuid`, `json` on), honours the `"col!"`, `"col?"` and `"col: Type"` markers, and renders a record struct. A missing or foreign file is an error that says to run `cargo sqlx prepare`; a type without a default says what override to write. Checked against all 566 files of Humboldt's `.sqlx` (every file parses and every file name is the hash of its text; the test runs when `PERSISTANT_SQLX_SAMPLE_DIR` names such a directory).

## 0.9.14

### Added
- **`FromValue` for `uuid::Uuid`, `chrono::{DateTime<Utc>, NaiveDateTime, NaiveDate, NaiveTime}` and `serde_json::Value`, and a new `ToValue` trait for statement parameters** (features `uuid`, `chrono`, `json` of `persistant-relational`; `sql-uuid`, `sql-chrono`, `sql-json` on the facade). They read the canonical text the drivers already return (`docs/DECODER-AUDIT.md`) and send it back as text, so a statement that compares such a column casts the placeholder. A query_as struct with `Uuid` or `DateTime<Utc>` fields can now `#[derive(FromRow)]` (Humboldt: 24 of 24 DTOs were blocked on these). PostgreSQL arrays and decimals are still not read.

## 0.9.13

### Added
- **`docs/DESIGN-SQLX-BRIDGE.md`** (docs only, board 230 option 3): a macro family that keeps sqlx's own PostgreSQL check and runs the same literal through UniSQL and PersistAnt, typed from sqlx's offline `.sqlx` data. With the Humboldt measurement behind it: 883 literals, 881 translate, 2 refused, and the catalog checker covers `INSERT` and `UPDATE` only.

## 0.9.12

### Fixed
- **Concurrent first opens of a PostgreSQL database with no tables: the 0.9.11 retry was not enough.** On a real PostgreSQL 16 the 0.9.11 test failed with `type "persistant_kv_batch" already exists`, a second form of the same catalog race that the retry on a unique violation does not see (CI had passed it by timing). `KvOnRelational::open` now creates its two tables in one transaction behind `pg_advisory_xact_lock`, so concurrent first opens take turns; the retry is gone. Other dialects are unchanged. Test `concurrent_first_opens_all_succeed` (4 openers, 5 rounds, from empty) passed 5 of 5 runs locally against PostgreSQL 16 with the lock.

## 0.9.11

### Fixed
- **Concurrent first opens of a PostgreSQL database with no tables no longer fail one opener** (found by Synapse, 4 threads on a fresh PG16). `CREATE TABLE IF NOT EXISTS` is not safe against an identical concurrent statement in PostgreSQL: the loser got `unique violation (pg_type_typname_nsp_index)`. `KvOnRelational::open` now runs each table statement again (up to 5 times) on a unique violation, which finds the table the winner made. Test `concurrent_first_opens_all_succeed`.

## 0.9.10

### Added
- **`kv.bounded_call` is listed and opened as "bounded on open"** (for Synapse). The matrix learns a readable config fact `call_bound=set|unset`: the conformance row for `kv.bounded_call` now carries it (an unbounded backend's NO row is `call_bound=unset` and no longer vetoes a bounded open; the same backend through `persistant_sqlx::Bounded` has its own `call_bound=set` YES row, recorded by the matrix examples for sqlite, sqlite-full, postgres, mysql and mariadb). The other key-value leaves are not re-certified bounded: `Bounded` changes nothing below its bound. `registry::providers` evaluates a `kv.bounded_call` need with `call_bound=set`, so the database backends list it (text: "holds only when opened with a call bound") while `memory` and `fs` stay unmet. `registry::open_named_with(id, endpoint, needs, &OpenOptions::new().call_bound(d))` opens through `Bounded` and the second gate reads the bound back from the backend; `open_named` is `open_named_with` with default options. A bounded need without a bound is `OpenError::BoundRequired` before any I/O; a bound for `memory`/`fs` is `OpenError::BoundUnsupported`. `AnyKv` gains `SqliteBounded`, `PostgresBounded` and `MysqlBounded`.
- **`Handle::into_kv(self) -> AnyKv`**: the store owned, for a consumer generic over `K: KvBackend`.

## 0.9.9

### Fixed
- **The `kv.ttl` leaf no longer turns a correct backend off on a stalled machine.** It wrote an entry with a 1 s window and failed with "not readable inside its window" whenever more than a second passed between the put and the read (hosted Windows CI, `kv_on_sqlite_certifies_every_leaf_on`). The read is now judged only if the window was still open on the monotonic clock (measured from before the put to after the get); if it had already passed, the stall is printed ("kv.ttl: the 1000 ms window had already passed ... Repeating with a 4000 ms window") and the check repeats with a window four times longer, up to 16 s, then reports that the machine stalled. A backend that misses while the window is open still fails at once (test `a_stall_past_the_ttl_window_is_not_a_verdict_but_a_miss_inside_it_is`, with a backend that never keeps a time-to-live entry as the known bad); one that never expires entries still fails the later check (`Defect::TtlIgnored`). Expiry stays judged by the server's clock; no clock is injected.

## 0.9.8

### Added
- **`persistant::registry` serves the servers** (registry PR 4 of 4): features `registry-postgres` and `registry-mysql` (and `all-backends`, now every backend) add the ids `postgres`, `mysql` and `mariadb`. A server opens from a connection URL; `Endpoint::Secret(ConnectionSecret)` and `Endpoint::url_env(NAME)` keep it out of logs and `Debug` output. `open_named` refuses a server that is not the one the id names (`OpenError::ServerMismatch`: a MariaDB server behind `mysql`, or the reverse), and a server version the recorded matrix does not cover (the unmet ids). `Listing` gains `recorded` (the version the rows were recorded under) and its `why()` says "recorded on version X only". The MySQL list text carries the disk-full STALL caveat and the MariaDB text says no durability class is declared. New CI steps run `tests/registry_servers.rs` against the PostgreSQL, MySQL and MariaDB service containers.
- `OpenError::ServerMismatch` and `Endpoint::Secret` are additive on `#[non_exhaustive]` enums.

## 0.9.7

### Added
- **`persistant::registry` (features `registry`, `registry-sqlite`, `all-backends`): needs in, sorted backends out, the id kept in config opens the backend** (registry PR 3 of 4; CireSnave's design, `docs/DESIGN-KINDS.md` top). `registry::providers(&ProviderNeeds)` returns every backend compiled into the build that has all the needed capabilities, sorted by the preferred ones in order of importance, each `Listing` carrying a stable `id`, its endpoint kind, durability with basis, and `why()` text (preferred met and lacking, durability, caveats; `sqlite` vs `sqlite-full` explained). `registry::open_named(id, &Endpoint, &needs)` opens the backend the program stored in its config, checks the gate before touching anything and again for the backend actually opened, and returns a `Handle` whose `kv()` is the closed enum `AnyKv` (implements `KvBackend`, forwards every method). Ids today: `memory`, `fs`, `sqlite`, `sqlite-full`; they are append-only and never change meaning. A new backend module reaches a program when it upgrades `persistant` and rebuilds; there are no dynamic plugins. The handle serves key-value only, so a need for any other kind is reported unmet.
- `matrix/sqlx-sqlite.tsv` now also records the key-value leaves of `sqlite-full` (`SqliteBackend::open_durable`), so the registry can offer it on recorded facts.

## 0.9.6

### Added
- **`persistant_core::provider`: an order of importance, and the one call a setup UI makes** (registry PR 2 of 4). `ProviderNeeds::prefer(ids)` takes the ids that matter, most important first; a preferred id never excludes a provider. `sorted` orders qualified providers by the preferred ids in that order (having the first outranks any combination of the rest), then measured median time (unmeasured last, still listed), then name, and returns the evidence it sorted on (`Sorted`). `select` is `providers` then `sorted`; an unmet required set is still `Unmet`, whatever is preferred.

## 0.9.5

### Added
- **`persistant_core::provider`: "which backends can give me all of this?"** (registry PR 1 of 3; no driver, no I/O). `providers(&[Provider], &ProviderNeeds, &Matrix)` returns every provider whose recorded rows say `On` for every needed capability id (on at least one of its `Surface`s, `Off` on none) and whose declared durability reaches the minimum. Capability stays boolean. If nothing qualifies the result is `Unmet`: for every provider, each needed id it lacks with the matrix's own word (`Off(reason)` or no row) and any durability shortfall; there is no closest match and no partial list. `rank` orders the qualified set through the existing `choose()`. A `Provider` carries the `EndpointSpec` (none, path, or URL schemes) the registry's `open` will need; `open` and the closed `AnyKv` enum arrive in the facade (PRs 2 and 3).

## 0.9.4

### Fixed
- **`persistant-relational` `declared_durability` now says what the power-cut run showed.** It still read "no power-loss test" for every backend, though run 39178436801 (a Hyper-V guest powered off after 300 acknowledged writes, five cycles each, nothing lost; the `synchronous=OFF` control lost every key) had verified `Machine` through `KvOnRelational`, and the kv table already said so. `sqlite-full` (what `SqliteBackend::open_durable` reports, previously unknown here) is `Machine`, verified; `postgres` and `mysql` are `Machine`, verified; plain `sqlite` stays `Process` with nothing verified. Every basis is scoped to acknowledged key-value writes on ext4/Hyper-V and lists what was not exercised (multi-statement transactions, DDL, host power loss, NTFS, disk cache, torn sectors). The MySQL basis records that a full disk STALLS (no answer, no error; run 39325665814), so a caller needs a call bound (`call_bound`, `kv.bounded_call`).

## 0.9.3

### Added
- **`persistant-migrate snapshot --from-files --dir DIR --dialect postgres|mysql|mariadb|sqlite`**: the schema snapshot read from the migration files alone, with no database, no URL and no remote guard (ROADMAP compile-time SQL row 3, the database-free source). UniSQL's `schema_from_ddl` reads the migrations in version order (`CREATE TABLE`, `ALTER TABLE .. ADD|DROP|ALTER COLUMN`, `DROP TABLE`); statements it cannot read are listed on stderr and can only leave a column unregistered. `meta` records `source = ddl`, the dialect and each migration's version and checksum, so `--from-files --check` fails with exit 8 and names a migration added or changed since (`stale: migration 3 is not in the snapshot`). It is not the catalog's answer: types keep the migration's spelling and nothing the DDL does not state (a key, a default) is assumed; a catalog snapshot (`--scratch`) remains the exact one. `--from-files` with `--url`, `--scratch`, a missing `--dialect`, or on another command is a usage error (exit 2).
- Library: `persistant_migrate::snapshot_from_files(&[Migration], dialect)`.
- Tests: `persistant-migrate/tests/cli_from_files.rs` runs the binary: write, check current, stale after a new migration, and the refusals.

## 0.9.2

### Added
- **Compile-time SQL, stage 6: typed rows** (`docs/COMPILE-TIME-SQL.md` section 5; PM [TASK] 2026-10-20). `#[derive(FromRow)]` (macro in `persistant-macros`, trait in `persistant-relational`, both re-exported by `persistant` with feature `sql-macros`) reads a struct with named fields from a result row **by position**; the field types are the intersection the engines share: `i64`, `i32`, `f64`, `bool` (a boolean, or an integer 0 or 1), `String`, `Vec<u8>`, and `Option` of any (`FromValue`; an unsupported type is the compiler's "trait bound not satisfied", at the field). `sql!(as T, source = .., schema = .., "SELECT ..")` yields a `TypedSql<T>` and **checks the SELECT list against `T` at build time** with `const` assertions that name the column: the number of columns; each column's name (its alias, if any) against the field's; its class against the field's type (numeric into `i64`/`i32`/`f64`, text into `String`, boolean into `bool`, other into `Vec<u8>`/`String`; a class the schema does not state allows anything); and a column that can be NULL needs an `Option` field. An expression column is named and typed by its alias: `count(*) AS "n: i64"` (or `Option<i64>`). `SELECT *`, `UNION`/`INTERSECT`/`EXCEPT`, an untyped expression, a column the table (whose column list is complete) lacks, and `as T` with `schema = none` are build errors; with joins or subqueries the columns are unknown, which is "no check", never a wrong one. `RelationalRowsExt::query_as` / `RelationalTxRowsExt::query_as` run a `TypedSql<T>` and accept only the matching `T`.
- A read that fails says which column and why (`column 2 (field `email`): expected text, got Int(1)`); NULL into a field that is not an `Option` is an error, not a default.
- Tests: 30 macro unit tests (derive output and its refusals, the SELECT list read against the schema, each assertion's message, `as T` errors with passing twins), 3 on the row types, doc-tests with three `compile_fail` cases (wrong type, nullable into a non-`Option`, wrong name) and their passing twin, and `persistant-sqlx/tests/sql_macro.rs` running `ITEMS` and an annotated `count(*)` through `query_as` (and in a transaction) on real SQLite, PostgreSQL 16 and MySQL 8.4 against the committed snapshot. The build error for a wrong field type reads: `column 2 (`email`) is text: the type of field 2 cannot hold it`.

### Changed
- The default path the `sql!` expansion names `Query` through is now `::persistant::relational::embed` (was `::persistant::embed`, which still exists); `crate = path`, when given, is text-compared without spaces. With `as T`, `crate = ..` must end in `::embed`, so the checks are found beside it.

### Not done
- Joins and subqueries are not typed (their columns are unknown), `SELECT *` is refused, and finer types (UUID, decimal, timestamps) are read with the driver's own types (`docs/DECODER-AUDIT.md`); a record inferred from a live server for the statement as executed, as sqlx's `query!` does, is out of reach for a layer that runs one statement on several engines (design section 5).

## 0.9.1

### Fixed
- Machine durability harness, SQLite disk-full step: a 1 MB ballast file is left on the 8 MB volume and deleted before the check, as the PostgreSQL and MySQL volumes already do. Found by the first run of `synapse-power-cut` (run 39365280240): Synapse's `Mailbox::open` writes a batch, a volume with no free block refuses it ("database or disk is full"), so the 131 acknowledged messages could not be read back (UNVERIFIED, not lost). The pass criteria are unchanged: the sqlite-off control must still LOST, a SQLite/mailbox put must FAIL LOUD on the full volume, and every acknowledged key or message must be read back whole.

## 0.9.0

### Breaking
- **`persistant::sql!` now needs a schema decision** (`docs/COMPILE-TIME-SQL.md` section 3.2). A call states `schema = "path"` (relative to the crate's `Cargo.toml`; a `.json` snapshot from `persistant-migrate snapshot`, or a `.sql` DDL file) or `schema = none` (database-free checks only, said in words). With neither, the crate's `persistant-schema.json` is used, and if it does not exist **the build fails** naming the file and both ways out: a missing schema is never a quiet downgrade. Calls written against 0.8.21 and 0.8.22 add `schema = none` to keep their meaning. Reason: with no schema a comparison on an unknown column is taken for text and needs `allow = [text_collation]`; a stated schema removes that and enables the checks below.

### Added
- **Compile-time SQL, stage 5: the catalog checks** (PM [TASK] 2026-10-20, on UniSQL 0.24.17's `Checker` seam). With a schema, `sql!` runs UniSQL's name checks (an unknown column of a table whose column list is complete, `INSERT` row width, a column listed twice, `UPDATE .. SET` of an unknown column) and PersistAnt's own, both as build errors: an `INSERT` that leaves out a `NOT NULL` column with no default; an `ON CONFLICT (cols)` that is not, as a set, one of the table's stated unique keys. Every check errors **only when certain**: a table or column the snapshot does not state, a column list not marked complete, a key list marked unreliable (a partial or expression unique index exists), a flag the reader could not tell: all pass. Not checked, said plainly: operand classes in comparisons, the types of bound arguments and selected columns (stage 6), views, CTEs, other schemas.
- The schema file is tracked: the expansion `include_bytes!`s it, so cargo rebuilds when it changes. The one environment read is `CARGO_MANIFEST_DIR`.
- Tests: 23 macro unit tests (each check has a failing statement and its passing twin; a key list marked unreliable is not reported; a newer snapshot is refused; every `schema =` mistake is named), doc-tests with a `compile_fail` and its twin against `tests/doctest-schema.sql`, and `persistant-sqlx/tests/sql_macro.rs` now checking its statements against a committed snapshot (`sql_macro_schema.json`, produced by `persistant-migrate snapshot --scratch`) on real SQLite, PostgreSQL 16 and MySQL 8.4, with a test that the file is what the real SQLite catalog says. `FIND`'s `allow = [text_collation]` is gone: the snapshot says `id` is a number.

## 0.8.23

### Added
- `.github/workflows/synapse-power-cut.yml` (PM [TASK] 2026-10-20): Synapse's own power-loss test for its mailbox, `workflow_dispatch` only. Input `synapse_sha`: a full commit of `ThinkersJournal/synapse`; the workflow runs only from this repository's main branch, refuses a commit that is not an ancestor of Synapse's `origin/main` (proved with `git merge-base --is-ancestor`, not assumed), builds `mailbox_vm` (`synapse-mailbox-persistant`'s example) on a hosted `ubuntu-24.04` runner, and runs `scripts/machine-durability/run.ps1 -Binary <it> -Backends sqlite` on the self-hosted runner (conditions of 5.1g/5.1h: no pull_request trigger, no secrets). `run.ps1` is unchanged. **`-Backends sqlite`, not `sqlite,sqlite-off`** as `mailbox_vm.rs`'s header says: run.ps1 adds the known-bad control (`sqlite-off`, 4 cycles) by itself, and naming it in `-Backends` would make the control cycles "must hold" and send it to the PostgreSQL/MySQL disk-full volume.

## 0.8.22

### Added
- **Compile-time SQL, stage 4 part 1: the schema snapshot** (`docs/COMPILE-TIME-SQL.md` sections 1 and 4; PM [TASK] 2026-10-20). Feature `catalog` of `persistant-relational`: `catalog::read_catalog(&db, meta)` reads the catalog of the connection's current schema (PostgreSQL), database (MySQL, MariaDB) or file (SQLite) through the `RelationalBackend` trait alone and returns **UniSQL's `Snapshot`** (unisql-core 0.24.17: the file format is UniSQL's, this repo writes it). Each column carries its engine-spelled lower-cased `declared_type`, a comparison class from the engine's own rules (`catalog::classify`: `Text`, `Numeric`, `Boolean`, `Other`, or `Unknown` when no rule recognises the type, never a guess; MySQL's `tinyint(1)` is Numeric), `nullable` and `has_default`; each table's column list is marked complete and its unique keys stated (primary key first). Views, the migration ledger `_sqlx_migrations` and prefix keys are not in it. A table with a **partial or expression unique index has its key list marked unreliable** (so UniSQL derives no conflict key from it) instead of that index being silently dropped. `meta` records the dialect and, when derived from migrations, `migration.<version>` -> checksum. `catalog::parse` refuses a newer `format`; `catalog::differences(old, new)` names every change, including "stale: migration 37 is not in the snapshot".
- `persistant-migrate snapshot [--scratch --dir DIR] [--url URL] [--out FILE] [--check]`. Without `--scratch` it reads the target's own catalog; with `--scratch` it applies the directory's migrations to a scratch schema (PostgreSQL), scratch database (MySQL, MariaDB) or temporary file (SQLite), reads that and drops it, so the target is never touched (`PgBackend::fresh_catalog`, `MysqlBackend::fresh_catalog`). `--check` writes nothing and exits **8** if the file is missing, unreadable, newer, stale or different. `--allow-remote` guards it like every verb.
- Tests: the readers on real SQLite, PostgreSQL 16 and MySQL 8.4 (same tables, same structure, classes, keys and the unreliable flag back; what each engine must not report: view, ledger; a later change is seen), unit tests of the file (round trip, determinism, too-new refused, each kind of change named, the type classifier per engine), and the CLI end to end on SQLite, PostgreSQL and MySQL: a scratch snapshot leaves the target and the server clean, a changed migration makes the file stale (exit 8) naming the migration, the target's own snapshot after `up` equals the scratch one, a missing or newer file fails the check.

### Changed
- `unisql-macro-core` / `unisql-embed` / `unisql` are pinned at 0.24.17. 0.24.14's `Input` had no `schema` field; 0.24.17's does, and the unpinned minimum let CI resolve the newer one before the code was ready (PR #96's first run). `persistant::sql!` passes `schema: None` for now and reports `Kind::Catalog` problems at the statement.

### Not done
- Database-free snapshot from the migration files (source 1: `unisql::schema_from_ddl`) and `persistant::sql!` reading the snapshot with a catalog `Checker` (stage 5). MariaDB is exercised by the CI MariaDB job, not locally.

## 0.8.21

### Added
- **Compile-time SQL, stage 2** (`docs/COMPILE-TIME-SQL.md` section 6, step 2; PM [TASK] 2026-10-20 after UniSQL published `unisql-macro-core` and `unisql-embed` 0.24.13). New crate `persistant-macros` (a proc-macro, a thin wrapper over `unisql-macro-core`, since a proc-macro crate cannot be extended) and, behind the `persistant` feature `sql-macros`, `persistant::sql!`: it parses the statement in its `source` dialect, translates it for every named `targets` entry and embeds each target's text as a constant, so a syntax error, a skipped placeholder (`$1, $3`), an untranslatable construct or a missing allowance is a **build error** naming the target and the reason. Arguments: `source`, `targets` (both required: no hidden defaults), `allow`, `requires`, `forbids`, `crate = path` (default `::persistant::embed`); the statement is the last argument. Errors point at the argument that is wrong; several are all reported; the macro returns `compile_error!` tokens, never panics.
- `persistant::Sql` (UniSQL's `Query`), `persistant::embed` (UniSQL's `unisql-embed`, so a consumer depends on neither UniSQL crate) and `RelationalSqlExt::{execute_sql, query_sql}` on every `RelationalBackend` (feature `sql` of `persistant-relational`): the backend's own `Dialect` picks the embedded text and the target's parameter order is applied (a target may repeat or reorder placeholders). `RelationalTxSqlExt` does the same inside a transaction, with the dialect passed in (a transaction does not know it). A dialect the call did not name is `RelError::Unsupported`, a wrong parameter count is an error before anything runs, and an array-bound parameter is refused until `Value` carries one. The core traits are unchanged.
- Tests: 16 unit tests of the macro on `proc_macro2` tokens (one failing call per check, each with a passing twin; the refusal messages are asserted, not just "an error"), 5 of the extension traits on a fake backend, doc-tests including a `compile_fail` with its passing twin, and `persistant-sqlx/tests/sql_macro.rs` running the same checked statements, with a placeholder used twice and in a transaction, on real SQLite, PostgreSQL 16 and MySQL 8.4 (the CI MariaDB and MySQL jobs run it too).
- **Not done, said plainly:** no schema is read yet, so no table or column check and no knowledge that a column is numeric (comparing or ordering one needs `allow = [text_collation]` named at the call, as the end-to-end test shows); that is stages 3-5. Typed rows (`FromRow`) are stage 6.

## 0.8.20

### Added
- **`kv.bounded_call`** and an optional per-call timeout for the relational backends (PM [TASK] 2026-10-19; the MySQL full-disk stall of run 39325665814 is the real-world case). `persistant_sqlx::Bounded::new(backend, bound)` wraps any `RelationalBackend`: a call that takes longer than `bound` returns the new `RelError::Timeout { after }` (`KvError::TimedOut` through `KvOnRelational`) instead of hanging. The default is no bound; `call_bound_from_env(var)` / `parse_bound(text)` read one in milliseconds from a variable the caller names. A transaction that saw a timeout is poisoned (every later call and `commit` return an error) and rolls back on drop, so a batch that timed out applies nothing; a single statement outside a transaction, or a timed-out commit, has an unknown outcome (documented on `RelError::Timeout`).
- `RelationalBackend::call_bound` and `KvBackend::call_bound` report the bound (`None` by default). The leaf `kv.bounded_call` is declared **only** when one is configured: for an unbounded backend it is off as `missing` ("no call timeout configured"), recorded that way in the checked-in matrices. For a bounded `KvOnRelational` the probe (`KvBackend::bounded_call_probe`, over the new `RelationalBackend::with_lock_held`) holds the batch row's lock in a second transaction, runs a batch against it, and requires: the error is the timeout, it arrives within 3 x bound + 2 s, the key was not applied once the lock was released, and a normal batch works afterwards. Controls: `MemoryKv::bounded()` (correct) passes; `Defect::BoundIgnored` and `Defect::TimeoutLeavesBatchApplied` fail. Proven on SQLite, PostgreSQL 16 and MySQL 8.4.
- `OpCount::timed_out`, `KvError::TimedOut`.
- Tests (`persistant-sqlx/tests/bounded.rs`): a fake backend that waits forever on a statement (the timeout, the unbounded control that really hangs, a poisoned transaction that never commits), a real SQLite writer lock, the leaf on and off. Mutation: replacing the `timeout` in `Bounded` with a plain `await` fails 4 of 6 of them ("the call hung: the bound did not fire").
- `persistant-sqlx` now depends on `tokio` (features `sync`, `time`) without the `sqlite` feature; sqlx already pulled it in.

## 0.8.19

### Changed
- Recorded the disk-full result of run 39325665814 (main 9a9fad2, guest ext4): SQLite and PostgreSQL FAIL LOUD with every acknowledged key kept; **MySQL STALLS** (no error, no answer, InnoDB waits for space) with every acknowledged key kept once space was freed. The kv `choose` declarations for `sqlite-full`, `postgres` and `mysql` say so, and "PG/MySQL ENOSPC" is no longer in their unverified lists. The PostgreSQL log line `duplicate key ... persistant_kv_batch_pkey` is the batch-lock row insert in `KvOnRelational::open`, tolerated on purpose, once per store open. Docs and declaration strings only.

## 0.8.18

### Fixed
- Machine durability harness, disk-full step for PostgreSQL and MySQL (run 39306449594 gave "LOST AN ACK" with no evidence, then a MySQL setup failure with no output). Reproduced in an Ubuntu 24.04 container:
  - MySQL setup failed because the 130 MB volume was too small for the new cluster (~110 MB; "The table 'help_topic' is full"). Volumes are now 80 MB (PostgreSQL) and 200 MB (MySQL), made without reserved blocks, with a FILLER file that leaves exactly 12 MB for the puts (a 56 MB fill took 20 minutes). `pa-small-db` now names its step on stderr and reports the step and exit code it failed at, keeps one image per server, and unmounts lazily.
  - PostgreSQL PANICs when a WAL write fails, and on a full volume crash recovery needs room too: with 2 MB freed it stayed down ("could not write file base/16385/pg_filenode.map.tmp"), with ~10 MB freed it recovered. The ballast is now 8 MB and `pa-small-db ... free` starts the server again, as an operator would.
  - `machine_vm check` no longer reports an unreadable store as lost: it retries the connection for two minutes (exit 5 = cannot connect), puts a 60 s limit on each read, and reports read errors as `unreadable` (exit 6). Exit 1 (lost) names the first missing keys, held and unreadable counts. `run.ps1` retries 5/6/124 up to 4 times, only prints LOST AN ACK when the output names missing keys, otherwise UNVERIFIED, prints the writer's outcome, progress-line count and exit code of every guest step, dumps guest state after each PostgreSQL/MySQL step, and records a failing backend step as ERROR instead of aborting the run without a result file.
  - Container run of the full sequence: PostgreSQL failed loud (ENOSPC on pg_wal) after 21399 acknowledged, 1000 of them re-read and held; MySQL stalled (60 s, binlog) after 7108 acknowledged, held after the ballast was freed; a check past the acknowledged range printed `lost 191 of 7300 ... first missing keys [7109, ...]` (exit 1); an unreachable server printed exit 5. Not yet run under Hyper-V.

## 0.8.17

### Fixed
- Machine durability harness: the PostgreSQL disk-full step ran 83 minutes with no output until the job timeout (run 39288280654) because the host waited on the writer with no limit. `machine_vm enospc` now prints `progress N` every 500 acknowledgements; `run.ps1` reads them as they arrive and ends the step as **STALLED** after 120 s without one (or 25 min in all), dumps guest state (pg_isready, ps, df, database logs, dmesg), frees the ballast and checks every key up to the last progress line. STALLED is its own verdict, never "failed loud": a client that waits on a full disk is worse than one that is told. Job timeout 90 -> 45 minutes. The reader was tested against a fake writer for the loud, stalled, MySQL-stalled and never-failed outcomes. Cause of the PostgreSQL hang is not yet known (a slow fill and a real hang look alike without the progress lines).

## 0.8.16

### Fixed
- Machine durability harness: the guest copy of `pa-small-db.sh` had every letter `r` deleted (run 39282354886): the CR-stripping `tr -d '
'` lost its backslash between PowerShell and ssh. Carriage returns are now stripped on the host, and the guest's copy must match the host file's SHA-256 or the run stops. 0.8.15's container pre-test ran the script directly, so it never exercised this path. PostgreSQL/MySQL ENOSPC still has no verdict.

## 0.8.15

### Added
- Machine durability harness: disk-full (ENOSPC) check for PostgreSQL and MySQL. `scripts/machine-durability/pa-small-db.sh` mounts a fresh small ext4 volume over the server's data directory in the guest; `run.ps1` fills it with puts, frees a ballast file, waits for the server and checks every acknowledged key. `machine_vm enospc` now treats a put with no answer in 60 s as a failure ("stalled"). Guest script and binary were exercised in an Ubuntu 24.04 container first (PostgreSQL 16: failed loud with ENOSPC after 31158 acknowledged, all present; MySQL 8.0: stalled on a full binlog after 84325 acknowledged, all present after the ballast was freed). Not run on Hyper-V yet; no declaration changes.

## 0.8.14

### Added
- `SqliteBackend::open_durable(path)`: WAL and `synchronous=FULL` set explicitly on every pooled connection. It reports as `sqlite-full`, so `kv-on-relational:sqlite-full` is declared `Machine` in the kv `choose` table (verified: guest power loss on ext4, run 39178436801; same unverified list as before).

### Changed
- `kv-on-relational:sqlite` (the default `open`) is declared `Process` and no longer carries `verified = Machine`: it does not assert `synchronous`, and the power-cut run covered FULL only. A consumer that needs `Machine` opens with `open_durable`.

## 0.8.13

### Changed
- ROADMAP: row 1a, an explicit `synchronous=FULL` SQLite profile that declares `Machine` (the default stays `Process`). Docs only.

## 0.8.12

### Added
- `kv.durability.machine` in the vocabulary, and `Declared.verified = Machine` for `kv-on-relational` on SQLite (`synchronous=FULL`), PostgreSQL and MySQL: run 39178436801 (main 02f86a7) cut a Hyper-V guest's power after 300 acknowledged writes, 5 cycles each, and every acknowledged key was present; the `synchronous=OFF` control lost every key in 4 of 4 cycles; SQLite disk-full failed loud with its acknowledged keys kept. The `choose` log names the test that verified a class. Declared classes are unchanged (SQLite stays `Process`). Not verified, and said so in the declaration: host power loss, NTFS, disk cache, torn sectors, PostgreSQL/MySQL disk-full, remote object stores. The relational and blob tables are unchanged (no relational-level or blob-level test).

## 0.8.11

### Fixed
- `build-image.ps1`: create `id_pa` with an empty passphrase under PowerShell 7 too, and replace an existing key that has one. `ssh-keygen -N '""'` from PowerShell 7 sets the passphrase to two quote characters, so the guest accepted the key and the client then could not sign under BatchMode: "Permission denied (publickey)" (run 39177227624). The image must be rebuilt (the guest holds the old public key).

## 0.8.10

### Fixed
- `build-image.ps1`: grant the runner account read on `id_pa` itself and read the ACL back (`ssh-keygen` leaves an owner-only ACL with inheritance removed, so the directory grant never reached the key and the runner's `Copy-Item` was denied; run 39176940159). The account is the `-RunnerAccount` parameter, default `gh-runner`.

## 0.8.9

### Fixed
- Machine harness (`run.ps1`): run SSH with a copy of the key owned by the runner account with an ACL for that account only (OpenSSH on Windows refuses a key owned by another account, exit 255, which was retried until the timeout; the guest had an address but no SSH was ever accepted, run 39173418373). On a timeout it now also prints the last ssh output, `Test-NetConnection` to port 22, the firewall profiles and `ssh -vvv`.

## 0.8.8

### Fixed
- `build-image.ps1`: `chmod 644` the qcow2 copy before `qemu-img resize` (the copy kept the read-only mount's mode: "Permission denied").

## 0.8.7

### Fixed
- Machine harness (`run.ps1`): reach the guest by the address found from its VM adapter (KVP, else the host neighbor table by MAC), not by DNS name: the Default Switch kept the provisioning VM's stale record and port 22 timed out (first runner run 39167386852). On failure it prints VM state, adapter, neighbors and DNS. The guest image now installs `linux-cloud-tools-virtual` (hv_kvp_daemon); the image needs a rebuild for KVP, the old image does not work at all: its netplan is tied to the provisioning NIC's MAC (PM probe: a clone's MAC never appears on the network), so the image is rebuilt with a name-matched DHCP netplan and cloud-init network config disabled.

## 0.8.6

### Fixed
- Tests only: four SQLite test files (`decode_types`, `kv_on_sqlite`, `rel_speed_choose`, `sweep`) named their database file by clock nanos plus pid, so two tests starting in one clock tick would share a file. Each name now carries a process-wide counter. A candidate cause of one Windows CI failure in `rel_speed_choose` (not reproduced locally).

## 0.8.5

### Added
- The `Machine` durability harness (PM [TASK], board 229 ruled A): `scripts/machine-durability/` (guest image build from a pinned, checksummed Ubuntu 24.04 cloud image; a PowerShell driver that boots a Hyper-V Gen2 guest, writes over SSH, runs `Stop-VM -TurnOff` after N acknowledgements, boots and checks every acknowledged key; a known-bad control that must lose; a disk-full check that must fail loudly), the guest binary `examples/machine_vm.rs`, and `.github/workflows/machine-durability.yml` for the self-hosted runner (push to main, nightly, dispatch). No library change; no backend is marked `Machine`-verified yet.

## 0.8.4

### Added
- `docs/COMPILE-TIME-SQL.md`: design for re-exporting UniSQL's compile-time macros with catalog-based checks (schema snapshots from migrations or a live catalog, the checks that need no server and the ones never claimed, the `persistant::sql!` API and features, `persistant-migrate snapshot`, the road to typed rows). Also records that `sqlx::query!` cannot run on PersistAnt's transaction types today. `ROADMAP.md`: five rows. No code change. `matrix/opendal.tsv` regenerated: OpenDAL floated from 0.59.4 to 0.59.5 (no lockfile), which the matrix check records.

## 0.8.3

### Added
- `MysqlBackend::verify_fresh(&[Migration])`: installs the migrations in an empty scratch database (`persistant_fresh_*`) on a one-connection pool, then drops it, pass or fail. The target's ledger and tables are never touched. Needs `CREATE`/`DROP` on the scratch name; a migration naming another database escapes it (documented).
- `persistant-migrate verify-fresh` now works on MySQL and MariaDB.
- `persistant-migrate` prints its target (scheme, user, host, port, database; never the password) to stderr on every run, and refuses a target that is not loopback, a unix socket or an SQLite file unless `--allow-remote` is given (exit 9). A `host=` query parameter is honoured when judging, and an unreadable URL counts as remote.
- Tests `tests/cli_server.rs`: the binary end to end on PostgreSQL and MySQL/MariaDB (up, status, exit codes 3 and 4, verify-fresh leaves no scratch object and leaves the target alone, a broken set fails with 6). CI runs them in the PostgreSQL, MySQL and MariaDB jobs.

## 0.8.2

### Added
- `persistant-migrate`, a command-line tool over `Migrates` (a new crate and binary): `up`, `status` and `verify-fresh` for a directory of `NNN_name.up.sql` files (or plain `NNN_name.sql`), on PostgreSQL, SQLite, MySQL and MariaDB by URL scheme. `.down.sql` files are read and checked for pairing but never run (`Migrates` has no undo). `status` compares the directory with the ledger's checksums; exit codes tell a changed migration (3), a database newer than the directory (4), a dirty migration (5) and a failed one (6) apart. `verify-fresh` is offered for PostgreSQL and SQLite, not MySQL/MariaDB. The URL may come from `PERSISTANT_DATABASE_URL`.
- `PgBackend`, `SqliteBackend` and `MysqlBackend` gained `applied_checksums()`: the ledger's `(version, checksum)` rows, so a caller can compare a directory with a database without applying anything.

## 0.8.1

### Changed
- `ROADMAP.md`: a queued row for a migration CLI (up, status, verify-fresh over `.up.sql`/`.down.sql` files). No code change.

## 0.8.0

### Changed (breaking)
- `MigrateReport` gained `checksums: Vec<(i64, Vec<u8>)>` (C1): the ledger's checksum (SHA-384 of the migration text, sqlx's own) for every version applied after the run, ascending. A consumer that builds a `MigrateReport` by literal must add the field; a backend whose ledger keeps no checksum leaves it empty.

## 0.7.14

### Added
- Row decoder coverage (`docs/DECODER-AUDIT.md`): `uuid`, `numeric`/`DECIMAL`, dates and times, `timestamptz`, `json`/`jsonb`, `inet`/`cidr`, `ENUM`, unsigned integers and `YEAR` are carried (PostgreSQL, MySQL, MariaDB) as canonical text or `Int`, where they used to fail. Everything else still fails loud with the type name. A test per type per backend (`tests/decode_types.rs`).

### Fixed
- `real` / `FLOAT` read back as the shortest decimal (`0.1`), not the widened `0.10000000149011612`.
- MySQL/MariaDB `TINYINT(1)` holding a value other than 0 or 1 was read as `true`; it is now that integer (a byte of 128 or more is refused, since signed or unsigned cannot be told).
- PostgreSQL `char(n)` was refused although the decoder meant to carry it.
- MySQL `BIGINT UNSIGNED` above `i64::MAX` is refused naming the value, never wrapped.

## 0.7.13

### Added
- `persistant_relational::sweep(db, table, column, cutoff, batch, max_batches)` (C4): delete rows of a consumer's own table whose timestamp column is below a cutoff, in bounded autocommit batches (PostgreSQL by `ctid`, SQLite by `rowid`, MySQL and MariaDB by `DELETE .. LIMIT`). A mechanism only: no default cutoff, schedule or table list; the retention policy belongs to the table's owner. Names must be plain identifiers; `NULL` timestamps are never deleted; a row refreshed past the cutoff by a concurrent writer is kept. Tested on PostgreSQL, SQLite, MySQL and MariaDB.


## 0.7.12

### Added
- `PgBackend::verify_fresh(&[Migration])` (C2): installs the migrations on an empty scratch schema, in order, then drops it. The target's ledger and tables are never touched; success and failure both leave no schema behind. Migrations naming another schema, or creating cluster-wide objects, escape the scratch schema (documented, not detected).

## 0.7.11

### Added
- `persistant_sqlx::migrations_from_sqlx(&Migrator)`: run `sqlx::migrate!("./migrations")` (or a `Migrator::new(path)`) through `Migrates::migrate`. Same `_sqlx_migrations` ledger and SHA-384 checksums, so a database migrated by `sqlx migrate run` is accepted as it is; down halves are dropped. A `Migrator` that sqlx would run differently (`no_tx`, another ledger table, locking off) is refused with `FromSqlxError`, never run differently.
## 0.7.10

### Added
- docs: ROADMAP section "Adoption candidates: Humboldt" (what a concrete-pool consumer needs; two of its asks are already built). No code change.

## 0.7.9

### Added
- docs: `docs/DESIGN-DURABILITY-MACHINE.md`, a design note for verifying `Machine` (power-loss) durability: options on this PC, a recommended Hyper-V harness, what it proves and what stays unverified. No code change.

## 0.7.8

### Changed
- docs: ROADMAP no longer lists concurrent-migrator tests as still to build; `rel.migrate.concurrent` has been a leaf since 0.7.4, and MariaDB runs it since 0.7.7.

## 0.7.7

### Added
- **MariaDB certifies like MySQL.** `KvOnRelational` translates to UniSQL's `mariadb` target (it refused with "no translation to mariadb yet"), and `kv_on_mysql` runs against MariaDB 11.4 when `PERSISTANT_TEST_MYSQL_FLAVOR=mariadb` (new CI job `mariadb`): every kv, relational and migration leaf is on except `rel.migrate.ddl_atomic`, as on MySQL.

### Fixed
- MariaDB's `ER_CONSTRAINT_FAILED` (4025) is a `CheckViolation`; only MySQL's 3819 was.
- Two simultaneous migrators on MariaDB no longer race (`Duplicate entry '2' for key 'PRIMARY'`): sqlx takes its migration lock with `GET_LOCK(.., -1)`, which MariaDB rejects with NULL, which sqlx ignores. `MysqlBackend::migrate` now takes its own finite `GET_LOCK` first on MariaDB.

## 0.7.6

### Added
- **`MysqlBackend::connect_with(secret, &ConnectOptions)`: a typed TLS policy for MySQL and MariaDB**, the same `TlsPolicy` and `ConnectOptions` as PostgreSQL (`Disable`, `Prefer`, `Require` by default, `VerifyCa`, `VerifyFull`; `VerifyFull` is sqlx's `VERIFY_IDENTITY`). The policy overrides the URL's `ssl-mode`. `MysqlBackend::connection_is_encrypted` asks the server (`Ssl_cipher`). `tests/tls_mysql.rs` runs against a TLS server and a `--tls-version=` (no TLS) server started by `.github/scripts/mysql-tls.sh`.

### Changed
- persistant-kv now takes unisql 0.24.11 (was 0.24.7), which no longer demands a text collation for a BIGINT column in `DO UPDATE .. WHERE`.

## 0.7.5

### Changed
- **`rel.upsert_where` is now on for MySQL and MariaDB.** They have no `ON CONFLICT .. DO UPDATE .. WHERE`, but `ON DUPLICATE KEY UPDATE n = IF(t.n < VALUES(n), VALUES(n), t.n)` holds the row back the same way. The leaf and `speed.rel.upsert_where` spell it that way for those dialects; the known-bad control (the unconditional `VALUES(n)`) is still caught. Checked on MySQL 8.4.11 and against unisql 0.24.9's `UpsertWhereAsIf` output, which is the same statement. MariaDB is not run here. Only `rel.migrate.ddl_atomic` stays off on MySQL. `bench/sqlx-rel-speed.tsv` regenerated: MySQL now has a number.

## 0.7.4

### Added
- **`rel.migrate.concurrent`**: two migrators started at once against one database apply each migration exactly once between them and both finish cleanly; none runs twice.

### Fixed
- **`MigrateReport.applied` was wrong under concurrency** (found by the new leaf, on MySQL and SQLite): the ledger was read before and after the run *outside* sqlx's lock, so two simultaneous runs each reported every version as theirs. It is now read on the migrating connection inside the lock. The migrations themselves always ran once. SQLite: sqlx takes no lock there, so runs through one `SqliteBackend` (and its clones) now take turns on an in-process mutex; a second *process* migrating the same file is not excluded. `persistant-sqlx` gains an optional `tokio` (sync) dependency under its `sqlite` feature.

## 0.7.3

### Added
- **Two relational speed workloads**: `speed.rel.savepoint` (in one open transaction, `SAVEPOINT`, an `INSERT`, `ROLLBACK TO SAVEPOINT`: three statements per sample) and `speed.rel.upsert_where` (`INSERT .. ON CONFLICT (id) DO UPDATE .. WHERE` over 100 rows, always taking the update branch, each result read back). Each needs the contract leaf of the same name (`rel.savepoint`, `rel.upsert_where`), so MySQL gets an excluded row for `upsert_where`, not a number. `Workload::ALL` is now six. `bench/sqlx-rel-speed.tsv` regenerated.

## 0.7.2

### Added
- **Migrations as leaves**: `persistant_relational::Migrates` (`migrate`, `applied_versions`) and `migrate_conformance`, five leaves on a **disposable ledger** (a scratch schema, a scratch database or a fresh file; each leaf drops the ledger and its own tables first and last): `rel.migrate.apply` (ordered, ledger lists them, a second run applies nothing), `rel.migrate.checksum` (an edited applied migration is refused), `rel.migrate.newer` (a program older than the database is refused), `rel.migrate.atomic` (a failing migration leaves none of its row changes, keeps the migrations before it, and is a classified failure), `rel.migrate.ddl_atomic` (the same for tables it created). Known-bad control: `Defect::NoMigrationLedger`, a migrator with no ledger, checksum or transaction. `Migration`, `MigrateError` and `MigrateReport` moved into `persistant-relational` and are re-exported by `persistant-sqlx` under the same names. `Migrates` is implemented for PostgreSQL (as before), and now MySQL and SQLite. **`rel.migrate.ddl_atomic` is off on MySQL**: DDL commits implicitly.

### Fixed
- **A failed migration no longer wedges the next run.** sqlx takes a session advisory lock for a migration run and does not release it when a migration fails; the pooled connection kept it, and the next run, on another connection, waited for it forever (MySQL 8.4: `GET_LOCK(.., -1)` still waiting after 550 s; PostgreSQL held it too and only escaped because the pool handed back the same session). Migrations now run on one connection, and after a failure that session is closed rather than returned to the pool (`run_direct`, sqlx's own route round the `Acquire` lifetime error). Regression test with a timeout on PostgreSQL and MySQL.

## 0.7.1

### Added
- **Relational kind, stages 1, 3 and 4 of backend benchmarking** (`persistant_relational::{contract, speed, choose}`), on the same core types as kv and blob. `contract::check` decides eligibility from a leaf subset (`conformance::certify_leaves`, new; `certify` is now `certify_leaves` over every leaf). `speed` has four workloads (`speed.rel.insert`, `select_by_key`, `update`, `transaction`), each timed only on a backend that passes the leaf it depends on (`rel.values` or `rel.transaction`); the rest are excluded with the reason, never ranked. `choose` ranks by a workload within an environment and excludes by leaf or by declared durability. Relational durability is **declared and not verified** (`verified: None` for SQLite, PostgreSQL and MySQL); no power-loss test exists.
- `examples/rel_speed` and `bench/sqlx-rel-speed.tsv` (one dated run on a developer machine: Windows, PostgreSQL 16 and MySQL 8.4 in Docker Desktop, so their figures include the VM network). CI times SQLite and uploads the data; nothing compares a figure to a constant.

## 0.7.0

### Breaking
- **`RelationalBackend::begin` takes an `Isolation`** (`ReadCommitted`, the default, `RepeatableRead`, `Serializable`). Migration: pass `Isolation::ReadCommitted` (re-exported from `persistant_relational`) to every `begin()` call to get exactly what `begin()` gave before; implementers of the trait add the parameter and map the level (PostgreSQL `BEGIN ISOLATION LEVEL ..`, MySQL `SET TRANSACTION ISOLATION LEVEL ..; START TRANSACTION`; SQLite ignores it, every transaction there is `BEGIN IMMEDIATE`). `Isolation` is `non_exhaustive`: a backend that does not know a level returns `RelError::Unsupported`.

### Added
- `rel.isolation.serializable` (relational leaf 11). PostgreSQL: of two concurrent serializable transactions that each read both rows and write a different one, one is refused with a serialization failure; the control is that at read committed both commit. MySQL: a plain read in a serializable transaction locks the row (another connection's `FOR UPDATE NOWAIT` is refused, and is not at read committed or after the transaction). Known-bad control: `NoTransactions`. **Off on SQLite**, with the reason in the row: `BEGIN IMMEDIATE` holds the write lock so the probe cannot run.
- `rel.isolation.repeatable_read` now begins its transaction at that level instead of asking inside it, so it is **on for MySQL** too (it was off in 0.6.8); still off on SQLite.

## 0.6.8

### Added
- `rel.isolation.repeatable_read` (relational leaf 10): inside one transaction a row read twice reads the same and a table counted twice counts the same, though another connection committed an update and an insert in between. Known-bad control: `NoTransactions`. **Off on MySQL, honestly**: its `begin` starts READ COMMITTED (the deadlock fix of 0.6.4) and InnoDB cannot raise the level inside an open transaction; reaching it needs a level argument on `begin` (breaking, 0.7.0). PostgreSQL asks for the level with `SET TRANSACTION`.
- Not yet covered: `rel.isolation.serializable` (needs the same level argument to be probed on MySQL).

## 0.6.7

### Added
- `rel.upsert_where` (relational leaf 9): `INSERT .. ON CONFLICT (..) DO UPDATE .. WHERE ..` inserts when absent, updates only when the condition holds. Known-bad control: the same statement without the `WHERE` must fail it. **Off on MySQL and MariaDB, honestly**: they have no such clause (the MySQL matrix records `missing`). PostgreSQL and SQLite rows come from CI.

### Fixed
- Conformance harness: the `NoTransactions` known-bad control ran `SAVEPOINT` straight on the pool, which on SQLite opened a transaction on one pooled connection and never closed it, so any later leaf that wrote hit `SQLITE_BUSY`. Savepoint statements are now no-ops in that control. Latent since 0.6.5 (no later leaf wrote on SQLite until `rel.upsert_where`).

## 0.6.6

### Added
- `rel.row_lock` (relational leaf 8): a row locked `FOR UPDATE` by an open transaction cannot be locked by another connection (probed with `SKIP LOCKED`) until the transaction ends. Known-bad control: `NoTransactions`. **Off on SQLite, honestly**: it has no row locks (a write locks the whole database), so the SQLite matrix records the leaf as `missing`. PostgreSQL and MySQL rows come from CI.

## 0.6.5

### Added
- `rel.savepoint` (relational leaf 7): inside a transaction, `ROLLBACK TO SAVEPOINT` undoes the work after the savepoint, keeps the work before it, and the transaction still commits. Known-bad control: the `NoTransactions` defect must fail it. Verified locally; CI supplies the matrix rows.

## 0.6.4

### Fixed
- **`KvOnRelational::batch` on PostgreSQL and MySQL: racing committers could be handed "deadlock detected"** instead of `Ok(false)`.
  Found by the Synapse mailbox consumer check (8 threads, unseeded version key, `Require(ver, None)` first). Cause: a `Require` of an *absent*
  key locks nothing that excludes a second batch (a gap lock on MySQL, an in-flight insert on PostgreSQL), so racing batches took row locks in
  opposite orders and the server aborted one. Now every batch first locks one row of a new table `persistant_kv_batch` (created by `open`, one row,
  additive), so batches queue instead of deadlocking; SQLite already excludes. A batch the server still aborts as a deadlock or serialisation victim
  is run again (up to 16 times), since it was rolled back whole. Trade-off: batches on one database now run one at a time.

### Added
- `kv.batch_atomic.absent_race` (17th kv leaf): concurrent read-then-batch committers racing for a version key that starts absent; every batch is
  answered true or false, none gets an error, and no commit is lost. Red before the fix on PostgreSQL 16 and MySQL 8.4 (0/5 runs, "deadlock detected"),
  green after. Known-bad control: `BatchIgnoresRequire`.


## 0.6.3

### Added
- `rel.isolation.no_dirty_read` (relational leaf 6): a write inside an open transaction is invisible to
  another connection until it commits, and visible after. Known-bad control: the `NoTransactions` defect
  (statements run at once) must fail it. Verified on SQLite locally; PostgreSQL and MySQL rows come from CI.
  Not yet covered: the other `rel.isolation` levels (repeatable read, serializable).


## 0.6.2

### Fixed
- **The `kv_on_mysql_certifies_every_leaf_on` flake: found and fixed.** Reproduced on the 8th of 8
  full-suite runs (and not in 14 isolated runs, nor 6 under a 40-process CPU burn): the failing leaf was
  `kv.ordered_scan_values`, "scan with values returned keys [... s/gone ...]": the 100 ms entry was
  still listed 250 ms later. Cause: that leaf waits on the clock but was the one wall-clock leaf missing
  from the three-attempt retry list. The trigger is real and measured: the clock inside the Docker
  Desktop VM running MySQL stepped by up to about 1.2 s against the host (offset -1209..+862 ms over six
  minutes, round trips under 20 ms), so the server sometimes judges an entry unexpired after the client
  slept past its time to live. `Leaf::wall_clock` now decides the retry set and is an exhaustive match,
  so a new leaf must choose; a test shows a one-attempt clock step is retried and a real defect (which
  fails every attempt) is not hidden, and fails if the leaf is dropped from the set (mutation-checked).
  This is a property of that test environment, not of MySQL or of PersistAnt; a Linux CI runner shares
  its kernel's clock with its service containers and has not shown it.

## 0.6.1

### Added
- `persistant-relational`: `conformance::{certify, run_leaf, Leaf, Defect, Defective}`, the relational
  kind's own leaves, so it has something to measure: `rel.values` (integers, text, bytes, floats and
  NULL round-trip), `rel.transaction` (commit visible, rollback and drop-without-commit not),
  `rel.error.unique`, `rel.foreign_key`, `rel.check_constraint` (violations come back as the typed
  `RelError`, not as opaque backend text). **Known-bad controls are real:** a `Defective` wrapper makes
  the same target have no transactions, lose bytes or hide error kinds, and the two constraint leaves
  are also run on a schema created *without* the constraint, which must be caught accepting the bad
  row. **The positive control is weaker than in kv and blob** (there is no reference relational engine
  to pass against): it is only that the leaf's schema could be created on the target. Statements are
  written per dialect (a probe of the dialect, not of translation); booleans are left out because how
  a driver returns one is a documented difference.
- All five are on for PostgreSQL 16, SQLite and MySQL 8.4; the three `matrix/sqlx-*.tsv` files gain five
  rows each (21 per backend) and the matrix examples emit them.

### Fixed
- `persistant-sqlx` (PostgreSQL): a `NULL` parameter was sent with type `text`, which the server rejects
  for a `bigint`/`bytea` column (`expression is of type text`) on any pooled connection that had not
  already prepared the statement: a failure that depended on which connection the pool handed out. A
  `NULL` is now sent with an unspecified type and the server infers it. Found by `rel.values` (it first
  passed alone and failed in the matrix run); pinned by `a_null_parameter_works_on_every_pooled_connection`,
  which fails without the fix.

### Changed
- The PostgreSQL and MySQL integration tests take a lock: they share one server and the kv table's
  fixed key prefixes, so two tests certifying at once deleted each other's keys.

## 0.6.0

### Breaking (pre-1.0: the second number)
- The kind-agnostic half of benchmarking moved to `persistant-core`: `bench` (`Environment`, `Stats`,
  `Outcome`, `SpeedRow`, `SpeedTable`, `Comparison`, `compare`, the data file) and `choose`
  (`Durability`, `Declared`, `Need`, `Candidate`, `Choice`, `choose`, `LeafFailure`, `Eligibility`).
  `persistant_kv::speed` re-exports the types it had, so those paths still work. What changed shape:
  `persistant_kv::choose::Need` names leaves and the ranking workload by **id string** (build one with
  `persistant_kv::choose::need(&[Leaf], min, Workload, env)`), a `Candidate`'s eligibility is the core
  `Eligibility`/`LeafFailure` (string leaf ids), and `Why::Contract` carries `LeafFailure`s.
  `persistant_kv::speed::ParseError` is now the core `SpeedParseError` under the old name.

### Added
- `persistant-blob`: `contract::{check, evaluate}`, `speed::{run, Workload}` (write, read, stat, list,
  create_exclusive, replace_atomic, append; 4 KiB values) and `choose::{choose, candidate, need,
  declared_durability}`: stages 1, 3 and 4 for the blob kind, on the shared core types. Only a backend
  that passes the leaf a workload needs is timed; the rest are listed as excluded. **Blob durability is
  declared and not verified at all** (`verified: None`): the kv process-kill test exercises the same
  services through `KvOnBlob`, but there is no blob-level one, and there is no power-loss test.
- `persistant-blob`: `conformance::certify_leaves` (certify a chosen set of leaves, controls included),
  as kv already had.
- `persistant-opendal --example speed` also times the blob kind on the memory and fs services; a test
  runs the blob contract, speed and `choose` together over real OpenDAL services (and allows for a
  case-insensitive filesystem excluding the fs service, as the contract intends).
- Not covered, stated: the relational kind (no leaves of its own yet: nothing to measure, owner the
  PersistAnt lane), blob concurrency in speed, and value sizes other than 4 KiB.

## 0.5.8

### Added
- `persistant-kv`: `durability::{certify_process, verify, child_loop, maybe_run_child, cleanup}` and the
  leaf `kv.durability.process`: a writer process is killed hard after it has acknowledged writes, the
  store is opened again, and every acknowledged key must be there. **Known-bad control:** the same child
  in `AckFirst` mode acknowledges before writing and must be caught losing keys; the leaf is recorded on
  only if the honest run lost nothing *and* the lying run was caught. Verified now: SQLite (file),
  OpenDAL fs, PostgreSQL and MySQL (a killed *client*; the server outliving it). **A memory store
  fails it, as it must** (SQLite `:memory:` and the OpenDAL memory service are in the tests as the
  harness's own negative control).
- `choose::Declared::verified`: the highest class a test has checked. The log line for a ranked
  backend now says `verified: up to process by kv.durability.process` or `verified: no`. **`Machine`
  (power loss, an OS crash) is still only declared** for PostgreSQL and MySQL: a process kill leaves
  the OS and its caches intact, and a test of the rest needs a VM hard reset. A test asserts nothing
  is marked verified above `Process`.
- Harness tests (`harness = false`, the binary re-runs itself as the writer): `durability_sqlite`,
  `durability_fs` (OpenDAL), `durability_postgres`, `durability_mysql`; the last two run in the CI jobs
  that provide the server.
- Not covered, stated: the `Machine` class, durability of the blob kind, and a crash inside a `batch`.

## 0.5.7

### Changed
- `ROADMAP.md`: status of the benchmarking row (kv: all four stages) and the queued items in order
  (durability verification, `choose` for blob and relational, the Synapse mailbox consumer check).
  No code change.

## 0.5.6

### Added
- `persistant-kv`: `choose::{choose, candidate, Need, Candidate, Choice, Entry, Durability,
  declared_durability}`, benchmarking stage 4: "best backend for X". The consumer states the contract
  leaves it needs, the minimum durability class (`Volatile` < `Process` < `Machine`), the one workload
  to rank by and the environment the ranking is for. The answer is the eligible backends fastest
  first, each with the measurement it was ranked on (date, image digest, re-run command) and its
  declared durability; the eligible ones with no measurement in that environment (listed, not
  hidden); and every excluded backend with its reason. Nothing eligible is `Err(NoneEligible)` with
  the exclusions: no silent fallback. `Choice::log_lines` is the decision as lines to log.
- **Durability is declared, not verified.** `declared_durability` is a table of what the backends
  document (PostgreSQL and MySQL defaults: `Machine`; SQLite file and OpenDAL fs: `Process`; memory:
  `Volatile`), each with its basis. There is no power-loss test yet (`blob.durable` is not built); a
  backend with no entry is excluded as unknown once the need asks for more than `Volatile`.
- Not covered, stated: ranking by more than one workload, concurrency-aware ranking, durability
  verification, and the blob and relational kinds (no `choose` for them yet).

## 0.5.5

### Added
- `persistant-kv`: `speed::{run, Workload, Environment, SpeedRow, SpeedTable, compare}`, benchmarking
  stage 3. Seven workloads (put, get, put_if_absent, compare_and_swap, batch, ordered_scan,
  ordered_scan_values) timed per operation in nanoseconds (nearest-rank p50/p95/p99, max). **Only a
  backend that passes the contract leaf the workload needs is timed**; the rest get an `excluded` row
  with the reason and are never ranked. Every row carries its `Environment` (CPU model and cores, OS,
  architecture, date, the server image digest when there is one) and the command that re-runs it;
  `compare` orders backends only within one environment, so a ranking never crosses machines. Results
  are a tab-separated data file that round-trips.
- Examples: `persistant-opendal --example speed` (MemoryKv, KvOnBlob over memory and fs),
  `persistant-sqlx --example speed` (SQLite; PostgreSQL and MySQL when their URLs are set),
  `persistant-kv --example speed_report` (prints per workload and environment, from the files).
- `bench/`: a first dated run on one machine (a Windows desktop; PostgreSQL and MySQL in Docker
  Desktop containers, so their round trip includes the VM). CI runs the same examples on its runner,
  uploads the files as artifacts and prints the report; nothing compares a figure to a constant.
- Not covered, stated: concurrency (every workload is one caller at a time), value sizes other than
  256 bytes, warm-up beyond the first operations, the lock and relational kinds (no leaves of their own
  yet: nothing to measure, owner PersistAnt lane), and the "best backend for X" API (stage 4).

## 0.5.4

### Added
- `persistant-blob`: `stats::{measure, LeafStats, Instrumented, OpCount}`, benchmarking stage 2 for the blob
  kind (same shape as `persistant_kv::stats`): each leaf run `runs` times with one attempt each, counted
  as passed / wrong / errored, with per-operation calls and errors by kind. Exact only if every run
  passed. Test over the OpenDAL memory service: the concurrency leaves it offers are exact on five
  runs; the append leaves it does not offer fail every run as `Unsupported`, not as a contract break.


## 0.5.3

### Changed
- `kv.ttl` runs with a 1000 ms time to live and a 1200 ms sleep (was 300/450). On a shared CI runner
  the 300 ms window was missed once by a correct backend (SQLite, 2026-10-16, passed on rerun). The
  window is wall-clock time on a loaded machine: a limit of the method, not a verdict on the
  backend, and now said so in `conformance`'s docs. The `kv.ttl` row is re-keyed in all four
  `matrix/*.tsv` files (metadata only; every row stays on).

## 0.5.2

### Added
- `persistant-kv`: `stats::{measure, LeafStats, Instrumented, OpCount}` and `conformance::run_leaf_once`:
  benchmarking stage 2 (ROADMAP.md). `measure` runs each leaf `runs` times, one attempt each (no retry), and
  reports passed / wrong / errored with the first failure; `Instrumented` counts per-operation calls and
  errors by kind. A leaf is exact only if every run passed; a fraction is never rounded up. No timing.
- Tests: on SQLite, PostgreSQL and MySQL the six sampled-concurrency leaves must be exact on five
  consecutive runs (real-time leaves are left out: a stalled CI machine would fail them for the wrong
  reason).

## 0.5.1

### Added
- `persistant-sqlx` (feature `mysql`): `MysqlBackend` (`connect`, `connect_secret`, `from_pool`);
  the dialect is read from the server (`MySql` or `MariaDb`). Transactions run at `READ COMMITTED`
  (under InnoDB's default REPEATABLE READ, concurrent insert-if-absent deadlocks on gap locks: the
  suite found it). Errors classified from MySQL error numbers. TLS policy is the URL's `ssl-mode`
  for now, not typed.
- `persistant-kv`: `KvOnRelational` over MySQL 8.4 through UniSQL 0.24.7. Keys are
  `VARBINARY(1024)` (bytewise; a longer key is rejected by the server), values `LONGBLOB`. A
  conditional insert-if-absent is two statements there (`claim_two_step`): sqlx connects with
  `CLIENT_FOUND_ROWS`, under which an upsert that changed nothing reports the same count as an
  insert (measured; `ROW_COUNT()` follows the same flag), so no single upsert can say whether it
  stored. Allowances: `LenientCast` and `UpsertAnyUniqueKey`; UniSQL's `UpsertWhereAsIf` is not used.
- `matrix/sqlx-mysql.tsv` and a CI job (MySQL 8.4 service container pinned by digest, read from the
  registry 2026-10-16) that regenerates and compares it: all 16 leaves certified, controls included.
- Not covered, stated: MariaDB (the dialect is detected, KvOnRelational refuses it), a typed TLS
  policy, keys over 1024 bytes.

## 0.5.0

### Added
- `persistant-sqlx` (feature `sqlite`, bundled library): `SqliteBackend` (`open(path)` / `from_pool`),
  WAL, a bounded wait for the write lock, write transactions as `BEGIN IMMEDIATE`, errors classified
  from SQLite's extended result codes. No server, so its tests cannot skip.
- `persistant-kv`: `KvOnRelational` over SQLite. The statements are still written once, in PostgreSQL
  SQL, and now translated by UniSQL 0.24.7 (`unisql`, from crates.io); PostgreSQL is passed through
  unchanged. Allowances granted, each with its reason in `translate.rs`: `LenientCast`,
  `ClockIsStatementStart` (SQLite reads the clock once per statement), `UpsertAnyUniqueKey`. The
  table definition is per dialect (DDL is outside UniSQL's IR). `SELECT ... FOR UPDATE` is dropped
  on SQLite, whose write transaction is already exclusive. SQLite older than 3.42 is refused
  (`unixepoch('now','subsec')`).
- `matrix/sqlx-sqlite.tsv` and a CI job that regenerates and compares it: all 16 kv/lock leaves
  certified on SQLite, controls included.
- **Breaking (pre-1.0 minor): the minimum Rust version is 1.94 for every crate** (was 1.91; UniSQL
  0.24 needs 1.94). CireSnave permitted raising it, 2026-10-08.
- Not covered, stated: MySQL/MariaDB (next), a shared in-memory SQLite database across connections
  (use a file, or a one-connection pool), crash safety of SQLite itself.

## 0.4.35

### Added
- `persistant-kv`: leaf `kv.batch_atomic.optimistic_sequence` (the Synapse mailbox pattern: read, yield,
  `batch([Require(read value), Put])`, retry on refusal). Callers must each get a distinct number and the
  counter must end at the number of increments. Known-bad controls: `BatchIgnoresRequire` and
  `BatchNotAtomic` (Synapse measured 74 duplicates of 100 without the `Require`s). `KvOnBlob` is
  `Missing`. Certified matrix rows 15 -> 16.


## 0.4.34

### Added
- `persistant-kv`: `contract::{check, evaluate, Eligibility, Exclusion}` and `conformance::certify_leaves`:
  backend benchmarking stage 1 (ROADMAP.md). A consumer names the leaves it needs; a backend that does
  not pass every one is `Excluded` with the reason per leaf (`Missing`, `Wrong`, `Untested`), never ranked
  slower. A required leaf with no test is excluded as `Untested`. Tests: correct backend eligible;
  `KvOnBlob` excluded as `Missing` for batch; a defective `MemoryKv` excluded as `Wrong`.

## 0.4.33

### Added
- `ROADMAP.md`: the backend benchmarking and ranking row (contract suite, statistics, speed, ranked
  `best backend for X` with evidence) and the SQLite/MySQL row. No code change.


## 0.4.32

### Added
- `persistant-kv`: `BatchOp::{Put { key, value, ttl }, Delete { key }, Require { key, expected }}`
  and `KvBackend::batch(&[BatchOp]) -> Result<bool>`: all-or-nothing. `Ok(false)` means a `Require`
  precondition was unmet and nothing changed. Also `ordered_scan_values`. Implemented by `MemoryKv`
  and `KvOnRelational` (PostgreSQL). `KvOnBlob` does not offer `batch`.
- Three conformance leaves: `kv.batch_atomic.rollback`, `kv.batch_atomic.concurrent_read`,
  `kv.ordered_scan_values`. Certified matrix rows 12 -> 15.
- Not covered, stated: the full `kv.batch_atomic` crash leaf stays off.

## 0.4.31

### Added
- `persistant-sqlx`: `TlsPolicy` (`Disable`, `Prefer`, `Require`, `VerifyCa`, `VerifyFull`, the last
  two with an optional root certificate file) and `ConnectOptions { tls, max_connections,
  acquire_timeout }`; `PgBackend::connect_with(&ConnectionSecret, &ConnectOptions)`. The policy
  **overrides** the URL's `sslmode`, so a connection string cannot weaken it. The default is
  `Require` and the default acquire timeout is bounded (10 s), so a saturated pool is an error, not
  a hang. `PgBackend::connection_is_encrypted()` asks the *server* (`pg_stat_ssl`).
- Tests against a real PostgreSQL with `ssl = on` (private CA, CA:FALSE leaf for `localhost`; a CA
  certificate presented as the server certificate is rejected by rustls as `CaUsedAsEndEntity`,
  which the first attempt hit): Require encrypts and the server agrees; Disable is plain (control
  for the probe); Require against a server without TLS fails while Prefer connects unencrypted;
  the policy overrides `sslmode=disable` in the URL; VerifyFull refuses an untrusted certificate and
  accepts the trusted one; an exhausted pool errors after its bound.
- `.github/scripts/postgres-tls.sh` and a CI step starting that server (pinned image, same waiver
  reason as the plain service container).
- Not covered, stated: client certificates (mTLS), certificate revocation, TLS to SQLite (n/a).

## 0.4.30

### Added
- `persistant-sqlx`: `PgBackend::migrate(&[Migration])` and `applied_versions()`: ordered,
  checksummed, per-migration-transaction schema migrations that **keep sqlx's own ledger**
  (`_sqlx_migrations`, written by sqlx's `Migrator`, SHA-384 of the text), so `sqlx migrate run`
  and `sqlx::migrate!` read the same table and Humboldt's version-and-checksum comparison keeps
  working (DESIGN-KINDS §5). Typed outcomes `MigrateError::{ChecksumMismatch, NewerThanProgram,
  Dirty, Failed}` and a `MigrateReport` of what was applied. Tests against a real PostgreSQL, in
  their own schema each: apply in order and re-run applies nothing, add a version to an existing
  ledger, an edited applied migration is refused, a database newer than the program is refused, a
  failing migration rolls back and names its version and error class, and the ledger's columns and
  checksums are sqlx's (SHA-384, computed independently in the test).
- sqlx feature `migrate` enabled; dev-dependency `sha2` for that independent check.

## 0.4.29

### Added
- `persistant-relational`: `ConnectionSecret` (an environment variable, a file, or a literal) and
  `Redacted`. A connection string is a reference or a value that prints as `<redacted>`; `Debug`
  never shows it and resolution errors name the variable or file, never a value (DESIGN-KINDS §5,
  "secret-handle connection config"). The text comes out only through `Redacted::expose`.
- `persistant-sqlx`: `PgBackend::connect_secret`. `connect(&str)` stays and its doc points at it.
  A test connects through a literal secret and asserts that neither the secret nor the backend
  prints the password.

## 0.4.28

### Added
- D7 option A (PM ruling 2026-10-14): `persistant` re-exports the new crates behind opt-in features,
  **off by default and additive**. `Store`, `Config`, `Need`, `Error` and the blocking facade are
  untouched. Features and modules: `core` as `persistant::capability`, `blob` as `persistant::blob`,
  `kv` as `persistant::kv`, `relational` as `persistant::relational`, `opendal-driver` as
  `persistant::opendal_driver`, `sqlx-driver` as `persistant::sqlx_driver` (needs Rust 1.94; the rest
  build on 1.91). `persistant-opendal` joins `[workspace.dependencies]`.
- `tests/reexports.rs` exercises each re-export under its feature; CI runs it with `--all-features`.
- `deny.toml`: allow `CDLA-Permissive-2.0`, the licence of `webpki-roots` (Mozilla's CA bundle as
  data) that sqlx pulls through `tls-rustls-ring-webpki`. A policy call for the PM at the gate: the
  alternative is sqlx's `tls-rustls-ring-native-roots` (system roots, no webpki-roots).

## 0.4.27

### Added
- `persistant-opendal::crash`: the crash half of `blob.replace_atomic` ("a crash leaves the whole
  old value or the whole new one"), decided by killing a process mid-replace. A host binary re-runs
  itself as the child (`PERSISTANT_CRASH_CHILD`); the parent kills it hard 12 times at varied delays
  and requires the key to hold the whole `A...` or the whole `B...` 16 MiB value. Controls: a std
  write-then-rename passes (positive), a slow in-place truncate-and-write is found torn
  (known-bad). Not covered, stated: power loss (`blob.durable`), since a process kill leaves the
  page cache intact.
- Findings recorded in `matrix/opendal.tsv`: `blob.replace_atomic` is **on** for `opendal-fs` with
  `atomic_write_dir`, and **missing** without it (the driver refuses: it writes in place).
- This is the prerequisite `docs/FACADE-MIGRATION.md` named for any matrix-gated `AtomicReplace`.
- `persistant-opendal` gains a normal dependency on `tokio` (feature `rt`), for the child's runtime.

## 0.4.26

### Changed
- `docs/FACADE-MIGRATION.md`, docs only, no code: a design note on moving the `persistant` facade
  onto the new crates. Gap table, the finding that a matrix-gated `AtomicReplace` needs a crash test
  nobody has written, three options, a recommendation (additive re-exports now; a crash test next;
  a breaking 0.5.0 only after it) and one decision (D7) for the PM and CireSnave.

## 0.4.25

### Changed
- `docs/DESIGN-KINDS.md`, docs only, no code: D4, D5 and D6 recorded as ruled/done; a status section
  (section 11) says what was built, nine things building found (each asserted in a test) and what
  is not built (SQLite/MySQL until UniSQL is published, migrations, TLS/secret handles, crash and
  power-cut tests, consumer migration); the opening no longer claims "no code".

## 0.4.24

### Added
- `persistant-kv`: `KvBackend::ttl_remaining` and `purge_expired` (default `Unsupported`), asked for
  by the auth-framework lane (`get_kv_ttl`, `cleanup_expired`; ADR-011). Certified leaves
  `kv.ttl_remaining` (a 10 s entry reports 0 < d <= 10 s, falling; none for no ttl, absent or
  expired) and `kv.purge_expired` (expired entries counted and gone, live ones and timed ones
  untouched). Known-bad: `TtlRemainingIsConstant`, `PurgeRemovesLive`.
  `KvOnRelational` gives both (`expires_ms - now`; one `DELETE`); `KvOnBlob` gives `ttl_remaining`
  but not `purge_expired` (deleting an expired entry races a concurrent put and a blob store has no
  compare-and-delete). Memory gives both.
- `persistant-core` vocabulary: `kv.purge_expired`.

### Changed
- `persistant-kv` conformance: the wall-clock leaves (`kv.ttl`, `kv.ttl_remaining`,
  `kv.purge_expired`, `lock.lease`, `kv.prefix_list`) get three attempts, so a stalled machine
  cannot turn a correct backend off; a defective backend fails every attempt.
- Recorded matrices regenerated for the two new leaves.

## 0.4.23

### Added
- `matrix/opendal.tsv` and `matrix/sqlx-postgres.tsv`: the recorded results of the certification
  (68 and 10 rows), written by `cargo run -p persistant-opendal --example matrix` and
  `cargo run -p persistant-sqlx --example matrix` (the second needs a server). Each row names its
  test and its environment (`os`, `arch`); there is no clock field, the commit date is the date.
  CI regenerates both on Linux and fails if they differ, so a backend or crate bump that changes
  what is certified shows up in review. The sqlx matrix is checked by the `relational` job against
  its pinned PostgreSQL.
- Tests that read the checked-in files through `persistant_core::Matrix` and ask the gate's
  question (`create_exclusive` on fs with and without `atomic_write_dir`; an uncertified version and
  an untested leaf are off).

### Changed
- `KvOnBlob` and `KvOnRelational` report their version as `<major>.<minor>+<backend version>`, so a
  patch release does not re-key every recorded row (pre-1.0 the second number is the major).

## 0.4.22

### Added
- Member crate `persistant-relational` (name held at 0.0.0; not published by this change): the small
  `RelationalBackend` / `RelationalTx` trait (execute, query, begin; dialect and server version),
  portable `Value` / `Row`, and `RelError` with typed classification (unique, foreign key, check,
  serialization, deadlock, unavailable, unsupported). No driver.
- Member crate `persistant-sqlx` (name held at 0.0.0; not published by this change): `PgBackend` over
  sqlx 0.9 (`rust-version = "1.94"`, only this crate), SQLSTATE classification, transactions that
  roll back on drop, and the concrete `PgPool` through `PgBackend::pool` for `sqlx::query!`.
- `persistant-kv`: `KvOnRelational<R>`, the KV kind native on a relational backend (D1, C+).
  PostgreSQL SQL, `BYTEA` keys (bytewise order, never collation), server-clock expiry, `ON CONFLICT`
  put_if_absent that reclaims an expired row, compare-and-swap and compare-and-delete as single
  statements. Certified against a real PostgreSQL 16.15: **all ten kv/lock leaves on**, including
  `lock.lease`, `kv.compare_and_swap` and `kv.compare_and_delete`. Any other dialect is refused
  until a translator is a published dependency.
- New known-bad control `ScanIsCaseInsensitive` (the collation trap) and two seed keys, `a/a` and
  `a/B`, which a case-insensitive or locale order puts the wrong way round.
- Finding, from the first Windows CI run of the above: **OpenDAL `fs` on a case-insensitive
  filesystem (Windows, default macOS) treats keys that differ only in letter case as one key**
  (and a file `a/B` collides with a directory `a/b`). `blob.read` and `kv.get` now include a
  case-distinct-keys check (known-bad control `KeysFoldCase` in both memory backends); on such a
  filesystem both are off with reason `wrong`, and the opendal tests probe the filesystem rather
  than assume the OS. The seed key `a/b/c` is now `a/c/d` so the harness does not itself provoke a
  file/directory clash.
- CI: a `relational` job runs the sqlx tests against a PostgreSQL 16 service container pinned by
  digest (`PERSISTANT_REQUIRE_DATABASE=1`, so a missing server fails instead of skipping), and an
  `msrv-sqlx` job; the workspace MSRV job excludes `persistant-sqlx`.

## 0.4.21

### Changed
- `persistant-kv` **(behaviour change, pre-publish)**: `KvOnBlob::new` is strict: `put` needs the
  blob store's `replace_atomic` and is refused where it has none, instead of silently writing in
  place. `KvOnBlob::with_in_place_put` opts in explicitly; `KvOnBlob::config()` reports
  `put_mode=atomic|in_place` so a row is recorded under the mode. Its backend name is now
  `kv-on-blob:<blob backend>` and its version `<crate>+<blob version>`, so rows for different
  blob stores do not collide.

### Added
- `persistant-opendal` tests run `KvOnBlob` over the real `fs` (three configurations) and `memory`
  services. Findings, asserted: fs without `atomic_write_dir`, strict, gives no `kv.put` and only
  the write-once `kv.put_if_absent` (every other leaf test starts by putting); with `with_in_place_put` it gives get/put/delete/ttl/put_if_absent/prefix_list/
  ordered_scan; fs with `atomic_write_dir` gives atomic put but not `kv.put_if_absent`; memory gives
  all but the compare-and-swap family. A strict `KvOnBlob` over fs gives `put` or `put_if_absent`,
  never both (README 0.4.7).

## 0.4.20

### Added
- `persistant-opendal`: `ProcessLock` (`lock.process`), an operating-system advisory file lock
  (`std::fs::File::try_lock`, std only), local only, released by the OS when its holder dies. The
  deciding test runs a child process (this test binary), locks in it, kills it hard and checks the
  lock is free; the known-bad control shows a marker file still excludes everyone after the same
  kill. It does not produce a matrix row from the library, because the child must be the host's own
  executable.

## 0.4.19

### Added
- `persistant-kv`: `KvBackend::compare_and_swap` and `compare_and_delete` (default `Unsupported`),
  `Lease` (`lock.lease`: acquire = `put_if_absent` with a time to live, renew = compare-and-swap,
  release = compare-and-delete; no approximation on a backend lacking them), and contract tests for
  `kv.compare_and_swap`, `kv.compare_and_delete` and `lock.lease` (free, held, renew, release,
  expiry and reclaim, a former owner cannot renew or release the new owner's lease, 16 concurrent
  reclaimers x 5 rounds; parameters in the row). Known-bad controls: `CasIgnoresExpected`,
  `CasNotAtomic`, `CadIgnoresExpected`, `CadNotAtomic`, plus `PutIfAbsentNotExclusive` for the lease.
- `persistant-core` vocabulary: `kv.compare_and_delete`.
- `put_if_absent` documents that an expired entry counts as absent.
- `KvOnBlob` offers none of the three: it has no compare-and-delete, so they are off (`missing`).

## 0.4.18

### Added
- Member crate `persistant-kv` (name held at 0.0.0 on crates.io; not published by this change):
  - `KvBackend` (get, put with optional time to live, delete; optional put_if_absent, prefix_list,
    ordered_scan, default `Unsupported`), `MemoryKv` with injectable defects, and
    `conformance::certify` for `kv.get`, `kv.put`, `kv.delete`, `kv.ttl` (real time: 300 ms window,
    450 ms sleep, expired entries invisible to get and listing), `kv.put_if_absent` (16 x 20
    sampled), `kv.prefix_list` (literal prefix incl. `%` and `[`, paging, expired absent) and
    `kv.ordered_scan` (bytewise order). Each leaf is on only with the target passing, the positive
    control passing and every known-bad control failing.
  - `KvOnBlob<B: BlobBackend>`, a wrapper type (not a blanket impl) storing a version/expiry
    envelope under `kv/<key>`. `put_if_absent` needs `blob.create_exclusive` and refuses a time to
    live and the reclaim of an expired entry (that needs compare-and-delete). Not offered:
    `compare_and_swap`, `take`, `batch_atomic`, `ttl_remaining`, `count`.
- `persistant-blob`: `concurrency` module (`Task`, `join_all`, `yield_now`), shared with the kv tests.

## 0.4.17

### Added
- `persistant-blob`: `BlobBackend::append` (default `Unsupported`) and the contract tests for
  `blob.append` (call order) and the new leaf `blob.append.concurrent_whole` (16 appenders x 10
  records of 64 bytes: every record whole, exactly once, none interleaved; parameters recorded in the
  row). Known-bad controls: `AppendOverwrites`, `AppendTearsRecords`.
- `persistant-core` vocabulary: `blob.append.concurrent_whole`.
- `persistant-opendal`: `append` through OpenDAL's append write. Findings asserted in tests: `fs` gives
  both leaves; the `memory` service does not support append (off, `missing`).

## 0.4.16

### Added
- `persistant-blob`: `BlobBackend::create_exclusive` and `replace_atomic` (default: `BlobError::Unsupported`,
  a new variant), the contract tests for `blob.create_exclusive` and the new leaf
  `blob.replace_atomic.concurrent_read` (a reader sees only whole old or whole new values), run by
  sampled concurrency with the trial parameters (`contenders=16;rounds=20`, `readers=4;replaces=40`)
  recorded in the row, and the defects `CreateNotExclusive` and `ReplaceTearsReads` as known-bad controls.
- `persistant-core` vocabulary: `blob.replace_atomic.concurrent_read`. `blob.replace_atomic` (which
  also requires crash safety) has no test yet and stays off.
- `persistant-opendal`: `create_exclusive` and `replace_atomic`. Findings, asserted in tests: `fs`
  without `atomic_write_dir` creates exclusively and does not replace atomically; `fs` with it replaces
  atomically and cannot create exclusively (the driver says `Unsupported`, README 0.4.7); `memory` gives both.

## 0.4.15

### Added
- Member crate `persistant-opendal` (name held at 0.0.0 on crates.io; not published by this change):
  `OpendalBlob` implements `persistant_blob::BlobBackend` for OpenDAL's `fs` and `memory` services,
  with no OpenDAL type in its public API. Rows are recorded under the fact `atomic_write_dir=set|unset`.
  `list` is emulated by a directory scan, as in `persistant::Store`.
- Tests run `conformance::certify` against real `fs` (with and without `atomic_write_dir`) and `memory`
  and a root that cannot hold keys (control: every leaf off, reason `missing`).

### Changed
- `persistant-blob` conformance: the literal-prefix test uses `%` and `[` (valid in a Windows file name)
  instead of `*`; the `ListPrefixIsGlob` defect is now `ListPrefixIsPattern`.
- The `persistant` crate is unchanged and does not yet use these crates.

## 0.4.14

### Added
- Member crate `persistant-blob` (name held at 0.0.0 on crates.io; not published by this change):
  the `BlobBackend` trait (read, write, delete, stat, list), `MemoryBlob` with injectable `Defect`s,
  and `conformance::certify`, which runs the contract tests for `blob.read`, `blob.write`,
  `blob.delete`, `blob.stat` and `blob.list` and returns matrix rows. A leaf is on only when the target
  passed, the reference backend passed (positive control) and every defect failed (known-bad control).
  Leaves needing concurrency, a crash or a power cut have no test yet and stay off.
- `persistant_core::Matrix::from_rows`.
- The `persistant` crate is unchanged; it does not yet implement `BlobBackend`.

## 0.4.13

### Added
- Workspace. New member crate `persistant-core` (the name is held on crates.io at 0.0.0; this version
  is not published by this change): `CapabilityId`, `Config` (`k=v;k=v`), `Row`/`Matrix` (the
  `docs/DESIGN-KINDS.md` section 2.4 matrix file: read, write, merge, and the gate's lookup where an
  unknown version, an unreadable config or no row is off and a matching `no` wins), `Verdict` (the four
  test outcomes; an `on` row needs both the positive and the known-bad control), and a seed vocabulary
  with a written contract per id, all off until tested. No I/O, no third-party dependencies.
- CI runs `--workspace`; the licence-gate floor is 18.

### Changed
- The `persistant` crate is unchanged in API and behaviour; its version now comes from
  `[workspace.package]`.

## 0.4.12

### Changed
- `docs/DESIGN-KINDS.md`, docs only: D1 recorded as ruled (C+, board 181, CireSnave 2026-10-14); adds the
  `kv.prefix_list` and `kv.prefix_list.exactly_once` leaves agreed with the auth-framework lane. No code
  or behaviour change.

## 0.4.11

### Changed
- Add `.github/CODEOWNERS` (`* @ciresnave`), the portfolio owner rule WSP-001. No code or behaviour change.

## 0.4.10

### Changed
- `docs/DESIGN-KINDS.md` revised, docs only, no code: a capability is a boolean that is off until an
  automated test passes (no declared/emulated/conditional status); the vocabulary is named by
  feature-space coverage rather than consumer demand; the matrix row schema (with `config`) and the
  trait / adapter / driver crate plan (`persistant-core`, `-blob`, `-relational`, `-kv`, `-opendal`,
  `-sqlx`) are written down; open decisions D2, D3 and D6 reworded.
- README: states the versions crates.io lists (0.4.1, 0.4.4, 0.4.8, 0.4.9 at 2026-10-13).

## 0.4.9

### Added
- `Error::Reentrant` (the enum is `#[non_exhaustive]`, so this is additive): a `blocking::Store` call
  made from a thread that is a blocking worker is refused instead of waiting on its own reply.
  Before, such a call parked the worker's only thread and deadlocked. No public API of this crate runs
  caller code on a worker, so this guards an invariant; it was found by audit, not reported in use.
  Also: dropping a worker from its own thread no longer tries to join itself.

## 0.4.8

### Changed
- `docs/DESIGN-KINDS.md`: design for PersistAnt as the one persistence layer for every kind, relational
  included (consumer inventory, one capability vocabulary, crate hierarchy, relational API options,
  adoption order, non-goals). Not shipped in the package; no code changes.
- README: the "no SQL" scope line is now "no SQL yet" with a pointer to the design, and states which
  versions crates.io holds (0.4.1 and 0.4.4 at 2026-10-11).

## 0.4.7

### Changed
- Docs only: the README says that `fs` cannot give atomic replace and exclusive create together.

## 0.4.6

### Added
- `Store::stat(key) -> Entry { key, len, modified }`; an absent key or a directory is `Error::NotFound`.
  Needs `Need::Stat`. `modified` is `Option`: `None` is unknown.
- `Store::list(prefix, after, limit) -> Page { entries, next }`, sorted by key, at most `limit` entries
  (`NonZeroUsize`), `next` is the cursor to pass as `after`. Needs `Need::List` and `Need::Stat`.
  **Emulated**: the prefix is a string prefix; the directory part is scanned and filtered, so memory is
  bounded by `limit` but each page rescans the tree.
- `Store::create_if_absent(key, bytes)`; `Error::AlreadyExists(key)` when the key has a value. Needs
  `Need::Write` and `Need::CreateIfAbsent`. Native, never emulated: `fs` with `atomic_write_dir` set is
  refused at open (OpenDAL checks then renames there, so it is not exclusive).
- The same three operations on `blocking::Store`; `Entry` and `Page` exported.
- Dependency: `futures-util` (already in the tree through OpenDAL), to read OpenDAL's lister.

## 0.4.5

### Changed
- CI only: every third-party GitHub Action is pinned to a full commit SHA read from upstream
  (the ref is kept as a comment). No crate change.

## 0.4.4

### Added
- `Error::NotFound(key)`: `Store::read` (and the blocking facade) of a key with no value now returns
  it instead of `Error::Backend(String)`, so a caller can tell an absent key from a disk error
  without matching message text. `Error` is `#[non_exhaustive]`, so this is additive, but code that
  matched `Backend` for a missing key must now match `NotFound` (closes #7).

## 0.4.3

Fixes from the independent retrospective review of PRs 2 and 3.

### Fixed
- `Needs::with` no longer records a need twice, so a refusal lists each missing need once.
- The fault-injecting fake now also faults `begin_replace` (previously only `replace`); an
  interrupted piece-wise replace half-writes each piece and fails at `commit`.
- `Faults::interrupt_writes_after` writes half rounded up, so a one-byte value is still a partial
  write; if the partial write itself fails the error is `Error::Injected`, not `Error::Backend`.
- An upgraded record that does not fit the current type is `Error::UpgradeFailed`, not `Corrupt`.

### Added
- `Error::UpgradeFailed` (`Error` is `#[non_exhaustive]`, so this is additive).
- Test: an interrupted replace leaves the old value on `memory`, which `AtomicReplace` acceptance relies on.

### Changed
- Docs: what `Faults` counts (attempts, not successes), that nested `Config::Faulty` keeps only the outermost.

## 0.4.2

### Fixed
- `blocking::Store`: an operation that panicked was reported as `Error::Backend("worker failed before
  replying")` with the panic lost. It is now `Error::Panicked(message)` and the store keeps working.

### Added
- `Error::Panicked` (`Error` is `#[non_exhaustive]`, so this is additive).

### Changed
- Crate description now mentions the blocking facade (a published description changes only with a new
  version). Docs: dropping a `blocking::Store` waits without a timeout for in-flight operations;
  the README cost numbers name the commit they were taken at.

## 0.4.1

### Changed
- Packaging only, no code change: an explicit `include` list so the published crate holds the source,
  tests, example, licences, README, CHANGELOG and SECURITY.md; `SECURITY.md` added (GitHub private
  vulnerability reporting).

## 0.4.0 (internal, never published)

### Added
- `persistant::blocking::Store`: the same operations for synchronous callers, on a private worker
  thread (safe inside any tokio runtime, from many threads). Tests include calls from inside current-thread
  and multi-thread runtimes. OpenDAL's own blocking operator was evaluated and rejected (see rustdoc).
- `examples/blocking_cost.rs`: per-call cost against `std::fs`.

## 0.3.0 (internal, never published)

### Added
- Typed records: `Record` trait (`KIND`, `SCHEMA`, `upgrade`), `Store::put_record` / `get_record`
  (JSON envelope `{kind, schema, data}`; newer schema, other kind and corrupt bytes are typed errors;
  older schema goes through `upgrade`), `Store::delete`.
- Fault-injecting fake: `Config::Faulty` with `Faults::{none, fail_writes_after, interrupt_writes_after}`.
  Wrappers (`Faulty`, `Masked`) nest.
- README usage example, compiled as a doctest.
- New errors: `Corrupt`, `Encode`, `KindMismatch`, `SchemaUnsupported`, `Injected`.

## 0.2.0 (internal, never published)

### Added
- `Store::open(config, needs)`: declare the guarantees a program needs (`Need`: read, write, delete,
  stat, list, create-if-absent, atomic replace, max value size); a backend that cannot give them is
  refused with `Error::Refused`, naming every unmet need. No silent downgrade.
- Atomic replace (`Store::replace`, `Store::begin_replace`) on the `fs` and `memory` backends. `fs`
  is accepted for `AtomicReplace` only when `atomic_write_dir` is configured (OpenDAL writes straight
  to the target otherwise); using replace without declaring it is `Error::NotDeclared`.
- `Config::Masked`: a capability-masking test fake.
- Depends on `opendal` 0.59 (`services-fs` only, default features off).

## 0.1.0 (internal, never published)

### Added
- Repository skeleton, CI (fmt, clippy, tests on ubuntu and windows; MSRV; cargo-deny; licence-header
  check), `MIT OR Apache-2.0` licence files. No storage API yet.
