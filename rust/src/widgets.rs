//! The widgets on the desktop. One window that clicks go through shows all of them behind the apps, and each has an empty
//! window of its own that takes the mouse and the keyboard.
use crate::beat;
use crate::canvas::Canvas;
use crate::dates;
use crate::dock::start_over;
use crate::graphics::{paint, Font, Graphics, Pen, PixelArt, Place, Style, LIGHT};
use crate::input::{self, animates};
use crate::menu::{self, Entry};
use crate::scene::{DockEdge, SceneKind};
use crate::status::battery;
use crate::testing::Test;
use crate::text_box::{TextBox, Typed};
use crate::usage;
use crate::widget_art::{edge, Look, Seen, WIDE};
use crate::widget_cards::*;
use crate::widget_readings::{News, Press, Readings, Wants};
use crate::widget_state::{free_place, Focus, Habit, Kind, Spot, State, Task};
use crate::windows_list::{highest, is_covered, Window};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant};
use windows::core::{w, Interface, Result, HSTRING, PCWSTR};
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Accessibility::{SetWinEventHook, HWINEVENTHOOK};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;

const CLASS: PCWSTR = w!("Dockcraft widget");
const NEWS: u32 = WM_APP + 1;
const LOOK_TIMER: usize = 1;
const TICK_TIMER: usize = 2;
const LOOK_STEP: u32 = 500;
const TICK: u32 = 160; // Always together with the snow and the status bar, so it adds no frames. 120 is livelier, but costs more.
const GROW_STEP: u32 = 33;
const GROW_TIME: f64 = 1.8;
/// How far the mouse goes before it drags, in units.
const DRAG_FROM: f32 = 5.0;
const HOP: i32 = 18;
const SHAKE: i32 = 14;
const HIGHEST_NOTE: f32 = 420.0;
const WEATHER_AGE: Duration = Duration::from_secs(30 * 60);
const TRY_AGAIN: Duration = Duration::from_secs(60);

type Area = (i32, i32, i32, i32);

/// What can be chosen in the menu of a widget.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Choice {
    Do(What),
    Minutes(i64),
    StartOver,
    RemoveTask(usize),
    RemoveDone,
    RemoveHabit(usize),
    ForgetTown,
    Movement,
    Hide(Kind),
}

thread_local! {
    static WIDGETS: RefCell<Option<Widgets>> = const { RefCell::new(None) };
    /// Only the widgets themselves change their order, or a click would lift them over the apps.
    static ORDERING: Cell<bool> = const { Cell::new(false) };
}

/// One long picture with the art of all widgets below each other. What moves together is then sent to the screen at once.
struct Sheet {
    art: PixelArt,
    pixels: Vec<u32>,
    changed: Option<(i32, i32)>,
}

/// Room for all widgets at their highest, about three times.
const SHEET_HEIGHT: i32 = 2048;

impl Sheet {
    fn new(graphics: &Graphics) -> Result<Self> {
        Ok(Sheet {
            art: PixelArt::new(graphics, WIDE, SHEET_HEIGHT)?,
            pixels: vec![0; (WIDE * SHEET_HEIGHT) as usize],
            changed: None,
        })
    }

    fn put(&mut self, top: i32, canvas: &Canvas) {
        let from = (top * WIDE) as usize;
        self.pixels[from..from + canvas.pixels.len()].copy_from_slice(&canvas.premultiplied());
        let rows = (top, top + canvas.height);
        self.changed = Some(self.changed.map_or(rows, |changed| (changed.0.min(rows.0), changed.1.max(rows.1))));
    }

    fn send(&mut self) -> Result<()> {
        self.changed.take().map_or(Ok(()), |rows| self.art.show_rows(&self.pixels, rows))
    }
}

/// The first row of the sheet with this much room below it, between the taken ones (from, height).
fn free_rows(mut taken: Vec<(i32, i32)>, height: i32) -> i32 {
    taken.sort();
    taken
        .into_iter()
        .fold(0, |top, (from, rows)| if from >= top + height { top.min(from) } else { top.max(from + rows) })
}

/// The art of a widget, in its place on the sheet.
struct Picture {
    top: i32,
    canvas: Canvas,
    seen: Option<Seen>,
}

impl Picture {
    fn new(
        graphics: &Graphics,
        sheet: &mut Sheet,
        top: i32,
        parent: &ContainerVisual,
        (left, y): (f32, f32),
        height: i32,
        cell: i32,
    ) -> Result<Self> {
        let brush = graphics.compositor.CreateSurfaceBrushWithSurface(&sheet.art.surface)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        brush.SetStretch(CompositionStretch::None)?;
        brush.SetHorizontalAlignmentRatio(0.0)?;
        brush.SetVerticalAlignmentRatio(0.0)?;
        brush.SetScale(Vector2 { X: cell as f32, Y: cell as f32 })?;
        brush.SetOffset(Vector2 { X: 0.0, Y: -(top * cell) as f32 })?;
        let place =
            Place { x: left.round(), y: y.round(), width: (WIDE * cell) as f32, height: (height * cell) as f32 };
        graphics.sprite(parent, &brush.cast()?, place)?;
        let canvas = Canvas::new(WIDE, height);
        sheet.put(top, &canvas); // Another widget may have been there.
        Ok(Picture { top, canvas, seen: None })
    }

    fn draw(&mut self, sheet: &mut Sheet, art: &Art, look: &Look) {
        if self.seen.is_some_and(|seen| look.is_like(seen)) {
            return;
        }
        let mut canvas = Canvas::new(self.canvas.width, self.canvas.height);
        art.draw(&mut canvas, look);
        self.seen = Some(look.seen());
        if canvas != self.canvas {
            sheet.put(self.top, &canvas);
            self.canvas = canvas;
        }
    }
}

/// The scenery on the top edge of a widget. It has its own picture, since it hardly ever changes.
struct Edge {
    art: PixelArt,
}

impl Edge {
    fn new(
        graphics: &Graphics,
        parent: &ContainerVisual,
        (left, top): (f32, f32),
        (width, height): (i32, i32),
        cell: i32,
    ) -> Result<Self> {
        let art = PixelArt::new(graphics, width, height)?;
        let brush = graphics.compositor.CreateSurfaceBrushWithSurface(&art.surface)?;
        brush.SetBitmapInterpolationMode(CompositionBitmapInterpolationMode::NearestNeighbor)?;
        brush.SetStretch(CompositionStretch::Fill)?;
        let place =
            Place { x: left.round(), y: top.round(), width: (width * cell) as f32, height: (height * cell) as f32 };
        graphics.sprite(parent, &brush.cast()?, place)?;
        Ok(Edge { art })
    }

    fn draw(&mut self, draw: impl FnOnce(&mut Canvas)) -> Result<()> {
        let mut canvas = Canvas::new(EDGE_SIZE.0, EDGE_SIZE.1);
        draw(&mut canvas);
        self.art.show(&canvas.premultiplied())
    }
}

/// Everything that decides how the texts and buttons look.
#[derive(PartialEq)]
struct Drawn {
    pieces: Vec<Piece>,
    hovered: Option<What>,
    typing: Option<(Field, String, usize, usize)>,
}

struct Widget {
    kind: Kind,
    window: HWND,
    visual: ContainerVisual,
    glass: Option<ContainerVisual>,
    pictures: ContainerVisual,
    art: Vec<(f32, f32, Art, Picture)>,
    texts: SpriteVisual,
    surface: Option<CompositionDrawingSurface>,
    drawn: Option<Drawn>,
    scenery: Edge,
    scenery_of: Option<(Option<SceneKind>, Option<usize>, i32)>,
    size: (i32, i32),
    at: (i32, i32), // In the area.
    growth: f64,
    covered: bool,
    turned: f64,
}

struct Held {
    kind: Kind,
    from: (i32, i32),
    at: (i32, i32),
    what: Option<What>,
    drags: bool,
}

struct Typing {
    kind: Kind,
    field: Field,
    text: TextBox,
    high: Option<u16>,
}

pub struct Widgets {
    graphics: Graphics,
    sheet: Sheet,
    picture: HWND,
    root: ContainerVisual,
    area: Area,
    cell: i32, // The size of a pixel of the art.
    unit: f32,
    scene: SceneKind,
    has_scenery: bool, // Around them. The art inside always shows a scene.
    style: Style,
    state: State,
    file: PathBuf,
    is_saved: bool,
    live: Live,
    note_height_of: Option<(String, f32)>, // The text and the unit it was measured for.
    readings: Readings,
    wants: Wants,
    widgets: Vec<Widget>, // The later ones lie on top.
    test: Option<Test>,
    tick: i32,
    last_step: Instant,
    last_tick: Instant,
    timer: u32,
    ask_weather: Option<Instant>,
    held: Option<Held>,
    hovered: Option<(Kind, What)>,
    typing: Option<Typing>,
    menu_open: bool,
    lifted: bool, // Over the desktop, which "Show desktop" lifts over all windows.
    _target: DesktopWindowTarget,
}

/// Shows the widgets until the dock ends. A test's widgets lie on top, with a pretended mouse and samples to show.
pub fn open(
    graphics: &Graphics,
    area: Area,
    scale: f32,
    (scene, has_scenery): (SceneKind, bool),
    file: PathBuf,
    is_test: bool,
) -> Result<()> {
    unsafe {
        let module = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: CLASS,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let style = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | WS_EX_LAYERED
            | WS_EX_TRANSPARENT
            | if is_test { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
        let picture = CreateWindowExW(
            style,
            CLASS,
            w!("Dockcraft widgets"),
            WS_POPUP,
            area.0,
            area.1,
            area.2 - area.0,
            area.3 - area.1,
            None,
            None,
            module,
            None,
        )?;
        SetLayeredWindowAttributes(picture, COLORREF(0), 255, LWA_ALPHA)?;
        let yes = BOOL(1);
        DwmSetWindowAttribute(picture, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
        SetPropW(picture, w!("NonRudeHWND"), HANDLE(1 as _))?; // Else Windows could take it for a full screen app.
        let target =
            graphics.compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(picture, false)?;
        let root = graphics.compositor.CreateContainerVisual()?;
        target.SetRoot(&root)?;

        let (cell, unit) = sizes(scale);
        let now = Instant::now();
        let (today, hour) = dates::now();
        let mut widgets = Widgets {
            graphics: graphics.clone(),
            sheet: Sheet::new(graphics)?,
            picture,
            root,
            area,
            cell,
            unit,
            scene,
            has_scenery,
            style: graphics.style(),
            state: State::load(&file),
            is_saved: true,
            live: Live { today, hour, now: usage::now(), ..Live::default() },
            note_height_of: None,
            readings: Readings::start(Window(picture.0 as isize), NEWS, is_test),
            test: is_test.then(|| Test::new(file.with_extension("log"))),
            file,
            wants: Wants::default(),
            widgets: vec![],
            tick: 0,
            last_step: now,
            last_tick: now,
            timer: 0,
            ask_weather: Some(now),
            held: None,
            hovered: None,
            typing: None,
            menu_open: false,
            lifted: false,
            _target: target,
        };
        widgets.fill()?;
        SetTimer(picture, LOOK_TIMER, LOOK_STEP, None);
        if !is_test {
            // Tells at once when "Show desktop" comes or goes.
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(on_other_window),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );
        }
        WIDGETS.with(|cell| *cell.borrow_mut() = Some(widgets));
        Ok(())
    }
}

/// Keeps what is being typed. Call it before the dock ends.
pub fn close() {
    with(|widgets| widgets.finish_typing(true).map(|_| widgets.save_now()));
}

/// Also takes over the glass that was chosen for the dock.
pub fn set_look(scene: SceneKind, has_scenery: bool) -> Result<()> {
    with(|widgets| {
        let style = widgets.graphics.style();
        if style != std::mem::replace(&mut widgets.style, style) {
            widgets.widgets.iter_mut().for_each(|widget| (widget.size, widget.drawn) = ((0, 0), None));
            // Makes new glass.
        }
        if (scene, has_scenery) == (widgets.scene, widgets.has_scenery) {
            return widgets.refresh(true);
        }
        (widgets.scene, widgets.has_scenery) = (scene, has_scenery);
        let grows = widgets.may_move();
        for widget in &mut widgets.widgets {
            widget.growth = if grows && !widget.covered { 0.0 } else { 1.0 };
        }
        widgets.refresh(true)
    })
    .unwrap_or(Ok(()))
}

/// For another screen, another scaling or another taskbar.
pub fn set_area(area: Area, scale: f32) -> Result<()> {
    with(|widgets| {
        if (widgets.area, sizes(scale)) == (area, (widgets.cell, widgets.unit)) {
            return Ok(());
        }
        widgets.area = area;
        (widgets.cell, widgets.unit) = sizes(scale);
        unsafe {
            SetWindowPos(
                widgets.picture,
                None,
                area.0,
                area.1,
                area.2 - area.0,
                area.3 - area.1,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?
        };
        widgets.end_hold();
        widgets.widgets.clear();
        widgets.fill()
    })
    .unwrap_or(Ok(()))
}

/// The entries of the dock's menu, with whether each is shown.
pub fn choices() -> Vec<(Kind, bool)> {
    with(|widgets| {
        // Plan usage is only for those who use Claude Code.
        let has_usage = widgets.test.is_some() || crate::settings::usage_file().exists();
        Kind::ALL
            .into_iter()
            .map(|kind| (kind, widgets.state.is_shown(kind)))
            .filter(|(kind, shown)| *kind != Kind::Usage || has_usage || *shown)
            .collect()
    })
    .unwrap_or_else(|| Kind::ALL.into_iter().map(|kind| (kind, false)).collect())
}

pub fn may_move() -> bool {
    with(|widgets| widgets.state.movement).unwrap_or(true)
}

pub fn toggle_movement() -> Result<()> {
    with(Widgets::toggle_movement).unwrap_or(Ok(()))
}

pub fn toggle(kind: Kind) -> Result<()> {
    with(|widgets| widgets.toggle(kind)).unwrap_or(Ok(()))
}

/// For a program that ends at once. Taking the windows apart then no longer works.
pub fn abandon() {
    if let Some(mut widgets) = WIDGETS.with(|cell| cell.try_borrow_mut().ok()?.take()) {
        widgets.save_now();
        std::mem::forget(widgets);
    }
}

fn with<T>(act: impl FnOnce(&mut Widgets) -> T) -> Option<T> {
    // While the program ends, its windows still get messages after this is gone.
    WIDGETS.try_with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(act)).ok().flatten()
}

/// The art's pixels are whole pixels of the screen, so everything goes along with their size.
fn sizes(scale: f32) -> (i32, f32) {
    let cell = (PIXEL * scale).round().max(1.0);
    (cell as i32, cell / PIXEL)
}

fn in_order<T>(act: impl FnOnce() -> T) -> T {
    ORDERING.set(true);
    let done = act();
    ORDERING.set(false);
    done
}

impl Drop for Widget {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

impl Widgets {
    fn px(&self, units: f32) -> f32 {
        units * self.unit
    }

    fn area_size(&self) -> (i32, i32) {
        (self.area.2 - self.area.0, self.area.3 - self.area.1)
    }

    fn may_move(&self) -> bool {
        self.state.movement && animates()
    }

    fn save(&mut self) {
        self.is_saved = false; // The next look saves it, so typing doesn't write a file per letter.
    }

    fn save_now(&mut self) {
        if !self.is_saved {
            self.is_saved = self.state.save(&self.file).is_ok(); // A full disk is no reason to stop. It tries again.
        }
    }

    fn mouse(&self) -> (i32, i32) {
        self.test.as_ref().map_or_else(input::mouse, |test| test.mouse)
    }

    /// Makes the widgets that should show and are not there yet.
    fn fill(&mut self) -> Result<()> {
        for i in 0..self.state.shown.len() {
            let kind = self.state.shown[i].kind;
            if self.widgets.iter().any(|widget| widget.kind == kind) {
                continue;
            }
            let widget = self.make(kind)?;
            self.widgets.push(widget);
        }
        self.order();
        self.update_wants();
        self.refresh(true)?;
        unsafe {
            let _ = ShowWindow(self.picture, if self.widgets.is_empty() { SW_HIDE } else { SW_SHOWNOACTIVATE });
        }
        self.order();
        Ok(())
    }

    fn make(&self, kind: Kind) -> Result<Widget> {
        let quiet = WS_EX_NOREDIRECTIONBITMAP
            | WS_EX_TOOLWINDOW
            | WS_EX_NOACTIVATE
            | if self.test.is_some() { WS_EX_TOPMOST } else { WINDOW_EX_STYLE(0) };
        let window = unsafe {
            CreateWindowExW(
                quiet,
                CLASS,
                &HSTRING::from(kind.name()),
                WS_POPUP,
                0,
                0,
                0,
                0,
                self.picture,
                None,
                GetModuleHandleW(None)?,
                None,
            )?
        };
        let compositor = &self.graphics.compositor;
        let (visual, pictures, texts) = (
            compositor.CreateContainerVisual()?,
            compositor.CreateContainerVisual()?,
            compositor.CreateSpriteVisual()?,
        );
        for part in [pictures.cast::<Visual>()?, texts.cast()?] {
            visual.Children()?.InsertAtTop(&part)?;
        }
        let above = -(crate::widget_art::EDGE_ABOVE * self.cell) as f32;
        let scenery = Edge::new(&self.graphics, &visual, (0.0, above), EDGE_SIZE, self.cell)?;
        self.root.Children()?.InsertAtTop(&visual)?;
        Ok(Widget {
            kind,
            window,
            visual,
            glass: None,
            pictures,
            art: vec![],
            texts,
            surface: None,
            drawn: None,
            scenery,
            scenery_of: None,
            size: (0, 0),
            at: (0, 0),
            growth: if self.may_move() { 0.0 } else { 1.0 },
            covered: false,
            turned: 0.0,
        })
    }

    fn toggle(&mut self, kind: Kind) -> Result<()> {
        self.finish_typing(true)?;
        self.state.toggle(kind);
        self.save();
        if self.state.is_shown(kind) {
            return self.fill();
        }
        if let Some(i) = self.widgets.iter().position(|widget| widget.kind == kind) {
            self.root.Children()?.Remove(&self.widgets[i].visual)?;
            self.widgets.remove(i);
        }
        self.hovered = None;
        self.fill()
    }

    fn toggle_movement(&mut self) -> Result<()> {
        self.state.movement ^= true;
        (self.live.hop, self.live.shaking) = (0, 0);
        if !self.state.movement {
            self.widgets.iter_mut().for_each(|widget| widget.growth = 1.0);
        }
        self.save();
        self.refresh(true)
    }

    fn update_wants(&mut self) {
        let shows = |kind| self.state.is_shown(kind);
        let wants = Wants { song: shows(Kind::Music), load: shows(Kind::ThisPc), usage: shows(Kind::Usage) };
        if wants != self.wants {
            self.wants = wants;
            self.readings.want(wants);
        }
    }

    // Order among the other windows.

    /// Puts the widgets under all apps, or over the lifted desktop.
    fn order(&self) {
        let to = if self.test.is_some() || self.lifted { HWND_TOPMOST } else { HWND_BOTTOM };
        let put = |window: HWND, to: HWND| {
            let _ = unsafe {
                SetWindowPos(window, to, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER)
            };
        };
        in_order(|| {
            if to == HWND_TOPMOST {
                put(self.picture, to);
                self.widgets.iter().for_each(|widget| put(widget.window, to));
            } else {
                self.widgets.iter().rev().for_each(|widget| put(widget.window, to));
                put(self.picture, to);
            }
        });
    }

    fn follow_desktop(&mut self) {
        if self.test.is_some() || self.widgets.is_empty() {
            return;
        }
        let own = Window(self.picture.0 as isize);
        let lifted = if self.lifted {
            !highest(|window| window.is_desktop() || (window.is_app() && !window.is_minimized()))
                .is_some_and(|window| !window.is_desktop())
        } else {
            highest(|window| window == own || window.is_desktop()).is_some_and(|window| window != own)
        };
        if lifted != self.lifted {
            self.lifted = lifted;
            if !lifted {
                in_order(|| {
                    for window in self.widgets.iter().map(|widget| widget.window).chain([self.picture]) {
                        let _ = unsafe {
                            SetWindowPos(
                                window,
                                HWND_NOTOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                            )
                        };
                    }
                });
            }
            self.order();
        }
    }

    // What they show.

    /// Shows everything as it is now. The art of a widget that an app covers stays still.
    fn refresh(&mut self, all_art: bool) -> Result<()> {
        self.live.typing = self.typing.as_ref().map(|typing| typing.field);
        if self.state.is_shown(Kind::Note) {
            let of = (self.state.note.clone(), self.unit);
            if self.note_height_of.as_ref() != Some(&of) {
                let text = if of.0.is_empty() { "X" } else { &of.0 };
                self.live.note_height = self.note_text(text)?.height / self.unit;
                self.note_height_of = Some(of);
            }
        }
        for i in 0..self.widgets.len() {
            self.show(i, all_art)?;
        }
        self.sheet.send()?;
        self.update_timer();
        Ok(())
    }

    fn note_text(&self, text: &str) -> Result<crate::graphics::Text> {
        let place =
            card(Kind::Note, &State::default(), &Live::default()).place_of(What::Type(Field::Note)).unwrap_or_default();
        self.graphics.wrapped(text, Font::Bold, self.px(14.0), self.px(place.width))
    }

    fn card(&self, i: usize) -> Card {
        let mut live = self.live.clone();
        live.load.turned = self.widgets[i].turned;
        card(self.widgets[i].kind, &self.state, &live)
    }

    fn show(&mut self, i: usize, all_art: bool) -> Result<()> {
        let card = self.card(i);
        let size = (WIDTH as i32 / PIXEL as i32 * self.cell, self.px(card.height).round() as i32);
        let resized = size != self.widgets[i].size;
        if resized {
            self.resize(i, size)?;
        }
        let (unit, cell, graphics) = (self.unit, self.cell, self.graphics.clone());
        let look = Look::new(self.scene, self.tick, self.live.hour);
        let tasks = self.state.tasks.iter().filter(|task| task.done).count();
        let typing = self.typing.as_ref().filter(|typing| typing.kind == self.widgets[i].kind);
        let drawn = Drawn {
            hovered: self.hovered.filter(|(kind, _)| *kind == self.widgets[i].kind).map(|(_, what)| what),
            typing: typing.map(|typing| (typing.field, typing.text.text(), typing.text.anchor, typing.text.caret)),
            pieces: card.pieces,
        };
        let mut taken: Vec<_> = self
            .widgets
            .iter()
            .enumerate()
            .filter(|(other, _)| *other != i)
            .flat_map(|(_, widget)| &widget.art)
            .map(|(_, _, _, picture)| (picture.top, picture.canvas.height))
            .collect();
        let (widget, sheet) = (&mut self.widgets[i], &mut self.sheet);

        let fits = widget.art.len() == card.art.len()
            && widget
                .art
                .iter()
                .zip(&card.art)
                .all(|(old, new)| (old.0, old.1, old.2.height()) == (new.0, new.1, new.2.height()));
        if !fits {
            widget.pictures.Children()?.RemoveAll()?;
            widget.art.clear();
            for (x, y, art) in card.art {
                let top = free_rows(taken.clone(), art.height());
                taken.push((top, art.height()));
                let picture =
                    Picture::new(&graphics, sheet, top, &widget.pictures, (x * unit, y * unit), art.height(), cell)?;
                widget.art.push((x, y, art, picture));
            }
        } else {
            for (old, new) in widget.art.iter_mut().zip(card.art) {
                if old.2 != new.2 {
                    (old.2, old.3.seen) = (new.2, None);
                }
            }
        }
        if all_art || !fits || !widget.covered {
            for (_, _, art, picture) in &mut widget.art {
                picture.draw(sheet, art, &look);
            }
        }
        let tasks = (widget.kind == Kind::Tasks).then_some(tasks);
        let scene = self.has_scenery.then_some(look.scene);
        let scenery_of = Some((scene, tasks, (widget.growth * 1000.0) as i32));
        if widget.scenery_of != scenery_of {
            widget.scenery.draw(|on| {
                if let Some(scene) = scene {
                    edge(on, scene, tasks, widget.kind as i32, widget.growth)
                }
            })?;
            widget.scenery_of = scenery_of;
        }

        if resized || widget.drawn.as_ref() != Some(&drawn) {
            let surface = match widget.surface.take().filter(|_| !resized) {
                Some(surface) => surface,
                None => {
                    let surface = graphics.surface(size.0 as f32, size.1 as f32)?;
                    widget.texts.SetBrush(&graphics.compositor.CreateSurfaceBrushWithSurface(&surface)?)?;
                    widget.texts.SetSize(Vector2 { X: size.0 as f32, Y: size.1 as f32 })?;
                    surface
                }
            };
            paint(&surface, |pen| {
                drawn.pieces.iter().try_for_each(|piece| draw_piece(&graphics, pen, piece, &drawn, unit))
            })?;
            widget.surface = Some(surface);
            widget.drawn = Some(drawn);
        }
        Ok(())
    }

    /// How high a widget may soon be. A list of tasks grows, so others leave it some room.
    fn room(&self, kind: Kind) -> i32 {
        if kind == Kind::Tasks {
            self.px(240.0) as i32
        } else {
            0
        }
    }

    /// Gives a widget its glass and its place. It keeps the distance to its corner of the screen.
    fn resize(&mut self, i: usize, size: (i32, i32)) -> Result<()> {
        let glass = self.graphics.glass(size.0 as f32, size.1 as f32, self.unit)?;
        let children = self.widgets[i].visual.Children()?;
        if let Some(old) = self.widgets[i].glass.take() {
            children.Remove(&old)?;
        }
        children.InsertAtBottom(&glass)?;
        (self.widgets[i].glass, self.widgets[i].size) = (Some(glass), size);
        let kind = self.widgets[i].kind;
        let taken: Vec<_> = self
            .widgets
            .iter()
            .filter(|other| other.kind != kind && other.size.0 > 0)
            .map(|other| (other.at.0, other.at.1, other.size.0, other.size.1.max(self.room(other.kind))))
            .collect();
        let wanted = (size.0, size.1.max(self.room(kind)));
        let (area, unit) = (self.area_size(), self.unit);
        let Some(shown) = self.state.shown.iter_mut().find(|shown| shown.kind == kind) else { return Ok(()) };
        let at = match shown.spot {
            Some(spot) => spot.place(size, area, unit),
            None => {
                let at = free_place(wanted, &taken, area, unit);
                shown.spot = Some(Spot::of(at, size, area, unit));
                self.is_saved = false;
                at
            }
        };
        self.put(i, at)
    }

    fn put(&mut self, i: usize, (left, top): (i32, i32)) -> Result<()> {
        let widget = &mut self.widgets[i];
        widget.at = (left, top);
        widget.visual.SetOffset(Vector3 { X: left as f32, Y: top as f32, Z: 0.0 })?;
        unsafe {
            SetWindowPos(
                widget.window,
                None,
                self.area.0 + left,
                self.area.1 + top,
                widget.size.0,
                widget.size.1,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
            )
        }
    }

    // Time.

    /// Runs only while something moves that can be seen.
    fn update_timer(&mut self) {
        let playing = self.live.song.as_ref().is_some_and(|song| song.playing);
        let running = self.state.focus.ends_at.is_some();
        let moves = |widget: &Widget| {
            !widget.covered
                && match widget.kind {
                    Kind::Music => playing,
                    Kind::Focus => running,
                    Kind::Tasks | Kind::Habits | Kind::Calendar | Kind::Note => false,
                    _ => true,
                }
        };
        let step = if !self.may_move() {
            0
        } else if self.widgets.iter().any(|widget| widget.growth < 1.0) {
            GROW_STEP
        } else if self.widgets.iter().any(moves) {
            TICK
        } else {
            0
        };
        if step != self.timer {
            if self.timer == 0 {
                self.last_step = Instant::now();
            }
            self.timer = step;
            beat::set(self.picture, TICK_TIMER, step);
        }
    }

    fn step(&mut self) -> Result<()> {
        let now = Instant::now();
        let growth = (now - self.last_step).as_secs_f64().min(0.1) / GROW_TIME;
        self.last_step = now;
        self.widgets.iter_mut().for_each(|widget| widget.growth = (widget.growth + growth).min(1.0));
        if self.timer == TICK || now - self.last_tick >= Duration::from_millis(TICK as u64 * 9 / 10) {
            self.last_tick = now;
            self.tick += 1;
            self.live.hop = (self.live.hop - 1).max(0);
            self.live.shaking = (self.live.shaking - 1).max(0);
            let load = self.live.load.processor;
            self.widgets.iter_mut().for_each(|widget| widget.turned += 0.03 + load * 0.25);
            self.look_at_mouse();
        }
        self.refresh(false)
    }

    fn look_at_mouse(&mut self) {
        let Some(buddy) = self.widgets.iter().find(|widget| widget.kind == Kind::Buddy) else { return };
        let away = self.mouse().0 - self.area.0 - buddy.at.0 - buddy.size.0 / 2;
        self.live.looks = if away.abs() < self.px(30.0) as i32 { 0 } else { away.signum() };
    }

    /// Twice a second: the clock, the battery, what covers the widgets, and what is due.
    fn look(&mut self) -> Result<()> {
        self.follow_desktop();
        let (today, hour) = dates::now();
        (self.live.today, self.live.hour, self.live.now) = (today, hour, usage::now());
        if self.state.is_shown(Kind::Buddy) {
            self.live.battery = battery();
        }
        for i in 0..self.widgets.len() {
            let widget = &self.widgets[i];
            let (left, top) = (self.area.0 + widget.at.0, self.area.1 + widget.at.1);
            let covered = self.test.is_none()
                && is_covered(RECT { left, top, right: left + widget.size.0, bottom: top + widget.size.1 });
            let widget = &mut self.widgets[i];
            widget.covered = covered;
            if covered {
                widget.growth = 1.0;
            }
        }
        if self.state.focus.has_ended(self.live.now) {
            self.save();
            self.cheer();
            match &self.test {
                Some(test) => test.log("Sound"),
                None => {
                    let _ =
                        unsafe { PlaySoundW(w!("Notification.Default"), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT) };
                }
            }
        }
        if self.ask_weather.is_some_and(|due| due <= Instant::now()) && self.state.is_shown(Kind::Weather) {
            self.ask_weather = None;
            if let Some(town) = self.state.town.clone() {
                self.readings.look_outside(town);
            }
        }
        self.refresh(false)?;
        self.save_now();
        Ok(())
    }

    fn cheer(&mut self) {
        if self.may_move() {
            self.live.hop = HOP;
        }
    }

    fn read_news(&mut self) -> Result<()> {
        for news in self.readings.news() {
            match news {
                News::Song(song) => self.live.song = song,
                News::Load(processor, memory) => {
                    (self.live.load.processor, self.live.load.memory) = (processor, memory)
                }
                News::Usage(usage) => self.live.usage = usage,
                News::Weather(town, report) if self.state.town.as_ref() == Some(&town) => {
                    let failed = report == Report::Offline;
                    self.ask_weather = Some(Instant::now() + if failed { TRY_AGAIN } else { WEATHER_AGE });
                    if !failed || !matches!(self.live.weather, Report::Known(_)) {
                        self.live.weather = report; // Without a connection, the last weather stays.
                    }
                }
                News::Weather(..) => (),
                News::Found(name, found) => match found {
                    Ok(Some(town)) => {
                        self.live.weather = Report::Unknown;
                        self.readings.look_outside(town.clone());
                        self.state.town = Some(town);
                        self.save();
                    }
                    Ok(None) => {
                        self.state.town = None;
                        self.live.weather = Report::NoSuchTown(name);
                    }
                    Err(_) => {
                        self.state.town = None;
                        self.live.weather = Report::Offline;
                    }
                },
            }
        }
        self.refresh(false)
    }

    // The mouse.

    fn index(&self, window: HWND) -> Option<usize> {
        self.widgets.iter().position(|widget| widget.window == window)
    }

    fn what_at(&self, i: usize, (x, y): (i32, i32)) -> Option<What> {
        self.card(i).at(x as f32 / self.unit, y as f32 / self.unit)
    }

    fn press(&mut self, i: usize, (x, y): (i32, i32), again: bool) -> Result<()> {
        let widget = &self.widgets[i];
        let (kind, at) = (widget.kind, widget.at);
        let what = self.what_at(i, (x, y));
        let typed_here = |typing: &Typing| typing.kind == kind && what == Some(What::Type(typing.field));
        if self.typing.as_ref().is_some_and(typed_here) {
            return self.place_caret(i, (x, y), again);
        }
        self.finish_typing(true)?;
        unsafe { SetCapture(self.widgets[i].window) };
        self.held = Some(Held { kind, from: (at.0 + x, at.1 + y), at, what, drags: false });
        self.refresh(false)
    }

    fn mouse_moved(&mut self, i: usize, (x, y): (i32, i32), pressed: bool) -> Result<()> {
        // The window goes along with the mouse, so only places on the screen count.
        let mouse = (self.widgets[i].at.0 + x, self.widgets[i].at.1 + y);
        let from = self.px(DRAG_FROM);
        if let Some(held) = &mut self.held {
            let way = (mouse.0 - held.from.0, mouse.1 - held.from.1);
            if !held.drags && (way.0 as f32).hypot(way.1 as f32) >= from {
                held.drags = true;
                let kind = held.kind;
                self.bring_up(kind)?;
            }
            let Some(held) = self.held.as_ref().filter(|held| held.drags) else { return Ok(()) };
            let (at, kind) = ((held.at.0 + way.0, held.at.1 + way.1), held.kind);
            return self.widgets.iter().position(|widget| widget.kind == kind).map_or(Ok(()), |i| self.put(i, at));
        }
        if pressed && self.typing.as_ref().is_some_and(|typing| typing.kind == self.widgets[i].kind) {
            return self.place_caret(i, (x, y), true);
        }
        unsafe {
            let mut leaving = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: self.widgets[i].window,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut leaving);
        }
        let over = self.what_at(i, (x, y)).map(|what| (self.widgets[i].kind, what));
        self.hover(over)
    }

    fn hover(&mut self, over: Option<(Kind, What)>) -> Result<()> {
        if over != self.hovered {
            self.hovered = over;
            self.refresh(false)?;
        }
        Ok(())
    }

    /// Lets it lie on top of the other widgets.
    fn bring_up(&mut self, kind: Kind) -> Result<()> {
        let Some(i) = self.widgets.iter().position(|widget| widget.kind == kind) else { return Ok(()) };
        let widget = self.widgets.remove(i);
        let children = self.root.Children()?;
        children.Remove(&widget.visual)?;
        children.InsertAtTop(&widget.visual)?;
        self.widgets.push(widget);
        if let Some(i) = self.state.shown.iter().position(|shown| shown.kind == kind) {
            let shown = self.state.shown.remove(i);
            self.state.shown.push(shown);
        }
        self.order();
        Ok(())
    }

    fn end_hold(&mut self) -> Option<Held> {
        let held = self.held.take()?;
        let _ = unsafe { ReleaseCapture() };
        Some(held)
    }

    fn release(&mut self, i: usize, at: (i32, i32)) -> Result<()> {
        let Some(held) = self.end_hold() else { return Ok(()) };
        if held.drags {
            return self.drop_at(held.kind);
        }
        match held.what.filter(|what| self.what_at(i, at) == Some(*what)) {
            Some(what) => self.act(held.kind, what, Some((i, at))),
            None => Ok(()),
        }
    }

    fn drop_at(&mut self, kind: Kind) -> Result<()> {
        let Some(i) = self.widgets.iter().position(|widget| widget.kind == kind) else { return Ok(()) };
        let (size, area, unit) = (self.widgets[i].size, self.area_size(), self.unit);
        let (left, top) = self.widgets[i].at;
        let at = (left.min(area.0 - size.0).max(0), top.min(area.1 - size.1).max(0));
        if let Some(shown) = self.state.shown.iter_mut().find(|shown| shown.kind == kind) {
            shown.spot = Some(Spot::of(at, size, area, unit));
        }
        self.save();
        self.put(i, at)
    }

    // What clicks do.

    fn act(&mut self, kind: Kind, what: What, clicked: Option<(usize, (i32, i32))>) -> Result<()> {
        let today = self.live.today;
        match what {
            What::Previous | What::PlayOrPause | What::Next => {
                let press = match what {
                    What::Previous => Press::Previous,
                    What::Next => Press::Next,
                    _ => Press::PlayOrPause,
                };
                match &self.test {
                    Some(test) => test.log(&format!("{press:?}")),
                    None => self.readings.press(press),
                }
                if let (What::PlayOrPause, Some(song)) = (what, &mut self.live.song) {
                    song.playing ^= true; // The player says so itself a moment later.
                }
            }
            What::Shake => {
                if self.may_move() {
                    self.live.shaking = SHAKE
                }
            }
            What::Pet => self.cheer(),
            What::StartOrPause => {
                self.state.focus.start_or_pause(self.live.now);
                self.save()
            }
            What::Task(i) => {
                if let Some(task) = self.state.tasks.get_mut(i) {
                    task.done ^= true;
                    self.save()
                }
            }
            What::Habit(i) => {
                if let Some(habit) = self.state.habits.get_mut(i) {
                    habit.toggle(today);
                    self.save()
                }
            }
            What::Months(months) => self.live.months += months,
            What::ThisMonth => self.live.months = 0,
            What::Later { months, days } => {
                let mut countdown = self.state.countdown(today);
                countdown.day = dates::months_later(countdown.day, months) + days;
                self.state.countdown = Some(countdown);
                self.save();
            }
            What::Type(field) => {
                self.start_typing(kind, field);
                self.refresh(false)?;
                if let Some((i, at)) = clicked.filter(|_| field == Field::Note) {
                    self.place_caret(i, at, false)?;
                }
            }
        }
        self.refresh(false)
    }

    fn entries(&self, i: usize, at: (i32, i32)) -> Vec<Entry<Choice>> {
        let mut entries = vec![];
        let kind = self.widgets[i].kind;
        match (kind, self.what_at(i, at)) {
            (Kind::Focus, _) => {
                let minutes = self.state.focus.minutes;
                entries.extend([5, 15, 25, 50].map(|choice| {
                    Entry::checked(&format!("{choice} minutes"), choice == minutes, Choice::Minutes(choice))
                }));
                entries.push(Entry::new("Start over", Choice::StartOver));
            }
            (Kind::Weather, _) if self.state.town.is_some() => {
                entries.push(Entry::new("Change town", Choice::Do(What::Type(Field::Town))));
                entries.push(Entry::new("Forget the town", Choice::ForgetTown));
            }
            (Kind::Tasks, what) => {
                if let Some(What::Task(i)) = what {
                    entries.push(Entry::new("Change task", Choice::Do(What::Type(Field::Task(i)))));
                    entries.push(Entry::new("Remove task", Choice::RemoveTask(i)));
                }
                if self.state.tasks.iter().any(|task| task.done) {
                    entries.push(Entry::new("Remove finished tasks", Choice::RemoveDone));
                }
            }
            (Kind::Habits, what) => {
                if let Some(What::Habit(i)) = what {
                    entries.push(Entry::new("Rename habit", Choice::Do(What::Type(Field::Habit(i)))));
                    entries.push(Entry::new("Remove habit", Choice::RemoveHabit(i)));
                }
                if self.state.habits.len() < MOST_HABITS {
                    entries.push(Entry::new("Add a habit", Choice::Do(What::Type(Field::NewHabit))));
                }
            }
            _ => (),
        }
        if !entries.is_empty() {
            entries.push(Entry::Line);
        }
        entries.push(Entry::checked("Widgets may move", self.state.movement, Choice::Movement));
        entries.push(Entry::new(format!("Hide {}", kind.name()), Choice::Hide(kind)));
        entries
    }

    fn choose(&mut self, kind: Kind, choice: Choice) -> Result<()> {
        match choice {
            Choice::Do(what) => return self.act(kind, what, None),
            Choice::Hide(kind) => return self.toggle(kind),
            Choice::Minutes(minutes) => self.state.focus = Focus::new(minutes),
            Choice::StartOver => self.state.focus = Focus::new(self.state.focus.minutes),
            Choice::RemoveTask(i) => {
                if i < self.state.tasks.len() {
                    self.state.tasks.remove(i);
                }
            }
            Choice::RemoveDone => self.state.tasks.retain(|task| !task.done),
            Choice::RemoveHabit(i) => {
                if i < self.state.habits.len() {
                    self.state.habits.remove(i);
                }
            }
            Choice::ForgetTown => (self.state.town, self.live.weather) = (None, Report::Unknown),
            Choice::Movement => return self.toggle_movement(),
        }
        self.save();
        self.refresh(true)
    }

    // Typing.

    fn start_typing(&mut self, kind: Kind, field: Field) {
        let name = match field {
            Field::Town => self.state.town.as_ref().map(|town| town.name.clone()),
            Field::Task(i) => self.state.tasks.get(i).map(|task| task.name.clone()),
            Field::Habit(i) => self.state.habits.get(i).map(|habit| habit.name.clone()),
            Field::Countdown => Some(self.state.countdown(self.live.today).name),
            Field::Note => Some(self.state.note.clone()),
            Field::NewTask | Field::NewHabit => None,
        };
        self.typing = Some(Typing {
            kind,
            field,
            text: TextBox::with(&name.unwrap_or_default(), field == Field::Note),
            high: None,
        });
        if let Some(widget) = self.widgets.iter().find(|widget| widget.kind == kind).filter(|_| self.test.is_none()) {
            input::take_focus(widget.window);
        }
    }

    /// Returns the field if something was typed in it. An empty name changes nothing.
    fn finish_typing(&mut self, keep: bool) -> Result<Option<Field>> {
        let Some(typing) = self.typing.take() else { return Ok(None) };
        self.live.typing = None;
        let name = typing.text.text().trim().to_string();
        let kept = keep && !name.is_empty();
        if kept {
            match typing.field {
                Field::Town => {
                    // Clicking away from the name that is already there is not a wish to look it up again.
                    if self.state.town.as_ref().is_none_or(|town| town.name != name) {
                        self.live.weather = Report::Looking;
                        self.state.town = None;
                        self.readings.find(name);
                    }
                }
                Field::Task(i) => {
                    if let Some(task) = self.state.tasks.get_mut(i) {
                        task.name = name
                    }
                }
                Field::NewTask => self.state.tasks.push(Task { name, done: false }),
                Field::Habit(i) => {
                    if let Some(habit) = self.state.habits.get_mut(i) {
                        habit.name = name
                    }
                }
                Field::NewHabit => self.state.habits.push(Habit { name, days: vec![] }),
                Field::Countdown => {
                    let day = self.state.countdown(self.live.today).day;
                    self.state.countdown = Some(crate::widget_state::Countdown { name, day });
                }
                Field::Note => (), // It is kept at each letter.
            }
            self.save();
        }
        self.refresh(false)?;
        Ok(kept.then_some(typing.field))
    }

    fn typing_place(&self, i: usize, field: Field) -> Place {
        self.card(i).place_of(What::Type(field)).unwrap_or_default().scaled(self.unit)
    }

    fn place_caret(&mut self, i: usize, (x, y): (i32, i32), keep_anchor: bool) -> Result<()> {
        let Some(typing) = &self.typing else { return Ok(()) };
        let (text, place) = (typing.text.text(), self.typing_place(i, typing.field));
        let (x, y) = (x as f32 - place.x, y as f32 - place.y);
        let letter = if typing.field == Field::Note {
            self.note_text(&text)?.letter_at(&text, x, y)?
        } else {
            let laid = self.graphics.text(&text, Font::Text, self.px(TEXT), f32::MAX.min(100_000.0))?;
            laid.nearest_letter(
                &text,
                x + scrolled(laid.letter_start(&text, typing.text.caret)?, place.width - self.px(2.0 * INSET))
                    - self.px(INSET),
            )?
        };
        if let Some(typing) = &mut self.typing {
            typing.text.move_to(letter, keep_anchor);
        }
        self.refresh(false)
    }

    /// Goes to the line above or below.
    fn change_line(&mut self, down: bool, shift: bool) -> Result<()> {
        let Some(typing) = &self.typing else { return Ok(()) };
        let text = typing.text.text();
        let laid = self.note_text(&text)?;
        let caret = laid.letter_place(&text, typing.text.caret)?;
        let y = caret.y + caret.height * if down { 1.5 } else { -0.5 };
        let letter = if y < 0.0 {
            0
        } else if y > laid.height {
            usize::MAX
        } else {
            laid.letter_at(&text, caret.x, y)?
        };
        if let Some(typing) = &mut self.typing {
            typing.text.move_to(letter, shift);
        }
        Ok(())
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> Result<()> {
        let is_down = |key: VIRTUAL_KEY| self.test.is_none() && unsafe { GetKeyState(key.0 as i32) } < 0;
        let (shift, control) = (is_down(VK_SHIFT), is_down(VK_CONTROL) && !is_down(VK_MENU));
        let Some(typing) = &mut self.typing else { return Ok(()) };
        let (kind, is_note, before) = (typing.kind, typing.field == Field::Note, typing.text.text());
        match key {
            VK_ESCAPE => {
                self.finish_typing(false)?;
            }
            VK_RETURN if is_note => {
                typing.text.insert("\n");
                self.typed(&before)?
            }
            VK_RETURN => {
                // After a new task comes the next one.
                if self.finish_typing(true)? == Some(Field::NewTask) && self.state.tasks.len() < MOST_TASKS {
                    self.start_typing(kind, Field::NewTask);
                }
            }
            VK_UP | VK_DOWN if is_note => self.change_line(key == VK_DOWN, shift)?,
            _ => {
                let window = self.picture;
                match typing.text.press(key, shift, control) {
                    Typed::Nothing | Typed::Moved => (),
                    Typed::Changed => self.typed(&before)?,
                    Typed::Copy(text) => {
                        if self.test.is_none() {
                            input::set_clipboard_text(window, &text)
                        }
                    }
                    Typed::Cut(text) => {
                        if self.test.is_none() {
                            input::set_clipboard_text(window, &text);
                        }
                        self.typed(&before)?;
                    }
                    Typed::Paste => {
                        if let Some(text) = self.test.is_none().then(|| input::clipboard_text(window)).flatten() {
                            typing.text.insert(&text);
                            self.typed(&before)?;
                        }
                    }
                }
            }
        }
        self.refresh(false)
    }

    fn letter(&mut self, unit: u16) -> Result<()> {
        let Some(typing) = &mut self.typing else { return Ok(()) };
        let units: Vec<u16> = typing.high.take().into_iter().chain([unit]).collect();
        if (0xD800..0xDC00).contains(&unit) {
            typing.high = Some(unit); // The other half of the letter comes next.
            return Ok(());
        }
        let text = String::from_utf16_lossy(&units);
        if text.chars().all(char::is_control) {
            return Ok(()); // Enter and the like come as keys too.
        }
        let before = typing.text.text();
        typing.text.insert(&text);
        self.typed(&before)?;
        self.refresh(false)
    }

    /// Keeps the note at each letter, as long as it fits on its sign.
    fn typed(&mut self, before: &str) -> Result<()> {
        let Some(typing) = self.typing.as_ref().filter(|typing| typing.field == Field::Note) else { return Ok(()) };
        let text = typing.text.text();
        if text.len() > before.len() && self.note_text(&text)?.height > self.px(HIGHEST_NOTE) {
            if let Some(typing) = &mut self.typing {
                typing.text = TextBox::with(before, true);
            }
            return Ok(());
        }
        self.state.note = text;
        self.save();
        Ok(())
    }

    // Messages.

    fn answer_test(&mut self, i: Option<usize>, w: usize, l: isize) -> Option<isize> {
        let test = self.test.as_mut()?;
        match w {
            Test::SET_MOUSE => test.mouse = ((l >> 32) as i32, l as i32),
            Test::SET_MENU_CHOICE => test.menu_choice = Some(l as usize),
            Test::GROWTH => return Some((self.widgets.get(i?)?.growth * 1000.0) as isize),
            Test::STATE => return Some(self.tick as isize),
            _ => return None,
        }
        Some(0)
    }

    /// None if it is up to Windows.
    fn handle(&mut self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<(Result<()>, Option<Menu>)> {
        if window == self.picture {
            return Some((
                match message {
                    WM_TIMER if w.0 == TICK_TIMER => self.step(),
                    WM_TIMER if w.0 == LOOK_TIMER => self.look(),
                    NEWS => self.read_news(),
                    WM_ENDSESSION if w.0 != 0 => {
                        self.save_now();
                        Ok(())
                    }
                    _ => return None,
                },
                None,
            ));
        }
        let i = self.index(window)?;
        let at = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16) as i16 as i32);
        Some((
            match message {
                WM_LBUTTONDOWN => self.press(i, at, w.0 as u32 & 4 != 0), // With shift, it selects up to there.
                WM_MOUSEMOVE => self.mouse_moved(i, at, w.0 as u32 & 1 != 0),
                WM_LBUTTONUP => self.release(i, at),
                WM_MOUSELEAVE => self.hover(None),
                WM_CAPTURECHANGED => match self.held.take() {
                    Some(held) if held.drags => self.drop_at(held.kind),
                    _ => Ok(()),
                },
                WM_RBUTTONUP if self.held.is_none() => {
                    if let Err(problem) = self.finish_typing(true) {
                        return Some((Err(problem), None));
                    }
                    self.menu_open = true;
                    let widget = &self.widgets[i];
                    let (left, top) = (self.area.0 + widget.at.0 + at.0, self.area.1 + widget.at.1 + at.1);
                    let chosen_by_test = self.test.as_mut().map(|test| test.menu_choice.take());
                    return Some((
                        Ok(()),
                        Some(Menu {
                            kind: self.widgets[i].kind,
                            owner: window,
                            at: (left, top),
                            entries: self.entries(i, at),
                            chosen_by_test,
                        }),
                    ));
                }
                WM_KEYDOWN => self.key(VIRTUAL_KEY(w.0 as u16)),
                WM_CHAR => self.letter(w.0 as u16),
                WM_KILLFOCUS if !self.menu_open => self.finish_typing(true).map(|_| ()),
                _ => return None,
            },
            None,
        ))
    }
}

/// What is left to do once the widgets are no longer borrowed, because it lets other messages in.
struct Menu {
    kind: Kind,
    owner: HWND,
    at: (i32, i32),
    entries: Vec<Entry<Choice>>,
    chosen_by_test: Option<Option<usize>>,
}

fn open_menu(menu: Menu) -> Result<()> {
    let (x, y) = menu.at;
    let place = RECT { left: x, top: y, right: x, bottom: y };
    let choice = match menu.chosen_by_test {
        None => menu::choose(menu.owner, place, DockEdge::Top, menu.entries),
        Some(chosen) => chosen.and_then(|i| menu::pick(menu.entries, i)),
    };
    with(|widgets| {
        widgets.menu_open = false;
        choice.map_or(Ok(()), |choice| widgets.choose(menu.kind, choice))
    })
    .unwrap_or(Ok(()))
}

/// Between the sides of a box and what is typed in it, in units.
const INSET: f32 = 4.0;

/// How far a line is moved to the left, so that the caret can be seen.
fn scrolled(caret: f32, width: f32) -> f32 {
    (caret - width).max(0.0)
}

fn draw_piece(graphics: &Graphics, pen: &Pen, piece: &Piece, drawn: &Drawn, unit: f32) -> Result<()> {
    let font = |bold: bool| if bold { Font::Bold } else { Font::Text };
    match piece {
        Piece::Text { text, place, size, bold, color, align } => {
            let place = place.scaled(unit);
            let text = graphics.text(text, font(*bold), size * unit, place.width)?;
            let room = place.width - text.width;
            let x = place.x
                + match align {
                    Align::Left => 0.0,
                    Align::Middle => room / 2.0,
                    Align::Right => room,
                };
            pen.text(&text, x.round(), place.y.round(), *color)
        }
        Piece::Button { text, place, symbol, what } => {
            let hovered = what.is_some() && drawn.hovered == *what;
            let place = place.scaled(unit);
            if !symbol || hovered {
                pen.fill(place, 8.0 * unit, if hovered { 0x33FFFFFF } else { 0x1AFFFFFF })?;
            }
            if !symbol {
                pen.outline(place, 8.0 * unit, unit.round().max(1.0), 0x5CFFFFFF)?;
            }
            let text =
                graphics.text(text, if *symbol { Font::Symbols } else { Font::Text }, 12.0 * unit, place.width)?;
            let (x, y) = (place.x + (place.width - text.width) / 2.0, place.y + (place.height - text.height) / 2.0);
            pen.text(&text, x.round(), y.round(), if what.is_some() { LIGHT } else { 0x60F2F2F5 })
        }
        Piece::Tick { x, y, on } => {
            let place = Place { x: *x, y: *y, width: 15.0, height: 15.0 }.scaled(unit);
            if !on {
                return pen.outline(place, 3.0 * unit, 1.5 * unit, LIGHT);
            }
            pen.fill(place, 3.0 * unit, graphics.style().accent)?;
            let at = |x: f32, y: f32| (place.x + x * unit, place.y + y * unit);
            pen.line(at(3.5, 7.8), at(6.5, 10.8), 2.0 * unit, 0xFF1D2A18)?;
            pen.line(at(6.0, 10.8), at(11.5, 4.5), 2.0 * unit, 0xFF1D2A18)
        }
        Piece::Area { .. } => Ok(()),
        Piece::Typing { field, place, size, bold, color, text, hint } => {
            let place = place.scaled(unit);
            let is_note = *field == Field::Note;
            let lay = |text: &str| {
                if is_note {
                    graphics.wrapped(text, font(*bold), size * unit, place.width)
                } else {
                    graphics.text(text, font(*bold), size * unit, 100_000.0)
                }
            };
            let typing = drawn.typing.as_ref().filter(|(typed, ..)| typed == field);
            let inset = if is_note { 0.0 } else { INSET * unit };
            let Some((_, typed, anchor, caret)) = typing else {
                if !is_note && drawn.hovered == Some(What::Type(*field)) {
                    pen.fill(place, 6.0 * unit, 0x1AFFFFFF)?;
                }
                let (shown, color) =
                    if text.is_empty() { (*hint, *color & 0xFFFFFF | 0xA0000000) } else { (text.as_str(), *color) };
                let shown =
                    if is_note { lay(shown)? } else { graphics.text(shown, font(*bold), size * unit, place.width)? };
                return pen.clipped(Place { height: place.height + 4.0 * unit, ..place }, |pen| {
                    pen.text(&shown, place.x, place.y + if is_note { 0.0 } else { 2.0 * unit }, color)
                });
            };
            if !is_note {
                pen.fill(place, 6.0 * unit, 0x26FFFFFF)?;
            }
            let laid = lay(typed)?;
            let end = laid.letter_place(typed, *caret)?;
            let (x, y) = (
                place.x + inset - if is_note { 0.0 } else { scrolled(end.x, place.width - 2.0 * inset) },
                place.y + if is_note { 0.0 } else { 2.0 * unit },
            );
            pen.clipped(Place { height: place.height + 4.0 * unit, ..place }, |pen| {
                for letter in *anchor.min(caret)..*anchor.max(caret) {
                    let letter = laid.letter_place(typed, letter)?;
                    pen.fill(Place { x: x + letter.x, y: y + letter.y, ..letter }, 0.0, 0x804F93C4)?;
                }
                pen.text(&laid, x, y, *color)?;
                pen.fill(
                    Place { x: (x + end.x).round(), y: y + end.y, width: (1.5 * unit).round(), height: end.height },
                    0.0,
                    *color,
                )
            })
        }
    }
}

unsafe extern "system" fn on_other_window(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with(Widgets::follow_desktop);
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == WM_WINDOWPOSCHANGING && !ORDERING.get() {
        // Windows points to the change that it is about to make.
        unsafe { (*(l.0 as *mut WINDOWPOS)).flags |= SWP_NOZORDER };
    }
    if message == Test::MESSAGE {
        if let Some(answer) = with(|widgets| widgets.answer_test(widgets.index(window), w.0, l.0)).flatten() {
            return LRESULT(answer);
        }
    }
    // Some calls of the widgets send messages back at once. Those find them busy and take their usual course.
    match with(|widgets| widgets.handle(window, message, w, l)).flatten() {
        Some((done, menu)) => {
            if let Err(problem) = done.and_then(|_| menu.map_or(Ok(()), open_menu)) {
                start_over(problem);
            }
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
