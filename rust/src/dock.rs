//! The dock itself: where it is, when it shows, and what happens when it is clicked or dragged.
pub use self::status_area::BarChange;
use self::status_area::StatusArea;
use crate::apps::{self, DockItem};
use crate::customize::{self, Customize};
use crate::devices;
use crate::flyouts::{Flyout, Flyouts, Home};
use crate::graphics::{Font, Graphics, Place, Text, LIGHT};
use crate::hiding::{Hiding, Situation};
use crate::input::{self, animates, InputWatch};
use crate::install::Places;
use crate::keys::{self, Allowed, Messages};
use crate::languages;
use crate::layout::{is_upright, Part, GAP_TO_EDGE};
use crate::look::Change;
use crate::lookup::Pretend;
use crate::menu::{self, Entry};
use crate::motion::Motion;
use crate::newcomer::{self, FoundApp};
use crate::panel::{self, Panel, Wish};
use crate::popup::{keep_on, Popup, BACK};
use crate::power::Power;
use crate::recent;
use crate::scene::{DockEdge, SceneKind};
use crate::scenery::Scenery;
use crate::search::{self, Target};
use crate::settings::{BarSpot, Settings};
use crate::switch_scene::Sign;
use crate::switcher::{self, Switcher};
use crate::system_menu;
use crate::taskbar::Taskbar;
use crate::testing::Test;
use crate::tray::{Tray, TrayIcon};
use crate::view::{corner_in, Facts, View, HOVERED};
use crate::watch::{self, clock, Ask, Watch};
use crate::widget_state::Kind;
use crate::widgets;
use crate::windows_list::{is_covered, Window};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::sync::mpsc::{sync_channel, SyncSender};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DwmFlush, DwmSetWindowAttribute, DWMWA_USE_HOSTBACKDROPBRUSH};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;

mod status_area;

const FACTS_READY: u32 = WM_APP + 1;
const FRAME: u32 = WM_APP + 2;
const SCREEN_CHANGED: u32 = WM_APP + 3;
const EDGE_NEWS: u32 = WM_APP + 4;
const TRAY_CHANGED: u32 = WM_APP + 5;
const PANEL_NEWS: u32 = WM_APP + 6;
const START_KEY: u32 = WM_APP + 7;
const SWITCH_STEP: u32 = WM_APP + 8;
const SWITCH_FINISH: u32 = WM_APP + 9;
const NEWCOMER_READY: u32 = WM_APP + 10;
const RADIO_NEWS: u32 = WM_APP + 11;

const SCENE_TIMER: usize = 1;
const LOOK_TIMER: usize = 2;
const TIP_TIMER: usize = 3;
const PANEL_SCENE_TIMER: usize = 4;
const REVEAL_TIMER: usize = 5;
const ALT_TIMER: usize = 6;
const STATUS_TIMER: usize = 7;
const LOOK_STEP: u32 = 100;
const TIP_DELAY: u32 = 600;

// How far the mouse goes before it drags. Longer on a button, so an unsteady click still counts as a click.
const DRAG_FROM: f64 = 6.0;
const DRAG_FROM_BUTTON: f64 = 18.0;
/// This near to a side of the screen, that side becomes the dock's place.
const SIDE_ZONE: f64 = 90.0;

type Area = (i32, i32, i32, i32);

/// What a click or a choice in a menu does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Open(String),
    Show(Window),
    Minimize(Window),
    Close(Vec<Window>),
    Pin(String, bool),
    Scene(SceneKind),
    Previous,
    PlayOrPause,
    Next,
    Start,
    Tray,
    /// Opens or closes a pop-up of Windows at the status bar or the dock.
    Flyout(Flyout),
    /// Lets a USB device be unplugged.
    Eject(u32),
    /// Lets this window type in another language.
    Language(Window, isize),
    /// Opens a file in an app.
    OpenWith(String, String),
    StatusBar(BarChange),
    /// Opens or closes the battery panel of the status bar.
    StatusPanel,
    WindowsKeyOpensPanel,
    AltTabOpensSwitcher,
    HideTaskbar(bool),
    /// Shows or hides a widget on the desktop.
    Widget(Kind),
    MoveWidgets,
    /// Opens the Customize window.
    Customize,
    Change(Change),
    StartWithWindows(bool),
    ReadClaude(bool),
    /// Opens something from the Start panel.
    Run(Target),
    RunAsAdministrator(String),
    ShowInFolder(String),
    PinInStart(Vec<String>),
    Power(Power),
    Quit,
}

struct Press {
    at: (i32, i32),
    part: Option<Part>,
    distance: f64,
}

pub struct Dock {
    settings: Settings,
    settings_file: PathBuf,
    test: Option<Test>, // Instead of the real mouse, windows and apps.
    view: View,
    scenery: Scenery,
    seen: HWND,  // Shows everything. Clicks go through it.
    input: HWND, // Shows nothing, but takes the mouse where the dock is.
    screen: Area,
    area: Area,         // The part of the screen without a visible taskbar.
    corner: (i32, i32), // The dock's place in the area.
    scale: f32,         // Of the dock, which the person can make smaller or larger.
    screen_scale: f32,
    watch: Watch,
    latest: Facts, // Everything that is known.
    facts: Facts,  // What the dock itself shows.
    status: StatusArea,
    flyouts: Option<Flyouts>, // Not in a test.
    motion: Motion,
    frames: Frames,
    last_frame: Instant,
    hiding: Hiding,
    input_watch: InputWatch,
    full_screen: bool,
    menu_open: bool,
    is_away: bool,
    place_after_motion: bool,
    scenery_away: bool, // Until the dock has settled at another edge.
    pressed: Option<Press>,
    is_dragging: bool,
    reachable: Vec<DockEdge>, // The mouse has been away from these, so coming near them counts.
    hovered: Option<Hovered>,
    tip: Popup,
    tray: Tray,
    tray_list: Popup,
    tray_icons: Vec<TrayIcon>, // As the open list shows them.
    panel: Panel,
    switcher: Switcher,
    customize: Customize,
    looking: Option<Receiver<Vec<FoundApp>>>, // For what someone new could want on the dock.
    found_apps: Vec<FoundApp>,
    installed: Option<Places>, // None if it was only started from some folder.
    taskbar: Taskbar,
    looks: u32,
    had_focus: bool, // A panel or the list of tray icons, so losing it closes them.
    keys_allowed: Arc<Allowed>,
    _target: DesktopWindowTarget,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hovered {
    Part(Part),
    TrayIcon(usize),
    Panel(usize),
    Bar(usize),
}

// The list of tray icons.
const TRAY_CELL: f32 = 36.0;
const TRAY_ICON: f32 = 18.0;
const TRAY_PADDING: f32 = 9.0;
const TRAY_COLUMNS: usize = 5;

pub struct Options {
    pub settings: Settings,
    pub settings_file: PathBuf,
    pub test_area: Option<Area>,
    pub is_new: bool,
}

static STARTED: OnceLock<Instant> = OnceLock::new();
thread_local!(static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) });

/// Shows the dock until it is closed.
pub fn run(options: Options) -> Result<()> {
    unsafe {
        let _ = STARTED.set(Instant::now());
        menu::allow_dark();
        let dock = Dock::open(options)?;
        SetTimer(dock.input, LOOK_TIMER, LOOK_STEP, None);
        if dock.test.is_none() {
            edge_message(ABM_NEW, dock.input);
        }
        let mut dock = dock;
        widgets::open(
            dock.view.graphics(),
            dock.area,
            dock.screen_scale,
            (dock.settings.scene, !dock.settings.look.no_scenery),
            dock.settings_file.with_file_name("widgets.json"),
            dock.test.is_some(),
        )?;
        if dock.settings.hide_taskbar {
            dock.taskbar.hide(&mut dock.settings);
        }
        DOCK.with(|d| *d.borrow_mut() = Some(dock));
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        widgets::close();
        widgets::abandon();
        if let Some(mut dock) = DOCK.with(|d| d.borrow_mut().take()) {
            dock.taskbar.show(&mut dock.settings, true);
            if dock.test.is_none() {
                edge_message(ABM_REMOVE, dock.input);
            }
        }
    }
    Ok(())
}

/// Windows only reports full screen apps to registered screen bars. No space is reserved.
unsafe fn edge_message(message: u32, window: HWND) {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window,
        uCallbackMessage: EDGE_NEWS,
        ..Default::default()
    };
    SHAppBarMessage(message, &mut data);
}

/// A test gets places of its own, if it has put a program there.
fn installed_places(settings_file: &Path, is_test: bool) -> Option<Places> {
    if is_test {
        return settings_file.parent().map(Places::pretended).filter(|places| places.program().exists());
    }
    Some(Places::usual()).filter(Places::is_this_program)
}

pub fn free_area() -> Area {
    let mut area = RECT::default();
    let _ = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default()) };
    (area.left, area.top, area.right, area.bottom)
}

fn main_screen() -> Area {
    unsafe { (0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

pub fn scale_at(area: Area) -> f32 {
    let (mut dpi, mut dpi_y) = (96, 96);
    let _ = unsafe {
        GetDpiForMonitor(
            MonitorFromPoint(POINT { x: area.0, y: area.1 }, MONITOR_DEFAULTTOPRIMARY),
            MDT_EFFECTIVE_DPI,
            &mut dpi,
            &mut dpi_y,
        )
    };
    dpi as f32 / 96.0
}

pub fn rect((left, top, right, bottom): Area) -> RECT {
    RECT { left, top, right, bottom }
}

fn distance(a: (i32, i32), b: (i32, i32)) -> f64 {
    ((a.0 - b.0) as f64).hypot((a.1 - b.1) as f64)
}

/// Sends a message to the window at each screen refresh, for as long as something moves.
struct Frames {
    wake: SyncSender<()>,
    running: Arc<AtomicBool>,
    waiting: Arc<AtomicBool>,
}

impl Frames {
    fn new(tell: Window) -> Self {
        let (wake, woken) = sync_channel(1);
        let (running, waiting) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let (runs, waits) = (running.clone(), waiting.clone());
        thread::spawn(move || {
            while woken.recv().is_ok() {
                while runs.load(Ordering::Acquire) {
                    if unsafe { DwmFlush() }.is_err() {
                        thread::sleep(Duration::from_millis(16)); // While the screen is off, for example.
                    }
                    // A busy dock gets one message, not a queue of them.
                    if !waits.swap(true, Ordering::AcqRel)
                        && unsafe { PostMessageW(tell.handle(), FRAME, None, None) }.is_err()
                    {
                        return;
                    }
                }
            }
        });
        Frames { wake, running, waiting }
    }

    /// Returns whether it was still.
    fn start(&self) -> bool {
        let was_still = !self.running.swap(true, Ordering::AcqRel);
        let _ = self.wake.try_send(()); // A full channel means that it is waking up already.
        was_still
    }
}

/// What is left to do once the dock is no longer borrowed, because it lets other messages in.
struct Menu {
    place: RECT,
    edge: DockEdge,
    owner: HWND,
    entries: Vec<Entry<Action>>,
    chosen_by_test: Option<Option<usize>>,
}

impl Dock {
    unsafe fn open(options: Options) -> Result<Dock> {
        let Options { settings, settings_file, test_area, is_new } = options;
        let area = test_area.unwrap_or_else(free_area);
        let scale = scale_at(area);

        let module = GetModuleHandleW(None)?;
        let class = w!("Dockcraft");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        let quiet = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let panel_class = panel::CLASS;
        RegisterClassW(&WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(on_message),
            hInstance: module.into(),
            lpszClassName: panel_class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        });
        status_area::register_classes()?;
        let input = CreateWindowExW(quiet, class, w!("Dockcraft"), WS_POPUP, 0, 0, 0, 0, None, None, module, None)?;
        let seen = CreateWindowExW(
            quiet | WS_EX_LAYERED | WS_EX_TRANSPARENT,
            class,
            w!("Dockcraft picture"),
            WS_POPUP,
            area.0,
            area.1,
            area.2 - area.0,
            area.3 - area.1,
            input,
            None,
            module,
            None,
        )?;
        SetLayeredWindowAttributes(seen, COLORREF(0), 255, LWA_ALPHA)?;
        let yes = BOOL(1);
        DwmSetWindowAttribute(seen, DWMWA_USE_HOSTBACKDROPBRUSH, &yes as *const _ as _, 4)?;
        SetPropW(seen, w!("NonRudeHWND"), HANDLE(1 as _))?; // Else Windows could take it for a full screen app.

        let view = View::new(Graphics::new(settings.look.style())?, scale)?;
        let mut scenery = Scenery::new(view.graphics(), input, SCENE_TIMER)?;
        scenery.is_off = settings.look.no_scenery;
        view.root.Children()?.InsertAtTop(&scenery.visual)?;
        let target = view.compositor().cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(seen, false)?;
        let everything = view.compositor().CreateContainerVisual()?;
        everything.Children()?.InsertAtTop(&view.root)?;
        target.SetRoot(&everything)?;
        let mut motion = Motion::new(scale as f64);
        motion.slide(true);
        motion.finish();
        let tell = Window(input.0 as isize);
        let watch = Watch::start(settings.pinned.clone(), tell, FACTS_READY);
        let now = Instant::now();
        let tip = Popup::new(view.graphics(), input, None)?;
        let tray_list = Popup::new(view.graphics(), input, Some(Some(on_message)))?;
        let tray = Tray::start(tell, TRAY_CHANGED, test_area.map(|_| "Dockcraft test tray"));
        let panel_window = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            panel_class,
            w!("Dockcraft Start"),
            WS_POPUP,
            0,
            0,
            0,
            0,
            input,
            None,
            module,
            None,
        )?;
        let pretend = test_area.map(|_| Pretend { files: settings_file.with_file_name("files") });
        let mut panel =
            Panel::new(view.graphics(), panel_window, (input, PANEL_SCENE_TIMER), (input, PANEL_NEWS), pretend)?;
        panel.scenery.is_off = settings.look.no_scenery;
        panel.prepare(&settings.start_pinned);
        everything.Children()?.InsertAtBottom(&panel.root)?; // It rises from behind the dock.
        let switcher = Switcher::new(
            view.graphics(),
            input,
            Some(on_message),
            (input, REVEAL_TIMER, ALT_TIMER),
            test_area.is_some(),
        )?;
        let customize = Customize::new(view.graphics(), input, Some(on_message))?;
        let keys_allowed = Arc::new(Allowed::default());
        if test_area.is_none() {
            keys::listen(
                tell,
                Messages { start: START_KEY, step: SWITCH_STEP, finish: SWITCH_FINISH },
                keys_allowed.clone(),
            );
        }
        Ok(Dock {
            installed: installed_places(&settings_file, test_area.is_some()),
            taskbar: Taskbar::new(&settings_file, test_area.is_some()),
            looks: 0,
            had_focus: false,
            looking: is_new.then(|| newcomer::look(tell, NEWCOMER_READY, test_area.is_some())),
            found_apps: vec![],
            panel,
            switcher,
            customize,
            keys_allowed,
            screen_scale: scale,
            hovered: None,
            tip,
            tray,
            tray_list,
            tray_icons: vec![],
            test: test_area.map(|_| Test::new(settings_file.with_extension("log"))),
            settings,
            settings_file,
            view,
            scenery,
            seen,
            input,
            area,
            scale,
            watch,
            motion,
            screen: test_area.unwrap_or_else(main_screen),
            corner: (0, 0),
            latest: Facts::default(),
            facts: Facts::default(),
            status: StatusArea::default(),
            flyouts: test_area.is_none().then(Flyouts::start),
            frames: Frames::new(tell),
            last_frame: now,
            hiding: Hiding::default(),
            input_watch: InputWatch::default(),
            full_screen: false,
            menu_open: false,
            is_away: true, // Until it has something to show.
            place_after_motion: false,
            scenery_away: false,
            pressed: None,
            is_dragging: false,
            reachable: vec![],
            _target: target,
        })
    }

    fn has_content(&self) -> bool {
        self.view.size().0 > 0
    }

    /// Where the dock is on the screen when it is showing.
    fn place(&self) -> RECT {
        let (width, height) = self.view.size();
        let (left, top) = (self.area.0 + self.corner.0, self.area.1 + self.corner.1);
        RECT { left, top, right: left + width, bottom: top + height }
    }

    fn scenery_place(&self) -> RECT {
        let place = self.scenery.place();
        rect((self.area.0 + place.left, self.area.1 + place.top, self.area.0 + place.right, self.area.1 + place.bottom))
    }

    fn mouse(&self) -> (i32, i32) {
        self.test.as_ref().map_or_else(input::mouse, |test| test.mouse)
    }

    fn save(&self) {
        let _ = self.settings.save(&self.settings_file); // A full disk is no reason to stop. The choice still counts for now.
    }

    // What it shows.

    fn update_facts(&mut self) -> Result<()> {
        self.latest = self.watch.latest().unwrap_or_else(|| std::mem::take(&mut self.latest));
        (self.latest.time, self.latest.date) = clock(false);
        let bar_moved = self.update_bar()?;
        if self.motion.is_moving() && self.has_content() {
            self.place_after_motion |= bar_moved;
            return Ok(()); // It looks again when everything is still.
        }
        if bar_moved && self.has_content() {
            self.draw_dock()?;
            self.put_in_place(None)?;
        }
        let facts = self.latest.for_dock(self.settings.show_status_bar, clock(is_upright(self.settings.edge)));
        if facts == self.facts && self.has_content() {
            return Ok(());
        }
        let is_first = !self.has_content();
        self.facts = facts;
        self.show_facts()?;
        if is_first {
            self.set_away(false)?;
            self.scenery.set_moving(!self.panel_shows());
        }
        Ok(())
    }

    /// Draws the dock again, and moves it if its size has changed.
    fn show_facts(&mut self) -> Result<()> {
        let before = self.view.size();
        self.draw_dock()?;
        if let Some(Hovered::Part(part)) = self.hovered {
            self.view.hover(Some(part))?;
        }
        if self.view.size() != before {
            self.put_in_place(None)?;
        }
        Ok(())
    }

    /// Draws it in the chosen size, or smaller if it would not fit on the screen.
    fn draw_dock(&mut self) -> Result<()> {
        let upright = is_upright(self.settings.edge);
        let screen = if upright { self.area.3 - self.area.1 } else { self.area.2 - self.area.0 } as f32;
        self.scale = self.screen_scale * self.settings.look.size.times();
        for _ in 0..2 {
            self.view.set_scale(self.scale);
            self.view.show(&self.facts, self.settings.edge, &self.settings.look)?;
            let (width, height) = self.view.size();
            let (long, room) = (
                if upright { height } else { width } as f32,
                screen - self.taken_by_bar() as f32 - 2.0 * GAP_TO_EDGE * self.scale,
            );
            if long <= room {
                break;
            }
            self.scale *= room / long * 0.99;
        }
        Ok(())
    }

    /// Puts the dock at its place along its edge. If it was centered elsewhere before, it springs over from there.
    fn put_in_place(&mut self, from: Option<(i32, i32)>) -> Result<()> {
        self.place_after_motion = self.motion.is_moving() && from.is_none();
        if self.place_after_motion || !self.has_content() {
            return Ok(());
        }
        let (edge, size) = (self.settings.edge, self.view.size());
        self.corner = self.beside_bar(corner_in(self.area, edge, self.settings.look.along, size, self.scale), size);
        let (left, top) = self.corner;
        self.view.place(left, top)?;
        self.scenery.surround(
            RECT { left, top, right: left + size.0, bottom: top + size.1 },
            self.settings.scene,
            edge,
            self.scale,
        )?;
        let place = self.place();
        unsafe {
            SetWindowPos(self.input, None, place.left, place.top, size.0, size.1, SWP_NOACTIVATE | SWP_NOZORDER)?
        };

        let scenery = self.scenery_place();
        let away = match edge {
            DockEdge::Bottom => (0, self.area.3 - scenery.top),
            DockEdge::Top => (0, self.area.1 - scenery.bottom),
            DockEdge::Left => (self.area.0 - scenery.right, 0),
            DockEdge::Right => (self.area.2 - scenery.left, 0),
        };
        let jump = from.map_or((0, 0), |(x, y)| (x - middle(place).0, y - middle(place).1));
        self.motion.set_place((away.0 as f64, away.1 as f64), (jump.0 as f64, jump.1 as f64));
        self.view.move_by(self.motion.step(0.0, (0.0, 0.0)))
    }

    fn screen_changed(&mut self) -> Result<()> {
        if self.test.is_some() {
            return Ok(());
        }
        let (screen, area) = (main_screen(), free_area());
        let scale = scale_at(area);
        if (screen, area, scale) == (self.screen, self.area, self.screen_scale) {
            return Ok(());
        }
        (self.screen, self.area) = (screen, area);
        widgets::set_area(area, scale)?;
        unsafe {
            SetWindowPos(
                self.seen,
                None,
                area.0,
                area.1,
                area.2 - area.0,
                area.3 - area.1,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )?
        };
        self.screen_scale = scale;
        self.arrange_bar()?;
        self.draw_dock()?;
        self.put_in_place(None)
    }

    // Showing and hiding.

    fn look_around(&mut self) -> Result<()> {
        self.looks += 1;
        if self.looks % 10 == 0 && self.settings.hide_taskbar && self.settings.taskbar_state_before.is_some() {
            self.taskbar.keep_hidden();
        }
        // Windows tells about this too, but not while the dock itself is what brings another window up.
        if self.had_focus && (self.panel.is_open || self.tray_list.is_open || self.status.panel_is_open()) {
            let front = Window::foreground().process();
            if front != 0 && front != std::process::id() {
                self.had_focus = false;
                self.dismiss_panel(false);
                self.dismiss_status_panel(false);
                self.tray_list.hide();
            }
        }
        self.keys_allowed
            .update(self.settings.windows_key_opens_panel, self.settings.alt_tab_opens_switcher && !self.full_screen);
        if !self.has_content() {
            return Ok(());
        }
        let (mouse, screen, place) = (self.mouse(), rect(self.screen), self.place());
        let menu_open = self.menu_open
            || self.is_dragging
            || self.tray_list.is_open
            || self.panel.is_open
            || self.customize.is_open;
        let common = Situation {
            edge: self.settings.edge,
            place,
            screen,
            mouse,
            menu_open,
            acted: false,
            app_in_front: None,
            full_screen: false,
            covered: false,
        };
        let now = match &mut self.test {
            Some(test) => test.situation(common),
            None => {
                let front = Window::foreground();
                let app_in_front = if front.is_desktop() {
                    Some(false)
                } else if front.is_app() {
                    Some(true)
                } else {
                    None
                };
                Situation {
                    acted: self.input_watch.has_acted(mouse, screen),
                    app_in_front,
                    full_screen: self.full_screen,
                    covered: is_covered(place),
                    ..common
                }
            }
        };
        let change = self.hiding.update(&now);
        if self.looks % 3 == 0
            || self.hiding.in_full_screen == self.status.bar.as_ref().is_some_and(|bar| bar.card.is_shown)
        {
            self.look_at_bar()?;
        }
        if self.hiding.is_shown {
            let calm = if self.test.is_some() { now.covered } else { is_covered(self.scenery_place()) };
            self.scenery.set_calm(calm)?;
        }
        if let Some(show) = change {
            self.scenery.set_moving(false);
            if show && self.is_away {
                self.scenery.regrow()?;
            }
            if show {
                self.set_away(false)?;
            } else {
                self.hover(None)?;
                self.tray_list.hide();
            }
            self.motion.slide(show);
            self.keep_moving();
        }
        Ok(())
    }

    fn set_away(&mut self, away: bool) -> Result<()> {
        self.is_away = away;
        self.scenery.visual.SetIsVisible(!self.scenery_away && !self.panel_shows())?;
        for window in [self.seen, self.input] {
            let _ = unsafe { ShowWindow(window, if away { SW_HIDE } else { SW_SHOWNOACTIVATE }) };
        }
        Ok(())
    }

    fn keep_moving(&mut self) {
        if self.frames.start() {
            self.last_frame = Instant::now();
        }
    }

    fn step_motion(&mut self) -> Result<()> {
        self.frames.waiting.store(false, Ordering::Release);
        if !self.frames.running.load(Ordering::Acquire) {
            return Ok(());
        }
        let now = Instant::now();
        let seconds = (now - self.last_frame).as_secs_f64().min(0.05);
        self.last_frame = now;
        if !animates() {
            self.motion.finish();
        }
        let (x, y) = self.mouse();
        self.view.move_by(self.motion.step(seconds, (x as f64, y as f64)))?;
        let mut panel_moves = self.panel.motion.is_moving();
        if panel_moves {
            panel_moves = self.panel.step(seconds)?;
            if !panel_moves {
                self.settle_panel()?;
            }
        }
        let switcher_moves = self.switcher.step(seconds)?;
        if self.motion.is_moving() || panel_moves || switcher_moves {
            return Ok(());
        }
        self.frames.running.store(false, Ordering::Release);
        self.settle()
    }

    /// Everything that waited for the dock to stand still.
    fn settle(&mut self) -> Result<()> {
        if self.place_after_motion {
            self.put_in_place(None)?;
        }
        if !self.hiding.is_shown {
            self.set_away(true)?;
            self.scenery.grow_from(1.0)?; // Ready to come up over an app, where nothing should move.
        } else {
            if std::mem::take(&mut self.scenery_away) {
                self.hiding.linger_longer(); // To see it grow, which it does here even over an app.
                self.scenery.visual.SetIsVisible(!self.panel_shows())?;
            }
            self.scenery.set_moving(!self.panel_shows());
        }
        self.update_facts()
    }

    // The Start panel.

    /// It is open or still sliding away. Until then, the dock's own scenery stays out of its way.
    fn panel_shows(&self) -> bool {
        self.panel.is_open || self.panel.motion.is_moving()
    }

    fn toggle_panel(&mut self) -> Result<()> {
        if self.panel.is_open {
            self.dismiss_panel(true);
            return Ok(());
        }
        self.hover(None)?;
        self.dismiss_status_panel(false);
        self.tray_list.hide();
        self.panel.previous = self.front();
        let is_test_covered = self.test.as_ref().map(|test| test.situation & Test::COVERED != 0);
        let pins = self.settings.start_pinned.as_deref().unwrap_or_default();
        let (dock, area) = (self.place(), rect(self.area));
        self.panel.open(dock, self.settings.edge, self.settings.scene, area, self.screen_scale, pins, |place| {
            is_test_covered.unwrap_or_else(|| is_covered(place))
        })?;
        let (window, place) = (self.panel.window, self.panel.place());
        unsafe {
            SetWindowPos(
                window,
                HWND_TOPMOST,
                place.left,
                place.top,
                place.right - place.left,
                place.bottom - place.top,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            )?
        };
        if self.test.is_none() {
            input::take_focus(window);
            self.had_focus = Window::foreground().process() == std::process::id();
        }
        self.scenery.set_moving(false);
        self.scenery.visual.SetIsVisible(false)?;
        self.keep_moving();
        self.look_around() // The dock shows too.
    }

    fn dismiss_panel(&mut self, restore_focus: bool) {
        if !self.panel.is_open {
            return;
        }
        if matches!(self.hovered, Some(Hovered::Panel(_))) {
            self.hovered = None;
            self.tip.hide();
        }
        if restore_focus && self.test.is_none() {
            let _ = unsafe { SetForegroundWindow(self.panel.previous.handle()) };
        }
        self.panel.dismiss();
        let _ = unsafe { ShowWindow(self.panel.window, SW_HIDE) };
        self.keep_moving();
    }

    fn settle_panel(&mut self) -> Result<()> {
        if self.panel.is_open {
            self.panel.scenery.set_moving(true);
            return Ok(());
        }
        self.panel.put_away()?;
        self.scenery.visual.SetIsVisible(!self.scenery_away)?;
        self.scenery.regrow()?;
        self.scenery.set_moving(self.hiding.is_shown);
        Ok(())
    }

    fn read_panel_news(&mut self) -> Result<()> {
        let pins = self.settings.start_pinned.as_deref().unwrap_or_default();
        if let Some(found) = self.panel.read_news(pins)? {
            if self.settings.start_pinned.is_none() {
                self.set_start_pins(if found.is_empty() { self.settings.pinned.clone() } else { found })?;
            }
        }
        Ok(())
    }

    fn set_start_pins(&mut self, pins: Vec<String>) -> Result<()> {
        self.settings.start_pinned = Some(pins);
        self.save();
        self.panel.pins_changed(self.settings.start_pinned.as_deref().unwrap_or_default())
    }

    fn handle_panel(&mut self, message: u32, w: WPARAM, l: LPARAM) -> Option<(Result<()>, Option<Menu>)> {
        if !self.panel.is_open {
            return None;
        }
        let (x, y) = ((l.0 & 0xFFFF) as i16 as f32, (l.0 >> 16) as i16 as f32);
        let pins = self.settings.start_pinned.as_deref().unwrap_or_default();
        let is_down = |key: VIRTUAL_KEY| unsafe { GetKeyState(key.0 as i32) } < 0;
        let wish = match message {
            WM_KEYDOWN => self.panel.key(VIRTUAL_KEY(w.0 as u16), is_down(VK_SHIFT), is_down(VK_CONTROL), pins),
            WM_CHAR => self.panel.letter(w.0 as u16, pins).map(|_| None),
            WM_MOUSEMOVE => {
                self.watch_for_leaving(self.panel.window);
                self.panel.mouse_moved(x, y).and_then(|over| self.hover(over.map(Hovered::Panel))).map(|_| None)
            }
            WM_MOUSELEAVE => self.panel.mouse_left().and_then(|_| self.hover(None)).map(|_| None),
            WM_SETCURSOR => {
                let mouse = self.mouse();
                let place = self.panel.place();
                let is_text = self.panel.is_on_text((mouse.0 - place.left) as f32, (mouse.1 - place.top) as f32);
                unsafe {
                    SetCursor(LoadCursorW(None, if is_text { IDC_IBEAM } else { IDC_ARROW }).unwrap_or_default())
                };
                Ok(None)
            }
            WM_MOUSEWHEEL => self.panel.wheel((w.0 >> 16) as i16 as f32 / WHEEL_DELTA as f32).map(|_| None),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                if self.test.is_none() {
                    unsafe { SetCapture(self.panel.window) };
                }
                self.panel.press(x, y, message == WM_LBUTTONDBLCLK).map(|_| None)
            }
            WM_LBUTTONUP => {
                let wish = self.panel.release(x, y);
                if self.test.is_none() {
                    let _ = unsafe { ReleaseCapture() };
                }
                Ok(wish)
            }
            WM_RBUTTONUP => {
                let entries = self.panel.right_click(x, y, pins, &self.settings.pinned);
                let mouse = self.mouse();
                let place = RECT { left: mouse.0, top: mouse.1, right: mouse.0, bottom: mouse.1 };
                return Some((
                    Ok(()),
                    entries.map(|entries| Menu {
                        edge: DockEdge::Top,
                        owner: self.panel.window,
                        ..self.menu(place, entries)
                    }),
                ));
            }
            WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => {
                self.dismiss_panel(false);
                Ok(None)
            }
            WM_CLOSE => Ok(Some(Wish::Dismiss)),
            _ => return None,
        };
        Some(match wish {
            Err(problem) => (Err(problem), None),
            Ok(None) => (Ok(()), None),
            Ok(Some(Wish::Dismiss)) => {
                self.dismiss_panel(true);
                (Ok(()), None)
            }
            Ok(Some(Wish::Act(action))) => (self.act(action), None),
            Ok(Some(Wish::Menu(place, entries))) => {
                (Ok(()), Some(Menu { edge: DockEdge::Bottom, owner: self.panel.window, ..self.menu(place, entries) }))
            }
        })
    }

    // The window switcher.

    fn switch_step(&mut self, by: isize) -> Result<()> {
        let (front, apps) = (self.front(), &self.facts.apps);
        let is_test = self.test.is_some();
        self.switcher.go(by, front, |windows| {
            windows
                .iter()
                .filter_map(|window| {
                    let title = window.title();
                    if title.is_empty() || (is_test && !Test::is_sample(*window)) {
                        return None;
                    }
                    let known = apps.iter().find(|app| app.windows.iter().any(|open| open.window == *window));
                    let icon = known.and_then(|app| app.icon.clone()).or_else(|| window.icon().map(Arc::new));
                    Some(Sign::new(*window, title, icon))
                })
                .collect()
        });
        if self.switcher.is_moving() {
            self.keep_moving();
        }
        Ok(())
    }

    fn switch_finish(&mut self, go: bool) -> Result<()> {
        let Some(window) = self.switcher.finish()?.filter(|_| go) else { return Ok(()) };
        match &self.test {
            Some(test) => test.log(&format!("Switch({:?})", window.title())),
            None => switcher::go_to(window),
        }
        Ok(())
    }

    fn handle_switcher(&mut self, message: u32, at: (i32, i32)) -> Option<Result<()>> {
        match message {
            WM_MOUSEMOVE => self.switcher.mouse_moved(at),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                let go = self.switcher.click(at);
                return Some(self.switch_finish(go));
            }
            _ => return None,
        }
        if self.switcher.is_moving() {
            self.keep_moving();
        }
        Some(Ok(()))
    }

    // Dragging.

    fn press(&mut self, x: i32, y: i32) -> Result<()> {
        let part = self.view.part_at(x as f32, y as f32);
        self.view.hold(part)?;
        let on_button = part.is_some_and(|part| !matches!(part, Part::Music | Part::Usage));
        self.tip.hide();
        let _ = unsafe { KillTimer(self.input, TIP_TIMER) };
        self.pressed =
            Some(Press { at: self.mouse(), part, distance: if on_button { DRAG_FROM_BUTTON } else { DRAG_FROM } });
        if self.test.is_none() {
            unsafe { SetCapture(self.input) }; // Else a fast mouse would leave the dock unnoticed.
        }
        Ok(())
    }

    fn mouse_moved(&mut self, x: i32, y: i32) -> Result<()> {
        let mouse = self.mouse();
        if !self.is_dragging {
            let Some(press) = &self.pressed else {
                self.watch_for_leaving(self.input);
                let part = self.view.part_at(x as f32, y as f32);
                return self.hover(part.map(Hovered::Part));
            };
            if distance(mouse, press.at) < press.distance * self.scale as f64 {
                return Ok(());
            }
            self.is_dragging = true;
            self.reachable.clear();
            self.hover(None)?;
            self.tray_list.hide();
            self.dismiss_panel(true);
            self.scenery.set_moving(false);
            self.hold_from(mouse);
        }
        self.change_edge_near(mouse)
    }

    fn watch_for_leaving(&self, window: HWND) {
        if self.test.is_none() {
            let mut event = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: window,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut event) };
        }
    }

    fn hold_from(&mut self, mouse: (i32, i32)) {
        self.motion.hold((mouse.0 as f64, mouse.1 as f64));
        self.keep_moving();
    }

    fn change_edge_near(&mut self, mouse: (i32, i32)) -> Result<()> {
        let (screen, zone) = (self.screen, SIDE_ZONE * self.scale as f64);
        let sides = [
            (DockEdge::Bottom, screen.3 - 1 - mouse.1),
            (DockEdge::Top, mouse.1 - screen.1),
            (DockEdge::Left, mouse.0 - screen.0),
            (DockEdge::Right, screen.2 - 1 - mouse.0),
        ];
        for (edge, distance) in sides {
            if distance as f64 > zone && !self.reachable.contains(&edge) {
                self.reachable.push(edge); // Only coming near a side counts, not still being there.
            }
        }
        let near = sides.into_iter().filter(|(edge, distance)| {
            *distance as f64 <= zone && *edge != self.settings.edge && self.reachable.contains(edge)
        });
        let Some((edge, _)) = near.min_by_key(|(_, distance)| *distance) else { return Ok(()) };
        self.reachable.retain(|e| *e != self.settings.edge);
        self.move_to_edge(edge)?;
        self.hold_from(mouse);
        Ok(())
    }

    fn move_to_edge(&mut self, edge: DockEdge) -> Result<()> {
        let from = middle(self.place());
        self.settings.edge = edge;
        self.save();
        self.scenery_away = true; // It grows back when the dock has settled in its new place.
        self.scenery.visual.SetIsVisible(false)?;
        self.scenery.grow_from(0.0)?;
        self.facts = self.latest.for_dock(self.settings.show_status_bar, clock(is_upright(edge)));
        self.arrange_bar()?; // It may have to leave the top to the dock.
        self.draw_dock()?;
        self.put_in_place(Some(from))
    }

    /// Returns what was clicked, if it wasn't dragged.
    fn release(&mut self, x: i32, y: i32) -> Option<Part> {
        let press = self.pressed.take()?;
        let _ = self.view.hold(None); // If it fails, so does the next drawing, which is noticed.
        if self.test.is_none() {
            let _ = unsafe { ReleaseCapture() };
        }
        if self.is_dragging {
            self.end_drag();
            return None;
        }
        press.part.filter(|part| self.view.part_at(x as f32, y as f32) == Some(*part))
    }

    fn end_drag(&mut self) {
        self.pressed = None;
        let _ = self.view.hold(None);
        if std::mem::take(&mut self.is_dragging) {
            self.motion.let_go();
            self.keep_moving();
        }
    }

    // Clicks.

    fn click(&mut self, part: Part) -> (Result<()>, Option<Menu>) {
        let action = match part {
            Part::Start | Part::Search => Action::Start,
            Part::App(i) => {
                let Some(app) = self.facts.apps.get(i) else { return (Ok(()), None) };
                match app.windows.as_slice() {
                    [] => Action::Open(app.key.clone()),
                    [only] if only.window == self.front() && !only.window.is_minimized() => {
                        Action::Minimize(only.window)
                    }
                    [only] => Action::Show(only.window),
                    _ => {
                        let entries = window_entries(app);
                        return (Ok(()), self.menu_at(part, entries));
                    }
                }
            }
            Part::Previous => Action::Previous,
            Part::PlayPause => Action::PlayOrPause,
            Part::Next => Action::Next,
            Part::Tray => Action::Tray,
            Part::Status => Action::Flyout(Flyout::QuickSettings),
            Part::Clock => Action::Flyout(Flyout::Notifications),
            Part::Line | Part::Music | Part::Usage => return (Ok(()), None),
        };
        (self.act(action), None)
    }

    // Tooltips.

    fn hover(&mut self, over: Option<Hovered>) -> Result<()> {
        if over == self.hovered {
            return Ok(());
        }
        let was_over_list = matches!(self.hovered, Some(Hovered::TrayIcon(_)));
        self.hovered = over;
        self.tip.hide();
        unsafe {
            if over.is_some() {
                SetTimer(self.input, TIP_TIMER, TIP_DELAY, None);
            } else {
                let _ = KillTimer(self.input, TIP_TIMER);
            }
        }
        self.view.hover(if let Some(Hovered::Part(part)) = over { Some(part) } else { None })?;
        if let Some(bar) = &mut self.status.bar {
            bar.hover(if let Some(Hovered::Bar(i)) = over { Some(i) } else { None })?;
        }
        if self.tray_list.is_open && (was_over_list || matches!(over, Some(Hovered::TrayIcon(_)))) {
            self.show_tray_list()?;
        }
        Ok(())
    }

    fn tip_text(&self, over: Hovered) -> Option<String> {
        let facts = &self.facts;
        let track = || facts.track.as_ref().map(|track| track.label.clone());
        Some(match over {
            Hovered::TrayIcon(i) => self.tray_icons.get(i)?.tip.clone(),
            Hovered::Panel(i) => self.panel.tip(i)?.0,
            Hovered::Bar(i) => self.status.bar.as_ref()?.tip(i)?,
            Hovered::Part(Part::Start) => "Start".into(),
            Hovered::Part(Part::Search) => "Search".into(),
            Hovered::Part(Part::App(i)) => facts.apps.get(i)?.name.clone(),
            Hovered::Part(Part::Previous) => "Previous".into(),
            Hovered::Part(Part::Next) => "Next".into(),
            Hovered::Part(Part::Music | Part::PlayPause) => track()?,
            Hovered::Part(Part::Usage) => match (&facts.usage, facts.usage_resets_at) {
                (Some((used, _)), Some(resets_at)) => {
                    format!("{used:.0}% of the 5-hour limit used, resets at {}", watch::local_time(resets_at))
                }
                _ => "No current Claude Code usage reading".into(),
            },
            Hovered::Part(Part::Tray) => "Background apps".into(),
            Hovered::Part(Part::Status) => {
                let charging = facts.battery.as_ref().is_some_and(|battery| battery.plugged_in);
                format!(
                    "{}{}",
                    facts.network.as_ref().map_or("No internet", |network| &network.name),
                    if charging { ", charging" } else { "" }
                )
            }
            Hovered::Part(Part::Clock) => format!("{}\nNotifications and calendar", watch::long_clock()),
            Hovered::Part(Part::Line) => return None,
        })
        .filter(|text| !text.trim().is_empty())
    }

    /// Where the thing under the mouse is on the screen.
    fn hovered_place(&self, over: Hovered) -> Option<RECT> {
        let (origin, place) = match over {
            Hovered::Panel(i) => return self.panel.tip(i).map(|(_, place)| place),
            Hovered::Bar(i) => return self.status.bar.as_ref()?.place_of(i),
            Hovered::Part(part) => (self.place(), self.view.place_of(part)?),
            Hovered::TrayIcon(i) => {
                let mut list = RECT::default();
                unsafe { GetWindowRect(self.tray_list.window, &mut list) }.ok()?;
                (list, self.tray_cell(i))
            }
        };
        let (left, top) = (origin.left + place.x as i32, origin.top + place.y as i32);
        Some(RECT { left, top, right: left + place.width as i32, bottom: top + place.height as i32 })
    }

    fn show_tip(&mut self) -> Result<()> {
        let _ = unsafe { KillTimer(self.input, TIP_TIMER) };
        let Some(over) =
            self.hovered.filter(|over| !self.menu_open && (!self.is_away || matches!(over, Hovered::Bar(_))))
        else {
            return Ok(());
        };
        let (Some(text), Some(place)) = (self.tip_text(over), self.hovered_place(over)) else { return Ok(()) };
        let scale = self.scale;
        let lines = text
            .lines()
            .map(|line| self.view.graphics().text(line, Font::Text, 12.0 * scale, 420.0 * scale))
            .collect::<Result<Vec<Text>>>()?;
        let (pad_x, pad_y) = (10.0 * scale, 6.0 * scale);
        let width = (lines.iter().map(|line| line.width).fold(0.0, f32::max) + 2.0 * pad_x).ceil();
        let height = (lines.iter().map(|line| line.height).sum::<f32>() + 2.0 * pad_y).ceil();
        let (clear, edge) = match (over, &self.status.bar) {
            (Hovered::Part(_), _) => (self.place(), self.settings.edge), // It stays off the whole dock.
            (Hovered::Bar(_), Some(bar)) => (
                bar.card.place,
                if place.top < (self.area.1 + self.area.3) / 2 { DockEdge::Top } else { DockEdge::Bottom },
            ),
            _ => (place, self.settings.edge),
        };
        let place = self.beside(edge, place, clear, (width as i32, height as i32), 8.0);
        self.tip.show(place, |pen, whole| {
            pen.fill(whole, 6.0 * scale, BACK)?;
            pen.outline(whole, 6.0 * scale, scale.round().max(1.0), 0x40FFFFFF)?;
            let mut y = pad_y;
            for line in &lines {
                pen.text(line, pad_x, y.round(), LIGHT)?;
                y += line.height;
            }
            Ok(())
        })
    }

    /// A place of this size where there is room next to something at this edge, centered on this part of it.
    fn beside(&self, edge: DockEdge, part: RECT, clear: RECT, (width, height): (i32, i32), gap: f32) -> RECT {
        let gap = (gap * self.scale).round() as i32;
        let (x, y) = middle(part);
        let (left, top) = match edge {
            DockEdge::Bottom => (x - width / 2, clear.top - gap - height),
            DockEdge::Top => (x - width / 2, clear.bottom + gap),
            DockEdge::Left => (clear.right + gap, y - height / 2),
            DockEdge::Right => (clear.left - gap - width, y - height / 2),
        };
        keep_on(rect(self.screen), RECT { left, top, right: left + width, bottom: top + height })
    }

    // The tray icons.

    fn toggle_tray_list(&mut self) -> Result<()> {
        if self.tray_list.is_open {
            self.tray_list.hide();
            return Ok(());
        }
        if self.test.is_none() {
            self.dismiss_panel(false);
            self.dismiss_status_panel(false);
            let _ = unsafe { SetForegroundWindow(self.input) }; // Without focus, the list would not notice a click elsewhere.
            self.had_focus = Window::foreground().process() == std::process::id();
        }
        self.tip.hide();
        self.show_tray_list()
    }

    /// A tray icon's cell, in pixels inside the list.
    fn tray_cell(&self, i: usize) -> Place {
        let at = |i: usize| ((TRAY_PADDING + i as f32 * TRAY_CELL) * self.scale).round();
        let (column, row) = (i % TRAY_COLUMNS, i / TRAY_COLUMNS);
        Place { x: at(column), y: at(row), width: at(column + 1) - at(column), height: at(row + 1) - at(row) }
    }

    fn show_tray_list(&mut self) -> Result<()> {
        self.tray_icons = self.tray.visible();
        let icons = &self.tray_icons;
        if icons.is_empty() {
            self.tray_list.hide();
            return Ok(());
        }
        let scale = self.scale;
        let (columns, rows) = (icons.len().min(TRAY_COLUMNS), icons.len().div_ceil(TRAY_COLUMNS));
        let size = |cells: usize| ((cells as f32 * TRAY_CELL + 2.0 * TRAY_PADDING) * scale).round() as i32;
        let (Some(button), dock) = (self.on_screen(Part::Tray), self.place()) else { return Ok(()) };
        let place = self.beside(self.settings.edge, button, dock, (size(columns), size(rows)), 8.0);
        let cells: Vec<Place> = (0..icons.len()).map(|i| self.tray_cell(i)).collect();
        let hovered = self.hovered;
        self.tray_list.show(place, |pen, whole| {
            pen.fill(whole, 12.0 * scale, BACK)?;
            pen.outline(whole, 12.0 * scale, scale.round().max(1.0), 0x5CFFFFFF)?;
            for (i, (icon, cell)) in icons.iter().zip(cells).enumerate() {
                if hovered == Some(Hovered::TrayIcon(i)) {
                    pen.fill(cell, 8.0 * scale, HOVERED)?;
                }
                let side = (TRAY_ICON * scale).round();
                let at = Place {
                    x: cell.x + ((cell.width - side) / 2.0).round(),
                    y: cell.y + ((cell.height - side) / 2.0).round(),
                    width: side,
                    height: side,
                };
                if let Some(image) = &icon.image {
                    pen.icon(image, at)?;
                }
            }
            Ok(())
        })
    }

    fn handle_tray_list(&mut self, message: u32, x: i32, y: i32) -> Option<Result<()>> {
        let over = (0..self.tray_icons.len()).find(|i| self.tray_cell(*i).contains(x as f32, y as f32));
        Some(match message {
            WM_MOUSEMOVE => {
                self.watch_for_leaving(self.tray_list.window);
                self.hover(over.map(Hovered::TrayIcon))
            }
            WM_MOUSELEAVE => self.hover(None),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONUP => {
                if let Some((i, place)) = over.and_then(|i| Some((i, self.hovered_place(Hovered::TrayIcon(i))?))) {
                    self.tip.hide();
                    self.tray_icons[i].click(
                        message == WM_RBUTTONUP,
                        message == WM_LBUTTONDBLCLK,
                        (middle(place).0, place.top),
                    );
                }
                Ok(())
            }
            _ => return None,
        })
    }

    fn front(&self) -> Window {
        self.test.as_ref().map_or_else(Window::foreground, |test| test.front)
    }

    fn right_click(&mut self, x: i32, y: i32) -> Option<Menu> {
        let part = self.view.part_at(x as f32, y as f32);
        if let Some((i, part)) = part.and_then(|part| if let Part::App(i) = part { Some((i, part)) } else { None }) {
            let app = self.facts.apps.get(i)?;
            let entries = self.app_entries(app);
            return self.menu_at(part, entries);
        }
        if part == Some(Part::Start) {
            let mut entries = system_menu::entries();
            entries.extend([
                Entry::Line,
                Entry::More("USB devices".into(), status_area::device_entries()),
                Entry::More("Dockcraft".into(), self.dock_entries()),
            ]);
            return self.menu_at(Part::Start, entries);
        }
        let mouse = self.mouse();
        let place = RECT { left: mouse.0, top: mouse.1, right: mouse.0, bottom: mouse.1 };
        Some(self.menu(place, self.dock_entries()))
    }

    fn app_entries(&self, app: &DockItem) -> Vec<Entry<Action>> {
        let mut entries = window_entries(app);
        let is_open = !app.windows.is_empty();
        if is_open {
            entries.push(Entry::Line);
        }
        let files = recent::files_of(&app.key);
        if !files.is_empty() {
            entries.push(Entry::More(
                "Recent files".into(),
                files
                    .into_iter()
                    .map(|(name, path)| Entry::new(name, Action::OpenWith(app.key.clone(), path)))
                    .collect(),
            ));
        }
        entries.push(Entry::new(if is_open { "Open another" } else { "Open" }, Action::Open(app.key.clone())));
        let pinned = self.settings.pinned.iter().any(|key| key.to_lowercase() == app.key.to_lowercase());
        entries.push(Entry::new(
            if pinned { "Unpin from dock" } else { "Pin to dock" },
            Action::Pin(app.key.clone(), !pinned),
        ));
        if is_open {
            let windows: Vec<Window> = app.windows.iter().map(|open| open.window).collect();
            entries.push(Entry::new(
                if windows.len() > 1 { "Close all windows" } else { "Close window" },
                Action::Close(windows),
            ));
        }
        entries
    }

    fn dock_entries(&self) -> Vec<Entry<Action>> {
        let scene = |name, kind| Entry::checked(name, self.settings.scene == kind, Action::Scene(kind));
        vec![
            scene("Snow", SceneKind::Snow),
            scene("Grass", SceneKind::Grass),
            scene("Cherry blossom", SceneKind::CherryBlossom),
            Entry::Line,
            Entry::checked(
                "Windows key opens this Start",
                self.settings.windows_key_opens_panel,
                Action::WindowsKeyOpensPanel,
            ),
            Entry::checked(
                "Alt+Tab opens the dock's switcher",
                self.settings.alt_tab_opens_switcher,
                Action::AltTabOpensSwitcher,
            ),
            Entry::new(
                if self.settings.hide_taskbar { "Show Windows taskbar" } else { "Hide Windows taskbar" },
                Action::HideTaskbar(!self.settings.hide_taskbar),
            ),
            Entry::More("Status bar".into(), self.bar_entries()),
            Entry::More(
                "Widgets".into(),
                widgets::choices()
                    .into_iter()
                    .map(|(kind, shown)| Entry::checked(kind.name(), shown, Action::Widget(kind)))
                    .collect(),
            ),
            Entry::new("Customize…", Action::Customize),
            Entry::new("Close dock", Action::Quit),
        ]
    }

    fn menu_at(&mut self, part: Part, entries: Vec<Entry<Action>>) -> Option<Menu> {
        let place = self.on_screen(part)?;
        Some(self.menu(place, entries))
    }

    fn on_screen(&self, part: Part) -> Option<RECT> {
        let (at, dock) = (self.view.place_of(part)?, self.place());
        let (left, top) = (dock.left + at.x as i32, dock.top + at.y as i32);
        Some(RECT { left, top, right: left + at.width as i32, bottom: top + at.height as i32 })
    }

    fn flyout_home(&self, flyout: Flyout) -> Option<Home> {
        self.bar_home().or_else(|| {
            let part = self.on_screen(if flyout == Flyout::Notifications { Part::Clock } else { Part::Status })?;
            Some(Home {
                edge: self.settings.edge,
                part,
                clear: self.place(),
                area: rect(self.area),
                scale: self.screen_scale,
            })
        })
    }

    fn menu(&mut self, place: RECT, entries: Vec<Entry<Action>>) -> Menu {
        self.menu_open = true;
        self.tip.hide();
        self.tray_list.hide();
        Menu {
            place,
            edge: self.settings.edge,
            owner: self.input,
            entries,
            chosen_by_test: self.test.as_mut().map(|test| test.menu_choice.take()),
        }
    }

    fn act(&mut self, action: Action) -> Result<()> {
        // A test only writes down what would happen outside of the dock.
        if let Some(test) = &self.test {
            test.log(&format!("{action:?}"));
        }
        let is_real = self.test.is_none();
        let leaves_panel = matches!(action, Action::Run(_) | Action::RunAsAdministrator(_) | Action::ShowInFolder(_));
        match action {
            Action::Pin(key, pinned) => {
                self.settings.pinned.retain(|known| known.to_lowercase() != key.to_lowercase());
                if pinned {
                    self.settings.pinned.push(key);
                }
                self.save();
                self.watch.ask(Ask::Pinned(self.settings.pinned.clone()));
            }
            Action::Scene(kind) => {
                self.settings.scene = kind;
                self.save();
                self.arrange_bar()?;
                self.put_in_place(None).and_then(|_| self.scenery.regrow())?;
                widgets::set_look(kind, !self.settings.look.no_scenery)?;
            }
            Action::WindowsKeyOpensPanel => {
                self.settings.windows_key_opens_panel ^= true;
                self.save();
            }
            Action::AltTabOpensSwitcher => {
                self.settings.alt_tab_opens_switcher ^= true;
                self.save();
            }
            Action::Widget(kind) => widgets::toggle(kind)?,
            Action::MoveWidgets => widgets::toggle_movement()?,
            Action::HideTaskbar(true) => self.taskbar.hide(&mut self.settings),
            Action::HideTaskbar(false) => self.taskbar.show(&mut self.settings, false),
            Action::Customize => self.open_customize(false)?,
            Action::Change(change) => self.change_look(change)?,
            // If it fails, the switch stays as it was.
            Action::StartWithWindows(on) => {
                let _ = self.installed.as_ref().map(|places| places.set_starts_with_windows(on));
            }
            Action::ReadClaude(on) => {
                let _ = self.installed.as_ref().and_then(Places::claude).map(|connection| connection.set(on));
            }
            Action::Start => self.toggle_panel()?,
            Action::PinInStart(pins) => self.set_start_pins(pins)?,
            Action::Tray => self.toggle_tray_list()?,
            Action::StatusBar(change) => self.change_bar(change)?,
            Action::StatusPanel => self.toggle_status_panel()?,
            Action::Quit => unsafe { PostQuitMessage(0) },
            _ if !is_real => (),
            Action::Open(key) => {
                apps::launch(&key, false);
                self.watch.ask(Ask::LookAgainSoon)
            }
            Action::Show(window) => {
                window.bring_up();
                self.watch.ask(Ask::LookAgainSoon)
            }
            Action::Minimize(window) => {
                window.minimize();
                self.watch.ask(Ask::LookAgainSoon)
            }
            Action::Close(windows) => windows.into_iter().for_each(Window::close),
            Action::Previous => self.watch.ask(Ask::Previous),
            Action::PlayOrPause => self.watch.ask(Ask::PlayOrPause),
            Action::Next => self.watch.ask(Ask::Next),
            Action::Run(target) => {
                target.open();
                self.watch.ask(Ask::LookAgainSoon)
            }
            Action::RunAsAdministrator(key) => apps::launch(&key, true),
            Action::ShowInFolder(path) => search::show_in_folder(&path),
            Action::Power(power) => power.run(),
            Action::Flyout(flyout) => {
                if let (Some(flyouts), Some(home)) = (&self.flyouts, self.flyout_home(flyout)) {
                    flyouts.toggle(flyout, home);
                }
            }
            Action::Eject(number) => devices::eject(number),
            Action::Language(window, number) => languages::switch(window, number),
            Action::OpenWith(app, file) => recent::open(&app, &file),
        }
        if leaves_panel {
            self.dismiss_panel(false);
        }
        if self.customize.is_open {
            self.customize.refresh(self.customize_pages(self.customize.is_setup))?;
        }
        Ok(())
    }

    // The Customize window.

    /// Starts with the apps that someone new already has, and lets them choose the rest.
    fn welcome(&mut self) -> Result<()> {
        let Some(found) = self.looking.take().and_then(|looking| looking.try_recv().ok()) else { return Ok(()) };
        self.settings.pinned = found.iter().map(|app| app.key.clone()).collect();
        self.found_apps = found;
        self.save(); // From now on, they aren't new.
        self.watch.ask(Ask::Pinned(self.settings.pinned.clone()));
        self.open_customize(true)
    }

    fn customize_pages(&self, is_setup: bool) -> Vec<customize::Page> {
        let extras = customize::Extras {
            starts_with_windows: self.installed.as_ref().map(Places::starts_with_windows),
            reads_claude: self.installed.as_ref().and_then(Places::claude).map(|connection| connection.is_on()),
        };
        if is_setup {
            customize::setup_pages(&self.settings, extras, &self.found_apps)
        } else {
            customize::pages(&self.settings, extras)
        }
    }

    fn open_customize(&mut self, is_setup: bool) -> Result<()> {
        self.customize.open(self.customize_pages(is_setup), is_setup, rect(self.area), self.screen_scale)?;
        if self.test.is_none() {
            input::take_focus(self.customize.window);
        }
        Ok(())
    }

    fn change_look(&mut self, change: Change) -> Result<()> {
        let is_known = self.settings.look.change(change);
        match change {
            Change::Edge(edge) if edge != self.settings.edge => {
                self.move_to_edge(edge)?;
                self.keep_moving();
            }
            Change::Edge(_) => return Ok(()),
            Change::Scenery(Some(kind)) => self.settings.scene = kind,
            Change::Original => {
                self.settings.scene = SceneKind::Snow;
                (self.settings.big_status_bar, self.settings.status_bar_spot) = (false, BarSpot::BottomRight);
                if self.settings.edge != DockEdge::Bottom {
                    self.move_to_edge(DockEdge::Bottom)?;
                    self.keep_moving();
                }
            }
            _ => debug_assert!(is_known),
        }
        self.save();
        if let Change::Edge(_) = change {
            return Ok(());
        }
        let look = &self.settings.look;
        let new_glass = self.view.graphics().style() != look.style();
        self.view.graphics().set_style(look.style());
        (self.scenery.is_off, self.panel.scenery.is_off) = (look.no_scenery, look.no_scenery);
        let from = middle(self.place());
        self.arrange_bar()?;
        self.draw_dock()?;
        if let Change::Along(_) = change {
            self.put_in_place(Some(from))?; // It glides over.
            self.keep_moving();
        } else {
            self.put_in_place(None)?;
        }
        if matches!(change, Change::Scenery(_) | Change::Original) {
            self.scenery.regrow()?;
        }
        widgets::set_look(self.settings.scene, !self.settings.look.no_scenery)?;
        if new_glass && self.customize.is_open {
            self.customize.refresh_glass()?;
        }
        Ok(())
    }

    fn handle_customize(&mut self, message: u32, w: WPARAM, (x, y): (i32, i32)) -> Option<Result<()>> {
        if !self.customize.is_open {
            return None;
        }
        let wish = match message {
            WM_MOUSEMOVE => {
                self.watch_for_leaving(self.customize.window);
                self.customize.hover(Some((x, y))).map(|_| None)
            }
            WM_MOUSELEAVE => self.customize.hover(None).map(|_| None),
            WM_LBUTTONDOWN => self.customize.press(x, y),
            WM_KEYDOWN => self.customize.key(VIRTUAL_KEY(w.0 as u16), unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0),
            WM_CLOSE => Ok(Some(customize::Wish::Close)),
            _ => return None,
        };
        Some(wish.and_then(|wish| match wish {
            Some(customize::Wish::Act(action)) => self.act(action),
            Some(customize::Wish::Close) => self.customize.close(),
            None => Ok(()),
        }))
    }

    // For tests.

    fn answer_test(&mut self, w: usize, l: isize) -> Option<isize> {
        match w {
            Test::SWITCH_STEP => {
                self.switch_step(l).ok()?;
                return Some(0);
            }
            Test::SWITCH_FINISH => {
                self.switch_finish(l != 0).ok()?;
                return Some(0);
            }
            Test::SWITCHER => {
                return Some(
                    self.switcher.is_shown() as isize
                        | (self.switcher.is_moving() as isize) << 1
                        | (self.switcher.chosen() as isize) << 8,
                )
            }
            _ => (),
        }
        let count = self.view.layout.places.len();
        let pair = |x: i32, y: i32| (x as isize) << 32 | (y as u32) as isize;
        let test = self.test.as_mut()?;
        Some(match w {
            Test::SET_MOUSE => {
                test.mouse = ((l >> 32) as i32, l as i32);
                0
            }
            Test::SET_SITUATION => {
                test.situation = l as u32;
                0
            }
            Test::SET_MENU_CHOICE => {
                test.menu_choice = Some(l as usize);
                0
            }
            Test::OFFSET => self.view.root.Offset().map(|offset| pair(offset.X as i32, offset.Y as i32)).ok()?,
            Test::STATE => {
                let flags = [
                    self.is_away,
                    self.hiding.is_shown,
                    self.motion.is_moving(),
                    self.scenery_away,
                    self.scenery.is_calm,
                    self.is_dragging,
                ];
                let edge = [DockEdge::Bottom, DockEdge::Top, DockEdge::Left, DockEdge::Right]
                    .iter()
                    .position(|edge| *edge == self.settings.edge)?;
                flags.iter().enumerate().map(|(i, on)| (*on as isize) << i).sum::<isize>()
                    | (edge as isize) << 8
                    | (count as isize) << 16
            }
            Test::GROWTH => (self.scenery.growth() * 1000.0) as isize,
            Test::PANEL => {
                let (results, tiles) = self.panel.counts();
                self.panel.is_open as isize
                    | (self.panel.motion.is_moving() as isize) << 1
                    | (results as isize) << 8
                    | (tiles as isize) << 16
            }
            Test::BAR => self.bar_state(),
            Test::STATUS_PANEL_PART.. => {
                let (x, y) = self.status.panel.as_ref()?.middle_of(w - Test::STATUS_PANEL_PART)?;
                pair(x, y)
            }
            Test::BAR_PART.. => {
                let bar = self.status.bar.as_ref()?;
                let (x, y) = middle(bar.place_of(w - Test::BAR_PART)?);
                pair(x - bar.card.place.left, y - bar.card.place.top)
            }
            Test::CUSTOMIZE_PART.. => {
                let (x, y) = self.customize.spot(w - Test::CUSTOMIZE_PART)?;
                pair(x, y)
            }
            Test::SIGN_PART.. => {
                let (place, _) = self.switcher.sign_place(w - Test::SIGN_PART)?;
                pair((place.x + place.width / 2.0) as i32, (place.y + place.height / 2.0) as i32)
            }
            Test::PANEL_PART.. => {
                let ((x, y), panel) = (middle(self.panel.tile_place(w - Test::PANEL_PART)?), self.panel.place());
                pair(x - panel.left, y - panel.top)
            }
            Test::PART.. => {
                let (_, place) = self.view.layout.places.get(w - Test::PART)?;
                let middle = |at: f32, long: f32| ((at + long / 2.0) * self.scale) as i32;
                pair(middle(place.x, place.width), middle(place.y, place.height))
            }
            _ => return None,
        })
    }

    /// None if it doesn't concern the dock.
    fn handle(&mut self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<(Result<()>, Option<Menu>)> {
        let (x, y) = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16) as i16 as i32);
        if window == self.tray_list.window {
            return self.handle_tray_list(message, x, y).map(|done| (done, None));
        }
        if window == self.panel.window {
            return self.handle_panel(message, w, l);
        }
        if window == self.customize.window {
            return self.handle_customize(message, w, (x, y)).map(|done| (done, None));
        }
        if window == self.switcher.window {
            return self.handle_switcher(message, (x, y)).map(|done| (done, None));
        }
        if self.status.bar.as_ref().is_some_and(|bar| bar.card.window == window) {
            return self.handle_bar(message, w, l);
        }
        if self.status.panel.as_ref().is_some_and(|panel| panel.card.window == window) {
            return self.handle_status_panel(message, w, l);
        }
        let done = match message {
            START_KEY => self.toggle_panel(),
            SWITCH_STEP => self.switch_step(w.0 as isize),
            SWITCH_FINISH => self.switch_finish(w.0 != 0),
            WM_TIMER if w.0 == REVEAL_TIMER => {
                let shown = self.switcher.reveal(rect(self.screen), self.settings.scene);
                self.keep_moving();
                shown
            }
            WM_TIMER if w.0 == ALT_TIMER => {
                if self.test.is_none() && !switcher::is_alt_down() {
                    self.switch_finish(true)
                } else {
                    Ok(())
                }
            }
            PANEL_NEWS => self.read_panel_news(),
            RADIO_NEWS => self.read_radios(),
            WM_TIMER if w.0 == STATUS_TIMER => self.step_bar(),
            NEWCOMER_READY => self.welcome(),
            WM_TIMER if w.0 == PANEL_SCENE_TIMER => self.panel.scenery.step(),
            TRAY_CHANGED => {
                if self.tray_list.is_open {
                    self.show_tray_list()
                } else {
                    Ok(())
                }
            }
            WM_TIMER if w.0 == TIP_TIMER => self.show_tip(),
            WM_ACTIVATE if w.0 as u32 & 0xFFFF == WA_INACTIVE => {
                self.tray_list.hide();
                Ok(())
            }
            FACTS_READY => self.update_facts(),
            FRAME => self.step_motion(),
            SCREEN_CHANGED => self.screen_changed(),
            WM_TIMER if w.0 == SCENE_TIMER => self.scenery.step(),
            WM_TIMER if w.0 == LOOK_TIMER => self.look_around(),
            WM_MOUSEMOVE => self.mouse_moved(x, y),
            WM_MOUSELEAVE => self.hover(None),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => self.press(x, y),
            WM_LBUTTONUP => {
                let part = self.release(x, y);
                return Some(part.map_or((Ok(()), None), |part| self.click(part)));
            }
            WM_RBUTTONUP => return Some((Ok(()), self.right_click(x, y))),
            WM_CAPTURECHANGED => {
                self.end_drag();
                Ok(())
            }
            EDGE_NEWS => {
                match w.0 as u32 {
                    ABN_FULLSCREENAPP => self.full_screen = l.0 != 0,
                    ABN_POSCHANGED => {
                        let _ = unsafe { PostMessageW(self.input, SCREEN_CHANGED, None, None) };
                    }
                    _ => (),
                }
                Ok(())
            }
            // Windows is shutting down or the person signs out, and will not wait for long.
            WM_ENDSESSION if w.0 != 0 => {
                self.taskbar.show(&mut self.settings, true);
                Ok(())
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE => {
                let _ = unsafe { PostMessageW(self.input, SCREEN_CHANGED, None, None) };
                Ok(())
            }
            _ => return None,
        };
        Some((done, None))
    }
}

fn middle(place: RECT) -> (i32, i32) {
    ((place.left + place.right) / 2, (place.top + place.bottom) / 2)
}

fn window_entries(app: &DockItem) -> Vec<Entry<Action>> {
    let short = |title: &str| {
        if title.chars().count() > 60 {
            title.chars().take(60).chain(['…']).collect()
        } else {
            title.to_string()
        }
    };
    app.windows.iter().map(|open| Entry::new(short(&open.title), Action::Show(open.window))).collect()
}

/// Lets the person choose and does it. The dock must not be borrowed.
fn open_menu(menu: Menu) -> Result<()> {
    let Menu { place, edge, owner, entries, chosen_by_test } = menu;
    let action = match chosen_by_test {
        None => menu::choose(owner, place, edge, entries),
        Some(chosen) => chosen.and_then(|i| menu::pick(entries, i)),
    };
    DOCK.with(|cell| {
        let mut cell = cell.borrow_mut();
        let Some(dock) = cell.as_mut() else { return Ok(()) };
        dock.menu_open = false;
        action.map_or(Ok(()), |action| dock.act(action))
    })
}

/// Given to a dock that takes the place of one that failed.
pub const RESTARTED: &str = "--restarted";

/// Drawing fails when the graphics driver is updated or crashes, for example. A new dock then takes over. If that one
/// fails right away too, there is no use in going on, and the Windows taskbar comes back.
pub fn start_over(problem: Error) -> ! {
    let lived = STARTED.get().map_or(Duration::ZERO, Instant::elapsed);
    if let Some(mut dock) = DOCK.with(|cell| cell.try_borrow_mut().ok()?.take()) {
        dock.taskbar.show(&mut dock.settings, true);
    }
    widgets::abandon();
    let arguments: Vec<_> = std::env::args_os().skip(1).filter(|argument| argument != RESTARTED).collect();
    let is_second = std::env::args_os().any(|argument| argument == RESTARTED);
    if !is_second || lived > Duration::from_secs(30) {
        if let Ok(program) = std::env::current_exe() {
            let _ = std::process::Command::new(program).args(arguments).arg(RESTARTED).spawn();
        }
    }
    eprintln!("the dock could not draw: {problem}");
    std::process::exit(1)
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // Some calls of the dock send messages back to it at once. Those find it busy and take their usual course.
    let done = DOCK.with(|cell| {
        let mut cell = cell.try_borrow_mut().ok()?;
        let dock = cell.as_mut()?;
        if message == Test::MESSAGE && w.0 == Test::FAIL && dock.test.is_some() {
            return Some((Err(E_FAIL.into()), None, 0));
        }
        if message == Test::MESSAGE {
            return dock.answer_test(w.0, l.0).map(|answer| (Ok(()), None, answer));
        }
        dock.handle(window, message, w, l).map(|(result, menu)| (result, menu, 0))
    });
    match done {
        Some((result, menu, answer)) => {
            if let Err(problem) = result.and_then(|_| menu.map_or(Ok(()), open_menu)) {
                start_over(problem);
            }
            LRESULT(answer)
        }
        None if message == WM_CLOSE && Window(window.0 as isize).title() == "Dockcraft" => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
