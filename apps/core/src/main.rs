//! Single-owner local service and native diagnostics.
use arch_protocol::{hello, read_frame, write_frame};
use std::io;

#[tokio::main(flavor = "current_thread")]
async fn main() -> io::Result<()> {
    let paused = arch_runtime::is_paused(&arch_adapters::Offline);
    let version = env!("CARGO_PKG_VERSION");
    match std::env::args().nth(1).as_deref() {
        Some("--serve") => {
            let dir = arch_ipc::directory()?;
            tokio::select! {
                result = arch_ipc::serve(&dir, version, paused) => result,
                result = tokio::signal::ctrl_c() => result,
            }
        }
        Some("--connect") => {
            let hello =
                arch_ipc::handshake(&arch_ipc::directory()?, &[arch_protocol::VERSION]).await?;
            serde_json::to_writer(io::stdout().lock(), &hello)?;
            println!();
            Ok(())
        }
        Some("--stop") => arch_ipc::shutdown(&arch_ipc::directory()?).await,
        Some("--probe") => {
            let request = include_bytes!("../../../packages/protocol/hello.json");
            let reply = hello(request, version, paused)?;
            serde_json::to_writer(io::stdout().lock(), &reply)?;
            println!();
            Ok(())
        }
        Some("--stdio-once") => {
            let request = read_frame(io::stdin().lock())?;
            write_frame(io::stdout().lock(), &hello(&request, version, paused)?)
        }
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "use --serve, --connect, --stop, --probe or --stdio-once",
        )),
    }
}
