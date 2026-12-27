# 03_check - prove that it works and what it costs

One job: find out whether the built change does what was agreed, without touching the owner's apps.

## Inputs
- Working (this run): `../../changes/{name}/CONTEXT.md`, and `design.md` beside it if there is one
- Reference (every run): `../../_shared/testing.md`

Do NOT load: source code, unless a test fails.

## Process
1. Read the rules in `testing.md` before starting anything that opens a window. Status: `check`.
2. Run the behaviour and widget tests, as `testing.md` says.
3. If it moves, draws or reads something regularly, measure it against the version before.
4. If it can be seen, take pictures in the three scenes and compare them with the design.
5. List what was not tested. "Not tested" is a result; leaving it out is not.

## Outputs
- `check.md` -> `changes/{name}/`: first line `pass` or `fail: <why>`, then the numbers and what is untested

## Check
The first line of `check.md` is `pass`. On `fail`, go back to 02.
