kind: a `create_exclusive` target in the power-cut test (no library change)
---
**Machine test only:** a new power-cut target, `opendal-fs-create` (`create_exclusive` on `fs` with `atomic_write_dir` and `sync_directories()`, keys in new subdirectories; ROADMAP row 33 step 2). No matrix row and no capability changes until a run has measured it.
