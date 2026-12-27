# Dockcraft - where everything lives

A glass dock for Windows 11 with pixel scenery that can take the place of the taskbar. What leaves this repository is a dock
that runs on the owner's PC and an installer for other people. The Rust dock in `rust/` is the one being built. The C# files
in `csharp/` are the first version, which stays as the backup.

## Where things live

| Folder | What it holds |
|---|---|
| `rust/` | the dock, its tests, its installer (`installer/`) and the measuring tool (`trial/`) |
| `csharp/` | the C# dock: leave it alone unless a task is about it |
| [map/](map/CONTEXT.md) | which file does what, and what else moves when it changes |
| `stages/` | the four steps of a change; [CONTEXT.md](CONTEXT.md) shows them on one screen |
| `changes/` | one folder per change, with its status |
| `_archive/` | the trial that chose Rust, kept for reference |
| `_shared/` | rules that hold for every change: [look](_shared/look.md), [safe testing](_shared/testing.md), [repository](_shared/repository.md) |
| `_templates/change/` | copy this to start a change |
| `_tools/` | `links.py` checks every link and input path here, `map.py` that the map names every source file, `check.ps1` runs these and all tests that show nothing |

## Route by task

| If the task is | Go to |
|---|---|
| something new, or a different look | [01_design](stages/01_design/CONTEXT.md) |
| a bug, or a change whose look stays the same | [02_build](stages/02_build/CONTEXT.md) |
| "does it work", "what does it cost" | [03_check](stages/03_check/CONTEXT.md) |
| merging, the installer, switching docks | [04_release](stages/04_release/CONTEXT.md) |
| "where is", "what would this break" | [map](map/CONTEXT.md) |
| "where are we" | run `grep -r "^status:" changes` |

## Never

- Move or rename the project folder, `bin/Release` or a copy of the repository: a running dock and scripts use those paths.
- Go on to the next stage before the check of the last one has passed.
