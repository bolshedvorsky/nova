// The desktop is a boot service driver, not an application: the firmware then keeps the image in memory after its entry
// point returns, so the window system stays resident between sessions.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("uefi") {
        println!("cargo:rustc-link-arg-bins=/subsystem:efi_boot_service_driver");
    }
}
