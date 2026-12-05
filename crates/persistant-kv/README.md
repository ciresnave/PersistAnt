# persistant-kv

PersistAnt's key-value kind: the `KvBackend` trait, adapters over any blob or relational backend, a memory reference backend, and the contract tests.

`KvOnBlob` builds a key-value store on a `BlobBackend`; `KvOnRelational` on a `RelationalBackend`. A method a backend cannot honour returns `KvError::Unsupported`. Also: secondary-key index, rate windows, copy between stores, and ranking by contract and measurement.

Features: `text-index`, `text-index-tokenizer`, `tracing`.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.
