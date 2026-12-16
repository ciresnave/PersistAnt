// SPDX-License-Identifier: MIT OR Apache-2.0
//! Each database driver is selected by its own feature of this crate, and none pulls in another:
//! `sqlite` enables sqlx's `sqlite` only, `mysql` sqlx's `mysql` only, `postgres` sqlx's `postgres` only, and the
//! default build has none of them (a file-store consumer must not compile the MySQL or PostgreSQL drivers, and a
//! server consumer must not compile the bundled SQLite C library). ROADMAP row 68 split `postgres` out; before it,
//! sqlx's `postgres` was on in every build.
//!
//! Reads the resolved feature set of sqlx for what a consumer builds (normal and build edges).
//!
//! Mutations: make the `sqlite` feature `["sqlx/sqlite", "sqlx/mysql"]` (or `"sqlx/postgres"`) in this crate's
//! `Cargo.toml` and `sqlite_selects_only_sqlite` fails; add `"persistant-sqlx/postgres"` to the root `registry-sqlite`
//! and `only_the_postgres_registry_feature_compiles_sqlx_postgres` fails.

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
    // Positive control: the list is read (`migrate` is on in every build).
    assert!(
        list.iter().any(|f| f == "migrate"),
        "feature list not read: {list:?}"
    );
    list
}

/// Does `cargo tree` for `args` find the package `sqlx-postgres` in what a consumer builds (normal and build edges)?
fn pulls_sqlx_postgres(args: &[&str]) -> bool {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let out = Command::new(cargo)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args([
            "tree",
            "--locked",
            "-e",
            "normal,build",
            "-i",
            "sqlx-postgres",
        ])
        .args(args)
        .output()
        .expect("run cargo tree");
    // cargo tree -i exits non-zero ("did not match any packages") when the package is not in the graph.
    out.status.success() && String::from_utf8_lossy(&out.stdout).starts_with("sqlx-postgres ")
}

fn has(list: &[String], f: &str) -> bool {
    list.iter().any(|x| x == f)
}

#[test]
fn default_selects_no_extra_driver() {
    let l = sqlx_features(&[]);
    assert!(
        !has(&l, "sqlite") && !has(&l, "mysql") && !has(&l, "postgres"),
        "{l:?}"
    );
}

#[test]
fn postgres_selects_only_postgres() {
    let l = sqlx_features(&["--features", "postgres"]);
    assert!(
        has(&l, "postgres"),
        "control: postgres feature not seen: {l:?}"
    );
    assert!(!has(&l, "sqlite") && !has(&l, "mysql"), "{l:?}");
}

/// Through the root crate, which is what a consumer depends on: the file-store, SQLite and MySQL registry
/// features do not compile `sqlx-postgres`, and `registry-postgres` does (the positive control).
#[test]
fn only_the_postgres_registry_feature_compiles_sqlx_postgres() {
    assert!(
        pulls_sqlx_postgres(&["-p", "persistant", "--features", "registry-postgres"]),
        "control: registry-postgres must pull sqlx-postgres"
    );
    for f in [
        "registry",
        "registry-sqlite",
        "registry-mysql",
        "sqlx-driver",
    ] {
        assert!(
            !pulls_sqlx_postgres(&["-p", "persistant", "--features", f]),
            "{f} compiles sqlx-postgres"
        );
    }
}

#[test]
fn sqlite_selects_only_sqlite() {
    let l = sqlx_features(&["--features", "sqlite"]);
    assert!(has(&l, "sqlite"), "control: sqlite feature not seen: {l:?}");
    assert!(!has(&l, "mysql") && !has(&l, "postgres"), "{l:?}");
}

#[test]
fn mysql_selects_only_mysql() {
    let l = sqlx_features(&["--features", "mysql"]);
    assert!(has(&l, "mysql"), "control: mysql feature not seen: {l:?}");
    assert!(!has(&l, "sqlite") && !has(&l, "postgres"), "{l:?}");
}
