# Nova

A hobby operating system for ARM64 (UEFI), written from scratch and run in VirtualBox on Apple Silicon: a DOS-flavoured
shell, a Windows 3.1 style desktop, a file manager, editors, compilers, games, and a POSIX-style C library. Currently
mostly C, moving to Rust program by program ([plan](docs/RUST.md)).

![The Nova desktop](docs/screenshots/v0.5.50-10-desktop.png)

## Quick start
    brew install lld          # one-time (needs llvm too)
    make run                  # build and boot the VM "Nova" (macOS, VirtualBox 7, Apple Silicon)
    make test                 # host-side tests

Type `help` at the prompt, `nc` for the file manager, `gui` for the desktop. A prebuilt snapshot is on the
[releases page](https://github.com/bolshedvorsky/nova/releases) (`v1` = the last all-C state).

## What is in it
- **Kernel and shell**: UEFI application with a command registry, pipes, redirection, batch files, `PATH` lookup, and a
  persistent FAT disk mirrored in a RAM file store.
- **Every application is a separate program** in `/apps`: `nc` (file manager), `edit` and `nano`, MiniC (`cc`, `run`),
  Quine, our self-hosting C compiler, Doom, Nova Realms (RTS), Minesweeper, and the test programs.
- **Desktop**: the GUI is a system service (windows, mouse, keyboard); Program Manager, Clock, Calculator and a windowed
  Terminal are its clients.
- **C library and POSIX layer** (files, pipes, spawn, signals on raise, ...) over a kernel *services protocol*.
- **Rust**: a cargo workspace (`rust/`) with our own UEFI bindings and runtime; first programs run on the VM.
- **Logging** with levels (critical to verbose) per subsystem, a ring buffer plus `/nova.log`, the `log` command and a live Log Console window; screen resolution control, version stamp that counts prompts.

## Documentation
| Read | For |
|---|---|
| [docs/USING.md](docs/USING.md) | shell, files, keyboard, desktop, file manager, editors |
| [docs/PROGRAMMING.md](docs/PROGRAMMING.md) | native programs, C library, POSIX layer, MiniC, Quine |
| [docs/GAMES.md](docs/GAMES.md) | Doom, Nova Realms, Minesweeper |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | source layout, build and test, versioning, adding a module |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | diagrams: layers, boot, program execution, files, GUI, Rust crates |
| [docs/DIRECTIONS.md](docs/DIRECTIONS.md) | principles, roadmap, what is verified where |
| [docs/LOGGING.md](docs/LOGGING.md) | log levels, facilities, the `log` command, log console |
| [docs/RUST.md](docs/RUST.md) | the Rust migration plan and status |
| [docs/IDEAS.md](docs/IDEAS.md) | key concepts and the idea backlog |
| [docs/TESTING.md](docs/TESTING.md) | boot it and check everything (VM checklist) |
| [docs/HISTORY.md](docs/HISTORY.md) | screenshots of each major iteration |
| [docs/PROMPTS.md](docs/PROMPTS.md) | every request that built this, in order (feeds the version number) |
| [CLAUDE.md](CLAUDE.md) | instructions for working on the project with Claude Code |

**Versioning:** `Nova 0.5.<prompts>`, where the last number is the count of logged prompts.
