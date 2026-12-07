kind: **BREAKING**: `fs` I/O failures are `BlobError::Io`, not `Backend`; owner-only and executable files through the registry
---
A write or replace on `fs` that fails at the final rename no longer leaves its staging file in `atomic_write_dir` (`Store::replace`, `OpendalBlob::write` and `replace_atomic`).

**BREAKING:** a failed filesystem operation of the `fs` driver, and an OpenDAL `NotFound` or `PermissionDenied` that is returned as an error, is now `BlobError::Io { kind, message }` instead of `BlobError::Backend`; its `Display` text is as before. A caller matching `Backend` for these must also match `Io`. `BlobError::io_kind()` returns the `std::io::ErrorKind`.

Added: `OpenOptions::with_owner_only()` (field `owner_only`) makes the `fs` provider's blob and key-value files owner-only, through the async and blocking registry; `OpendalBlob::executable()` and `OpenOptions::with_executable()` (field `executable`, blob files only) make files executable on Unix before they are visible at the key (`0700` with owner-only), a no-op on Windows. Other ids refuse both with `OpenError::OwnerOnlyUnsupported` / `ExecutableUnsupported`.

Fixed: a `blob.file_mode` need is now met by `fs` opened with `OpenOptions::with_owner_only()` (it was refused as "no row" before the store was opened).
