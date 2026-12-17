// SPDX-License-Identifier: MIT OR Apache-2.0
//! The matrix text <-> `Row` mapping, read through the public `Matrix` API (kills the mutants
//! `cargo mutants` found in `adapter.rs`).
use persistant_core::{IdError, Matrix, ParseError, Reason};

const HEAD: &str =
    "subject_kind\tsubject\tbackend\tversion\tconfig\tenabled\treason\tmetadata\tnote";
const HEAD_EV: &str = "subject_kind\tsubject\tbackend\tversion\tconfig\tenabled\treason\tmetadata\tnote\tprobed_at\ttool_version\tenvironment\tinherited_from";

fn parse(text: &str) -> Result<Matrix, ParseError> {
    Matrix::parse(text)
}

#[test]
fn the_three_reasons_are_read_and_any_other_text_is_refused_with_its_line_and_value() {
    let text = format!(
        "# a comment\n\n{HEAD}\n\
         capability\tkv.a\tsqlite\t1\t\tno\tmissing\t\t\n\
         capability\tkv.b\tsqlite\t1\t\tno\twrong\t\t\n\
         capability\tkv.c\tsqlite\t1\t\tno\tuntested\t\t\n"
    );
    let m = parse(&text).unwrap();
    let reasons: Vec<_> = m.rows().iter().map(|r| r.reason).collect();
    assert_eq!(
        reasons,
        [
            Some(Reason::Missing),
            Some(Reason::Wrong),
            Some(Reason::Untested)
        ]
    );
    assert!(m.rows().iter().all(|r| !r.enabled));

    // Comments and blank lines are counted: the bad row is on line 7.
    let bad = format!(
        "# a comment\n\n{HEAD}\n\
         capability\tkv.a\tsqlite\t1\t\tno\tmissing\t\t\n\n\
         # another\n\
         capability\tkv.b\tsqlite\t1\t\tno\tbecause\t\t\n"
    );
    match parse(&bad).unwrap_err() {
        ParseError::BadReason { line, value } => {
            assert_eq!((line, value.as_str()), (7, "because"));
        }
        other => panic!("wrong error: {other}"),
    }
}

#[test]
fn bad_ids_keep_their_kind_and_position() {
    let row = |id: &str| format!("{HEAD}\ncapability\t{id}\tsqlite\t1\t\tno\tmissing\t\t\n");
    let err = |id: &str| match parse(&row(id)).unwrap_err() {
        ParseError::BadId { line, error } => (line, error),
        other => panic!("wrong error: {other}"),
    };
    assert_eq!(err(""), (2, IdError::Empty));
    assert_eq!(err("kv..a"), (2, IdError::BadDot));
    assert_eq!(err("kv.A"), (2, IdError::BadChar { at: 3 }));
}

#[test]
fn evidence_columns_ride_in_extra_and_round_trip() {
    let text = format!(
        "{HEAD_EV}\n\
         capability\tkv.a\tsqlite\t1\t\tyes\t\ttest=t::a\t\t2026-01-02T03:04:05Z\t3.46\tos=linux\tos=any\n\
         capability\tkv.b\tsqlite\t1\t\tyes\t\ttest=t::b\t\t\t\t\t?\n\
         capability\tkv.c\tsqlite\t1\t\tyes\t\ttest=t::c\t\t\t\t\t\n"
    );
    let m = parse(&text).unwrap();
    let ex = |i: usize, k: &str| m.rows()[i].extra.get(k).cloned();
    assert_eq!(ex(0, "probed_at").as_deref(), Some("2026-01-02T03:04:05Z"));
    assert_eq!(ex(0, "tool_version").as_deref(), Some("3.46"));
    assert_eq!(ex(0, "environment").as_deref(), Some("os=linux"));
    assert_eq!(ex(0, "inherited_from").as_deref(), Some("os=any"));
    assert_eq!(ex(1, "inherited_from").as_deref(), Some("?"));
    for k in ["probed_at", "tool_version", "environment", "inherited_from"] {
        assert_eq!(
            ex(2, k),
            None,
            "an empty {k} is absent, not an empty string"
        );
    }
    assert_eq!(ex(1, "environment"), None);

    // Written back, the values survive in the file's spelling, and the probe id is `test` again.
    let again = parse(&m.to_tsv()).unwrap();
    assert_eq!(again, m);
    let tsv = m.to_tsv();
    for needle in ["2026-01-02T03:04:05Z", "3.46", "os=linux", "os=any"] {
        assert!(tsv.contains(needle), "{needle} lost:\n{tsv}");
    }
    assert_eq!(
        again.rows()[1]
            .extra
            .get("inherited_from")
            .map(String::as_str),
        Some("?")
    );
}
