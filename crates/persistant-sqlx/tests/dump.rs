// SPDX-License-Identifier: MIT OR Apache-2.0
//! `persistant_sqlx::dump` against a real PostgreSQL.
//!
//! Needs `PERSISTANT_TEST_DATABASE_URL` and a role with `CREATEDB` and `CREATEROLE`. Without the
//! variable these tests print a note and pass, **unless** `PERSISTANT_REQUIRE_DATABASE=1`.

use persistant_core::Secret;
use persistant_relational::RelationalBackend;
use persistant_sqlx::dump::{
    DumpError, DumpOptions, Encryption, RestoreOptions, TableDigest, check, dump, restore,
    table_digests,
};
use persistant_sqlx::{PgBackend, TestDb};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const PASS: &str = "a passphrase for tests only";
/// Text that is in a row and must not be readable in an encrypted dump.
const MARKER: &str = "Wilhelmina Featherstonehaugh";

async fn admin() -> Option<PgBackend> {
    match std::env::var("PERSISTANT_TEST_DATABASE_URL") {
        Ok(url) => Some(PgBackend::connect(&url).await.expect("connect")),
        Err(_) => {
            assert!(
                std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
                "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
            );
            eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
            None
        }
    }
}

async fn sql(db: &TestDb, statement: &str) {
    db.backend()
        .execute(statement, &[])
        .await
        .unwrap_or_else(|e| panic!("{statement}: {e:?}"));
}

async fn count(db: &TestDb, query: &str) -> i64 {
    let rows = db.backend().query(query, &[]).await.expect(query);
    rows[0].get::<i64>(0).expect(query)
}

/// A schema with what a restore can get wrong: a parent and a child (named so that alphabetical
/// order is the wrong load order), a self-reference, an identity sequence, a generated column, a
/// trigger that would change rows if it fired during the load, a disabled trigger, a partitioned
/// table, a table without a primary key, and a seeded table.
async fn schema(db: &TestDb) {
    for s in [
        "CREATE TABLE z_families (id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY, name text NOT NULL)",
        "CREATE TABLE a_children (id int PRIMARY KEY, family bigint NOT NULL REFERENCES z_families(id), \
         sibling int REFERENCES a_children(id), note text, seen timestamptz, score float8, photo bytea, \
         label text GENERATED ALWAYS AS (upper(note)) STORED)",
        "CREATE TABLE audit (what text)",
        "CREATE FUNCTION stamp() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN NEW.note := 'changed by trigger'; RETURN NEW; END $$",
        "CREATE TRIGGER stamp BEFORE INSERT ON a_children FOR EACH ROW EXECUTE FUNCTION stamp()",
        "CREATE TRIGGER stamp_off BEFORE UPDATE ON a_children FOR EACH ROW EXECUTE FUNCTION stamp()",
        "ALTER TABLE a_children DISABLE TRIGGER stamp_off",
        "CREATE TABLE events (day int NOT NULL, n int) PARTITION BY RANGE (day)",
        "CREATE TABLE events_early PARTITION OF events FOR VALUES FROM (0) TO (100)",
        "CREATE TABLE events_late PARTITION OF events FOR VALUES FROM (100) TO (200)",
        "CREATE TABLE settings (key text PRIMARY KEY, value text)",
        "INSERT INTO settings VALUES ('name', 'default')",
    ] {
        sql(db, s).await;
    }
}

async fn fill(db: &TestDb) {
    let families = format!(
        "INSERT INTO z_families (name) VALUES ('{MARKER}'), (E'two\\nlines\\tand a \\\\ slash'), ('')"
    );
    for s in [
        families.as_str(),
        "ALTER TABLE a_children DISABLE TRIGGER stamp",
        "INSERT INTO a_children VALUES (1, 1, NULL, 'first', '2026-03-01 12:00:00+05', 0.1, '\\x00ff10'), \
         (2, 1, 1, NULL, NULL, 'NaN', NULL), (3, 2, 2, 'né 🐜', 'infinity', 0.5, '')",
        "ALTER TABLE a_children ENABLE TRIGGER stamp",
        "INSERT INTO audit VALUES ('b'), ('a'), ('a'), (NULL)",
        "INSERT INTO events VALUES (5, 1), (150, 2)",
        "UPDATE settings SET value = 'Humboldt'",
    ] {
        sql(db, s).await;
    }
}

fn secret(pass: &str) -> Encryption {
    Encryption::passphrase(Secret::literal(pass))
}

fn encrypted() -> DumpOptions {
    DumpOptions::new(secret(PASS)).work_factor(10)
}

fn into_seeded() -> RestoreOptions {
    RestoreOptions::new(secret(PASS)).replace("settings")
}

fn dir(temp: &tempfile::TempDir) -> PathBuf {
    temp.path().join("dump")
}

/// A source with rows and an empty target with the same schema.
async fn pair(admin: &PgBackend) -> (TestDb, TestDb) {
    let source = TestDb::create(admin).await.expect("source");
    let target = TestDb::create(admin).await.expect("target");
    schema(&source).await;
    schema(&target).await;
    fill(&source).await;
    (source, target)
}

async fn done(source: TestDb, target: TestDb) {
    source.drop_database().await.unwrap();
    target.drop_database().await.unwrap();
}

async fn digests(db: &TestDb) -> Vec<TableDigest> {
    table_digests(db.backend(), &BTreeSet::new())
        .await
        .expect("digests")
}

async fn failed(target: &TestDb, dir: &Path, options: &RestoreOptions) -> DumpError {
    let e = restore(target.backend(), dir, options)
        .await
        .expect_err("the restore must fail");
    // Whatever the reason, nothing of the dump is left behind.
    assert_eq!(count(target, "SELECT count(*) FROM z_families").await, 0);
    assert_eq!(count(target, "SELECT count(*) FROM a_children").await, 0);
    assert_eq!(
        count(
            target,
            "SELECT count(*) FROM settings WHERE value = 'default'"
        )
        .await,
        1
    );
    e
}

#[tokio::test]
async fn a_restored_database_holds_the_same_rows_triggers_and_sequences() {
    let Some(admin) = admin().await else { return };
    let (source, target) = pair(&admin).await;
    let temp = tempfile::tempdir().unwrap();
    assert_ne!(
        digests(&source).await,
        digests(&target).await,
        "control: the digests tell a full database from an empty one"
    );

    let made = dump(source.backend(), &dir(&temp), &encrypted())
        .await
        .expect("dump");
    let order: Vec<&str> = made.tables.iter().map(|t| t.table.as_str()).collect();
    assert_eq!(order.len(), 5, "{order:?}");
    let at = |name: &str| order.iter().position(|t| *t == name).expect(name);
    assert!(at("z_families") < at("a_children"), "{order:?}");
    let checked = check(&dir(&temp), &secret(PASS)).expect("check");
    assert_eq!(checked.tables, made.tables);

    restore(target.backend(), &dir(&temp), &into_seeded())
        .await
        .expect("restore");
    assert_eq!(digests(&source).await, digests(&target).await);
    // Compared by SQL written here, not only by the module's own digest.
    let families = format!("SELECT count(*) FROM z_families WHERE name = '{MARKER}'");
    assert_eq!(count(&target, &families).await, 1);
    let stamped = "SELECT count(*) FROM a_children WHERE note = 'changed by trigger'";
    assert_eq!(
        count(&target, stamped).await,
        0,
        "the trigger did not fire during the load"
    );
    assert_eq!(count(&target, "SELECT count(*) FROM events_late").await, 1);
    // The trigger is enabled again and the disabled one still is not.
    sql(&target, "INSERT INTO a_children (id, family) VALUES (9, 1)").await;
    assert_eq!(count(&target, stamped).await, 1);
    let off = "SELECT count(*) FROM pg_trigger WHERE tgname = 'stamp_off' AND tgenabled = 'D'";
    assert_eq!(count(&target, off).await, 1);
    // The identity sequence carries on after the restored rows.
    sql(&target, "INSERT INTO z_families (name) VALUES ('next')").await;
    assert_eq!(
        count(&target, "SELECT id FROM z_families WHERE name = 'next'").await,
        4
    );
    done(source, target).await;
}

#[tokio::test]
async fn an_encrypted_dump_shows_no_data_and_a_plaintext_one_is_asked_for_by_name() {
    let Some(admin) = admin().await else { return };
    let (source, target) = pair(&admin).await;
    let temp = tempfile::tempdir().unwrap();
    let (sealed, open) = (temp.path().join("sealed"), temp.path().join("open"));
    dump(source.backend(), &sealed, &encrypted()).await.unwrap();
    let plain = DumpOptions::new(Encryption::Plaintext);
    dump(source.backend(), &open, &plain).await.unwrap();
    let found = |d: &Path, needle: &str| {
        std::fs::read_dir(d).unwrap().any(|f| {
            let bytes = std::fs::read(f.unwrap().path()).unwrap();
            bytes.windows(needle.len()).any(|w| w == needle.as_bytes())
        })
    };
    for needle in [MARKER, "z_families"] {
        assert!(
            found(&open, needle),
            "control: {needle} is in the plaintext dump"
        );
        assert!(!found(&sealed, needle), "{needle} is readable");
    }

    let wrong = check(&sealed, &secret("not the passphrase at all")).unwrap_err();
    assert!(matches!(wrong, DumpError::Passphrase(_)), "{wrong}");
    let none = check(&sealed, &Encryption::Plaintext).unwrap_err();
    assert!(matches!(none, DumpError::BadDump(_)), "{none}");
    let unexpected = check(&open, &secret(PASS)).unwrap_err();
    assert!(matches!(unexpected, DumpError::BadDump(_)), "{unexpected}");
    check(&open, &Encryption::Plaintext).expect("asked for by name");

    let short = temp.path().join("short");
    let e = dump(source.backend(), &short, &DumpOptions::new(secret("short")))
        .await
        .unwrap_err();
    assert!(matches!(e, DumpError::Passphrase(_)), "{e}");
    assert!(!short.exists(), "nothing was created");
    let e = dump(source.backend(), &sealed, &encrypted())
        .await
        .unwrap_err();
    assert!(matches!(e, DumpError::Refused(_)), "a used directory: {e}");
    done(source, target).await;
}

#[tokio::test]
async fn an_edited_dump_is_refused() {
    let Some(admin) = admin().await else { return };
    let (source, target) = pair(&admin).await;
    let temp = tempfile::tempdir().unwrap();
    let plain = DumpOptions::new(Encryption::Plaintext);
    dump(source.backend(), &dir(&temp), &plain).await.unwrap();
    let options = RestoreOptions::new(Encryption::Plaintext).replace("settings");

    // A file edited without changing its length or its row count.
    let file = std::fs::read_dir(dir(&temp))
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "copy"))
        .find(|p| std::fs::read_to_string(p).unwrap().contains(MARKER))
        .expect("the families file");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, text.replace("Wilhelmina", "Wilhelmine")).unwrap();
    let e = failed(&target, &dir(&temp), &options).await;
    assert!(matches!(e, DumpError::BadDump(_)), "{e}");
    std::fs::write(&file, text).unwrap();
    restore(target.backend(), &dir(&temp), &options)
        .await
        .expect("control: put back, it restores");
    done(source, target).await;
}

#[tokio::test]
async fn a_target_that_stores_something_else_is_caught_before_the_commit() {
    let Some(admin) = admin().await else { return };
    let (source, target) = pair(&admin).await;
    sql(&source, "UPDATE settings SET value = 'x'").await;
    sql(&source, "ALTER TABLE a_children DISABLE TRIGGER stamp").await;
    sql(
        &source,
        "UPDATE a_children SET score = 0.123456789012345 WHERE id = 3",
    )
    .await;
    sql(&source, "ALTER TABLE a_children ENABLE TRIGGER stamp").await;
    let temp = tempfile::tempdir().unwrap();
    dump(source.backend(), &dir(&temp), &encrypted())
        .await
        .unwrap();
    // The same column names, but a type that rounds what it is given: every row loads.
    sql(
        &target,
        "ALTER TABLE a_children ALTER COLUMN score TYPE real",
    )
    .await;
    let e = failed(&target, &dir(&temp), &into_seeded()).await;
    assert!(
        matches!(&e, DumpError::Mismatch(m) if m.contains("a_children")),
        "{e}"
    );
    done(source, target).await;
}

#[tokio::test]
async fn a_target_that_is_not_empty_or_not_alike_is_refused() {
    let Some(admin) = admin().await else { return };
    let (source, target) = pair(&admin).await;
    let temp = tempfile::tempdir().unwrap();
    dump(source.backend(), &dir(&temp), &encrypted())
        .await
        .unwrap();
    let refused = |e: DumpError, word: &str| {
        assert!(
            matches!(&e, DumpError::Refused(m) if m.contains(word)),
            "{word}: {e}"
        );
    };

    // The seeded table was not named.
    let unnamed = RestoreOptions::new(secret(PASS));
    refused(failed(&target, &dir(&temp), &unnamed).await, "settings");

    sql(&target, "INSERT INTO audit VALUES ('already here')").await;
    refused(failed(&target, &dir(&temp), &into_seeded()).await, "audit");
    sql(&target, "DELETE FROM audit").await;

    sql(&target, "ALTER TABLE audit ADD COLUMN extra int").await;
    refused(
        failed(&target, &dir(&temp), &into_seeded()).await,
        "columns",
    );
    sql(&target, "ALTER TABLE audit DROP COLUMN extra").await;

    sql(&target, "CREATE TABLE unexpected (id int)").await;
    refused(
        failed(&target, &dir(&temp), &into_seeded()).await,
        "unexpected",
    );
    sql(&target, "DROP TABLE unexpected").await;

    sql(&target, "ALTER TABLE a_children DISABLE TRIGGER stamp").await;
    let e = failed(&target, &dir(&temp), &into_seeded()).await;
    assert!(
        matches!(&e, DumpError::Mismatch(m) if m.contains("stamp")),
        "{e}"
    );
    sql(&target, "ALTER TABLE a_children ENABLE TRIGGER stamp").await;

    restore(target.backend(), &dir(&temp), &into_seeded())
        .await
        .expect("control: with each put right, it restores");
    done(source, target).await;
}

#[tokio::test]
async fn excluded_tables_are_recorded_and_left_alone() {
    let Some(admin) = admin().await else { return };
    let (source, target) = pair(&admin).await;
    let temp = tempfile::tempdir().unwrap();
    let e = dump(source.backend(), &dir(&temp), &encrypted().exclude("audti"))
        .await
        .unwrap_err();
    assert!(matches!(e, DumpError::Refused(_)), "a misspelt name: {e}");
    let made = dump(source.backend(), &dir(&temp), &encrypted().exclude("audit"))
        .await
        .unwrap();
    assert_eq!(made.excluded, ["audit"]);
    assert!(made.tables.iter().all(|t| t.table != "audit"));
    sql(&target, "INSERT INTO audit VALUES ('the target''s own')").await;
    restore(target.backend(), &dir(&temp), &into_seeded())
        .await
        .expect("restore");
    assert_eq!(count(&target, "SELECT count(*) FROM audit").await, 1);
    done(source, target).await;
}

#[tokio::test]
async fn a_role_under_row_level_security_gets_an_error_and_not_fewer_rows() {
    let Some(admin) = admin().await else { return };
    let db = TestDb::create(&admin).await.unwrap();
    let role = format!("rls_{}", db.name());
    for s in [
        "CREATE TABLE t (owner text)".to_string(),
        "INSERT INTO t VALUES ('someone else')".to_string(),
        "ALTER TABLE t ENABLE ROW LEVEL SECURITY".to_string(),
        "CREATE POLICY mine ON t USING (owner = current_user)".to_string(),
        format!("CREATE ROLE {role}"),
        format!("GRANT SELECT ON t TO {role}"),
    ] {
        sql(&db, &s).await;
    }
    // One connection, so the role set on it is the one the digest runs as.
    let options = db.backend().pool().connect_options();
    let pool = sqlx::postgres::PgPoolOptions::new()
        .max_connections(1)
        .connect_with((*options).clone())
        .await
        .unwrap();
    let restricted = PgBackend::from_pool(pool).await.unwrap();
    restricted
        .execute(&format!("SET ROLE {role}"), &[])
        .await
        .unwrap();
    let e = table_digests(&restricted, &BTreeSet::new())
        .await
        .unwrap_err();
    assert!(matches!(e, DumpError::Database(_)), "{e}");
    assert_eq!(digests(&db).await[0].rows, 1, "control: the owner reads it");
    restricted.pool().close().await;
    sql(&db, &format!("REVOKE SELECT ON t FROM {role}")).await;
    sql(&db, &format!("DROP ROLE {role}")).await;
    db.drop_database().await.unwrap();
}
