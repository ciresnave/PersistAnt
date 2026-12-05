// SPDX-License-Identifier: MIT OR Apache-2.0
//! Column types the portable [`Value`](persistant_relational::Value) has no variant for, carried as
//! **canonical text** instead of refusing them: a `uuid` as lowercase hyphenated text, a `numeric` or
//! `DECIMAL` as its exact decimal digits (never a float), dates and times as ISO 8601, JSON as its
//! text. Text is the one form that loses nothing and compares the way a consumer already holds these
//! values. The types with no canonical text here still fail loud, naming the type
//! (`docs/DECODER-AUDIT.md` has the whole table).
//!
//! These are the pure formatters; each driver decides which column types reach them.

use jiff::SignedDuration;
use jiff::civil::{Date, DateTime, Time};
use std::fmt::Write;

/// A text array as JSON array text: `["a","b"]`, a `NULL` element as `null`. The canonical text of a
/// `text[]` column (`docs/DECODER-AUDIT.md`): JSON is unambiguous where PostgreSQL's own `{a,"b c"}` needs
/// its quoting rules reimplemented, and it is the text form `json` columns already use.
pub(crate) fn json_string_array(items: &[Option<String>]) -> String {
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
pub(crate) fn f32_shortest(f: f32) -> f64 {
    f.to_string().parse().unwrap_or_else(|_| f64::from(f))
}

/// `a0eebc99-9c0b-4ef8-bb6d-6bb9bd380a11` from 16 bytes.
pub(crate) fn uuid_text(b: &[u8]) -> Result<String, String> {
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
pub(crate) fn numeric_text(b: &[u8]) -> Result<String, String> {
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
pub(crate) fn inet_text(b: &[u8]) -> Result<String, String> {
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

fn fraction(s: &mut String, micros: u32) {
    if micros != 0 {
        let f = format!("{micros:06}");
        s.push('.');
        s.push_str(f.trim_end_matches('0'));
    }
}

/// `2026-10-17`
pub(crate) fn date_text(d: Date) -> String {
    format!("{:04}-{:02}-{:02}", d.year(), d.month(), d.day())
}

/// `12:34:56` or `12:34:56.789` (the fraction only when there is one, trailing zeros trimmed).
pub(crate) fn time_text(t: Time) -> String {
    let mut s = format!("{:02}:{:02}:{:02}", t.hour(), t.minute(), t.second());
    fraction(&mut s, t.subsec_nanosecond().unsigned_abs() / 1_000);
    s
}

/// `2026-10-17T12:34:56.789`, no zone.
pub(crate) fn naive_text(t: DateTime) -> String {
    format!("{}T{}", date_text(t.date()), time_text(t.time()))
}

/// `2026-10-17T10:34:56.789Z`: the caller passes the time in UTC.
pub(crate) fn utc_text(t: DateTime) -> String {
    format!("{}Z", naive_text(t))
}

/// PostgreSQL counts dates and timestamps from this day.
const PG_EPOCH: Date = Date::constant(2000, 1, 1);

fn out_of_range(ty: &str, n: i64) -> String {
    format!(
        "{ty} out of range ({n}): only years -9999 to 9999 are carried, and not infinity; use PgBackend::pool"
    )
}

/// PostgreSQL's binary `date`: days from 2000-01-01, 4 bytes.
pub(crate) fn pg_date(b: &[u8]) -> Result<Date, String> {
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
pub(crate) fn pg_time(b: &[u8]) -> Result<Time, String> {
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
pub(crate) fn pg_timestamp(b: &[u8]) -> Result<DateTime, String> {
    let us = pg_i64(b)?;
    PG_EPOCH
        .at(0, 0, 0, 0)
        .checked_add(SignedDuration::from_micros(us))
        .map_err(|_| out_of_range("TIMESTAMP", us))
}

/// MySQL's binary `DATE`, `DATETIME` and `TIMESTAMP`: a length byte (4, 7 or 11), then year (2 bytes,
/// little endian), month, day, and optionally hour, minute, second and microseconds (4 bytes). A
/// date with a zero month or day is refused.
#[cfg(any(feature = "mysql", test))]
pub(crate) fn mysql_datetime(b: &[u8]) -> Result<DateTime, String> {
    let bad = || format!("malformed date or time ({} bytes)", b.len());
    let (&len, v) = b.split_first().ok_or_else(bad)?;
    if usize::from(len) != v.len() || !matches!(len, 4 | 7 | 11) {
        return Err(bad());
    }
    let year = u16::from_le_bytes([v[0], v[1]]);
    let (month, day) = (v[2], v[3]);
    let (hour, minute, second) = if v.len() >= 7 {
        (v[4], v[5], v[6])
    } else {
        (0, 0, 0)
    };
    let micros = if v.len() == 11 {
        u32::from_le_bytes([v[7], v[8], v[9], v[10]])
    } else {
        0
    };
    let invalid = || format!("server returned invalid date: {year}/{month}/{day}");
    let nanos = micros
        .checked_mul(1_000)
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(invalid)?;
    DateTime::new(
        i16::try_from(year).map_err(|_| invalid())?,
        i8::try_from(month).map_err(|_| invalid())?,
        i8::try_from(day).map_err(|_| invalid())?,
        i8::try_from(hour).map_err(|_| invalid())?,
        i8::try_from(minute).map_err(|_| invalid())?,
        i8::try_from(second).map_err(|_| invalid())?,
        nanos,
    )
    .map_err(|_| invalid())
}

#[cfg(feature = "mysql")]
/// MySQL `TIME`, which runs -838:59:59 to 838:59:59: `-838:59:59`, `01:02:03.456`.
pub(crate) fn mysql_time_text(t: &sqlx::mysql::types::MySqlTime) -> String {
    let mut s = format!(
        "{}{:02}:{:02}:{:02}",
        // `MySqlTime::is_negative` returns `is_positive` in sqlx 0.9.0: ask the sign itself.
        if t.sign().is_negative() { "-" } else { "" },
        t.hours(),
        t.minutes(),
        t.seconds()
    );
    fraction(&mut s, t.microseconds());
    s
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

    #[test]
    fn mysql_wire_values() {
        let day = [4, 0xea, 0x07, 10, 17];
        assert_eq!(
            naive_text(mysql_datetime(&day).unwrap()),
            "2026-10-17T00:00:00"
        );
        let full = [11, 0xea, 0x07, 10, 17, 12, 34, 56, 1, 0, 0, 0];
        assert_eq!(
            naive_text(mysql_datetime(&full).unwrap()),
            "2026-10-17T12:34:56.000001"
        );
        // Zero month, a text-protocol value, a short buffer.
        assert!(mysql_datetime(&[4, 0xea, 0x07, 0, 0]).is_err());
        assert!(mysql_datetime(b"2026-10-17").is_err());
        assert!(mysql_datetime(&[7, 0xea, 0x07, 10, 17]).is_err());
        assert!(mysql_datetime(&[]).is_err());
    }
}
