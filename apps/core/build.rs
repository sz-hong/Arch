fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rerun-if-changed=src/key_prompt.m");
        cc::Build::new()
            .file("src/key_prompt.m")
            .flag("-fobjc-arc")
            .compile("key_prompt");
        println!("cargo:rustc-link-lib=framework=AppKit");
    }
}
