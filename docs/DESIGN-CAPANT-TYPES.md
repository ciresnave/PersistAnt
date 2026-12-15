# CapAnt types in `persistant-core` (P-b and P-c): options and a recommendation

Design note only; no code. It gives PersistAnt's owner the options for the step CapAnt's `docs/ADOPTION.md` calls P-b and P-c, so the decision can be made once. Read at PersistAnt `d21f775` (0.29.6) and CapAnt `5a1d673` (0.1.21; the lock is on 0.1.20); counts are `git grep` line counts, not call counts.

## State

P-a is done: `Matrix::lookup` is answered by `capant::resolve`. What remains is that `persistant-core` defines its own `Config`, `CapabilityId`, `Reason`, `Row`, `Matrix` and `Lookup`, mapped to CapAnt's by `adapter.rs` and `Matrix::to_capant`, and `tests/capant_view.rs` compares the two for every checked-in row.

Differences that make the types more than aliases:

| Item | PersistAnt | CapAnt |
|---|---|---|
| `Reason` | `Missing`, `Wrong`, `Untested`; `Copy`, `#[non_exhaustive]`; the file words are `missing`, `wrong`, `untested` and any other `no` text is refused | `Other(text)` and the `Unverified` family |
| id grammar | lowercase letters, digits, `_`, `.`, `:` | adds `-` |
| probe key | `test` | `probe` (mapped in `adapter.rs`) |

`Reason` being `Copy` matters: an `Other(String)` variant would remove `Copy`, which breaks every `match` that binds it by value and every `#[derive(Copy)]` struct holding one.

Footprint: `.lookup(` or `Lookup::` is on 111 lines in 15 files (the bindings `persistant-c`, `-node`, `-python`, the `checked_in_matrix_*` tests, `matrix.rs`, `provider.rs`, `persistant-kv/src/conformance.rs`). The types are re-exported from `persistant::capability`, so a change is Breaking (pre-1.0: the second number). The PM allocates the version.

## Options

| Option | What changes | Breaking | Cost | Gain |
|---|---|---|---|---|
| A. Stop here | nothing | no | none | keeps the two-type layer and its guard test |
| B. P-b only | `Config`, `CapabilityId`, `Reason` become CapAnt's (re-exported under the same paths) | yes | `Reason` loses `Copy` or PersistAnt stays on a subset; id grammar widens to take `-`; `adapter.rs` shrinks to the probe-key rename | one vocabulary; no id or config conversion |
| C. P-b and P-c | also `Row`, `Matrix`, `Lookup` | yes | everything in B plus the 15 files; conformance suites depend on CapAnt's types | one set of types |

Two decisions inside B and C that the owner has to make, because they change what PersistAnt accepts:

1. **Reason vocabulary.** Take `Other(text)` (a matrix may then carry free text PersistAnt refuses today) or keep refusing it with a check at the read boundary (a PersistAnt-only validation on top of CapAnt's type, so the two are not fully one type).
2. **Id grammar.** `-` becomes legal in a PersistAnt id. Today `provider.rs` relies on PersistAnt's grammar being inside CapAnt's, one way only; this makes it two ways. A capability id with `-` would then reach `registry` and `choose`, and every place that formats an id into a file name or a SQL identifier would need a look (not audited here).

## Recommendation

A, until a consumer asks for one type set. Nothing is blocked on it: CapAnt has no gap these steps need, and the cost grows with PersistAnt's matrix, not with CapAnt. If the owner wants one set later, do B first and decide the two questions above in that PR; C follows in a second PR, because the conformance suites then need CapAnt's types in the public API.

CapAnt's lane answered the note (STATUS, 2026-12-15, CapAnt 0.1.22): option A, no change on its side, and it keeps `adapter.rs` and the `capant_view` test as they are. If B is ever taken, it expects `Reason` to stay `Copy` with `Other` refused at PersistAnt's read boundary, and no `-` in PersistAnt ids. That settles both decisions above in that direction; it is CapAnt's preference, not PersistAnt's owner's ruling.

Not checked: that every one of the 111 lines is a call; which public items other crates in the portfolio name from `persistant::capability` (a consumer survey would be needed to price the break).
