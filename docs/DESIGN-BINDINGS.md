# Design: bindings for other languages

ROADMAP row 15. TypeScript, Python and C key-value bindings are built (`crates/persistant-node`,
`crates/persistant-python`, `crates/persistant-c`; none is published); the rest is design. The earlier timing condition (`DESIGN-KINDS` 6 and non-goal
11) was lifted by CireSnave, board 552, as relayed by pm-ants on 2026-12-04: "I agree that PersistAnt appears to
work.  We can write bindings for other languages on it any time."

## 1. What a binding is

A binding calls the Rust code. It does not reimplement a backend, the capability matrix or refusal. A second
implementation would need its own conformance evidence, and the recorded matrix says nothing about it.

So the rules a Rust caller gets also hold across the boundary:

- Open takes needs and refuses what is not met. No binding offers an open without them or fills in a default
  that weakens them.
- Errors cross as data: a closed kind, plus fields. Never only a message string. An unknown kind (a newer
  library) is its own case.
- A panic does not cross the boundary.

## 2. Surface

The registry only: `open_named` with a backend id, an endpoint (a URL or path) and needs, then the kind handles
(`kv`, `blob`, `rel`). These already take ids and strings rather than generic types. Traits, wrappers
(`Faulty`, `Traced`), the `sql!` macro and `TestDb` are not bound.

Order: key-value first, then blob. Relational last, because its value types need their own mapping. Whole-value
blob calls are bound in TypeScript and Python so far.

## 3. Records across languages

Stored today: JSON `{"kind", "schema", "data"}` (`src/store.rs`). That envelope is the contract between
languages, and it does not change.

The open question is where the shape of `data` is defined.

| Option | Gain | Cost |
|---|---|---|
| A. Generated from Rust types into a checked-in JSON Schema, other types generated from that | One source, and the existing `Record` types keep working | A TypeScript-first project writes Rust types |
| B. Generated from TypeScript | Suits a TypeScript-first project | Rust types and `upgrade` become generated or hand-matched code |
| C. Written by hand as JSON Schema, both sides generated | Neutral | A third language to maintain; generators differ in what they accept |

**Decided: A** (pm-ants, 2026-12-08), on the condition that the checked-in schema file is the only thing a binding
reads, so moving to C later changes who writes the file and nothing downstream. `persistant::record_schema`
(feature `record-schema`) writes it.

Whichever is chosen:

- JSON numbers above 2^53 lose precision in JavaScript. A `u64` or `i64` field (the lease fencing token is a
  `u64`) crosses the binding as `bigint` in TypeScript, and the schema marks such fields. A record whose stored
  JSON holds one needs a parser that keeps it; this is the first thing to test.
- Upgrades (`Record::upgrade`) run in the language that reads. Two languages reading one kind need two upgrade
  functions, held together by shared old-data fixtures that both CI jobs read.
- A writer must not write a lower `schema` than it found. Today's reader already refuses a newer one.

## 4. Mechanism and candidates

| Language | Likely tool | Note |
|---|---|---|
| TypeScript (Node) | `napi-rs` | Async calls map to promises. Prebuilt binaries per platform |
| Python | `PyO3` with `maturin` | Start on the blocking facade; async later |
| C ABI | A small crate and a hand-written header | The base for other languages; ownership and error rules are written in `include/persistant.h` |

`napi-rs` 3.17.0 is used for TypeScript and `PyO3` 0.30.1 for Python (stable ABI, Python 3.10 or later,
built by `build.py` rather than `maturin`, which packaging will need). The C header is written by hand:
`cbindgen` is MPL-2.0, which `deny.toml` does not allow. Nothing generates or compares it, so a signature changed
in `src/lib.rs` alone is caught only if `tests/smoke.c` then misbehaves.
A Python `int` holds any 64-bit value, so `decode_record` returns plain `int`s and only checks their range. The binding needs Node 24 or
later. `decodeRecord` reads a record against its schema file, so a marked field is a `bigint` whatever its value;
`parseJson`, with no schema, returns one only for an integer a number cannot hold exactly. A 64-bit field inside
an enum with data, or any union other than `Option`, is refused. `node types.mjs <name.schema.json>` prints the TypeScript types for that file;
a keyword it does not understand is an error. A Worker or browser
target is out: it cannot load a native library.

## 5. Order of work

1. TypeScript, key-value only, one platform, with the refusal and big-integer tests. It is the one that shows
   whether sections 2 and 3 hold.
2. The shared record fixtures and the schema file. Built: `tests/fixtures/records`, read by
   `tests/record_schema.rs` and `crates/persistant-node/test/record.test.mjs`.
3. The other platforms and packaging. Publishing to npm or PyPI is a new publication channel: the PM and
   CireSnave decide it before anything is published.
4. Python, then the C ABI, as consumers set the order. Python key-value is built (`crates/persistant-python`,
   not published): blocking calls, the same refusal tests, and the shared record fixtures. The C ABI is built
   (`crates/persistant-c`, not published): `open`, `get`, `put`, `delete`, a status code plus a JSON error, tested
   by a C program (CI job `c`, with AddressSanitizer). It does not read record schemas.
