# 01_design - show it before building it

One job: get the owner's pick on how something new looks and behaves.

## Inputs
- Working (this run): `../../changes/{name}/CONTEXT.md`, what was asked for
- Reference (every run): `../../_shared/look.md`

Do NOT load: source code, other changes, `rust/NOTES.md`.

## Process
1. Copy `_templates/change/` to `changes/{name}/` and fill in what was asked for, in the owner's words. Status: `design`.
2. Draw two or three options as pictures. They differ in idea, not only in color.
3. Show each in all three scenes, next to the dock in its real size.
4. Say what Windows doesn't allow, before the owner picks something that needs it.

## Outputs
- `design.md` -> `changes/{name}/`: the pick, what it does, and what was turned down and why

## Check
The owner looks at the pictures and picks one. Write their words and the date in `design.md`. No answer is not a yes.
