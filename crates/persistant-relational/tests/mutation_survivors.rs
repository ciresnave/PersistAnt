// SPDX-License-Identifier: MIT OR Apache-2.0
//! Tests written for survivors of the first `cargo mutants` run on this crate (see
//! `docs/MUTATION.md`): the `Row` accessors and the `RelError` readers. Each asserts the value a
//! caller reads, and the `None` for every other column kind.

use persistant_relational::{RelError, Row, ServerError, Value};

fn row() -> Row {
    Row::new(vec![
        Value::Bytes(vec![7, 8]),
        Value::Int(42),
        Value::Text("hello".into()),
    ])
}

#[test]
fn bytes_reads_only_bytes_columns() {
    let r = row();
    assert_eq!(r.bytes(0), Some(&[7u8, 8][..]));
    assert_eq!(r.bytes(1), None);
    assert_eq!(r.bytes(2), None);
    assert_eq!(r.bytes(9), None);
}

#[test]
fn int_reads_only_int_columns() {
    let r = row();
    assert_eq!(r.int(1), Some(42));
    assert_eq!(r.int(0), None);
    assert_eq!(r.int(2), None);
    assert_eq!(r.int(9), None);
}

#[test]
fn text_reads_only_text_columns() {
    let r = row();
    assert_eq!(r.text(2), Some("hello"));
    assert_eq!(r.text(0), None);
    assert_eq!(r.text(1), None);
    assert_eq!(r.text(9), None);
}

#[test]
fn constraint_and_server_error_are_read_from_the_five_carrying_variants() {
    let server = || ServerError::new("23505", "duplicate key");
    let c = || Some("the_constraint".to_string());
    let carrying = [
        RelError::unique_violation(c(), Some(server())),
        RelError::foreign_key_violation(c(), Some(server())),
        RelError::check_violation(c(), Some(server())),
        RelError::not_null_violation(c(), Some(server())),
        RelError::database(c(), Some(server())),
    ];
    for e in &carrying {
        assert_eq!(e.constraint(), Some("the_constraint"), "{e}");
        assert_eq!(e.server_error(), Some(&server()), "{e}");
    }
    let bare = RelError::unique_violation(None, None);
    assert_eq!(bare.constraint(), None);
    assert_eq!(bare.server_error(), None);
}
