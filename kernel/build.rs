// A link map of the kernel image, so that scripts/trace.py can name the addresses in a trace.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("uefi") {
        let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
        println!("cargo:rustc-link-arg-bins=/map:{dir}/../target/nova-kernel.map");
    }
}
