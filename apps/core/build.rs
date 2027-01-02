fn main() {
    println!("cargo:rerun-if-changed=src/key_prompt.m");
    println!("cargo:rerun-if-changed=src/key_prompt.c");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            cc::Build::new()
                .file("src/key_prompt.m")
                .flag("-fobjc-arc")
                .compile("key_prompt");
            println!("cargo:rustc-link-lib=framework=AppKit");
        }
        Ok("windows") => {
            cc::Build::new()
                .file("src/key_prompt.c")
                .flag_if_supported("/utf-8")
                .compile("key_prompt");
            println!("cargo:rustc-link-lib=user32");
            println!("cargo:rustc-link-lib=gdi32");
        }
        _ => {}
    }
}
