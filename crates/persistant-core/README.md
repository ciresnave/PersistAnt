# persistant-core

The shared vocabulary and verification model of PersistAnt.

A capability is a boolean for one `(backend, version, config)`, off until an automated test passed. This crate holds what every kind shares: `CapabilityId`, `Config`, the matrix `Row` and `Matrix`, the `Verdict` of a conformance test (an `on` row needs a positive and a known-bad control), and the seed vocabulary. It also creates owner-only files. No driver.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.
