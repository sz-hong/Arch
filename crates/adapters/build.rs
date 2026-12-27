use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=src/sandbox/guard.c");
    if env::var("CARGO_CFG_TARGET_OS").unwrap() != "linux"
        || env::var("CARGO_CFG_TARGET_ARCH").unwrap() != "x86_64"
    {
        return;
    }
    let module = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("guard.node");
    let status = Command::new(env::var_os("CC").unwrap_or_else(|| "cc".into()))
        .args([
            "-std=c11",
            "-Wall",
            "-Werror",
            "-O2",
            "-fPIC",
            "-shared",
            "src/sandbox/guard.c",
            "-Wl,-z,relro,-z,now",
            "-l:libseccomp.so.2",
            "-o",
        ])
        .arg(module)
        .status()
        .expect("Linux Node sandbox requires a C compiler");
    assert!(status.success(), "building the Node sandbox guard failed");
}
