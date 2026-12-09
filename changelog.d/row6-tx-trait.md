kind: Added
---
`kv.in_relational_transaction`, work order 3: the trait `KvTransaction`, from `KvOnRelational::within(&mut tx)`, so code that is generic over the key-value operations can run them inside a relational transaction. Its error, `KvTxError`, holds the `RelError` or `KvError` unchanged, and `is_retryable()` is true for a deadlock or serialisation victim. `Faulty`, `Instrumented` and `Traced` each have `wrap_tx`, which puts the same faults, counts or spans around the calls inside a transaction. The conformance leaf now runs through the trait. The `*_in` methods are unchanged.

Work order 4: `registry::Handle::transaction()` returns a `HandleTx`, one transaction for the program's own SQL and its keys (it is both a `KvTransaction` and a `RelationalTx`). A handle has it when its needs name `kv.in_relational_transaction`. Tested on SQLite, plain and bounded, and on PostgreSQL 16.
