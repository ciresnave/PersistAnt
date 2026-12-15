// SPDX-License-Identifier: MIT OR Apache-2.0
//! MySQL and MariaDB: each constraint category carries the server's SQLSTATE and message; an error
//! the driver does not classify stays `Backend`, with no server error.
#![cfg(feature = "mysql")]

use persistant_relational::{RelError, RelationalBackend};
use persistant_sqlx::MysqlBackend;

fn url() -> Option<String> {
    let url = std::env::var("PERSISTANT_TEST_MYSQL_URL").ok();
    if url.is_none() {
        assert!(
            std::env::var("PERSISTANT_REQUIRE_MYSQL").as_deref() != Ok("1"),
            "PERSISTANT_REQUIRE_MYSQL=1 but PERSISTANT_TEST_MYSQL_URL is not set"
        );
        eprintln!("skipped: PERSISTANT_TEST_MYSQL_URL is not set");
    }
    url
}

/// The SQLSTATE, after checking the message names what was refused.
fn state(e: &RelError, needle: &str) -> String {
    let s = e
        .server_error()
        .unwrap_or_else(|| panic!("no server error on {e:?}"));
    assert!(s.message.contains(needle), "{needle:?} not in {s:?}");
    s.sqlstate.clone()
}

#[tokio::test]
async fn a_constraint_error_keeps_the_servers_code_and_message() {
    let Some(url) = url() else { return };
    let db = MysqlBackend::connect(&url).await.unwrap();
    let parent = format!("pa_se_p_{}", std::process::id());
    let child = format!("pa_se_c_{}", std::process::id());
    let run = async |sql: String| db.execute(&sql, &[]).await;
    run(format!("DROP TABLE IF EXISTS {child}")).await.unwrap();
    run(format!("DROP TABLE IF EXISTS {parent}")).await.unwrap();
    run(format!("CREATE TABLE {parent} (id int PRIMARY KEY)"))
        .await
        .unwrap();
    run(format!(
        "CREATE TABLE {child} (id int PRIMARY KEY, n int NOT NULL CHECK (n > 0), p int, \
         FOREIGN KEY (p) REFERENCES {parent} (id))"
    ))
    .await
    .unwrap();
    run(format!("INSERT INTO {child} VALUES (1, 1, NULL)"))
        .await
        .unwrap();
    let insert = |row: &str| run(format!("INSERT INTO {child} VALUES {row}"));

    let dup = insert("(1, 1, NULL)").await.unwrap_err();
    assert!(matches!(dup, RelError::UniqueViolation { .. }), "{dup:?}");
    assert_eq!(state(&dup, "Duplicate entry"), "23000");

    let fk = insert("(2, 1, 99)").await.unwrap_err();
    assert!(matches!(fk, RelError::ForeignKeyViolation { .. }), "{fk:?}");
    assert_eq!(state(&fk, "foreign key"), "23000");

    // MySQL gives a CHECK violation `HY000`, MariaDB `23000`.
    let chk = insert("(3, 0, NULL)").await.unwrap_err();
    assert!(matches!(chk, RelError::CheckViolation { .. }), "{chk:?}");
    assert!(["HY000", "23000"].contains(&state(&chk, &child).as_str()));

    let null = insert("(4, NULL, NULL)").await.unwrap_err();
    assert!(
        matches!(null, RelError::NotNullViolation { .. }),
        "{null:?}"
    );
    assert_eq!(state(&null, "cannot be null"), "23000");

    // control: a server error with no category here is still `Backend`
    let none = run("SELECT id FROM pa_se_no_such_table".into())
        .await
        .unwrap_err();
    assert!(matches!(none, RelError::Backend(_)), "{none:?}");
    assert!(none.server_error().is_none());

    run(format!("DROP TABLE {child}")).await.unwrap();
    run(format!("DROP TABLE {parent}")).await.unwrap();
}
