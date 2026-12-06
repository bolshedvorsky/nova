//! The Nova manual: one page for every command of the kernel, every part of the shell language and every program in
//! /bin (`pages1.rs`, `pages2.rs`), and the full-screen viewer (`viewer.rs`). A test fails when a program has no page.
//!
//! Page text is plain: `## HEADING` lines, lines that start with two spaces are kept as they are (tables, examples),
//! other lines are wrapped to the screen.
#![cfg_attr(not(test), no_std)]
extern crate alloc;

pub mod pages1;
pub mod pages2;
pub mod viewer;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What a page is about; the order here is the order of the index.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Group { Shell, System, Files, Text, Network, Editors, Tools, Desktop, Games, Developer }

impl Group {
    pub const ALL: [Group; 10] = [Group::Shell, Group::System, Group::Files, Group::Text, Group::Network, Group::Editors, Group::Tools,
                                  Group::Desktop, Group::Games, Group::Developer];
    pub fn title(self) -> &'static str {
        match self {
            Group::Shell => "The shell", Group::System => "System", Group::Files => "Files and directories", Group::Text => "Text tools",
            Group::Network => "Network", Group::Editors => "Editors", Group::Tools => "Tools", Group::Desktop => "Desktop programs",
            Group::Games => "Games", Group::Developer => "Developer and test tools",
        }
    }
}

pub struct Page { pub name: &'static str, pub group: Group, pub summary: &'static str, pub body: &'static str }

/// Every page, in the order of the index: by group, then by name.
pub fn all() -> Vec<&'static Page> {
    let mut v: Vec<&'static Page> = pages1::PAGES.iter().chain(pages2::PAGES.iter()).collect();
    v.sort_by(|a, b| (Group::ALL.iter().position(|g| *g == a.group), a.name).cmp(&(Group::ALL.iter().position(|g| *g == b.group), b.name)));
    v
}

pub fn find(name: &str) -> Option<&'static Page> {
    let n = name.trim().to_ascii_lowercase();
    pages1::PAGES.iter().chain(pages2::PAGES.iter()).find(|p| p.name == n)
}

/// Pages whose name, summary or group contains `word` (case does not matter), names that start with it first.
pub fn search(word: &str) -> Vec<&'static Page> {
    let w = word.trim().to_ascii_lowercase();
    if w.is_empty() { return all(); }
    let mut v: Vec<&'static Page> = all().into_iter().filter(|p| p.name.contains(&w) || p.summary.to_ascii_lowercase().contains(&w) || p.group.title().to_ascii_lowercase().contains(&w)).collect();
    v.sort_by_key(|p| !p.name.starts_with(&w));
    v
}

/// Wrap `text` to `width` columns at spaces; a word longer than the line is cut.
fn wrap(text: &str, indent: usize, width: usize, out: &mut Vec<String>) {
    let width = width.max(indent + 8);
    let mut line = String::new();
    for word in text.split_whitespace() {
        let mut word = word;
        loop {
            let used = indent + line.chars().count();
            let need = word.chars().count() + usize::from(!line.is_empty());
            if used + need <= width { if !line.is_empty() { line.push(' '); } line.push_str(word); break; }
            if line.is_empty() {
                let cut: String = word.chars().take(width - indent).collect();
                out.push(format!("{}{}", " ".repeat(indent), cut));
                word = &word[cut.len()..];
                if word.is_empty() { break; }
            } else { out.push(format!("{}{}", " ".repeat(indent), line)); line.clear(); }
        }
    }
    if !line.is_empty() { out.push(format!("{}{}", " ".repeat(indent), line)); }
}

/// A line of a page and whether it is a heading.
pub struct Row { pub text: String, pub heading: bool }

/// The page laid out for `width` columns: header, then the body.
pub fn render(p: &Page, width: usize) -> Vec<Row> {
    let mut rows: Vec<Row> = Vec::new();
    let mut push = |text: String, heading: bool| rows.push(Row { text, heading });
    let title = format!("{}({})  {}", p.name.to_ascii_uppercase(), p.group.title(), p.summary);
    let mut t = Vec::new();
    wrap(&title, 0, width, &mut t);
    for l in t { push(l, true); }
    push(String::new(), false);
    let mut para = String::new();
    let flush = |para: &mut String, rows: &mut Vec<Row>| {
        if para.is_empty() { return; }
        let mut w = Vec::new();
        wrap(para, 2, width, &mut w);
        for l in w { rows.push(Row { text: l, heading: false }); }
        para.clear();
    };
    for line in p.body.lines() {
        if let Some(h) = line.strip_prefix("## ") {
            flush(&mut para, &mut rows);
            if rows.last().is_some_and(|r| !r.text.is_empty()) { rows.push(Row { text: String::new(), heading: false }); }
            rows.push(Row { text: String::from(h), heading: true });
        } else if line.starts_with("  ") {
            flush(&mut para, &mut rows);
            if line.chars().count() <= width { rows.push(Row { text: String::from(line), heading: false }); }
            else {
                // too wide for the screen: wrap it at spaces, the continuation lines further in
                let lead = line.len() - line.trim_start().len();
                let mut w = Vec::new();
                wrap(line.trim_start(), lead + 4, width, &mut w);
                for (i, l) in w.into_iter().enumerate() { rows.push(Row { text: if i == 0 { String::from(&l[4..]) } else { l }, heading: false }); }
            }
        } else if line.is_empty() { flush(&mut para, &mut rows); }
        else { if !para.is_empty() { para.push(' '); } para.push_str(line); }
    }
    flush(&mut para, &mut rows);
    while rows.last().is_some_and(|r| r.text.is_empty()) { rows.pop(); }
    rows
}

/// A page as plain text (`man -p`).
pub fn plain(p: &Page, width: usize) -> String {
    let mut s = String::new();
    for r in render(p, width) { s.push_str(&r.text); s.push('\n'); }
    s
}

/// The index as plain text (`man -l`, `man -k`): a heading per group, one line per page.
pub fn index_text(pages: &[&Page]) -> String {
    let mut s = String::new();
    for g in Group::ALL {
        let mut first = true;
        for p in pages.iter().filter(|p| p.group == g) {
            if first { s.push_str(&format!("{}\n", g.title())); first = false; }
            s.push_str(&format!("  {:<12}{}\n", p.name, p.summary));
        }
        if !first { s.push('\n'); }
    }
    s
}
