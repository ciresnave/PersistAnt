// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's blob driver over Apache OpenDAL.
//!
//! [`OpendalBlob`] implements [`persistant_blob::BlobBackend`] for OpenDAL's `fs` and `memory`
//! services. No OpenDAL type is part of this crate's public API. What the backend *gives* is not
//! read from OpenDAL's declared capability struct: it is whatever
//! `persistant_blob::conformance::certify` finds, recorded as matrix rows.
//!
//! `list` is emulated: OpenDAL lists directories, so every key under the prefix's directory part
//! is scanned and filtered, and the cost is a scan of that tree per page.

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod crash;
mod delete_erased;
mod file_mode;
pub mod machine;
mod plaintext;
mod process_lock;

pub use delete_erased::{
    CANARY as ERASED_CANARY, certify_delete_erased, hits as erased_hits, link_all,
};
pub use file_mode::{certify_file_mode, owner_only_reading};
pub use persistant_core::erased::{ErasedTrial, erased_row};
pub use plaintext::{certify_no_plaintext_at_rest, find_canary};
pub use process_lock::{
    ProcessLock, certify as certify_process_lock, maybe_run_child as maybe_run_lock_child,
};

use persistant_blob::{BlobBackend, BlobError, BlobSink, BoxFuture, Entry, KeyLayout, Page};
use persistant_core::Config;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use opendal::{ErrorKind, Operator};

fn backend(e: opendal::Error) -> BlobError {
    let kind = match e.kind() {
        ErrorKind::NotFound => std::io::ErrorKind::NotFound,
        ErrorKind::PermissionDenied => std::io::ErrorKind::PermissionDenied,
        ErrorKind::IsADirectory => std::io::ErrorKind::IsADirectory,
        ErrorKind::NotADirectory => std::io::ErrorKind::NotADirectory,
        ErrorKind::AlreadyExists => std::io::ErrorKind::AlreadyExists,
        // `fs` reports some of these (a read of a directory) as `Unexpected`, with the I/O error behind it.
        _ => match std::error::Error::source(&e).and_then(|s| s.downcast_ref::<std::io::Error>()) {
            Some(io) => io.kind(),
            None => return BlobError::Backend(e.to_string()),
        },
    };
    BlobError::Io {
        kind,
        message: e.to_string(),
    }
}

/// A failed `std` filesystem call of this driver, keeping its kind.
fn fs_error(what: &str, e: std::io::Error) -> BlobError {
    BlobError::Io {
        kind: e.kind(),
        message: format!("{what}: {e}"),
    }
}

/// Which mode the files this driver creates on `fs` get.
#[derive(Debug, Clone, Copy, Default)]
struct FileMode {
    owner_only: bool,
    /// Only ever set on Unix.
    executable: bool,
}

impl FileMode {
    /// Whether the driver must create its files itself rather than leave it to OpenDAL.
    fn by_hand(self) -> bool {
        self.owner_only || self.executable
    }

    /// A new file at `path`, or `AlreadyExists`, with this mode from before any content is written.
    fn create_new(self, path: &Path) -> std::io::Result<std::fs::File> {
        #[cfg(unix)]
        if self.executable {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let file = std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .mode(if self.owner_only { 0o700 } else { 0o777 })
                .open(path)?;
            // A umask that takes the creator's own bits does not take them here.
            let set = file.metadata().and_then(|m| {
                let now = m.permissions().mode() & 0o777;
                let want = if self.owner_only { 0o700 } else { now | 0o100 };
                file.set_permissions(std::fs::Permissions::from_mode(want))
            });
            if let Err(e) = set {
                drop(file);
                let _ = std::fs::remove_file(path);
                return Err(e);
            }
            return Ok(file);
        }
        if self.owner_only {
            persistant_core::owner_only::create_new(path)
        } else {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(path)
        }
    }

    /// `path` and its missing parents; `0700` for those created by an owner-only driver.
    fn create_dir_all(self, path: &Path) -> std::io::Result<()> {
        if self.owner_only {
            persistant_core::owner_only::create_dir_all(path)
        } else {
            std::fs::create_dir_all(path)
        }
    }
}

#[derive(Debug)]
struct FsDirs {
    root: PathBuf,
    scratch: Option<PathBuf>,
}

/// A blob store on OpenDAL's `fs` or `memory` service.
#[derive(Debug)]
pub struct OpendalBlob {
    op: Operator,
    name: &'static str,
    config: Config,
    /// Where `fs` keeps its files and, when `atomic_write_dir` is set, its scratch files. Exclusive
    /// create under a scratch directory is done here, not by OpenDAL (whose own is
    /// check-then-rename, README 0.4.6, 0.4.7): see [`OpendalBlob::create_exclusive`].
    fs: Option<FsDirs>,
    /// False for `fs` without `atomic_write_dir`: the target is written in place.
    atomic_replace: bool,
    /// The mode of the files this driver creates on `fs` (see [`OpendalBlob::owner_only`] and
    /// [`OpendalBlob::executable`]).
    mode: FileMode,
    /// Sync the key's directories before a change returns (see
    /// [`OpendalBlob::sync_directories`]). Only ever set on Unix and Windows, on `fs` with a scratch
    /// directory.
    sync_dirs: bool,
}

impl OpendalBlob {
    /// In-process memory. Lost at exit.
    pub fn memory() -> Result<Self, BlobError> {
        let op = Operator::new(opendal::services::Memory::default()).map_err(backend)?;
        Ok(OpendalBlob {
            op,
            name: "opendal-memory",
            config: Config::new(),
            fs: None,
            atomic_replace: true,
            mode: FileMode::default(),
            sync_dirs: false,
        })
    }

    /// A directory on the local filesystem. `atomic_write_dir` is OpenDAL's scratch directory for
    /// its rename-based write path; it is a fact a matrix row is recorded under, because it
    /// changes what the backend gives (`docs/DESIGN-KINDS.md` §2.2, README 0.4.7).
    pub fn fs(root: &Path, atomic_write_dir: Option<&Path>) -> Result<Self, BlobError> {
        let mut b = opendal::services::Fs::default().root(&root.to_string_lossy());
        if let Some(dir) = atomic_write_dir {
            b = b.atomic_write_dir(&dir.to_string_lossy());
        }
        let op = Operator::new(b).map_err(backend)?;
        if let Some(dir) = atomic_write_dir {
            clean_staging(dir);
        }
        let config = Config::new().with(
            "atomic_write_dir",
            if atomic_write_dir.is_some() {
                "set"
            } else {
                "unset"
            },
        );
        Ok(OpendalBlob {
            op,
            name: "opendal-fs",
            config,
            fs: Some(FsDirs {
                root: root.to_path_buf(),
                scratch: atomic_write_dir.map(Path::to_path_buf),
            }),
            atomic_replace: atomic_write_dir.is_some(),
            mode: FileMode::default(),
            sync_dirs: false,
        })
    }

    /// Make every file this driver creates under an `fs` root owner-only (`blob.file_mode`): mode
    /// `0600` on Unix whatever the umask, and a directory it has to create `0700`; on Windows a
    /// protected ACL with one entry, for the user the process runs as. A file that already exists
    /// keeps the mode its owner gave it. The matrix row is recorded under the config fact
    /// `file_mode=owner_only`, so a program that asks for owner-only files finds this driver's row
    /// and one that does not is not told it has them.
    ///
    /// The file is created owner-only before any content is written, never restricted afterwards:
    /// writes and replaces under a scratch directory are staged by hand (as `write_stream` is), and
    /// an exclusive create links an owner-only scratch file. **Not covered:** directories on
    /// Windows (they inherit their parent's ACL; the files in them do not), and the scratch
    /// directory's own listing. On the memory service this is a no-op: there are no files.
    #[must_use]
    pub fn owner_only(mut self) -> Self {
        if self.fs.is_some() {
            self.mode.owner_only = true;
            self.config = self.config.with("file_mode", "owner_only");
        }
        self
    }

    /// On Unix, make every file this driver creates under an `fs` root executable: the execute bits
    /// are on the file **before** it is visible at the key (set on the staging file before its
    /// rename or link). Without [`owner_only`](OpendalBlob::owner_only) the mode is `0777` less the
    /// umask (`0755` under the usual `022`), with the creator's execute bit always set; with it,
    /// `0700`. This covers `write`, `replace_atomic`, `create_exclusive`, streamed writes and the
    /// file an `append` creates. A write that replaces a value through the scratch directory makes
    /// a new file, so that file is executable; an in-place change of an existing file (an
    /// `append`, or a `write` without `atomic_write_dir`) keeps the mode it has.
    ///
    /// **A no-op on Windows** (there is no execute bit) and on the memory service.
    #[must_use]
    pub fn executable(mut self) -> Self {
        if cfg!(unix) && self.fs.is_some() {
            self.mode.executable = true;
        }
        self
    }

    /// On Unix and Windows, for an `fs` driver with a scratch directory: before `write`,
    /// `replace_atomic`, `create_exclusive`, `append`, `delete` or a streamed write's `finish`
    /// returns, flush (`fsync`; `FlushFileBuffers` on Windows) every
    /// directory from the key's own up to the root, so the change to the directory entry is not
    /// left only in the operating system's cache. The root itself must already exist durably. If
    /// that sync fails the error is returned although the change may be in place.
    ///
    /// The matrix rows are recorded under the config fact `sync_directories=on`. The power-cut rows
    /// (`matrix/opendal-machine.tsv`, backends `opendal-fs-create`, `-sync-write`, `-sync-replace`,
    /// `-sync-delete` and `-sync-append`) cover `create_exclusive`, `write`, `replace_atomic`,
    /// `delete` and `append` of keys in new subdirectories, and `opendal-fs-sync-kv` covers `put` of the
    /// key-value store over it, on ext4 under Hyper-V. The driver's declared class is unchanged: the registry id
    /// `fs-durable` is where a Machine claim is made, with that scope.
    ///
    /// **A no-op** on other systems, without a scratch directory (the value is written in place)
    /// and on the memory service.
    #[must_use]
    pub fn sync_directories(mut self) -> Self {
        if cfg!(any(unix, windows)) && self.fs.as_ref().is_some_and(|f| f.scratch.is_some()) {
            self.sync_dirs = true;
            self.config = self.config.with("sync_directories", "on");
        }
        self
    }

    /// Whether `write` and `replace_atomic` must stage the file here rather than in OpenDAL.
    fn stages_by_hand(&self) -> bool {
        (self.mode.by_hand() || self.sync_dirs) && self.atomic_replace && self.fs.is_some()
    }

    /// With [`OpendalBlob::sync_directories`], sync the directories above `key`; otherwise nothing.
    async fn sync_key_dirs(&self, key: &str, op: &str) -> Result<(), BlobError> {
        let Some(FsDirs { root, .. }) = self.fs.as_ref().filter(|_| self.sync_dirs) else {
            return Ok(());
        };
        sync_dirs_up_to(root.clone(), key_path(root, key, op)?).await
    }

    /// For an `fs` driver with a file mode: create the key's file empty with it if it is not there,
    /// so a following in-place write or append finds it and keeps its mode. Returns the path if it was
    /// created here, so a failed write can take it away again.
    fn precreate(&self, key: &str, op: &str) -> Result<Option<PathBuf>, BlobError> {
        let Some(FsDirs { root, .. }) = self.fs.as_ref().filter(|_| self.mode.by_hand()) else {
            return Ok(None);
        };
        let target = key_path(root, key, op)?;
        let io = fs_error;
        if let Some(parent) = target.parent() {
            self.mode
                .create_dir_all(parent)
                .map_err(|e| io("create the key's directory", e))?;
        }
        match self.mode.create_new(&target) {
            Ok(_) => Ok(Some(target)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(None),
            Err(e) => Err(io("create the file", e)),
        }
    }

    /// The facts a matrix row for this backend is recorded under.
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// A streamed-write handle. Refused where OpenDAL would write the target in place (`fs`
    /// without `atomic_write_dir`): bytes would be visible before `finish` and there is no abort,
    /// so the contract cannot hold, and the answer is `Unsupported`, as for `replace_atomic`.
    async fn open_sink(&self, key: &str, op: &str) -> Result<Box<dyn BlobSink>, BlobError> {
        if !self.atomic_replace {
            return Err(BlobError::Unsupported(format!(
                "{op} without atomic_write_dir writes in place"
            )));
        }
        if let Some(FsDirs {
            root,
            scratch: Some(scratch),
        }) = &self.fs
        {
            clean_staging(scratch);
            let sync_root = self.sync_dirs.then(|| root.clone());
            return HandSink::open(root, scratch, key, self.mode, sync_root).await;
        }
        let writer = self.op.writer(key).await.map_err(backend)?;
        Ok(Box::new(OpendalSink {
            writer: Some(writer),
            memory: self.fs.is_none(),
        }))
    }
}

impl OpendalBlob {
    /// OpenDAL's whole-value write, aborting the writer if it fails: `fs` otherwise leaves its
    /// scratch file when the final rename fails.
    async fn write_whole(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        if !self.atomic_replace || self.fs.is_none() {
            return self.op.write(key, bytes).await.map(|_| ()).map_err(backend);
        }
        let mut w = self.op.writer(key).await.map_err(backend)?;
        let r = match w.write(bytes).await {
            Ok(()) => w.close().await.map(|_| ()),
            Err(e) => Err(e),
        };
        if r.is_err() {
            // The first error is the one to report.
            let _ = w.abort().await;
        }
        r.map_err(backend)
    }

    /// A whole value written through the hand-staged sink (a scratch file with the driver's mode renamed onto
    /// the key): the replace is atomic, as a scratch directory promises.
    async fn write_staged(&self, key: &str, bytes: &[u8]) -> Result<(), BlobError> {
        let mut sink = self.open_sink(key, "write").await?;
        if let Err(e) = sink.write(bytes).await {
            let _ = sink.abort().await;
            return Err(e);
        }
        sink.finish().await
    }

    /// `create_exclusive` for an `fs` with a file mode and no scratch directory: the file is created
    /// with that mode by `create_new` (exclusive), then filled. A reader may see it empty before the
    /// fill; that is what this configuration promises (no `blob.create_exclusive_atomic`).
    fn create_in_place(&self, key: &str, bytes: &[u8]) -> Result<bool, BlobError> {
        use std::io::Write;
        let Some(FsDirs { root, .. }) = &self.fs else {
            return Ok(false);
        };
        let target = key_path(root, key, "create_exclusive")?;
        let io = fs_error;
        if let Some(parent) = target.parent() {
            self.mode
                .create_dir_all(parent)
                .map_err(|e| io("create the key's directory", e))?;
        }
        let mut f = match self.mode.create_new(&target) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => return Ok(false),
            Err(e) => return Err(io("create the file", e)),
        };
        if let Err(e) = f.write_all(bytes) {
            drop(f);
            let _ = std::fs::remove_file(&target);
            return Err(io("write the file", e));
        }
        Ok(true)
    }
}

/// The path of `key` under `root`, or an error if it is not a plain relative path.
fn key_path(root: &Path, key: &str, op: &str) -> Result<PathBuf, BlobError> {
    let rel = Path::new(key.trim_start_matches('/'));
    if rel.as_os_str().is_empty() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return Err(BlobError::Backend(format!(
            "{op}: {key:?} is not a path under the root"
        )));
    }
    Ok(root.join(rel))
}

impl BlobBackend for OpendalBlob {
    fn backend(&self) -> &str {
        self.name
    }

    fn version(&self) -> &str {
        opendal::raw::VERSION
    }

    /// A key-value store on `fs` encodes its keys (`HexPath`): a key is a file path there, and a
    /// filesystem may ignore case, reserve names, or make a key another key's directory.
    fn key_layout(&self) -> KeyLayout {
        if self.fs.is_some() {
            KeyLayout::HexPath
        } else {
            KeyLayout::Raw
        }
    }

    async fn read(&self, key: &str) -> Result<Option<Vec<u8>>, BlobError> {
        match self.op.read(key).await {
            Ok(buf) => Ok(Some(buf.to_vec())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(backend(e)),
        }
    }

    async fn write(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        if self.stages_by_hand() {
            // OpenDAL would rename a default-mode scratch file onto the key, and would not sync
            // the directory: stage it by hand.
            return self.write_staged(key, &bytes).await;
        }
        let created = self.precreate(key, "write")?;
        let r = self.write_whole(key, bytes).await;
        if r.is_err()
            && let Some(p) = created
        {
            let _ = std::fs::remove_file(p);
        }
        r
    }

    async fn delete(&self, key: &str) -> Result<(), BlobError> {
        self.op.delete(key).await.map_err(backend)?;
        self.sync_key_dirs(key, "delete").await
    }

    /// `fs` only: overwrite the file's bytes with zeros in place, sync, then unlink. The memory
    /// service has no file to overwrite and returns `Unsupported`.
    async fn delete_erased(&self, key: &str) -> Result<(), BlobError> {
        let Some(FsDirs { root, .. }) = self.fs.as_ref() else {
            return Err(BlobError::Unsupported("delete_erased".to_string()));
        };
        let path = key_path(root, key, "delete_erased")?;
        let io = fs_error;
        match std::fs::metadata(&path) {
            Ok(m) if m.is_file() => {
                use std::io::Write;
                let mut f = std::fs::OpenOptions::new()
                    .write(true)
                    .open(&path)
                    .map_err(|e| io("open for overwrite", e))?;
                let zeros = [0u8; 8192];
                let mut left = m.len();
                while left > 0 {
                    let n = left.min(zeros.len() as u64) as usize;
                    f.write_all(&zeros[..n]).map_err(|e| io("overwrite", e))?;
                    left -= n as u64;
                }
                f.sync_all().map_err(|e| io("sync the overwrite", e))?;
            }
            Ok(_) => return Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(io("stat", e)),
        }
        self.delete(key).await
    }

    async fn stat(&self, key: &str) -> Result<Option<Entry>, BlobError> {
        match self.op.stat(key).await {
            Ok(m) if m.is_file() => Ok(Some(Entry::new(key, m.content_length()))),
            Ok(_) => Ok(None),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(backend(e)),
        }
    }

    async fn list(
        &self,
        prefix: &str,
        after: Option<&str>,
        limit: usize,
    ) -> Result<Page, BlobError> {
        let dir = match prefix.rfind('/') {
            Some(i) => &prefix[..=i],
            None => "/",
        };
        // Keep the `limit + 1` smallest qualifying keys; the extra one says whether more follow.
        let mut kept: BTreeSet<String> = BTreeSet::new();
        let mut pending = vec![dir.to_string()];
        while let Some(d) = pending.pop() {
            let mut lister = match self.op.lister(&d).await {
                Ok(l) => l,
                Err(e) if e.kind() == ErrorKind::NotFound => continue,
                Err(e) => return Err(backend(e)),
            };
            while let Some(entry) = futures_util::TryStreamExt::try_next(&mut lister)
                .await
                .map_err(backend)?
            {
                let path = entry.path();
                if path == d || path == "/" {
                    continue;
                }
                if path.ends_with('/') || entry.metadata().is_dir() {
                    pending.push(path.to_string());
                    continue;
                }
                if !path.starts_with(prefix) || after.is_some_and(|a| path <= a) {
                    continue;
                }
                kept.insert(path.to_string());
                if kept.len() > limit.saturating_add(1) {
                    kept.pop_last();
                }
            }
        }
        let mut entries = Vec::new();
        let mut more = false;
        for key in kept {
            if entries.len() == limit {
                more = true;
                break;
            }
            // A key that vanished between listing and stat is left out.
            if let Some(e) = self.stat(&key).await? {
                entries.push(e);
            }
        }
        let next = if more {
            entries.last().map(|e| e.key.clone())
        } else {
            None
        };
        Ok(Page::new(entries, next))
    }

    async fn create_exclusive(&self, key: &str, bytes: Vec<u8>) -> Result<bool, BlobError> {
        if let Some(FsDirs {
            root,
            scratch: Some(scratch),
        }) = &self.fs
        {
            let created = create_by_hard_link(root, scratch, key, &bytes, self.mode).await?;
            // Also when the key was there already: its creator may not have synced yet, and the
            // caller is about to rely on its being there.
            self.sync_key_dirs(key, "create_exclusive").await?;
            return Ok(created);
        }
        if self.mode.by_hand() && self.fs.is_some() {
            return self.create_in_place(key, &bytes);
        }
        match self.op.write_with(key, bytes).if_not_exists(true).await {
            Ok(_) => Ok(true),
            Err(e) if e.kind() == ErrorKind::ConditionNotMatch => Ok(false),
            Err(e) if e.kind() == ErrorKind::Unsupported => {
                Err(BlobError::Unsupported(e.to_string()))
            }
            Err(e) => Err(backend(e)),
        }
    }

    async fn replace_atomic(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        if !self.atomic_replace {
            return Err(BlobError::Unsupported(
                "replace_atomic without atomic_write_dir writes in place".to_string(),
            ));
        }
        if self.stages_by_hand() {
            return self.write_staged(key, &bytes).await;
        }
        self.write_whole(key, bytes).await
    }

    async fn read_range(
        &self,
        key: &str,
        offset: u64,
        len: u64,
    ) -> Result<Option<Vec<u8>>, BlobError> {
        // The length first: a range past the end is clamped here, not left to each service.
        let Some(e) = self.stat(key).await? else {
            return Ok(None);
        };
        let start = offset.min(e.len);
        let end = start.saturating_add(len).min(e.len);
        if start >= end {
            return Ok(Some(Vec::new()));
        }
        match self.op.read_with(key).range(start..end).await {
            Ok(buf) => Ok(Some(buf.to_vec())),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(backend(e)),
        }
    }

    async fn write_stream(&self, key: &str) -> Result<Box<dyn BlobSink>, BlobError> {
        self.open_sink(key, "write_stream").await
    }

    async fn write_stream_atomic(&self, key: &str) -> Result<Box<dyn BlobSink>, BlobError> {
        self.open_sink(key, "write_stream_atomic").await
    }

    async fn append(&self, key: &str, bytes: Vec<u8>) -> Result<(), BlobError> {
        let created = self.precreate(key, "append")?;
        let r = match self.op.write_with(key, bytes).append(true).await {
            Ok(_) => Ok(()),
            Err(e) if e.kind() == ErrorKind::Unsupported => {
                Err(BlobError::Unsupported(e.to_string()))
            }
            Err(e) => Err(backend(e)),
        };
        if r.is_err()
            && let Some(p) = created
        {
            let _ = std::fs::remove_file(p);
        }
        r?;
        self.sync_key_dirs(key, "append").await
    }
}

/// A streamed write through OpenDAL's writer. With `atomic_write_dir` (or on the memory service)
/// the bytes are not at the key until `close`; `abort` discards them. Dropping an unfinished sink
/// aborts it on the current runtime if there is one, so the scratch file does not outlive it.
struct OpendalSink {
    writer: Option<opendal::Writer>,
    memory: bool,
}

impl BlobSink for OpendalSink {
    fn write<'a>(&'a mut self, chunk: &'a [u8]) -> BoxFuture<'a, Result<(), BlobError>> {
        Box::pin(async move {
            let w = self
                .writer
                .as_mut()
                .ok_or_else(|| BlobError::Backend("the sink is finished".to_string()))?;
            w.write(chunk.to_vec()).await.map_err(backend)
        })
    }

    fn finish(mut self: Box<Self>) -> BoxFuture<'static, Result<(), BlobError>> {
        Box::pin(async move {
            let mut w = self
                .writer
                .take()
                .ok_or_else(|| BlobError::Backend("the sink is finished".to_string()))?;
            let r = w.close().await.map(|_| ()).map_err(backend);
            if r.is_err() {
                let _ = w.abort().await;
            }
            r
        })
    }

    fn abort(mut self: Box<Self>) -> BoxFuture<'static, Result<(), BlobError>> {
        Box::pin(async move {
            let Some(mut w) = self.writer.take() else {
                return Ok(());
            };
            match w.abort().await {
                Ok(()) => Ok(()),
                // The memory service holds the bytes in the writer: dropping it discards them.
                Err(e) if self.memory && e.kind() == ErrorKind::Unsupported => Ok(()),
                Err(e) => Err(backend(e)),
            }
        })
    }
}

impl Drop for OpendalSink {
    fn drop(&mut self) {
        if let Some(mut w) = self.writer.take()
            && let Ok(rt) = tokio::runtime::Handle::try_current()
        {
            rt.spawn(async move {
                let _ = w.abort().await;
            });
        }
    }
}

static SCRATCH_SEQ: AtomicU64 = AtomicU64::new(0);

const STAGING_SUFFIX: &str = ".part";

/// A streamed write on `fs` with a scratch directory, staged by hand (docs/DESIGN-BLOB-STREAMS.md
/// 3.3, 3.8): OpenDAL's writer names and owns its scratch file, so nothing could tell a dead
/// writer's file from a live one. This sink creates `<pid>-<seq>-<time>.part` in the scratch
/// directory, holds an exclusive advisory lock on it while it lives, and on `finish` syncs it and
/// renames it onto the key. The operating system drops the lock when the process dies, however it
/// dies, which is what [`clean_staging`] relies on.
struct HandSink {
    file: Option<tokio::fs::File>,
    /// The staging file; `None` once it has been renamed or removed.
    staged: Option<PathBuf>,
    target: PathBuf,
    /// The root, if the target's directories are synced after the rename.
    sync_root: Option<PathBuf>,
}

impl HandSink {
    async fn open(
        root: &Path,
        scratch: &Path,
        key: &str,
        mode: FileMode,
        sync_root: Option<PathBuf>,
    ) -> Result<Box<dyn BlobSink>, BlobError> {
        let io = fs_error;
        let target = key_path(root, key, "write_stream")?;
        if let Some(parent) = target.parent() {
            mode.create_dir_all(parent)
                .map_err(|e| io("create the key's directory", e))?;
        }
        mode.create_dir_all(scratch)
            .map_err(|e| io("create the scratch directory", e))?;
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let staged = scratch.join(format!(
            "{}-{}-{nanos:x}{STAGING_SUFFIX}",
            std::process::id(),
            SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let file = mode
            .create_new(&staged)
            .map_err(|e| io("create the staging file", e))?;
        // Our own new name: the lock cannot be held by anyone else.
        if let Err(e) = file.try_lock() {
            drop(file);
            let _ = std::fs::remove_file(&staged);
            return Err(io("lock the staging file", std::io::Error::other(e)));
        }
        Ok(Box::new(HandSink {
            file: Some(tokio::fs::File::from_std(file)),
            staged: Some(staged),
            target,
            sync_root,
        }))
    }

    /// Close the handle (releasing the lock), then remove the staging file if it is still there.
    fn discard(&mut self) {
        self.file = None;
        if let Some(p) = self.staged.take() {
            let _ = std::fs::remove_file(p);
        }
    }
}

impl BlobSink for HandSink {
    fn write<'a>(&'a mut self, chunk: &'a [u8]) -> BoxFuture<'a, Result<(), BlobError>> {
        Box::pin(async move {
            use tokio::io::AsyncWriteExt;
            let f = self
                .file
                .as_mut()
                .ok_or_else(|| BlobError::Backend("the sink is finished".to_string()))?;
            f.write_all(chunk)
                .await
                .map_err(|e| fs_error("write the staging file", e))
        })
    }

    fn finish(mut self: Box<Self>) -> BoxFuture<'static, Result<(), BlobError>> {
        Box::pin(async move {
            let io = fs_error;
            let (Some(f), Some(staged)) = (self.file.as_ref(), self.staged.clone()) else {
                return Err(BlobError::Backend("the sink is finished".to_string()));
            };
            if let Err(e) = f.sync_all().await {
                self.discard();
                return Err(io("sync the staging file", e));
            }
            // The lock is released first. On Windows `LockFileEx` is mandatory, not advisory: a file
            // renamed onto the key with the lock still held would refuse every reader (os error 33,
            // seen on CI) until the handle closed. The price is a window between this unlock and the
            // rename in which a cleanup in another process may remove the staging file; the rename
            // then fails, `finish` returns an error, and the old value is untouched.
            if let Some(file) = self.file.take() {
                let std_file = file.into_std().await;
                if let Err(e) = std_file.unlock() {
                    drop(std_file);
                    self.discard();
                    return Err(io("release the staging lock", e));
                }
            }
            #[cfg(feature = "failpoint")]
            failpoint_pause_before_publish();
            match rename_retrying(staged, self.target.clone()).await {
                Ok(()) => {
                    self.staged = None;
                    self.file = None;
                    match self.sync_root.take() {
                        Some(root) => sync_dirs_up_to(root, self.target.clone()).await,
                        None => Ok(()),
                    }
                }
                Err(e) => {
                    self.discard();
                    Err(io("rename the staging file onto the key", e))
                }
            }
        })
    }

    fn abort(mut self: Box<Self>) -> BoxFuture<'static, Result<(), BlobError>> {
        Box::pin(async move {
            self.discard();
            Ok(())
        })
    }
}

impl Drop for HandSink {
    /// A dropped, unfinished sink removes its own staging; no runtime is needed.
    fn drop(&mut self) {
        self.discard();
    }
}

/// Test-only failpoint (feature `failpoint`, off by default): when `PERSISTANT_FAILPOINT_FINISH` is
/// set, `finish` prints `paused` and blocks here, staging complete and unpublished, so a test can kill
/// the process at exactly this point (docs/DESIGN-BLOB-STREAMS.md section 4, crash test 4b).
#[cfg(feature = "failpoint")]
fn failpoint_pause_before_publish() {
    if std::env::var_os("PERSISTANT_FAILPOINT_FINISH").is_some() {
        println!("paused");
        let _ = std::io::Write::flush(&mut std::io::stdout());
        std::thread::sleep(std::time::Duration::from_secs(120));
    }
}

/// `fsync` each directory above `path`, from its parent up to and including `root`. All of them,
/// not only the parent: any may have just been made, by this call or a concurrent one. One that is
/// not there (a delete of a key that never was) is passed over.
async fn sync_dirs_up_to(root: PathBuf, path: PathBuf) -> Result<(), BlobError> {
    tokio::task::spawn_blocking(move || {
        for dir in path.ancestors().skip(1) {
            if !dir.starts_with(&root) {
                break;
            }
            match open_dir_to_sync(dir).and_then(|d| d.sync_all()) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(fs_error("sync the key's directory", e)),
            }
        }
        Ok(())
    })
    .await
    .map_err(|e| BlobError::Backend(format!("sync the key's directory: {e}")))?
}

/// A handle to `dir` that `sync_all` can flush.
#[cfg(not(windows))]
fn open_dir_to_sync(dir: &Path) -> std::io::Result<std::fs::File> {
    std::fs::File::open(dir)
}

/// A handle to `dir` that `sync_all` can flush: Windows opens a directory only with
/// `FILE_FLAG_BACKUP_SEMANTICS`, and `FlushFileBuffers` needs write access.
#[cfg(windows)]
fn open_dir_to_sync(dir: &Path) -> std::io::Result<std::fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
    std::fs::OpenOptions::new()
        .write(true)
        .custom_flags(FILE_FLAG_BACKUP_SEMANTICS)
        .open(dir)
}

/// `rename`, retried for a short while on `PermissionDenied`. On Windows a rename onto a key a
/// reader has open (or that an indexer or scanner touches at that instant) can fail with a sharing
/// violation that clears within milliseconds; any other error, and the last one, is returned.
async fn rename_retrying(from: PathBuf, to: PathBuf) -> std::io::Result<()> {
    tokio::task::spawn_blocking(move || {
        let mut attempt = 0;
        loop {
            match std::fs::rename(&from, &to) {
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied && attempt < 50 => {
                    attempt += 1;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                other => return other,
            }
        }
    })
    .await
    .map_err(std::io::Error::other)?
}

/// Remove staging files in `scratch` whose writer is gone: a `.part` file is removed only if its
/// lock can be taken, so a live sink in this or another process keeps its file. Errors are left
/// alone (the directory may not exist yet; a file may belong to a writer that is finishing).
fn clean_staging(scratch: &Path) {
    let Ok(dir) = std::fs::read_dir(scratch) else {
        return;
    };
    for entry in dir.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some(&STAGING_SUFFIX[1..]) {
            continue;
        }
        let Ok(file) = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(&path)
        else {
            continue;
        };
        if file.try_lock().is_ok() {
            drop(file);
            let _ = std::fs::remove_file(&path);
        }
    }
}

/// Exclusive create for `fs` with a scratch directory: write the whole value to a new file in the
/// scratch directory, then `hard_link` it to the target. The link is atomic and fails if the target
/// exists, so exactly one of several creators succeeds, and the value is complete the moment the
/// key exists. The scratch directory must be on the same filesystem as the root and the filesystem
/// must support hard links; where it does not, the answer is an error, never a silent fallback to
/// check-then-write, so the conformance run records the leaf off.
async fn create_by_hard_link(
    root: &Path,
    scratch: &Path,
    key: &str,
    bytes: &[u8],
    mode: FileMode,
) -> Result<bool, BlobError> {
    use tokio::io::AsyncWriteExt;
    let io = fs_error;
    let target = key_path(root, key, "create_exclusive")?;
    if let Some(parent) = target.parent() {
        mode.create_dir_all(parent)
            .map_err(|e| io("create the key's directory", e))?;
    }
    mode.create_dir_all(scratch)
        .map_err(|e| io("create the scratch directory", e))?;
    let temp = scratch.join(format!(
        ".persistant-create-{}-{}",
        std::process::id(),
        SCRATCH_SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let written = async {
        let mut f = tokio::fs::File::from_std(mode.create_new(&temp)?);
        f.write_all(bytes).await?;
        f.sync_all().await
    }
    .await;
    if let Err(e) = written {
        let _ = tokio::fs::remove_file(&temp).await;
        return Err(io("write the scratch file", e));
    }
    let linked = tokio::fs::hard_link(&temp, &target).await;
    let _ = tokio::fs::remove_file(&temp).await;
    match linked {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
        Err(e) if e.kind() == std::io::ErrorKind::Unsupported => Err(BlobError::Unsupported(
            format!("create_exclusive needs hard links on the root's filesystem: {e}"),
        )),
        Err(e) => Err(io("link the scratch file to the key", e)),
    }
}

#[cfg(test)]
mod error_kind_tests {
    use super::*;

    #[test]
    fn a_filesystem_shaped_opendal_error_keeps_its_kind() {
        let behind = opendal::Error::new(ErrorKind::Unexpected, "x")
            .set_source(std::io::Error::from(std::io::ErrorKind::IsADirectory));
        assert_eq!(
            backend(behind).io_kind(),
            Some(std::io::ErrorKind::IsADirectory)
        );
        use std::io::ErrorKind as Io;
        for (from, to) in [
            (ErrorKind::NotFound, Some(Io::NotFound)),
            (ErrorKind::PermissionDenied, Some(Io::PermissionDenied)),
            (ErrorKind::IsADirectory, Some(Io::IsADirectory)),
            (ErrorKind::NotADirectory, Some(Io::NotADirectory)),
            (ErrorKind::AlreadyExists, Some(Io::AlreadyExists)),
            (ErrorKind::Unexpected, None),
        ] {
            assert_eq!(
                backend(opendal::Error::new(from, "x")).io_kind(),
                to,
                "{from:?}"
            );
        }
    }
}
