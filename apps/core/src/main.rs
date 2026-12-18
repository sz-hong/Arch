//! Developer probe only. No listener or business commands.
use arch_protocol::{hello, read_frame, write_frame};
use std::io;

fn main() -> io::Result<()> {
    let paused = arch_runtime::is_paused(&arch_adapters::Offline);
    let version = env!("CARGO_PKG_VERSION");
    match std::env::args().nth(1).as_deref() {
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
            "use --probe or --stdio-once",
        )),
    }
}
