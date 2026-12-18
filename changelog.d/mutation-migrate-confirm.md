kind: persistant-migrate mutation confirm run, persistant-kv doc note
---
Documentation only. `docs/MUTATION.md` records the clean `-j1` confirm run over persistant-migrate (87 mutants: 77 caught, 1 missed as an equivalent mutant, 9 unviable), correcting the earlier "all nine killed". ROADMAP row 71 notes that `cargo doc -p persistant-kv --all-features` also fails on nightly-2026-12-18 (E0311 in `tx_conformance.rs`) and passes on the pinned nightly-2026-12-17.
