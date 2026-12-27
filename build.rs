fn main() {
    println!("cargo::rerun-if-changed=src/platform/os_log.c");
    if std::env::var("CARGO_CFG_TARGET_VENDOR").as_deref() == Ok("apple") {
        cc::Build::new()
            .file("src/platform/os_log.c")
            .compile("supernsh_logging_os_log");
    }
}
