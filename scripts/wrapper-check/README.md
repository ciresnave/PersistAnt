# Go and .NET callers of persistant-c

`python scripts/wrapper-check/run.py <path to persistant_c.dll>` (build it first: `cargo build -p persistant-c`).

Each caller loads the library, calls `persistant_abi_version()` and must equal `PERSISTANT_ABI_VERSION` in
`crates/persistant-c/include/persistant.h`. A wrong expected number must make each fail (the control), and a missing
`go` or `dotnet` fails the check instead of skipping it.

- Go: `syscall.NewLazyDLL`, no cgo, so no C compiler is needed on Windows.
- .NET: `NativeLibrary.Load` and a function pointer (DllImport takes a name, not a path).
- Toolchains are per-user, in `$PERSISTANT_TOOLCHAINS` (default `C:/Projects/PersistAnt-toolchains`): Go in
  `go-extract/go/bin`, the .NET SDK in `dotnet`. PATH is set by the script only.
- The relational calls too, on a new SQLite file: open, dialect, `execute` with an integer and a text parameter, `query`,
  `rows_count`, `rows_value`, `rows_free`, close (`go/rel.go`, `dotnet/Rel.cs`). Each reads back the id it was told to expect
  (42) and the text with a non-ASCII letter; told to expect 43 it must fail (the control).
- Runs on Windows (`wrapper-check` in CI, or by hand). It does not cover the key-value or blob calls, transactions, a
  server backend, or the ownership rules (`crates/persistant-c/tests/header_ownership.rs` checks those in the header).
- Design: `docs/DESIGN-BINDINGS.md` 7.2.
