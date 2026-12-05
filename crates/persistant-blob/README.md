# persistant-blob

PersistAnt's blob kind: the `BlobBackend` trait, a memory reference backend, and the contract tests that turn blob capabilities on.

No driver is linked here; `persistant-opendal` is one. Leaves that need a crash or a power cut are not decided by the in-process harness, so it produces no row for them and they stay off.

Feature `tracing`: a wrapper that emits one span per call.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.
