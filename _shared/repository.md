# The repository - branches, commits and what stays out

- It is private. Making it public is the owner's decision, so write every file as if that could happen.
- One change, one branch. Several people and agents work at the same time, each in a clone of their own. Copies on this PC are
  in `.claude/`, which Git leaves out.
- `main` still holds only the C# dock. `installer` holds everything, and new work starts there until the owner has it on `main`.
- Commit messages say in one plain sentence what is different for the person using the dock. They name no tools or assistants,
  and neither does the README.
- Push finished work. The copy on GitHub is the only backup.
- Pictures in `screenshots/` are left out unless `.gitignore` names them. Add one only if it shows none of the owner's windows,
  files or desktop.
- Never commit settings files, keys or anything from the owner's user folder.
- If two rules clash, the owner's latest word wins. Change the rule here.
