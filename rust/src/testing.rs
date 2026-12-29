//! Stands in for the mouse, the windows and the apps of the person, so tests never touch the real ones. Another program
//! sends messages to the dock to say where the mouse is and what is going on, and to ask what the dock did.
use crate::hiding::Situation;
use crate::install::Places;
use crate::screens::Screen;
use crate::settings::Settings;
use crate::tray::TrayMessage;
use crate::widget_state::{self, Kind};
use crate::windows_list::{windows_of_class, Window};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Test {
    pub mouse: (i32, i32),
    pub situation: u32,
    pub menu_choice: Option<usize>,
    pub front: Window,
    /// The first one is the main screen.
    pub screens: Vec<Screen>,
    log: PathBuf,
}

impl Test {
    pub const MESSAGE: u32 = WM_APP + 20;
    // What the message is about.
    pub const SET_MOUSE: usize = 0;
    pub const SET_SITUATION: usize = 1;
    pub const SET_MENU_CHOICE: usize = 2;
    pub const OFFSET: usize = 3;
    pub const STATE: usize = 4;
    pub const GROWTH: usize = 5;
    pub const PANEL: usize = 6;
    pub const SWITCH_STEP: usize = 7;
    pub const SWITCH_FINISH: usize = 8;
    pub const SWITCHER: usize = 9;
    /// What the status bar does.
    pub const BAR: usize = 11;
    /// How many widgets are drawn, whether they have a window or not.
    pub const DRAWN_WIDGETS: usize = 14;
    /// The middle of the first reading, from the corner of the status bar.
    pub const BAR_PART: usize = 40_000;
    /// The middle of the first control, from the corner of the status bar's panel.
    pub const STATUS_PANEL_PART: usize = 50_000;
    /// Another area, as four numbers of 16 bits. The scale in percent comes first.
    pub const SET_SCALE: usize = 12;
    /// It is the only screen then.
    pub const SET_AREA: usize = 13;
    /// Connects one more screen with this area.
    pub const ADD_SCREEN: usize = 14;
    /// Is busy for this many milliseconds while its messages come in, like when Windows opens a file for it.
    pub const BE_BUSY: usize = 15;
    /// Acts as if drawing had failed.
    pub const FAIL: usize = 10;
    /// The middle of the first sign in the switcher.
    pub const SIGN_PART: usize = 20_000;
    /// The middle of the first thing to click in the Customize window: its pages, the original look, closing, then options.
    pub const CUSTOMIZE_PART: usize = 30_000;
    /// The same in the scene maker.
    pub const MAKER_PART: usize = 60_000;
    /// The windows that the switcher shows in a test.
    const RUN: &str = "DOCKCRAFT_TEST_RUN"; // Tells the dock the ID of the tests' process.
    const SAMPLE: &str = "Dockcraft sample";
    /// The middle of the Start panel's first tile, from the panel's corner. Higher numbers are the tiles after it.
    pub const PANEL_PART: usize = 10_000;
    /// The middle of the first part. Higher numbers are the parts after it.
    pub const PART: usize = 100;
    // The bits of a situation.
    pub const APP_IN_FRONT: u32 = 1;
    pub const ACTED: u32 = 2;
    pub const FULL_SCREEN: u32 = 4;
    pub const COVERED: u32 = 8;

    pub fn new(log: PathBuf, screens: Vec<Screen>) -> Self {
        Test { mouse: (-1, -1), situation: 0, menu_choice: None, front: Window(0), screens, log }
    }

    /// Whether this is a window that the same run of the tests opened. Another run may be going on at the same time.
    pub fn is_sample(window: Window) -> bool {
        window.title().starts_with(Self::SAMPLE)
            && std::env::var(Self::RUN).is_ok_and(|run| run == window.process().to_string())
    }

    pub fn situation(&mut self, common: Situation) -> Situation {
        let on = |bit| self.situation & bit != 0;
        Situation {
            acted: on(Self::ACTED),
            app_in_front: Some(on(Self::APP_IN_FRONT)),
            full_screen: on(Self::FULL_SCREEN),
            covered: on(Self::COVERED),
            ..common
        }
    }

    pub fn log(&self, line: &str) {
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&self.log).expect("the test's log");
        writeln!(file, "{line}").expect("the test's log");
    }
}

/// Opens plain windows of this size for the switcher to show, until the test ends.
pub fn open_samples(count: usize, (left, top, width, height): (i32, i32, i32, i32)) {
    let (tell, ready) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        unsafe extern "system" fn usual(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            DefWindowProcW(window, message, w, l)
        }
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        const COLORS: [u32; 6] = [0x5B8C3A, 0xC98A2D, 0x3C62C7, 0xE8DCC8, 0x7A4BA0, 0x2F9CB5];
        for i in 0..count {
            let class = HSTRING::from(format!("Dockcraft sample {i}"));
            let class = windows::core::PCWSTR(class.as_ptr());
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(usual),
                lpszClassName: class,
                hbrBackground: CreateSolidBrush(COLORREF(COLORS[i % 6])),
                ..Default::default()
            });
            // The style of an app, so that it is listed, but it never takes the focus.
            let window = CreateWindowExW(
                WS_EX_APPWINDOW | WS_EX_NOACTIVATE,
                class,
                class,
                WS_OVERLAPPEDWINDOW,
                left,
                top,
                width,
                height,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let _ = SetWindowPos(
                window,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
        tell.send(()).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
    });
    ready.recv().unwrap();
}

pub fn window_of(process: u32, class: &str) -> HWND {
    let found = windows_of_class(class)
        .into_iter()
        .find(|window| window.process() == process && (class != "Dockcraft" || window.title() == class));
    found.map_or(HWND::default(), Window::handle)
}

/// Sends a message to all threads of a process, as a shortcut key would.
pub fn tell_threads(process: u32, message: u32) {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPTHREAD, 0).unwrap();
        let mut entry = THREADENTRY32 { dwSize: size_of::<THREADENTRY32>() as u32, ..Default::default() };
        let mut goes_on = Thread32First(all, &mut entry).is_ok();
        while goes_on {
            if entry.th32OwnerProcessID == process {
                let _ = PostThreadMessageW(entry.th32ThreadID, message, None, None);
                // Threads without messages refuse.
            }
            goes_on = Thread32Next(all, &mut entry).is_ok();
        }
        let _ = CloseHandle(all);
    }
}

/// The process that was started by this one, also when this one has ended.
pub fn child_of(process: u32) -> Option<u32> {
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).unwrap();
        let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        let mut goes_on = Process32FirstW(all, &mut entry).is_ok();
        while goes_on {
            if entry.th32ParentProcessID == process {
                found = Some(entry.th32ProcessID);
            }
            goes_on = Process32NextW(all, &mut entry).is_ok();
        }
        let _ = CloseHandle(all);
        found
    }
}

#[derive(Debug, PartialEq)]
pub struct PanelState {
    pub open: bool,
    pub moving: bool,
    pub results: usize,
    pub tiles: usize,
}

/// Starts a dock that listens to the test, and drives it.
pub struct Driver {
    pub process: Child,
    pub window: HWND,
    folder: PathBuf,
    pub area: [i32; 4],
}

#[derive(Debug)]
pub struct State {
    pub away: bool,
    pub moving: bool,
    pub scenery_away: bool,
    pub calm: bool,
    pub dragging: bool,
    pub edge: i32,
    pub parts: usize,
}

impl Driver {
    /// The bottom right part of the farthest screen to the right. With DOCKCRAFT_TESTS_UNSEEN set it is left of all screens,
    /// where nothing shows and nobody is in the way.
    pub fn usual_area() -> [i32; 4] {
        if std::env::var_os("DOCKCRAFT_TESTS_UNSEEN").is_some() {
            return [-6000, 100, -4550, 800];
        }
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let right = GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN);
            [right - 1500, 100, right - 50, 800]
        }
    }

    /// A dock without the status bar, unless the settings say otherwise.
    pub fn start(program: &str, name: &str, area: [i32; 4], edge: i32, scene: i32) -> Self {
        Self::start_with(
            program,
            name,
            area,
            edge,
            scene,
            Some(
                r#"{"ShowStatusBar":false,"Pinned":["Microsoft.Windows.Explorer","Brave","Claude_pzs8sxrjxfjjc!Claude"]}"#,
            ),
        )
    }

    /// Without settings, it starts as for someone new.
    pub fn start_with(
        program: &str,
        name: &str,
        area: [i32; 4],
        edge: i32,
        scene: i32,
        settings: Option<&str>,
    ) -> Self {
        let folder = Self::new_folder(name);
        if let Some(settings) = settings {
            std::fs::write(folder.join("settings.json"), settings).unwrap();
        }
        Self::start_in(folder, program.as_ref(), area, edge, scene)
    }

    /// An empty folder for a test, with some files for the Start panel to find.
    pub fn new_folder(name: &str) -> PathBuf {
        // Another run of the tests, maybe of another copy of the code, must not take this one's files away.
        let folder = std::env::temp_dir().join(format!("dockcraft-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("files")).unwrap();
        for file in ["Holiday plans.txt", "Notes.txt", "Recipe ideas.txt", "Shopping list.txt"] {
            std::fs::write(folder.join("files").join(file), "").unwrap(); // What the Start panel finds.
        }
        folder
    }

    /// Starts this program with whatever settings are in the folder, which is deleted at the end.
    pub fn start_in(folder: PathBuf, program: &Path, area: [i32; 4], edge: i32, scene: i32) -> Self {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) }; // Else places are not in real pixels.
        let process = Command::new(program)
            .env(Test::RUN, std::process::id().to_string())
            .args([
                "--area",
                &area.map(|side| side.to_string()).join(","),
                "--edge",
                &edge.to_string(),
                "--scene",
                &scene.to_string(),
            ])
            .arg("--settings")
            .arg(folder.join("settings.json"))
            .spawn()
            .unwrap();
        let mut dock = Driver { process, window: HWND::default(), folder, area };
        dock.until("it is there", |dock| {
            dock.window = dock.window("Dockcraft");
            !dock.window.is_invalid() && !dock.state().away
        });
        dock.until("it stands still", |dock| !dock.state().moving);
        dock
    }

    /// The dock's window of this class, if it is there.
    pub fn window(&self, class: &str) -> HWND {
        window_of(self.process.id(), class)
    }

    /// The process that was started by the dock.
    pub fn child(&self) -> Option<u32> {
        child_of(self.process.id())
    }

    pub fn settings_file(&self) -> PathBuf {
        self.folder.join("settings.json")
    }

    pub fn sees(&self, class: &str) -> bool {
        unsafe { IsWindowVisible(self.window(class)) }.as_bool()
    }

    /// Acts as an app that has a tray icon.
    pub fn send_tray_icon(&self, change: impl FnOnce(&mut TrayMessage)) {
        let mut data: TrayMessage = unsafe { std::mem::zeroed() };
        (data.signature, data.size) = (0x34753423, size_of::<TrayMessage>() as u32);
        change(&mut data);
        let copy = COPYDATASTRUCT { dwData: 1, cbData: data.size, lpData: &mut data as *mut _ as _ };
        unsafe {
            SendMessageW(self.window("Dockcraft test tray"), WM_COPYDATA, WPARAM(0), LPARAM(&copy as *const _ as isize))
        };
    }

    pub fn until(&mut self, what: &str, mut is_so: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while !is_so(self) {
            assert!(start.elapsed() < Duration::from_secs(8), "it never happened that {what}: {:?}", self.state());
            sleep(Duration::from_millis(15));
        }
    }

    pub fn ask(&self, about: usize, value: isize) -> isize {
        unsafe { SendMessageW(self.window, Test::MESSAGE, WPARAM(about), LPARAM(value)) }.0
    }

    pub fn state(&self) -> State {
        let bits = self.ask(Test::STATE, 0);
        let on = |i: i32| bits >> i & 1 == 1;
        State {
            away: on(0),
            moving: on(2),
            scenery_away: on(3),
            calm: on(4),
            dragging: on(5),
            edge: (bits >> 8 & 0xFF) as i32,
            parts: (bits >> 16) as usize,
        }
    }

    pub fn panel(&self) -> PanelState {
        let bits = self.ask(Test::PANEL, 0);
        PanelState {
            open: bits & 1 != 0,
            moving: bits & 2 != 0,
            results: (bits >> 8 & 0xFF) as usize,
            tiles: (bits >> 16) as usize,
        }
    }

    /// Whether the switcher shows and moves, and the number of the chosen window.
    pub fn switcher(&self) -> (bool, bool, usize) {
        let bits = self.ask(Test::SWITCHER, 0);
        (bits & 1 != 0, bits & 2 != 0, (bits >> 8) as usize)
    }

    /// Sends a message to the Start panel, at this place in it.
    pub fn tell_panel(&self, message: u32, w: usize, (x, y): (i32, i32)) {
        unsafe {
            SendMessageW(
                self.window("Dockcraft Start"),
                message,
                WPARAM(w),
                LPARAM((y as isize) << 16 | x as u16 as isize),
            )
        };
    }

    /// Clicks on something in the Customize window.
    pub fn customize(&self, i: usize) {
        let (x, y) = self.pair(Test::CUSTOMIZE_PART + i);
        unsafe {
            SendMessageW(
                self.window("Dockcraft Customize"),
                WM_LBUTTONDOWN,
                WPARAM(0),
                LPARAM((y as isize) << 16 | x as isize),
            )
        };
    }

    pub fn type_text(&self, text: &str) {
        text.encode_utf16().for_each(|unit| self.tell_panel(WM_CHAR, unit as usize, (0, 0)));
    }

    pub fn pair(&self, about: usize) -> (i32, i32) {
        let answer = self.ask(about, 0);
        ((answer >> 32) as i32, answer as i32)
    }

    /// Acts as if the screen had changed.
    pub fn change_screen(&mut self, area: [i32; 4], percent: isize) {
        self.ask(Test::SET_SCALE, percent);
        self.ask(Test::SET_AREA, packed(area));
        self.area = area;
        unsafe { SendMessageW(self.window, WM_DISPLAYCHANGE, WPARAM(0), LPARAM(0)) };
    }

    pub fn situation(&self, bits: u32) {
        self.ask(Test::SET_SITUATION, bits as isize);
    }

    pub fn place(&self) -> RECT {
        let mut place = RECT::default();
        unsafe { GetWindowRect(self.window, &mut place).unwrap() };
        place
    }

    /// Moves the pretended mouse to this place on the screen.
    pub fn mouse(&self, x: i32, y: i32) -> LPARAM {
        self.ask(Test::SET_MOUSE, (x as isize) << 32 | (y as u32) as isize);
        let place = self.place();
        LPARAM(((y - place.top) as i16 as u16 as isize) << 16 | (x - place.left) as i16 as u16 as isize)
    }

    pub fn send(&self, message: u32, x: i32, y: i32) {
        let at = self.mouse(x, y);
        unsafe { SendMessageW(self.window, message, WPARAM(0), at) };
    }

    pub fn part(&self, i: usize) -> (i32, i32) {
        let ((x, y), place) = (self.pair(Test::PART + i), self.place());
        (place.left + x, place.top + y)
    }

    pub fn click(&self, (x, y): (i32, i32), down: u32, up: u32) {
        self.send(WM_MOUSEMOVE, x, y);
        self.send(down, x, y);
        self.send(up, x, y);
    }

    pub fn log(&self) -> String {
        std::fs::read_to_string(self.folder.join("settings.log")).unwrap_or_default()
    }

    /// What the widgets have saved, and what they would have done outside of the dock.
    pub fn widgets(&self) -> (widget_state::State, String) {
        (
            widget_state::State::load(&self.folder.join("widgets.json")),
            std::fs::read_to_string(self.folder.join("widgets.log")).unwrap_or_default(),
        )
    }

    pub fn widget(&self, kind: Kind) -> Option<Window> {
        windows_of_class("Dockcraft widget")
            .into_iter()
            .find(|window| window.process() == self.process.id() && window.title() == kind.name())
    }

    pub fn tell_widget(&self, kind: Kind, message: u32, w: usize, l: isize) -> isize {
        let window = self.widget(kind).unwrap_or_else(|| panic!("{} does not show", kind.name()));
        unsafe { SendMessageW(window.handle(), message, WPARAM(w), LPARAM(l)) }.0
    }

    pub fn settings(&self) -> Settings {
        Settings::load(&self.folder.join("settings.json"))
    }
}

/// An area as four numbers of 16 bits.
pub fn packed(area: [i32; 4]) -> isize {
    area.iter().fold(0u64, |all, side| all << 16 | *side as i16 as u16 as u64) as isize
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        Places::forget_pretended(&self.folder);
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Starts the window that installs or removes the dock, for a test's folder, and presses these keys in it.
pub fn use_installer(program: &Path, more: &[&str], folder: &Path, area: [i32; 4], keys: &[u16]) -> Child {
    let process = Command::new(program)
        .args(more)
        .arg("--places")
        .arg(folder)
        .args(["--area", &area.map(|side| side.to_string()).join(",")])
        .spawn()
        .unwrap();
    let window = installer_of(process.id());
    for key in keys {
        // Posted like real keys: during a sent message, Windows refuses some of what installing needs.
        unsafe { PostMessageW(window, WM_KEYDOWN, WPARAM(*key as usize), LPARAM(0)) }.unwrap();
    }
    process
}

/// The window that installs or removes, as soon as it listens.
pub fn installer_of(process: u32) -> HWND {
    let start = Instant::now();
    loop {
        let window = window_of(process, "Dockcraft installer");
        if !window.is_invalid()
            && ["Install Dockcraft", "Remove Dockcraft"]
                .contains(&crate::windows_list::Window(window.0 as isize).title().as_str())
        {
            return window;
        }
        assert!(start.elapsed() < Duration::from_secs(8), "the installer does not show");
        sleep(Duration::from_millis(15));
    }
}
