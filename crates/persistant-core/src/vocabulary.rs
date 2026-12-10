// SPDX-License-Identifier: MIT OR Apache-2.0
//! The seed vocabulary: the ids of `docs/DESIGN-KINDS.md` §2.2 that are not `rel.*` constructs
//! (those are UniSQL's leaf ids), each with its written contract.
//!
//! Nothing here is *on* for any backend. An id claims nothing until a row in a matrix says a test
//! passed (§2.1). The list is a seed, not the boundary: ids are added by feature-space coverage,
//! never changed in meaning, and a contract here is the sentence a test must satisfy.

use crate::CapabilityId;

/// `(id, contract)`.
pub const SEED: &[(&str, &str)] = &[
    (
        "blob.read",
        "get returns exactly the bytes last written under the key, or reports the key absent",
    ),
    (
        "blob.write",
        "put stores the bytes under the key; a later read returns them",
    ),
    (
        "blob.delete",
        "delete removes the key; a later read reports it absent; deleting an absent key is not an error",
    ),
    (
        "blob.stat",
        "stat returns the length of the value under the key without reading it, or reports it absent",
    ),
    (
        "blob.list",
        "list returns every key with a literal prefix in ascending bytewise order, in pages with a continuation",
    ),
    (
        "blob.replace_atomic",
        "a concurrent reader sees the old value or the new value, never a mix, and a crash leaves one of them",
    ),
    (
        "blob.replace_atomic.concurrent_read",
        "a concurrent reader sees the whole old value or the whole new value, never a mix of the two",
    ),
    (
        "blob.create_exclusive",
        "a write that names itself exclusive succeeds for exactly one of any number of concurrent writers",
    ),
    (
        "blob.create_exclusive_atomic",
        "as blob.create_exclusive, and the content is fully visible the moment the key exists",
    ),
    (
        "blob.durable",
        "an acknowledged write, and its parent directory entry, survive loss of power",
    ),
    (
        "blob.file_mode",
        "a value created with an owner-only mode is not readable by another user",
    ),
    (
        "blob.delete_erased",
        "a key removed this way has had the bytes of its value overwritten in place before the name was removed, read back through a second link to the same file; not a claim about copies a file system, snapshot or backup keeps",
    ),
    (
        "blob.append",
        "appended bytes are added after the existing bytes in call order",
    ),
    (
        "blob.append.concurrent_whole",
        "of concurrent appends to one key, every call's bytes appear whole and exactly once, none interleaved with another's",
    ),
    (
        "blob.read_range",
        "the bytes from an offset for a length are returned without reading the rest, a range past the end returns what exists, and an absent key is reported absent",
    ),
    (
        "blob.read_range.consistent",
        "a range read that names the version tag from stat fails if the value was replaced since, even by a value of the same length",
    ),
    (
        "blob.write_stream",
        "a value written in chunks through a handle is visible only after finish, abort or drop leaves the old value and no listed staging",
    ),
    (
        "blob.write_stream.atomic",
        "as blob.write_stream, and finish replaces so that a concurrent reader sees the whole old value or the whole new value, never a mix",
    ),
    (
        "blob.max_value_size",
        "one value of the stated size is stored and returned intact",
    ),
    (
        "kv.get",
        "get returns the value last put under the key, or reports it absent",
    ),
    (
        "kv.put",
        "put stores the value under the key, replacing any earlier value",
    ),
    (
        "kv.delete",
        "delete removes the key and a later get reports it absent",
    ),
    (
        "storage.secure_delete",
        "content a statement deletes or overwrites is zeroed in the database file as it is freed, so neither a delete nor an overwrite leaves the old bytes there, read back from the files; not a claim about a write-ahead log, a rollback journal's pre-images, or copies a file system, snapshot or backup keeps",
    ),
    (
        "text.index",
        "a text index over a key-value store keeps its postings, document lengths and corpus totals equal to what the documents put, replaced and removed say, after every operation and under concurrent writers, from one atomic batch per change; ranking is the consumer's",
    ),
    (
        "text.index.erased",
        "documents removed from a text index this way have had their terms, which are the keys of their postings, and their records overwritten in the same atomic batch that removed them, read back from the files; not a claim about copies a file system, snapshot or backup keeps, or about terms an earlier plain statement removed",
    ),
    (
        "kv.delete_erased",
        "a key removed this way has had the stored bytes of its value overwritten, or on a database the freed pages and the write-ahead log, before the key was removed, read back from the files; not a claim about copies a file system, snapshot or backup keeps",
    ),
    (
        "kv.ttl",
        "an entry written with a time to live is invisible to get and to listing once it has expired",
    ),
    (
        "kv.purge_expired",
        "expired entries are physically removed and the number removed is returned; a live entry is never removed",
    ),
    (
        "kv.ttl_remaining",
        "the remaining time to live of a live entry can be read back",
    ),
    (
        "kv.put_if_absent",
        "of any number of concurrent put_if_absent calls for one key, exactly one succeeds",
    ),
    (
        "kv.compare_and_swap",
        "an update applies only if the value is still the one the caller read",
    ),
    (
        "kv.compare_and_delete",
        "a live value equal to the expected one is removed for exactly one of any number of concurrent callers; any other value is left alone",
    ),
    (
        "kv.in_relational_transaction",
        "get, put, delete, put_if_absent, compare_and_swap and compare_and_delete run inside the caller's relational transaction: it sees its own writes, another connection sees none until commit, and a rollback or a drop without commit leaves nothing; not a claim about isolation above read committed, or about a transaction begun on another database",
    ),
    (
        "kv.index",
        "a record and its secondary index entries are written, replaced and removed in one batch, so a lookup by index entry finds exactly the records that exist, a replace expecting a stale value changes nothing, and of concurrent replaces of one value exactly one wins and leaves its own entries",
    ),
    (
        "kv.rate_window",
        "a sliding-window limit and a token bucket, kept in one key and updated by compare-and-swap, allow exactly their limit of requests when any number race for the last slots, a refused request records nothing, and a slot frees on schedule",
    ),
    (
        "kv.cas_record",
        "a read-modify-write on one key, retried on compare-and-swap until it commits, lands every update exactly once when any number race, passes an absent key as none, writes nothing when the closure declines, and is refused rather than approximated where compare-and-swap is not on",
    ),
    (
        "kv.take",
        "get-and-delete returns the value to exactly one of any number of concurrent callers",
    ),
    (
        "kv.batch_atomic.rollback",
        "a batch applies entirely or not at all: a failed precondition changes nothing, and of concurrent batches requiring the same value exactly one applies",
    ),
    (
        "kv.batch_atomic.concurrent_read",
        "one ordered scan with values sees all of a concurrent batch's writes or none of them",
    ),
    (
        "kv.batch_atomic.optimistic_sequence",
        "concurrent read-then-batch(Require, Put) callers, retrying on a refused batch, are each given a distinct sequence number: no lost update",
    ),
    (
        "kv.batch_atomic.absent_race",
        "concurrent committers that read a key, then batch a Require of what they read and writes, racing for a key that starts absent: each is answered true or false and none is handed an error (a deadlock victim, say), and no commit is lost",
    ),
    (
        "rel.values",
        "integers, text, bytes and floats written as parameters come back as written, and a NULL comes back as NULL",
    ),
    (
        "rel.transaction",
        "a committed write is visible, a rolled-back write is not, and a transaction dropped without commit rolls back",
    ),
    (
        "rel.error.unique",
        "a duplicate key is reported as a unique violation, not as an opaque backend error",
    ),
    (
        "rel.error.deadlock",
        "two transactions that each wait for a row the other has updated are broken by the server: exactly one is refused as a deadlock victim (RelError::Deadlock, not an opaque backend error) and the other completes and commits; absent where the engine has a single write lock and so no cycle (SQLite)",
    ),
    (
        "rel.error.constraint_name",
        "a unique, a foreign-key and a check violation each report the name of the constraint the schema declared (RelError::constraint); absent where the driver reports no name",
    ),
    (
        "rel.error.not_null",
        "NULL written to a NOT NULL column, or the column left out, is reported as a not-null violation (RelError::NotNullViolation), and a CHECK violation on the same table is still a check violation",
    ),
    (
        "rel.error.unavailable",
        "a transaction whose connection the server killed reports its next statement as the server being unavailable (RelError::Unavailable); absent where there is no server connection (SQLite)",
    ),
    (
        "rel.foreign_key",
        "a reference to a missing row is rejected as a foreign key violation, and so is deleting a referenced row",
    ),
    (
        "rel.check_constraint",
        "a row violating a CHECK constraint is rejected as a check violation",
    ),
    (
        "rel.isolation.no_dirty_read",
        "a write inside an open transaction is invisible to every other connection until it commits, and visible after",
    ),
    (
        "rel.isolation.repeatable_read",
        "inside one transaction a row read twice reads the same and a table counted twice counts the same, though another connection committed an update and an insert in between",
    ),
    (
        "rel.isolation.serializable",
        "concurrent serializable transactions behave as if run one at a time: PostgreSQL refuses one of two write-skew transactions, MySQL locks what a serializable transaction reads; absent on SQLite, whose single write lock is not probed",
    ),
    (
        "rel.migrate.apply",
        "migrations are applied in version order, the ledger lists them, and a second run applies nothing and does not run them again",
    ),
    (
        "rel.migrate.checksum",
        "changing the text of an applied migration is refused as a checksum mismatch, not silently re-run or ignored",
    ),
    (
        "rel.migrate.newer",
        "a program that knows fewer migrations than the database has applied is refused rather than run against a newer schema",
    ),
    (
        "rel.migrate.atomic",
        "a migration whose statements fail part-way leaves none of its row changes, keeps the migrations before it, and is reported as a classified failure",
    ),
    (
        "rel.migrate.ddl_atomic",
        "a migration that fails part-way also leaves none of the tables it created; absent where DDL commits implicitly (MySQL, MariaDB)",
    ),
    (
        "rel.migrate.concurrent",
        "two migrators started at once against one database apply each migration exactly once between them and both finish cleanly; none runs twice",
    ),
    (
        "rel.savepoint",
        "inside a transaction, rolling back to a savepoint undoes the work after it, keeps the work before it, and the transaction still commits",
    ),
    (
        "rel.row_lock",
        "a row locked FOR UPDATE by an open transaction cannot be locked by another connection until that transaction ends; absent where the engine has no row locks (SQLite)",
    ),
    (
        "rel.skip_locked",
        "SELECT .. FOR UPDATE SKIP LOCKED on another connection returns, without waiting, exactly the rows no open transaction holds locked, and all of them once it ends; absent where the engine has no row locks (SQLite)",
    ),
    (
        "rel.advisory_lock",
        "a named lock taken by an open transaction (pg_advisory_xact_lock(hashtext(name))) cannot be taken by another connection until that transaction commits or rolls back, a different name is not held, and the holder can take its own lock again; absent where the engine has no transaction-scoped named lock (SQLite, MySQL, MariaDB)",
    ),
    (
        "rel.trigger",
        "a BEFORE UPDATE row trigger that raises an error stops the update it forbids, inside and outside a transaction, leaves the row unchanged, and lets a permitted update through",
    ),
    (
        "rel.unique_index.partial",
        "a unique index with a WHERE predicate refuses a duplicate among the rows the predicate selects, as a unique violation, and allows it among the other rows; absent where the engine has no partial index (MySQL, MariaDB)",
    ),
    (
        "rel.unique_index.expression",
        "a unique index on lower(trim(column)) refuses a value that differs only in case and surrounding spaces, as a unique violation; absent where the engine has no index on an expression (MariaDB)",
    ),
    (
        "rel.session_setting",
        "a setting made for one transaction (set_config(name, value, true)) is read by a trigger inside that transaction, is not seen by another connection, and is gone after commit or rollback; absent where the engine has no transaction-local setting (SQLite, MySQL, MariaDB)",
    ),
    (
        "rel.json",
        "a JSON column refuses text that is not JSON and a query can filter on a field of the stored document; absent where the engine has no JSON column type (SQLite)",
    ),
    (
        "rel.array",
        "a text array column refuses text that is not an array and a query can filter on one whole element of it; absent where the engine has no array column type (SQLite, MySQL, MariaDB)",
    ),
    (
        "rel.catalog",
        "the engine's catalog lists, by name, a trigger and a stored function the program created, and lists neither once they are dropped; absent where the engine has no stored functions (SQLite)",
    ),
    (
        "rel.bulk_copy",
        "rows are loaded from a stream the program writes and read back as a stream (COPY FROM STDIN and COPY TO STDOUT), with quotes, line breaks, NULL and the empty string intact; PostgreSQL only",
    ),
    (
        "rel.upsert_where",
        "INSERT .. ON CONFLICT (key) DO UPDATE .. WHERE updates the existing row only when the condition holds, and inserts when the row is absent; absent where the dialect has no such clause (MySQL, MariaDB)",
    ),
    (
        "kv.durability.process",
        "a write acknowledged as stored is still there after the writing process is killed hard and the store is opened again; says nothing about power loss or an operating-system crash (that is the Machine class, declared not verified)",
    ),
    (
        "kv.durability.machine",
        "a write acknowledged as stored is still there after the guest operating system loses power (a Hyper-V guest turned off with no shutdown) and boots again; the known-bad control (SQLite synchronous=OFF) loses its writes in the same run. Says nothing about host power loss, NTFS or Windows flush behaviour, the physical disk's own cache, torn sector writes, or remote object stores",
    ),
    (
        "kv.bounded_call",
        "a per-call timeout is configured and holds: a call blocked on a lock returns an error naming the timeout within the bound (never a hang), a batch that timed out left nothing applied, and the next call works once the block is gone. Declared only when a timeout is configured; says nothing about a call that was already past the point of no return on the server (the outcome of a timed-out commit is unknown)",
    ),
    (
        "kv.ordered_scan_values",
        "an ordered scan returns each key's value with it, in ascending bytewise key order, in pages, from one consistent snapshot",
    ),
    (
        "kv.batch_atomic",
        "several keys written in one call are all visible or none is, to every reader, including after a crash",
    ),
    (
        "kv.ordered_scan",
        "a range or prefix scan returns keys in ascending bytewise order, in pages, each key once",
    ),
    (
        "kv.prefix_list",
        "a prefix listing returns every key present throughout at least once, bounded per page, order unspecified, expired entries never",
    ),
    (
        "kv.prefix_list.exactly_once",
        "as kv.prefix_list, and no key is returned twice",
    ),
    (
        "kv.count",
        "the number of live keys under a prefix is returned",
    ),
    (
        "lock.fencing",
        "each later holder of one lease key gets a token strictly greater than every earlier holder, including one that lapsed and one that lost a race, so a resource that refuses a lower token than it has seen refuses a stale holder",
    ),
    (
        "lock.lease",
        "an exclusive lease has an owner token and an expiry and is safely reclaimed after it",
    ),
    (
        "lock.process",
        "a lock is held until the holding process dies, with no staleness",
    ),
    (
        "storage.no_plaintext_at_rest",
        "a canary value written through the layer is not found as raw bytes in the data directory, log or temp files",
    ),
    (
        "ops.pitr",
        "the data can be restored to a chosen instant and equals a snapshot taken at that instant",
    ),
    (
        "rel.source_dialect",
        "statements written in the named dialect are accepted and translated for this backend",
    ),
];

/// The seed as validated ids. Panics only if [`SEED`] has an invalid id, which a test forbids.
pub fn seed() -> Vec<(CapabilityId, &'static str)> {
    SEED.iter()
        .map(|(id, contract)| (CapabilityId::new(*id).expect("seed id is valid"), *contract))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_seed_id_is_valid_unique_and_has_a_contract() {
        let mut seen = BTreeSet::new();
        for (id, contract) in SEED {
            assert!(CapabilityId::new(*id).is_ok(), "{id}");
            assert!(seen.insert(*id), "duplicate {id}");
            assert!(
                contract.split_whitespace().count() >= 5,
                "{id}: contract too thin"
            );
        }
        assert_eq!(seed().len(), SEED.len());
    }

    #[test]
    fn carries_what_the_mailbox_contract_needs() {
        // Synapse's MailStore (PM notice 2026-10-14): atomic multi-key transaction, ordered
        // composite-key scan, no-clobber atomic publish, 0600 file mode, OS file lock.
        for want in [
            "kv.batch_atomic",
            "kv.ordered_scan",
            "blob.create_exclusive_atomic",
            "blob.file_mode",
            "lock.process",
        ] {
            assert!(
                SEED.iter().any(|(id, _)| *id == want),
                "control: {want} must be present"
            );
        }
        assert!(
            !SEED.iter().any(|(id, _)| *id == "mailbox.redb"),
            "control: the check can fail"
        );
    }
}
