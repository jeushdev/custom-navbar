pass

# icm-layout - what was checked

| What | Result |
|---|---|
| `_tools/links.py`, `_tools/map.py` | every link resolves, all 55 source files are in the map |
| quick tests | 69 pass |
| widget tests, out of sight | 3 pass |
| dock tests, out of sight | 17 of 19 pass, on code this change didn't touch |

A first full run failed and its output was not kept. In the second and three runs alone, `installs_with_one_click` failed four times out of four ("the
installer does not close"). `customizes_the_dock` failed once with all
tests running together, and passed three times alone.

**Not tested:** the finished installer, `switch.ps1`, the modes of `measure`, and the layout with a real new task.
