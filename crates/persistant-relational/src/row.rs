// SPDX-License-Identifier: MIT OR Apache-2.0
//! Typed rows: a struct read from a result row, and the compile-time checks `sql!(as T, ..)` makes
//! between a `SELECT` list and that struct. Feature `sql`.
//!
//! A row is read **by position**: field `n` takes column `n`. The names are checked at build time
//! (and the types, and nullability, against the schema snapshot), not used at run time.
//!
//! The types are the intersection the engines share, and each is a documented loss against the
//! engine's own (`docs/DECODER-AUDIT.md`): `i64` and `i32` (an integer column of any width), `f64`,
//! `bool` (a boolean, or an integer 0 or 1: MySQL has no other), `String`, `Vec<u8>`, and `Option` of
//! any of them for a column that can be NULL. With the features `uuid`, `chrono`, `jiff` and `json`, also
//! `uuid::Uuid`, `chrono::{DateTime<Utc>, NaiveDateTime, NaiveDate, NaiveTime}` (deprecated), with `jiff` the
//! `jiff::Timestamp` and `jiff::civil` types, and `serde_json::Value`,
//! read from the canonical text the drivers return. Decimals and arrays are still read with
//! the driver's own types, through `PgBackend::pool()` and friends.

use crate::{RelError, Row, Value};
use std::marker::PhantomData;
use unisql_embed::Query;

/// What a field holds, as far as a column's class is concerned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum FieldKind {
    /// `i64`, `i32`.
    Int,
    /// `f64`.
    Float,
    /// `bool`.
    Bool,
    /// `String`.
    Text,
    /// `Vec<u8>`.
    Bytes,
    /// `()`: a `void` column (PostgreSQL), which has no value to read.
    Unit,
}

impl FieldKind {
    const fn bit(self) -> u8 {
        1 << (self as u8)
    }
}

/// One field of a [`FromRow`] struct, as `#[derive(FromRow)]` reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// The field's name (what `sql!(as T, ..)` matches against the column's name).
    pub name: &'static str,
    /// What it holds.
    pub kind: FieldKind,
    /// Whether it is an `Option`, so a NULL column can be read into it.
    pub nullable: bool,
}

/// A type that can be read from a result row. Derive it: `#[derive(persistant::FromRow)]`.
pub trait FromRow: Sized {
    /// The fields in order; the checks of `sql!(as T, ..)` compare the `SELECT` list with these.
    const FIELDS: &'static [Field];

    /// Read the row, field `n` from column `n`.
    fn from_row(row: &Row) -> Result<Self, RelError>;
}

/// A value a field can hold. Implemented for the types listed in the module documentation; the derive
/// needs nothing else from a field's type, so an unsupported type is the compiler's "trait bound not
/// satisfied", at the field.
pub trait FromValue: Sized {
    /// What the type holds.
    const KIND: FieldKind;
    /// Whether the type is an `Option`.
    const NULLABLE: bool = false;

    /// Read the type from a cell; `Err` is the reason it cannot.
    fn from_value(v: &Value) -> Result<Self, String>;
}

fn wrong(expected: &str, got: &Value) -> String {
    format!("expected {expected}, got {got:?}")
}

impl FromValue for i64 {
    const KIND: FieldKind = FieldKind::Int;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Int(n) => Ok(*n),
            other => Err(wrong("an integer", other)),
        }
    }
}

impl FromValue for i32 {
    const KIND: FieldKind = FieldKind::Int;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Int(n) => i32::try_from(*n).map_err(|_| format!("{n} does not fit an i32")),
            other => Err(wrong("an integer", other)),
        }
    }
}

impl FromValue for f64 {
    const KIND: FieldKind = FieldKind::Float;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Float(f) => Ok(*f),
            other => Err(wrong("a float", other)),
        }
    }
}

impl FromValue for bool {
    const KIND: FieldKind = FieldKind::Bool;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Bool(b) => Ok(*b),
            // MySQL and SQLite store a boolean as an integer.
            Value::Int(0) => Ok(false),
            Value::Int(1) => Ok(true),
            other => Err(wrong("a boolean (or 0 or 1)", other)),
        }
    }
}

/// A `void` column (PostgreSQL: a function declared `RETURNS void`) has no value: the driver carries
/// it as [`Value::Null`] and it reads as `()`. A column typed `Option<()>` (sqlx cannot say a void
/// column is non-null, so `sqlx_query!` types it so) reads as `None`.
impl FromValue for () {
    const KIND: FieldKind = FieldKind::Unit;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Null => Ok(()),
            other => Err(wrong("a void column (NULL)", other)),
        }
    }
}

impl FromValue for String {
    const KIND: FieldKind = FieldKind::Text;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Text(s) => Ok(s.clone()),
            // MySQL returns some text columns as bytes.
            Value::Bytes(b) => {
                String::from_utf8(b.clone()).map_err(|_| "bytes that are not UTF-8".to_string())
            }
            other => Err(wrong("text", other)),
        }
    }
}

impl FromValue for Vec<u8> {
    const KIND: FieldKind = FieldKind::Bytes;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Bytes(b) => Ok(b.clone()),
            other => Err(wrong("bytes", other)),
        }
    }
}

impl<T: FromValue> FromValue for Option<T> {
    const KIND: FieldKind = T::KIND;
    const NULLABLE: bool = true;
    fn from_value(v: &Value) -> Result<Self, String> {
        match v {
            Value::Null => Ok(None),
            other => T::from_value(other).map(Some),
        }
    }
}

/// A value that can be bound as a statement parameter: the mirror of [`FromValue`]. The types the
/// drivers carry as canonical text (`docs/DECODER-AUDIT.md`) are sent as that text, so a statement
/// that compares such a column casts the placeholder (`CAST($1 AS uuid)`).
pub trait ToValue {
    /// The parameter.
    fn to_value(&self) -> Value;
}

impl ToValue for Value {
    fn to_value(&self) -> Value {
        self.clone()
    }
}

impl ToValue for i64 {
    fn to_value(&self) -> Value {
        Value::Int(*self)
    }
}

impl ToValue for i32 {
    fn to_value(&self) -> Value {
        Value::Int(i64::from(*self))
    }
}

impl ToValue for f64 {
    fn to_value(&self) -> Value {
        Value::Float(*self)
    }
}

impl ToValue for bool {
    fn to_value(&self) -> Value {
        Value::Bool(*self)
    }
}

impl ToValue for str {
    fn to_value(&self) -> Value {
        Value::Text(self.to_string())
    }
}

impl ToValue for String {
    fn to_value(&self) -> Value {
        Value::Text(self.clone())
    }
}

impl ToValue for [u8] {
    fn to_value(&self) -> Value {
        Value::Bytes(self.to_vec())
    }
}

impl ToValue for Vec<u8> {
    fn to_value(&self) -> Value {
        Value::Bytes(self.clone())
    }
}

impl<T: ToValue + ?Sized> ToValue for &T {
    fn to_value(&self) -> Value {
        (**self).to_value()
    }
}

/// Array parameters (`= ANY($1)`): PostgreSQL only; see [`Value::Array`]. A `Vec<T>` is the same array.
macro_rules! array_to_value {
    ($($t:ty),*) => {$(
        impl ToValue for [$t] {
            fn to_value(&self) -> Value {
                Value::Array(self.iter().map(ToValue::to_value).collect())
            }
        }
        impl ToValue for Vec<$t> {
            fn to_value(&self) -> Value {
                self.as_slice().to_value()
            }
        }
    )*};
}
array_to_value!(i64, i32, f64, bool, String);

impl ToValue for [&str] {
    fn to_value(&self) -> Value {
        Value::Array(self.iter().map(|s| Value::Text((*s).to_string())).collect())
    }
}

impl<T: ToValue> ToValue for Option<T> {
    fn to_value(&self) -> Value {
        self.as_ref().map_or(Value::Null, ToValue::to_value)
    }
}

/// The text a cell must hold for a type read from canonical text.
#[cfg(any(
    feature = "uuid",
    feature = "chrono",
    feature = "jiff",
    feature = "json"
))]
fn text_of<'a>(v: &'a Value, what: &str) -> Result<&'a str, String> {
    match v {
        Value::Text(s) => Ok(s),
        other => Err(wrong(what, other)),
    }
}

/// `uuid::Uuid`, read from the canonical text of a `uuid` column. Feature `uuid`.
#[cfg(feature = "uuid")]
impl FromValue for uuid::Uuid {
    const KIND: FieldKind = FieldKind::Text;
    fn from_value(v: &Value) -> Result<Self, String> {
        let s = text_of(v, "a uuid as text")?;
        uuid::Uuid::parse_str(s).map_err(|e| format!("{s:?} is not a uuid: {e}"))
    }
}

#[cfg(feature = "uuid")]
impl ToValue for uuid::Uuid {
    fn to_value(&self) -> Value {
        Value::Text(self.hyphenated().to_string())
    }
}

/// A `uuid[]` parameter: the elements are canonical uuid text, so a statement run through `sqlx_query!`
/// gets the `uuid[]` type from sqlx's description of the parameter; run by hand it would bind as `text[]`.
/// PostgreSQL only. Feature `uuid`.
#[cfg(feature = "uuid")]
impl ToValue for [uuid::Uuid] {
    fn to_value(&self) -> Value {
        Value::Array(self.iter().map(ToValue::to_value).collect())
    }
}

#[cfg(feature = "uuid")]
impl ToValue for Vec<uuid::Uuid> {
    fn to_value(&self) -> Value {
        self.as_slice().to_value()
    }
}

/// `chrono` types, read from the ISO 8601 text the drivers return (`timestamptz` in UTC with `Z`; a
/// space for the `T` is accepted, as SQLite stores what the program wrote). Feature `chrono`,
/// deprecated (`RUSTSEC-2026-0543`): `jiff` replaces it.
#[cfg(feature = "chrono")]
mod chrono_values {
    use super::{FieldKind, FromValue, ToValue, Value, text_of};
    use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, SecondsFormat, Utc};

    impl FromValue for DateTime<Utc> {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a timestamp as text")?.replacen(' ', "T", 1);
            if let Ok(t) = DateTime::parse_from_rfc3339(&s) {
                return Ok(t.with_timezone(&Utc));
            }
            // No offset: the text of a `timestamp` is read as UTC, as MySQL's TIMESTAMP is.
            NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f")
                .map(|n| n.and_utc())
                .map_err(|e| format!("{s:?} is not a timestamp: {e}"))
        }
    }

    impl ToValue for DateTime<Utc> {
        fn to_value(&self) -> Value {
            Value::Text(self.to_rfc3339_opts(SecondsFormat::AutoSi, true))
        }
    }

    impl FromValue for NaiveDateTime {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a timestamp as text")?.replacen(' ', "T", 1);
            NaiveDateTime::parse_from_str(&s, "%Y-%m-%dT%H:%M:%S%.f")
                .map_err(|e| format!("{s:?} is not a timestamp: {e}"))
        }
    }

    impl ToValue for NaiveDateTime {
        fn to_value(&self) -> Value {
            Value::Text(self.format("%Y-%m-%dT%H:%M:%S%.f").to_string())
        }
    }

    impl FromValue for NaiveDate {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a date as text")?;
            NaiveDate::parse_from_str(s, "%Y-%m-%d")
                .map_err(|e| format!("{s:?} is not a date: {e}"))
        }
    }

    impl ToValue for NaiveDate {
        fn to_value(&self) -> Value {
            Value::Text(self.format("%Y-%m-%d").to_string())
        }
    }

    impl FromValue for NaiveTime {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a time as text")?;
            NaiveTime::parse_from_str(s, "%H:%M:%S%.f")
                .map_err(|e| format!("{s:?} is not a time: {e}"))
        }
    }

    impl ToValue for NaiveTime {
        fn to_value(&self) -> Value {
            Value::Text(self.format("%H:%M:%S%.f").to_string())
        }
    }
}

/// `jiff` types, read from the same ISO 8601 text as the `chrono` ones and written in the same form
/// (a fraction of 0, 3, 6 or 9 digits). A civil type refuses text with an offset or a `Z`. Feature
/// `jiff`.
#[cfg(feature = "jiff")]
mod jiff_values {
    use super::{FieldKind, FromValue, ToValue, Value, text_of};
    use jiff::{Timestamp, civil, tz::Offset};

    const DATE_TIME: &str = "%Y-%m-%dT%H:%M:%S%.f";

    /// `.123`, `.123456` or `.123456789` as chrono wrote them, and nothing for a whole second:
    /// SQLite compares these as text, so the width must not change with the library.
    fn fraction(nanos: i32) -> String {
        match nanos {
            0 => String::new(),
            n if n % 1_000_000 == 0 => format!(".{:03}", n / 1_000_000),
            n if n % 1_000 == 0 => format!(".{:06}", n / 1_000),
            n => format!(".{n:09}"),
        }
    }

    fn clock(t: civil::Time) -> String {
        let (h, m, s) = (t.hour(), t.minute(), t.second());
        format!("{h:02}:{m:02}:{s:02}{}", fraction(t.subsec_nanosecond()))
    }

    impl FromValue for Timestamp {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a timestamp as text")?.replacen(' ', "T", 1);
            if let Ok(t) = s.parse::<Timestamp>() {
                return Ok(t);
            }
            // No offset: the text of a `timestamp` is read as UTC, as MySQL's TIMESTAMP is.
            civil::DateTime::strptime(DATE_TIME, &s)
                .and_then(|n| Offset::UTC.to_timestamp(n))
                .map_err(|e| format!("{s:?} is not a timestamp: {e}"))
        }
    }

    impl ToValue for Timestamp {
        fn to_value(&self) -> Value {
            let n = Offset::UTC.to_datetime(*self);
            Value::Text(format!("{}T{}Z", n.date(), clock(n.time())))
        }
    }

    impl FromValue for civil::DateTime {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a timestamp as text")?.replacen(' ', "T", 1);
            civil::DateTime::strptime(DATE_TIME, &s)
                .map_err(|e| format!("{s:?} is not a timestamp: {e}"))
        }
    }

    impl ToValue for civil::DateTime {
        fn to_value(&self) -> Value {
            Value::Text(format!("{}T{}", self.date(), clock(self.time())))
        }
    }

    impl FromValue for civil::Date {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a date as text")?;
            civil::Date::strptime("%Y-%m-%d", s).map_err(|e| format!("{s:?} is not a date: {e}"))
        }
    }

    impl ToValue for civil::Date {
        fn to_value(&self) -> Value {
            Value::Text(self.to_string())
        }
    }

    impl FromValue for civil::Time {
        const KIND: FieldKind = FieldKind::Text;
        fn from_value(v: &Value) -> Result<Self, String> {
            let s = text_of(v, "a time as text")?;
            civil::Time::strptime("%H:%M:%S%.f", s).map_err(|e| format!("{s:?} is not a time: {e}"))
        }
    }

    impl ToValue for civil::Time {
        fn to_value(&self) -> Value {
            Value::Text(clock(*self))
        }
    }
}

/// `serde_json::Value`, read from the text of a `json` / `jsonb` column. Feature `json`.
#[cfg(feature = "json")]
impl FromValue for serde_json::Value {
    const KIND: FieldKind = FieldKind::Text;
    fn from_value(v: &Value) -> Result<Self, String> {
        let s = text_of(v, "json as text")?;
        serde_json::from_str(s).map_err(|e| format!("not json: {e}"))
    }
}

/// A `text[]` (or `varchar[]`, `name[]`, `char(n)[]`) column, read from the JSON array text the
/// PostgreSQL driver carries it as (`["a","b"]`). A `NULL` element is an error here: `COALESCE` it away
/// in the statement, or read the text through `serde_json` as `Vec<Option<String>>`. Feature `json`.
#[cfg(feature = "json")]
impl FromValue for Vec<String> {
    const KIND: FieldKind = FieldKind::Text;
    fn from_value(v: &Value) -> Result<Self, String> {
        let s = text_of(v, "a text array as JSON text")?;
        serde_json::from_str(s).map_err(|e| format!("not an array of strings: {e}"))
    }
}

#[cfg(feature = "json")]
impl ToValue for serde_json::Value {
    fn to_value(&self) -> Value {
        Value::Text(self.to_string())
    }
}

impl Row {
    /// Column `i` (0-based) read as a `T`. A NULL is an error unless `T` is an `Option`; a missing
    /// column, or a value `T` cannot read, is a [`RelError::Backend`] naming the column (1-based).
    /// `let id: i64 = row.get(0)?; let note: Option<String> = row.get(1)?;`
    pub fn get<T: FromValue>(&self, i: usize) -> Result<T, RelError> {
        read(self, i, "?")
    }

    /// Column `i` as `Some(T)`, or `None` when it is NULL.
    pub fn get_opt<T: FromValue>(&self, i: usize) -> Result<Option<T>, RelError> {
        self.get::<Option<T>>(i)
    }
}

/// Read field `index` (named `name`) of `T` from `row`. Used by `#[derive(FromRow)]`.
pub fn read<T: FromValue>(row: &Row, index: usize, name: &str) -> Result<T, RelError> {
    let v = row.values.get(index).ok_or_else(|| {
        RelError::Backend(format!(
            "the row has {} columns, but field `{name}` is column {}",
            row.values.len(),
            index + 1
        ))
    })?;
    T::from_value(v)
        .map_err(|why| RelError::Backend(format!("column {} (field `{name}`): {why}", index + 1)))
}

/// A statement built by `sql!(as T, ..)`: it was checked at build time to select what `T` reads.
/// Run it with `query_as`, which only accepts a matching `T`.
#[derive(Debug)]
pub struct TypedSql<T> {
    /// The statement.
    pub query: Query,
    marker: PhantomData<fn() -> T>,
}

impl<T> Clone for TypedSql<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for TypedSql<T> {}

impl<T> TypedSql<T> {
    /// Wrap a checked statement. Built by the macro.
    pub const fn new(query: Query) -> Self {
        TypedSql {
            query,
            marker: PhantomData,
        }
    }
}

/// The compile-time checks `sql!(as T, ..)` makes, as `const fn`s so that a mismatch is a build
/// error (the message names the column). Not for direct use.
#[doc(hidden)]
pub mod check {
    use super::{FieldKind, FromRow};

    /// `u8` masks of acceptable [`FieldKind`]s, by the column's class.
    pub const NUMERIC: u8 = FieldKind::Int.bit() | FieldKind::Float.bit();
    /// A text column.
    pub const TEXT: u8 = FieldKind::Text.bit();
    /// A boolean column.
    pub const BOOLEAN: u8 = FieldKind::Bool.bit();
    /// A column of another class (dates, UUIDs, JSON, bytes): bytes or text.
    pub const OTHER: u8 = FieldKind::Bytes.bit() | FieldKind::Text.bit();
    /// A column whose class is not known: anything.
    pub const ANY: u8 = 0xff;

    const fn str_eq(a: &str, b: &str) -> bool {
        let (a, b) = (a.as_bytes(), b.as_bytes());
        if a.len() != b.len() {
            return false;
        }
        let mut i = 0;
        while i < a.len() {
            if a[i] != b[i] {
                return false;
            }
            i += 1;
        }
        true
    }

    /// The struct has `n` fields.
    pub const fn fields_are<T: FromRow>(n: usize) -> bool {
        T::FIELDS.len() == n
    }

    /// Field `index` is named `name`.
    pub const fn named<T: FromRow>(index: usize, name: &str) -> bool {
        index < T::FIELDS.len() && str_eq(T::FIELDS[index].name, name)
    }

    /// Field `index` holds a kind in `mask`.
    pub const fn kind_in<T: FromRow>(index: usize, mask: u8) -> bool {
        index < T::FIELDS.len() && T::FIELDS[index].kind.bit() & mask != 0
    }

    /// If the column can be NULL (`column_nullable` is true), field `index` is an `Option`.
    pub const fn null_fits<T: FromRow>(index: usize, column_nullable: bool) -> bool {
        index < T::FIELDS.len() && (!column_nullable || T::FIELDS[index].nullable)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug)]
    struct User {
        id: i64,
        email: String,
        note: Option<String>,
    }

    impl FromRow for User {
        const FIELDS: &'static [Field] = &[
            Field {
                name: "id",
                kind: <i64 as FromValue>::KIND,
                nullable: <i64 as FromValue>::NULLABLE,
            },
            Field {
                name: "email",
                kind: <String as FromValue>::KIND,
                nullable: <String as FromValue>::NULLABLE,
            },
            Field {
                name: "note",
                kind: <Option<String> as FromValue>::KIND,
                nullable: <Option<String> as FromValue>::NULLABLE,
            },
        ];
        fn from_row(row: &Row) -> Result<Self, RelError> {
            Ok(User {
                id: read(row, 0, "id")?,
                email: read(row, 1, "email")?,
                note: read(row, 2, "note")?,
            })
        }
    }

    #[test]
    fn a_row_is_read_by_position_with_each_documented_loss() {
        let row = Row::new(vec![Value::Int(7), Value::Text("a@x".into()), Value::Null]);
        let u = User::from_row(&row).unwrap();
        assert_eq!((u.id, u.email.as_str(), u.note), (7, "a@x", None));
        // MySQL returns some text as bytes; a boolean is 0 or 1 there.
        assert_eq!(
            String::from_value(&Value::Bytes(b"hi".to_vec())).unwrap(),
            "hi"
        );
        assert!(bool::from_value(&Value::Int(1)).unwrap());
        assert!(!bool::from_value(&Value::Int(0)).unwrap());
        assert_eq!(Option::<i64>::from_value(&Value::Null).unwrap(), None);
        assert_eq!(Option::<i64>::from_value(&Value::Int(3)).unwrap(), Some(3));
    }

    #[test]
    fn what_cannot_be_read_says_which_column_and_why() {
        let bad = Row::new(vec![
            Value::Text("x".into()),
            Value::Text("a".into()),
            Value::Null,
        ]);
        let e = User::from_row(&bad).unwrap_err().to_string();
        assert!(
            e.contains("column 1 (field `id`): expected an integer"),
            "{e}"
        );
        let short = Row::new(vec![Value::Int(1)]);
        let e = User::from_row(&short).unwrap_err().to_string();
        assert!(
            e.contains("the row has 1 columns, but field `email` is column 2"),
            "{e}"
        );
        assert!(i32::from_value(&Value::Int(i64::MAX)).is_err());
        assert!(bool::from_value(&Value::Int(2)).is_err());
        // NULL in a field that is not an Option is an error, not a default.
        assert!(i64::from_value(&Value::Null).is_err());
    }

    #[test]
    fn the_const_checks_compare_name_kind_and_nullability() {
        use check::*;
        assert!(fields_are::<User>(3) && !fields_are::<User>(2));
        assert!(named::<User>(1, "email") && !named::<User>(1, "mail") && !named::<User>(9, "x"));
        assert!(kind_in::<User>(0, NUMERIC) && !kind_in::<User>(0, TEXT));
        assert!(kind_in::<User>(1, TEXT) && kind_in::<User>(1, OTHER) && kind_in::<User>(1, ANY));
        // A nullable column needs an Option field; a NOT NULL column accepts either.
        assert!(!null_fits::<User>(1, true) && null_fits::<User>(2, true));
        assert!(null_fits::<User>(1, false) && null_fits::<User>(2, false));
        // Evaluated at compile time too: a wrong answer here fails the build.
        const _: () = assert!(named::<User>(0, "id") && fields_are::<User>(3));
    }

    #[test]
    fn parameters_convert_and_an_option_none_is_null() {
        assert_eq!(7i64.to_value(), Value::Int(7));
        assert_eq!(7i32.to_value(), Value::Int(7));
        assert_eq!("a".to_value(), Value::Text("a".into()));
        assert_eq!("a".to_string().to_value(), Value::Text("a".into()));
        assert_eq!(vec![1u8, 2].to_value(), Value::Bytes(vec![1, 2]));
        // a Vec<u8> is bytes, not an array of integers; any other element type is an array
        assert_eq!(
            vec![1_i64, 2].to_value(),
            Value::Array(vec![Value::Int(1), Value::Int(2)])
        );
        assert_eq!(
            ["a", "b"][..].to_value(),
            Value::Array(vec![Value::Text("a".into()), Value::Text("b".into())])
        );
        assert_eq!(Vec::<bool>::new().to_value(), Value::Array(vec![]));
        assert_eq!(Some(true).to_value(), Value::Bool(true));
        assert_eq!(Option::<i64>::None.to_value(), Value::Null);
    }

    #[cfg(feature = "uuid")]
    #[test]
    fn a_uuid_is_read_from_and_sent_as_canonical_text() {
        let text = "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11";
        let id = uuid::Uuid::from_value(&Value::Text(text.into())).unwrap();
        assert_eq!(id.to_value(), Value::Text(text.into()));
        assert_eq!(
            Option::<uuid::Uuid>::from_value(&Value::Null).unwrap(),
            None
        );
        // Not text, or not a uuid: an error that says why, never a nil uuid.
        assert!(uuid::Uuid::from_value(&Value::Int(1)).is_err());
        assert!(uuid::Uuid::from_value(&Value::Text("nope".into())).is_err());
    }

    #[cfg(feature = "chrono")]
    #[test]
    fn timestamps_dates_and_times_round_trip_through_their_text() {
        use chrono::{DateTime, NaiveDate, NaiveDateTime, NaiveTime, Utc};
        // `timestamptz`: UTC with a Z, with or without fractional seconds.
        for text in ["2026-10-17T12:34:56Z", "2026-10-17T12:34:56.789Z"] {
            let t = DateTime::<Utc>::from_value(&Value::Text(text.into())).unwrap();
            assert_eq!(t.to_value(), Value::Text(text.into()));
        }
        // An offset is converted; no offset is UTC; a space for the T is what SQLite stores.
        let a =
            DateTime::<Utc>::from_value(&Value::Text("2026-10-17T14:34:56+02:00".into())).unwrap();
        let b = DateTime::<Utc>::from_value(&Value::Text("2026-10-17 12:34:56".into())).unwrap();
        assert_eq!(a, b);
        let n = NaiveDateTime::from_value(&Value::Text("2026-10-17T12:34:56.500".into())).unwrap();
        assert_eq!(n.to_value(), Value::Text("2026-10-17T12:34:56.500".into()));
        let d = NaiveDate::from_value(&Value::Text("2026-10-17".into())).unwrap();
        assert_eq!(d.to_value(), Value::Text("2026-10-17".into()));
        let t = NaiveTime::from_value(&Value::Text("12:34:56.789".into())).unwrap();
        assert_eq!(t.to_value(), Value::Text("12:34:56.789".into()));
        assert!(DateTime::<Utc>::from_value(&Value::Text("yesterday".into())).is_err());
        assert!(NaiveDate::from_value(&Value::Int(1)).is_err());
        assert!(NaiveDate::from_value(&Value::Text("2026-02-30".into())).is_err());
    }

    #[cfg(feature = "jiff")]
    #[test]
    fn jiff_types_read_and_write_the_text_the_chrono_ones_do() {
        use jiff::{Timestamp, civil};
        let text = |s: &str| Value::Text(s.into());
        for s in [
            "2026-10-17T12:34:56Z",
            "2026-10-17T12:34:56.500Z",
            "2026-10-17T12:34:56.000789Z",
            "1969-12-31T23:59:59.000000001Z",
        ] {
            assert_eq!(Timestamp::from_value(&text(s)).unwrap().to_value(), text(s));
        }
        let a = Timestamp::from_value(&text("2026-10-17T14:34:56+02:00")).unwrap();
        let b = Timestamp::from_value(&text("2026-10-17 12:34:56")).unwrap();
        assert_eq!(a, b);
        let n = civil::DateTime::from_value(&text("2026-10-17 12:34:56.500")).unwrap();
        assert_eq!(n.to_value(), text("2026-10-17T12:34:56.500"));
        let d = civil::Date::from_value(&text("2026-10-17")).unwrap();
        assert_eq!(d.to_value(), text("2026-10-17"));
        let t = civil::Time::from_value(&text("12:34:56.500")).unwrap();
        assert_eq!(t.to_value(), text("12:34:56.500"));
        // Known bad: an offset must not be dropped, nor trailing text ignored.
        for s in ["2026-10-17T12:34:56Z", "2026-10-17T12:34:56+02:00"] {
            assert!(civil::DateTime::from_value(&text(s)).is_err(), "{s}");
        }
        assert!(civil::Date::from_value(&text("2026-10-17T12:00:00")).is_err());
        assert!(civil::Date::from_value(&text("2026-02-30")).is_err());
        assert!(civil::Time::from_value(&text("12:34:56+02:00")).is_err());
        assert!(Timestamp::from_value(&text("yesterday")).is_err());
        assert!(civil::Date::from_value(&Value::Int(1)).is_err());
    }

    #[cfg(feature = "json")]
    #[test]
    fn json_is_read_from_and_sent_as_text() {
        let v = serde_json::Value::from_value(&Value::Text(r#"{"a":[1,2]}"#.into())).unwrap();
        assert_eq!(v["a"][1], 2);
        assert_eq!(v.to_value(), Value::Text(r#"{"a":[1,2]}"#.into()));
        assert!(serde_json::Value::from_value(&Value::Text("{".into())).is_err());
    }
}
