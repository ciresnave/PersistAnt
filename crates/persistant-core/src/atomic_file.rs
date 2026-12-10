// SPDX-License-Identifier: MIT OR Apache-2.0
//! Replace a file's contents in one step, synchronously, with `std` only.
//!
//! The bytes go to a new temporary file beside the target, are synced, and the temporary file is
//! renamed onto the target: a reader sees the old contents or the new, never a mixture. The
//! temporary name is unique per call, so writers of one path (or of `x.json` and `x.bin`) do not
//! collide; the last rename wins.
//!
//! What this does not do:
//!
//! - The target's permissions, owner and links are not carried over: the result is a new file.
//!   A symbolic link at the target is replaced, not followed.
//! - A process killed between creating the temporary file and renaming it leaves that file behind
//!   (`.<name>.<pid>-<seq>-<time>.tmp`). A call that returns an error removes its own.
//! - It is not a certified durability capability. On Unix the directory is synced after the
//!   rename; if that sync fails the error is returned although the new contents are in place.

use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Replace `target` with `bytes`; the new file has the permissions the process gives a new file.
/// The target need not exist; its directory must.
pub fn replace(target: &Path, bytes: &[u8]) -> io::Result<()> {
    publish(target, bytes, |temp| {
        OpenOptions::new().write(true).create_new(true).open(temp)
    })
}

/// [`replace`], with the new file readable and writable by its creator only
/// (see [`crate::owner_only`]).
pub fn replace_owner_only(target: &Path, bytes: &[u8]) -> io::Result<()> {
    publish(target, bytes, crate::owner_only::create_new)
}

fn publish(
    target: &Path,
    bytes: &[u8],
    create: impl FnOnce(&Path) -> io::Result<File>,
) -> io::Result<()> {
    let temp = temp_path(target)?;
    let mut file = create(&temp)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    // Closed before the rename: Windows refuses to rename some open files.
    drop(file);
    if let Err(e) = written.and_then(|()| rename_retrying(&temp, target)) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    #[cfg(unix)]
    {
        let dir = match target.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        File::open(dir)?.sync_all()?;
    }
    Ok(())
}

fn temp_path(target: &Path) -> io::Result<PathBuf> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let Some(name) = target.file_name() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "the target path names no file",
        ));
    };
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut temp = std::ffi::OsString::from(".");
    temp.push(name);
    temp.push(format!(
        ".{}-{}-{nanos:x}.tmp",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    Ok(target.with_file_name(temp))
}

/// `rename`, retried for about half a second on `PermissionDenied`: on Windows a rename onto a
/// file that a reader, indexer or scanner has open at that instant fails and then clears.
fn rename_retrying(from: &Path, to: &Path) -> io::Result<()> {
    let mut attempt = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied && attempt < 50 => {
                attempt += 1;
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            other => return other,
        }
    }
}
