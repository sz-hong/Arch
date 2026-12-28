//! Local PostgreSQL storage and offline diagnostics.
use arch_runtime::{ServiceControl, ServiceState};

pub struct Offline;

impl ServiceControl for Offline {
    fn state(&self) -> ServiceState {
        ServiceState::Paused
    }
}

pub mod mcp;
mod postgres;
pub use postgres::Store;
mod gateway;
pub mod sandbox;
pub mod vault;

/// Only use dependencies installed alongside this binary, never the working directory.
pub fn bundled_runtime() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bin = exe.parent()?;
    #[cfg(target_os = "macos")]
    let bin = bin.parent()?.join("Resources");
    let root = bin.join("runtime");
    root.is_dir().then_some(root)
}
