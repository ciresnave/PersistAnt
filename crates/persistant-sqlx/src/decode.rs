// SPDX-License-Identifier: MIT OR Apache-2.0
//! Column types carried as canonical text. The PostgreSQL formatters are shared with the other
//! PostgreSQL driver (`persistant_relational::pg_wire`); MySQL's wire forms are read here.

// Each driver (and the tests) uses a different subset of these shared formatters.
#[allow(unused_imports)]
pub(crate) use persistant_relational::pg_wire::{
    date_text, f32_shortest, inet_text, json_string_array, naive_text, numeric_text, pg_date,
    pg_time, pg_timestamp, time_text, utc_text, uuid_text,
};

#[cfg(any(feature = "mysql", test))]
use jiff::civil::DateTime;
#[cfg(feature = "mysql")]
use persistant_relational::pg_wire::fraction;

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
