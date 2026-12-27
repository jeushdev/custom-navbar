"""Check that map/CONTEXT.md names every source file of the dock, and none that is gone. Exit 1 if not.

Run from anywhere: python -I _tools/map.py
"""
import re
import sys
from pathlib import Path

root = Path(__file__).resolve().parent.parent
source = root / "rust" / "src"
text = (root / "map" / "CONTEXT.md").read_text(encoding="utf-8")
named = set(re.findall(r"`([\w/.-]+\.(?:rs|ps1|txt|cs|csproj))`", text))

# lib.rs only lists the others.
files = {path.relative_to(source).as_posix() for path in source.rglob("*.rs")} - {"lib.rs"}
places = [source, root, root / "csharp", root / "rust", root / "rust" / "installer", root / "rust" / "trial" / "src" / "bin"]

problems = [f"not in the map: rust/src/{name}" for name in sorted(files) if name not in named and f"rust/src/{name}" not in named]
problems += [f"in the map, but gone: {name}" for name in sorted(named) if not any((place / name).exists() for place in places)]
print("\n".join(problems + [f"{len(files)} files, {len(problems)} problems"]))
sys.exit(bool(problems))
