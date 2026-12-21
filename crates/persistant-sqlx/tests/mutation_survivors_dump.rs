// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests added for the survivors of the 2026-12 mutation run over `dump.rs` (see `docs/MUTATION.md`).
//! Each test names the mutant it kills. Needs `PERSISTANT_TEST_DATABASE_URL` and a role with
//! `CREATEDB`; skipped without it unless `PERSISTANT_REQUIRE_DATABASE=1`.
#![cfg(feature = "dump")]

use persistant_core::Secret;
use persistant_relational::{Migration, RelationalBackend};
use persistant_sqlx::dump::{
    DumpError, DumpOptions, Encryption, PASSPHRASE_MIN_CHARS, RestoreOptions, dump, restore,
};
use persistant_sqlx::{PgBackend, TestDb};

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

fn plain() -> DumpOptions {
    DumpOptions::new(Encryption::Plaintext)
}

fn m1() -> Migration {
    Migration::new(1, "t", "CREATE TABLE t (id int PRIMARY KEY, note text)")
}

/// A migration that changes no table, so two databases can differ in their ledger alone.
fn m2() -> Migration {
    Migration::new(2, "comment", "COMMENT ON TABLE t IS 'second'")
}

async fn migrated(admin: &PgBackend, ms: &[Migration]) -> TestDb {
    let db = TestDb::create(admin).await.expect("create");
    db.migrate(ms).await.expect("migrate");
    db
}

/// Kills `lines -> 1` (the row count of a digest is the number of lines), `ledger -> Ok(vec![..])`
/// (the target's ledger must equal the dump's; a ledger that always reads the same never differs),
/// and the `Display` of `DumpError` (`refused: ...`).
#[tokio::test]
async fn rows_are_counted_and_a_different_ledger_is_refused() {
    let Some(admin) = admin().await else { return };
    let source = migrated(&admin, &[m1(), m2()]).await;
    sql(&source, "INSERT INTO t VALUES (1, 'a'), (2, 'b'), (3, 'c')").await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("dump");
    let made = dump(source.backend(), &dir, &plain()).await.unwrap();
    let t = made.tables.iter().find(|d| d.table == "t").unwrap();
    assert_eq!(t.rows, 3, "three rows, three lines");

    let behind = migrated(&admin, &[m1()]).await;
    let e = restore(
        behind.backend(),
        &dir,
        &RestoreOptions::new(Encryption::Plaintext),
    )
    .await
    .expect_err("a target whose ledger lacks migration 2 is refused");
    assert!(
        matches!(&e, DumpError::Refused(m) if m.contains("applied migrations")),
        "{e}"
    );
    let shown = e.to_string();
    assert!(
        shown.starts_with("refused: ") && shown.contains("applied migrations"),
        "{shown}"
    );

    let alike = migrated(&admin, &[m1(), m2()]).await;
    restore(
        alike.backend(),
        &dir,
        &RestoreOptions::new(Encryption::Plaintext),
    )
    .await
    .expect("control: the same ledger restores");
    assert_eq!(count(&alike, "SELECT count(*) FROM t").await, 3);
    for db in [source, behind, alike] {
        db.drop_database().await.unwrap();
    }
}

/// Kills `< -> <=` on the passphrase length: exactly the minimum is accepted, one less is not; and
/// the `Display` of the error (`passphrase: ...`).
#[tokio::test]
async fn the_shortest_allowed_passphrase_is_accepted() {
    let Some(admin) = admin().await else { return };
    let source = migrated(&admin, &[m1()]).await;
    let temp = tempfile::tempdir().unwrap();
    let ok = "x".repeat(PASSPHRASE_MIN_CHARS);
    let options =
        DumpOptions::new(Encryption::passphrase(Secret::literal(ok.as_str()))).work_factor(10);
    dump(source.backend(), &temp.path().join("ok"), &options)
        .await
        .expect("exactly the minimum length");
    let short = "x".repeat(PASSPHRASE_MIN_CHARS - 1);
    let options =
        DumpOptions::new(Encryption::passphrase(Secret::literal(short.as_str()))).work_factor(10);
    let e = dump(source.backend(), &temp.path().join("short"), &options)
        .await
        .expect_err("one character short");
    assert!(matches!(e, DumpError::Passphrase(_)), "{e}");
    assert!(e.to_string().starts_with("passphrase: "), "{e}");
    source.drop_database().await.unwrap();
}

/// Kills `inherited > 0 -> <` in `tables`: a schema that uses table inheritance is refused.
#[tokio::test]
async fn table_inheritance_is_refused() {
    let Some(admin) = admin().await else { return };
    let source = TestDb::create(&admin).await.unwrap();
    sql(&source, "CREATE TABLE parent (a int)").await;
    sql(&source, "CREATE TABLE child () INHERITS (parent)").await;
    let temp = tempfile::tempdir().unwrap();
    let e = dump(source.backend(), &temp.path().join("d"), &plain())
        .await
        .expect_err("inheritance cannot be dumped");
    assert!(
        matches!(&e, DumpError::Refused(m) if m.contains("inheritance")),
        "{e}"
    );
    source.drop_database().await.unwrap();
}

/// Kills `|| -> &&` in the file-name check of `read`: a file name with `..` and no separator is
/// refused for leaving the directory, not merely for being unreadable.
#[tokio::test]
async fn a_file_name_with_dots_is_refused_as_leaving_the_directory() {
    let Some(admin) = admin().await else { return };
    let source = migrated(&admin, &[m1()]).await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("dump");
    dump(source.backend(), &dir, &plain()).await.unwrap();
    let manifest = dir.join("manifest.json");
    let mut json: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&manifest).unwrap()).unwrap();
    json["tables"][0]["file"] = serde_json::Value::String("a..b".into());
    std::fs::write(&manifest, serde_json::to_vec(&json).unwrap()).unwrap();
    let e = persistant_sqlx::dump::check(&dir, &Encryption::Plaintext).expect_err("refused");
    assert!(
        matches!(&e, DumpError::BadDump(m) if m.contains("leaves the directory")),
        "{e}"
    );
    source.drop_database().await.unwrap();
}

/// Kills `== -> !=` in the `replace` check of `restore`: naming a table the dump does not hold is
/// refused; naming one it holds is not.
#[tokio::test]
async fn replacing_a_table_the_dump_lacks_is_refused() {
    let Some(admin) = admin().await else { return };
    let source = migrated(&admin, &[m1()]).await;
    let target = migrated(&admin, &[m1()]).await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("dump");
    dump(source.backend(), &dir, &plain()).await.unwrap();
    let e = restore(
        target.backend(),
        &dir,
        &RestoreOptions::new(Encryption::Plaintext).replace("no_such_table"),
    )
    .await
    .expect_err("refused");
    assert!(
        matches!(&e, DumpError::Refused(m) if m.contains("cannot replace no_such_table")),
        "{e}"
    );
    restore(
        target.backend(),
        &dir,
        &RestoreOptions::new(Encryption::Plaintext).replace("t"),
    )
    .await
    .expect("control: a table the dump holds");
    source.drop_database().await.unwrap();
    target.drop_database().await.unwrap();
}

/// Kills `loaded`'s `== -> !=` (the triggers of the loaded tables are the ones switched off while
/// the rows go in) and the deleted arms `"A"` and `"R"` (a trigger that was `ENABLE ALWAYS` or
/// `ENABLE REPLICA` is put back as it was).
#[tokio::test]
async fn triggers_are_off_during_the_load_and_back_as_they_were() {
    let Some(admin) = admin().await else { return };
    let schema = [
        "CREATE TABLE t (id int PRIMARY KEY, note text)",
        "CREATE FUNCTION stamp() RETURNS trigger LANGUAGE plpgsql AS \
         $$ BEGIN NEW.note := 'changed by trigger'; RETURN NEW; END $$",
        "CREATE TRIGGER t_always BEFORE INSERT ON t FOR EACH ROW EXECUTE FUNCTION stamp()",
        "CREATE TRIGGER t_replica BEFORE UPDATE ON t FOR EACH ROW EXECUTE FUNCTION stamp()",
        "ALTER TABLE t ENABLE ALWAYS TRIGGER t_always",
        "ALTER TABLE t ENABLE REPLICA TRIGGER t_replica",
    ];
    let source = TestDb::create(&admin).await.unwrap();
    let target = TestDb::create(&admin).await.unwrap();
    for db in [&source, &target] {
        for s in schema {
            sql(db, s).await;
        }
    }
    sql(&source, "ALTER TABLE t DISABLE TRIGGER t_always").await;
    sql(&source, "INSERT INTO t VALUES (1, 'kept'), (2, 'kept')").await;
    sql(&source, "ALTER TABLE t ENABLE ALWAYS TRIGGER t_always").await;
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("dump");
    dump(source.backend(), &dir, &plain()).await.unwrap();
    restore(
        target.backend(),
        &dir,
        &RestoreOptions::new(Encryption::Plaintext),
    )
    .await
    .expect("restore");
    assert_eq!(
        count(&target, "SELECT count(*) FROM t WHERE note = 'kept'").await,
        2,
        "no trigger fired during the load"
    );
    let state = |name: &'static str| {
        format!("SELECT count(*) FROM pg_trigger WHERE tgname = '{name}' AND tgenabled = ")
    };
    assert_eq!(
        count(&target, &(state("t_always") + "'A'")).await,
        1,
        "ENABLE ALWAYS is back"
    );
    assert_eq!(
        count(&target, &(state("t_replica") + "'R'")).await,
        1,
        "ENABLE REPLICA is back"
    );
    source.drop_database().await.unwrap();
    target.drop_database().await.unwrap();
}
