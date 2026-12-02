//! The sample files seeded at boot: five small Rust programs for `nrc` and a demo batch file. A user's saved version wins.
//! The programs live in `tools/nrc/tests/cases/sample_*.rs`, where `make test-nrc` compiles them with nrc and checks their output
//! against the same programs built by rustc, so what a new disk offers is known to compile and run.

pub const S_HELLO: &str = include_str!("../../../tools/nrc/tests/cases/sample_hello.rs");
pub const S_FIB: &str = include_str!("../../../tools/nrc/tests/cases/sample_fib.rs");
pub const S_PRIMES: &str = include_str!("../../../tools/nrc/tests/cases/sample_primes.rs");
pub const S_STRINGS: &str = include_str!("../../../tools/nrc/tests/cases/sample_strings.rs");
pub const S_STRUCTS: &str = include_str!("../../../tools/nrc/tests/cases/sample_structs.rs");

/// Where the samples live (the home of root, the one user).
pub const HOME: &str = "root";

pub const S_DEMO: &str = concat!(
    "@echo off\n",
    "rem Nova demo batch file.  Try:  demo World\n",
    "echo Hello, %1!\n",
    "date\n",
    "echo.\n",
    "echo Rust programs on this disk (build one with: nrc fib.rs -o fib.efi):\n",
    "dir *.rs\n",
    "echo Lines that mention main:\n",
    "type fib.rs | find /n main\n"
);

/// (name, text) in seeding order.
pub const FILES: [(&str, &str); 6] = [
    ("hello.rs", S_HELLO), ("fib.rs", S_FIB), ("primes.rs", S_PRIMES), ("demo.bat", S_DEMO), ("strings.rs", S_STRINGS), ("structs.rs", S_STRUCTS),
];
