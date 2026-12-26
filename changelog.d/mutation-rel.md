kind: test: persistant-relational mutation run (815 mutants, 391 missed, most not exercised by this crate's own tests) and tests for the Row accessors and RelError readers
---
First `cargo mutants` pass over `persistant-relational`, recorded in `docs/MUTATION.md` (jobs=1, target `C:/cb/rel`). New `tests/mutation_survivors.rs` covers `Row::bytes`, `int`, `text` and `RelError::constraint`, `server_error`; they pass on unmutated code, the mutation effect is not re-measured. The rest of the survivors are listed as open.
