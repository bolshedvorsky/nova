//! The command registry: the extension point of the shell (port of src/kernel/cmd.c).
//!
//! A *module* is a group of commands with one `register` function that calls `register_all(module, &COMMANDS)`.
//! A command is a plain function `fn(&mut Cx, &str)`: `Cx` carries everything it may use (console `io`, the file API
//! `fs`, the exit status), `args` is the rest of the line after the command word. To add a command see docs/KERNEL.md.
//! Command names are lower case; lookup is case-insensitive; a later registration replaces an earlier one.
use crate::global::Global;
use crate::io::Io;
use alloc::vec::Vec;
use nova_fs::Fs;

/// What a command can use. New fields are added here (not as new function parameters) so every command keeps compiling.
pub struct Cx<'a> {
    pub io: &'a mut dyn Io,
    /// The file API of the volume. Today the firmware file protocol (temporary); phase 5: the RAM store (`store`).
    pub fs: &'a mut dyn Fs,
    /// Exit status of the command (0 = ok, 127 = not found); `dos::set_status` mirrors it for `%errorlevel%`.
    pub status: i32,
}

/// The modules of the C kernel with the descriptions `mods` prints (same order as src/kernel/modules.c). A module that is
/// not listed here (a later agent's) is still shown by `mods`, with an empty description.
pub const KNOWN_MODULES: &[(&str, &str)] = &[
    ("core", "kernel built-ins: help, ed, color, calc, system control"),
    ("dos", "DOS-style tools, pipes, redirection, batch files"),
    ("exec", "run native ARM64 programs (.efi)"),
    ("display", "screen resolution: mode"),
    ("gui", "Program Manager desktop (mouse + keyboard)"),
    ("log", "kernel log: log command, /var/log/nova.log"),
];

pub type CmdFn = fn(&mut Cx, &str);

#[derive(Clone, Copy)]
pub struct Command {
    pub name: &'static str,
    /// Heading in `help`; `None` = hidden alias.
    pub group: Option<&'static str>,
    pub usage: &'static str,
    pub help: &'static str,
    pub run: CmdFn,
}

#[derive(Default)]
pub struct Registry { cmds: Vec<(Command, &'static str)> }

impl Registry {
    pub const fn new() -> Registry { Registry { cmds: Vec::new() } }
    pub fn register(&mut self, module: &'static str, c: Command) {
        if let Some(slot) = self.cmds.iter_mut().find(|(e, _)| e.name == c.name) { *slot = (c, module); } else { self.cmds.push((c, module)); }
    }
    pub fn register_all(&mut self, module: &'static str, table: &[Command]) { for c in table { self.register(module, *c); } }
    pub fn find(&self, name: &str) -> Option<Command> {
        self.cmds.iter().find(|(c, _)| c.name.eq_ignore_ascii_case(name)).map(|(c, _)| *c)
    }
    pub fn module_of(&self, name: &str) -> Option<&'static str> {
        self.cmds.iter().find(|(c, _)| c.name.eq_ignore_ascii_case(name)).map(|(_, m)| *m)
    }
    /// Registered commands per module in `mods` order: the known modules first (also when empty), then the others.
    pub fn module_counts(&self) -> Vec<(&'static str, &'static str, usize)> {
        let count = |m: &str| self.cmds.iter().filter(|(_, cm)| *cm == m).count();
        let mut v: Vec<(&'static str, &'static str, usize)> = KNOWN_MODULES.iter().map(|(n, d)| (*n, *d, count(n))).collect();
        for (_, m) in &self.cmds { if !v.iter().any(|(n, _, _)| n == m) { v.push((*m, "", count(m))); } }
        v
    }
    pub fn len(&self) -> usize { self.cmds.len() }
    pub fn is_empty(&self) -> bool { self.cmds.is_empty() }
    pub fn all(&self) -> Vec<(Command, &'static str)> { self.cmds.clone() }
}

/// The kernel's registry. Owner: this module; written at boot (`register_all`), read by the shell and `help`.
pub static REGISTRY: Global<Registry> = Global::new(Registry::new());

pub fn register_all(module: &'static str, table: &[Command]) { REGISTRY.with(|r| r.register_all(module, table)); }
pub fn find(name: &str) -> Option<Command> { REGISTRY.with(|r| r.find(name)) }
/// Number of modules that registered at least one command (the boot log line "N modules, M commands registered").
pub fn module_count() -> usize { REGISTRY.with(|r| r.module_counts().iter().filter(|(_, _, c)| *c > 0).count()) }
pub fn count() -> usize { REGISTRY.with(|r| r.len()) }

#[cfg(test)]
mod tests {
    use super::*;
    fn a(_: &mut Cx, _: &str) {}
    fn b(_: &mut Cx, _: &str) {}
    #[test]
    fn register_find_replace() {
        let mut r = Registry::new();
        r.register_all("one", &[Command { name: "dir", group: Some("Files"), usage: "dir", help: "list", run: a },
                                Command { name: "type", group: Some("Files"), usage: "type f", help: "show", run: a }]);
        assert_eq!(r.len(), 2);
        assert!(r.find("DIR").is_some() && r.find("nope").is_none());
        r.register("two", Command { name: "dir", group: None, usage: "", help: "", run: b });
        assert_eq!((r.len(), r.module_of("dir")), (2, Some("two")));
        assert!(r.find("dir").unwrap().group.is_none());
        assert_eq!(r.module_of("type"), Some("one"));
        let m = r.module_counts();
        assert_eq!(m[0], ("core", KNOWN_MODULES[0].1, 0));
        assert_eq!(m.iter().find(|x| x.0 == "one").map(|x| x.2), Some(1));
        assert_eq!(m.iter().find(|x| x.0 == "two").map(|x| x.2), Some(1));
    }
}
