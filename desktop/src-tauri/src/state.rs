//! Shared application state. STUB — Wave 3. Signatures are the contract.
//!
//! ORCHESTRATOR-OWNED SIGNATURES: an agent implements the bodies but must not
//! change the shape.

use quarry_core::index::Index;
use quarry_core::types::Settings;
use quarry_core::vault::Vault;
use std::sync::Mutex;

/// The label of the single long-lived panel window, created hidden at startup.
pub const PANEL_LABEL: &str = "panel";

/// Everything the commands need. One mutex around the open vault + index,
/// because SQLite writes are serialized anyway and the UI is single-user.
pub struct AppState {
    pub inner: Mutex<Option<OpenVault>>,
    pub settings: Mutex<Settings>,
}

/// A vault and its index, opened together and always kept in step.
pub struct OpenVault {
    pub vault: Vault,
    pub index: Index,
}

impl AppState {
    pub fn new() -> Self {
        todo!("Wave 3: state.rs")
    }

    /// Open (or reopen) a vault and its index, running a full reconcile.
    /// Replaces any currently-open vault.
    pub fn open_vault(&self, path: &std::path::Path) -> Result<quarry_core::types::ReconcileReport, String> {
        todo!("Wave 3: state.rs")
    }

    /// Run `f` against the open vault, or return a friendly error when no
    /// vault has been chosen yet (first run).
    pub fn with_vault<T>(&self, f: impl FnOnce(&Vault, &mut Index) -> Result<T, String>) -> Result<T, String> {
        todo!("Wave 3: state.rs")
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Create the panel window HIDDEN at startup and keep it alive for the life of
/// the process, so the hotkey path is show()+focus() rather than a cold start.
/// This is the R1 latency mitigation and it must not be "optimized" into
/// lazy creation.
pub fn init_panel(app: &tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    todo!("Wave 3: state.rs")
}
