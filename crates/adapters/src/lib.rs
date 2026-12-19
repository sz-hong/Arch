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
