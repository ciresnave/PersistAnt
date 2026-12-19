kind: cargo doc job back on the newest nightly
---
CI only. The "cargo doc (stable, and as docs.rs builds it)" job no longer pins `nightly-2026-12-17`: the Rust revert (rust-lang/rust#167808) is in nightly-2026-12-19, on which `opendal-core` 0.60.0 compiles again and the workspace `cargo doc` with `--cfg docsrs` and every feature passes (checked locally on that nightly). ROADMAP row 71 records the result.
