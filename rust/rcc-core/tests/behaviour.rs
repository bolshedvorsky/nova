//! Extra scenarios beyond the C goldens: colours, interruption, faults, limits, language corners.
mod common;
use common::*;

fn out(src: &str) -> (String, i64) { run_source(src, "") }

#[test]
fn errors_are_red_and_the_colour_is_restored() {
    let t = temp_dir();
    std::fs::write(t.join("bad.c"), "int main() { return 1 }\n").unwrap();
    let r = session(&t, "cc", "", &["bad.c"]);
    assert_eq!(r.out, "error: line 1: expected ';'\n");
    assert_eq!(r.colors, vec![(0, 0x0C), (r.out.len(), 0x07)]);
    std::fs::remove_dir_all(&t).ok();
}

#[test]
fn runtime_errors_are_red() {
    let (o, r) = out("int main() { int *p = 0; return *p; }");
    assert_eq!((o.as_str(), r), ("runtime error: null pointer access\n", -1));
    let (o, _) = out("int main() { int *p = 99999999; return *p; }");
    assert_eq!(o, "runtime error: bad memory access\n");
}

#[test]
fn compile_error_messages_and_lines() {
    for (src, line, msg) in [
        ("int main() {\n\n return x; }", 3, "undeclared variable"),
        ("int main() { f(); return 0; }", 1, "call to undefined function"),
        ("int f(int a) { return a; }\nint main() { return f(1,2); }", 2, "wrong number of arguments"),
        ("int f() { return 0; }", 1, "no main() function"),
        ("int main() { break; }", 1, "break outside loop"),
        ("int main() { /* open", 1, "unterminated comment"),
        ("int main() { prints(\"abc); }", 1, "unterminated string"),
        ("int main() { 3 = 4; }", 1, "left side is not assignable"),
        ("int main(int a) { return 0; }", 1, "main() must take no parameters"),
        ("int main() { return 0; } int main() { return 1; }", 1, "function defined twice"),
        ("struct S { int a; }; int main() { struct S s; return s.b; }", 1, "no such member"),
    ] {
        let e = rcc_core::compile(src.as_bytes()).err().unwrap_or_else(|| panic!("compiled: {}", src));
        assert_eq!((e.line, e.msg.as_str()), (line, msg), "{}", src);
    }
}

#[test]
fn deep_nesting_is_an_error_not_a_crash() {
    let src = format!("int main() {{ return {}1{}; }}", "(".repeat(5000), ")".repeat(5000));
    assert_eq!(rcc_core::compile(src.as_bytes()).err().unwrap().msg, "nested too deeply");
}

#[test]
fn printf_formats() {
    let (o, r) = out(r#"int main() { int n = printf("[%5d][%-5d][%05d][%x][%X][%c][%s][%8s][%%][%lu][%q]", 42, 42, 42, 255, 255, 65, "hi", "right", 7); return n; }"#);
    assert_eq!(o, "[   42][42   ][00042][ff][FF][A][hi][   right][%][7][%q]");
    assert_eq!(r, 56);
}

#[test]
fn arithmetic_wraps_and_division_corners() {
    let (o, _) = out("int main() { int m = 0x7fffffffffffffff; print(m + 1); print(-9223372036854775807 - 1); print(5 % -1); print(7 / -1); return 0; }");
    assert_eq!(o, "-9223372036854775808\n-9223372036854775808\n0\n-7\n");
}

#[test]
fn prelude_can_be_overridden_and_strings_work() {
    let (o, r) = out("int abs(int x) { return 99; } char b[20]; int main() { strcpy(b, \"abc\"); strcat(b, \"def\"); print(strlen(b)); print(strcmp(\"a\", \"b\")); print(atoi(\"-12\")); return abs(-1); }");
    assert_eq!((o.as_str(), r), ("6\n-1\n-12\n", 99));
}

#[test]
fn stack_overflow_is_reported() {
    let (o, r) = out("int f(int n) { return f(n + 1) + 1; } int main() { return f(0); }");
    assert_eq!((o.as_str(), r), ("runtime error: stack overflow\n", -1));
}

#[test]
fn ctrl_c_and_esc_interrupt_a_running_program() {
    for keys in ["<^c>", "<esc>"] {
        let (o, r) = run_source("int main() { while (1) { } return 0; }", keys);
        assert_eq!((o.as_str(), r), ("runtime error: interrupted\n", -1), "{}", keys);
    }
}

#[test]
fn keys_typed_before_a_check_are_not_lost() {
    // a busy loop first (the interruption check reads ahead), then getchar sees the typed keys in order
    let (o, r) = run_source("int main() { int i = 0; while (i < 300000) i++; int a = getchar(); int b = getchar(); return a * 256 + b; }", "xy");
    assert_eq!(o, "xy");
    assert_eq!(r, 'x' as i64 * 256 + 'y' as i64);
}

#[test]
fn source_too_large_and_missing_files() {
    let t = temp_dir();
    std::fs::write(t.join("big.c"), vec![b' '; 4 * 1024 * 1024 + 10]).unwrap();
    let r = session(&t, "run", "", &["big.c"]);
    assert_eq!((r.out.as_str(), r.status), ("file too large\nno such file\n", 1));
    std::fs::remove_dir_all(&t).ok();
}

#[test]
fn exit_status_is_main_result_low_byte() {
    let t = temp_dir();
    std::fs::write(t.join("r.c"), "int main() { return 300; }").unwrap();
    assert_eq!(session(&t, "run", "", &["r"]).status, 44);
    std::fs::remove_dir_all(&t).ok();
}
