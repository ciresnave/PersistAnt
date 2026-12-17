kind: tests for the survivors of a first cargo-mutants run over persistant-core; docs/MUTATION.md lists the rest with reasons (tests and docs only)
---
A first `cargo mutants` run over `persistant-core` found 77 changes the tests did not notice. New tests kill them (secret equality and redaction, the matrix text adapter, provider selection text and ranking, benchmark date and parsing helpers, the owner-only ACL on Windows, the rename retry); `docs/MUTATION.md` says how to run it and lists the survivors that stay, each with its reason. No library code changed.
