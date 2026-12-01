# Nova

[![build](https://github.com/bolshedvorsky/nova/actions/workflows/build.yml/badge.svg)](https://github.com/bolshedvorsky/nova/actions/workflows/build.yml) [![test](https://github.com/bolshedvorsky/nova/actions/workflows/test.yml/badge.svg)](https://github.com/bolshedvorsky/nova/actions/workflows/test.yml)

A hobby operating system for ARM64 (UEFI), written from scratch and run in VirtualBox on Apple Silicon: a DOS-flavoured
shell, an indigo Windows 2000 style desktop, a file manager, editors including a code editor that builds and runs Rust with one key, a self-hosting Rust compiler and games. The kernel and all programs are written in
Rust ([story](docs/RUST.md)); Doom (a port) stays C. `nrc`, our self-hosting Rust compiler ([docs/NRC.md](docs/NRC.md)), compiles Rust programs on Nova itself.

![The Nova desktop](docs/screenshots/v0.5.50-10-desktop.png)

## Quick start
    brew install lld          # one-time (needs llvm too; Rust: rustup + target aarch64-unknown-uefi)
    make run                  # build and boot the VM "Nova" (macOS, VirtualBox 7, Apple Silicon)
    make test                 # host-side tests (also run on every push by GitHub Actions)

Type `help` at the prompt, `nc` for the file manager, `gui` for the desktop. A prebuilt snapshot is on the
[releases page](https://github.com/bolshedvorsky/nova/releases) (`v1` = the last all-C state).

## What is in it
- **Kernel and shell** (Rust, `kernel`): UEFI application with a command registry, pipes, redirection, batch files,
  `PATH` lookup, and a persistent FAT disk mirrored in a RAM file store.
- **Every application is a separate program** in `/apps`: `nc` (file manager), `edit` and `nano`, **`code`** (a GUI code editor: Rust syntax colours, Run = build with `nrc` and run, output panel), Nova Realms
  (RTS), Minesweeper and the diagnostics (`probe`, `gopmodes`, `systest`) in Rust; Doom in C; `nrc` is a self-hosting compiler for a Rust subset (it compiles itself on Nova).
- **Desktop**: an indigo, Windows 2000 style desktop (the GUI is a system service: windows, mouse, keyboard, a taskbar along the top
  with a **Nova menu** that works like a start menu); Files (a file manager), Clock, Calculator, a windowed Terminal, the Code Editor, Minesweeper and the
  Log Console are its clients, all built on one standard shell and widget set (`nova-gui::ui`, [docs/PROGRAMMING.md](docs/PROGRAMMING.md)).
- **Runtime**: our own Rust crates (UEFI and services bindings, allocator, software text console, GUI library; no third-party
  crates) over a kernel *services protocol*; a C library with a POSIX layer for the C programs.
- **Logging** with levels (critical to verbose) per subsystem, a ring buffer plus `/nova.log`, the `log` command and a live Log Console window; screen resolution control, version stamp that counts prompts.

## Documentation
| Read | For |
|---|---|
| [docs/USING.md](docs/USING.md) | shell, files, keyboard, desktop, file manager, editors (incl. the code editor) |
| [docs/PROGRAMMING.md](docs/PROGRAMMING.md) | Rust programs, the C library and POSIX layer (Doom), nrc |
| [docs/GAMES.md](docs/GAMES.md) | Doom, Nova Realms, Minesweeper |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | source layout, build and test, versioning, adding a module |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | diagrams: layers, boot, program execution, files, GUI, Rust crates |
| [docs/DIRECTIONS.md](docs/DIRECTIONS.md) | principles, roadmap, what is verified where |
| [docs/LOGGING.md](docs/LOGGING.md) | log levels, facilities, the `log` command, log console |
| [docs/NRC.md](docs/NRC.md) | nrc: the self-hosting Rust-subset compiler that ships in Nova |
| [docs/RUST.md](docs/RUST.md) | the Rust migration: plan, phases, what was deleted and what stays C |
| [docs/IDEAS.md](docs/IDEAS.md) | key concepts and the idea backlog |
| [docs/TESTING.md](docs/TESTING.md) | boot it and check everything (VM checklist) |
| [docs/HISTORY.md](docs/HISTORY.md) | screenshots of each major iteration |
| [docs/PROMPTS.md](docs/PROMPTS.md) | every request that built this, in order (feeds the version number) |
| [CLAUDE.md](CLAUDE.md) | instructions for working on the project with Claude Code |

**Versioning:** `Nova 0.6.<prompts>`, where the last number is the count of logged prompts (0.5.x was the Program Manager era, 0.6 is the Windows 2000 desktop).
