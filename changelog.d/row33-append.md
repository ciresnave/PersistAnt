kind: machine test: a power-cut target for `append`
---
**Machine test only:** a new power-cut target, `opendal-fs-sync-append` (`append` on `fs` with `atomic_write_dir` and `sync_directories()`, 20 records to a file in new subdirectories; ROADMAP row 33). `persistant_opendal::machine::blob_durable_row` gives it a row with `op=append`. No matrix row and no registry claim for `append` until a run has measured it.
