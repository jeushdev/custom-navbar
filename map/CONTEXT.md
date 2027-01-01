# The map - which file does what, and what else moves

One screen instead of a card per file: each file in `rust/src/` already says its job in its first lines, and those win over
this map. Checked on 2026-12-27.

## Names that mean two things
- **Dockcraft** is the product and the Rust program. **CustomDock** is the C# program.
- **Panel**: `panel.rs` is the Start panel, `status_panel.rs` the battery and quick settings.
- **Card**: `card.rs` is a piece of glass with its own window, `widget_cards.rs` says what is on a desktop widget.
- **Scene**: `scene.rs` draws it, `scenery.rs` makes it grow and move, `switch_scene.rs` is what Alt+Tab shows.
- **Settings**: `settings.rs` keeps the dock's choices, `saved.rs` writes them to a file safely, `quick_settings.rs` changes Windows, `pages.rs` lists pages of Windows Settings.

## The Rust dock: in force

Paths are in `rust/src/`. "Also moves" is the first ring only.

| Part | Files | Also moves |
|---|---|---|
| The dock: place, clicks, dragging, menu | `dock.rs` with one file per job in `dock/` (`dock/showing.rs`, `dock/dragging.rs`, `dock/menus.rs`, `dock/tips.rs`, `dock/tray_list.rs`, `dock/start_panel.rs`, `dock/switching.rs`, `dock/customizing.rs`), `hiding.rs`, `screens.rs`, `motion.rs`, `layout.rs`, `view.rs`, `menu.rs`, `popup.rs` | A new menu entry shifts the numbers in both tests, such as `FIRST_ENTRY`. The window title `Dockcraft` is how `install.rs`, `testing.rs` and `switch.ps1` find the dock |
| Drawing | `graphics.rs`, `canvas.rs`, `icon.rs`, `beat.rs` | Everything seen. Measure afterwards |
| Scenery | `scene.rs`, `scenery.rs` | Dock, Start panel, bar, widgets, Alt+Tab. `tests/scenes.rs` compares each frame with `tests/scenes.txt`, made from the C# scene by `check-scenes` |
| Apps and windows | `apps.rs`, `windows_list.rs`, `pins.rs`, `newcomer.rs`, `opening.rs` | Dock, Start panel, Alt+Tab, and what a new person starts with. Whatever opens something through Windows goes through `opening.rs`, never straight from the dock's own thread |
| Scenes that people make | `design.rs`, `scene_files.rs`, `starters.rs`, `own_art.rs`, `own_widgets.rs`, `maker.rs`, `maker_window.rs`, `dock/making.rs` | `design.rs` reads text from anywhere. Its words are in people's files, so renaming one breaks their scenes. `own_art.rs` and `own_widgets.rs` draw for the dock, bar, widgets and Alt+Tab. `rust/tests/pictures.rs` checks that the ready scenes stay the same |
| Start panel | `panel.rs`, `lookup.rs`, `search.rs`, `files.rs`, `pages.rs`, `text_box.rs`, `power.rs` | `text_box.rs` is also what people type in on widgets |
| Keys and Alt+Tab | `keys.rs`, `input.rs`, `switcher.rs`, `switch_scene.rs` | `input.rs` is used nearly everywhere the mouse is |
| Tray, taskbar and coming back after a crash | `tray.rs`, `taskbar.rs`, `recovery.rs`, `problems.rs` | The second process that brings the taskbar back, started in `main.rs`. `problems.rs` says and writes down what went wrong, also for the installer |
| Readings | `watch.rs`, `status.rs`, `usage.rs`, `dates.rs` | Dock, status bar and its panel, widgets |
| Screen readers | `readable.rs`, `dock/reading.rs`, `widgets/reading.rs` | Each window lists its things in a `things` function next to its drawing: something new to click needs a name there. `rust/tests/reading.rs` reads real docks |
| Status bar and its panel | `status_bar.rs`, `status_panel.rs`, `status_art.rs`, `card.rs`, `quick_settings.rs`, `dock/status_area.rs` | `card.rs` is also the installer's window. `motion.rs` moves the bar when it is dragged, as it does the dock. The dock leaves out what the bar shows |
| Pop-ups of Windows, and menus for devices, languages, recent files and Start | `flyouts.rs`, `devices.rs`, `languages.rs`, `recent.rs`, `system_menu.rs` | They open from the dock and the status bar: `dock.rs`, `dock/status_area.rs`, `status_panel.rs`. `flyouts.rs` finds the pop-ups by names inside Windows, which an update of Windows can change |
| Desktop widgets | `widgets.rs` with `widgets/mouse.rs` and `widgets/typing.rs`, `widget_cards.rs`, `widget_art.rs`, `widget_readings.rs`, `widget_state.rs` | A new one needs a `Kind`, a card and a drawing, and a menu entry comes with it. Names in `widget_state.rs` are in people's saved files |
| Choices | `settings.rs`, `saved.rs`, `look.rs`, `customize.rs` | Names in `settings.rs` and `look.rs` are in people's saved files, so renaming one loses their choice. New choices need a row in `customize.rs` |
| Installing | `install.rs`, `install_window.rs`, `claude_code.rs`, `registry.rs`, `main.rs`, `rust/installer/` | Other programs' settings and the registry. Flags in `main.rs` are used by tests, the installer and people's saved settings |
| Tests | `testing.rs`, `dock/answers.rs`, `rust/tests/` | `dock/answers.rs` and `widgets.rs` answer its messages. `measure.rs` and the installer's test use it too |

Checks by hand: `rust/src/bin/facts.rs` tells what the dock finds on this PC, without names.

## Other areas

| Area | State |
|---|---|
| `csharp/` | The first version. The owner uses the Rust dock since 2026-12-27 and keeps this one as the backup. `Scene.cs` and `DockSettings.cs` are also compiled by `rust/check-scenes` |
| `rust/trial/src/bin/measure.rs` | In force |
| `rust/trial/src/bin/strips.rs` | In force. Draws the title, the buttons and the strips in the README from the scenery in `scene.rs`: `strips screenshots` |
| `_archive/rust-trial/` | The small docks of the trial that chose Rust. Nothing is built on it |
| `screenshots/` | Pictures for the README |

## What points in from outside

Nothing in the repository shows these, and they break silently:

- Windows starts the dock in use by its full path (registry value `CustomDock`, or `Dockcraft` after switching).
- The status line setting of the plan usage runs a dock by its full path too.
- `rust/installer/switch.ps1` expects its own copy of the repository in `.claude/{copy}/` and the C# dock in `bin/Release` of the
  project folder, four folders up.
- Saved choices of people are in `.dockcraft` in their user folder, those of the C# dock in `.custom-dock`.
