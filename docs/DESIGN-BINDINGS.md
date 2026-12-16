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

Order: key-value first, then blob. Relational last, because its value types need their own mapping (section 6). Whole-value
blob calls are bound in TypeScript, Python and C.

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

## 6. Relational

Built in TypeScript (`crates/persistant-node`), Python (`crates/persistant-python`) and C (`crates/persistant-c`),
each tested on SQLite, PostgreSQL, MySQL and MariaDB. It covers `AnyRel`: `dialect`, `execute`, `execute_erased`, `query`,
`begin`, and in a transaction `execute`, `query`, `erase_on_commit`, `commit` and `rollback`. Open is the same
call as for the other kinds, and `needs` must name a `rel.*` id. Statements are written in the dialect the handle
reports and are passed on as written; nothing translates SQL. Migrations, `sql!`, typed rows and
`with_lock_held` are not bound.

### Values

A value crosses as the kind it has in `persistant_relational::Value`. A binding never converts one kind to
another, and a host type it has no rule for is `invalidArgument`, not a string.

| `Value` | TypeScript | Python | C tag |
|---|---|---|---|
| `Null` | `null` | `None` | `NULL` |
| `Bool` | `boolean` | `bool` | `BOOL` |
| `Int` | `bigint` | `int` | `INT` (`int64_t`) |
| `Float` | `number` | `float` | `FLOAT` (`double`) |
| `Text` | `string` | `str` | `TEXT` (pointer and length) |
| `Bytes` | `Buffer` | `bytes` | `BYTES` (pointer and length) |

- TypeScript: every integer column is a `bigint`, whatever its size, so a column's type does not change with the
  row. A `number` parameter is always `Float`, including `1`; an integer parameter is a `bigint`. `undefined` is
  refused: it is more often a mistake than a NULL.
- A `bigint` or `int` outside `i64` is refused, never wrapped or rounded.
- Python: `bool` is tested before `int`, which it subclasses.
- A string with an unpaired surrogate is refused, never replaced.
- What comes back is what the backend reports. A boolean column reads as an integer on SQLite; on MySQL and
  MariaDB a `TINYINT(1)` holding 0 or 1 reads as a boolean and a larger byte as that integer. MySQL returns some
  text as bytes. The binding does not repair this, because a row carries no column types.
- `Value::Array` (PostgreSQL only) is not bound at first: a host list is refused. Binding it needs a way to give
  the element type for an empty list or a `uuid[]`.

A row is an array (TypeScript), tuple (Python) or indexed columns (C) in select order. `Row` has no column names,
so a binding offers none. The number of rows affected is `bigint`, `int` or `uint64_t`. The C result is a handle
read by row and column index; its pointers live until the handle is freed. A value from a newer library with no
tag above is an error, not a `NULL`.

### Transactions

The Rust transaction borrows its backend, and a host object cannot hold that borrow. Each transaction is
therefore owned by one task that also holds the open handle; the host object holds a channel to it. No `unsafe`
is needed for this.

- Calls on one transaction run one at a time, in the order sent.
- `commit` and `rollback` end the task. A later call is `transactionDone`, a kind of the binding's own.
- Dropping the channel (the host object is collected or closed) drops the transaction, which rolls it back. This
  is a backstop: garbage collection has no deadline and the transaction holds its locks until then, so the
  TypeScript and Python wrappers also offer a scoped form that commits on return and rolls back on a throw.
- A `commit` that fails reports the error and the transaction is over. It is never retried.

### Errors

One kind per `RelError` variant: `uniqueViolation`, `foreignKeyViolation`, `checkViolation`,
`notNullViolation`, `serialization`, `deadlock`, `unavailable`, `unsupported`, `timedOut` (with `afterMs`),
`database`, `backend`, and `unknown` for a newer variant. `constraint` and the server's `sqlstate`, `message`,
`table`, `column` and `detail` cross as fields when present. `detail` can quote row values, so a program should
not log the whole error without thought. On the four constraint kinds the MySQL and MariaDB driver fills
`sqlstate` and `message` only (no `table`, `column`, `detail` or constraint name); an error it does not classify
is `backend`, not `database`. The message can quote row values too.

### Order and tests

TypeScript on SQLite first, then the server backends in CI, then Python, then C. The first step's tests: each row
of the table round-trips, including `i64::MIN`, `i64::MAX`, 2^53 + 1, empty text and empty bytes; each refusal
above; an unmet `rel.*` need refuses the open; a dropped transaction leaves nothing behind. The known-bad control
is passing an integer through a float, which the 2^53 + 1 case must catch.

## 7. Streamed writes, and a base for other languages

Streamed writes (7.1) and `read_range_if` are **built** in the C ABI, Python and Node on the working branch (0.29.6 plus unmerged work), as 7.1 describes: C `persistant_blob_write_stream` with `persistant_blob_writer_{write,finish,abort,free}`, Python `Blob.write_stream` (a context manager), Node `blob.writeStream` (disposal aborts); `persistant_blob_read_range_if`, `read_range_if`, `readRangeIf`; and a new error kind `changed` (C `PERSISTANT_CHANGED`). Tests: a write publishes only at the finish, and an abort, an exception, a disposal or a free publishes nothing (each with a mutation seen red in Python and Node); the C functions were run through the built library with `ctypes`, and `smoke.c` has not been compiled where this was written (CI is its first run). `read_range_if` is tested only for its refusal: no registry backend has a version token (`blob.read_range.consistent` is `no` for `fs` and `memory` in `matrix/`), so the `changed` path is covered by `persistant-blob`'s own conformance test and is not exercised through a binding. Not built: Go and .NET (7.2).

### 7.1 Streamed writes

The Rust side is `BlobHandle::write_stream` and `write_stream_atomic`, which return a `BlobWriter` with `write(chunk)`, `finish()` and `abort()`. Dropping it abandons the write, under the backend's own cleanup. A binding has to turn a value that must be finished or aborted into something a garbage-collected language can hold.

| Language | Shape | Why |
|---|---|---|
| C | `persistant_blob_writer *` from `persistant_blob_write_stream(blob, key, atomic, &writer, &error)`, then `persistant_blob_writer_write(writer, bytes, len, &error)`, `..._finish(writer, &error)` and `..._abort(writer, &error)`; each of the last two consumes and frees the handle; `persistant_blob_writer_free(writer)` for a writer neither finished nor aborted (it abandons) | The library allocates what it frees, as in the rest of the header. A finished or aborted handle is invalid; a second call on it is a use-after-free in C, so the header says so and the test for it runs under AddressSanitizer |
| Python | a context manager: `with blob.write_stream(key, atomic=False) as w: w.write(b"..")`; leaving the block normally finishes, leaving it by an exception aborts; `finish()` and `abort()` are also callable | Python callers expect `with`; an exception must not publish a half value |
| Node | `const w = await blob.writeStream(key, { atomic })`, `await w.write(buf)`, `await w.finish()`, `await w.abort()`; no `Symbol.asyncDispose` finishing by itself: disposal aborts | JavaScript has no scope exit that is safe to publish on, so only the explicit `finish` publishes and the default is the safe one |

Rules that hold in all three:

1. **A write that was neither finished nor aborted publishes nothing.** The test: write chunks, drop the handle (C: `..._free`; Python: an exception in the `with`; Node: `abort` or no call and a closed store), then read the key and require its old value. The known-bad control is a binding whose drop finishes: it must fail that test.
2. **Chunk order and size are the caller's.** A chunk may be empty. A very large chunk is the caller's memory, not the library's; the bounded-memory test of the Rust side (`0.13.5`) is not repeated per language.
3. **One writer per handle, calls in order.** A second concurrent `write` on the same writer is refused with `invalidArgument`, not queued.
4. **Capability.** `needs` must name `blob.write_stream` (and `blob.write_stream.atomic` for `atomic`); a backend without it refuses the open, as for `blob.read_range`.

Cost (estimate made before building; built at about this size).

### 7.2 Go and .NET

Neither needs PersistAnt changes: both can call `persistant-c` through its C header (cgo in Go, `DllImport` in .NET). So the C ABI is the base, and what a new language needs from it is stability, not features.

What would have to hold before anyone builds either:

- **The header is a contract.** It is hand-written. A language over it needs a version number in the library and a test that fails when the header and the library differ. Both exist now: `persistant_abi_version()` returns `ABI_VERSION`, which `PERSISTANT_ABI_VERSION` in the header must equal, and `crates/persistant-c/tests/header_matches_library.rs` reads `persistant.h`, `src/lib.rs` and `src/rel.rs` as text and fails on a differing function signature, struct field, `persistant_status` number or version (it needs no C compiler; it has known-bad controls for each). The number rises when an older caller would misread a signature, a layout or a status; a new function does not raise it. The ownership rules are still only comments.
- **Ownership is in comments, and a test keeps them whole.** Each language copies the rules "the library frees what it allocates" into its wrapper by reading the header; a mistake is a leak or a double free, found only under a sanitizer. `crates/persistant-c/tests/header_ownership.rs` makes the header's side checkable: every out-parameter that hands the caller something (`char **`, `persistant_buf *`, `persistant_T **`) has a named release function (`persistant_string_free`, `persistant_buf_free`, the handle's `_close` or `_free`), each is declared as `void f(T)`, and the rules comment at the top of `persistant.h` lists them. A new allocating out-parameter with no release function, a removed one, a changed signature and a name missing from the comment each fail it (four known-bad copies of the header). It does not run a sanitizer or check that the library really frees what the table says.
- **Distribution is not decided.** A Go module or a NuGet package is a new publication channel, and publishing is the PM's (section 5, item 3). Without it, a Go or .NET program would build the library itself.
- **No consumer asks.** The survey (`docs/CONSUMERS.md`) names no Go or .NET project. Per portfolio rule 6.31 that sets the work's rank, not whether it is done: it comes after the rows a consumer needs, and the ABI version and signature-match test was its first step (built).

Recommendation: 7.1 is done. For Go or .NET (7.2), the ABI version and signature-match test is built (every later language depends on it); what remains is distribution (the PM's) and the toolchain to run a wrapper check (Go and the .NET SDK are not installed; the per-user install awaits CireSnave's approval in the session that runs the lane), and neither is parked for want of a consumer. The ownership rules a wrapper can check are in `header_ownership.rs`. A Go caller and a .NET caller of the built library, which check the version handshake (`persistant_abi_version()` against the header's `PERSISTANT_ABI_VERSION`, with a wrong number refused and a missing tool a failure), are in `scripts/wrapper-check/` (`README.md` there); they run on Windows with per-user toolchains and are not in CI.

Not checked: that the registry refuses a missing capability at the open and not per call is read from behaviour (a stream on an `fs` store opened without `blob.write_stream` still works); the doc comments that say `needs` "must" name `blob.read_range` or `blob.write_stream` mean "should, so a backend without it is refused at the open".
