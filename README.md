<div align="center">

![Dockcraft](screenshots/title.svg)

### A glass dock for Windows 11, with a little world growing on top.

Your apps, Start, Alt+Tab, widgets and status bar in one place.<br>It can even take over from the taskbar.

[![Download](screenshots/button-download.svg)](https://github.com/jeushdev/dockcraft/releases/latest) [![Watch the film](screenshots/button-film.svg)](https://cdn.jsdelivr.net/gh/jeushdev/dockcraft@main/screenshots/dockcraft-film.mp4)

[![Snow, grass and cherry blossom growing on the dock, one after the other](screenshots/hero.gif)](https://cdn.jsdelivr.net/gh/jeushdev/dockcraft@main/screenshots/dockcraft-film.mp4)

Designed by jeushdev

</div>

## Let it snow. Let it grow. Let it bloom.

Pick a world and watch it grow. In the snow, the snowman in the status bar melts as your battery runs low.

![The dock with snow, grass and cherry blossom](screenshots/scenes.png)

## Put it anywhere

Grab the dock and pull. It stretches, lets go, and settles on another edge or another screen. When a window needs the space, it slides out of the way.

![The dock at the bottom, the top, the left and the right](screenshots/edges.png)

![](screenshots/strip-grass.svg)

## Alt+Tab. All aboard.

Your windows ride a train through the grass. In the snow they are signs along a trail, and under cherry blossom they hang from a branch.

![Alt+Tab as a train, as signs in the snow and on a cherry branch](screenshots/alt-tab.png)

## Start typing

Open Start and type. Apps, files and settings show up as you go.

![The Start panel, and a search for note](screenshots/start-and-search.png)

![](screenshots/strip-cherry.svg)

## Widgets with weather

Shake the snow globe. Pet the buddy. Ride a sled to New Year.

![Six widgets and the status bar](screenshots/widgets.png)

<details>
<summary><b>Everything that fits on your desktop</b></summary>
<br>

- **Eleven widgets:** weather, buddy, music, to do, calendar, countdown, focus timer, habits, notes, this PC and Claude usage.
- **On the dock:** your apps, music controls, background apps and USB devices.
- **The status bar:** drag it to the bottom right, the top right or the top middle.

</details>

![](screenshots/strip-reef.svg)

## Make it yours

Size, side, corners, colors, glass. Change something and the dock changes with you.

![The Customize window, with the place and size of the dock](screenshots/customize.png)

## Or draw your own

Right-click the dock and choose **Make a scene**. Start from a coral reef, a desert or a moon base, change the land, and draw a little friend.

![The scene maker with a coral reef and an octopus](screenshots/scene-maker.png)

Can't draw? Describe your idea, paste it into any AI chat, and paste the answer back. A scene is a short text, so you can send it to a friend.

![](screenshots/strip-desert.svg)

## Move in

1. **[Download Dockcraft](https://github.com/jeushdev/dockcraft/releases/latest)** and open the file that starts with `Dockcraft-Setup`. It needs Windows 11 and no administrator rights. The file is not signed, so Windows may warn about an unknown publisher. If you trust it, choose **More info**, then **Run anyway**.
2. Choose whether Dockcraft takes the place of the Windows taskbar or sits above it. Then pick your apps and the look.

Your keys stay as they are until you say otherwise.

<details>
<summary><b>Keys to know</b></summary>
<br>

| Keys | What they do |
|---|---|
| **Windows key** | Opens Start, if you turned that on |
| **Alt+Tab** | Switches windows, if you turned that on. Esc cancels |
| **Ctrl+Esc** | Opens the normal Windows Start menu |
| **Ctrl+Alt+B** | While the Windows taskbar is hidden, closes the dock and brings it back |

</details>

<details>
<summary><b>Moving out</b></summary>
<br>

To close it, right-click an empty part of the dock and choose **Close dock**. To remove it, open Windows Settings and go to **Apps**.

</details>

Something doesn't work? [Tell me what happened](https://github.com/jeushdev/dockcraft/issues/new/choose).

<details>
<summary><b>Build it yourself</b></summary>
<br>

You need [Rust](https://rustup.rs) 1.88 or newer. This starts the dock without installing it:

```powershell
cargo run --release --manifest-path rust/Cargo.toml --bin dockcraft
```

This builds the installer, in `rust/installer/out/`:

```powershell
powershell -ExecutionPolicy Bypass -File rust/installer/build.ps1
```

</details>

![](screenshots/strip-moon.svg)

## Your PC stays yours

- **Your keys are private.** To catch the Windows key and Alt+Tab, the dock is told about every key press. It looks for the few it needs, and saves and sends none. [See the code](rust/src/keys.rs)
- **It stays offline.** Only the weather goes online by itself, and only after you type a town. The town goes to [Open-Meteo](https://open-meteo.com).
- **Your searches stay here,** unless you pick the web search, which opens in your browser.
- **Your taskbar is safe.** A small helper brings it back if the dock ever crashes.

## Under the snow

Written in Rust, straight on Windows. No web view and no interface framework. In daily use it takes about 41 MB of memory.

<details>
<summary><b>How the magic works</b></summary>
<br>

- **Glass.** Windows itself draws the blur and moves the dock, so a busy app can't make it stutter. [graphics.rs](rust/src/graphics.rs), [motion.rs](rust/src/motion.rs)
- **Pixel art.** Every tree and snowman is drawn in code, at any stage of growth. The strips on this page come from the same code. [scene.rs](rust/src/scene.rs)
- **Your scenes.** A scene is data and never code: colors, choices and three small drawings, checked before use. [design.rs](rust/src/design.rs)
- **Background apps.** Windows has no official way to list their icons. The dock listens in on the messages for the taskbar and passes each one on unchanged. [tray.rs](rust/src/tray.rs)
- **Screen readers.** Each window tells Windows what is in it, with names and roles. [readable.rs](rust/src/readable.rs)
- **Low cost.** Everything that moves shares one clock. [The measurements](rust/NOTES.md#what-it-costs)

Some of this relies on how Windows 11 works inside, so an update of Windows can break a part of it.

</details>

<details>
<summary><b>Work on it</b></summary>
<br>

One command checks everything. It needs Python for the documents.

```powershell
./_tools/check.ps1
```

| Where | What is there |
|---|---|
| [rust/](rust/) | the dock, its tests and its installer |
| [map/](map/CONTEXT.md) | which file does what |
| [NOTES.md](rust/NOTES.md) | the choices made, and why |
| [stages/](CONTEXT.md) | how an idea becomes a part of the dock |
| [CONTRIBUTING.md](CONTRIBUTING.md) | how to send a change |

</details>

![](screenshots/strip-snow.svg)

<div align="center">

Inspired by [Smooth](https://github.com/fursonek/smooth) by fursonek.<br>`_tools/links.py` is from [icm-architect](https://github.com/RinDig/icm-architect), under the MIT License.

[MIT License](LICENSE): use it, change it, share it, and keep the copyright notice.

The music in the film is [Pixel Funk](https://pixabay.com/music/funk-pixel-funk-586420/) from Pixabay. The MIT License does not cover it.

</div>
