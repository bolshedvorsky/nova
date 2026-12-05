# Nova

A hobby operating system for ARM64 (UEFI), written from scratch and run in UTM on Apple Silicon: a Unix-flavoured
shell, an indigo desktop with a taskbar and a start menu, a file manager, editors including a code editor that builds and runs Rust with one key, a self-hosting Rust compiler and games. The kernel and all programs are written in
Rust ([story](docs/RUST.md)); Doom (a port) stays C. `nrc`, our self-hosting Rust compiler ([docs/NRC.md](docs/NRC.md)), compiles Rust programs on Nova itself.

![The Nova desktop: nrc building and running an Advent of Code solution in the Terminal, with Clock and Calculator](docs/screenshots/v0.6.195-terminal-aoc.png)

## Quick start
Step by step, with the one-time setup: **[docs/QUICKSTART.md](docs/QUICKSTART.md)**.

    make everything           # build
    make run                  # build and boot the VM "Nova" (macOS, UTM, Apple Silicon)
    make test                 # host-side tests

Type `help` at the prompt, `nc` for the file manager, `gui` for the desktop. A prebuilt snapshot is on the
[releases page](https://github.com/bolshedvorsky/nova/releases) (`v1` = the last all-C state).

## What is in it
- **Kernel and shell** (Rust, `kernel`): UEFI application with a command registry, pipes, redirection, batch files,
  `PATH` lookup, and a persistent FAT disk mirrored in a RAM file store.
- **Every application is a separate program** in `/bin`: `nc` (file manager), `edit` and `nano`, **`code`** (a GUI code editor: Rust syntax colours, Run = build with `nrc` and run, output panel), Nova Realms
  (RTS), Minesweeper and the diagnostics (`probe`, `gopmodes`, `systest`) in Rust; Doom in C; `nrc` is a self-hosting compiler for a Rust subset (below).
- **Desktop** (its own program, `/bin/desktop`): windows, mouse, keyboard and a taskbar along the top with a **Nova menu** that
  works like a start menu, in the Terminus 8x16 font; Files, Clock, Calculator, a windowed Terminal, the Code Editor, Minesweeper,
  the Log Console and an Activity Monitor are its clients, all built on one standard shell and widget set (`nova-gui::ui`, [docs/PROGRAMMING.md](docs/PROGRAMMING.md)).
- **nrc**: a compiler for a subset of Rust that compiles itself on Nova. It checks types, exhaustive `match`, `mut` and
  initialisation (no borrow checker, no generics yet). Its test bench includes solutions to all 12 days of
  [Advent of Code 2025](tools/nrc/examples/aoc2025/README.md).
- **Runtime**: our own Rust crates (UEFI and services bindings, allocator, software text console, GUI library; no third-party
  crates; the one third-party piece in the tree is the [Terminus font](libs/nova-tui/OFL.TXT)) over a kernel *services protocol*; a C library with a POSIX layer for the C programs.
- **Two cores:** Nova runs on the first; programs can hand compute work to the second (`cores`).
- **Logging** with levels (critical to verbose) per subsystem, a ring buffer plus `/var/log/nova.log`, the `log` command and a live Log Console window; screen resolution control, version stamp that counts prompts.

## Documentation
| Read | For |
|---|---|
| [docs/QUICKSTART.md](docs/QUICKSTART.md) | from a fresh clone to a running system, and first commands |
| [docs/USING.md](docs/USING.md) | shell, files, keyboard, desktop, file manager, editors (incl. the code editor) |
| [docs/PROGRAMMING.md](docs/PROGRAMMING.md) | Rust programs, the C library and POSIX layer (Doom), nrc |
| [docs/FILESYSTEM.md](docs/FILESYSTEM.md) | the Linux-like directory layout of the disk (/bin /etc /root /var/log ...) |
| [docs/GAMES.md](docs/GAMES.md) | Doom, Nova Realms, Minesweeper |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | source layout, build and test, versioning, adding a module |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | diagrams: layers, boot, program execution, files, GUI, Rust crates |
| [docs/DIRECTIONS.md](docs/DIRECTIONS.md) | principles, roadmap, what is verified where |
| [docs/LOGGING.md](docs/LOGGING.md) | log levels, facilities, the `log` command, log console |
| [docs/NETWORK.md](docs/NETWORK.md) | networking: the `netd` service, the Unix tools (`ping`, `wget`, ...) and the `nova-net` stack |
| [docs/NRC.md](docs/NRC.md) | nrc: the self-hosting Rust-subset compiler that ships in Nova |
| [docs/RUST.md](docs/RUST.md) | the Rust migration: plan, phases, what was deleted and what stays C |
| [docs/IDEAS.md](docs/IDEAS.md) | key concepts and the idea backlog |
| [docs/TESTING.md](docs/TESTING.md) | boot it and check everything (VM checklist) |
| [docs/HISTORY.md](docs/HISTORY.md) | screenshots of each major iteration |
| [docs/PROMPTS.md](docs/PROMPTS.md) | every request that built this, in order (feeds the version number) |
| [CLAUDE.md](CLAUDE.md) | instructions for working on the project with Claude Code |

**Versioning:** `Nova 0.7.<prompts>`, where the last number is the count of logged prompts (0.5.x was the Program Manager era, 0.6 the Windows 2000 desktop, 0.7 networking).
