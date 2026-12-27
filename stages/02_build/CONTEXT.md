# 02_build - write it on its own branch

One job: turn the approved design, or a clear bug, into code.

## Inputs
- Working (this run): `../../changes/{name}/CONTEXT.md`, and `design.md` beside it if the look changes
- Reference (every run): `../../map/CONTEXT.md`
- Reference (every run): `../../rust/NOTES.md`
- Reference (every run): `../../_shared/repository.md`

Do NOT load: the C# files, `rust/trial/`, or all of `rust/src/`. The map names the few files that matter.

## Process
1. If the look changes and `design.md` has no pick by the owner, stop and go back to 01.
2. Work in a clone or worktree of your own, on a branch of your own. Status: `build`.
3. Look up the files in the map. Read them, and what it lists under "Also moves".
4. Write a test that fails first where that is possible, then the code.
5. Run `cargo test --manifest-path rust/Cargo.toml`. It shows nothing on the screen.
6. Note a choice that others may want to change later in `rust/NOTES.md`. If a file is new or has a new job, correct the map.

## Outputs
- commits on the branch, named in `changes/{name}/CONTEXT.md`

## Check
`cargo test --manifest-path rust/Cargo.toml`, `python -I _tools/links.py` and `python -I _tools/map.py` all pass.
