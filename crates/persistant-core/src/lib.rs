// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's vocabulary and verification model. No I/O except [`owner_only`] (owner-only files), [`atomic_file`] (atomic replace) and [`Secret::resolve`] (reads an environment variable or a file); the one dependency is `capant`, which reads and writes the matrix file (and `windows-sys` on Windows).
//!
//! A **capability** is a boolean for one `(backend, version, config)`; it is off until an automated
//! test passed (`docs/DESIGN-KINDS.md` §2.1). This crate holds the pieces every kind shares:
//!
//! - [`CapabilityId`]: a validated string id, owned here, never changing meaning;
//! - [`Config`]: the `k=v;k=v` facts a gate can read at open;
//! - [`Row`] and [`Matrix`]: the recorded fact (§2.4) and the lookup the gate performs;
//! - [`Verdict`]: the four test outcomes, and the rule that an `on` row needs both controls;
//! - [`vocabulary::SEED`]: the seed ids with their written contracts (all off until tested).

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod adapter;
pub mod atomic_file;
pub mod bench;
pub mod choose;
mod config;
pub mod erased;
mod id;
mod matrix;
pub mod owner_only;
pub mod provider;
mod row;
mod secret;
pub mod telemetry;
mod verdict;
pub mod vocabulary;

pub use config::{Config, ConfigError};
pub use id::{CapabilityId, IdError};
pub use matrix::{Lookup, Matrix, capant_provider};
pub use row::{ParseError, Reason, Row};
pub use secret::{Redacted, Secret, SecretError, SecretSource};
pub use verdict::{Controls, ControlsNotRun, Verdict};

/// The crate version, as declared in the workspace manifest.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
