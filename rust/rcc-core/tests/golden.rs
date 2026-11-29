//! The C tests, replayed: compiler cases a-e (tests/host_test.c: output + "[exit N]") and the cc / run sessions of
//! tests/run_cc_tests.sh (tests/cases/cc.expected), compared byte for byte.
mod common;
use common::*;

fn read(name: &str) -> String { std::fs::read_to_string(cases().join(name)).unwrap_or_else(|e| panic!("{}: {}", name, e)) }

#[test]
fn compiler_cases_a_to_e_match_the_c_goldens() {
    for c in ["a", "b", "c", "d", "e"] {
        let (out, r) = run_source(&read(&format!("{}.c", c)), "");
        // host_test.c printed "[exit N]" after main's result (the runtime error case prints its own text first)
        let actual = format!("{}[exit {}]\n", out, r);
        assert_eq!(actual, read(&format!("{}.expected", c)), "case {}", c);
    }
}

fn put(dir: &std::path::Path, name: &str, text: &str) {
    let p = dir.join(name);
    if let Some(d) = p.parent() { std::fs::create_dir_all(d).unwrap(); }
    std::fs::write(p, text).unwrap();
}

#[test]
fn cc_and_run_sessions_match_cc_expected() {
    let t = temp_dir();
    put(&t, "hello.c", "int main() {\n    prints(\"Hello!\\n\");\n    return 7;\n}\n");
    put(&t, "fib.c", "int fib(int n) { if (n<2) return n; return fib(n-1)+fib(n-2); }\nint main() { print(fib(10)); return 0; }\n");
    put(&t, "bad.c", "int main() {\n    int x = ;\n    return 0;\n}\n");
    put(&t, "div.c", "int main() { int z = 0; print(1); return 5 / z; }\n");
    put(&t, "echo.c", "char buf[40];\nint main() { prints(\"name? \"); readline(buf, 40); printf(\"hi %s (%d)\\n\", buf, strlen(buf)); return 0; }\n");
    put(&t, "sub/p.c", "int main() { prints(\"in subdir\\n\"); return 0; }\n");
    for c in ["a", "b", "c", "d", "e"] { put(&t, &format!("case_{}.c", c), &read(&format!("{}.c", c))); }
    let mut o = String::new();
    let mut go = |title: &str, mode: &str, keys: &str, args: &[&str]| {
        let r = session(&t, mode, keys, args);
        o += &format!("== {}\n{}[status {}]\n", title, r.out, r.status);
    };
    go("run: exit status", "run", "", &["hello.c"]);
    go("run: .c is optional", "run", "", &["hello"]);
    go("run: extra arguments are ignored", "run", "", &["fib.c", "one", "two"]);
    go("run: file in a subdirectory", "run", "", &["sub/p.c"]);
    go("cc: only compiles", "cc", "", &["fib.c"]);
    go("cc: .c is optional", "cc", "", &["fib"]);
    go("cc: error with line number", "cc", "", &["bad.c"]);
    go("run: error with line number", "run", "", &["bad.c"]);
    go("run: runtime error", "run", "", &["div.c"]);
    go("run: keyboard input", "run", "Ann<bs>y<enter>", &["echo.c"]);
    go("cc: no such file", "cc", "", &["nothere.c"]);
    go("run: no such file", "run", "", &["nothere"]);
    go("cc: usage", "cc", "", &[]);
    go("run: usage", "run", "", &[]);
    for c in ["a", "b", "c", "d", "e"] { go(&format!("run: compiler case {}", c), "run", "", &[&format!("case_{}.c", c)]); }
    std::fs::remove_dir_all(&t).ok();
    assert_eq!(o, read("cc.expected"));
}
