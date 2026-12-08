// SPDX-License-Identifier: MIT OR Apache-2.0
//! The probe behind `ops.pitr` on PostgreSQL and MariaDB. It never backs up or restores: provisioning does that
//! (`DESIGN-KINDS`, non-goal 2), here `.github/scripts/pitr.sh`, which calls it.
//!
//! - `write <state>`: on the source server, write rows, record them and the instant, then change them.
//! - `read <state>`: on a restored server, print `target` (the rows as recorded at the instant),
//!   `latest` (the rows as finally written) or `neither`.
//! - `row <at-target> <control>`: print the matrix file from what two restores read: one to the
//!   instant, and the known-bad one to the end of the log, which must read `latest`.
//!
//! The server is `PERSISTANT_TEST_DATABASE_URL` (`postgres://..` or `mysql://..`).

use persistant_core::{CapabilityId, Config, Controls, Matrix, Verdict};
use persistant_relational::{Dialect, RelationalBackend, Value};
use persistant_sqlx::{MysqlBackend, PgBackend};
use std::time::Duration;

const T: &str = "persistant_pitr";

async fn contents<R: RelationalBackend>(db: &R) -> String {
    db.query(&format!("SELECT id, n FROM {T} ORDER BY id"), &[])
        .await
        .expect("read the rows")
        .iter()
        .map(|r| format!("{:?}", r.values))
        .collect()
}

async fn run<R: RelationalBackend>(db: &R, sql: &str) {
    db.execute(sql, &[]).await.expect(sql);
}

/// The first row of a one-row query, as text.
async fn texts<R: RelationalBackend>(db: &R, sql: &str) -> Vec<String> {
    db.query(sql, &[])
        .await
        .expect(sql)
        .first()
        .expect("one row")
        .values
        .iter()
        .map(|v| match v {
            Value::Text(t) => t.clone(),
            Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
            other => panic!("expected text from {sql}: {other:?}"),
        })
        .collect()
}

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let url = std::env::var("PERSISTANT_TEST_DATABASE_URL")
        .expect("PERSISTANT_TEST_DATABASE_URL must name a server");
    if url.starts_with("mysql") {
        probe(&MysqlBackend::connect(&url).await.expect("connect")).await;
    } else {
        probe(&PgBackend::connect(&url).await.expect("connect")).await;
    }
}

async fn probe<R: RelationalBackend>(db: &R) {
    let postgres = matches!(db.dialect(), Dialect::Postgres);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["write", state] => {
            run(db, &format!("DROP TABLE IF EXISTS {T}")).await;
            run(
                db,
                &format!("CREATE TABLE {T} (id BIGINT PRIMARY KEY, n BIGINT NOT NULL)"),
            )
            .await;
            run(
                db,
                &format!("INSERT INTO {T} VALUES (1, 10), (2, 20), (3, 30)"),
            )
            .await;
            let at_target = contents(db).await;
            // A gap on both sides, so no commit shares the instant (`mariadb-binlog` stops by the
            // second, so more than one second).
            tokio::time::sleep(Duration::from_secs(2)).await;
            let now = if postgres {
                "SELECT to_char(clock_timestamp() AT TIME ZONE 'UTC', \
                 'YYYY-MM-DD HH24:MI:SS.US') || '+00'"
            } else {
                "SELECT DATE_FORMAT(UTC_TIMESTAMP(), '%Y-%m-%d %H:%i:%s')"
            };
            let instant = texts(db, now).await.remove(0);
            tokio::time::sleep(Duration::from_secs(2)).await;
            run(db, &format!("UPDATE {T} SET n = 11 WHERE id = 1")).await;
            run(db, &format!("DELETE FROM {T} WHERE id = 2")).await;
            run(db, &format!("INSERT INTO {T} VALUES (4, 40)")).await;
            let latest = contents(db).await;
            assert_ne!(at_target, latest, "the later writes changed nothing");
            std::fs::write(state, format!("{instant}\n{at_target}\n{latest}\n"))
                .expect("write the state file");
            println!("{instant}");
        }
        ["read", state] => {
            let state = std::fs::read_to_string(state).expect("read the state file");
            let mut lines = state.lines().skip(1);
            let (at_target, latest) =
                (lines.next().expect("target"), lines.next().expect("latest"));
            let got = contents(db).await;
            println!(
                "{}",
                if got == at_target {
                    "target"
                } else if got == latest {
                    "latest"
                } else {
                    "neither"
                }
            );
        }
        ["row", at_target, control] => {
            // `latest` from the control says both that the log carried the later writes (positive) and
            // that the comparison tells a wrong restore from a right one (known bad).
            let held = control == "latest";
            let verdict = if at_target == "target" {
                Verdict::Exact
            } else {
                Verdict::Wrong
            };
            // Where the restore ran is the server's platform, not this program's.
            let platform = texts(
                db,
                if postgres {
                    "SELECT version()"
                } else {
                    "SELECT CONCAT(@@version_compile_machine, ' ', @@version_compile_os)"
                },
            )
            .await
            .remove(0)
            .to_lowercase();
            let os = ["linux", "windows", "darwin"]
                .into_iter()
                .find(|o| platform.contains(o))
                .expect("a known server operating system");
            let arch = ["x86_64", "aarch64"]
                .into_iter()
                .find(|a| platform.contains(a))
                .expect("a known server architecture");
            let metadata = Config::new()
                .with("os", os)
                .with("arch", arch)
                .with("test", "pitr::ops.pitr")
                .with("controls", if held { "held" } else { "failed" });
            let row = verdict
                .into_row(
                    CapabilityId::new("ops.pitr").expect("valid id"),
                    db.backend(),
                    db.version(),
                    Config::new()
                        .with("dialect", if postgres { "postgres" } else { "mariadb" })
                        .with(
                            "pitr",
                            if postgres {
                                "base-backup+wal-archive"
                            } else {
                                "dump+binary-log"
                            },
                        ),
                    metadata,
                    Controls {
                        positive_passed: held,
                        known_bad_failed: held,
                    },
                )
                .expect("an on row needs both controls to hold");
            print!("{}", Matrix::from_rows(vec![row]).to_tsv());
        }
        _ => panic!("usage: pitr_probe write <state> | read <state> | row <at-target> <control>"),
    }
}
