# Row 47: striped batch locks on MySQL 8.4 and MariaDB 11.4 (design written before any code; result at the end)

Starts from `pg-store-lock-design.md` (built for PostgreSQL). The sections up to the result were written before any code.

## Today
`batch_once` locks row `persistant_kv_batch.id = 1` for every batch. The transaction is READ COMMITTED (`mysql.rs` sets it), so a locking read of a
missing key is expected to take no gap lock. The comment in `batch_once` that names MySQL gap locks as the reason for the global row has not been re-checked under that level.

## Proposal
The PostgreSQL scheme: stripes 1..=256, `batch_stripe` (same hash, so one function for all dialects), one `SELECT ... WHERE id = ? FOR UPDATE` per stripe, ascending.
`id` is the primary key and every stripe row exists, so each statement is expected to lock one record only.
Seeding at open: one `INSERT IGNORE INTO persistant_kv_batch (id) VALUES (2),...,(256)`, the list built in code (no recursive CTE, same text on both servers).
`bounded_call_probe` uses the probe key's stripe on every server dialect.

## What differs from PostgreSQL (the risk)
The stripe lock orders batches that SHARE a key. Batches on different keys would now run together inside InnoDB, which can still deadlock them on index locks
(duplicate-key checks, delete-marked records, neighbouring inserts, `claim_two_step` for require-absent puts). The global row hid this. The retry in `batch` covers it,
but a high retry rate would cost more than the lock did. So the build is conditional on the measurement below.

## Tests, written first (red or green on today's code as stated)
Run `kv_batch_stripes.rs` against MySQL and MariaDB (the lock SQL needs `?`, so go through the translator):
- `disjoint_stripes_run_while_a_stripe_is_held`, `a_refused_or_cut_off_batch_leaves_no_partial_rows`: red today.
- same-key, overlapping opposite-order, absent opposite-order: green today (control).
- new: 8 workers, disjoint keys that sort next to each other, 500 rounds of require-absent + put, then delete + put; record `batch_retries()` and require no error.
Mutations as for PostgreSQL: everything on stripe 1; op order instead of ascending order. Both must be caught on both servers.

## Gate for building it (refutable)
Same harness shape as `pg_store_contention` (no MySQL version exists; it has to be written). Predict: store ratio at W=8 stops growing with workers.
Drop the change and keep the one row if W=8 does not improve by at least 2x over today's on the same box in the same run, or if retries exceed 1 per 100 batches in the neighbouring-keys test.

## Rolling upgrade
As on PostgreSQL across 0.18.36: old and new processes would not exclude each other on the batch row. Preconditions then rest on the row locks and the insert refusal alone.
That was measured for PostgreSQL only; the mixed old/new run has to be repeated on both servers before release, and `docs/UPGRADING.md` gets the entry.

## Result (2026-12-05, built)
The 6 tests of `kv_batch_stripes_mysql.rs` on MySQL 8.4.13 and MariaDB 11.4.13: the two predicted ones red before, all green after.
Neighbouring keys: 0 retries in 8000 batches on both. Mutations (everything on stripe 1; op order) each fail 2 tests on both servers.
Gate (`mysql-store-lock-stripes.txt`): at W=8 the store time per call improved 2.7 to 3.0 times (above the 2x bar), no retries, control unchanged.
Cost: at W=1 and W=2 the stripes were up to 30 percent slower (several lock statements per batch in place of one).
Mixed old and new processes on one store (8 workers each, the same three keys, opposite orders, 3 runs per server): all 1600 updates present, 0 errors, 0 retries.
That run is no proof they exclude each other (they lock different rows).
