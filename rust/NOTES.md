# Notes for people who work on the dock

## Choices made while building

Easy to change later. Newest last.

- Menus are Windows' own popup menus in dark, so they look slightly different from those of the C# dock.
- All visuals live in one window that clicks go through. An empty window under the dock takes the mouse.
- Tooltips show beside the dock instead of at the mouse, so they never cover an icon.
- The switcher shows live previews only. The C# dock also took still pictures, because its frames lagged behind the
  previews. Here both move in the same step.
- What the dock keeps is replaced in one step by `saved.rs`. A file that can't be read stays beside it as `*.unreadable.json`.
- If drawing fails, for example because the graphics driver was updated, a new dock takes over. The next ones wait 2, 10 and
  30 seconds. If the fourth fails within 30 seconds too, the Windows taskbar stays. `recovery.rs` counts.
- After that the dock says so in a message. What went wrong is in `problems.log` beside the settings, which never leaves the PC.
- On a Windows before 11 the installer and the dock only say that they need Windows 11. Older ones can't draw the glass.
- After a crash the safeguard brings the taskbar back and starts a new dock. It doesn't after Ctrl+Alt+B or Task Manager.
  There is only a safeguard while the taskbar is hidden.
- A music player gets 0.4 seconds to answer, so one that hangs doesn't hold up the clock and the apps.
- The Start menu is read again if it was empty, as can happen right after signing in, and when an unknown program opens.
- The dock asks for the keys again every 30 seconds, because Windows drops a listener that was slow without saying so.
- When the screen or its scaling changes, whatever is open closes, except Customize, which opens again at its new place.
- If the safeguard process ends, the dock starts a new one. Without a safeguard the taskbar is never hidden.
- This dock keeps its settings in `~/.dockcraft`. The first time, it copies those of the C# dock from `~/.custom-dock`, and it
  never writes there. After that, a change in one doesn't reach the other. Both refuse to run at the same time.
- The plan usage of Claude is read from whichever of the two folders has the newer file, because Claude Code may still tell
  the C# dock.
- The Customize window opens from the dock's menu. All choices start out as the original look, count at once and are saved
  under `Look` in the settings file. The C# dock drops them when it saves its own settings.
- A dock that would be too long for its side of the screen is drawn smaller until it fits.
- Without scenery, Alt+Tab still uses the scene that was chosen last.
- Scenes that people made are files in `scenes` beside the settings, and `OwnScene` in the settings names the one in use. If it
  can't be read, the dock wears the ready scene that was chosen last. The glass color belongs to such a scene.
- The scene maker keeps every change at once. Its request for an AI chat goes through the clipboard, so the dock itself asks
  nobody.
- Someone new is a person without a settings file. The dock starts with File Explorer, their web browser and what is pinned
  to their Windows taskbar, takes no keys from Windows, shows Claude usage only if it has been read before, and opens the
  setup: the same window as Customize, with the pages of `setup_pages`.
- The first page of the setup asks whether the dock takes the place of the Windows taskbar. "Yes" shows as chosen, but
  nothing is done until they answer or go on to another page. Then the taskbar hides, and an installed dock starts with
  Windows. "No" shows the taskbar and turns both off. Closing the window without an answer changes nothing, and the dock
  doesn't ask again.
- Apps from the Microsoft Store that are pinned to the Windows taskbar have no shortcut to read, so they aren't found.
- The web search asks the default browser, which uses the person's own search engine. For browsers without a known way to
  ask, it opens Google.
- The status bar is on by default. While it is on, the dock leaves out Claude usage, network, battery and time.
- Windows has no official way for programs to switch battery saver, do not disturb or night light. Those open the page in
  Settings.
- The brightness is only set for the power source in use, as Windows' own slider does.
- With the dock at the top, "Top middle" puts the status bar at the top right.
- The status bar can be dragged to its three places, not to any other. Near one of them, that place becomes its own. Let go
  anywhere else, it springs back. It stays on the screen of the dock and goes along when the dock is dragged to another.
- What the bar's panel can open is shown with Windows' own symbols, because people know them. Pixel pictures were tried and
  turned down. The line above names the one under the mouse or the keyboard at once, so they have no tooltips.
- Widgets lie on the desktop behind all apps, and clicks bring none of them forward. Someone who starts out sees Music, Focus
  timer and Buddy. The rest is in the dock's menu and in Customize.
- Widgets find a free place by themselves, from the right. On a small screen the last ones land on top of others. A list of
  tasks keeps room for a few more. Dragged widgets keep their distance to the nearest corner of the screen.
- A widget that is covered by apps stands still.
- The widgets move every 160 ms instead of 110, so that they fall together with the snow (80 ms) and the status bar (160 ms).
- The weather comes from Open-Meteo.com, and nothing is asked before the person types a town. The town is then sent there,
  and its place with every later question. It goes through WinHTTP, because Windows' newer web client refuses the
  certificate of that service, although it is valid.
- What the widgets keep is in `widgets.json` beside the settings, as plain text.
- "Show desktop" (Windows+D) hides all usual windows. The widgets notice it and come back, but that is not tested, since a
  test would hide the person's own windows.
- The installer puts the dock in `%LOCALAPPDATA%\Programs\Dockcraft`, for one person and without administrator rights. It
  adds a Start menu entry and one under Apps in Settings, then starts the dock. Installing again updates it and keeps the
  choices.
- "Start with Windows" is off until the person goes on with "Yes" from the first page of the setup, or turns it on there or
  later in Customize. "Read the usage of Claude Code" is off until they turn it on. Both only show in the installed dock,
  and the second one only if the person has Claude Code.
- Reading the usage puts the dock in the `statusLine` of Claude Code's settings. A status line that was there before still
  runs and shows as it did, and comes back when the switch or the dock goes away. If the settings can't be read, they stay
  as they are.
- Removing the dock keeps the person's settings unless they ask to delete them. The program can't delete itself while it
  runs, so it goes to the folder for temporary files. The settings of the C# dock always stay.
- Windows' own pop-ups open at the status bar, or at the dock if the bar is off: quick settings with the lists of Wi-Fi
  networks, Bluetooth devices, sound outputs and screens to cast to, and the notifications with the calendar. Windows gives
  no way to say where, so `flyouts.rs` moves them once they show. They can flash in their usual corner for a moment. That
  also happens with Windows+A and Windows+N. In full screen, while the bar is away, they stay where Windows puts them.
- One that is too high to fit above or below the bar goes beside it. A new notification only moves if it would cover the bar.
- The dock has no Wi-Fi list of its own, because Windows only gives it to programs that may know the location.
- Not moved: the display for volume and brightness, and what opens by Windows' own keys, such as the clipboard and emoji.
- The menu of USB devices is the dock's own. Drives, and devices that Windows wants ejected, come first with "Eject". Windows
  itself then says whether it is safe. Ejecting has not been tried, because no USB drive was there.
- "Background apps" now shows the icons of Windows for removing hardware, location and the microphone. Only its volume,
  network and battery icons are left out.
- A right click on Start gives the tools of Windows' own Start button, with the dock's menu under "Dockcraft". Everywhere
  else on the dock, except on an app, it gives the dock's menu as before.
- Apps list their recent files. Their other jump list entries, such as "New private window", can't be read by programs.
- `installer/tests/whole.rs` ran the finished installer on 2026-12-27: it installs, updates, starts and removes the dock in a
  test folder. It has not been run on another PC yet.

## Signing the installer

It is not signed. Windows then shows an "unknown publisher" warning for a file from the internet, and each new version
starts without a reputation. As of December 2026, from Microsoft's pages:

- Azure Artifact Signing costs $9.99 a month. People can only use it from the United States or Canada, organizations also
  from the EU, the UK, Australia, New Zealand, Japan, South Korea, Singapore, Switzerland, Norway and Israel. It needs an
  Azure account and a check of the person's ID.
- Certificates from other companies work too. The expensive EV ones no longer skip the warning.
- A signed file shows who made it, but can still get the warning until enough people have installed it. That takes weeks.
- Apps in the Microsoft Store are signed by Microsoft and never show the warning. The dock would have to be packaged for it.

Pages: https://learn.microsoft.com/en-us/azure/artifact-signing/faq and
https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation

## Building on this

### Settings

To add settings, add a page or a row to `pages` in `customize.rs`, with an `Action` for each option. The window shows them,
handles the mouse and keyboard, and is drawn again after every action. A page has room for about 420 units and doesn't
scroll yet. Use `Graphics::style()` for the chosen glass color, corners and highlight color.

### Scenes

`design.rs` is a scene that somebody made: 14 colors, choices and three drawings, with the check of its text. `own_art.rs` and
`own_widgets.rs` draw it wherever the ready scenes draw, and the ready ones never go through them. A new choice, such as another
kind of land, needs a word in `design.rs`, a drawing in `own_art.rs` and nothing in the maker, which lists all of them.
`maker.rs` says what is on each page of the scene maker and what a click does, without any window, and `maker_window.rs`
draws it. `cargo test --test maker -- --ignored` makes scenes on a real dock beyond the left edge of all screens and writes
pictures of them into the folder for temporary files.

### Screen readers

To a screen reader a window with pictures is empty. So each window lists what is in it as `Thing`s: a number, a name, a role and
a place. `readable.rs` passes the list on through Windows' UI Automation. Each window has a `things` function beside its
drawing, and a way to use a thing by its number, which acts like a click. What is new to click needs a name there.

UI Automation asks from its own threads, and a window's things belong to the thread of that window. So the question is posted
to it. While the dock is busy, the answer is "not there" and nobody waits for long. Using something is posted too, because it
can open a menu, which only returns when it closes. `cargo test --test reading -- --ignored` reads real docks out of sight.

### Screens

`screens.rs` lists the screens. The dock is on one of them, with its bar, Start panel and widgets, and goes to another when it
is dragged there. `Settings::screen` keeps the name Windows has for it. While that screen is not connected the dock is on the
main one, and it goes back when the screen returns.

### Status bar and pop-ups

`card.rs` is a piece of glass with a window of its own and scenery on its edge. `status_bar.rs` and `status_panel.rs` use it,
`status_art.rs` draws their pictures, `quick_settings.rs` changes Wi-Fi, Bluetooth, volume and brightness, and
`dock/status_area.rs` connects them to the dock. Tests can run beyond the left edge of all screens, where nobody sees them.

`flyouts.rs` opens and moves the pop-ups of Windows on a thread of its own. It sleeps until Windows says that one shows.
`devices.rs`, `languages.rs`, `recent.rs` and `system_menu.rs` fill the menus for USB devices, keyboard languages, recent files
and Start.

### Widgets

`widgets.rs` shows the widgets in one window that clicks go through, with an empty window under each for the mouse and
keyboard. `widget_cards.rs` says what is where on each, from what `widget_state.rs` keeps and `widget_readings.rs` finds out,
and `widget_art.rs` draws the pictures on the pixel `canvas.rs`. A new widget needs a `Kind`, a card and a drawing.
`cargo test --test widgets -- --ignored` tries them out beyond the left edge of all screens. With DOCKCRAFT_TESTS_UNSEEN set,
the dock's own tests run there too. `measure widgets` in `trial` tells what they cost.

### The dock itself

`dock.rs` owns the window that shows everything and passes messages on. The files in `dock/` say what happens then, one
file per job, and all of them add to the same `Dock`. `graphics.rs` draws glass, text and icons,
`popup.rs` is for small windows, `watch.rs` reads apps, battery, network, music and usage on its own thread,
`motion.rs` slides, `scenery.rs` surrounds something with a scene, and `settings.rs` keeps the choices. `panel.rs` is
an example of a larger part with its own window for the mouse and keyboard. `testing.rs` starts a dock with a pretended
mouse, so tests never touch real apps: `cargo test --test behaviour -- --ignored`. Several copies of the tests can run at
once, each with files and sample windows of its own.

### Installer

`installer/build.ps1` builds `installer/out/Dockcraft-Setup-<version>.exe` with nothing but Rust. `pack.rs` in there gives both
programs their icon and version, since the Rust setup here has no tool for it. `install.rs` does the work, `install_window.rs`
asks, `claude_code.rs` changes Claude Code's settings. Tests use `Places::pretended`: a folder and a registry key of their own.

`installer/switch.ps1` switches this PC from the C# dock to this one, and back with `-Back`. Both stay on the PC.

## What it costs

What moves goes through `beat.rs`, one clock for all of it: Windows puts the screen together again for every moment at which
something changes. Sending pixels costs a lot each time, however few they are. So snow, fireflies and petals are small pieces
that Windows moves, and all widgets draw on one `Sheet` that is sent once. `measure cost` in `trial` tells what each part takes.

Measured on 2026-12-27 in processor cycles, as a share of one core, for the dock itself + Windows' compositor:

- still 0.28 + 0 % (0.55 + 0 before), with snow 0.8 + 5.1 (1.2 + 5.1), and the status bar 1.2 + 5.4 (1.6 + 5.2)
- with 3 widgets 1.9 + 7.4 (3.0 + 6.6), with all 11 2.4 + 10.9 (4.0 + 9.9). Memory: 16 to 18 MB (36 to 42 MB). In daily use, with
  real apps and icons, it is about 41 MB.
- The C# dock with the same snow took 8.8 + 2.4 %, and 66 MB.

What made the difference: drawing with Windows' software device (the driver of the graphics card took over 20 MB), sending pixel
art without Direct2D, leaving pictures alone that asked for neither the tick nor the hour (`Look::seen`), and asking for the
network, the speakers and the Claude usage every 5 seconds instead of every second (Windows tells when the network changes).
What is left is mostly the compositor, and that goes by the number of frames: neither the blur nor the size of the window makes
the snow dear. Since then widgets step every 160 ms instead of 120, together with the snow:
that brought all 11 to 2.0 + 9.0 %. `TICK` in `widgets.rs` changes it back. `measure own` measures
the dock without the compositor, out of sight, so it can run at any time.