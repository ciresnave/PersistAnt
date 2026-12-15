// SPDX-License-Identifier: MIT OR Apache-2.0
//! Each database driver is selected by its own feature of this crate, and none pulls in another:
//! `sqlite` enables sqlx's `sqlite` and not `mysql`, `mysql` enables sqlx's `mysql` and not `sqlite`,
//! and the default build has neither (a file-store consumer must not compile the MySQL driver, and a
//! server consumer must not compile the bundled SQLite C library). sqlx's `postgres` stays on in every
//! build: `PgBackend` is not behind a feature.
//!
//! Reads the resolved feature set of sqlx for what a consumer builds (normal and build edges).
//!
//! Mutation: make the `sqlite` feature `["sqlx/sqlite", "sqlx/mysql"]` in this crate's `Cargo.toml` and
//! `sqlite_selects_only_sqlite` fails.

use std::process::Command;

fn sqlx_features(extra: &[&str]) -> Vec<String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(["tree", "--locked", "-p", "persistant-sqlx"])
        .args(extra)
        .args(["-e", "normal,build", "-i", "sqlx", "--format", "{p} [{f}]"])
        .output()
        .expect("run cargo tree");
    assert!(
        out.status.success(),
        "cargo tree failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf-8");
    let first = text.lines().next().expect("cargo tree printed nothing");
    assert!(first.starts_with("sqlx "), "unexpected first line: {first}");
    let open = first.find('[').expect("no feature list");
    let list: Vec<String> = first[open + 1..first.len() - 1]
        .split(',')
        .map(str::to_owned)
        .collect();
    // Positive control: the list is read (`postgres` is on in every build).
    assert!(
        list.iter().any(|f| f == "postgres"),
        "feature list not read: {list:?}"
    );
    list
}

fn has(list: &[String], f: &str) -> bool {
    list.iter().any(|x| x == f)
}

#[test]
fn default_selects_no_extra_driver() {
    let l = sqlx_features(&[]);
    assert!(!has(&l, "sqlite") && !has(&l, "mysql"), "{l:?}");
}

#[test]
fn sqlite_selects_only_sqlite() {
    let l = sqlx_features(&["--features", "sqlite"]);
    assert!(has(&l, "sqlite"), "control: sqlite feature not seen: {l:?}");
    assert!(!has(&l, "mysql"), "{l:?}");
}

#[test]
fn mysql_selects_only_mysql() {
    let l = sqlx_features(&["--features", "mysql"]);
    assert!(has(&l, "mysql"), "control: mysql feature not seen: {l:?}");
    assert!(!has(&l, "sqlite"), "{l:?}");
}
