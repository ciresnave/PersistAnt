# Go and .NET callers of persistant-c

`python scripts/wrapper-check/run.py <path to persistant_c.dll>` (build it first: `cargo build -p persistant-c`).

Each caller loads the library, calls `persistant_abi_version()` and must equal `PERSISTANT_ABI_VERSION` in
`crates/persistant-c/include/persistant.h`. A wrong expected number must make each fail (the control), and a missing
`go` or `dotnet` fails the check instead of skipping it.

- Go: `syscall.NewLazyDLL`, no cgo, so no C compiler is needed on Windows.
- .NET: `NativeLibrary.Load` and a function pointer (DllImport takes a name, not a path).
- Toolchains are per-user, in `$PERSISTANT_TOOLCHAINS` (default `C:/Projects/PersistAnt-toolchains`): Go in
  `go-extract/go/bin`, the .NET SDK in `dotnet`. PATH is set by the script only.
- Not in CI; runs on Windows. It checks the version handshake only: not the call surface, and not the ownership rules
  (`crates/persistant-c/tests/header_ownership.rs` checks those in the header).
- Design: `docs/DESIGN-BINDINGS.md` 7.2.
