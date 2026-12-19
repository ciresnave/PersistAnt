// SPDX-License-Identifier: MIT OR Apache-2.0
//! Against a real PostgreSQL. Most tests are differential: `PgBackend` (sqlx) is run on the same
//! server and the two must agree.
//!
//! Needs `PERSISTANT_TEST_DATABASE_URL`. Without it these tests print a note and pass, **unless**
//! `PERSISTANT_REQUIRE_DATABASE=1`, in which case a missing URL is a failure. The TLS test needs
//! `PERSISTANT_TEST_TLS_DATABASE_URL` and `PERSISTANT_TEST_TLS_CA`, required by
//! `PERSISTANT_REQUIRE_TLS_DATABASE=1`.

use persistant_core::Config;
use persistant_kv::KvOnRelational;
use persistant_relational::{
    ConnectionSecret, Isolation, MigrateError, Migrates, Migration, RelError, RelationalBackend,
    RelationalTx, Value,
};
use persistant_sqlx::PgBackend;
use persistant_tokio_postgres::{Bounded, ConnectOptions, TlsPolicy, TokioPgBackend};

/// The tests share one server and the conformance suites use fixed table names.
static SERVER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

fn setting(name: &str, required_by: &str) -> Option<String> {
    match std::env::var(name) {
        Ok(v) => Some(v),
        Err(_) => {
            assert!(
                std::env::var(required_by).as_deref() != Ok("1"),
                "{required_by}=1 but {name} is not set"
            );
            eprintln!("skipped: {name} is not set");
            None
        }
    }
}

fn url() -> Option<String> {
    setting(
        "PERSISTANT_TEST_DATABASE_URL",
        "PERSISTANT_REQUIRE_DATABASE",
    )
}

async fn both() -> Option<(TokioPgBackend, PgBackend)> {
    let url = url()?;
    Some((
        TokioPgBackend::connect(&url).await.expect("tokio-postgres"),
        PgBackend::connect(&url).await.expect("sqlx"),
    ))
}

#[tokio::test]
async fn parameters_and_columns_read_the_same_as_through_sqlx() {
    let Some((ours, sqlx)) = both().await else {
        return;
    };
    assert_eq!(ours.backend(), sqlx.backend());
    assert_eq!(ours.version(), sqlx.version());
    let params = [
        Value::Int(-7),
        Value::Text("ünï".into()),
        Value::Bytes(vec![0, 255, 1]),
        Value::Bool(true),
        Value::Float(1.5),
        Value::Null,
        Value::Array(vec![Value::Int(1), Value::Null, Value::Int(3)]),
        Value::Array(vec![Value::Text("a b".into()), Value::Text("\"q\"".into())]),
    ];
    let cases: &[(&str, &[Value])] = &[
        (
            "SELECT $1::bigint, $2::text, $3::bytea, $4::boolean, $5::double precision, $6::int, \
             $7::bigint[] = ARRAY[1,NULL,3]::bigint[], $8::text[]",
            &params,
        ),
        (
            "SELECT 7::smallint, 8::integer, 9::bigint, 0.1::real, 'v'::varchar, 'c'::char(3), \
             'n'::name, 'a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11'::uuid, -12345.6700::numeric, \
             '10.0.0.1/24'::inet, '10.0.0.0/24'::cidr, '{\"a\": 1}'::json, '{\"a\": 1}'::jsonb, \
             '2026-10-17'::date, '12:34:56.789'::time, '2026-10-17 12:34:56.5'::timestamp, \
             '2026-10-17 12:34:56+02'::timestamptz, ARRAY['x',NULL]::varchar[], NULL::uuid, \
             pg_advisory_unlock_all()",
            &[],
        ),
        // An integer parameter where the column is narrower: declared int8, compared by the server.
        ("SELECT 1 WHERE 5::integer = $1", &[Value::Int(5)]),
    ];
    for (sql, params) in cases {
        let a = ours.query(sql, params).await.expect(sql);
        let b = sqlx.query(sql, params).await.expect(sql);
        assert_eq!(a.len(), 1, "{sql}");
        assert_eq!(a, b, "{sql}");
    }
    // A type neither carries is refused by both, not guessed at.
    for sql in ["SELECT '(1,2)'::point", "SELECT '1 day'::interval"] {
        for e in [
            ours.query(sql, &[]).await.unwrap_err(),
            sqlx.query(sql, &[]).await.unwrap_err(),
        ] {
            assert!(matches!(e, RelError::Unsupported(_)), "{sql}: {e:?}");
        }
    }
    // A value out of range is an error from both.
    for sql in ["SELECT 'infinity'::date", "SELECT 'infinity'::timestamptz"] {
        assert!(ours.query(sql, &[]).await.is_err(), "{sql}");
        assert!(sqlx.query(sql, &[]).await.is_err(), "{sql}");
    }
}

#[tokio::test]
async fn errors_carry_the_same_class_and_server_report_as_through_sqlx() {
    let Some((ours, sqlx)) = both().await else {
        return;
    };
    let _serial = SERVER.lock().await;
    for sql in [
        "DROP TABLE IF EXISTS persistant_tp_child, persistant_tp_errs",
        "CREATE TABLE persistant_tp_errs (id INT PRIMARY KEY, n INT NOT NULL CHECK (n > 0))",
        "CREATE TABLE persistant_tp_child (p INT REFERENCES persistant_tp_errs (id))",
        "INSERT INTO persistant_tp_errs VALUES (1, 1)",
    ] {
        ours.execute(sql, &[]).await.expect(sql);
    }
    for sql in [
        "INSERT INTO persistant_tp_errs VALUES (1, 1)",
        "INSERT INTO persistant_tp_errs VALUES (2, 0)",
        "INSERT INTO persistant_tp_errs VALUES (3, NULL)",
        "INSERT INTO persistant_tp_child VALUES (99)",
        "DO $$ BEGIN RAISE EXCEPTION 'cap reached' USING ERRCODE = 'P4242'; END $$",
        "SELEC 1",
    ] {
        let a = ours.execute(sql, &[]).await.unwrap_err();
        let b = sqlx.execute(sql, &[]).await.unwrap_err();
        assert_eq!(a, b, "{sql}");
        assert!(a.server_error().is_some(), "{sql}: {a:?}");
    }
    assert_eq!(
        ours.execute("UPDATE persistant_tp_errs SET n = 2", &[])
            .await
            .unwrap(),
        1,
        "rows affected"
    );
    ours.execute("DROP TABLE persistant_tp_child, persistant_tp_errs", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn a_transaction_dropped_without_commit_is_rolled_back_and_its_connection_reused() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    // One connection: whatever the dropped transaction leaves on it, the next call meets.
    let db = TokioPgBackend::connect_with(
        &ConnectionSecret::literal(url),
        &ConnectOptions::default()
            .with_tls(TlsPolicy::Disable)
            .with_max_connections(1),
    )
    .await
    .unwrap();
    db.execute("DROP TABLE IF EXISTS persistant_tp_drop", &[])
        .await
        .unwrap();
    db.execute("CREATE TABLE persistant_tp_drop (n INT)", &[])
        .await
        .unwrap();
    let pid = async || {
        db.query("SELECT pg_backend_pid()", &[]).await.unwrap()[0]
            .int(0)
            .unwrap()
    };
    let count = async || {
        db.query("SELECT count(*) FROM persistant_tp_drop", &[])
            .await
            .unwrap()[0]
            .int(0)
            .unwrap()
    };
    let before = pid().await;

    let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    tx.execute("INSERT INTO persistant_tp_drop VALUES (1)", &[])
        .await
        .unwrap();
    drop(tx);
    assert_eq!(count().await, 0, "dropped: rolled back");
    assert_eq!(pid().await, before, "the same connection came back");

    // A failed statement leaves the transaction aborted; dropping it must clean that up too.
    let mut tx = db.begin(Isolation::Serializable).await.unwrap();
    tx.execute("SELECT 1/0", &[]).await.unwrap_err();
    drop(tx);
    assert_eq!(count().await, 0);

    // Control: a committed insert stays.
    let mut tx = db.begin(Isolation::RepeatableRead).await.unwrap();
    tx.execute("INSERT INTO persistant_tp_drop VALUES (1)", &[])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(count().await, 1);
    db.execute("DROP TABLE persistant_tp_drop", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn every_relational_leaf_comes_out_as_through_sqlx() {
    let Some((ours, sqlx)) = both().await else {
        return;
    };
    let _serial = SERVER.lock().await;
    let config = Config::new().with("dialect", "postgres");
    let a = persistant_relational::conformance::certify(&ours, &config, &Config::new()).await;
    let b = persistant_relational::conformance::certify(&sqlx, &config, &Config::new()).await;
    let summary = |rows: &[persistant_relational::conformance::Certified]| {
        rows.iter()
            .map(|c| (c.leaf.id(), c.row.enabled))
            .collect::<Vec<_>>()
    };
    for c in a.iter().filter(|c| !c.row.enabled) {
        eprintln!("off: {} {}", c.leaf.id(), c.row.note);
    }
    assert_eq!(summary(&a), summary(&b));
    assert!(a.iter().all(|c| c.row.enabled), "{:?}", summary(&a));
}

#[tokio::test]
async fn every_key_value_leaf_comes_out_as_through_sqlx() {
    let Some((ours, sqlx)) = both().await else {
        return;
    };
    let _serial = SERVER.lock().await;
    let config = Config::new().with("dialect", "postgres");
    let ours = KvOnRelational::open(ours).await.unwrap();
    let a = persistant_kv::conformance::certify(&ours, &config, &Config::new()).await;
    let sqlx = KvOnRelational::open(sqlx).await.unwrap();
    let b = persistant_kv::conformance::certify(&sqlx, &config, &Config::new()).await;
    let summary = |rows: &[persistant_kv::conformance::Certified]| {
        rows.iter()
            .map(|c| (c.leaf.id(), c.row.enabled))
            .collect::<Vec<_>>()
    };
    for c in a.iter().filter(|c| !c.row.enabled) {
        eprintln!("off: {} {}", c.leaf.id(), c.row.note);
    }
    assert_eq!(summary(&a), summary(&b));
    assert!(
        a.iter().filter(|c| c.row.enabled).count() > 10,
        "{:?}",
        summary(&a)
    );
}

/// With a call timeout, a batch blocked on a row lock held by another session returns the timeout
/// and leaves nothing applied.
#[tokio::test]
async fn a_bounded_backend_gives_the_bounded_call_leaf() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    let db = TokioPgBackend::connect(&url).await.unwrap();
    let bound = std::time::Duration::from_millis(3000);
    let kv = KvOnRelational::open(Bounded::new(db, bound)).await.unwrap();
    let config = Config::new()
        .with("dialect", "postgres")
        .with("call_timeout_ms", "3000");
    let rows = persistant_kv::conformance::certify_leaves(
        &kv,
        &config,
        &Config::new(),
        &[persistant_kv::conformance::Leaf::BoundedCall],
    )
    .await;
    assert!(rows[0].row.enabled, "{}", rows[0].row.note);
}

/// The plain test server offers no TLS, so a connection that insists on it must fail there.
#[tokio::test]
async fn a_url_that_names_no_tls_mode_never_connects_in_plain_text() {
    let Some(url) = url() else { return };
    let Some(bare) = url.strip_suffix("?sslmode=disable") else {
        eprintln!("skipped: the test URL does not end in ?sslmode=disable");
        return;
    };
    let plain = TokioPgBackend::connect(&url).await.expect("the control");
    assert!(!plain.connection_is_encrypted().await.unwrap());
    for url in [bare.to_string(), format!("{bare}?sslmode=prefer")] {
        let e = TokioPgBackend::connect(&url).await.unwrap_err();
        assert!(e.to_string().to_lowercase().contains("tls"), "{e}");
    }
}

#[tokio::test]
async fn the_pool_bounds_and_application_name_are_applied() {
    let Some(url) = url() else { return };
    let options = ConnectOptions::default()
        .with_tls(TlsPolicy::Disable)
        .with_max_connections(1)
        .with_acquire_timeout(std::time::Duration::from_millis(500))
        .with_application_name("persistant-options-test");
    let db = TokioPgBackend::connect_with(&ConnectionSecret::literal(url), &options)
        .await
        .unwrap();
    let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    let row = tx
        .connection()
        .unwrap()
        .query_one("SELECT current_setting('application_name')", &[])
        .await
        .unwrap();
    assert_eq!(row.get::<_, String>(0), "persistant-options-test");
    // The only connection is the transaction's: the next caller waits for the bound, not the 10 s default.
    let started = std::time::Instant::now();
    let e = db.query("SELECT 1", &[]).await.unwrap_err();
    assert!(matches!(e, RelError::Unavailable(_)), "{e:?}");
    assert!(started.elapsed() < std::time::Duration::from_secs(5));
    tx.rollback().await.unwrap();
    // The control: with the connection back, the same call works.
    db.query("SELECT 1", &[]).await.unwrap();
}

#[tokio::test]
async fn the_password_is_in_no_error_and_no_debug_print() {
    let canary = "canary-9f3ab1";
    // A closed port, and a string that does not parse.
    for url in [
        format!("postgres://u:{canary}@127.0.0.1:1/db"),
        format!("postgres://u:{canary}@127.0.0.1:notaport/db"),
    ] {
        let secret = ConnectionSecret::literal(url);
        let e = TokioPgBackend::connect_secret(&secret).await.unwrap_err();
        let shown = format!("{e} {e:?} {secret:?}");
        assert!(!shown.contains(canary), "{shown}");
    }
    let Some(url) = url() else { return };
    let db = TokioPgBackend::connect(&url).await.unwrap();
    assert!(!format!("{db:?}").contains("persistant-test"));
}

#[tokio::test]
async fn over_tls_require_encrypts_and_verify_full_checks_the_certificate() {
    let required = "PERSISTANT_REQUIRE_TLS_DATABASE";
    let Some(url) = setting("PERSISTANT_TEST_TLS_DATABASE_URL", required) else {
        return;
    };
    let Some(ca) = setting("PERSISTANT_TEST_TLS_CA", required) else {
        return;
    };
    let db = TokioPgBackend::connect(&url).await.expect("require");
    assert!(db.connection_is_encrypted().await.unwrap());
    let secret = ConnectionSecret::literal(url);
    let with = |tls| {
        let secret = &secret;
        async move {
            TokioPgBackend::connect_with(secret, &ConnectOptions::default().with_tls(tls)).await
        }
    };
    let db = with(TlsPolicy::VerifyFull {
        root_cert: Some(ca.into()),
    })
    .await
    .expect("the server's own CA");
    assert!(db.connection_is_encrypted().await.unwrap());
    // The private CA is not among the web roots: refused.
    let e = with(TlsPolicy::VerifyFull { root_cert: None })
        .await
        .unwrap_err();
    assert!(e.to_string().contains("certificate"), "{e}");
}

/// Both drivers on a schema of their own, so the ledger is the test's.
async fn both_in_schema(schema: &str) -> Option<(TokioPgBackend, PgBackend)> {
    let url = url()?;
    let admin = TokioPgBackend::connect(&url).await.unwrap();
    for sql in [
        format!("DROP SCHEMA IF EXISTS {schema} CASCADE"),
        format!("CREATE SCHEMA {schema}"),
    ] {
        admin.execute(&sql, &[]).await.expect(&sql);
    }
    let sep = if url.contains('?') { '&' } else { '?' };
    let scoped = format!("{url}{sep}options=-c%20search_path%3D{schema}");
    Some((
        TokioPgBackend::connect(&scoped)
            .await
            .expect("tokio-postgres"),
        PgBackend::connect(&scoped).await.expect("sqlx"),
    ))
}

#[tokio::test]
async fn the_migration_leaves_certify_on() {
    let _serial = SERVER.lock().await;
    let Some((ours, _)) = both_in_schema("persistant_tp_mig_leaves").await else {
        return;
    };
    let config = Config::new().with("dialect", "postgres");
    let rows =
        persistant_relational::migrate_conformance::certify(&ours, &config, &Config::new()).await;
    let off: Vec<_> = rows
        .iter()
        .filter(|c| !c.row.enabled)
        .map(|c| format!("{}: {}", c.leaf.id(), c.row.note))
        .collect();
    assert!(off.is_empty(), "{off:#?}");
    assert_eq!(
        rows.len(),
        persistant_relational::migrate_conformance::MigrateLeaf::ALL.len()
    );
}

#[tokio::test]
async fn each_driver_accepts_the_ledger_the_other_wrote() {
    let _serial = SERVER.lock().await;
    let Some((ours, sqlx)) = both_in_schema("persistant_tp_mig_shared").await else {
        return;
    };
    let one = Migration::new(1, "t", "CREATE TABLE t (id BIGINT PRIMARY KEY)");
    let two = Migration::new(
        2,
        "row",
        "INSERT INTO t VALUES (1); INSERT INTO t VALUES (2)",
    );
    let three = Migration::new(3, "more", "INSERT INTO t VALUES (3)");

    let a = Migrates::migrate(&ours, std::slice::from_ref(&one))
        .await
        .unwrap();
    assert_eq!(a.applied, [1]);
    let both_versions = [one.clone(), two.clone()];
    let b = Migrates::migrate(&sqlx, &both_versions).await.unwrap();
    assert_eq!((b.applied, b.already_applied), (vec![2], vec![1]));
    let all = [one.clone(), two.clone(), three];
    let c = Migrates::migrate(&ours, &all).await.unwrap();
    assert_eq!((c.applied, c.already_applied), (vec![3], vec![1, 2]));
    let d = Migrates::migrate(&sqlx, &all).await.unwrap();
    assert!(d.applied.is_empty(), "{d:?}");
    assert_eq!(c.checksums, d.checksums);
    assert_eq!(Migrates::applied_versions(&ours).await.unwrap(), [1, 2, 3]);
    // Controls: a changed text and a program that knows fewer versions are both refused.
    let [_, two, three] = all;
    let changed = [Migration::new(1, "t", "SELECT 1"), two.clone(), three];
    assert_eq!(
        Migrates::migrate(&ours, &changed).await.unwrap_err(),
        MigrateError::ChecksumMismatch { version: 1 }
    );
    assert_eq!(
        Migrates::migrate(&ours, &[one, two]).await.unwrap_err(),
        MigrateError::NewerThanProgram { version: 3 }
    );
}

/// The two drivers take the same lock: started together, one waits for the other. With different
/// keys both would apply version 1 and one would fail.
#[tokio::test]
async fn the_two_drivers_do_not_run_migrations_at_the_same_time() {
    let _serial = SERVER.lock().await;
    let Some((ours, sqlx)) = both_in_schema("persistant_tp_mig_lock").await else {
        return;
    };
    let slow = [Migration::new(
        1,
        "slow",
        "SELECT pg_sleep(1); CREATE TABLE t (id BIGINT PRIMARY KEY)",
    )];
    let (a, b) = tokio::join!(
        Migrates::migrate(&ours, &slow),
        Migrates::migrate(&sqlx, &slow)
    );
    let applied = a.expect("tokio-postgres").applied.len() + b.expect("sqlx").applied.len();
    assert_eq!(applied, 1);
}

/// A failed run releases the lock: the next run does not wait for it.
#[tokio::test]
async fn a_failed_migration_does_not_block_the_next_run() {
    let _serial = SERVER.lock().await;
    let Some((ours, sqlx)) = both_in_schema("persistant_tp_mig_failed").await else {
        return;
    };
    let bad = [Migration::new(1, "bad", "SELECT 1/0")];
    assert!(matches!(
        Migrates::migrate(&ours, &bad).await,
        Err(MigrateError::Failed { version: 1, .. })
    ));
    let good = [Migration::new(1, "good", "SELECT 1")];
    let next = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        Migrates::migrate(&sqlx, &good),
    )
    .await
    .expect("the lock was left held");
    assert_eq!(next.unwrap().applied, [1]);
}

/// The time taken is written after the commit: failing to write it does not fail a migration that
/// applied.
#[tokio::test]
async fn a_timing_that_cannot_be_written_does_not_fail_an_applied_migration() {
    let _serial = SERVER.lock().await;
    let Some((ours, _)) = both_in_schema("persistant_tp_mig_timing").await else {
        return;
    };
    let one = [Migration::new(
        1,
        "no updates",
        "CREATE FUNCTION no_update() RETURNS trigger LANGUAGE plpgsql \
         AS $$ BEGIN RAISE EXCEPTION 'no updates'; END $$; \
         CREATE TRIGGER no_update BEFORE UPDATE ON _sqlx_migrations \
         FOR EACH ROW EXECUTE FUNCTION no_update()",
    )];
    let report = Migrates::migrate(&ours, &one).await.expect("it applied");
    assert_eq!(report.applied, [1]);
    assert_eq!(Migrates::applied_versions(&ours).await.unwrap(), [1]);
}

/// A store on one connection, TLS off (the test servers have none), for the tests below.
async fn plain(url: &str) -> TokioPgBackend {
    TokioPgBackend::connect_with(
        &ConnectionSecret::literal(url.to_string()),
        &ConnectOptions::default()
            .with_tls(TlsPolicy::Disable)
            .with_max_connections(1),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn an_explicit_rollback_undoes_the_writes_and_a_commit_keeps_them() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    let db = plain(&url).await;
    db.execute("DROP TABLE IF EXISTS persistant_tp_rb", &[])
        .await
        .unwrap();
    db.execute("CREATE TABLE persistant_tp_rb (n INT)", &[])
        .await
        .unwrap();
    let count = async || {
        db.query("SELECT count(*) FROM persistant_tp_rb", &[])
            .await
            .unwrap()[0]
            .int(0)
            .unwrap()
    };
    let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    // The number of rows the statement changed is reported.
    let n = tx
        .execute("INSERT INTO persistant_tp_rb VALUES (1), (2)", &[])
        .await
        .unwrap();
    assert_eq!(n, 2);
    tx.rollback().await.unwrap();
    assert_eq!(count().await, 0, "rolled back");
    let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    tx.execute("INSERT INTO persistant_tp_rb VALUES (3)", &[])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(count().await, 1, "committed");
    db.execute("DROP TABLE persistant_tp_rb", &[])
        .await
        .unwrap();
}

#[tokio::test]
async fn debug_output_names_the_type_and_hides_the_password() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    let db = plain(&url).await;
    let shown = format!("{db:?}");
    assert!(
        shown.contains("TokioPgBackend") && shown.contains("version"),
        "{shown}"
    );
    assert!(!shown.contains("persistant-test"), "{shown}");
    let tx = db.begin(Isolation::ReadCommitted).await.unwrap();
    assert!(format!("{tx:?}").contains("TokioPgTx"));
    tx.rollback().await.unwrap();
}

#[tokio::test]
async fn a_connection_the_server_ended_is_unavailable() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    let victim = plain(&url).await;
    let killer = plain(&url).await;
    let mut tx = victim.begin(Isolation::ReadCommitted).await.unwrap();
    let pid = tx.query("SELECT pg_backend_pid()", &[]).await.unwrap()[0]
        .int(0)
        .unwrap();
    let ended = killer
        .query(
            "SELECT pg_terminate_backend(CAST($1 AS INT))",
            &[Value::Int(pid)],
        )
        .await
        .unwrap();
    assert_eq!(ended.len(), 1);
    let e = tx.query("SELECT 1", &[]).await.unwrap_err();
    assert!(matches!(e, RelError::Unavailable(_)), "{e:?}");
}

#[tokio::test]
async fn server_errors_in_the_connection_classes_are_unavailable_and_others_are_not() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    let db = plain(&url).await;
    let raise = |code: &str| {
        format!("DO $$ BEGIN RAISE EXCEPTION 'raised' USING ERRCODE = '{code}'; END $$")
    };
    // class 08 (connection exception) and class 57P (operator intervention)
    for code in ["08006", "57P01", "57P03"] {
        let e = db.execute(&raise(code), &[]).await.unwrap_err();
        assert!(matches!(e, RelError::Unavailable(_)), "{code}: {e:?}");
    }
    // class 57 without the P (query_canceled) and another class are plain database errors
    for code in ["57014", "P0001"] {
        let e = db.execute(&raise(code), &[]).await.unwrap_err();
        assert!(!matches!(e, RelError::Unavailable(_)), "{code}: {e:?}");
    }
}

#[tokio::test]
async fn a_rollback_that_the_server_cannot_run_reports_the_failure() {
    let Some(url) = url() else { return };
    let _serial = SERVER.lock().await;
    let victim = plain(&url).await;
    let killer = plain(&url).await;
    let mut tx = victim.begin(Isolation::ReadCommitted).await.unwrap();
    let pid = tx.query("SELECT pg_backend_pid()", &[]).await.unwrap()[0]
        .int(0)
        .unwrap();
    killer
        .query(
            "SELECT pg_terminate_backend(CAST($1 AS INT))",
            &[Value::Int(pid)],
        )
        .await
        .unwrap();
    // The connection is gone: the rollback cannot have happened, and must not say it did.
    assert!(tx.rollback().await.is_err());
}
