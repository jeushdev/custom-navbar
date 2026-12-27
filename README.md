# Dockcraft

A glass dock for Windows 11 that can take the place of the taskbar, with pixel art that grows on it.

![Snow growing on the dock, with two pine trees and a snowman](screenshots/hero.gif)

It has its own Start panel, status bar, desktop widgets and Alt+Tab, in three scenes: snow, grass and cherry blossom. You can also make your own. It is written in Rust and talks to Windows directly, with no web view and no interface framework. In daily use it takes about 41 MB of memory.

Designed by jeushdev.

[What it does](#what-it-does) · [Try it](#try-it) · [How it works](#how-it-works) · [Privacy](#privacy) · [Limits](#limits) · [Work on it](#work-on-it)

## What it does

### The dock

- Shows your pinned and open apps. Click to open, switch or minimize. Right-click for recent files, pinning and closing.
- Has music controls, background app icons and USB devices.
- Floats over your apps and reserves no space. It hides when a window covers its place, comes back when the mouse touches the edge, and stays away while an app is full screen.
- Moves to any edge of the screen, or to another screen, when you drag it there.
- Can hide the Windows taskbar, and brings it back when the dock closes or crashes.

![The dock with snow, grass and cherry blossom](screenshots/scenes.png)

![The dock at the bottom, the top, the left and the right](screenshots/edges.png)

Size, colors, glass, corners, scenery and everything else you can choose are in one window, and the dock changes while you look.

![The Customize window, with the place and size of the dock](screenshots/customize.png)

### Your own scenes

Right-click the dock and choose "Make a scene". Start from a coral reef, a desert, a moon base or one of the others, then change the colors and the land, and draw your own little friend. The dock changes while you work.

No idea how to draw it? Write what you would like, and Dockcraft copies a request that you can paste in any AI chat. Paste the answer back and you have a new scene. Scenes are short texts, so you can send one to a friend.

![The scene maker with a coral reef and an octopus](screenshots/scene-maker.png)

### Widgets and status bar

Eleven widgets can sit on the desktop: music, focus timer, buddy, weather, habits, calendar, this PC, countdown, to do, Claude usage and a note. The small status bar has the time, battery, network and sound, and opens Windows' own quick settings and notifications.

![Six widgets and the status bar](screenshots/widgets.png)

### Start panel

It has pinned apps, recent files, all apps and power buttons. Start typing to find apps, files and settings.

![The Start panel, and a search for note](screenshots/start-and-search.png)

### Alt+Tab

The window switcher follows the scene, with live previews of your windows. In the snow they are signs along a trail, on grass the cars of a train, and under cherry blossom they hang from a branch.

![Alt+Tab as signs in the snow, a train and a cherry branch](screenshots/alt-tab.png)

### Screen readers

The dock, its panels, the widgets and Alt+Tab tell Windows what is in them, so screen readers can read them out and voice control can use them. The Start panel, Customize, the scene maker and Alt+Tab also work with the keyboard alone.

## Try it

You need Windows 11 and [Rust](https://rustup.rs) 1.88 or newer. There is no ready-made download yet.

To run the dock without installing it:

```powershell
cargo run --release --manifest-path rust/Cargo.toml --bin dockcraft
```

The first time, a setup window asks how the dock should look. It takes no keys from Windows and leaves the taskbar alone until you turn that on, there or later under **Customize…** in the menu of the dock. To close the dock, right-click an empty part of it and choose **Close dock**.

To build an installer for one person, which needs no administrator rights:

```powershell
powershell -ExecutionPolicy Bypass -File rust/installer/build.ps1
```

The file lands in `rust/installer/out/`. It is not signed, so Windows warns about an unknown publisher.

| Keys | What they do |
|---|---|
| Windows key | Opens the Start panel, if you turned that on |
| Ctrl+Esc | Opens the normal Windows Start menu |
| Alt+Tab, Shift+Alt+Tab | Next or previous window, if you turned that on. Let go of Alt to switch, or press Esc to cancel. |
| Ctrl+Alt+B | While the taskbar is hidden: closes the dock and brings the taskbar back, even if the dock hangs |

Your choices are kept in `.dockcraft` in your user folder.

## How it works

- **Glass and movement.** Windows' own compositor draws the blur and moves the dock, so a busy app can't make it stutter. See [graphics.rs](rust/src/graphics.rs) and [motion.rs](rust/src/motion.rs).
- **Pixel art.** The scenery is drawn in code, and every part can be drawn at any stage of growth. A test compares each frame with the original drawings. See [scene.rs](rust/src/scene.rs).
- **Your own scenes.** A scene is data and never code: colors, choices and three small drawings, checked before use. The rest is drawn from these. See [design.rs](rust/src/design.rs).
- **Background app icons.** Windows has no official way to list them. The dock puts a hidden window in front of the taskbar's, reads each icon message and passes it on unchanged. See [tray.rs](rust/src/tray.rs).
- **A way back.** While the taskbar is hidden, a second small process waits for the dock to end and then restores the taskbar. See [taskbar.rs](rust/src/taskbar.rs).
- **Screen readers.** Everything is drawn as a picture, so each window also keeps a list of what is in it, with names and roles, and answers Windows' UI Automation with that. See [readable.rs](rust/src/readable.rs).
- **Low cost.** Everything that moves shares one clock, because Windows puts the whole screen together again for each moment at which something changes. The measurements are in [NOTES.md](rust/NOTES.md#what-it-costs).

## Privacy

- To catch the Windows key and Alt+Tab, the dock has to be told about every key press. It compares each one with the few keys it needs, and saves and sends none of them. See [keys.rs](rust/src/keys.rs).
- The dock goes online by itself for one thing, the weather, and only after you type a town in that widget. The town goes to [Open-Meteo](https://open-meteo.com). See [widget_readings.rs](rust/src/widget_readings.rs).
- What you type in the search stays on the PC unless you pick the web search, which opens in your browser.

## Limits

- There is one dock, on one screen at a time. Moving it between screens has only been tried with pretended ones.
- It has been used on one PC so far.
- Tests read it the way a screen reader does, but nobody who relies on one has tried it yet.
- Some of it relies on how Windows 11 works inside, such as the background app icons and the place of Windows' own pop-ups. An update of Windows can break that.
- **Not tried yet:** the installer on another PC, ejecting a USB drive, and the power buttons.

## Work on it

```powershell
./_tools/check.ps1
```

This runs the formatter, the linter, the quick tests, the tests that drive a real dock out of sight beyond the edge of the screens, and a check of the links in these documents. `-Quick` leaves out the real docks, and GitHub runs it that way on every push. The documents need Python.

| Folder | What it holds |
|---|---|
| [rust/](rust/) | the dock in `src/`, its tests, and its installer |
| [map/](map/CONTEXT.md) | which file does what, and what else moves when it changes |
| [rust/NOTES.md](rust/NOTES.md) | the choices made while building, and why |
| [stages/](CONTEXT.md) | how a change goes from an idea to the finished dock |

### The first version

The first version, written in C# with WPF, is in [csharp/](csharp/). It stays as a backup. It needs the [.NET 10 SDK](https://dotnet.microsoft.com/download) and is built with `dotnet build csharp -c Release`.

## Credits

Inspired by [Smooth](https://github.com/fursonek/smooth) by fursonek. `_tools/links.py` is from [icm-architect](https://github.com/RinDig/icm-architect), under the MIT License.

## License

[MIT](LICENSE). You may use, change and share the code if you keep the copyright notice.
