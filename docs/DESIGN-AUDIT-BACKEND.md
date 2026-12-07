# Design note: a relational audit backend for auth-framework (ROADMAP "Kinds" row 17)

Status: **design only** (pm-ants, 2026-12-07: "design note only is right"). Nothing here was built or run.
Read at `auth-framework` **0.6.0-rc346** (crates.io `max_version` on 2026-12-07; the source from the crates.io
download, `src/audit.rs`). `DESIGN-KINDS.md` 7 cited an older `src/audit.rs` line range; the numbers below are from rc346.

## 1. What is asked for

auth-framework's `AuditStorage` (`src/audit.rs:290`) has six methods: `store_event`, `query_events(&AuditQuery)`,
`get_event(id)`, `count_events(&AuditQuery)`, `delete_old_events(before)` (retention) and
`get_statistics(&StatsQuery)`. Its implementations in that crate are `TracingAuditStorage` (writes to the log, no
queries) and `UnimplementedAuditStorage`; there is no durable one. A relational one is a table plus six statements.

## 2. The decision that matters: where it lives

`auth-framework` already depends on `persistant-kv` and `persistant-sqlx` (its `persistant-storage` feature). A
PersistAnt crate that implements `AuditStorage` would depend on `auth-framework`, which depends on PersistAnt: a
cycle between published crates. So the backend **cannot be a PersistAnt crate that names `AuditStorage`**.

| Option | Shape | Verdict |
|---|---|---|
| A. In auth-framework | an `AuditStorage` impl over `persistant_relational::RelationalBackend`, behind its existing `persistant-storage` feature | **Recommended.** No new dependency edge; the auth-framework lane owns the trait and the event types |
| B. PersistAnt ships a generic event table | `persistant-relational` gains an append-only, filterable "event log" helper; auth-framework maps its types onto it | Only if a second consumer (lightbulb and OverMind keep audit logs, `DESIGN-KINDS.md` 3) wants the same table. None has asked |

PersistAnt's part under A is small: the helpers auth-framework needs and does not have. None is known to be missing;
the first thing to do is read what auth-framework's `persistant-storage` code already uses.

## 3. Sketch of the table (for the auth-framework lane to accept or change)

One row per event: `id` (primary key), `ts`, `event_type`, `user_id`, `session_id`, `outcome`, `risk_level`,
`ip_address`, `resource_type`, `actor_id`, `correlation_id`, `description`, and `details` plus the request metadata as
JSON text. Indexes on `ts`, `(user_id, ts)`, `(correlation_id)`. Every filter of `AuditQuery` is an equality, a
time range, an `IN` over event types, `LIMIT`/`OFFSET` and a sort order: all expressible through `unisql` on the
three SQL dialects. `delete_old_events` is `DELETE .. WHERE ts < $1`; `get_statistics` is `GROUP BY` queries
(`time_series` needs a time bucket, which differs by dialect and is the one piece to check on each engine).

## 4. What the audit row must not do

Audit events carry IP addresses, user ids and free text. `AuditEvent`'s own `Debug` redacts `session_id`
(`src/audit.rs:200-209`); a backend must not log rows, and `details` must not be put in an error message.
Plaintext at rest is the same as every other table here (`SECURITY.md`).

## 5. Tamper evidence is a separate question

`AuditStorage` has no notion of a hash chain, and `delete_old_events` deletes. OverMind keeps a hash-chained audit.
Nothing in the trait asks for tamper evidence, so none is proposed.

## 6. Not verified

- That auth-framework wants this now: no request was read.
- How its `persistant-storage` feature opens a relational backend (it pins `persistant-kv` and `persistant-sqlx` `0.18.40`, `sqlite` only, at rc346; the PostgreSQL and MySQL paths there use `sqlx` directly).
- `get_statistics` bucket SQL on MySQL and SQLite; the pagination order for equal timestamps (needs a tie-break on `id`).
