kind: persistant-opendal mutation run: tests for the survivors, the rest listed with reasons
---
Tests and documentation only. A `cargo mutants --all-features` run over `persistant-opendal` (330 mutants, `-j1`) left 14 missed; new tests in `tests/mutation_survivors.rs` kill 8 of them. The other 6 are Unix-only code that Windows does not compile, or equivalent as measured, and are listed with reasons in `docs/MUTATION.md`, together with the 5 timeouts.
