//! The file seeded at boot: a demo batch file (a user's saved version wins). The example programs for `nrc` are not seeded:
//! they are on the disk in /usr/src/nrc/examples (from `tools/nrc/examples`, which `make test-nrc` compiles and runs).

/// Where the samples live (the home of root, the one user).
pub const HOME: &str = "root";

pub const S_DEMO: &str = concat!(
    "@echo off\n",
    "rem Nova demo batch file.  Try:  demo World\n",
    "echo Hello, %1!\n",
    "date\n",
    "echo.\n",
    "echo Example Rust programs (build one with: nrc /usr/src/nrc/examples/fib.rs -o fib.efi):\n",
    "dir /usr/src/nrc/examples\n"
);

/// (name, text) in seeding order.
pub const FILES: [(&str, &str); 1] = [("demo.bat", S_DEMO)];
