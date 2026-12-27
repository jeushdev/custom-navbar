# Moves

The owner said yes to the first two on 2026-12-27, and they are done:

| From | To | Why |
|---|---|---|
| root `*.cs`, `*.xaml`, `CustomDock.csproj`, `app.manifest` | `csharp/` | The root shows only the layout and one program |
| `rust/trial/src/bin/dock.rs`, `hard.rs`, `overlay.rs`, `rust/trial/src/scene.rs` | `_archive/rust-trial/` | The trial is over, only `measure.rs` is used |

Still an idea: parts of `rust/NOTES.md` (choices, signing, measurements) in files of their own, so that a build step reads a
third of it. `NOTES.md` is named in `stages/`, `_shared/` and `map/`.

## Stays where it is

- The project folder, `bin/Release` in it, and the copies in `.claude/`, above all `rust-dock`. The C# dock runs from there and is
  the backup, and `switch.ps1` finds both docks by those paths. Moving the C# source files leaves `bin/Release` alone.
- `rust/`. Nothing is gained by moving it, and `switch.ps1` counts folders from there.
