//! `/progman.ini`: "[Group]" lines start groups, "Caption=command" lines add items, ';' starts a comment. The built-in
//! default desktop is the same format (`DEFAULT_INI`), so the user's file only adds to it. The special group `[Launch]`
//! maps the names `@name` resolves to: `clock=rclock` makes `@clock` start /apps/rclock.efi instead of /apps/clock.efi.
use alloc::string::String;
use alloc::vec::Vec;

/// The default groups and icons (as the C Program Manager builds them), plus the empty `[Launch]` table.
/// To use the Rust clients instead of the C ones, add the lines to /progman.ini (or uncomment them here).
pub const DEFAULT_INI: &str = "\
[Main]
File Manager=nc
Command Prompt=@terminal
Text Editor=edit notes.txt
Run...=@run
[Accessories]
Clock=@clock
Calculator=@calc
DOS Box=command
Log Console=@logwin
Log (text)=logview
[Games]
Doom=apps/doom
Primes=run primes.c
Fibonacci=run fib.c
Minesweeper=apps/winmine
[Applications]
Hello (native)=apps/hello first second
C Hello=run hello.c
Structs demo=run structs.c
[Launch]
; name=program: @clock starts /apps/<program>. Examples for the Rust clients:
; clock=rclock
; calc=rcalc
; terminal=rterminal
; logwin=rlogwin
";

/// One parsed line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// "[name]"
    Group(String),
    /// "caption=command"
    Item { caption: String, command: String },
}

/// Parse an ini text into entries, in file order. Lines longer than 119 characters are cut like the C parser does.
pub fn parse(text: &str) -> Vec<Entry> {
    let mut out = Vec::new();
    for raw in text.split('\n') {
        let line: String = raw.chars().filter(|&c| c != '\r').take(119).collect();
        let s = line.trim_matches(|c| c == ' ' || c == '\t');
        if s.is_empty() || s.starts_with(';') { continue; }
        if let Some(rest) = s.strip_prefix('[') {
            let name = rest.split(']').next().unwrap_or("");
            out.push(Entry::Group(String::from(name)));
            continue;
        }
        let Some(eq) = s.find('=') else { continue };
        let caption = s[..eq].trim_end_matches(' ');
        let command = s[eq + 1..].trim_start_matches(' ');
        if !caption.is_empty() && !command.is_empty() { out.push(Entry::Item { caption: String::from(caption), command: String::from(command) }); }
    }
    out
}
