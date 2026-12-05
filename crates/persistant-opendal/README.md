# persistant-opendal

PersistAnt's blob driver over Apache OpenDAL.

`OpendalBlob` implements `persistant_blob::BlobBackend` for the OpenDAL `fs` and `memory` services. No OpenDAL type is in the public API. What the backend gives is what the conformance tests found, not what OpenDAL declares. `list` is emulated by scanning the directory tree under the prefix.

Feature `failpoint` is for crash tests only; never enable it in a product.

Part of [PersistAnt](https://github.com/ciresnave/PersistAnt); all its crates share one version number. Design: [`docs/DESIGN-KINDS.md`](https://github.com/ciresnave/PersistAnt/blob/main/docs/DESIGN-KINDS.md).

## Licence

Licensed under either of [MIT](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-MIT) or [Apache-2.0](https://github.com/ciresnave/PersistAnt/blob/main/LICENSE-APACHE) at your option.
