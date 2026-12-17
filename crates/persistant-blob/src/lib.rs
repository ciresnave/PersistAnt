// SPDX-License-Identifier: MIT OR Apache-2.0
//! PersistAnt's blob kind: a trait, a reference backend, and the tests that decide capabilities.
//!
//! No driver is linked here (`docs/DESIGN-KINDS.md` §3 rule 1). A driver crate such as
//! `persistant-opendal` implements [`BlobBackend`]; [`conformance`] runs the contract tests against
//! it and returns matrix rows, each `on` only with both controls.
//!
//! The harness covers the leaves whose written contract it can decide: sequentially
//! (`blob.read`, `blob.write`, `blob.delete`, `blob.stat`, `blob.list`) and by sampled
//! concurrency (`blob.create_exclusive`, `blob.replace_atomic.concurrent_read`; the trial
//! parameters are recorded in the row). Leaves that need a crash or a power cut
//! (`blob.replace_atomic` as a whole, `blob.durable`) have **no test here yet**, so no row is
//! produced and they stay off.

#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

mod backend;
pub mod choose;
pub mod concurrency;
pub mod conformance;
pub mod contract;
pub mod ledger;
mod memory;
pub mod retention;
pub mod speed;
pub mod stats;
pub mod stream;
#[cfg(feature = "tracing")]
mod traced;

pub use backend::{BlobBackend, BlobError, BlobSink, BoxFuture, Entry, KeyLayout, Page};
pub use memory::{Defect, MemoryBlob};
#[cfg(feature = "tracing")]
pub use traced::Traced;
