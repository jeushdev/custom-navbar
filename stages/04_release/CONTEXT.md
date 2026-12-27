# 04_release - put it in the owner's hands

One job: merge a checked change and let the owner use it.

## Inputs
- Working (this run): `../../changes/{name}/check.md`
- Reference (every run): `../../_shared/repository.md`

For the installer or signing, read "Signing the installer" and "Building on this" in `rust/NOTES.md`.

Do NOT load: source code, designs.

## Process
1. If `check.md` doesn't start with `pass`, stop. Status: `release`.
2. Merge the branch and run the tests of 02 again on the result. Push it.
3. For an installer, run `rust/installer/build.ps1`. The file lands in `rust/installer/out/`.
   For a download, push a tag with the version in `rust/Cargo.toml`, such as `v0.1.0`. GitHub then builds the installer and puts
   it in a draft release that only the owner sees. Publishing it is the owner's decision.
4. Ask the owner before switching docks, turning autostart on or off, or giving the installer to anyone.
5. To switch this PC, run `rust/installer/switch.ps1` in a normal terminal. `-Check` only looks, `-Back` returns to the C# dock.

## Outputs
- the merged commit, named in `changes/{name}/CONTEXT.md`, and what the owner said about it

## Check
The owner has used it and says it is good. Only then is the status `done`.
