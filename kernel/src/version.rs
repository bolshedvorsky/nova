//! Version stamp: `0.7.<prompts>` plus the git hash, from the same inputs as the C build (VERSION file, row count of
//! docs/PROMPTS.md, `git rev-parse`). The Makefile passes them as environment variables to cargo
//! (`NOVA_VERSION_BASE`, `NOVA_PROMPTS`, `NOVA_GIT`); they are read at compile time with `option_env!` (no build.rs).
use alloc::format;
use alloc::string::String;

pub const BASE: &str = match option_env!("NOVA_VERSION_BASE") { Some(v) => v, None => "0.7" };
pub const PROMPTS: &str = match option_env!("NOVA_PROMPTS") { Some(v) => v, None => "0" };
pub const GIT: &str = match option_env!("NOVA_GIT") { Some(v) => v, None => "nogit" };

/// "0.7" + "300" -> "0.7.300".
pub fn compose(base: &str, prompts: &str) -> String { format!("{}.{}", base.trim(), prompts.trim()) }

/// The version of this build, e.g. "0.7.300".
pub fn string() -> String { compose(BASE, PROMPTS) }

/// The text after the logo: "Nova 0.7.300 (arm64) - ...".
pub fn banner_line() -> String {
    format!("Nova {} (arm64) - Rust kernel; type 'help' for commands, 'nc' for the file manager.", string())
}

/// The first klog entry of a boot.
pub fn start_message(firmware_revision: u32) -> String {
    format!("Nova {} (git {}) starting, firmware revision 0x{:x}", string(), GIT, firmware_revision)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn compose_version() {
        assert_eq!(compose("0.5", "67"), "0.5.67");
        assert_eq!(compose("0.5\n", " 8 "), "0.5.8");
    }
    #[test]
    fn messages() {
        assert!(banner_line().starts_with(&format!("Nova {} (arm64)", string())));
        assert!(start_message(0x10000).contains("firmware revision 0x10000"));
        assert!(start_message(1).contains(GIT));
    }
}
