// SPDX-License-Identifier: MIT OR Apache-2.0
//! The JSON Schema of a record, for readers in other languages (`docs/DESIGN-BINDINGS.md` 3).

use crate::Record;

/// The JSON Schema of `R`'s stored `data`, with its `KIND` and `SCHEMA` under `x-persistant`. Check
/// the result into the repository and compare it in a test: a binding reads that file and nothing
/// else. 64-bit integers carry a `format` (`uint64`, `int64`), which a binding reads as `bigint`.
pub fn record_schema<R: Record + schemars::JsonSchema>() -> serde_json::Value {
    let mut schema = schemars::generate::SchemaSettings::draft2020_12()
        .for_serialize()
        .into_generator()
        .into_root_schema_for::<R>();
    schema.insert(
        "x-persistant".into(),
        serde_json::json!({"kind": R::KIND, "schema": R::SCHEMA}),
    );
    schema.to_value()
}
