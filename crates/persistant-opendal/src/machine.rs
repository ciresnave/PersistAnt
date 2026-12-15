// SPDX-License-Identifier: MIT OR Apache-2.0
//! The matrix rows of the **machine** (power-loss) test of `blob.durable` (ROADMAP row 4,
//! `scripts/machine-durability/`).
//!
//! The test cuts the power of a Hyper-V guest, so it cannot run in the hosted-Linux job that
//! regenerates `matrix/opendal.tsv`; its rows live in their own file, `matrix/opendal-machine.tsv`,
//! written from one run's measurements by `machine_vm_blob row` (this function; the run id goes in the file's
//! header, never in a row, so two runs that agree give the same rows) and compared by the
//! `machine-durability` workflow. The rule for a row is the one every `on` row follows
//! ([`Verdict::into_row`]): it needs both controls. Here that is the synced std write holding every
//! cycle (positive) and the unsynced one losing in at least one cycle (known-bad).
//!
//! What a row does **not** say, and must not be read to say (in the row's `note`): the physical
//! disk's volatile cache and the host's power, other operating systems and filesystems (NTFS), torn
//! sector writes, and remote object stores.

use persistant_core::{CapabilityId, Config, Controls, Reason, Row, Verdict};

/// What one run measured for one OpenDAL `fs` configuration, and for the two controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Measured {
    /// `opendal-fs` (no scratch directory), `opendal-fs-atomic` (`atomic_write_dir` set) or
    /// `opendal-fs-create` (also `sync_directories()`, measured with `create_exclusive`), and
    /// `opendal-fs-sync-write`, `opendal-fs-sync-replace`, `opendal-fs-sync-delete` and
    /// `opendal-fs-sync-append` (the same, measured with `write`, `replace_atomic`, `delete` and
    /// `append`), and `opendal-fs-sync-kv` (the key-value store over it, measured with `put`).
    pub backend: String,
    /// Power-cut cycles run on this backend.
    pub cycles: u32,
    /// Cycles in which every acknowledged file was present with its value.
    pub held: u32,
    /// Cycles that could not be read (the checker errored): they measure nothing.
    pub errors: u32,
    /// Files acknowledged per cycle that the check read back.
    pub acked: u32,
    /// The synced std write (positive control): cycles run and cycles that held.
    pub synced_cycles: u32,
    /// Synced-write cycles in which every file was present.
    pub synced_held: u32,
    /// The unsynced std write (known-bad control): cycles run and cycles that lost files.
    pub unsynced_cycles: u32,
    /// Unsynced-write cycles in which files were lost.
    pub unsynced_lost: u32,
}

/// The filesystem of the guest the rows are measured in: the Linux guest's ext4, the Windows guest's
/// NTFS. The guest binary is built for its guest, so the build target says which it is.
const GUEST_FS: &str = if cfg!(windows) { "ntfs" } else { "ext4" };

/// The limits that stay UNVERIFIED, written into every row (`docs/DESIGN-DURABILITY-MACHINE.md` 4).
pub const LIMITS: &str = if cfg!(windows) {
    "guest power loss on NTFS (Windows Server 2025) under Hyper-V; UNVERIFIED: the physical disk's volatile cache and host power loss, other filesystems (ext4 has its own rows), torn sector writes, remote object stores"
} else {
    "guest power loss on ext4 under Hyper-V; UNVERIFIED: the physical disk's volatile cache and host power loss, NTFS and other filesystems, torn sector writes, remote object stores"
};

/// The row for one measured backend (`blob.durable`, or `kv.durability.machine` for
/// `opendal-fs-sync-kv`), or `None` when nothing was measured (no cycle ran, or one
/// could not be read: an error is not a loss, so no claim either way).
///
/// All cycles held and both controls as required: `on`. A lost file: `no`, `wrong`. All cycles held
/// but a control did not behave: `no`, `untested` (the harness proved nothing).
pub fn blob_durable_row(m: &Measured, version: &str) -> Option<Row> {
    if m.cycles == 0 || m.errors > 0 {
        return None;
    }
    let (atomic, sync_directories) = match m.backend.as_str() {
        "opendal-fs" => ("unset", None),
        "opendal-fs-atomic" => ("set", None),
        "opendal-fs-create" => ("set", Some("create_exclusive")),
        "opendal-fs-sync-write" => ("set", Some("write")),
        "opendal-fs-sync-replace" => ("set", Some("replace_atomic")),
        "opendal-fs-sync-delete" => ("set", Some("delete")),
        "opendal-fs-sync-append" => ("set", Some("append")),
        "opendal-fs-sync-kv" => ("set", Some("put")),
        _ => return None,
    };
    let controls = Controls {
        positive_passed: m.synced_cycles > 0 && m.synced_held == m.synced_cycles,
        known_bad_failed: m.unsynced_cycles > 0 && m.unsynced_lost > 0,
    };
    let verdict = if m.held == m.cycles {
        Verdict::Exact
    } else {
        Verdict::Wrong
    };
    // The key-value store's claim has its own id; every other backend measures the blob's.
    let (test, id) = if m.backend == "opendal-fs-sync-kv" {
        ("machine::kv.durability.machine", "kv.durability.machine")
    } else {
        ("machine::blob.durable", "blob.durable")
    };
    let metadata = Config::new()
        .with("arch", std::env::consts::ARCH)
        .with("os", std::env::consts::OS)
        .with("test", test)
        .with("kill", "power_cut")
        .with("host", "hyperv")
        .with("fs", GUEST_FS)
        .with("cycles", m.cycles.to_string())
        .with("held", m.held.to_string())
        .with("acked", m.acked.to_string());
    let id = CapabilityId::new(id).expect("valid id");
    let mut config = Config::new().with("atomic_write_dir", atomic);
    if let Some(op) = sync_directories {
        // What was cut: one operation, on keys in new subdirectories.
        config = config.with("sync_directories", "on").with("op", op);
    }
    let mut row = match verdict.into_row(
        id.clone(),
        &m.backend,
        version,
        config.clone(),
        metadata.clone(),
        controls,
    ) {
        Ok(r) => r,
        Err(_) => Row {
            subject_kind: "capability".to_string(),
            subject: id,
            backend: m.backend.clone(),
            version: version.to_string(),
            config,
            enabled: false,
            reason: Some(Reason::Untested),
            metadata,
            note: format!("controls did not hold: {controls:?}"),
            extra: Default::default(),
        },
    };
    if row.note.is_empty() {
        row.note = LIMITS.to_string();
    }
    Some(row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good(backend: &str) -> Measured {
        Measured {
            backend: backend.to_string(),
            cycles: 3,
            held: 3,
            errors: 0,
            acked: 300,
            synced_cycles: 3,
            synced_held: 3,
            unsynced_cycles: 3,
            unsynced_lost: 3,
        }
    }

    #[test]
    fn every_cycle_held_with_both_controls_is_on() {
        let r = blob_durable_row(&good("opendal-fs"), "0.59.5").unwrap();
        assert!(r.enabled && r.reason.is_none());
        assert_eq!(r.config.get("atomic_write_dir"), Some("unset"));
        assert!(r.note.contains("UNVERIFIED"));
        let r = blob_durable_row(&good("opendal-fs-atomic"), "0.59.5").unwrap();
        assert_eq!(r.config.get("atomic_write_dir"), Some("set"));
    }

    #[test]
    fn the_create_row_names_the_option_and_the_operation_it_measured() {
        let r = blob_durable_row(&good("opendal-fs-create"), "0.59.5").unwrap();
        assert!(r.enabled);
        assert_eq!(r.config.get("atomic_write_dir"), Some("set"));
        assert_eq!(r.config.get("sync_directories"), Some("on"));
        assert_eq!(r.config.get("op"), Some("create_exclusive"));
        // The `write` rows keep the config they already have in the checked-in matrix.
        let r = blob_durable_row(&good("opendal-fs-atomic"), "0.59.5").unwrap();
        assert_eq!(r.config.get("sync_directories"), None);
        assert_eq!(r.config.get("op"), None);
    }

    #[test]
    fn each_synced_operation_has_its_own_row() {
        for (backend, op) in [
            ("opendal-fs-sync-write", "write"),
            ("opendal-fs-sync-replace", "replace_atomic"),
            ("opendal-fs-sync-delete", "delete"),
            ("opendal-fs-sync-append", "append"),
        ] {
            let r = blob_durable_row(&good(backend), "0.59.5").unwrap();
            assert!(r.enabled, "{backend}");
            assert_eq!(r.backend, backend);
            assert_eq!(r.config.get("sync_directories"), Some("on"));
            assert_eq!(r.config.get("op"), Some(op), "{backend}");
        }
        // Control: a lost cycle on one operation is off as wrong, whatever the others did.
        let m = Measured {
            held: 2,
            ..good("opendal-fs-sync-delete")
        };
        let r = blob_durable_row(&m, "0.59.5").unwrap();
        assert!(!r.enabled);
        assert_eq!(r.reason, Some(Reason::Wrong));
    }

    #[test]
    fn the_key_value_run_claims_the_key_value_id_and_no_other() {
        let r = blob_durable_row(&good("opendal-fs-sync-kv"), "0.59.5").unwrap();
        assert!(r.enabled);
        assert_eq!(r.subject.to_string(), "kv.durability.machine");
        assert_eq!(r.config.get("sync_directories"), Some("on"));
        assert_eq!(r.config.get("op"), Some("put"));
        assert_eq!(
            r.metadata.get("test"),
            Some("machine::kv.durability.machine")
        );
        // The control: a blob run keeps the blob id.
        let r = blob_durable_row(&good("opendal-fs-sync-write"), "0.59.5").unwrap();
        assert_eq!(r.subject.to_string(), "blob.durable");
    }

    #[test]
    fn a_row_names_the_filesystem_of_the_guest_it_was_measured_in() {
        let r = blob_durable_row(&good("opendal-fs"), "0.59.5").unwrap();
        let fs = if cfg!(windows) { "ntfs" } else { "ext4" };
        assert_eq!(r.metadata.get("fs"), Some(fs));
        let measured = r.note.split("UNVERIFIED").next().unwrap().to_lowercase();
        assert!(measured.contains(&format!("on {fs}")), "{}", r.note);
        // It must not list the filesystem it was measured on as unverified.
        let unverified = r.note.split("UNVERIFIED").nth(1).unwrap();
        assert!(
            !unverified
                .to_lowercase()
                .contains(&format!("{fs} and other"))
        );
    }

    #[test]
    fn one_lost_cycle_is_off_as_wrong() {
        let m = Measured {
            held: 2,
            ..good("opendal-fs")
        };
        let r = blob_durable_row(&m, "0.59.5").unwrap();
        assert!(!r.enabled);
        assert_eq!(r.reason, Some(Reason::Wrong));
    }

    #[test]
    fn a_harness_that_could_not_lose_proves_nothing() {
        // The known-bad control lost nothing: HELD means nothing.
        let m = Measured {
            unsynced_lost: 0,
            ..good("opendal-fs")
        };
        let r = blob_durable_row(&m, "0.59.5").unwrap();
        assert!(!r.enabled);
        assert_eq!(r.reason, Some(Reason::Untested));
        // The positive control lost a file: the harness itself is broken.
        let m = Measured {
            synced_held: 2,
            ..good("opendal-fs")
        };
        let r = blob_durable_row(&m, "0.59.5").unwrap();
        assert_eq!(r.reason, Some(Reason::Untested));
    }

    #[test]
    fn nothing_measured_is_no_row() {
        let m = Measured {
            errors: 1,
            held: 2,
            ..good("opendal-fs")
        };
        assert!(blob_durable_row(&m, "0.59.5").is_none());
        let m = Measured {
            cycles: 0,
            held: 0,
            ..good("opendal-fs")
        };
        assert!(blob_durable_row(&m, "0.59.5").is_none());
        assert!(blob_durable_row(&good("std-synced"), "0.59.5").is_none());
    }
}
