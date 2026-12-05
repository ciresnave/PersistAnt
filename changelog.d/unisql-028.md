kind: **BREAKING**: `unisql` 0.28.0
---
`persistant::relational::embed` (a re-export of `unisql-embed`) gains `Binding::EpochSeconds` and `Binding::JsonText`,
and `Rendered` gains `epoch_columns` and `json_columns`. A `Sql` that asks for a column codec is refused with
`RelError::Unsupported`.
