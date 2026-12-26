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

# Building on this

`dock.rs` owns the window that shows everything and passes messages on. `graphics.rs` draws glass, text and icons,
`popup.rs` is for small windows, `watch.rs` reads apps, battery, network, music and usage on its own thread,
`motion.rs` slides, `scenery.rs` surrounds something with a scene, and `settings.rs` keeps the choices. `panel.rs` is
an example of a larger part with its own window for the mouse and keyboard. `testing.rs` starts a dock with a pretended
mouse, so tests never touch real apps: `cargo test --test behaviour -- --ignored`.
