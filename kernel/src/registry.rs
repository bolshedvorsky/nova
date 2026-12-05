//! The service registry: named, versioned function tables that live as long as the system does. The kernel and resident
//! images (the desktop) register what they offer; whoever needs it looks it up by name. `svc` lists them.
use crate::cmd::{self, Command, Cx};
use crate::global::Global;
use crate::out;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Service {
    pub name: String,
    pub version: u32,
    /// Address of the service's `#[repr(C)]` table.
    pub table: usize,
}

static SERVICES: Global<Vec<Service>> = Global::new(Vec::new());

/// Add a service. False (nothing changed) for an empty name, a null table or a name that is taken.
pub fn register(name: &str, version: u32, table: usize) -> bool {
    if name.is_empty() || table == 0 { return false; }
    SERVICES.with(|s| {
        if s.iter().any(|e| e.name == name) { return false; }
        s.push(Service { name: String::from(name), version, table });
        true
    })
}
pub fn lookup(name: &str) -> Option<Service> { SERVICES.with(|s| s.iter().find(|e| e.name == name).cloned()) }
pub fn list() -> Vec<Service> { SERVICES.with(|s| s.clone()) }

fn c_svc(cx: &mut Cx, _: &str) {
    out!(cx.io, "Registered services:\n");
    for s in list() { out!(cx.io, "  {:<14} version {}\n", s.name, s.version); }
    let n = crate::idle::count();
    if n > 0 { out!(cx.io, "Background work: {} hook(s), {} rounds, {} of them inside programs\n", n, crate::idle::rounds(), crate::idle::preempted_rounds()); }
}

/// Register the `svc` command (boot step).
pub fn register_command() {
    cmd::register_all("core", &[Command { name: "svc", group: Some("System"), usage: "svc", help: "list the registered services", run: c_svc }]);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_are_unique() {
        assert!(!register("", 1, 1) && !register("t.null", 1, 0));
        assert!(register("t.one", 2, 0x10));
        assert!(!register("t.one", 3, 0x20));
        assert_eq!(lookup("t.one").map(|s| (s.version, s.table)), Some((2, 0x10)));
        assert!(lookup("t.two").is_none() && list().iter().any(|s| s.name == "t.one"));
    }
}
