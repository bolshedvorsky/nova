//! The file seeded at boot: a demo batch file (a user's saved version wins). The example programs for `nrc` are not seeded:
//! they are on the disk in /usr/src/nrc/examples (from `tools/nrc/examples`, which `make test-nrc` compiles and runs).

/// Where the samples live (the home of root, the one user).
pub const HOME: &str = "root";

pub const S_DEMO: &str = concat!(
    "# Nova demo shell script.  Try:  ./demo.sh World\n",
    "echo \"Hello, ${1:-you}!\"\n",
    "date\n",
    "echo\n",
    "echo \"Example Rust programs (build one with: nrc /usr/src/nrc/examples/fib.rs -o fib.efi):\"\n",
    "for f in /usr/src/nrc/examples/*.rs; do basename $f; done | head -5\n"
);

/// (name, text) in seeding order.
pub const FILES: [(&str, &str); 1] = [("demo.sh", S_DEMO)];
