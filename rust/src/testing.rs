//! Stands in for the mouse, the windows and the apps of the person, so tests never touch the real ones. Another program
//! sends messages to the dock to say where the mouse is and what is going on, and to ask what the dock did.
use crate::hiding::Situation;
use crate::settings::Settings;
use crate::tray::TrayMessage;
use crate::windows_list::Window;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::Graphics::Gdi::CreateSolidBrush;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Test {
    pub mouse: (i32, i32),
    pub situation: u32,
    pub menu_choice: Option<usize>,
    pub front: Window,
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
    /// The middle of the first sign in the switcher.
    pub const SIGN_PART: usize = 20_000;
    /// The windows that the switcher shows in a test.
    pub const SAMPLE: &str = "Dockcraft sample";
    /// The middle of the Start panel's first tile, from the panel's corner. Higher numbers are the tiles after it.
    pub const PANEL_PART: usize = 10_000;
    /// The middle of the first part. Higher numbers are the parts after it.
    pub const PART: usize = 100;
    // The bits of a situation.
    pub const APP_IN_FRONT: u32 = 1;
    pub const ACTED: u32 = 2;
    pub const FULL_SCREEN: u32 = 4;
    pub const COVERED: u32 = 8;

    pub fn new(log: PathBuf) -> Self {
        Test { mouse: (-1, -1), situation: 0, menu_choice: None, front: Window(0), log }
    }

    pub fn situation(&mut self, common: Situation) -> Situation {
        let on = |bit| self.situation & bit != 0;
        Situation { acted: on(Self::ACTED), app_in_front: Some(on(Self::APP_IN_FRONT)), full_screen: on(Self::FULL_SCREEN), covered: on(Self::COVERED), ..common }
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
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(usual), lpszClassName: class, hbrBackground: CreateSolidBrush(COLORREF(COLORS[i % 6])), ..Default::default() });
            // The style of an app, so that it is listed, but it never takes the focus.
            let window = CreateWindowExW(WS_EX_APPWINDOW | WS_EX_NOACTIVATE, class, class, WS_OVERLAPPEDWINDOW, left, top, width, height, None, None, None, None).unwrap();
            let _ = SetWindowPos(window, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
        tell.send(()).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
    });
    ready.recv().unwrap();
}

#[derive(Debug, PartialEq)]
pub struct PanelState { pub open: bool, pub moving: bool, pub results: usize, pub tiles: usize }

/// Starts a dock that listens to the test, and drives it.
pub struct Driver { pub process: Child, pub window: HWND, folder: PathBuf, pub area: [i32; 4] }

#[derive(Debug)]
pub struct State { pub away: bool, pub moving: bool, pub scenery_away: bool, pub calm: bool, pub dragging: bool, pub edge: i32, pub parts: usize }

impl Driver {
    /// The bottom right part of the farthest screen to the right.
    pub fn usual_area() -> [i32; 4] {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let right = GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN);
            [right - 1500, 100, right - 50, 800]
        }
    }

    pub fn start(program: &str, name: &str, area: [i32; 4], edge: i32, scene: i32) -> Self {
        let folder = std::env::temp_dir().join(format!("dockcraft-test-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(folder.join("files")).unwrap();
        for file in ["Holiday plans.txt", "Notes.txt", "Recipe ideas.txt", "Shopping list.txt"] {
            std::fs::write(folder.join("files").join(file), "").unwrap(); // What the Start panel finds.
        }
        let process = Command::new(program)
            .args(["--area", &area.map(|side| side.to_string()).join(","), "--edge", &edge.to_string(), "--scene", &scene.to_string()])
            .arg("--settings").arg(folder.join("settings.json"))
            .spawn().unwrap();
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
        let mut after = HWND::default();
        loop {
            let Ok(window) = (unsafe { FindWindowExW(None, after, &HSTRING::from(class), None) }) else { return HWND::default() };
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
            let is_picture = class == "Dockcraft" && Window(window.0 as isize).title() != "Dockcraft";
            if process == self.process.id() && !is_picture {
                return window;
            }
            after = window;
        }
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
        unsafe { SendMessageW(self.window("Dockcraft test tray"), WM_COPYDATA, WPARAM(0), LPARAM(&copy as *const _ as isize)) };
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
        State { away: on(0), moving: on(2), scenery_away: on(3), calm: on(4), dragging: on(5), edge: (bits >> 8 & 0xFF) as i32, parts: (bits >> 16) as usize }
    }

    pub fn panel(&self) -> PanelState {
        let bits = self.ask(Test::PANEL, 0);
        PanelState { open: bits & 1 != 0, moving: bits & 2 != 0, results: (bits >> 8 & 0xFF) as usize, tiles: (bits >> 16) as usize }
    }

    /// Whether the switcher shows and moves, and the number of the chosen window.
    pub fn switcher(&self) -> (bool, bool, usize) {
        let bits = self.ask(Test::SWITCHER, 0);
        (bits & 1 != 0, bits & 2 != 0, (bits >> 8) as usize)
    }

    /// Sends a message to the Start panel, at this place in it.
    pub fn tell_panel(&self, message: u32, w: usize, (x, y): (i32, i32)) {
        unsafe { SendMessageW(self.window("Dockcraft Start"), message, WPARAM(w), LPARAM((y as isize) << 16 | x as u16 as isize)) };
    }

    pub fn type_text(&self, text: &str) {
        text.encode_utf16().for_each(|unit| self.tell_panel(WM_CHAR, unit as usize, (0, 0)));
    }

    pub fn pair(&self, about: usize) -> (i32, i32) {
        let answer = self.ask(about, 0);
        ((answer >> 32) as i32, answer as i32)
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

    pub fn settings(&self) -> Settings {
        Settings::load(&self.folder.join("settings.json"))
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}
