# How a change moves through Dockcraft

Agree on the look, build it apart from the rest, prove it works, then let the owner have it.

| Stage | Job | Ends when |
|---|---|---|
| [01_design](stages/01_design/CONTEXT.md) | show what it will look like | the owner picks one |
| [02_build](stages/02_build/CONTEXT.md) | write it on its own branch | the quick tests pass |
| [03_check](stages/03_check/CONTEXT.md) | prove it works and what it costs | the full tests pass |
| [04_release](stages/04_release/CONTEXT.md) | merge it and put it in use | the owner has tried it |

A change that alters nothing people see starts at 02.

Same for every change: `_shared/`, `rust/NOTES.md`, `map/`. New for each change: its folder in `changes/` and its branch.

**One difference from the usual layout:** stages have no `output/` folder. Several changes are often under way at once and
would overwrite each other there. So every stage writes to the folder of its change, `changes/{name}/`.

**Status** is the `status:` line in `changes/{name}/CONTEXT.md`: `design`, `build`, `check`, `release`, `done` or `dropped`. It
names the stage the change is in now. Work from before this layout has no folder there; its history is in Git.
