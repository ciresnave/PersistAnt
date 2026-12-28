# PersistAnt

A **thin** persistence layer over [Apache OpenDAL](https://opendal.apache.org/), for **blobs and records
stored by key**. Programs declare the storage guarantees they need; PersistAnt refuses a backend that cannot
give them, instead of silently doing something weaker.

> Status: pre-1.0 (the API may change between minor versions). Its `Store` (`fs` and `memory` backends) has capability declaration with refusal, atomic replace,
> typed records with schema versions, and in-memory, capability-masking and
> fault-injecting fakes, and a blocking facade (`persistant::blocking`) for synchronous code. The same crate
> re-exports the wider layer behind features (key-value, relational on SQLite, PostgreSQL, MySQL and MariaDB,
> migrations, compile-time SQL): see
> [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md) and [`ROADMAP.md`](https://github.com/ciresnave/PersistAnt/blob/main/ROADMAP.md).
> The main API is async.

## Terms used in this file

The words below recur from the first example on; each is defined once, here.

- **Capability** and **capability id**: one named thing a backend can do, written as a string such as `kv.get` or `rel.transaction`. A program lists the ids it needs; a backend that cannot give every one is refused at open.
- **Leaf**: one capability's own test, naming a single behaviour and never a backend. A capability is **on** for a backend and version only where its leaf passed there.
- **OpenDAL**: the Apache library of one interface over many storage services (local files, memory, S3, ...); this crate's blob driver sits on it.
- **`Store`**: this crate's own OpenDAL-based type for blobs and typed records (`fs`, `memory`), described under "Records and the `Store`".
- **`KvOnBlob`**: the key-value store built on a blob store; it refuses at open the capabilities a blob store cannot give, such as multi-key atomic batches.
- **Kind**: a family of storage, with a crate each: blob (bytes by key), key-value, relational (SQL), and so on.
- **Matrix** (`matrix/*.tsv`): the checked-in file of recorded test results, one row per (capability, backend, version): `yes`, or `no` with a reason (`missing`: the backend lacks it; `wrong`: it has it and gets it wrong).
- **Registry**: the list of named backends (`memory`, `fs`, `sqlite`, ...). `registry::open_named(name, &endpoint, &needs)` opens one if it can meet the needs.
- **`Endpoint`**: where the backend lives: nothing (`memory`), a path (`fs`, `sqlite*`), or the name of an environment variable that holds a server URL.
- **`ProviderNeeds`**: the capability ids a program needs plus the least **durability** it accepts.
- **Durability**: `Volatile` (lost at exit), `Process` (survives the process exiting or crashing) or `Machine` (flushed to stable storage before it is acknowledged).
- **Fencing token** (`lock.fencing`): a number that is strictly greater for each later holder of the same lease, so a resource can refuse a holder that has been replaced.
- **`unverified(no row)`**: the backend and version that was opened has no recorded row in the matrix, so it is refused rather than guessed at.
- **Canary**: a distinctive value written on purpose and then searched for as raw bytes in the files, to show whether a delete left it behind. A **known-bad control** is a variant that must fail the test, run to show the test can fail.
- **`sqlite`, `sqlite-full`, `sqlite-secure`**: three registry names for a SQLite file. `sqlite` survives a process crash but not necessarily a power cut; `sqlite-full` sets `synchronous=FULL` so acknowledged writes are flushed; `sqlite-secure` has `sqlite`'s default durability (not `sqlite-full`'s) and also zeroes freed content on delete; none of the three has both.

## Hello

To run it from a checkout of this repository: `cargo run --features registry --example hello`. To use it in your own project, add the crate and paste the block below into `main.rs`:

```sh
cargo add persistant --features registry
```

```text
use persistant::blocking::registry;
use persistant::capability::{CapabilityId, choose::Durability, provider::ProviderNeeds};
use persistant::registry::Endpoint;
fn main() {
    let ids = ["kv.get", "kv.put"].map(|s| CapabilityId::new(s).unwrap()); // capabilities: operations needed
    let needs = ProviderNeeds::new(ids.to_vec(), Durability::Volatile); // lost at exit is fine
    let kv = registry::open_named("memory", &Endpoint::None, &needs).unwrap(); // None: no path
    kv.put("hello", b"world".to_vec(), None).unwrap(); // None: never expires
    assert_eq!(kv.get("hello").unwrap(), Some(b"world".to_vec()));
}
```

Needs Rust 1.95 or newer (every crate here does). Run it with `cargo run`: it prints nothing, and exit code 0 means the assert passed. The `registry` feature alone offers the `memory` and `fs` backends; the SQL and server ones are separate features (see below).

It states what the program needs (`kv.get`, `kv.put`; `Volatile` means losing the data at exit is fine), asks the
registry for the backend named `memory`, and uses it. A backend that cannot give what was asked is refused at the
open, by name. This block is the file `examples/hello.rs` (shown as plain text because it needs the `registry` feature, which a doc test of the default build does not have): CI builds and runs that file, and `tests/readme_hello.rs`
fails if the two differ.

**What a failure looks like.** Asking the `memory` backend for something it cannot give is refused at the open, naming the backend and the need (printed by a run of the same call with `lock.lease` added to the ids, and again with `Durability::Process`):

```text
no provider satisfies the need: [memory: lock.lease off(missing)]
no provider satisfies the need: [memory: durability volatile]
```

A wrong value fails the `assert_eq!` as an ordinary Rust panic (`assertion `left == right` failed`, then the two values; a stored value prints as its bytes, `Some([119, 111, 114, 108, 100])` for `world`).

## Records and the `Store`

```rust
use persistant::{Config, Need, Needs, Record, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, PartialEq, Serialize, Deserialize)]
struct Agent {
    name: String,
    restarts: u32,
}

impl Record for Agent {
    const KIND: &'static str = "agent";
    const SCHEMA: u32 = 1; // bump when the shape changes, and implement `upgrade`
}

# #[tokio::main(flavor = "current_thread")]
# async fn main() -> Result<(), persistant::Error> {
# let dir = tempfile::tempdir().unwrap();
# let scratch = tempfile::tempdir().unwrap();
// Say what the program needs. A backend that cannot give it is refused here, by name.
let needs = Needs::new()
    .with(Need::Read)
    .with(Need::Write)
    .with(Need::Delete)
    .with(Need::AtomicReplace);

// On `fs`, atomic replace requires a scratch directory (`atomic_write_dir`); without it, open fails.
let store = Store::open(
    Config::Fs {
        root: dir.path().to_path_buf(),
        atomic_write_dir: Some(scratch.path().to_path_buf()),
    },
    needs,
)
.await?;

let a = Agent { name: "scout".into(), restarts: 2 };
store.put_record("agents/scout", &a).await?;
assert_eq!(store.get_record::<Agent>("agents/scout").await?, Some(a));
store.delete("agents/scout").await?;
assert_eq!(store.get_record::<Agent>("agents/scout").await?, None);
# Ok(())
# }
```

## Synchronous callers

`persistant::blocking::Store` has the same operations (`open`, `read`, `replace`, `delete`, `put_record`,
`get_record`) without `async`. It runs the work on a worker thread of its own with a private runtime, so
it is safe to call from plain code, from inside another tokio runtime of either flavour, and from many
threads. (OpenDAL's own blocking operator needs to be created inside a running runtime and panics when
called from within one, so it is not used.) Inside an async task the call still blocks that task's thread:
use the async `Store` there. A call made from a worker thread of a blocking `Store` is refused with
`Error::Reentrant` rather than waiting on itself; no API of this crate runs your code on a worker, so
this guards an invariant and is not a path you can reach today.

```rust
use persistant::{blocking::Store, Config, Need, Needs};

let store = Store::open(Config::Memory, Needs::new().with(Need::Read).with(Need::Write).with(Need::AtomicReplace))?;
store.replace("greeting", b"hello".to_vec())?;
assert_eq!(store.read("greeting")?, b"hello");
# Ok::<(), persistant::Error>(())
```

**Cost** (measured once by hand, not re-run by CI). Each call crosses to the worker and back: about 40 to 60 microseconds on the `memory` backend
(median, 1 byte to 4 KiB, one Windows 11 machine; run `cargo run --release --example blocking_cost` for your own). On `fs` the larger cost is OpenDAL's file path: for a
4 KiB value a read took about 1.5 ms against 0.1 ms for `std::fs::read`, and an atomic replace about 5 ms
against 0.7 ms for a plain, non-atomic `std::fs::write` (the sync before the rename). For multi-MiB values the
ratio falls to roughly 1.2 to 1.7 times `std::fs`. `cargo run --release --example blocking_cost` measures it on
your machine; measure before putting it on a hot path.

## Testing your own failure handling

`Config::Memory` is a fake store. `Config::Faulty` makes writes fail (or be interrupted half-way) after
a count you choose, and `Config::Masked` makes a backend report that it lacks some needs, so a test can
show that a program refuses a weaker production backend. Wrappers nest.

## Scope

**Shipped:**

1. **Capability declaration with refusal at open.** A program says what it needs (`Need`: read, write,
   delete, stat, list, create-if-absent, atomic replace, maximum value size). Opening a store on a backend
   that cannot provide every need returns a typed error naming all that are missing. No silent downgrade.
   Operations: read, write, delete, atomic replace, `stat`, `list` and `create_if_absent`. `list` is
   paged and sorted (`limit`, `after` cursor) and **emulated**: OpenDAL lists directories, so a string
   prefix is a directory scan plus a filter (memory bounded by `limit`, time not). `create_if_absent`
   is native or refused: on `fs` it is refused when `atomic_write_dir` is set, because OpenDAL's
   atomic path checks then renames and two creators can both pass. So on `fs` a program cannot have
   both atomic replace and exclusive create from OpenDAL 0.60: declaring both is refused at open. (The blob driver
   behind the registry's `fs` backend, `persistant::opendal_driver`, does create exclusively under `atomic_write_dir`
   itself (see [`CHANGELOG.md`](https://github.com/ciresnave/PersistAnt/blob/main/CHANGELOG.md)); the matrix rows `blob.create_exclusive` for `opendal-fs` with `atomic_write_dir=set` are `yes`.)
2. **Atomic replace.** OpenDAL's `fs` service writes atomically only when `atomic_write_dir` is configured;
   PersistAnt refuses `fs` without it when atomic replace is declared, and tests the real service.
3. **Typed records with schema versions**, and **test fakes**: in-memory, capability-masking and
   fault-injecting.
4. **A blocking facade** for synchronous code.
5. **OpenDAL types stay out of the public API**, so OpenDAL's breaking changes land in this crate.

**Not on this OpenDAL `Store`:** migrations, lock helpers and expiry helpers. OpenDAL has no TTL and no
locks. The kind crates have what can be given honestly:

- on blob stores (`persistant::blob`): `ledger::Ledger`, a migration ledger (an exclusive claim, then a done
  marker; a migrator that died leaves a claim that names it), and `retention::purge_prefix_older_than`, for
  keys that carry their own time;
- on key-value backends: leases and expiry (`lock.lease`, `kv.purge_expired`). Blob stores refuse them, having
  no compare-and-delete (see [`docs/DESIGN-NONSQL-HELPERS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-NONSQL-HELPERS.md));
- a process lock (`persistant::opendal_driver`).

## Direction

**This crate is the blob and record-by-key part of a wider layer.** The scope has been widened (see `CHANGELOG.md`):
PersistAnt is to be the one persistence layer for every kind of persistence, relational databases
included, organised as one capability vocabulary with a crate per kind. The design, with the evidence
behind it and the decisions still open, is
[`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).
Much of it is built since (key-value and relational kinds, SQLite, PostgreSQL, MySQL and MariaDB, migrations, compile-time SQL; [`ROADMAP.md`](https://github.com/ciresnave/PersistAnt/blob/main/ROADMAP.md) says what is and is not); the list under "What it does not do" describes **the OpenDAL `Store` of this crate**.

## What it does not do

- **No SQL, queries, joins or secondary indexes on this `Store`.** It is blob and record-by-key only.
  OpenDAL's `postgresql`, `sqlite` and `redis` services are key/value tables, not SQL. Relational
  support is a separate part of this workspace (`persistant-relational`, `persistant-sqlx`), reached through
  the `relational` re-export; the `Store` here does not use it.
- **No multi-key transactions.** OpenDAL has none, so PersistAnt does not pretend to.
- **No OS file locks, directory trees handed to other tools, or memory-mapped model files.**

## Limits

- **Maximum value size cannot be refused on `memory` or `fs`.** OpenDAL reports `write_total_max_size: None`
  (its field for the largest total size one write may have) for them, meaning unlimited, not unknown. `Need::MaxValueSize(n)` is refused only by a backend that
  advertises a smaller ceiling (for example Cloudflare D1, 1 MB). The `blob.max_value_size` capability is tested on a capped in-memory store; `memory` and `fs` record it off as missing.
- **`atomic_write_dir` must be on the same filesystem as the root and outside it.** PersistAnt checks that it
  is set, not where it is.
- **An abandoned replace leaves its temporary file** in `atomic_write_dir` on `fs`; the old value is intact
  but the scratch directory should be swept at startup. **Durability across power loss is not claimed for this `Store`**:
  OpenDAL syncs the file, not the parent directory, before the rename. (The registry's `fs-durable` backend does sync the
  directories; see "Which backend, endpoint and example" below.)
- **Atomic multi-key batches (`kv.batch_atomic`) are on SQLite, PostgreSQL, MySQL and MariaDB only.** A blob
  store (`memory` or `fs` through `KvOnBlob`) has no multi-key atomicity, so `KvOnBlob` refuses them at open and
  the matrix records every `kv.batch_atomic.*` leaf as `no` (missing) for it; where an embedded backend must batch atomically, use SQLite.
- **Erased delete (`blob.delete_erased`, `kv.delete_erased`) says "contents overwritten", not "gone from the disk".**
  Journaling and copy-on-write file systems, SSD wear levelling, snapshots and backups can keep copies. On `fs` the
  file is overwritten with zeros, synced, then unlinked; SQLite and the server databases differ, and the plain
  `sqlite` and `sqlite-full` profiles still hold stale in-page fragments; only `sqlite-secure` holds none. The
  measurements, the per-backend rows and the cost are in
  [`docs/ERASED-DELETE.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/ERASED-DELETE.md).
- **A backend version nobody recorded is refused, not guessed at.** `open_named` compares the version the opened backend reports (bundled SQLite, OpenDAL, or the server's own) with the matrix rows. A newer one is refused with `unverified(no row)` and a message naming the nearest recorded version, until its rows are recorded. A weekly scheduled job records the SQLite rows; until then, pin `libsqlite3-sys` to a recorded version. Server and OpenDAL versions are recorded as tested, not as ranges.
- **`memory` counts as atomic** because a value becomes visible in one map insert on close.

## The other kinds (opt-in features)

Which errors to retry, what refuses at open and what a stalled server does: [`docs/ERRORS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/ERRORS.md).

`persistant` is one name for several crates (design: `docs/DESIGN-KINDS.md`). Everything above is
unchanged; these features, all off by default, re-export the rest under one module each:

- `core` as `persistant::capability`: capability ids, the checked-in matrix file and the gate lookup.
- `blob` as `persistant::blob`: the `BlobBackend` trait, a memory reference backend, contract tests.
- `kv` as `persistant::kv`: the `KvBackend` trait, key-value over blob or over a relational
  database, leases, contract tests.
- `relational` as `persistant::relational`: a deliberately small database trait and typed errors.
- `opendal-driver` as `persistant::opendal_driver`: the blob driver and `ProcessLock`.
- `sqlx-driver` as `persistant::sqlx_driver`: SQLite, MySQL and MariaDB over sqlx. PostgreSQL is its own feature:
  `registry-postgres` (or `persistant-sqlx/postgres`); see `docs/UPGRADING.md`. **Needs Rust 1.95**, as does every
  crate here (OpenDAL 0.60 is 1.95).
- `registry-redis` (Redis and Valkey) and `registry-tokio-postgres` (PostgreSQL over `tokio-postgres`) add the
  `redis`, `valkey` and `tokio-postgres` backends to the registry; `all-backends` is every one.
- `sql-macros` (`persistant::sql!`, checked and translated SQL), `sql-uuid`, `sql-jiff` and `sql-json` (typed values),
  `sqlx-query` (`sqlx_query!` and kin), `record-schema` (the JSON Schema of a `Record`), `text-index` (a text index
  over any key-value backend with atomic batches) and the `*-tracing` features: see `Cargo.toml` for what each turns on.

Nothing here is on by derivation: a capability is on for a backend and version only where a
recorded test says so (`matrix/*.tsv`).

### Which backend, endpoint and example (the registry)

Backend names for `registry::open_named(name, &endpoint, &needs)`:

- `memory`, `fs`: blob and key-value over blob; no locks or leases. Both are in the `registry` feature.
- `fs-durable` (Unix and Windows, also in `registry`): `fs` with directories synced; `Machine` durability for the blob and key-value leaves, scoped as in [`docs/REGISTRY-FOR-STORE-USERS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/REGISTRY-FOR-STORE-USERS.md).
- `sqlite`, `sqlite-full`, `sqlite-secure`, `postgres`, `tokio-postgres`, `mysql`, `mariadb`: relational, and key-value and leases over it.
- `redis`, `valkey`: key-value and leases.

A name whose backend cannot give a requested capability is refused at the open, with the unmet ids.

- **Endpoint:** `Endpoint::None` (`memory`), `Endpoint::path(dir_or_file)` (`fs`, `sqlite*`) or
  `Endpoint::url_env("VAR")` (`postgres`, `mysql`, `mariadb`: the URL is read from that environment
  variable when the backend opens, so it is never in your code or in a `Debug` print). `Endpoint::Url` is
  deprecated (see `CHANGELOG.md`). A connection string with no TLS mode requires TLS.
- **Atomic replace** on this route is the capability id `blob.replace_atomic`. The `fs` backend sets up its own scratch directory (`<dir>.persistant-atomic`, beside the directory you give), so you do not set `atomic_write_dir` here as you do for the `Store`.
- **Durability** in `ProviderNeeds::new(ids, durability)`: `Volatile` (lost at exit), `Process` (survives
  the process exiting or crashing) or `Machine` (flushed to stable storage before it is acknowledged).
- **Async or blocking:** `persistant::registry::open_named(..).await` and
  `persistant::blocking::registry::open_named(..)` take the same arguments.

| To do this | Capability ids | Cargo feature | Compiled example (run with `cargo run --example <name> --features <feature>`) |
|---|---|---|---|
| Key-value in memory | `kv.get`, `kv.put` | `registry` | `hello` |
| Large value, streamed in, ranged out | `blob.write_stream`, `blob.write_stream.atomic`, `blob.read_range` | `registry` | `registry_blob_stream` |
| SQL with parameters in a transaction | `rel.transaction` | `registry-sqlite`, `registry-postgres` or `registry-mysql` | `relational` |
| Schema migrations | see the example | `registry-sqlite` | `migrations` |
| A lease with a fencing token (one holder at a time) | `lock.lease`, `lock.fencing` | `registry-sqlite` | `lease`, using `persistant::kv::Lease::acquire` |

The examples are the working answer to "what is the call?": they are compiled, so a signature that
changed breaks the build instead of this page.

## Published versions

Releases are on crates.io, and not every version number was published. Check the registry, not this file, before depending on one.

## Licence

Licensed under either of [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE) at your option.
