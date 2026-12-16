kind: DESIGN-BINDINGS 7.2 points at the Go and .NET wrapper check (docs only)
---
`docs/DESIGN-BINDINGS.md` 7.2 now names `scripts/wrapper-check/`: a Go caller and a .NET caller of the built C library that check `persistant_abi_version()` against the header, run on Windows with per-user toolchains and not in CI. Documentation only; nothing public changes.
