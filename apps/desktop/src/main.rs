#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[tauri::command]
fn protocol_version() -> u32 {
    arch_protocol::VERSION
}

fn main() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![protocol_version])
        .run(tauri::generate_context!())
        .expect("failed to start Arch Studio");
}
