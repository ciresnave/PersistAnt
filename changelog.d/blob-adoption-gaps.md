kind: Fixed
---
A write or replace on `fs` that fails at the final rename no longer leaves its staging file in `atomic_write_dir` (`Store::replace`, `OpendalBlob::write` and `replace_atomic`).
