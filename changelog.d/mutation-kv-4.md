kind: test: persistant-sqlx tests for two persistant-kv mutation survivors (the lost-key cap in durability verify, stale keys in the transaction leaf)
---
Adds a `durability_sqlite` assertion that `verify` lists exactly the first eight lost keys of a run that loses more, and a `kv_in_tx_sqlite` test that the transaction leaf passes when an earlier run left `new` and `claimed` behind. Both pass on unmutated code; the mutation effect was not re-measured (no new mutation runs were queued). `docs/MUTATION.md` says so.
