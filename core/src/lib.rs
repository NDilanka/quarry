//! Quarry core: vault I/O, index, search, and reconciliation.
//!
//! This crate has NO GUI dependency and no dependency on `tauri`. That is
//! deliberate and enforced in CI: everything here is unit-testable with
//! `cargo test` alone, which is what makes it safe to implement one file at a
//! time in isolation.
//!
//! # Architecture in one paragraph
//!
//! Markdown files with YAML frontmatter, in a user-chosen vault directory, are
//! the source of truth. A SQLite database in the OS app-data directory is a
//! disposable, fully-rebuildable index over them. The database NEVER lives
//! inside the vault, because vaults live in Dropbox/iCloud/Syncthing folders
//! and SQLite in a cloud-synced folder is a documented corruption vector.

#![forbid(unsafe_code)]

pub mod config;
#[cfg(feature = "semantic")]
pub mod embed;
pub mod error;
pub mod frontmatter;
pub mod ids;
pub mod index;
pub mod ops;
pub mod reconcile;
pub mod search;
pub mod types;
pub mod vault;
pub mod watcher;

pub use error::{QuarryError, Result};
pub use types::*;
