// SPDX-License-Identifier: MIT OR Apache-2.0
//! Statements are written once, in PostgreSQL SQL, and translated for the target by UniSQL
//! (`docs/DESIGN-KINDS.md` §5). A construct UniSQL refuses is an error here, never a fallback.

use persistant_relational::{Dialect, RelError, Value};
use std::collections::HashMap;
use std::sync::Mutex;
use unisql::{Allowance, Options};

/// The one table as MySQL and MariaDB get it, in PostgreSQL SQL for UniSQL's `CREATE TABLE` subset.
/// The `CHECK` is how the subset spells a bounded key: it writes `VARBINARY(1024)` (InnoDB indexes at
/// most 3072 bytes), compared bytewise. A longer key is rejected by the server (strict mode), not
/// truncated.
const MYSQL_DDL_SOURCE: &str = "CREATE TABLE IF NOT EXISTS persistant_kv (\
     k BYTEA PRIMARY KEY CHECK (octet_length(k) <= 1024), v BYTEA NOT NULL, expires_ms BIGINT)";

/// The one table, per dialect. MySQL and MariaDB are UniSQL's translation of `MYSQL_DDL_SOURCE`.
/// SQLite stays hand-written: UniSQL writes a `STRICT` table, which would change what a new database
/// accepts.
pub(crate) fn ddl(d: &Dialect) -> Result<Option<String>, RelError> {
    let target = match d {
        Dialect::Postgres => {
            return Ok(Some(
                "CREATE TABLE IF NOT EXISTS persistant_kv (\
                 k BYTEA PRIMARY KEY, v BYTEA NOT NULL, expires_ms BIGINT)"
                    .to_string(),
            ));
        }
        Dialect::Sqlite => {
            return Ok(Some(
                "CREATE TABLE IF NOT EXISTS persistant_kv (\
                 k BLOB PRIMARY KEY, v BLOB NOT NULL, expires_ms INTEGER)"
                    .to_string(),
            ));
        }
        Dialect::MySql => "mysql",
        Dialect::MariaDb => "mariadb",
        _ => return Ok(None),
    };
    unisql::translate_str(MYSQL_DDL_SOURCE, "postgres", target, &Options::default())
        .map(Some)
        .map_err(|e| RelError::Unsupported(format!("unisql: {e}")))
}

/// The schema the translator is told about: keys and values are bytes, never text.
const SCHEMA_DDL: &str =
    "CREATE TABLE persistant_kv (k BYTEA PRIMARY KEY, v BYTEA NOT NULL, expires_ms BIGINT)";

#[derive(Debug)]
pub(crate) struct Translator {
    dialect: Dialect,
    target: Option<&'static str>,
    /// Placeholders are a bare `?`: values bind in `Translation::param_order`.
    positional: bool,
    opts: Options,
    cache: Mutex<HashMap<String, (String, Vec<u32>)>>,
}

impl Translator {
    pub(crate) fn new(dialect: Dialect) -> Result<Self, RelError> {
        let target = match &dialect {
            Dialect::Postgres => None,
            Dialect::Sqlite => Some("sqlite"),
            Dialect::MySql => Some("mysql"),
            Dialect::MariaDb => Some("mariadb"),
            other => {
                return Err(RelError::Unsupported(format!(
                    "KvOnRelational has no translation to {other} yet"
                )));
            }
        };
        let schema = unisql::schema_from_ddl(SCHEMA_DDL, "postgres")
            .map_err(|e| RelError::Unsupported(format!("schema: {e}")))?
            .schema;
        // Each allowance is a named assumption, granted here and nowhere else:
        // - LenientCast: the only CAST is `EXTRACT(EPOCH ..) * 1000` to an integer, a number.
        // - ClockIsStatementStart: SQLite reads the clock once per statement; expiry only needs
        //   millisecond agreement across clients, not within one statement.
        // - UpsertAnyUniqueKey: `k` is the only unique key of the table.
        // MySQL has no `ON CONFLICT .. WHERE`, and its "rows affected" cannot tell an insert from a
        // no-op under sqlx's `CLIENT_FOUND_ROWS`: `KvOnRelational::claim_two_step` avoids both.
        let opts = Options::default()
            .with(Allowance::LenientCast)
            .with(Allowance::ClockIsStatementStart)
            .with(Allowance::UpsertAnyUniqueKey)
            .with_schema(schema);
        Ok(Translator {
            positional: matches!(dialect, Dialect::MySql | Dialect::MariaDb),
            dialect,
            target,
            opts,
            cache: Mutex::new(HashMap::new()),
        })
    }

    pub(crate) fn dialect(&self) -> &Dialect {
        &self.dialect
    }

    /// The statement and parameters to send. PostgreSQL is passed through unchanged. SQLite's
    /// placeholders are numbered (`?1`), so the values go as written; MySQL's are positional `?`,
    /// so the values are reordered by `Translation::param_order`.
    pub(crate) fn prepare(
        &self,
        sql: &str,
        params: &[Value],
    ) -> Result<(String, Vec<Value>), RelError> {
        let Some(target) = self.target else {
            return Ok((sql.to_string(), params.to_vec()));
        };
        let cached = self.cache.lock().ok().and_then(|c| c.get(sql).cloned());
        let (out, order) = match cached {
            Some(hit) => hit,
            None => {
                let t = unisql::translate(sql, "postgres", target, &self.opts)
                    .map_err(|e| RelError::Unsupported(format!("unisql: {e}")))?;
                let hit = (t.sql, t.param_order);
                if let Ok(mut c) = self.cache.lock() {
                    c.insert(sql.to_string(), hit.clone());
                }
                hit
            }
        };
        if !self.positional {
            return Ok((out, params.to_vec()));
        }
        // A source parameter used twice appears twice, in placeholder order.
        let mut bound = Vec::with_capacity(order.len());
        for n in order {
            let v = usize::try_from(n)
                .ok()
                .and_then(|n| n.checked_sub(1))
                .and_then(|i| params.get(i))
                .ok_or_else(|| {
                    RelError::Backend(format!("statement uses parameter {n}, none given"))
                })?;
            bound.push(v.clone());
        }
        Ok((out, bound))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mysql_and_mariadb_get_the_table_the_adapter_has_always_made() {
        let want = "CREATE TABLE IF NOT EXISTS `persistant_kv` (`k` VARBINARY(1024) NOT NULL, \
                    `v` LONGBLOB NOT NULL, `expires_ms` BIGINT, PRIMARY KEY (`k`)) ENGINE = InnoDB";
        for d in [Dialect::MySql, Dialect::MariaDb] {
            assert_eq!(ddl(&d).unwrap().as_deref(), Some(want), "{d}");
        }
    }

    /// ROADMAP row 59, the SQLite gap pinned: what UniSQL writes for the key-value table on SQLite, against
    /// the hand-written statement in `ddl`. Read with SQLite 3.53.4 (2026-12-15), the differences are:
    /// 1. `STRICT` (needs SQLite 3.37; a STRICT table refuses a TEXT value in a BLOB column, which the
    ///    hand-written table accepts);
    /// 2. `k` is `NOT NULL`: in the hand-written table `k BLOB PRIMARY KEY` accepts NULL, and two NULL keys
    ///    are two rows (SQLite's own rule for a non-STRICT table), so this one is a behaviour change;
    /// 3. identifiers are quoted, and `PRIMARY KEY (k)` is a table constraint: no effect on behaviour.
    ///
    /// The adapter binds bytes and never a NULL key, so none of these is reachable through it. If UniSQL
    /// gains an option to omit `STRICT`, this test names what is left to decide. Test only: nothing
    /// public changes, and `ddl` still returns the hand-written statement.
    #[test]
    fn unisql_sqlite_ddl_differs_from_the_hand_written_one_only_as_documented() {
        let source = "CREATE TABLE IF NOT EXISTS persistant_kv (\
                      k BYTEA PRIMARY KEY, v BYTEA NOT NULL, expires_ms BIGINT)";
        let theirs =
            unisql::translate_str(source, "postgres", "sqlite", &Options::default()).unwrap();
        assert_eq!(
            theirs,
            "CREATE TABLE IF NOT EXISTS \"persistant_kv\" (\"k\" BLOB NOT NULL, \"v\" BLOB NOT NULL, \
             \"expires_ms\" INTEGER, PRIMARY KEY (\"k\")) STRICT"
        );
        let hand = ddl(&Dialect::Sqlite).unwrap().unwrap();
        assert_eq!(
            hand,
            "CREATE TABLE IF NOT EXISTS persistant_kv (\
             k BLOB PRIMARY KEY, v BLOB NOT NULL, expires_ms INTEGER)"
        );
        // Same columns and types, once the three differences are undone (the known-bad control: with the
        // normalisation left out the two texts differ, so the comparison can fail).
        let normalised = theirs
            .replace('"', "")
            .replace(" STRICT", "")
            .replace("k BLOB NOT NULL", "k BLOB")
            .replace(", PRIMARY KEY (k))", ")")
            .replace("k BLOB,", "k BLOB PRIMARY KEY,");
        assert_ne!(theirs, hand);
        assert_eq!(normalised, hand);
    }
    /// Parity, `get` (ROADMAP row 59 follow-up): the statement `KvOnRelational::get` sends, per dialect,
    /// pinned; PostgreSQL is passed through unchanged. The text is what UniSQL 0.36.2 writes. The same
    /// statement run against live SQLite, beside an independent hand-written one, is
    /// `persistant-sqlx/tests/kv_get_parity.rs`. The known-bad control: a source statement with another
    /// key column translates to different text, so the pin can fail.
    #[test]
    fn get_translates_to_the_pinned_text_per_dialect() {
        let sql = crate::on_relational::get_sql();
        let key = [Value::Bytes(vec![1])];
        let want = [
            (Dialect::Postgres, sql.clone(), vec![Value::Bytes(vec![1])]),
            (
                Dialect::Sqlite,
                "SELECT \"v\" FROM \"persistant_kv\" WHERE (\"k\" = ?1) AND ((\"expires_ms\" IS NULL) OR \
                 (\"expires_ms\" > CAST(unixepoch('now', 'subsec') * 1000 AS INTEGER)))"
                    .to_string(),
                vec![Value::Bytes(vec![1])],
            ),
        ];
        for (d, text, params) in want {
            let (got, bound) = Translator::new(d.clone())
                .unwrap()
                .prepare(&sql, &key)
                .unwrap();
            assert_eq!((got, bound), (text, params), "{d}");
        }
        let mysql = "SELECT `v` FROM `persistant_kv` WHERE (`k` = ?) AND ((`expires_ms` IS NULL) OR \
                     (`expires_ms` > CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED)))";
        for d in [Dialect::MySql, Dialect::MariaDb] {
            let (got, bound) = Translator::new(d.clone())
                .unwrap()
                .prepare(&sql, &key)
                .unwrap();
            assert_eq!(got, mysql, "{d}");
            assert_eq!(bound, vec![Value::Bytes(vec![1])], "{d}");
        }
        let other = sql.replace("WHERE k = $1", "WHERE v = $1");
        let (changed, _) = Translator::new(Dialect::Sqlite)
            .unwrap()
            .prepare(&other, &key)
            .unwrap();
        assert!(changed.contains("(\"v\" = ?1)"), "control: {changed}");
    }
    /// Parity, `put`: the upsert per dialect, pinned. MySQL and MariaDB use `$3` twice, so the ttl is bound
    /// twice, in placeholder order (`Translation::param_order`). The live SQLite comparison is
    /// `persistant-sqlx/tests/kv_put_parity.rs`.
    #[test]
    fn put_translates_to_the_pinned_text_per_dialect() {
        let sql = crate::on_relational::put_sql();
        let params = [Value::Bytes(vec![1]), Value::Bytes(vec![2]), Value::Int(5)];
        let (got, bound) = Translator::new(Dialect::Postgres)
            .unwrap()
            .prepare(&sql, &params)
            .unwrap();
        assert_eq!(
            (got.as_str(), bound.as_slice()),
            (sql.as_str(), params.as_slice())
        );
        let (got, bound) = Translator::new(Dialect::Sqlite)
            .unwrap()
            .prepare(&sql, &params)
            .unwrap();
        assert_eq!(
            got,
            "INSERT INTO \"persistant_kv\" (\"k\", \"v\", \"expires_ms\") VALUES (?1, ?2, CASE WHEN ?3 < 0 THEN NULL \
             ELSE CAST(unixepoch('now', 'subsec') * 1000 AS INTEGER) + ?3 END) ON CONFLICT (\"k\") DO UPDATE SET \
             \"v\" = EXCLUDED.\"v\", \"expires_ms\" = EXCLUDED.\"expires_ms\""
        );
        assert_eq!(bound, params);
        for d in [Dialect::MySql, Dialect::MariaDb] {
            let (got, bound) = Translator::new(d.clone())
                .unwrap()
                .prepare(&sql, &params)
                .unwrap();
            assert_eq!(
                got,
                "INSERT INTO `persistant_kv` (`k`, `v`, `expires_ms`) VALUES (?, ?, CASE WHEN ? < 0 THEN NULL ELSE \
                 CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED) + ? END) ON DUPLICATE KEY UPDATE `v` = VALUES(`v`), \
                 `expires_ms` = VALUES(`expires_ms`)",
                "{d}"
            );
            assert_eq!(
                bound,
                vec![
                    Value::Bytes(vec![1]),
                    Value::Bytes(vec![2]),
                    Value::Int(5),
                    Value::Int(5)
                ],
                "{d}: the ttl is bound once per placeholder"
            );
        }
    }
    /// Parity, `delete`: the statement per dialect, pinned (PostgreSQL passes through). Live SQLite:
    /// `persistant-sqlx/tests/kv_delete_parity.rs`.
    #[test]
    fn delete_translates_to_the_pinned_text_per_dialect() {
        let sql = crate::on_relational::DELETE_SQL;
        let key = [Value::Bytes(vec![1])];
        let cases = [
            (Dialect::Postgres, sql),
            (
                Dialect::Sqlite,
                "DELETE FROM \"persistant_kv\" WHERE \"k\" = ?1",
            ),
            (Dialect::MySql, "DELETE FROM `persistant_kv` WHERE `k` = ?"),
            (
                Dialect::MariaDb,
                "DELETE FROM `persistant_kv` WHERE `k` = ?",
            ),
        ];
        for (d, want) in cases {
            let (got, bound) = Translator::new(d.clone())
                .unwrap()
                .prepare(sql, &key)
                .unwrap();
            assert_eq!(got, want, "{d}");
            assert_eq!(bound, key, "{d}");
        }
    }
    /// Parity, the conditional writes: the statements per dialect, pinned, read with UniSQL 0.36.2. The
    /// `put_if_absent` upsert has no MySQL form: UniSQL refuses it and names the allowance it would need
    /// (`upsert_where_as_if`), which is why `KvOnRelational` claims a key in two steps there; this pins the
    /// refusal, so a UniSQL release that translates it shows up here. Live SQLite:
    /// `persistant-sqlx/tests/kv_conditional_parity.rs`.
    #[test]
    fn conditional_writes_translate_to_the_pinned_text() {
        use crate::on_relational::{
            compare_and_delete_sql, compare_and_swap_sql, put_if_absent_sql,
        };
        const NOW_SQLITE: &str = "CAST(unixepoch('now', 'subsec') * 1000 AS INTEGER)";
        const NOW_MYSQL: &str = "CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED)";
        let b = |i: u8| Value::Bytes(vec![i]);
        let sqlite = Translator::new(Dialect::Sqlite).unwrap();
        let mysql = Translator::new(Dialect::MySql).unwrap();

        let (got, bound) = sqlite
            .prepare(&put_if_absent_sql(), &[b(0), b(1), Value::Int(7)])
            .unwrap();
        assert_eq!(
            got,
            format!(
                "INSERT INTO \"persistant_kv\" (\"k\", \"v\", \"expires_ms\") VALUES (?1, ?2, CASE WHEN ?3 < 0 THEN \
                 NULL ELSE {NOW_SQLITE} + ?3 END) ON CONFLICT (\"k\") DO UPDATE SET \"v\" = EXCLUDED.\"v\", \
                 \"expires_ms\" = EXCLUDED.\"expires_ms\" WHERE (\"persistant_kv\".\"expires_ms\" IS NOT NULL) AND \
                 (\"persistant_kv\".\"expires_ms\" <= {NOW_SQLITE})"
            )
        );
        assert_eq!(bound, vec![b(0), b(1), Value::Int(7)]);
        let refused = mysql
            .prepare(&put_if_absent_sql(), &[b(0), b(1), Value::Int(7)])
            .unwrap_err();
        assert!(
            refused.to_string().contains("upsert_where_as_if"),
            "MySQL put_if_absent: {refused}"
        );

        let swap = [b(0), b(1), b(2), Value::Int(7)];
        let (got, bound) = sqlite.prepare(&compare_and_swap_sql(), &swap).unwrap();
        assert_eq!(
            got,
            format!(
                "UPDATE \"persistant_kv\" SET \"v\" = ?3, \"expires_ms\" = CASE WHEN ?4 < 0 THEN NULL ELSE {NOW_SQLITE} + ?4 \
                 END WHERE ((\"k\" = ?1) AND (\"v\" = ?2)) AND ((\"expires_ms\" IS NULL) OR (\"expires_ms\" > {NOW_SQLITE}))"
            )
        );
        assert_eq!(bound, swap);
        let (got, bound) = mysql.prepare(&compare_and_swap_sql(), &swap).unwrap();
        assert_eq!(
            got,
            format!(
                "UPDATE `persistant_kv` SET `v` = ?, `expires_ms` = CASE WHEN ? < 0 THEN NULL ELSE {NOW_MYSQL} + ? END \
                 WHERE ((`k` = ?) AND (`v` = ?)) AND ((`expires_ms` IS NULL) OR (`expires_ms` > {NOW_MYSQL}))"
            )
        );
        // `?` is positional: v, ttl (twice: the test and the sum), k, expected.
        assert_eq!(bound, vec![b(2), Value::Int(7), Value::Int(7), b(0), b(1)]);

        let del = [b(0), b(1)];
        let (got, bound) = sqlite.prepare(&compare_and_delete_sql(), &del).unwrap();
        assert_eq!(
            got,
            format!(
                "DELETE FROM \"persistant_kv\" WHERE ((\"k\" = ?1) AND (\"v\" = ?2)) AND ((\"expires_ms\" IS NULL) OR \
                 (\"expires_ms\" > {NOW_SQLITE}))"
            )
        );
        assert_eq!(bound, del);
        let (got, bound) = mysql.prepare(&compare_and_delete_sql(), &del).unwrap();
        assert_eq!(
            got,
            format!(
                "DELETE FROM `persistant_kv` WHERE ((`k` = ?) AND (`v` = ?)) AND ((`expires_ms` IS NULL) OR \
                 (`expires_ms` > {NOW_MYSQL}))"
            )
        );
        assert_eq!(bound, del);
    }
    /// Parity, the scans: the statement behind every scan and `count` (`list_query`), per dialect. PostgreSQL's
    /// `ORDER BY k` sorts NULLs last, and UniSQL spells that out: `NULLS LAST` on SQLite (which needs SQLite
    /// 3.30) and `(k IS NULL), k` on MySQL and MariaDB. `k` is never NULL, so the extra term changes no
    /// result. The same scans against live SQLite, compared with a model: `persistant-sqlx/tests/kv_scan_parity.rs`.
    #[test]
    fn scans_translate_to_the_pinned_text() {
        let (sql, params) = crate::on_relational::list_query("k, v", "a", Some("ab"), 2);
        const NOW_SQLITE: &str = "CAST(unixepoch('now', 'subsec') * 1000 AS INTEGER)";
        const NOW_MYSQL: &str = "CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED)";
        let (got, bound) = Translator::new(Dialect::Sqlite)
            .unwrap()
            .prepare(&sql, &params)
            .unwrap();
        assert_eq!(
            got,
            format!(
                "SELECT \"k\", \"v\" FROM \"persistant_kv\" WHERE (((\"k\" >= ?1) AND ((\"expires_ms\" IS NULL) OR \
                 (\"expires_ms\" > {NOW_SQLITE}))) AND (\"k\" < ?2)) AND (\"k\" > ?3) ORDER BY \"k\" NULLS LAST LIMIT ?4"
            )
        );
        assert_eq!(bound, params);
        for d in [Dialect::MySql, Dialect::MariaDb] {
            let (got, bound) = Translator::new(d.clone())
                .unwrap()
                .prepare(&sql, &params)
                .unwrap();
            assert_eq!(
                got,
                format!(
                    "SELECT `k`, `v` FROM `persistant_kv` WHERE (((`k` >= ?) AND ((`expires_ms` IS NULL) OR \
                     (`expires_ms` > {NOW_MYSQL}))) AND (`k` < ?)) AND (`k` > ?) ORDER BY (`k` IS NULL), `k` LIMIT ?"
                ),
                "{d}"
            );
            assert_eq!(bound, params, "{d}: every parameter is used once, in order");
        }
        // PostgreSQL passes through unchanged.
        let (got, _) = Translator::new(Dialect::Postgres)
            .unwrap()
            .prepare(&sql, &params)
            .unwrap();
        assert_eq!(got, sql);
    }
    /// Parity, `claim_two_step` (the MySQL and MariaDB `put_if_absent`): the two statements, pinned. MySQL's `?` is
    /// positional, so the parameters come in placeholder order, not `$n` order: the reclaim binds
    /// `[value, ttl, ttl, key]`, the insert `[key, value, ttl, ttl]`. A mix-up here stores a value under the wrong
    /// key or an expiry that is the key's bytes, and only a server shows it; this pins the order. No live run:
    /// `kv_on_mysql` and the `mariadb` CI job run the claim against real servers.
    #[test]
    fn the_two_step_claim_binds_its_parameters_in_placeholder_order() {
        use crate::on_relational::{claim_insert_sql, claim_reclaim_sql};
        const NOW: &str = "CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED)";
        let (k, v, ttl) = (Value::Bytes(vec![0]), Value::Bytes(vec![1]), Value::Int(7));
        let params = [k.clone(), v.clone(), ttl.clone()];
        for d in [Dialect::MySql, Dialect::MariaDb] {
            let tr = Translator::new(d.clone()).unwrap();
            let (got, bound) = tr.prepare(&claim_reclaim_sql(), &params).unwrap();
            assert_eq!(
                got,
                format!(
                    "UPDATE `persistant_kv` SET `v` = ?, `expires_ms` = CASE WHEN ? < 0 THEN NULL ELSE {NOW} + ? END \
                     WHERE ((`k` = ?) AND (`expires_ms` IS NOT NULL)) AND (`expires_ms` <= {NOW})"
                ),
                "{d}"
            );
            assert_eq!(
                bound,
                vec![v.clone(), ttl.clone(), ttl.clone(), k.clone()],
                "{d}: reclaim order"
            );
            let (got, bound) = tr.prepare(&claim_insert_sql(), &params).unwrap();
            assert_eq!(
                got,
                format!(
                    "INSERT INTO `persistant_kv` (`k`, `v`, `expires_ms`) VALUES (?, ?, CASE WHEN ? < 0 THEN NULL \
                     ELSE {NOW} + ? END)"
                ),
                "{d}"
            );
            assert_eq!(
                bound,
                vec![k.clone(), v.clone(), ttl.clone(), ttl.clone()],
                "{d}: insert order"
            );
            // Control: the two orders differ, so a test that bound both alike would fail one of them.
            assert_ne!(
                tr.prepare(&claim_reclaim_sql(), &params).unwrap().1,
                tr.prepare(&claim_insert_sql(), &params).unwrap().1
            );
        }
    }
    /// Parity, `batch`'s `Require` read: the pinned `get` statement plus `FOR UPDATE` on the server dialects, so the
    /// precondition holds the row's lock until the batch commits; SQLite has no row locks and no suffix. `batch` and
    /// `batch_in` build their put, put-if-absent and delete from the same functions the single-key tests pin.
    #[test]
    fn the_batch_require_read_locks_the_row_on_server_dialects() {
        use crate::on_relational::{get_sql, lock_suffix};
        let p = [Value::Bytes(vec![0])];
        let pg = "SELECT v FROM persistant_kv WHERE k = $1 AND (expires_ms IS NULL OR expires_ms > CAST(EXTRACT(EPOCH FROM clock_timestamp()) * 1000 AS BIGINT)) FOR UPDATE";
        let my = "SELECT `v` FROM `persistant_kv` WHERE (`k` = ?) AND ((`expires_ms` IS NULL) OR (`expires_ms` > CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED))) FOR UPDATE";
        for (d, want) in [
            (Dialect::Postgres, pg),
            (Dialect::MySql, my),
            (Dialect::MariaDb, my),
        ] {
            let tr = Translator::new(d.clone()).unwrap();
            let (got, bound) = tr
                .prepare(&format!("{}{}", get_sql(), lock_suffix(&d)), &p)
                .unwrap();
            assert_eq!(got, want, "{d}");
            assert_eq!(bound, p.to_vec(), "{d}");
        }
        assert_eq!(lock_suffix(&Dialect::Sqlite), "");
        // Control: without the suffix the text differs, so the pin is not matching a prefix.
        let tr = Translator::new(Dialect::MySql).unwrap();
        assert_ne!(tr.prepare(&get_sql(), &p).unwrap().0, my);
    }
    /// Parity, `ttl_remaining`, `purge_expired` and `count`: the statements per dialect, pinned (PostgreSQL passes
    /// through), read with UniSQL 0.36.2. `count` has no `ORDER BY` and no `LIMIT`; its upper bound is bound once, in
    /// placeholder order. Live SQLite: `persistant-sqlx/tests/kv_expiry_count_parity.rs`. The known-bad control: a
    /// source statement with `<=` for `<` in the purge translates to different text, so the pin can fail.
    #[test]
    fn ttl_remaining_purge_and_count_translate_to_the_pinned_text() {
        use crate::on_relational::{count_query, purge_expired_sql, ttl_remaining_sql};
        const NOW_SQLITE: &str = "CAST(unixepoch('now', 'subsec') * 1000 AS INTEGER)";
        const NOW_MYSQL: &str = "CAST(UNIX_TIMESTAMP(SYSDATE(3)) * 1000 AS SIGNED)";
        let k = [Value::Bytes(vec![1])];
        let sqlite = Translator::new(Dialect::Sqlite).unwrap();
        assert_eq!(
            sqlite.prepare(&ttl_remaining_sql(), &k).unwrap(),
            (
                format!(
                    "SELECT \"expires_ms\" - {NOW_SQLITE} FROM \"persistant_kv\" WHERE ((\"k\" = ?1) AND \
                     (\"expires_ms\" IS NOT NULL)) AND (\"expires_ms\" > {NOW_SQLITE})"
                ),
                k.to_vec()
            )
        );
        assert_eq!(
            sqlite.prepare(&purge_expired_sql(), &[]).unwrap(),
            (
                format!(
                    "DELETE FROM \"persistant_kv\" WHERE (\"expires_ms\" IS NOT NULL) AND (\"expires_ms\" <= {NOW_SQLITE})"
                ),
                vec![]
            )
        );
        let (cq, cp) = count_query("a");
        assert_eq!(cp, vec![Value::Bytes(vec![97]), Value::Bytes(vec![98])]);
        assert_eq!(
            sqlite.prepare(&cq, &cp).unwrap(),
            (
                format!(
                    "SELECT COUNT(*) FROM \"persistant_kv\" WHERE ((\"k\" >= ?1) AND ((\"expires_ms\" IS NULL) OR \
                     (\"expires_ms\" > {NOW_SQLITE}))) AND (\"k\" < ?2)"
                ),
                cp.clone()
            )
        );
        for d in [Dialect::MySql, Dialect::MariaDb] {
            let tr = Translator::new(d.clone()).unwrap();
            assert_eq!(
                tr.prepare(&ttl_remaining_sql(), &k).unwrap(),
                (
                    format!(
                        "SELECT `expires_ms` - {NOW_MYSQL} FROM `persistant_kv` WHERE ((`k` = ?) AND \
                         (`expires_ms` IS NOT NULL)) AND (`expires_ms` > {NOW_MYSQL})"
                    ),
                    k.to_vec()
                ),
                "{d}"
            );
            assert_eq!(
                tr.prepare(&purge_expired_sql(), &[]).unwrap(),
                (
                    format!(
                        "DELETE FROM `persistant_kv` WHERE (`expires_ms` IS NOT NULL) AND (`expires_ms` <= {NOW_MYSQL})"
                    ),
                    vec![]
                ),
                "{d}"
            );
            assert_eq!(
                tr.prepare(&cq, &cp).unwrap(),
                (
                    format!(
                        "SELECT COUNT(*) FROM `persistant_kv` WHERE ((`k` >= ?) AND ((`expires_ms` IS NULL) OR \
                         (`expires_ms` > {NOW_MYSQL}))) AND (`k` < ?)"
                    ),
                    cp.clone()
                ),
                "{d}"
            );
        }
        // A prefix with no upper bound (all 0xFF bytes) has one parameter and no `k < ?` term.
        let (open_q, open_p) = count_query("");
        assert_eq!(open_p.len(), 1);
        assert!(!sqlite.prepare(&open_q, &open_p).unwrap().0.contains("?2"));
        // PostgreSQL passes through unchanged.
        let pg = Translator::new(Dialect::Postgres).unwrap();
        for (q, p) in [
            (ttl_remaining_sql(), k.to_vec()),
            (purge_expired_sql(), vec![]),
            (cq.clone(), cp.clone()),
        ] {
            assert_eq!(pg.prepare(&q, &p).unwrap(), (q.clone(), p));
        }
        // Control: another comparison in the source gives other text.
        let other = purge_expired_sql().replace("<= CAST", "< CAST");
        assert!(
            sqlite
                .prepare(&other, &[])
                .unwrap()
                .0
                .contains("\"expires_ms\" < ")
        );
    }
}

#[cfg(test)]
mod mutation_survivor_tests {
    use super::*;

    #[test]
    fn postgres_gets_its_own_table_and_not_the_nothing_of_an_unknown_dialect() {
        let sql = ddl(&Dialect::Postgres).unwrap().expect("a table");
        assert!(sql.contains("k BYTEA PRIMARY KEY"), "{sql}");
        assert!(sql.contains("expires_ms BIGINT"), "{sql}");
    }
}
