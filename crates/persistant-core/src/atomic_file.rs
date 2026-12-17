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

#[cfg(all(test, windows))]
mod tests {
    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::{Duration, Instant};

    /// Hold `path` open with no sharing for `hold`, so a rename onto it is refused.
    fn hold(path: &Path, hold: Duration) -> std::thread::JoinHandle<()> {
        let f = std::fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(path)
            .unwrap();
        std::thread::spawn(move || {
            std::thread::sleep(hold);
            drop(f);
        })
    }

    fn pair(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("pa-rename-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (from, to) = (dir.join("from"), dir.join("to"));
        std::fs::write(&from, b"new").unwrap();
        std::fs::write(&to, b"old").unwrap();
        (dir, from, to)
    }

    #[test]
    fn a_rename_refused_for_a_moment_is_retried_until_it_clears() {
        let (dir, from, to) = pair("clears");
        let holder = hold(&to, Duration::from_millis(200));
        let started = Instant::now();
        rename_retrying(&from, &to).unwrap();
        assert!(started.elapsed() >= Duration::from_millis(100), "it waited");
        holder.join().unwrap();
        assert_eq!(std::fs::read(&to).unwrap(), b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_rename_refused_for_good_gives_up_with_the_error_after_about_half_a_second() {
        let (dir, from, to) = pair("gives-up");
        let holder = hold(&to, Duration::from_millis(1500));
        let started = Instant::now();
        let err = rename_retrying(&from, &to).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(
            started.elapsed() >= Duration::from_millis(400),
            "it retried"
        );
        holder.join().unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn another_error_is_not_retried() {
        let (dir, from, _) = pair("other");
        let started = Instant::now();
        let err = rename_retrying(&dir.join("missing"), &from.with_file_name("t")).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::NotFound);
        assert!(started.elapsed() < Duration::from_millis(300), "no retry");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
