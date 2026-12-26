# Choices made while building

Easy to change later. Newest last.

- Menus are Windows' own popup menus in dark, so they look slightly different from those of the C# dock.
- All visuals live in one window that clicks go through. An empty window under the dock takes the mouse.
- Tooltips show beside the dock instead of at the mouse, so they never cover an icon.
- The switcher shows live previews only. The C# dock also took still pictures, because its frames lagged behind the
  previews. Here both move in the same step.
- If drawing fails, for example because the graphics driver was updated, a new dock takes over. If that one fails within
  30 seconds, it gives up and the Windows taskbar comes back.
- If the safeguard process ends, the dock starts a new one. Without a safeguard the taskbar is never hidden.
- Both docks share their settings file and refuse to run at the same time.
- The Customize window opens from the dock's menu. All choices start out as the original look, count at once and are saved
  under `Look` in the settings file. The C# dock drops them when it saves its own settings.
- A dock that would be too long for its side of the screen is drawn smaller until it fits.
- Without scenery, Alt+Tab still uses the scene that was chosen last.
- Someone new is a person without a settings file. The dock starts with File Explorer, their web browser and what is pinned
  to their Windows taskbar, takes no keys from Windows, shows Claude usage only if it has been read before, and opens the
  setup: the same window as Customize, with the pages of `setup_pages`.
- Apps from the Microsoft Store that are pinned to the Windows taskbar have no shortcut to read, so they aren't found.
- The web search asks the default browser, which uses the person's own search engine. For browsers without a known way to
  ask, it opens Google.
- Still missing for other people: connecting Claude Code's status line and starting with Windows. Both need the place where
  the installer puts the program.
- The status bar is on by default. While it is on, the dock leaves out Claude usage, network, battery and time.
- Windows has no official way for programs to switch battery saver, do not disturb or night light. Those open the page in
  Settings.
- The brightness is only set for the power source in use, as Windows' own slider does.
- With the dock at the top, "Top middle" puts the status bar at the top right.
- Widgets lie on the desktop behind all apps, and clicks bring none of them forward. Someone who starts out sees Music, Focus
  timer and Buddy. The rest is in the dock's menu and in Customize.
- Widgets find a free place by themselves, from the right. On a small screen the last ones land on top of others. A list of
  tasks keeps room for a few more. Dragged widgets keep their distance to the nearest corner of the screen.
- A widget that is covered by apps stands still.
- The weather comes from Open-Meteo.com, and nothing is asked before the person types a town. The town is then sent there,
  and its place with every later question. It goes through WinHTTP, because Windows' newer web client refuses the
  certificate of that service, although it is valid.
- What the widgets keep is in `widgets.json` beside the settings, as plain text. If it can't be read, a copy stays as
  `widgets.unreadable.json`.
- "Show desktop" (Windows+D) hides all usual windows. The widgets notice it and come back, but that is not tested, since a
  test would hide the person's own windows.

# Building on this


To add settings, add a page or a row to `pages` in `customize.rs`, with an `Action` for each option. The window shows them,
handles the mouse and keyboard, and is drawn again after every action. A page has room for about 420 units and doesn't
scroll yet. Use `Graphics::style()` for the chosen glass color, corners and highlight color.


`card.rs` is a piece of glass with a window of its own and scenery on its edge. `status_bar.rs` and `status_panel.rs` use it,
`status_art.rs` draws their pictures, `quick_settings.rs` changes Wi-Fi, Bluetooth, volume and brightness, and
`dock/status_area.rs` connects them to the dock. Tests can run beyond the left edge of all screens, where nobody sees them.

`widgets.rs` shows the widgets in one window that clicks go through, with an empty window under each for the mouse and
keyboard. `widget_cards.rs` says what is where on each, from what `widget_state.rs` keeps and `widget_readings.rs` finds out,
and `widget_art.rs` draws the pictures on the pixel `canvas.rs`. A new widget needs a `Kind`, a card and a drawing.
`cargo test --test widgets -- --ignored` tries them out beyond the left edge of all screens. With DOCKCRAFT_TESTS_UNSEEN set,
the dock's own tests run there too. `measure widgets` in `trial` tells what they cost.

`dock.rs` owns the window that shows everything and passes messages on. `graphics.rs` draws glass, text and icons,
`popup.rs` is for small windows, `watch.rs` reads apps, battery, network, music and usage on its own thread,
`motion.rs` slides, `scenery.rs` surrounds something with a scene, and `settings.rs` keeps the choices. `panel.rs` is
an example of a larger part with its own window for the mouse and keyboard. `testing.rs` starts a dock with a pretended
mouse, so tests never touch real apps: `cargo test --test behaviour -- --ignored`. Several copies of the tests can run at
once, each with files and sample windows of its own.
