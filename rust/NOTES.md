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
- The status bar is on by default. While it is on, the dock leaves out Claude usage, network, battery and time.
- Windows has no official way for programs to switch battery saver, do not disturb or night light. Those open the page in
  Settings.
- The brightness is only set for the power source in use, as Windows' own slider does.
- With the dock at the top, "Top middle" puts the status bar at the top right.

# Building on this

To add settings, add a page or a row to `pages` in `customize.rs`, with an `Action` for each option. The window shows them,
handles the mouse and keyboard, and is drawn again after every action. A page has room for about 420 units and doesn't
scroll yet. Use `Graphics::style()` for the chosen glass color, corners and highlight color.


`card.rs` is a piece of glass with a window of its own and scenery on its edge. `status_bar.rs` and `status_panel.rs` use it,
`status_art.rs` draws their pictures, `quick_settings.rs` changes Wi-Fi, Bluetooth, volume and brightness, and
`dock/status_area.rs` connects them to the dock. Tests can run beyond the left edge of all screens, where nobody sees them.

`dock.rs` owns the window that shows everything and passes messages on. `graphics.rs` draws glass, text and icons,
`popup.rs` is for small windows, `watch.rs` reads apps, battery, network, music and usage on its own thread,
`motion.rs` slides, `scenery.rs` surrounds something with a scene, and `settings.rs` keeps the choices. `panel.rs` is
an example of a larger part with its own window for the mouse and keyboard. `testing.rs` starts a dock with a pretended
mouse, so tests never touch real apps: `cargo test --test behaviour -- --ignored`.
