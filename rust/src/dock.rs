//! The dock itself: where it is, when it shows, and what happens when it is clicked or dragged.
use self::menus::{open_menu, window_entries, Menu};
use self::showing::Focus;
pub use self::status_area::BarChange;
use self::status_area::StatusArea;
use crate::apps::{self, DockItem};
use crate::customize::{self, Customize};
use crate::design::{Design, Theme};
use crate::devices;
use crate::flyouts::{Flyout, Flyouts, Home};
use crate::graphics::{Font, Graphics, Place, Text, LIGHT};
use crate::hiding::{Hiding, Situation};
use crate::input::{self, animates, InputWatch};
use crate::install::Places;
use crate::keys::{self, Allowed, Messages};
use crate::languages;
use crate::layout::{is_upright, Part, GAP_TO_EDGE};
use crate::look::{Change, Size};
use crate::lookup::Pretend;
use crate::maker_window::MakerWindow;
use crate::menu::{self, Entry};
use crate::motion::Motion;
use crate::newcomer::{self, FoundApp};
use crate::panel::{self, Panel, Wish};
use crate::popup::{keep_on, Popup, BACK};
use crate::power::Power;
use crate::problems;
use crate::readable;
use crate::recent;
use crate::recovery;
use crate::scene::{DockEdge, SceneKind};
use crate::scenery::Scenery;
use crate::screens::{self, Screen};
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
use crate::windows_list::{is_covered, windows_of_class, Window};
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

mod answers;
mod customizing;
mod dragging;
mod making;
mod menus;
mod reading;
mod showing;
mod start_panel;
mod status_area;
mod switching;
mod tips;
mod tray_list;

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
const SMALLEST_SCREEN: i32 = 300;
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
    /// A scene that somebody made, by its file.
    OwnScene(String),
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
    /// The answer of someone new: the dock takes the place of the taskbar, also after a restart, or Windows stays as it is.
    ReplaceTaskbar(bool),
    /// Shows or hides a widget on the desktop.
    Widget(Kind),
    MoveWidgets,
    WidgetSize(Size),
    /// Opens the Customize window.
    Customize,
    /// Opens the scene maker, for a new scene or for the one in use.
    MakeScene {
        is_new: bool,
    },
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
    /// The scene that somebody made, while it is in use.
    own_scene: Option<Arc<Design>>,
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
    dragged_over: Area,       // The screen that the mouse was on last.
    reachable: Vec<DockEdge>, // The mouse has been away from these, so coming near them counts.
    hovered: Option<Hovered>,
    tip: Popup,
    tray: Tray,
    tray_list: Popup,
    tray_icons: Vec<TrayIcon>, // As the open list shows them.
    panel: Panel,
    switcher: Switcher,
    customize: Customize,
    maker: MakerWindow,
    looking: Option<Receiver<Vec<FoundApp>>>, // For what someone new could want on the dock.
    found_apps: Vec<FoundApp>,
    answered_taskbar: bool,    // The first question of the setup.
    installed: Option<Places>, // None if it was only started from some folder.
    taskbar: Taskbar,
    looks: u32,
    focus: Focus, // Of a panel or the list of tray icons.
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
thread_local! {
    static DOCK: RefCell<Option<Dock>> = const { RefCell::new(None) };
    /// The dock's own messages that came while it was busy.
    static MISSED: RefCell<Vec<Missed>> = const { RefCell::new(vec![]) };
}

type Missed = (isize, u32, usize, isize);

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
            (dock.theme(), !dock.settings.look.no_scenery),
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

/// The message that Windows sends to all windows when Explorer has started.
fn explorer_is_back() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

fn opened_again() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| unsafe { RegisterWindowMessageW(w!("Dockcraft.OpenedAgain")) })
}

/// Tells the dock of this window that the person opened Dockcraft again, which brings it up.
pub fn call(window: Window) {
    let _ = unsafe { PostMessageW(window.handle(), opened_again(), None, None) };
}

/// For the dock that runs already.
pub fn call_running() {
    let docks = windows_of_class("Dockcraft").into_iter().filter(|window| window.title() == "Dockcraft");
    docks.for_each(call);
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
                    let start = Instant::now();
                    if unsafe { DwmFlush() }.is_err() {
                        thread::sleep(Duration::from_millis(16)); // While the screen is off, for example.
                    } else if start.elapsed() < Duration::from_millis(1) {
                        thread::sleep(Duration::from_millis(1)); // Else it would spin if Windows does not make it wait.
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

impl Dock {
    unsafe fn open(options: Options) -> Result<Dock> {
        let Options { settings, settings_file, test_area, is_new } = options;
        let main = || Screen {
            name: "main".into(),
            is_main: true,
            whole: test_area.unwrap_or_else(main_screen),
            free: test_area.unwrap_or_else(free_area),
            scale: scale_at(test_area.unwrap_or_else(free_area)),
        };
        let screens = if test_area.is_some() { vec![main()] } else { screens::all() };
        let home = screens::pick(&screens, settings.screen.as_deref()).unwrap_or_else(main);
        let (area, scale) = (home.free, home.scale);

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

        let own_scene = making::in_use(&settings, &settings_file);
        let theme = own_scene.clone().map_or(settings.scene.into(), Theme::Own);
        let view = View::new(Graphics::new(settings.look.in_theme(&theme).style())?, scale)?;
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
        let maker = MakerWindow::new(view.graphics(), input, Some(on_message), test_area.is_some())?;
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
            focus: Focus::default(),
            looking: is_new.then(|| newcomer::look(tell, NEWCOMER_READY, test_area.is_some())),
            found_apps: vec![],
            answered_taskbar: false,
            panel,
            switcher,
            customize,
            maker,
            keys_allowed,
            screen_scale: scale,
            hovered: None,
            tip,
            tray,
            tray_list,
            tray_icons: vec![],
            test: test_area.map(|_| Test::new(settings_file.with_extension("log"), screens)),
            settings,
            own_scene,
            settings_file,
            view,
            scenery,
            seen,
            input,
            area,
            scale,
            watch,
            motion,
            screen: home.whole,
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
            dragged_over: home.whole,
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
            &self.theme(),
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
        let Some(home) = screens::pick(&self.screens(), self.settings.screen.as_deref()) else { return Ok(()) };
        let Screen { whole: screen, free: area, scale, .. } = home;
        // While screens are switched, there can be a moment without any.
        let is_real = area.2 - area.0 > SMALLEST_SCREEN && area.3 - area.1 > SMALLEST_SCREEN;
        if !is_real || (screen, area, scale) == (self.screen, self.area, self.screen_scale) {
            return Ok(());
        }
        // Whatever is open belongs to the old screen.
        self.end_drag();
        self.let_go_of_bar();
        self.hover(None)?;
        self.dismiss_panel(false);
        self.tray_list.hide();
        self.switcher.finish()?;
        self.use_screen(&home)?;
        self.arrange_bar()?;
        self.draw_dock()?;
        self.put_in_place(None)?;
        if self.customize.is_open {
            self.open_customize(self.customize.is_setup)?;
        }
        self.maker.show_in(rect(area), scale)?;
        Ok(())
    }

    fn screens(&self) -> Vec<Screen> {
        self.test.as_ref().map_or_else(screens::all, |test| test.screens.clone())
    }

    /// All that belongs to the dock goes to this screen. The dock itself still needs to be drawn there.
    fn use_screen(&mut self, home: &Screen) -> Result<()> {
        let (area, scale) = (home.free, home.scale);
        (self.screen, self.area) = (home.whole, area);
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
        Ok(())
    }

    /// A new Explorer knows nothing of the dock, and would not tell it about full screen apps.
    fn join_explorer(&mut self) -> Result<()> {
        self.full_screen = false;
        if let Some(test) = &self.test {
            test.log("Explorer is back");
            return Ok(());
        }
        unsafe {
            edge_message(ABM_REMOVE, self.input);
            edge_message(ABM_NEW, self.input);
        }
        if self.settings.hide_taskbar && self.settings.taskbar_state_before.is_some() {
            self.taskbar.keep_hidden();
        }
        Ok(())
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

    fn act(&mut self, action: Action) -> Result<()> {
        // A test only writes down what would happen outside of the dock.
        if let Some(test) = &self.test {
            test.log(&format!("{action:?}"));
        }
        let is_real = self.test.is_none();
        let leaves_panel = matches!(action, Action::Run(_) | Action::RunAsAdministrator(_) | Action::ShowInFolder(_));
        if leaves_panel {
            self.dismiss_panel(false); // First, so that it doesn't cover what opens.
        }
        match action {
            Action::Pin(key, pinned) => {
                self.settings.pinned.retain(|known| known.to_lowercase() != key.to_lowercase());
                if pinned {
                    self.settings.pinned.push(key);
                }
                self.save();
                self.watch.ask(Ask::Pinned(self.settings.pinned.clone()));
            }
            Action::Scene(kind) => self.use_scene(kind)?,
            Action::OwnScene(id) => self.use_own_scene(&id)?,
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
            Action::WidgetSize(size) => widgets::set_size(size)?,
            Action::HideTaskbar(true) => self.taskbar.hide(&mut self.settings),
            Action::HideTaskbar(false) => self.taskbar.show(&mut self.settings, false),
            Action::ReplaceTaskbar(replace) => {
                self.answered_taskbar = true;
                if replace != self.settings.hide_taskbar {
                    if replace {
                        self.taskbar.hide(&mut self.settings);
                    } else {
                        self.taskbar.show(&mut self.settings, false);
                    }
                }
                let _ = self.installed.as_ref().map(|places| places.set_starts_with_windows(replace));
            }
            Action::Customize => self.open_customize(false)?,
            Action::MakeScene { is_new } => self.open_maker(is_new)?,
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
        if self.customize.is_open {
            self.customize.refresh(self.customize_pages(self.customize.is_setup))?;
        }
        Ok(())
    }

    /// None if it doesn't concern the dock.
    fn handle(&mut self, window: HWND, message: u32, w: WPARAM, l: LPARAM) -> Option<(Result<()>, Option<Menu>)> {
        let (x, y) = ((l.0 & 0xFFFF) as i16 as i32, (l.0 >> 16) as i16 as i32);
        if window == self.tray_list.window {
            return self.handle_tray_list(message, w.0, (x, y)).map(|done| (done, None));
        }
        if window == self.panel.window {
            return self.handle_panel(message, w, l);
        }
        if window == self.customize.window() {
            return self.handle_customize(message, w, (x, y)).map(|done| (done, None));
        }
        if window == self.maker.window() {
            return self.handle_maker(message, w, (x, y)).map(|done| (done, None));
        }
        if window == self.switcher.window {
            return self.handle_switcher(message, w.0, (x, y)).map(|done| (done, None));
        }
        if self.status.bar.as_ref().is_some_and(|bar| bar.card.window == window) {
            return self.handle_bar(message, w, l);
        }
        if self.status.panel.as_ref().is_some_and(|panel| panel.card.window == window) {
            return self.handle_status_panel(message, w, l);
        }
        if message == explorer_is_back() {
            return Some((self.join_explorer(), None));
        }
        if message == opened_again() {
            self.hiding.call();
            return Some((self.look_around(), None));
        }
        let done = match message {
            readable::USE => return Some(self.use_part(w.0)),
            START_KEY => self.toggle_panel(),
            SWITCH_STEP => self.switch_step(w.0 as isize),
            SWITCH_FINISH => self.switch_finish(w.0 != 0),
            WM_TIMER if w.0 == REVEAL_TIMER => {
                let shown = self.switcher.reveal(rect(self.screen), &self.theme());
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
                return Some(match self.release(x, y) {
                    Ok(Some(part)) => self.click(part),
                    released => (released.map(|_| ()), None),
                });
            }
            WM_RBUTTONUP => return Some((Ok(()), self.right_click(x, y))),
            WM_CAPTURECHANGED => {
                self.end_drag();
                Ok(())
            }
            EDGE_NEWS => {
                match w.0 as u32 {
                    // One on another screen is not in the way.
                    ABN_FULLSCREENAPP => {
                        self.full_screen = l.0 != 0 && Window::foreground().screen() == rect(self.screen);
                    }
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

pub(crate) fn middle(place: RECT) -> (i32, i32) {
    ((place.left + place.right) / 2, (place.top + place.bottom) / 2)
}

/// Ends this dock and lets a new one take over.
pub fn start_over(problem: Error) -> ! {
    let lived = STARTED.get().map_or(Duration::ZERO, Instant::elapsed);
    let mut is_test = false;
    if let Some(mut dock) = DOCK.with(|cell| cell.try_borrow_mut().ok()?.take()) {
        is_test = dock.test.is_some();
        dock.taskbar.show(&mut dock.settings, true);
    }
    widgets::abandon();
    if !is_test {
        problems::note(&problems::usual_log(), &format!("the dock could not draw: {problem}"));
    }
    recovery::start_another(&std::env::args_os().skip(1).collect::<Vec<_>>(), lived);
    eprintln!("the dock could not draw: {problem}");
    std::process::exit(1)
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(answer) = readable::answer(window, message, w, l, reading::things_in) {
        return answer;
    }
    // Some calls of the dock send messages back to it at once, or let others in while Windows opens a file, for example.
    // Those find it busy and take their usual course, but its own ones come again: without FRAME nothing would ever move.
    let is_busy = DOCK.with(|cell| cell.try_borrow_mut().is_err());
    if is_busy && (FACTS_READY..=RADIO_NEWS).contains(&message) {
        let missed = (window.0 as isize, message, w.0, l.0);
        MISSED.with_borrow_mut(|all| all.push(missed));
        return LRESULT(0);
    }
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
    if !is_busy {
        for (window, message, w, l) in MISSED.take() {
            let _ = unsafe { PostMessageW(HWND(window as _), message, WPARAM(w), LPARAM(l)) };
        }
    }
    match done {
        Some((result, menu, answer)) => {
            if let Err(problem) = result.and_then(|_| menu.map_or(Ok(()), open_menu)) {
                start_over(problem);
            }
            reading::follow_focus(window, message, w);
            LRESULT(answer)
        }
        None if message == WM_CLOSE && Window(window.0 as isize).title() == "Dockcraft" => {
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        None => unsafe { DefWindowProcW(window, message, w, l) },
    }
}
