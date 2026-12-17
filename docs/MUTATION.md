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

## persistant-migrate: 87 mutants, 9 missed, 69 caught, 9 unviable

All nine killed: `snapshot_from_files` newline joining (`tests/cli_from_files.rs`), the exit codes 3 to 7 and
both PostgreSQL URL spellings (`main.rs` tests), and the snapshot-only flags refused for the other
subcommands (`tests/cli_basics.rs`).

## persistant-c: not measurable by `cargo mutants`

A run over `persistant-c` with `--all-features` caught 0 of the first 40 mutants it tested (the rest was stopped,
with the same result expected): the crate is a `cdylib` with `test = false`, and the only `cargo test` over it
(`tests/header_matches_library.rs`, `tests/header_ownership.rs`) reads the header and the source as text. What checks the
behaviour is `tests/smoke.c` and `tests/rel.c` (compiled with sanitizers in the `C binding` CI job) and
`scripts/wrapper-check` (Go and .NET callers); `cargo mutants` runs none of them, and this machine has no C compiler.
Every mutant in `lib.rs` and `rel.rs` therefore survives here and says nothing. To measure the crate, the C and wrapper
programs would have to be the test command (`cargo mutants --test-tool`-style wrapper script) on a host with a C compiler.
