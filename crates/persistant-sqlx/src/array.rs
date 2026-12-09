// SPDX-License-Identifier: MIT OR Apache-2.0
//! `Value::Array` as a PostgreSQL array parameter. The validation and the binary form are
//! `persistant_relational::pg_wire::PgArray`; this is its sqlx binding.

use persistant_relational::{ArrayElem, RelError, Value, pg_wire};
use sqlx::postgres::{PgArgumentBuffer, PgTypeInfo, types::Oid};

/// A validated array, ready to bind.
pub(crate) struct PgArray(pg_wire::PgArray);

impl PgArray {
    /// Build from the elements and the statement's hint (or, with none, from what the elements show).
    pub(crate) fn new(items: &[Value], hint: Option<ArrayElem>) -> Result<Self, RelError> {
        pg_wire::PgArray::new(items, hint).map(PgArray)
    }
}

impl sqlx::Type<sqlx::Postgres> for PgArray {
    fn type_info() -> PgTypeInfo {
        PgTypeInfo::with_oid(Oid(0))
    }

    fn compatible(_: &PgTypeInfo) -> bool {
        true
    }
}

impl<'q> sqlx::Encode<'q, sqlx::Postgres> for PgArray {
    fn produces(&self) -> Option<PgTypeInfo> {
        Some(PgTypeInfo::with_oid(Oid(self.0.array_oid())))
    }

    fn encode_by_ref(
        &self,
        buf: &mut PgArgumentBuffer,
    ) -> Result<sqlx::encode::IsNull, sqlx::error::BoxDynError> {
        let mut bytes = Vec::new();
        self.0.encode(&mut bytes)?;
        buf.extend_from_slice(&bytes);
        Ok(sqlx::encode::IsNull::No)
    }
}
