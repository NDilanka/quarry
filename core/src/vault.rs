//! Vault file I/O: the only module allowed to touch the user's notes on disk.
//!
//! THE TEN SYNC-SAFETY RULES apply here and are non-negotiable. The ones this
//! module owns:
//!  - all writes are temp-file-in-the-same-directory + fsync + atomic rename;
//!  - never blind-overwrite: compare mtime+size against what was read;
//!  - filenames carry a random suffix so simultaneous captures never collide;
//!  - attachments are content-addressed and write-once;
//!  - a read error is retryable, NEVER treated as a deletion (iCloud evicts
//!    files to dataless placeholders that materialize on access).

use crate::error::QuarryError;
use crate::frontmatter;
use crate::ids;
use crate::types::{ConflictFile, Note, VaultMeta, SCHEMA_VERSION};
use crate::Result;
use std::fs;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

/// A handle to an open vault directory.
#[derive(Debug, Clone)]
pub struct Vault {
    pub root: PathBuf,
}

/// What we recorded about a file when we read it, so a later write can detect
/// that a sync client changed it underneath us.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    pub mtime_ms: i64,
    pub size: u64,
}

/// The result of one full traversal of the vault's `notes/` directory.
#[derive(Debug, Clone, Default)]
pub struct VaultScan {
    /// (vault-relative forward-slashed path, stamp) for every `.md` note,
    /// excluding sync-conflict artifacts. Sorted by path for determinism.
    pub notes: Vec<(String, FileStamp)>,
    /// Sync-conflict artifacts found during the same walk.
    pub conflicts: Vec<ConflictFile>,
}

impl Vault {
    /// Open an existing vault. Errors if `root` is missing, is not a directory,
    /// is Quarry's own `.quarry` metadata folder, or has no `.quarry/vault.json`.
    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        if !root.exists() {
            return Err(QuarryError::InvalidVault {
                path: root,
                reason: "path does not exist".to_string(),
            });
        }
        if !root.is_dir() {
            return Err(QuarryError::InvalidVault {
                path: root,
                reason: "not a directory".to_string(),
            });
        }
        reject_metadata_folder(&root)?;
        let meta_path = root.join(".quarry").join("vault.json");
        if !meta_path.is_file() {
            return Err(QuarryError::InvalidVault {
                path: root,
                reason: "not a quarry vault (missing .quarry/vault.json)".to_string(),
            });
        }
        Ok(Self { root })
    }

    /// Create `notes/`, `attachments/`, `.quarry/`, and write `vault.json` ONCE.
    /// Idempotent: opening an already-initialized vault must not rewrite
    /// `vault.json` — rewriting it in a synced folder guarantees conflicts.
    ///
    /// Refuses to create anything inside a `.quarry` metadata folder; see
    /// [`reject_metadata_folder`].
    pub fn init(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        reject_metadata_folder(&root)?;
        for dir in ["notes", "attachments", ".quarry", ".quarry/archive"] {
            let d = root.join(dir);
            fs::create_dir_all(&d).map_err(|e| QuarryError::io(&d, e))?;
        }
        let meta_path = root.join(".quarry").join("vault.json");
        if !meta_path.exists() {
            let meta = VaultMeta {
                vault_id: ids::new_note_id(),
                schema_version: SCHEMA_VERSION,
            };
            let json = serde_json::to_string_pretty(&meta)?;
            atomic_write(&meta_path, json.as_bytes())?;
        }
        Self::open(&root)
    }

    pub fn meta(&self) -> Result<VaultMeta> {
        let path = self.root.join(".quarry").join("vault.json");
        let raw = fs::read_to_string(&path).map_err(|e| QuarryError::io(&path, e))?;
        Ok(serde_json::from_str(&raw)?)
    }

    /// Absolute path for a vault-relative path. Rejects `..` traversal and
    /// absolute inputs with `InvalidArgument`.
    pub fn abs(&self, rel: &str) -> Result<PathBuf> {
        let rel_path = Path::new(rel);
        if rel_path.is_absolute() {
            return Err(QuarryError::InvalidArgument(format!(
                "absolute path not allowed in vault: {rel}"
            )));
        }
        if rel_path
            .components()
            .any(|c| matches!(c, Component::RootDir | Component::Prefix(_)))
        {
            return Err(QuarryError::InvalidArgument(format!(
                "absolute path not allowed in vault: {rel}"
            )));
        }
        if rel.split(['/', '\\']).any(|seg| seg == "..") {
            return Err(QuarryError::InvalidArgument(format!(
                "path traversal is not allowed in vault: {rel}"
            )));
        }
        Ok(self.root.join(rel))
    }

    /// Read and parse one note, returning its stamp for a later safe write.
    pub fn read_note(&self, rel: &str) -> Result<(Note, FileStamp)> {
        let abs = self.abs(rel)?;
        let mut f = fs::File::open(&abs).map_err(|e| QuarryError::io(&abs, e))?;
        let meta = f.metadata().map_err(|e| QuarryError::io(&abs, e))?;
        let mut raw = Vec::new();
        f.read_to_end(&mut raw)
            .map_err(|e| QuarryError::io(&abs, e))?;
        let text =
            String::from_utf8(raw).map_err(|_| QuarryError::malformed(&abs, "not valid UTF-8"))?;
        let note = frontmatter::parse_note(&text, rel, &abs)?;
        let stamp = stamp_from_meta(&meta, &abs)?;
        Ok((note, stamp))
    }

    /// Write a new note. Errors if the target already exists.
    pub fn create_note(&self, note: &Note) -> Result<FileStamp> {
        let abs = self.abs(&note.rel_path)?;
        if abs.exists() {
            return Err(QuarryError::InvalidArgument(format!(
                "note already exists: {}",
                note.rel_path
            )));
        }
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent).map_err(|e| QuarryError::io(parent, e))?;
        }
        let contents = frontmatter::serialize(&note.frontmatter, &note.body)?;
        atomic_write(&abs, contents.as_bytes())?;
        self.stamp(&note.rel_path)
    }

    /// Overwrite an existing note, but only if the on-disk stamp still matches
    /// `expected`. Returns [`crate::QuarryError::WriteConflict`] otherwise —
    /// the caller must reload and merge, never force.
    pub fn write_note(&self, note: &Note, expected: FileStamp) -> Result<FileStamp> {
        let abs = self.abs(&note.rel_path)?;
        let current = self.stamp(&note.rel_path)?;
        if current != expected {
            return Err(QuarryError::WriteConflict { path: abs });
        }
        let contents = frontmatter::serialize(&note.frontmatter, &note.body)?;
        atomic_write(&abs, contents.as_bytes())?;
        self.stamp(&note.rel_path)
    }

    /// Move a note to `.quarry/archive/`. Quarry never hard-deletes user text.
    pub fn archive_note(&self, rel: &str) -> Result<String> {
        let abs = self.abs(rel)?;
        let archive_dir = self.root.join(".quarry").join("archive");
        fs::create_dir_all(&archive_dir).map_err(|e| QuarryError::io(&archive_dir, e))?;
        let file_name = abs
            .file_name()
            .ok_or_else(|| QuarryError::InvalidArgument(format!("invalid note path: {rel}")))?;

        let mut dest = archive_dir.join(file_name);
        if dest.exists() {
            let name = file_name.to_string_lossy();
            let (stem, ext) = match name.rfind('.') {
                Some(i) => (&name[..i], &name[i..]),
                None => (name.as_ref(), ""),
            };
            for _ in 0..16 {
                let hex4: u16 = rand::random();
                dest = archive_dir.join(format!("{stem}-{hex4:04x}{ext}"));
                if !dest.exists() {
                    break;
                }
            }
        }

        fs::rename(&abs, &dest).map_err(|e| QuarryError::io(&abs, e))?;

        let rel_path = dest
            .strip_prefix(&self.root)
            .map_err(|e| QuarryError::io(&self.root, std::io::Error::other(e)))?;
        Ok(rel_path.to_string_lossy().replace('\\', "/"))
    }

    /// Store attachment bytes content-addressed under `attachments/`. Returns
    /// the vault-relative path. If the file already exists the bytes are
    /// identical by construction, so this is a no-op and NOT an error.
    pub fn put_attachment(&self, bytes: &[u8], ext: &str) -> Result<String> {
        let rel = ids::attachment_path(bytes, ext, &ids::now_rfc3339());
        let abs = self.abs(&rel)?;
        if abs.exists() {
            return Ok(rel);
        }
        if let Some(parent) = abs.parent() {
            fs::create_dir_all(parent).map_err(|e| QuarryError::io(parent, e))?;
        }
        atomic_write(&abs, bytes)?;
        Ok(rel)
    }

    /// Every `notes/**/*.md`, vault-relative and forward-slashed, excluding
    /// sync-conflict files and anything under `.quarry/`.
    pub fn list_note_paths(&self) -> Result<Vec<String>> {
        let notes_dir = self.root.join("notes");
        let mut out = Vec::new();
        for entry in walkdir::WalkDir::new(&notes_dir).follow_links(false) {
            let entry = entry.map_err(|e| QuarryError::io(&notes_dir, e.into()))?;
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if !name.ends_with(".md") || is_conflict_filename(&name) {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&self.root)
                .map_err(|e| QuarryError::io(&self.root, std::io::Error::other(e)))?;
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
        out.sort();
        Ok(out)
    }

    /// Detect sync-client conflict artifacts:
    /// `*.sync-conflict-*` (Syncthing), `*(conflicted copy*` (Dropbox),
    /// `* 2.md` (iCloud), `*(1).md` (OneDrive/generic).
    ///
    /// CONTRACT: these are NEVER indexed as ordinary new notes. They surface in
    /// the Conflicts view so the user can resolve them deliberately.
    pub fn find_conflicts(&self) -> Result<Vec<ConflictFile>> {
        let notes_dir = self.root.join("notes");
        let mut out = Vec::new();
        for entry in walkdir::WalkDir::new(&notes_dir).follow_links(false) {
            let entry = entry.map_err(|e| QuarryError::io(&notes_dir, e.into()))?;
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if !is_conflict_filename(&name) {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&self.root)
                .map_err(|e| QuarryError::io(&self.root, std::io::Error::other(e)))?;
            let rel = rel.to_string_lossy().replace('\\', "/");
            let original = conflict_original(&rel, &name);
            out.push(ConflictFile {
                rel_path: rel,
                original_rel_path: original,
            });
        }
        out.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        Ok(out)
    }

    pub fn stamp(&self, rel: &str) -> Result<FileStamp> {
        let abs = self.abs(rel)?;
        let meta = fs::metadata(&abs).map_err(|e| QuarryError::io(&abs, e))?;
        stamp_from_meta(&meta, &abs)
    }

    /// One directory traversal returning everything a reconcile pass needs:
    /// note paths WITH their stamps, plus any sync-conflict artifacts.
    ///
    /// This exists because calling `list_note_paths()`, then `stamp()` per
    /// note, then `find_conflicts()` walks the tree three times and issues one
    /// redundant metadata syscall per note. A full scan runs on every window
    /// focus, so that cost is paid constantly.
    pub fn scan(&self) -> Result<VaultScan> {
        let notes_dir = self.root.join("notes");
        let mut out = VaultScan::default();
        for entry in walkdir::WalkDir::new(&notes_dir).follow_links(false) {
            let entry = entry.map_err(|e| QuarryError::io(&notes_dir, e.into()))?;
            if entry
                .path()
                .components()
                .any(|c| c.as_os_str() == ".quarry")
            {
                continue;
            }
            if !entry.file_type().is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy();
            if !name.ends_with(".md") {
                continue;
            }
            let rel = entry
                .path()
                .strip_prefix(&self.root)
                .map_err(|e| QuarryError::io(&self.root, std::io::Error::other(e)))?;
            let rel = rel.to_string_lossy().replace('\\', "/");
            if is_conflict_filename(&name) {
                let original = conflict_original(&rel, &name);
                out.conflicts.push(ConflictFile {
                    rel_path: rel,
                    original_rel_path: original,
                });
            } else {
                let meta = entry
                    .metadata()
                    .map_err(|e| QuarryError::io(&rel, e.into()))?;
                let stamp = stamp_from_meta(&meta, Path::new(&rel))?;
                out.notes.push((rel, stamp));
            }
        }
        out.notes.sort_by(|a, b| a.0.cmp(&b.0));
        out.conflicts.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
        Ok(out)
    }
}

/// Refuse a path that is Quarry's own metadata folder rather than a vault root.
///
/// The folder picker shows `.quarry` as an ordinary directory. A user who picks
/// it gets a SECOND vault created inside the first one's metadata, and their
/// real notes silently disappear from the app. So reject, and name the folder
/// they should have picked — never silently redirect to the parent, because
/// quietly using a folder other than the one they chose is its own surprise.
///
/// The shapes are distinguishable: a vault root holds `.quarry/vault.json` one
/// level down, a metadata folder holds `vault.json` directly.
fn reject_metadata_folder(root: &Path) -> Result<()> {
    let named_quarry = root.file_name().is_some_and(|n| n == ".quarry");
    let holds_vault_json = root.join("vault.json").is_file();
    if !named_quarry && !holds_vault_json {
        return Ok(());
    }
    let parent = root
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "the folder that contains it".to_string());
    Err(QuarryError::InvalidVault {
        path: root.to_path_buf(),
        reason: format!(
            "{} is Quarry's own metadata folder. Choose its parent instead: {parent}",
            root.display()
        ),
    })
}

/// True if this filename looks like a sync-client conflict artifact.
pub fn is_conflict_filename(name: &str) -> bool {
    if name.contains(".sync-conflict-") {
        return true;
    }
    if name.contains("(conflicted copy") {
        return true;
    }
    let Some(base) = name.strip_suffix(".md") else {
        return false;
    };
    if let Some((_, num)) = base.rsplit_once(' ') {
        if !num.is_empty() && num.len() <= 2 && num.bytes().all(|b| b.is_ascii_digit()) {
            return true;
        }
    }
    if base.ends_with(')') {
        if let Some(open) = base.rfind('(') {
            let inner = &base[open + 1..base.len() - 1];
            if !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

/// Atomic write primitive: temp file in the SAME directory, fsync, rename.
/// A cross-directory rename is not atomic and cloud clients observe the
/// partial file — so the temp file must be a sibling of the target.
pub fn atomic_write(path: &Path, contents: &[u8]) -> Result<()> {
    let dir = path.parent().ok_or_else(|| {
        QuarryError::InvalidArgument(format!("no parent directory for {}", path.display()))
    })?;
    let file_name = path.file_name().ok_or_else(|| {
        QuarryError::InvalidArgument(format!("no file name in {}", path.display()))
    })?;
    let hex: u32 = rand::random();
    let temp_path = dir.join(format!("{}.{hex:08x}.tmp", file_name.to_string_lossy()));

    let result = (|| -> Result<()> {
        {
            let mut f = fs::File::create(&temp_path).map_err(|e| QuarryError::io(&temp_path, e))?;
            f.write_all(contents)
                .map_err(|e| QuarryError::io(&temp_path, e))?;
            f.sync_all().map_err(|e| QuarryError::io(&temp_path, e))?;
        }
        fs::rename(&temp_path, path).map_err(|e| QuarryError::io(path, e))?;
        Ok(())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&temp_path);
    }
    result
}

/// Reconstruct the original note path from a conflict filename, or `None` when
/// the marker makes it undeterminable.
fn conflict_original(rel: &str, name: &str) -> Option<String> {
    if let Some(pos) = rel.find(".sync-conflict-") {
        return Some(rel[..pos].to_string());
    }
    if let Some(start) = rel.find("(conflicted copy") {
        let rest_end = rel[start..].find(')')?;
        let pre = rel[..start].trim_end_matches(' ');
        let rest = &rel[start + rest_end + 1..];
        return Some(format!("{pre}{rest}"));
    }
    let base = name.strip_suffix(".md")?;
    if let Some((_, num)) = base.rsplit_once(' ') {
        if !num.is_empty() && num.len() <= 2 && num.bytes().all(|b| b.is_ascii_digit()) {
            let keep = base.len() - num.len() - 1;
            let dir_len = rel.len() - name.len();
            return Some(format!("{}.md", &rel[..dir_len + keep]));
        }
    }
    if base.ends_with(')') {
        if let Some(open) = base.rfind('(') {
            let inner = &base[open + 1..base.len() - 1];
            if !inner.is_empty() && inner.bytes().all(|b| b.is_ascii_digit()) {
                let dir_len = rel.len() - name.len();
                return Some(format!("{}.md", &rel[..dir_len + open]));
            }
        }
    }
    None
}

fn stamp_from_meta(meta: &fs::Metadata, path: &Path) -> Result<FileStamp> {
    let mtime = meta.modified().map_err(|e| QuarryError::io(path, e))?;
    let mtime_ms = mtime
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(|e| QuarryError::io(path, std::io::Error::other(e)))?
        .as_millis() as i64;
    Ok(FileStamp {
        mtime_ms,
        size: meta.len(),
    })
}
