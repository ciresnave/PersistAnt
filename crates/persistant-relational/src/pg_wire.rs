// SPDX-License-Identifier: MIT OR Apache-2.0
//! PostgreSQL's binary wire forms, shared by the PostgreSQL drivers so that both carry a column as
//! the **same** [`Value`](crate::Value): types with no variant become canonical text (a `uuid` as
//! lowercase hyphenated text, a `numeric` as its exact decimal digits, dates and times as ISO 8601).
//! Support code for driver crates, not an API a program needs.

use crate::{ArrayElem, RelError, Value};
use jiff::SignedDuration;
use jiff::civil::{Date, DateTime, Time};
use std::fmt::Write;

/// A text array as JSON array text: `["a","b"]`, a `NULL` element as `null`. The canonical text of a
/// `text[]` column (`docs/DECODER-AUDIT.md`): JSON is unambiguous where PostgreSQL's own `{a,"b c"}` needs
/// its quoting rules reimplemented, and it is the text form `json` columns already use.
pub fn json_string_array(items: &[Option<String>]) -> String {
    let mut s = String::from("[");
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            s.push(',');
        }
        match item {
            None => s.push_str("null"),
            Some(text) => {
                s.push('"');
                for c in text.chars() {
                    match c {
                        '"' => s.push_str("\\\""),
                        '\\' => s.push_str("\\\\"),
                        '\n' => s.push_str("\\n"),
                        '\r' => s.push_str("\\r"),
                        '\t' => s.push_str("\\t"),
                        c if (c as u32) < 0x20 => {
                            let _ = write!(s, "\\u{:04x}", c as u32);
                        }
                        c => s.push(c),
                    }
                }
                s.push('"');
            }
        }
    }
    s.push(']');
    s
}

/// A 4-byte float as the shortest decimal that reads back as it: `0.1f32` is `0.1`, not the
/// `0.10000000149011612` that widening to `f64` gives. This is what the server itself prints.
pub fn f32_shortest(f: f32) -> f64 {
    f.to_string().parse().unwrap_or_else(|_| f64::from(f))
}

/// `a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11` from 16 bytes.
pub fn uuid_text(b: &[u8]) -> Result<String, String> {
    let b: &[u8; 16] = b
        .try_into()
        .map_err(|_| format!("a uuid is 16 bytes, got {}", b.len()))?;
    let mut s = String::with_capacity(36);
    for (i, byte) in b.iter().enumerate() {
        if matches!(i, 4 | 6 | 8 | 10) {
            s.push('-');
        }
        let _ = write!(s, "{byte:02x}");
    }
    Ok(s)
}

/// PostgreSQL's binary `numeric` as its exact decimal text, with the column's scale kept
/// (`12345.67`, `-0.50`, `0.00`); `NaN` and the infinities as PostgreSQL prints them.
pub fn numeric_text(b: &[u8]) -> Result<String, String> {
    let bad = || format!("malformed numeric ({} bytes)", b.len());
    if b.len() < 8 {
        return Err(bad());
    }
    let i16at = |i: usize| i16::from_be_bytes([b[i], b[i + 1]]);
    let ndigits = usize::try_from(i16at(0)).map_err(|_| bad())?;
    let weight = i32::from(i16at(2));
    let sign = u16::from_be_bytes([b[4], b[5]]);
    let dscale = usize::try_from(i16at(6)).map_err(|_| bad())?;
    match sign {
        0xC000 => return Ok("NaN".to_string()),
        0xD000 => return Ok("Infinity".to_string()),
        0xF000 => return Ok("-Infinity".to_string()),
        0x0000 | 0x4000 => {}
        _ => return Err(bad()),
    }
    if b.len() != 8 + 2 * ndigits {
        return Err(bad());
    }
    let digit = |i: i32| -> u16 {
        // Base-10000 digit `i` counted from the first stored digit; outside the stored run it is 0.
        usize::try_from(i)
            .ok()
            .filter(|&i| i < ndigits)
            .map_or(0, |i| u16::from_be_bytes([b[8 + 2 * i], b[9 + 2 * i]]))
    };
    let mut s = String::new();
    if sign == 0x4000 {
        s.push('-');
    }
    // Integer part: base-10000 digits from `weight` down to 0.
    if weight < 0 {
        s.push('0');
    } else {
        for w in 0..=weight {
            let d = digit(w);
            if w == 0 {
                let _ = write!(s, "{d}");
            } else {
                let _ = write!(s, "{d:04}");
            }
        }
    }
    if dscale > 0 {
        s.push('.');
        let mut frac = String::new();
        let mut w = weight + 1;
        while frac.len() < dscale {
            let _ = write!(frac, "{:04}", digit(w));
            w += 1;
        }
        frac.truncate(dscale);
        s.push_str(&frac);
    }
    Ok(s)
}

/// `inet` or `cidr` from PostgreSQL's binary form. An `inet` host address prints without a prefix,
/// as PostgreSQL does; a `cidr`, or an `inet` with a shorter prefix, prints `address/bits`.
pub fn inet_text(b: &[u8]) -> Result<String, String> {
    use std::net::{Ipv4Addr, Ipv6Addr};
    let bad = || format!("malformed inet ({} bytes)", b.len());
    if b.len() < 4 {
        return Err(bad());
    }
    let (family, bits, is_cidr, n) = (b[0], b[1], b[2] != 0, usize::from(b[3]));
    let addr = b.get(4..4 + n).ok_or_else(bad)?;
    let (text, full) = match (family, n) {
        (2, 4) => (
            Ipv4Addr::new(addr[0], addr[1], addr[2], addr[3]).to_string(),
            32,
        ),
        (3, 16) => {
            let a: [u8; 16] = addr.try_into().map_err(|_| bad())?;
            (Ipv6Addr::from(a).to_string(), 128)
        }
        _ => return Err(bad()),
    };
    Ok(if is_cidr || bits != full {
        format!("{text}/{bits}")
    } else {
        text
    })
}

/// Append `.ffffff` with trailing zeros trimmed, nothing when `micros` is zero.
pub fn fraction(s: &mut String, micros: u32) {
    if micros != 0 {
        let f = format!("{micros:06}");
        s.push('.');
        s.push_str(f.trim_end_matches('0'));
    }
}

/// `2026-10-17`
pub fn date_text(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

/// `12:34:56` or `12:34:56.789` (the fraction only when there is one, trailing zeros trimmed).
pub fn time_text(t: Time) -> String {
    let mut s = format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second());
    fraction(&mut s, t.subsec_nanosecond().unsigned_abs() / 1_000);
    s
}

/// `2026-10-17T12:34:56.789`, no zone.
pub fn naive_text(t: DateTime) -> String {
    format!("{}T{}", date_text(t.date()), time_text(t.time()))
}

/// `2026-10-17T10:34:56.789Z`: the caller passes the time in UTC.
pub fn utc_text(t: DateTime) -> String {
    format!("{}Z", naive_text(t))
}

/// PostgreSQL counts dates and timestamps from this day.
const PG_EPOCH: Date = Date::constant(2000, 1, 1);

fn out_of_range(ty: &str, n: i64) -> String {
    format!(
        "{ty} out of range ({n}): only years -9999 to 9999 are carried, and not infinity; use the driver's own pool"
    )
}

/// PostgreSQL's binary `date`: days from 2000-01-01, 4 bytes.
pub fn pg_date(b: &[u8]) -> Result<Date, String> {
    let days = i32::from_be_bytes(b.try_into().map_err(|_| "a date is 4 bytes".to_string())?);
    PG_EPOCH
        .checked_add(SignedDuration::from_secs(i64::from(days) * 86_400))
        .map_err(|_| out_of_range("DATE", i64::from(days)))
}

fn pg_i64(b: &[u8]) -> Result<i64, String> {
    Ok(i64::from_be_bytes(
        b.try_into().map_err(|_| "expected 8 bytes".to_string())?,
    ))
}

/// PostgreSQL's binary `time`: microseconds from midnight. `24:00:00` is refused.
pub fn pg_time(b: &[u8]) -> Result<Time, String> {
    let us = pg_i64(b)?;
    if !(0..86_400_000_000).contains(&us) {
        return Err(out_of_range("TIME", us));
    }
    PG_EPOCH
        .at(0, 0, 0, 0)
        .checked_add(SignedDuration::from_micros(us))
        .map(|t| t.time())
        .map_err(|_| out_of_range("TIME", us))
}

/// PostgreSQL's binary `timestamp` and `timestamptz` (UTC): microseconds from 2000-01-01.
pub fn pg_timestamp(b: &[u8]) -> Result<DateTime, String> {
    let us = pg_i64(b)?;
    PG_EPOCH
        .at(0, 0, 0, 0)
        .checked_add(SignedDuration::from_micros(us))
        .map_err(|_| out_of_range("TIMESTAMP", us))
}

/// (array type oid, element type oid) from `pg_type`.
fn oids(e: ArrayElem) -> (u32, u32) {
    match e {
        ArrayElem::Bool => (1000, 16),
        ArrayElem::Int8 => (1016, 20),
        ArrayElem::Float8 => (1022, 701),
        ArrayElem::Text => (1009, 25),
        ArrayElem::Bytea => (1001, 17),
        ArrayElem::Uuid => (2951, 2950),
    }
}

fn kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "Null",
        Value::Bool(_) => "Bool",
        Value::Int(_) => "Int",
        Value::Float(_) => "Float",
        Value::Text(_) => "Text",
        Value::Bytes(_) => "Bytes",
        Value::Array(_) => "Array",
    }
}

/// What the elements show: the first non-NULL one decides, the rest must agree.
fn infer(items: &[Value]) -> Result<ArrayElem, RelError> {
    let mut found: Option<(ArrayElem, &'static str)> = None;
    for v in items {
        let e = match v {
            Value::Null => continue,
            Value::Bool(_) => ArrayElem::Bool,
            Value::Int(_) => ArrayElem::Int8,
            Value::Float(_) => ArrayElem::Float8,
            Value::Text(_) => ArrayElem::Text,
            Value::Bytes(_) => ArrayElem::Bytea,
            other => {
                return Err(RelError::Unsupported(format!(
                    "an array parameter cannot hold {} elements",
                    kind(other)
                )));
            }
        };
        match found {
            None => found = Some((e, kind(v))),
            Some((first, name)) if first != e => {
                return Err(RelError::Unsupported(format!(
                    "an array parameter mixes {name} and {} elements",
                    kind(v)
                )));
            }
            Some(_) => {}
        }
    }
    found.map(|(e, _)| e).ok_or_else(|| {
        RelError::Unsupported(
            "the element type of an empty (or all-NULL) array parameter is not known: describe it \
             (`sqlx_query!` does, from sqlx's parameter type)"
                .into(),
        )
    })
}

fn uuid_bytes(s: &str) -> Option<[u8; 16]> {
    let hex: Vec<u8> = s.bytes().filter(|b| *b != b'-').collect();
    // 32 hex digits, hyphens only where a uuid has them (or nowhere)
    let canonical = s.len() == 36
        && [8, 13, 18, 23].iter().all(|i| s.as_bytes()[*i] == b'-')
        && s.bytes().filter(|b| *b == b'-').count() == 4;
    if hex.len() != 32 || !(canonical || s.len() == 32) {
        return None;
    }
    let mut out = [0u8; 16];
    for (i, pair) in hex.chunks(2).enumerate() {
        let h = std::str::from_utf8(pair).ok()?;
        out[i] = u8::from_str_radix(h, 16).ok()?;
    }
    Some(out)
}

/// One element's bytes, or the reason it does not fit `elem`.
fn element(elem: ArrayElem, n: usize, v: &Value) -> Result<Vec<u8>, RelError> {
    let misfit = |want: &str| {
        RelError::Unsupported(format!(
            "array element {n} is {}, but the array is {want}",
            kind(v)
        ))
    };
    Ok(match (elem, v) {
        (ArrayElem::Bool, Value::Bool(b)) => vec![u8::from(*b)],
        (ArrayElem::Int8, Value::Int(i)) => i.to_be_bytes().to_vec(),
        (ArrayElem::Float8, Value::Float(f)) => f.to_bits().to_be_bytes().to_vec(),
        (ArrayElem::Text, Value::Text(s)) => s.as_bytes().to_vec(),
        (ArrayElem::Bytea, Value::Bytes(b)) => b.clone(),
        (ArrayElem::Uuid, Value::Text(s)) => uuid_bytes(s)
            .ok_or_else(|| {
                RelError::Unsupported(format!("array element {n} is not a uuid: {s:?}"))
            })?
            .to_vec(),
        (ArrayElem::Bool, _) => return Err(misfit("boolean[]")),
        (ArrayElem::Int8, _) => return Err(misfit("bigint[]")),
        (ArrayElem::Float8, _) => return Err(misfit("double precision[]")),
        (ArrayElem::Text, _) => return Err(misfit("text[]")),
        (ArrayElem::Bytea, _) => return Err(misfit("bytea[]")),
        (ArrayElem::Uuid, _) => return Err(misfit("uuid[]")),
    })
}

/// A validated array, ready to bind.
#[derive(Debug)]
pub struct PgArray {
    elem: ArrayElem,
    items: Vec<Option<Vec<u8>>>,
}

impl PgArray {
    /// Build from the elements and the statement's hint (or, with none, from what the elements show).
    pub fn new(items: &[Value], hint: Option<ArrayElem>) -> Result<Self, RelError> {
        let elem = match hint {
            Some(h) => h,
            None => infer(items)?,
        };
        let mut out = Vec::with_capacity(items.len());
        for (n, v) in items.iter().enumerate() {
            out.push(match v {
                Value::Null => None,
                other => Some(element(elem, n, other)?),
            });
        }
        Ok(PgArray { elem, items: out })
    }

    /// The element type.
    #[must_use]
    pub fn elem(&self) -> ArrayElem {
        self.elem
    }

    /// The OID of the array type, to declare the parameter as.
    #[must_use]
    pub fn array_oid(&self) -> u32 {
        oids(self.elem).0
    }

    /// Append the array in PostgreSQL's binary form.
    ///
    /// # Errors
    ///
    /// If there are more elements, or an element has more bytes, than the format can count.
    pub fn encode(&self, buf: &mut Vec<u8>) -> Result<(), std::num::TryFromIntError> {
        // header: number of dimensions, has-null flag, element type
        let has_null = self.items.iter().any(Option::is_none);
        buf.extend_from_slice(&i32::from(!self.items.is_empty()).to_be_bytes());
        buf.extend_from_slice(&i32::from(has_null).to_be_bytes());
        buf.extend_from_slice(&oids(self.elem).1.to_be_bytes());
        if self.items.is_empty() {
            return Ok(());
        }
        let len = i32::try_from(self.items.len())?;
        buf.extend_from_slice(&len.to_be_bytes());
        buf.extend_from_slice(&1i32.to_be_bytes()); // lower bound
        for item in &self.items {
            match item {
                None => buf.extend_from_slice(&(-1i32).to_be_bytes()),
                Some(bytes) => {
                    buf.extend_from_slice(&i32::try_from(bytes.len())?.to_be_bytes());
                    buf.extend_from_slice(bytes);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numeric(ndigits: i16, weight: i16, sign: u16, dscale: i16, digits: &[u16]) -> Vec<u8> {
        let mut b = Vec::new();
        for v in [ndigits, weight] {
            b.extend(v.to_be_bytes());
        }
        b.extend(sign.to_be_bytes());
        b.extend(dscale.to_be_bytes());
        for d in digits {
            b.extend(d.to_be_bytes());
        }
        b
    }

    #[test]
    fn numerics() {
        // 12345.67 = 1 | 2345 . 6700, weight 1, dscale 2
        assert_eq!(
            numeric_text(&numeric(3, 1, 0, 2, &[1, 2345, 6700])).unwrap(),
            "12345.67"
        );
        assert_eq!(
            numeric_text(&numeric(2, 0, 0x4000, 2, &[0, 5000])).unwrap(),
            "-0.50"
        );
        assert_eq!(numeric_text(&numeric(0, 0, 0, 2, &[])).unwrap(), "0.00");
        assert_eq!(numeric_text(&numeric(0, 0, 0, 0, &[])).unwrap(), "0");
        // 10000 = one digit 1 at weight 1
        assert_eq!(numeric_text(&numeric(1, 1, 0, 0, &[1])).unwrap(), "10000");
        // 0.000001234 = groups 0000|0123|4000: stored as [123, 4000], weight -2, dscale 9
        assert_eq!(
            numeric_text(&numeric(2, -2, 0, 9, &[123, 4000])).unwrap(),
            "0.000001234"
        );
        assert_eq!(numeric_text(&numeric(0, 0, 0xC000, 0, &[])).unwrap(), "NaN");
        assert!(numeric_text(&[0; 4]).is_err());
        assert!(numeric_text(&numeric(2, 0, 0, 0, &[1])).is_err());
    }

    #[test]
    fn string_arrays_are_json() {
        let a = |v: &[Option<&str>]| {
            json_string_array(&v.iter().map(|o| o.map(str::to_string)).collect::<Vec<_>>())
        };
        assert_eq!(a(&[]), "[]");
        assert_eq!(a(&[Some("a"), Some("b c")]), r#"["a","b c"]"#);
        assert_eq!(a(&[Some("x"), None]), r#"["x",null]"#);
        assert_eq!(a(&[Some("q\"b\\")]), r#"["q\"b\\"]"#);
        assert_eq!(a(&[Some("l1\nl2\t\u{1}")]), r#"["l1\nl2\t\u0001"]"#);
        assert_eq!(a(&[Some("h\u{e9}llo")]), "[\"h\u{e9}llo\"]");
    }

    #[test]
    fn uuids_and_floats() {
        let b = [
            0xa0, 0xee, 0xbc, 0x99, 0x9c, 0x0b, 0x4e, 0xf8, 0xbb, 0x6d, 0x6b, 0xb9, 0xbd, 0x38,
            0x0a, 0x11,
        ];
        assert_eq!(
            uuid_text(&b).unwrap(),
            "a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11"
        );
        assert!(uuid_text(&b[..15]).is_err());
        assert_eq!(f32_shortest(0.1), 0.1);
        assert_eq!(f32_shortest(f32::MAX), 3.4028235e38);
        assert!(f32_shortest(f32::NAN).is_nan());
    }

    #[test]
    fn inets() {
        assert_eq!(inet_text(&[2, 32, 0, 4, 10, 0, 0, 1]).unwrap(), "10.0.0.1");
        assert_eq!(
            inet_text(&[2, 24, 0, 4, 10, 0, 0, 1]).unwrap(),
            "10.0.0.1/24"
        );
        assert_eq!(
            inet_text(&[2, 24, 1, 4, 10, 0, 0, 0]).unwrap(),
            "10.0.0.0/24"
        );
        let mut v6 = vec![3, 128, 0, 16];
        v6.extend([0u8; 15]);
        v6.push(1);
        assert_eq!(inet_text(&v6).unwrap(), "::1");
        assert!(inet_text(&[2, 32, 0, 4, 10]).is_err());
    }

    #[test]
    fn dates_and_times() {
        let d = jiff::civil::date(2026, 10, 17);
        assert_eq!(date_text(d), "2026-10-17");
        let t = jiff::civil::time(12, 34, 56, 789_000_000);
        assert_eq!(time_text(t), "12:34:56.789");
        assert_eq!(time_text(jiff::civil::time(12, 34, 56, 0)), "12:34:56");
        let at = DateTime::from_parts(d, t);
        assert_eq!(naive_text(at), "2026-10-17T12:34:56.789");
        assert_eq!(utc_text(at), "2026-10-17T12:34:56.789Z");
    }

    #[test]
    fn postgres_wire_values() {
        assert_eq!(
            date_text(pg_date(&0i32.to_be_bytes()).unwrap()),
            "2000-01-01"
        );
        assert_eq!(
            date_text(pg_date(&(-1i32).to_be_bytes()).unwrap()),
            "1999-12-31"
        );
        for bad in [i32::MAX, i32::MIN, 3_000_000] {
            assert!(pg_date(&bad.to_be_bytes()).is_err(), "{bad}");
        }
        assert!(pg_date(&[0; 3]).is_err());
        let us = |n: i64| n.to_be_bytes();
        assert_eq!(
            naive_text(pg_timestamp(&us(-1)).unwrap()),
            "1999-12-31T23:59:59.999999"
        );
        for bad in [i64::MAX, i64::MIN] {
            assert!(pg_timestamp(&us(bad)).is_err(), "{bad}");
        }
        assert_eq!(
            time_text(pg_time(&us(86_399_999_999)).unwrap()),
            "23:59:59.999999"
        );
        assert!(pg_time(&us(86_400_000_000)).is_err());
        assert!(pg_time(&us(-1)).is_err());
    }

    fn v(items: &[Value], hint: Option<ArrayElem>) -> Result<ArrayElem, RelError> {
        PgArray::new(items, hint).map(|a| a.elem())
    }

    #[test]
    fn the_elements_decide_and_a_mix_is_an_error() {
        assert_eq!(
            v(&[Value::Int(1), Value::Null, Value::Int(3)], None).unwrap(),
            ArrayElem::Int8
        );
        assert_eq!(
            v(&[Value::Text("a".into())], None).unwrap(),
            ArrayElem::Text
        );
        assert!(matches!(
            v(&[Value::Int(1), Value::Text("a".into())], None),
            Err(RelError::Unsupported(_))
        ));
        assert!(matches!(
            v(&[Value::Int(1), Value::Float(1.0)], None),
            Err(RelError::Unsupported(_))
        ));
        assert!(matches!(
            v(&[Value::Array(vec![])], None),
            Err(RelError::Unsupported(_))
        ));
    }

    #[test]
    fn an_empty_array_needs_a_described_type() {
        assert!(matches!(v(&[], None), Err(RelError::Unsupported(_))));
        assert!(matches!(
            v(&[Value::Null], None),
            Err(RelError::Unsupported(_))
        ));
        assert_eq!(v(&[], Some(ArrayElem::Uuid)).unwrap(), ArrayElem::Uuid);
    }

    #[test]
    fn a_hint_never_casts() {
        // text elements do not become integers; ints do not become text
        assert!(v(&[Value::Text("1".into())], Some(ArrayElem::Int8)).is_err());
        assert!(v(&[Value::Int(1)], Some(ArrayElem::Text)).is_err());
        assert!(v(&[Value::Int(1)], Some(ArrayElem::Float8)).is_err());
        // a uuid hint wants real uuid text
        assert!(v(&[Value::Text("not-a-uuid".into())], Some(ArrayElem::Uuid)).is_err());
        let id = "11111111-2222-3333-4444-555555555555";
        assert!(v(&[Value::Text(id.into())], Some(ArrayElem::Uuid)).is_ok());
        assert!(v(&[Value::Text(id.replace('-', ""))], Some(ArrayElem::Uuid)).is_ok());
        assert!(
            v(
                &[Value::Text("1111-1111222233334444555555555555".into())],
                Some(ArrayElem::Uuid)
            )
            .is_err()
        );
    }

    #[test]
    fn the_binary_layout() {
        let mut buf = Vec::new();
        PgArray::new(&[Value::Int(7), Value::Null], None)
            .unwrap()
            .encode(&mut buf)
            .unwrap();
        let mut want = Vec::new();
        want.extend_from_slice(&1i32.to_be_bytes()); // one dimension
        want.extend_from_slice(&1i32.to_be_bytes()); // has a NULL
        want.extend_from_slice(&20u32.to_be_bytes()); // int8
        want.extend_from_slice(&2i32.to_be_bytes()); // length
        want.extend_from_slice(&1i32.to_be_bytes()); // lower bound
        want.extend_from_slice(&8i32.to_be_bytes());
        want.extend_from_slice(&7i64.to_be_bytes());
        want.extend_from_slice(&(-1i32).to_be_bytes());
        assert_eq!(&buf[..], &want[..]);
    }
}
