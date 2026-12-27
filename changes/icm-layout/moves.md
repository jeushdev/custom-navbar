# Moves for later - proposed, none made

Do these only after the pop-ups are merged and the PC runs the Rust dock, and only with the owner's yes. Each is a change of
its own.

| From | To | Why | What points at it |
|---|---|---|---|
| root `*.cs`, `*.xaml`, `CustomDock.csproj`, `app.manifest` | `csharp/` | The root then shows only the layout and one program | `rust/check-scenes/check-scenes.csproj` (two paths), and the build commands in the README, which is not committed yet. The next build lands in `csharp/bin/` |
| `rust/trial/src/bin/dock.rs`, `hard.rs`, `overlay.rs`, `rust/trial/src/scene.rs` | `_archive/rust-trial/` | The trial is over, only `measure.rs` is used | `rust/trial/Cargo.toml`. The `trial` mode of `measure.rs` needs a look first |
| parts of `rust/NOTES.md` | choices, signing and measurements in files of their own | A build step then reads a third of it | `NOTES.md` is named in `stages/`, `_shared/` and `map/` |

## Stays where it is

- The project folder, `bin/Release` in it, and the copies in `.claude/`, above all `rust-dock`. The C# dock runs from there and is
  the backup, and `switch.ps1` finds both docks by those paths. Moving the C# source files leaves `bin/Release` alone.
- `rust/`. Nothing is gained by moving it, and `switch.ps1` counts folders from there.
