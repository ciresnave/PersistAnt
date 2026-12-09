// SPDX-License-Identifier: MIT OR Apache-2.0
//! `matrix/sqlx-pitr-*.tsv` are written by the point-in-time recovery run (`.github/scripts/pitr.sh`),
//! not by the server matrix examples. Each holds one `ops.pitr` row, on, with its controls held.
#![cfg(feature = "core")]

use persistant::capability::Matrix;

#[test]
fn each_pitr_file_holds_one_row_that_was_measured() {
    for (backend, text) in [
        ("postgres", include_str!("../matrix/sqlx-pitr-postgres.tsv")),
        ("mariadb", include_str!("../matrix/sqlx-pitr-mariadb.tsv")),
        ("mysql", include_str!("../matrix/sqlx-pitr-mysql.tsv")),
    ] {
        let m = Matrix::parse(text).expect("the pitr matrix parses");
        let [row] = m.rows() else {
            panic!("{backend}: expected one row, got {}", m.rows().len());
        };
        assert_eq!(row.subject.as_str(), "ops.pitr");
        assert_eq!(row.backend, backend);
        assert!(row.enabled, "{backend}: {}", row.note);
        assert_eq!(row.metadata.get("controls"), Some("held"));
    }
}
