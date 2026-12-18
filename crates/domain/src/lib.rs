//! Service state is independent of IPC and persistence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServiceState {
    Paused,
    Accepting,
}
