//! Ports are owned by the application, implemented in adapters.
pub use arch_domain::ServiceState;

pub trait ServiceControl {
    fn state(&self) -> ServiceState;
}

pub fn is_paused(control: &impl ServiceControl) -> bool {
    control.state() == ServiceState::Paused
}
