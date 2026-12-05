// netd is a boot service driver, not an application: the firmware keeps the image in memory after its entry point
// returns, so the network device, the address and the ARP cache outlive the program that asked for them.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("uefi") {
        println!("cargo:rustc-link-arg-bins=/subsystem:efi_boot_service_driver");
    }
}
