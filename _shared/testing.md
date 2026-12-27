# Safe testing - rules and commands

The PC that runs the tests is the one the owner works on.

## Rules
- Click, type and take pictures only in windows the test opened itself. Check that one of them is in front, or under the mouse,
  before every key and click. If not, stop.
- Tests that use the real mouse or keyboard run only while the PC is idle, and stop when a person touches either. Read the
  idle time with Win32 `GetTickCount`; the one of .NET leaves out sleep.
- Never switch Wi-Fi or Bluetooth, sign out or shut down. Ask the owner to try those.
- Never stop the dock that is in use. Test docks get their own settings file and screen area, so both can run.

## Commands, from the root of the repository

Everything that shows nothing on the screen, as below, with the code style and the links of these documents:

```powershell
./_tools/check.ps1
```

Quick, shows nothing:

```powershell
cargo test --manifest-path rust/Cargo.toml
```

The real dock with a pretended mouse, left of all screens where nobody sees it:

```powershell
$env:DOCKCRAFT_TESTS_UNSEEN = 1
cargo test --manifest-path rust/Cargo.toml --test behaviour -- --ignored
cargo test --manifest-path rust/Cargo.toml --test widgets -- --ignored
cargo test --manifest-path rust/Cargo.toml --test maker -- --ignored
cargo test --manifest-path rust/Cargo.toml --test reading -- --ignored
```

Long use, about ten minutes, also out of sight. It does everything many times over and fails if memory or handles keep growing:

```powershell
cargo test --manifest-path rust/Cargo.toml --test endurance -- --ignored --nocapture
```

The finished installer, in a folder for temporary files. It shows windows, so ask first:

```powershell
cargo test --manifest-path rust/installer/Cargo.toml -- --ignored
```

## Measuring
- `measure` in `rust/trial/src/bin/measure.rs` does it. `own` works out of sight at any time. The other modes cover a screen, so
  they need an idle PC.
- Compare processor cycles, not processor time: Windows counts that in steps of 16 ms, which gave results that contradicted
  each other. Take turns between the old and the new version.
- Count Windows' compositor too. It does most of the work, and goes by how often something changes on the screen.
- The latest numbers are at the end of [NOTES.md](../rust/NOTES.md).
