// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Value` to and from tokio-postgres. The bytes are read by `persistant_relational::pg_wire`, the
//! code the sqlx driver uses, so a column comes out the same from either.

use persistant_relational::{RelError, Row, Value, pg_wire};
use std::error::Error;
use tokio_postgres::types::private::BytesMut;
use tokio_postgres::types::{FromSql, IsNull, Kind, ToSql, Type, to_sql_checked};

type BoxError = Box<dyn Error + Sync + Send>;

/// A parameter, declared to the server as the type its value shows.
#[derive(Debug)]
pub(crate) enum Param<'a> {
    Value(&'a Value),
    Array(pg_wire::PgArray),
}

impl<'a> Param<'a> {
    pub(crate) fn new(v: &'a Value) -> Result<Self, RelError> {
        Ok(match v {
            Value::Array(items) => Param::Array(pg_wire::PgArray::new(items, None)?),
            Value::Null
            | Value::Bool(_)
            | Value::Int(_)
            | Value::Float(_)
            | Value::Text(_)
            | Value::Bytes(_) => Param::Value(v),
            other => {
                return Err(RelError::Unsupported(format!(
                    "parameter {other:?} has no PostgreSQL binding in this driver"
                )));
            }
        })
    }

    /// The type to declare when preparing. A NULL declares none (OID 0): the server infers it from
    /// the statement, so a NULL fits a column of any type.
    pub(crate) fn declared(&self) -> Result<Type, RelError> {
        Ok(match self {
            Param::Array(a) => Type::from_oid(a.array_oid()).ok_or_else(|| {
                RelError::Unsupported(format!("array type {} is not known", a.array_oid()))
            })?,
            Param::Value(Value::Bool(_)) => Type::BOOL,
            Param::Value(Value::Int(_)) => Type::INT8,
            Param::Value(Value::Float(_)) => Type::FLOAT8,
            Param::Value(Value::Text(_)) => Type::TEXT,
            Param::Value(Value::Bytes(_)) => Type::BYTEA,
            Param::Value(_) => Type::new(String::new(), 0, Kind::Simple, String::new()),
        })
    }
}

impl ToSql for Param<'_> {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, BoxError> {
        match self {
            Param::Array(a) => {
                let mut bytes = Vec::new();
                a.encode(&mut bytes)?;
                out.extend_from_slice(&bytes);
            }
            Param::Value(Value::Bool(b)) => out.extend_from_slice(&[u8::from(*b)]),
            Param::Value(Value::Int(n)) => out.extend_from_slice(&n.to_be_bytes()),
            Param::Value(Value::Float(f)) => out.extend_from_slice(&f.to_bits().to_be_bytes()),
            Param::Value(Value::Text(s)) => out.extend_from_slice(s.as_bytes()),
            Param::Value(Value::Bytes(b)) => out.extend_from_slice(b),
            Param::Value(_) => return Ok(IsNull::Yes),
        }
        Ok(IsNull::No)
    }

    fn accepts(_: &Type) -> bool {
        true
    }

    to_sql_checked!();
}

/// A column's bytes as the server sent them.
struct Raw<'a>(&'a [u8]);

impl<'a> FromSql<'a> for Raw<'a> {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, BoxError> {
        Ok(Raw(raw))
    }

    fn accepts(_: &Type) -> bool {
        true
    }
}

fn fixed<const N: usize>(b: &[u8]) -> Result<[u8; N], String> {
    b.try_into()
        .map_err(|_| format!("expected {N} bytes, got {}", b.len()))
}

fn utf8(b: &[u8]) -> Result<String, String> {
    String::from_utf8(b.to_vec()).map_err(|e| e.to_string())
}

/// One non-NULL column. `Ok(None)`: a type `Value` cannot carry.
fn scalar(ty: &Type, b: &[u8]) -> Result<Option<Value>, String> {
    Ok(Some(match *ty {
        Type::BOOL => Value::Bool(fixed::<1>(b)?[0] != 0),
        Type::INT2 => Value::Int(i64::from(i16::from_be_bytes(fixed(b)?))),
        Type::INT4 => Value::Int(i64::from(i32::from_be_bytes(fixed(b)?))),
        Type::INT8 => Value::Int(i64::from_be_bytes(fixed(b)?)),
        Type::FLOAT4 => Value::Float(pg_wire::f32_shortest(f32::from_be_bytes(fixed(b)?))),
        Type::FLOAT8 => Value::Float(f64::from_be_bytes(fixed(b)?)),
        Type::TEXT | Type::VARCHAR | Type::NAME | Type::BPCHAR => Value::Text(utf8(b)?),
        Type::BYTEA => Value::Bytes(b.to_vec()),
        // A function that `RETURNS void`: a zero-length datum that is not NULL.
        Type::VOID => Value::Null,
        Type::UUID => Value::Text(pg_wire::uuid_text(b)?),
        Type::NUMERIC => Value::Text(pg_wire::numeric_text(b)?),
        Type::INET | Type::CIDR => Value::Text(pg_wire::inet_text(b)?),
        Type::JSON => Value::Text(utf8(b)?),
        Type::JSONB => match b.split_first() {
            // Version byte 1, then the JSON text.
            Some((1, rest)) => Value::Text(utf8(rest)?),
            _ => return Err("unknown jsonb version".to_string()),
        },
        Type::DATE => Value::Text(pg_wire::date_text(pg_wire::pg_date(b)?)),
        Type::TIME => Value::Text(pg_wire::time_text(pg_wire::pg_time(b)?)),
        Type::TIMESTAMP => Value::Text(pg_wire::naive_text(pg_wire::pg_timestamp(b)?)),
        Type::TIMESTAMPTZ => Value::Text(pg_wire::utc_text(pg_wire::pg_timestamp(b)?)),
        _ => return Ok(None),
    }))
}

pub(crate) fn decode(row: &tokio_postgres::Row) -> Result<Row, RelError> {
    let mut values = Vec::with_capacity(row.len());
    for (i, col) in row.columns().iter().enumerate() {
        let ty = col.type_();
        let failed = |why: String| {
            RelError::Backend(format!("column {:?} ({}): {why}", col.name(), ty.name()))
        };
        let Some(Raw(bytes)) = row
            .try_get::<_, Option<Raw<'_>>>(i)
            .map_err(|e| failed(e.to_string()))?
        else {
            values.push(Value::Null);
            continue;
        };
        // A text array: JSON array text, a NULL element as `null`.
        let value = if matches!(
            *ty,
            Type::TEXT_ARRAY | Type::VARCHAR_ARRAY | Type::NAME_ARRAY | Type::BPCHAR_ARRAY
        ) {
            let items: Vec<Option<String>> = row.try_get(i).map_err(|e| failed(e.to_string()))?;
            Some(Value::Text(pg_wire::json_string_array(&items)))
        } else {
            scalar(ty, bytes).map_err(failed)?
        };
        let Some(value) = value else {
            return Err(RelError::Unsupported(format!(
                "column {:?} has type {}, which Value cannot carry; use TokioPgBackend::pool",
                col.name(),
                ty.name()
            )));
        };
        values.push(value);
    }
    Ok(Row::new(values))
}
