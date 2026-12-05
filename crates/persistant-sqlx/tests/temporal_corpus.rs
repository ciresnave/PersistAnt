// SPDX-License-Identifier: MIT OR Apache-2.0
//! What the row decoder returns for date and time values, over one corpus, compared line by line with
//! `tests/data/temporal-<server>.txt`. The files were recorded from the chrono decoder (ROADMAP row
//! 54), so a difference is a change of behaviour that has to be named and justified there.
//!
//! `PERSISTANT_RECORD_CORPUS=1` rewrites the file instead of comparing. Servers as in
//! `decode_types.rs`.

use persistant_relational::{Isolation, RelationalBackend, RelationalTx};

/// One case: session statements, then one query returning one column.
struct Case {
    setup: Vec<String>,
    sql: String,
}

fn case(setup: &[&str], sql: String) -> Case {
    Case {
        setup: setup.iter().map(|s| s.to_string()).collect(),
        sql,
    }
}

/// Run each case in its own transaction, on a thread of its own so that a decoder panic is a line of
/// the corpus and not the end of the run.
async fn run<B>(db: &B, cases: Vec<Case>) -> Vec<String>
where
    B: RelationalBackend + Clone + Send + Sync + 'static,
{
    let mut lines = Vec::new();
    for c in cases {
        let label = format!("{} | {}", c.setup.join("; "), c.sql);
        let db = db.clone();
        let handle = tokio::runtime::Handle::current();
        let out = tokio::task::spawn_blocking(move || {
            handle.block_on(async move {
                let mut tx = db.begin(Isolation::ReadCommitted).await.unwrap();
                for s in &c.setup {
                    tx.execute(s, &[])
                        .await
                        .unwrap_or_else(|e| panic!("{s}: {e}"));
                }
                let got = tx.query(&c.sql, &[]).await;
                let _ = tx.rollback().await;
                match got {
                    Ok(rows) => format!("{:?}", rows[0].values[0]),
                    Err(e) => format!("ERR {e}").replace('\n', " "),
                }
            })
        })
        .await;
        lines.push(format!(
            "{label} => {}",
            out.unwrap_or_else(|_| "PANIC".to_string())
        ));
    }
    lines
}

/// A decode error's wording after this point is whose parser refused the value, not what the
/// caller gets: both are an error for the same column.
fn kind(line: &str) -> &str {
    line.find(DECODE_ERROR)
        .map_or(line, |i| &line[..i + DECODE_ERROR.len()])
}

const DECODE_ERROR: &str = "error occurred while decoding column 0:";

/// The one named difference from the chrono decoder (ROADMAP row 54): jiff's years end at 9999, so
/// a later PostgreSQL year, which chrono printed, is now an error.
fn expected(recorded: &str) -> String {
    match recorded.split_once("=> Text(\"") {
        Some((label, text)) if text.find('-').is_some_and(|i| i > 4) => {
            format!("{label}=> ERR database: {DECODE_ERROR}")
        }
        _ => kind(recorded).to_string(),
    }
}

fn compare(server: &str, lines: Vec<String>) {
    let path = format!(
        "{}/tests/data/temporal-{server}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let got = lines.join("\n") + "\n";
    if std::env::var("PERSISTANT_RECORD_CORPUS").as_deref() == Ok("1") {
        std::fs::write(&path, got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .replace("\r\n", "\n");
    let differ: Vec<String> = got
        .lines()
        .zip(want.lines())
        .filter(|(g, w)| kind(g) != expected(w))
        .map(|(g, w)| format!("recorded: {w}\n     got: {g}"))
        .collect();
    assert!(differ.is_empty(), "\n{}", differ.join("\n"));
    assert_eq!(got.lines().count(), want.lines().count(), "{path}");
}

#[tokio::test]
async fn postgres() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_DATABASE_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_DATABASE").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_DATABASE=1 but PERSISTANT_TEST_DATABASE_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_DATABASE_URL is not set");
        return;
    };
    let db = persistant_sqlx::PgBackend::connect(&url).await.unwrap();
    let dates = [
        "2026-10-17",
        "2000-01-01",
        "1999-12-31",
        "1970-01-01",
        "1969-12-31",
        "1600-02-29",
        "0001-01-01",
        "0001-12-31 BC",
        "0002-01-01 BC",
        "4713-01-01 BC",
        "2262-04-12",
        "9999-12-31",
        "10000-01-01",
        "262142-12-31",
        "262144-01-01",
        "5874897-12-31",
        "infinity",
        "-infinity",
    ];
    let times = [
        "00:00:00",
        "12:34:56",
        "12:34:56.789",
        "12:34:56.000001",
        "12:34:56.1234565",
        "23:59:59.999999",
        "24:00:00",
    ];
    let stamps = [
        "2026-10-17 12:34:56.789",
        "2000-01-01 00:00:00",
        "1999-12-31 23:59:59.999999",
        "1969-12-31 23:59:59.999999",
        "0001-01-01 00:00:00",
        "0001-12-31 23:59:59.5 BC",
        "4713-01-01 00:00:00 BC",
        "2262-04-12 00:00:00",
        "9999-12-31 23:59:59.999999",
        "10000-01-01 00:00:00",
        "262142-12-31 23:59:59",
        "294276-12-31 23:59:59.999999",
        "infinity",
        "-infinity",
    ];
    let mut cases = Vec::new();
    for v in dates {
        cases.push(case(&[], format!("SELECT '{v}'::date")));
    }
    for v in times {
        cases.push(case(&[], format!("SELECT '{v}'::time")));
    }
    for v in stamps {
        cases.push(case(&[], format!("SELECT '{v}'::timestamp")));
    }
    for zone in ["UTC", "Asia/Kolkata", "America/New_York"] {
        let set = format!("SET LOCAL TimeZone = '{zone}'");
        for v in stamps {
            // A literal is read when the statement is prepared, and sqlx caches the statement: the
            // zone is part of the text so that each zone prepares its own.
            cases.push(case(
                &[&set],
                format!("SELECT '{v}'::timestamptz /* {zone} */"),
            ));
            // The same wall clock, without a zone: the session zone must not move it.
            cases.push(case(
                &[&set],
                format!("SELECT '{v}'::timestamp /* {zone} */"),
            ));
        }
    }
    cases.push(case(&[], "SELECT '12:34:56+02'::timetz".to_string()));
    cases.push(case(&[], "SELECT '1 day 2 hours'::interval".to_string()));
    compare("postgres", run(&db, cases).await);
}

#[cfg(feature = "mysql")]
#[tokio::test]
async fn mysql_or_mariadb() {
    let Ok(url) = std::env::var("PERSISTANT_TEST_MYSQL_URL") else {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
        return;
    };
    let db = persistant_sqlx::MysqlBackend::connect(&url).await.unwrap();
    let flavor = std::env::var("PERSISTANT_TEST_MYSQL_FLAVOR");
    let server = if flavor.as_deref() == Ok("mariadb") {
        "mariadb"
    } else {
        "mysql"
    };
    let columns: [(&str, &[&str]); 6] = [
        (
            "DATE",
            &[
                "2026-10-17",
                "1969-12-31",
                "0001-01-01",
                "1000-01-01",
                "2262-04-12",
                "9999-12-31",
                "0000-00-00",
                "2026-00-00",
                "2026-10-00",
                "0000-01-01",
            ],
        ),
        ("DATETIME", &["2026-10-17 12:34:56", "2026-10-17 00:00:00"]),
        (
            "DATETIME(6)",
            &[
                "2026-10-17 12:34:56.789",
                "2026-10-17 12:34:56.000001",
                "2026-10-17 00:00:00.000000",
                "1969-12-31 23:59:59.999999",
                "9999-12-31 23:59:59.999999",
                "0000-00-00 00:00:00",
                "2026-00-00 12:00:00",
            ],
        ),
        (
            "TIMESTAMP(6) NULL",
            &[
                "1970-01-01 12:00:00",
                "2026-10-17 12:34:56.789",
                "2037-12-31 23:59:59.999999",
                "0000-00-00 00:00:00",
            ],
        ),
        (
            "TIME",
            &[
                "00:00:00",
                "12:34:56",
                "838:59:59",
                "-838:59:59",
                "-00:00:01",
            ],
        ),
        (
            "TIME(6)",
            &[
                "25:00:00.000001",
                "-25:00:00.5",
                "-00:00:00.000001",
                "100:00:00",
            ],
        ),
    ];
    let mut cases = Vec::new();
    for zone in ["+00:00", "+05:30"] {
        for (n, (decl, values)) in columns.iter().enumerate() {
            for (m, v) in values.iter().enumerate() {
                // A temporary table lives on one pooled connection: the name is per case.
                let table = format!("pa_tc_{}_{n}_{m}", zone.starts_with("+05") as u8);
                let setup = [
                    "SET SESSION sql_mode = ''".to_string(),
                    format!("SET SESSION time_zone = '{zone}'"),
                    format!("DROP TEMPORARY TABLE IF EXISTS {table}"),
                    format!("CREATE TEMPORARY TABLE {table} (c {decl})"),
                    format!("INSERT INTO {table} VALUES ('{v}')"),
                ];
                let setup: Vec<&str> = setup.iter().map(String::as_str).collect();
                cases.push(case(&setup, format!("SELECT c FROM {table}")));
            }
        }
    }
    compare(server, run(&db, cases).await);
}
