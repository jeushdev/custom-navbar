//! Runs the real dock in a corner of the screen with a pretended mouse, and checks what it does. Nothing of the person is
//! clicked, opened or changed, but the docks can be seen: cargo test --test behaviour -- --ignored
use dockcraft::settings::Settings;
use dockcraft::testing::Test;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::UI::HiDpi::{SetThreadDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows::Win32::UI::WindowsAndMessaging::*;

const APP: u32 = Test::APP_IN_FRONT | Test::COVERED;

struct Dock { process: Child, window: HWND, folder: PathBuf, area: [i32; 4] }

#[derive(Debug)]
struct State { away: bool, moving: bool, scenery_away: bool, calm: bool, dragging: bool, edge: i32, parts: usize }

impl Dock {
    fn start(name: &str, edge: i32) -> Self {
        unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        // The bottom right part of the farthest screen to the right.
        let (right, area_height) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN) + GetSystemMetrics(SM_CXVIRTUALSCREEN), 700) };
        let area = [right - 1500, 100, right - 50, 100 + area_height];
        let folder = std::env::temp_dir().join(format!("dockcraft-test-{name}"));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let process = Command::new(env!("CARGO_BIN_EXE_dockcraft"))
            .args(["--area", &area.map(|side| side.to_string()).join(","), "--edge", &edge.to_string()])
            .arg("--settings").arg(folder.join("settings.json"))
            .spawn().unwrap();
        let mut dock = Dock { process, window: HWND::default(), folder, area };
        dock.until("it is there", |dock| {
            dock.window = dock.find();
            !dock.window.is_invalid() && !dock.state().away
        });
        dock.until("it stands still", |dock| !dock.state().moving);
        dock
    }

    fn find(&self) -> HWND {
        let mut after = HWND::default();
        loop {
            let Ok(window) = (unsafe { FindWindowExW(None, after, w!("Dockcraft"), w!("Dockcraft")) }) else { return HWND::default() };
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
            if process == self.process.id() {
                return window;
            }
            after = window;
        }
    }

    fn until(&mut self, what: &str, mut is_so: impl FnMut(&mut Self) -> bool) {
        let start = Instant::now();
        while !is_so(self) {
            assert!(start.elapsed() < Duration::from_secs(8), "it never happened that {what}: {:?}", self.state());
            sleep(Duration::from_millis(15));
        }
    }

    fn ask(&self, about: usize, value: isize) -> isize {
        unsafe { SendMessageW(self.window, Test::MESSAGE, WPARAM(about), LPARAM(value)) }.0
    }

    fn state(&self) -> State {
        let bits = self.ask(Test::STATE, 0);
        let on = |i: i32| bits >> i & 1 == 1;
        State { away: on(0), moving: on(2), scenery_away: on(3), calm: on(4), dragging: on(5), edge: (bits >> 8 & 0xFF) as i32, parts: (bits >> 16) as usize }
    }

    fn pair(&self, about: usize) -> (i32, i32) {
        let answer = self.ask(about, 0);
        ((answer >> 32) as i32, answer as i32)
    }

    fn situation(&self, bits: u32) {
        self.ask(Test::SET_SITUATION, bits as isize);
    }

    fn place(&self) -> RECT {
        let mut place = RECT::default();
        unsafe { GetWindowRect(self.window, &mut place).unwrap() };
        place
    }

    /// Moves the pretended mouse to this place on the screen.
    fn mouse(&self, x: i32, y: i32) -> LPARAM {
        self.ask(Test::SET_MOUSE, (x as isize) << 32 | (y as u32) as isize);
        let place = self.place();
        LPARAM(((y - place.top) as i16 as u16 as isize) << 16 | (x - place.left) as i16 as u16 as isize)
    }

    fn send(&self, message: u32, x: i32, y: i32) {
        let at = self.mouse(x, y);
        unsafe { SendMessageW(self.window, message, WPARAM(0), at) };
    }

    fn part(&self, i: usize) -> (i32, i32) {
        let ((x, y), place) = (self.pair(Test::PART + i), self.place());
        (place.left + x, place.top + y)
    }

    fn click(&self, (x, y): (i32, i32), down: u32, up: u32) {
        self.send(WM_MOUSEMOVE, x, y);
        self.send(down, x, y);
        self.send(up, x, y);
    }

    fn log(&self) -> String {
        std::fs::read_to_string(self.folder.join("settings.log")).unwrap_or_default()
    }

    fn settings(&self) -> Settings {
        Settings::load(&self.folder.join("settings.json"))
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        let _ = self.process.kill();
        let _ = self.process.wait();
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// Each edge has a test of its own, so they run side by side.
macro_rules! at_edges {
    ($($name:ident = $edge:literal),+) => { $(#[test] #[ignore = "shows docks on the screen"] fn $name() { hides_over_an_app_and_comes_back($edge) })+ };
}
at_edges!(hides_and_comes_back_at_the_bottom = 0, hides_and_comes_back_at_the_top = 1, hides_and_comes_back_at_the_left = 2, hides_and_comes_back_at_the_right = 3);

fn hides_over_an_app_and_comes_back(edge: i32) {
    let mut dock = Dock::start(&format!("hide-{edge}"), edge);
    dock.situation(APP);
    dock.until("it hides", |dock| dock.state().away);
    let (x, y) = dock.pair(Test::OFFSET);
    let gone = [y > 40, y < -40, x < -40, x > 40][edge as usize];
    assert!(gone && (x == 0 || y == 0), "edge {edge} hides to {x}, {y}");
    assert!(!unsafe { IsWindowVisible(dock.window) }.as_bool(), "the mouse must reach what is behind it");
    assert_eq!(dock.ask(Test::GROWTH, 0), 1000, "all of the scenery is ready");

    let ([left, top, right, bottom], place) = (dock.area, dock.place());
    let (middle_x, middle_y) = ((place.left + place.right) / 2, (place.top + place.bottom) / 2);
    let at_edge = [(middle_x, bottom - 1), (middle_x, top), (left, middle_y), (right - 1, middle_y)][edge as usize];
    dock.mouse(at_edge.0, at_edge.1);
    dock.until("it comes back", |dock| { let state = dock.state(); !state.away && !state.moving });
    assert_eq!(dock.pair(Test::OFFSET), (0, 0));
    assert!(dock.state().calm, "nothing falls in front of an app");
    assert_eq!(dock.ask(Test::GROWTH, 0), 1000, "and nothing grows there");

    dock.mouse(left + 300, top + 300);
    sleep(Duration::from_millis(300));
    dock.situation(APP | Test::ACTED);
    dock.until("using the app sends it away", |dock| dock.state().away);
    dock.situation(0);
    dock.until("the desktop brings it back", |dock| { let state = dock.state(); !state.away && !state.moving });
    assert!(dock.ask(Test::GROWTH, 0) < 900, "its scenery grows again");
}

#[test]
#[ignore = "shows docks on the screen"]
fn drags_from_edge_to_edge() {
    let mut dock = Dock::start("drag", 0);
    let [left, top, right, bottom] = dock.area;
    let start = dock.part(0);
    dock.send(WM_LBUTTONDOWN, start.0, start.1);
    dock.send(WM_MOUSEMOVE, start.0 + 5, start.1 - 5);
    assert!(!dock.state().dragging, "an unsteady click is still a click");
    let targets = [(1, (right + left) / 2, top + 20), (3, right - 20, (top + bottom) / 2), (2, left + 20, (top + bottom) / 2), (0, (left + right) / 2, bottom - 20)];
    let mut at = start;
    for (edge, x, y) in targets {
        for i in 1..=20 {
            let (x, y) = (at.0 + (x - at.0) * i / 20, at.1 + (y - at.1) * i / 20);
            // Through the middle, so that no other side is near on the way.
            let through = |from: i32, middle: i32| from + (middle - from) * (10 - (i - 10).abs()) / 14;
            dock.send(WM_MOUSEMOVE, through(x, (left + right) / 2), through(y, (top + bottom) / 2));
            sleep(Duration::from_millis(12));
        }
        at = (x, y);
        let state = dock.state();
        assert!(state.dragging && state.moving && state.scenery_away, "{state:?}");
        assert_eq!(state.edge, edge);
    }
    dock.send(WM_LBUTTONUP, at.0, at.1);
    dock.until("it lands", |dock| !dock.state().moving);
    let state = dock.state();
    assert!(!state.dragging && !state.scenery_away && state.edge == 0, "{state:?}");
    assert_eq!(dock.pair(Test::OFFSET), (0, 0));
    assert_eq!(dock.settings().edge as i32, 0);
    assert_eq!(dock.log(), "", "a drag is not a click");
}

#[test]
#[ignore = "shows docks on the screen"]
fn clicks_and_menus_do_what_they_say() {
    let dock = Dock::start("click", 0);
    let parts = dock.state().parts;
    dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(1), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(parts - 3), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(parts - 2), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(parts - 1), WM_LBUTTONDOWN, WM_LBUTTONUP);
    assert_eq!(dock.log().lines().collect::<Vec<_>>(), ["Start", "Start", "Tray", "QuickSettings", "Notifications"]);

    let (from, to) = (dock.part(0), dock.part(1));
    dock.send(WM_LBUTTONDOWN, from.0, from.1);
    dock.send(WM_LBUTTONUP, to.0, to.1);
    assert_eq!(dock.log().lines().count(), 5, "let go on another button");

    for (choice, scene) in [(1, 1), (2, 2), (0, 0)] {
        dock.ask(Test::SET_MENU_CHOICE, choice);
        dock.click(dock.part(0), WM_RBUTTONDOWN, WM_RBUTTONUP);
        assert_eq!(dock.settings().scene as i32, scene);
    }
    dock.ask(Test::SET_MENU_CHOICE, 4);
    dock.click(dock.part(0), WM_RBUTTONDOWN, WM_RBUTTONUP);
    assert!(!dock.settings().windows_key_opens_panel && dock.settings().alt_tab_opens_switcher);

    let pinned = dock.settings().pinned;
    dock.click(dock.part(2), WM_RBUTTONDOWN, WM_RBUTTONUP); // Closed without a choice.
    assert_eq!(dock.settings().pinned, pinned);
}
