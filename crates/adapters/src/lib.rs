//! Read-only fixture for the offline probe. No persistence or provider calls.
use arch_runtime::{ServiceControl, ServiceState};

pub struct Offline;

impl ServiceControl for Offline {
    fn state(&self) -> ServiceState {
        ServiceState::Paused
    }
}
