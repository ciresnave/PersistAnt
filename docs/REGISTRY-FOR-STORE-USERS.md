# Moving from `Store` + `Config` to the registry

For a program that declares `Needs` and opens `Store::open(Config::Fs { .. }, needs)` (the persistant 0.4 API:
`commy`, `agentlife` and `lightbulb`'s disk tier per `docs/CONSUMERS.md`). That API checks your needs but **you name
the backend in code**. CireSnave's standing order (2026-10-21, `CIRESNAVE-EXPECTATIONS.md` 6.17) is that a project
states what it needs, PersistAnt lists the backends that qualify, the operator's choice is stored in the project's
configuration, and the program opens that. This is the mapping, and what does not map.

A runnable version of the steps is `examples/registry_instead_of_config.rs`
(`cargo run --example registry_instead_of_config --features registry`; add `registry-sqlite` and an id such as
`sqlite` to try another backend). The module documentation of `persistant::registry` is the reference.

## The four steps

1. **State needs as capability ids**, with the least durability class: `ProviderNeeds::new(ids, Durability::Process)`.
2. **Ask which backends qualify**: `registry::providers(&needs)` returns them best first, each with `why()` lines. Show that
   list wherever the operator configures the program.
3. **Store the choice in your own configuration**: the `Listing::id` (a stable string, append-only) and an `Endpoint`
   (`Endpoint::path(dir)` for files, `Endpoint::url_env("VAR")` for a server URL held as a secret).
4. **Open it at start-up**: `registry::open_named(id, &endpoint, &needs).await`. The gate is checked again there; a backend that no
   longer meets the needs is `OpenError::Unmet`, naming the ids. Then use `handle.kv()` and nothing backend-specific.

**A server URL that names no TLS mode requires TLS** (the certificate is not checked). For a server without TLS write `?sslmode=disable` (MySQL and MariaDB: `?ssl-mode=DISABLED`); over an untrusted network write `?sslmode=verify-full` (`?ssl-mode=VERIFY_IDENTITY`).

**Keep the server URL out of your config and your logs.** A URL carries the password. Store the *name* of an environment variable and use `Endpoint::url_env("VAR")` (or `Endpoint::Secret(ConnectionSecret::File(path))` for a mounted secret): the URL is read when the backend opens and is never printed. If the portfolio's `with-secret` holds the URL, launch the program through it (`with-secret NAME --reason "..." -- your-program`): it puts the vault entry in that one process's environment under the variable name the entry was stored with, after a person approved, and `url_env` with that name reads it. No PersistAnt code is involved, and that is the point. For a vault your own code talks to, implement `SecretSource` and pass `Endpoint::Secret(ConnectionSecret::custom(source))`: only its label is printed, and its errors are printed as written, so keep values out of both. Avoid `Endpoint::Url(String)`: its `Debug` hides the password, the query values and the fragment, but the text is still plain in memory and in clones. A failed connect to PostgreSQL or MySQL does not put the password in its error (`crates/persistant-sqlx/tests/connect_error_leak.rs`, a canary password); a server's own message and the registry's open errors were not tested for it.

A backend PersistAnt gains later reaches the program when it upgrades `persistant` and rebuilds; there are no plug-ins. A provider
is in `providers()` only if **its Cargo feature is compiled in**: `registry` gives `memory` and `fs`, `registry-sqlite` adds `sqlite`
and `sqlite-full`, `registry-postgres` adds `postgres`, `registry-mysql` adds `mysql` and `mariadb`, `all-backends` is every one. Enable
the feature of each backend you want an operator to be able to pick; upgrading alone adds none.

**`mysql` and `mariadb` are separate ids, and each refuses the other's server.** A MariaDB server opened as `mysql` fails with
`OpenError::ServerMismatch` ("the server is `kv-on-relational:mariadb`"); open it as `mariadb`, which takes `mysql://` or `mariadb://`
URLs. This is intended, not a defect. `mariadb` declares `Process`, verified by killing a client after acknowledged writes (MariaDB 11.4,
`--test durability_mysql` in the CI job `mariadb`). No power-loss run exists for it, so a need for `Machine` does not list it (the
refusal says the class is too low); that run needs a guest image with MariaDB and waits for the PM (ROADMAP.md, queue item 14).

## What each `Need` becomes

Measured against `origin/main` at 0.9.28 (the `CreateIfAbsent` row at 0.9.41) (`matrix/*.tsv`, `src/registry.rs`).

| `Need` | Capability id | In the registry |
|---|---|---|
| `Read`, `Write`, `Delete` | `kv.get`, `kv.put`, `kv.delete` | on every listed backend |
| `List` | `kv.prefix_list` returns **keys only, in no promised order**; `kv.ordered_scan` returns keys in ascending bytewise order | on every listed backend. `Store::list` gave ascending order *and* an `Entry` (`len`, `modified`): use `ordered_scan` where order mattered, and note that **neither returns a length or a modification time**: if you used them, store them in the value or under a second key |
| `AtomicReplace` | none: not a separate id | every listed backend replaces a value whole. `fs` is the registry's `atomic_write_dir=set; put_mode=atomic` configuration (writes through a scratch directory beside the target, the one the blob-level crash test certifies, `blob.replace_atomic` in `matrix/opendal.tsv`); the SQL backends write one row in one statement |
| `CreateIfAbsent` | `kv.put_if_absent` | on `fs` since 0.9.41: with a scratch directory the driver writes a finished scratch file and hard-links it to the key (OpenDAL's own create there is check-then-rename), so one of many creators wins and the value is whole when visible. It needs the scratch directory and the root on one filesystem with hard links. Asking for it lists `fs`, `mysql`, `postgres`, `sqlite` and `sqlite-full` at `Process` durability (`mariadb` and `memory` join at `Volatile`; run on 0.9.41). The old `Store::create_if_absent` still refuses `atomic_write_dir` |
| `put_record` / `get_record` (typed records with a schema version, `Record` with `KIND`, `SCHEMA`, `upgrade`) | none: not a capability id, a typed layer over `kv.put` / `kv.get` | **`persistant::put_record(handle.kv(), key, ttl, &record)` and `persistant::get_record::<_, R>(handle.kv(), key)`**, on every listed backend, `fs` and `memory` included: the same `{kind, schema, data}` envelope as `Store::put_record`, so an older schema goes through `Record::upgrade` and a newer one, another kind or damaged bytes are refused, never guessed. For a read-modify-write use `persistant::update_record`, which needs `kv.compare_and_swap` (not on `fs`). **This moves the typing, not the data:** `Store` writes `<root>/<key>` and the registry's `fs` writes hex names under `kvx/`, so a directory written by one is not read by the other; copy the values (`Store::read`, then `put_record`'s bytes are identical) if you move. |
| `Stat` | `blob.stat`, through `handle.blob()` | the blob handle (0.11.14): `stat` gives the size without reading the value. Ask for the `blob.*` ids you use and read `Handle::blob()`; `fs` and `memory` serve it (the key-value store has no counterpart) |
| `MaxValueSize` | none | `blob.max_value_size` is tested (0.16.0) but no backend here advertises a ceiling, so it is off as missing and a need for it is unmet; check the size yourself |

And three things a program may use *beside* the `Store` API (the old `Store` has no append and no locks; these come from the blob driver and `persistant-opendal`); the registry serves the first, not the second, and the third is below:

* **Append** (`blob.append`, certified on `opendal-fs`): agentlife's journal. Served since 0.11.14 by `Handle::blob()` (or the
  blocking `KvHandle::blob()`): `append` adds whole entries in call order, and `replace_atomic` and `list` come with it.
  `examples/registry_blob.rs` runs all of it on `fs`. **Two limits:** the keys `kv`, `kvx` and anything under `kv/` or `kvx/`
  are reserved on every provider (the key-value store keeps its files there on `fs`), so a key such as `kv/journal` is refused;
  and `blob()` is `Some` only when the needs name a `blob.*` id.
* **Large values** (`blob.read_range`, `blob.write_stream`, `blob.write_stream.atomic`): `Handle::blob()` and the blocking
  `KvHandle::blob()` give `read_range(key, offset, len)` (part of a value, `None` if absent), `read_range_if` (the same, only
  while the value still has the tag you saw) and `write_stream` / `write_stream_atomic`, which return a sink: `write` chunks,
  then `finish` to publish or `abort` to leave the key as it was. The atomic form shows a reader the whole old value or the
  whole new one (certified on `memory`, and on `fs` with `atomic_write_dir=set`, which the registry's `fs` is). Memory stays
  bounded by the chunk you pass. The same reserved-key rule applies to every one of these. The blocking writer is `BlobWriter`
  (`write`, `finish`, `abort`). `examples/registry_blob_stream.rs` runs the async form on `fs`.
* **Relational** (`rel.*`): `Handle::rel()` (0.11.15) gives statements and transactions on `sqlite`, `postgres`, `mysql` and
  `mariadb`, in the dialect it reports. The blocking `KvHandle::rel()` has `execute`, `query` and `transaction(isolation,
  statements)`, which runs a list of statements in one transaction and rolls all back if one fails.
* **Locks.** `lock.lease` and `lock.fencing` are listed and gated like `kv.*` ids (on `sqlite`, `sqlite-full`, `sqlite-secure`, `postgres`, `mysql` and `mariadb`; `memory` and `fs` are refused by name). The opened handle has no lease method: take one with `persistant::kv::Lease::acquire(handle.kv(), key, owner, ttl)`, and `lease.token()` is the fencing token (`tests/registry_lease.rs`). `lock.process` is not offered by the registry; it has its own row from 0.9.27 and is used directly through `persistant_opendal::ProcessLock`.
* **A synchronous call** is served from 0.9.32 by `persistant::blocking::registry`: the same `providers`, and `open_named`
  returns a `KvHandle` with blocking `get`, `put`, `delete`, `put_if_absent`, `prefix_list`, `take`, `count` and the rest. It
  uses the worker of `blocking::Store` (one thread, a private single-threaded runtime), so it is safe from plain code, from many
  threads and from inside another runtime. **Keep one handle for the life of the program**: agentlife measured about 11 ms per
  write on the older facade because each write started a worker thread and a runtime, and opening per call would repeat that.

## Durability

`Durability::Process` (survives the process exiting or crashing) is what the example asks for, and it excludes `memory`
(`Volatile`). A program whose data must survive a power cut asks for `Durability::Machine`, which lists `mysql`, `postgres` and
`sqlite-full` (run on 0.9.28) with their recorded basis (`Listing::why()` prints it); `fs` is not listed there because no fsync is
asserted for it.

**Files that survive a power cut: `fs-durable` (Unix and Windows).** For the **blob** leaves (`blob.read`, `.write`, `.list`,
`.create_exclusive`, `.delete`, `.append`), `fs-durable` is listed at `Machine`. It opens `fs` with `OpendalBlob::sync_directories`, which
syncs the file and every directory from the key's up to the root before a change returns; the root must already exist durably.
Read the claim at its scope: `create_exclusive`, `write`, `replace_atomic`, `delete` and `append` of keys in new subdirectories each
survived 3 of 3 cuts of a Hyper-V guest on ext4 (300 acknowledged each; `matrix/opendal-machine.tsv`, backends
`opendal-fs-create`, `opendal-fs-sync-write`, `opendal-fs-sync-replace`, `opendal-fs-sync-delete`, `opendal-fs-sync-append`; for `delete`, every
acknowledged delete stayed done; `append` was cut with 20 records to a file). The same operations survived 3 of 3 cuts of a Windows Server 2025 guest on NTFS (`matrix/opendal-machine-windows.tsv`); there the stores without the directory flush held too, so that run does not show what the flush adds. **Unverified:** every other filesystem (ReFS, network shares), macOS,
host power loss, the disk's own volatile cache, torn sector writes. The key-value store over it is listed at `Machine` too:
`put` survived 3 of 3 cuts as a key-value operation (backend `opendal-fs-sync-kv`), while `delete` and `put_if_absent` rest on the blob
`delete` and `create_exclusive` rows beneath it. `fs` itself keeps its meaning. The id is not offered on other systems.

## Server backends: bound every call

A server can stall rather than fail. The registry says so for MySQL on a full disk: the call gets no answer and no error. A
program that opens `mysql`, `mariadb` or `postgres` with `open_named` and nothing else makes unbounded calls. Ask for
`kv.bounded_call` in the needs and pass a bound:

```rust
let options = OpenOptions::new().call_bound(std::time::Duration::from_secs(10));
let handle = registry::open_named_with(id, &endpoint, &needs, &options).await?;
```

A call that exceeds the bound returns `KvError::TimedOut` and a batch that timed out applied nothing; a single write that timed
out may or may not have taken effect. A bound is refused (`OpenError::BoundUnsupported`) for `memory` and `fs`, which have no
server to wait for. Without it, wrap each call in your own timeout.

## `fs` and keys that differ only by case

On a case-insensitive filesystem (NTFS and APFS by default) two keys that differ only by case would be **the same file** if a key were a
file path. Measured on Windows, 2026-10-23: `put("Key", "upper")` then `put("key", "lower")` then `get("Key")` returned `lower`. From
0.9.33 `open_named("fs", ..)` refused such a directory (`OpenError::CaseInsensitiveFilesystem`). **From 0.9.42 `fs` works there**: it
stores each key's bytes in lower-case hex (path segments of at most 100 characters, under `kvx/` in the directory), so no two keys share a
file whatever the filesystem does with case, separators, dots or reserved names (`CON`, `a:b`, `..`), a key such as `a` can sit beside
`a/b`, and bytewise order and prefixes are kept, so `ordered_scan` and `prefix_list` are unchanged. The price is a directory of hex names
that is not meant to be read by hand, and Windows' 260-character path limit applies to the whole path (root, `kvx/`, and two hex
characters per key byte). `OpenError::CaseInsensitiveFilesystem` is still defined so existing `match` arms compile; `open_named` no
longer returns it. A directory written by 0.9.41 or earlier (raw `kv/<key>` files) is **moved to the hex layout when it is opened**
(an exclusive copy, then a delete, so a newer value is never overwritten and repeating it is harmless); `KvOnBlob::migrate_raw_layout`
does the same for a program that uses the adapter itself.

## What to do with a configuration that already names a backend

Do not guess at the endpoint: a directory that held `Store` data holds `fs` data in the layout `KvOnBlob` uses (`kvx/<hex of the key>/-` with a
small envelope since 0.9.42; `kv/<key>` before), not the files `Store` wrote, so **existing data is not read by the new backend**. Moving is a one-time copy by the
program, and its order matters:

1. **Drain the old writers first.** A rolling upgrade, with old and new instances running together, loses writes: an old instance
   writes to the old layout after the copy, and new instances read only the new one. Stop every old instance (or make each write go
   to both stores until none is left), then copy.
2. **Copy, then verify, then switch.** Read every key from the old `Store`, `put` it through the registry, and compare the counts
   and the values (or a digest) before going on. The copy can be repeated: a `put` overwrites.
3. **Write the new id to your configuration last.** If the id is stored before the copy ends and the program stops, the next start
   opens the new layout and sees a store that is missing data. With the id written last, an interrupted migration simply runs again.
4. **Keep the old data** until the new store has been used for a while; delete it by a separate, deliberate step.

Between those, keep the old configuration value readable for one release: if no id is stored, map the old `Config` to the nearest id
(`Config::Fs` to `fs`), say so in the log, and do not write the id back until the copy has been verified.

## Why a program should do this at all

Today the three programs above cannot be given a SQLite or PostgreSQL store by their operators; the code says `Fs`.
With the registry they can, and the day PersistAnt gains a backend whose capabilities cover their needs, it appears
in their list without a code change.
