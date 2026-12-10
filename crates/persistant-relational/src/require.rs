// SPDX-License-Identifier: MIT OR Apache-2.0
//! `rel.dialect(d, min)`: a program that writes SQL for one dialect says so, and any other server is
//! refused before the first statement.
//!
//! There is no matrix row for it: the answer is read off the connected server, not measured in
//! advance. MariaDB is not MySQL here.

use crate::{Dialect, RelError, RelationalBackend};

/// Refuse `backend` unless it speaks `dialect` at version `min` or later.
///
/// `min` is compared number by number: `&[16]` is PostgreSQL 16 or later, `&[3, 45]` is SQLite 3.45
/// or later, `&[]` accepts any version of the dialect. A version that does not start with a number
/// is refused when `min` is not empty.
///
/// # Errors
///
/// [`RelError::Unsupported`], naming what was wanted and what was found.
pub fn require_dialect<R: RelationalBackend>(
    backend: &R,
    dialect: &Dialect,
    min: &[u32],
) -> Result<(), RelError> {
    check(dialect, min, &backend.dialect(), backend.version())
}

fn check(want: &Dialect, min: &[u32], got: &Dialect, version: &str) -> Result<(), RelError> {
    if want == got && at_least(version, min) {
        return Ok(());
    }
    let min: Vec<String> = min.iter().map(u32::to_string).collect();
    let min = if min.is_empty() {
        String::new()
    } else {
        format!(" {} or later", min.join("."))
    };
    Err(RelError::Unsupported(format!(
        "this program needs {want}{min}; the server is {got} {version}"
    )))
}

/// Whether the dotted `version` is `min` or later. A part missing from `version` counts as 0.
fn at_least(version: &str, min: &[u32]) -> bool {
    if min.is_empty() {
        return true;
    }
    let have: Vec<u32> = version
        .split('.')
        .map_while(|part| {
            let digits = part.split(|c: char| !c.is_ascii_digit()).next()?;
            digits.parse().ok()
        })
        .collect();
    if have.is_empty() {
        return false;
    }
    for (i, &want) in min.iter().enumerate() {
        let got = have.get(i).copied().unwrap_or(0);
        if got != want {
            return got > want;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pg(version: &str, min: &[u32]) -> bool {
        check(&Dialect::Postgres, min, &Dialect::Postgres, version).is_ok()
    }

    #[test]
    fn the_version_is_compared_number_by_number() {
        assert!(pg("16.15", &[16]));
        assert!(pg("16.15", &[16, 15]));
        assert!(pg("17.0", &[16, 15]));
        assert!(!pg("16.15", &[16, 16]));
        assert!(!pg("16.15", &[17]));
        // As text "9.6" sorts after "16" and "11.10" before "11.4".
        assert!(!pg("9.6", &[16]));
        assert!(pg("11.10.1", &[11, 4]));
        // A missing part is 0.
        assert!(pg("16", &[16, 0]));
        assert!(!pg("16", &[16, 1]));
        assert!(pg("17beta1", &[17]));
    }

    #[test]
    fn an_unreadable_version_is_refused_unless_no_minimum_is_asked() {
        assert!(!pg("", &[1]));
        assert!(!pg("devel", &[1]));
        assert!(pg("devel", &[]));
    }

    #[test]
    fn another_dialect_is_refused_and_named() {
        let e = check(&Dialect::MySql, &[8, 4], &Dialect::MariaDb, "11.4.13").unwrap_err();
        assert_eq!(
            e,
            RelError::Unsupported(
                "this program needs mysql 8.4 or later; the server is mariadb 11.4.13".to_string()
            )
        );
        assert!(check(&Dialect::Postgres, &[], &Dialect::Sqlite, "3.51.3").is_err());
    }
}
