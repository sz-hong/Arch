//! Single-use worker. An unsupported platform never reads the file in Core.
use std::path::Path;
use tokio::sync::watch;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
mod linux;
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub use linux::{read, worker};

pub const BACKEND: &str = "linux-x86_64-seccomp-v1";
pub const SUPPORTED: bool = cfg!(all(target_os = "linux", target_arch = "x86_64"));
pub const WALL_MS: u64 = 1200;
pub const ADDRESS_MIB: u64 = 96;
pub const CPU_SECONDS: u64 = 1;

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub fn worker() -> ! {
    std::process::exit(70)
}

#[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
pub async fn read(
    _: &Path,
    _: &str,
    _: &str,
    _: usize,
    _: watch::Receiver<()>,
    _: tokio::time::Instant,
) -> Result<String, &'static str> {
    Err("sandbox_unavailable")
}
