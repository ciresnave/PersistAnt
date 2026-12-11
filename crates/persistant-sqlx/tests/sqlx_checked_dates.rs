// SPDX-License-Identifier: MIT OR Apache-2.0
//! Statements with date and time values compile with sqlx's own check on (feature `sqlx-check`),
//! although sqlx knows no `jiff` type (ROADMAP row 66). Compiling is the test: the check is a build
//! step, and what the statements do at run time is `sqlx_bridge.rs`'s job. Run with
//! `SQLX_OFFLINE=true cargo test -p persistant-sqlx --test sqlx_checked_dates --features
//! bridge,sqlx/macros,sqlx/uuid,persistant-macros/sqlx-check`.

use persistant_macros::{FromRow, sqlx_query, sqlx_query_as, sqlx_query_scalar};

#[derive(FromRow)]
#[persistant(crate = ::persistant_relational)]
#[allow(dead_code, reason = "the test only builds the statement")]
struct Row {
    id: uuid::Uuid,
    at: jiff::Timestamp,
    label: Option<String>,
}

#[test]
fn statements_with_dates_compile_with_the_check_on() {
    let id = uuid::Uuid::from_u128(1);
    let at = jiff::Timestamp::UNIX_EPOCH;

    // A date parameter, no columns.
    let _ = sqlx_query!(
        crate = ::persistant_relational,
        "INSERT INTO persistant_sqlxb (id, at, label) VALUES ($1, $2, $3)",
        id,
        at,
        Some("a")
    );
    // A date column, in the record form and in the caller's struct.
    let _ = sqlx_query!(
        crate = ::persistant_relational,
        "SELECT id, at, label FROM persistant_sqlxb WHERE id = $1",
        id
    );
    let _ = sqlx_query_as!(
        crate = ::persistant_relational,
        Row,
        "SELECT id, at, label FROM persistant_sqlxb WHERE id = $1",
        id
    );
    // A date parameter beside a column sqlx can still type.
    let _ = sqlx_query!(
        crate = ::persistant_relational,
        "SELECT label FROM persistant_sqlxb WHERE at = $1",
        at
    );
    // A scalar date, with an optional date parameter.
    let _ = sqlx_query_scalar!(
        crate = ::persistant_relational,
        "SELECT at FROM persistant_sqlxb WHERE at > $1",
        Some(at)
    );
}
