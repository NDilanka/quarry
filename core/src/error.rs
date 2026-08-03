//! The single error type for all of `quarry-core`.
//!
//! CONTRACT: every fallible function in this crate returns [`Result<T>`].
//! Do not introduce module-local error types.

use std::path::PathBuf;

/// Crate-wide result alias.
pub type Result<T> = std::result::Result<T, QuarryError>;

#[derive(Debug, thiserror::Error)]
pub enum QuarryError {
    #[error("io error at {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    /// A note file could not be parsed (missing frontmatter, bad YAML, bad field type).
    #[error("malformed note at {path}: {reason}")]
    MalformedNote { path: PathBuf, reason: String },

    /// The requested note id is not present in the index.
    #[error("note not found: {0}")]
    NoteNotFound(String),

    /// The vault path is missing, is not a directory, or is not initialized.
    #[error("invalid vault at {path}: {reason}")]
    InvalidVault { path: PathBuf, reason: String },

    /// The on-disk file changed between our read and our write. Caller must reload.
    #[error("write conflict at {path}: file changed on disk since it was read")]
    WriteConflict { path: PathBuf },

    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),

    #[error("yaml error: {0}")]
    Yaml(#[from] serde_yaml_ng::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("file watcher error: {0}")]
    Watch(String),

    /// A caller-supplied argument was invalid. Use for validation failures only.
    #[error("invalid argument: {0}")]
    InvalidArgument(String),
}

impl QuarryError {
    /// Helper for wrapping an [`std::io::Error`] with the path that caused it.
    /// CONTRACT: never construct `QuarryError::Io` directly; always use this.
    pub fn io(path: impl Into<PathBuf>, source: std::io::Error) -> Self {
        QuarryError::Io {
            path: path.into(),
            source,
        }
    }

    /// Helper for reporting an unparseable note.
    pub fn malformed(path: impl Into<PathBuf>, reason: impl Into<String>) -> Self {
        QuarryError::MalformedNote {
            path: path.into(),
            reason: reason.into(),
        }
    }
}
