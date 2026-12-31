//! Runs the real dock in a corner of the screen with a pretended mouse, and checks what it does. Nothing of the person is
//! clicked, opened or changed, but the docks can be seen: cargo test --test behaviour -- --ignored
use dockcraft::input::animates;
use dockcraft::quick_settings;
use dockcraft::settings::BarSpot;
use dockcraft::testing::{child_of, open_samples, packed, tell_threads, window_of, Driver, Test};
use dockcraft::widget_state::Kind;
use std::cell::RefCell;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread::sleep;
use std::time::Duration;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows::Win32::UI::WindowsAndMessaging::*;

const APP: u32 = Test::APP_IN_FRONT | Test::COVERED;

fn start(name: &str, edge: i32) -> Driver {
    Driver::start(env!("CARGO_BIN_EXE_dockcraft"), name, Driver::usual_area(), edge, 0)
}

/// The tests that hide the taskbar take turns, because every test dock hides the same stand-ins for it.
fn alone_with_the_taskbar() -> MutexGuard<'static, ()> {
    static TASKBAR: Mutex<()> = Mutex::new(());
    TASKBAR.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Each edge has a test of its own, so they run side by side.
macro_rules! at_edges {
    ($($name:ident = $edge:literal),+) => { $(#[test] #[ignore = "shows docks on the screen"] fn $name() { hides_over_an_app_and_comes_back($edge) })+ };
}
at_edges!(
    hides_and_comes_back_at_the_bottom = 0,
    hides_and_comes_back_at_the_top = 1,
    hides_and_comes_back_at_the_left = 2,
    hides_and_comes_back_at_the_right = 3
);

fn hides_over_an_app_and_comes_back(edge: i32) {
    let mut dock = start(&format!("hide-{edge}"), edge);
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
    dock.until("it comes back", |dock| {
        let state = dock.state();
        !state.away && !state.moving
    });
    assert_eq!(dock.pair(Test::OFFSET), (0, 0));
    assert!(dock.state().calm, "nothing falls in front of an app");
    assert_eq!(dock.ask(Test::GROWTH, 0), 1000, "and nothing grows there");

    dock.mouse(left + 300, top + 300);
    sleep(Duration::from_millis(300));
    dock.situation(APP | Test::ACTED);
    dock.until("using the app sends it away", |dock| dock.state().away);
    dock.situation(0);
    dock.until("the desktop brings it back", |dock| {
        let state = dock.state();
        !state.away && !state.moving
    });
    let growth = dock.ask(Test::GROWTH, 0);
    assert!(if animates() { growth < 900 } else { growth == 1000 }, "its scenery grows again: {growth}");
}

#[test]
#[ignore = "shows docks on the screen"]
fn comes_up_when_it_is_opened_again() {
    let mut dock = start("again", 0);
    dock.situation(APP | Test::FULL_SCREEN);
    dock.until("it hides", |dock| dock.state().away);
    dockcraft::dock::call(dockcraft::windows_list::Window(dock.window.0 as isize));
    dock.until("it comes up", |dock| !dock.state().away && !dock.state().moving);
    dock.until("it goes again", |dock| dock.state().away);
}

#[test]
#[ignore = "shows docks on the screen"]
fn drags_from_edge_to_edge() {
    let mut dock = start("drag", 0);
    let [left, top, right, bottom] = dock.area;
    let start = dock.part(0);
    dock.send(WM_LBUTTONDOWN, start.0, start.1);
    dock.send(WM_MOUSEMOVE, start.0 + 5, start.1 - 5);
    assert!(!dock.state().dragging, "an unsteady click is still a click");
    let targets = [
        (1, (right + left) / 2, top + 20),
        (3, right - 20, (top + bottom) / 2),
        (2, left + 20, (top + bottom) / 2),
        (0, (left + right) / 2, bottom - 20),
    ];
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

fn drag_to(dock: &mut Driver, (x, y): (i32, i32)) {
    let from = dock.part(0);
    dock.send(WM_LBUTTONDOWN, from.0, from.1);
    for i in 1..=10 {
        dock.send(WM_MOUSEMOVE, from.0 + (x - from.0) * i / 10, from.1 + (y - from.1) * i / 10);
    }
    dock.send(WM_LBUTTONUP, x, y);
    dock.until("it lands", |dock| !dock.state().moving);
}

fn is_in(dock: &Driver, [left, top, right, bottom]: [i32; 4]) -> bool {
    let place = dock.place();
    place.left >= left && place.top >= top && place.right <= right && place.bottom <= bottom
}

#[test]
#[ignore = "shows docks on the screen"]
fn moves_to_another_screen_and_back() {
    let mut dock = start("screens", 0);
    let [left, top, right, bottom] = dock.area;
    let other = [left, bottom + 100, right, bottom + 800];
    dock.ask(Test::ADD_SCREEN, packed(other));
    // Let go in the middle, it goes to the side that is nearest.
    drag_to(&mut dock, ((left + right) / 2, other[1] + 200));
    assert!(is_in(&dock, other), "{:?}", dock.place());
    assert_eq!((dock.state().edge, dock.settings().screen.as_deref()), (1, Some("other")));
    drag_to(&mut dock, ((left + right) / 2, top + 500));
    assert!(is_in(&dock, dock.area), "{:?}", dock.place());
    assert_eq!((dock.state().edge, dock.settings().screen), (0, None));

    // While that screen is not connected, the dock is on the main one, and knows where it belongs.
    drag_to(&mut dock, ((left + right) / 2, other[3] - 200));
    assert!(is_in(&dock, other), "{:?}", dock.place());
    let main = dock.area;
    dock.change_screen(main, 100);
    dock.until("it comes home", |dock| dock.place().bottom <= bottom);
    assert_eq!(dock.settings().screen.as_deref(), Some("other"));
    assert_eq!(dock.log(), "", "a drag is not a click");
}

#[test]
#[ignore = "shows docks on the screen"]
fn clicks_and_menus_do_what_they_say() {
    let dock = start("click", 0);
    let parts = dock.state().parts;
    dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(1), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(parts - 3), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(parts - 2), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.click(dock.part(parts - 1), WM_LBUTTONDOWN, WM_LBUTTONUP);
    assert_eq!(
        dock.log().lines().collect::<Vec<_>>(),
        ["Start", "Start", "Tray", "Flyout(QuickSettings)", "Flyout(Notifications)"]
    );

    let (from, to) = (dock.part(0), dock.part(1));
    dock.send(WM_LBUTTONDOWN, from.0, from.1);
    dock.send(WM_LBUTTONUP, to.0, to.1);
    assert_eq!(dock.log().lines().count(), 5, "let go on another button");

    for (choice, scene) in [(1, 1), (2, 2), (0, 0)] {
        dock.ask(Test::SET_MENU_CHOICE, choice);
        dock.click(dock.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
        assert_eq!(dock.settings().scene as i32, scene);
    }
    dock.ask(Test::SET_MENU_CHOICE, 4);
    dock.click(dock.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
    assert!(!dock.settings().windows_key_opens_panel && dock.settings().alt_tab_opens_switcher);

    // Start has the menu of Windows' own Start button.
    dock.ask(Test::SET_MENU_CHOICE, 0);
    dock.click(dock.part(0), WM_RBUTTONDOWN, WM_RBUTTONUP);
    assert_eq!(dock.log().lines().last(), Some("Run(Page(\"appsfeatures\"))"));

    let pinned = dock.settings().pinned;
    dock.click(dock.part(2), WM_RBUTTONDOWN, WM_RBUTTONUP); // Closed without a choice.
    assert_eq!(dock.settings().pinned, pinned);
}

const CALLBACK: u32 = WM_APP + 7;
thread_local!(static HEARD: RefCell<Vec<(usize, isize)>> = const { RefCell::new(vec![]) });

extern "system" fn hear(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if message == CALLBACK {
        HEARD.with_borrow_mut(|heard| heard.push((w.0, l.0)));
    }
    unsafe { DefWindowProcW(window, message, w, l) }
}

#[test]
#[ignore = "shows docks on the screen"]
fn lists_tray_icons_and_passes_clicks_on() {
    let mut dock = start("tray", 0);
    // Found anew each time, because the dock grows when any app opens a window.
    let click_tray = |dock: &Driver| dock.click(dock.part(dock.state().parts - 3), WM_LBUTTONDOWN, WM_LBUTTONUP);
    click_tray(&dock);
    assert!(!dock.sees("Dockcraft popup"), "there is nothing to list");

    // This test is the app that the icons belong to.
    let class = WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: w!("Dockcraft test app"), ..Default::default() };
    let app = unsafe {
        RegisterClassW(&class);
        CreateWindowExW(
            Default::default(),
            class.lpszClassName,
            None,
            WS_POPUP,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            None,
            None,
            None,
        )
        .unwrap()
    };
    let image = unsafe { LoadIconW(None, IDI_APPLICATION) }.unwrap();
    for id in 1..=6 {
        dock.send_tray_icon(|icon| {
            (icon.window, icon.id, icon.flags, icon.callback, icon.icon) =
                (app.0 as u32, id, 1 | 2 | 4, CALLBACK, image.0 as u32);
            icon.tip[0] = 'T' as u16;
        });
    }
    dock.send_tray_icon(|icon| (icon.message, icon.window, icon.id, icon.version) = (4, app.0 as u32, 2, 4));
    dock.send_tray_icon(|icon| (icon.message, icon.window, icon.id) = (2, app.0 as u32, 6));
    click_tray(&dock);
    dock.until("the list opens", |dock| dock.sees("Dockcraft popup"));
    let list = dock.window("Dockcraft popup");
    let mut place = RECT::default();
    unsafe { GetWindowRect(list, &mut place).unwrap() };
    let (width, height, dock_top) = (place.right - place.left, place.bottom - place.top, dock.place().top);
    assert!(
        place.bottom < dock_top && (width as f64 / height as f64 - 198.0 / 54.0).abs() < 0.1,
        "{place:?} over {dock_top}"
    );

    let cell = (width - height) / 4;
    let press = |i: i32, message: u32| unsafe {
        SendMessageW(list, message, WPARAM(0), LPARAM(((height / 2) << 16 | (height / 2 + i * cell)) as isize));
        sleep(Duration::from_millis(50));
        let _ = PeekMessageW(&mut MSG::default(), None, 0, 0, PM_NOREMOVE); // Lets in what was sent.
        HEARD.take()
    };
    // An older app gets the icon's number and the mouse message, a newer one the place too.
    assert_eq!(press(0, WM_LBUTTONDOWN), [(1, WM_LBUTTONDOWN as isize), (1, WM_LBUTTONUP as isize)]);
    let new = press(1, WM_RBUTTONUP);
    assert_eq!(
        new.iter().map(|(_, l)| *l).collect::<Vec<_>>(),
        [WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU].map(|m| (2 << 16 | m) as isize)
    );
    assert_eq!((new[0].0 >> 16) as i32, place.top + (height - cell) / 2);

    press(1, WM_MOUSEMOVE);
    dock.until("the name of the icon shows", |dock| dock.sees("Dockcraft tooltip"));
    click_tray(&dock);
    assert!(!dock.sees("Dockcraft popup") && !dock.sees("Dockcraft tooltip"));
}

#[test]
#[ignore = "shows docks on the screen"]
fn says_what_is_under_the_mouse() {
    let mut dock = start("tips", 3);
    for i in [0, dock.state().parts - 1] {
        let (x, y) = dock.part(i);
        dock.send(WM_MOUSEMOVE, x, y);
        assert!(!dock.sees("Dockcraft tooltip"), "not at once");
        dock.until("it shows", |dock| dock.sees("Dockcraft tooltip"));
        let mut tip = RECT::default();
        unsafe { GetWindowRect(dock.window("Dockcraft tooltip"), &mut tip).unwrap() };
        assert!(tip.right < dock.place().left && tip.top < y && tip.bottom > y, "{tip:?} beside {x}, {y}");
    }
    dock.send(windows::Win32::UI::Controls::WM_MOUSELEAVE, 0, 0);
    assert!(!dock.sees("Dockcraft tooltip"));
}

#[test]
#[ignore = "shows docks on the screen"]
fn opens_the_start_panel_and_searches() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut dock = start("panel", 0);
    let start_button = dock.part(0);
    dock.click(start_button, WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.until("the panel opens", |dock| dock.panel().open && !dock.panel().moving && dock.panel().tiles > 20);
    let (panel, around) = (dock.window("Dockcraft Start"), dock.place());
    let mut place = RECT::default();
    unsafe { GetWindowRect(panel, &mut place).unwrap() };
    assert!(
        place.bottom < around.top && place.top > dock.area[1] && dock.settings().start_pinned.unwrap().len() == 8,
        "{place:?}"
    );
    let press = |dock: &Driver, key: VIRTUAL_KEY| dock.tell_panel(WM_KEYDOWN, key.0 as usize, (0, 0));

    // With the keyboard: the second app in the first row.
    press(&dock, VK_DOWN);
    press(&dock, VK_RIGHT);
    press(&dock, VK_RETURN);
    assert!(dock.log().contains("Run(App("), "{}", dock.log());
    dock.until("the panel closes", |dock| !dock.panel().open && !dock.panel().moving && !dock.sees("Dockcraft Start"));

    // Searching. Files come in a little later.
    dock.click(start_button, WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.type_text("notes");
    assert_eq!(dock.panel().results, 1, "only the web");
    dock.until("the file is found", |dock| dock.panel().results == 2);
    dock.type_text("x");
    press(&dock, VK_BACK);
    dock.until("it is found again", |dock| dock.panel().results == 2);
    press(&dock, VK_RETURN);
    let log = dock.log();
    assert!(log.lines().last().unwrap().contains("Notes.txt"), "{log}");
    dock.until("the panel closes", |dock| !dock.panel().moving);

    // With the mouse: an app's menu, and unpinning it.
    dock.click(start_button, WM_LBUTTONDOWN, WM_LBUTTONUP);
    let first = dock.pair(Test::PANEL_PART);
    let is_store_app = dock.settings().start_pinned.unwrap()[0].contains('!'); // Those can't run as administrator.
    dock.ask(Test::SET_MENU_CHOICE, if is_store_app { 2 } else { 3 });
    dock.tell_panel(WM_RBUTTONUP, 0, first);
    assert_eq!(dock.settings().start_pinned.unwrap().len(), 7, "{}", dock.log());
    dock.until("it stands still", |dock| !dock.panel().moving);
    let last = dock.pair(Test::PANEL_PART + dock.panel().tiles - 1);
    dock.tell_panel(WM_MOUSEMOVE, 0, last);
    dock.until("it says what the button is", |dock| dock.sees("Dockcraft tooltip"));
    dock.ask(Test::SET_MENU_CHOICE, 0);
    dock.tell_panel(WM_LBUTTONDOWN, 0, last);
    dock.tell_panel(WM_LBUTTONUP, 0, last);
    assert!(dock.log().contains("Power(Sleep)"));
    press(&dock, VK_ESCAPE);
    assert!(!dock.panel().open);
}

#[test]
#[ignore = "shows docks on the screen"]
fn closes_the_start_panel_even_if_windows_keeps_the_dock_busy() {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
    let mut dock = start("busy", 0);
    let press_start = |dock: &Driver| dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
    for _ in 0..3 {
        press_start(&dock);
        dock.until("the panel opens", |dock| dock.panel().open && !dock.panel().moving);
        dock.tell_panel(WM_KEYDOWN, VK_ESCAPE.0 as usize, (0, 0));
        dock.ask(Test::BE_BUSY, 100); // In the middle of sliding away.
        dock.until("the panel is gone", |dock| !dock.panel().open && !dock.panel().moving);
    }
}

/// The status bar and its panel, with places from the corner of each.
struct Bar<'a> {
    dock: &'a Driver,
    class: &'static str,
    first_part: usize,
}

impl Bar<'_> {
    fn place(&self) -> RECT {
        let mut place = RECT::default();
        unsafe { GetWindowRect(self.dock.window(self.class), &mut place).unwrap() };
        place
    }

    fn tell(&self, message: u32, w: usize, (x, y): (i32, i32)) {
        unsafe {
            SendMessageW(
                self.dock.window(self.class),
                message,
                WPARAM(w),
                LPARAM((y as isize) << 16 | x as u16 as isize),
            )
        };
    }

    fn part(&self, i: usize) -> (i32, i32) {
        self.dock.pair(self.first_part + i)
    }

    fn click(&self, at: (i32, i32)) {
        self.tell(WM_MOUSEMOVE, 0, at);
        self.tell(WM_LBUTTONDOWN, 0, at);
        self.tell(WM_LBUTTONUP, 0, at);
    }
}

fn bar(dock: &Driver) -> Bar<'_> {
    Bar { dock, class: "Dockcraft status bar", first_part: Test::BAR_PART }
}

fn bar_panel(dock: &Driver) -> Bar<'_> {
    Bar { dock, class: "Dockcraft quick settings", first_part: Test::STATUS_PANEL_PART }
}

/// Beyond the left side of all screens, where nobody sees it.
fn start_with_bar(name: &str, edge: i32) -> Driver {
    Driver::start_with(env!("CARGO_BIN_EXE_dockcraft"), name, [-6000, 100, -4550, 800], edge, 0, Some("{}"))
}

#[test]
#[ignore = "starts docks"]
fn the_status_bar_stays_and_follows_its_settings() {
    let mut dock = start_with_bar("bar", 0);
    let shown = |dock: &Driver| dock.ask(Test::BAR, 0) & 1 != 0;
    let calm = |dock: &Driver| dock.ask(Test::BAR, 0) & 2 != 0;
    let ticking = |dock: &Driver| dock.ask(Test::BAR, 0) & 8 != 0;
    let [left, top, right, bottom] = dock.area;
    let small = bar(&dock).place();
    let gap = right - small.right;
    assert!(shown(&dock) && gap > 0 && bottom - small.bottom == gap && small.left > (left + right) / 2, "{small:?}");
    let short = dock.state().parts;

    // Over an app it stays, but nothing moves. In full screen it goes.
    dock.situation(APP);
    dock.until("the dock hides", |dock| dock.state().away);
    assert!(shown(&dock) && calm(&dock) && !ticking(&dock));
    let time = dock.ask(Test::BAR, 0) >> 8;
    let at = bar(&dock).part(time as usize - 1);
    bar(&dock).tell(WM_MOUSEMOVE, 0, at);
    dock.until("it tells the date, even with the dock away", |dock| dock.sees("Dockcraft tooltip"));
    bar(&dock).tell(windows::Win32::UI::Controls::WM_MOUSELEAVE, 0, (0, 0));
    dock.situation(APP | Test::FULL_SCREEN);
    dock.until("it makes way for full screen", |dock| !shown(dock) && !dock.sees("Dockcraft status bar"));
    dock.situation(0);
    dock.until("it comes back", |dock| shown(dock) && !calm(dock) && dock.sees("Dockcraft status bar"));

    // Its menu: big, then the other two places.
    let choose = |dock: &Driver, i: isize| {
        dock.ask(Test::SET_MENU_CHOICE, i);
        bar(dock).tell(WM_RBUTTONUP, 0, (5, 5));
    };
    choose(&dock, 1);
    let big = bar(&dock).place();
    assert!(
        dock.settings().big_status_bar && big.bottom - big.top > small.bottom - small.top && big.right == small.right,
        "{big:?}"
    );
    choose(&dock, 0);
    choose(&dock, 5);
    let middle = bar(&dock).place();
    assert!(
        middle.top == top + gap && ((middle.left + middle.right) / 2 - (left + right) / 2).abs() <= 1,
        "{middle:?}"
    );
    choose(&dock, 4);
    assert_eq!((bar(&dock).place().top, bar(&dock).place().right), (top + gap, right - gap));
    dock.situation(APP);
    dock.until("it leaves room for a window's buttons", |dock| bar(dock).place().right < right - 10 * gap);
    dock.situation(0);
    dock.until("it takes its corner back", |dock| bar(dock).place().right == right - gap);

    // Switched off, the dock shows the readings itself. Its own menu brings the bar back.
    choose(&dock, 7);
    dock.until("the dock has them", |dock| dock.state().parts > short + 2 && !dock.sees("Dockcraft status bar"));
    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, 15);
    dock.send(WM_RBUTTONUP, x, y);
    dock.until("the bar has them again", |dock| dock.state().parts <= short + 2 && dock.sees("Dockcraft status bar"));

    // The Customize window has the same choices.
    dock.ask(Test::SET_MENU_CHOICE, 28);
    dock.send(WM_RBUTTONUP, x, y);
    const PAGE: usize = 5;
    const FIRST: usize = 10;
    dock.customize(PAGE);
    dock.customize(FIRST + 2);
    dock.customize(FIRST + 5);
    assert_eq!((dock.settings().big_status_bar, dock.settings().status_bar_spot), (true, BarSpot::TopMiddle));
    dock.customize(FIRST);
    assert!(!dock.settings().show_status_bar && !dock.sees("Dockcraft status bar"));
}

#[test]
#[ignore = "starts docks"]
fn the_dock_and_the_status_bar_keep_apart() {
    for edge in 0..4 {
        let dock = start_with_bar(&format!("apart-{edge}"), edge);
        for spot in [3, 4, 5] {
            dock.ask(Test::SET_MENU_CHOICE, spot);
            bar(&dock).tell(WM_RBUTTONUP, 0, (5, 5));
            let (a, b) = (dock.place(), bar(&dock).place());
            assert!(
                a.left >= b.right || a.right <= b.left || a.top >= b.bottom || a.bottom <= b.top,
                "edge {edge}, spot {spot}: {a:?} and {b:?}"
            );
        }
    }
}

#[test]
#[ignore = "starts docks"]
fn the_battery_panel_works_with_mouse_and_keyboard() {
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let mut dock = start_with_bar("quick", 0);
    let is_open = |dock: &Driver| dock.ask(Test::BAR, 0) & 4 != 0;
    let toggle = |dock: &Driver| bar(dock).click(bar(dock).part((dock.ask(Test::BAR, 0) >> 8) as usize - 2));
    let last_line = |dock: &Driver| dock.log().lines().last().unwrap_or_default().to_string();
    toggle(&dock);
    dock.until("it opens", |dock| is_open(dock) && dock.sees("Dockcraft quick settings"));
    let (panel, around) = (bar_panel(&dock).place(), bar(&dock).place());
    assert!(
        panel.bottom < around.top && panel.right == around.right && panel.top > dock.area[1],
        "{panel:?} over {around:?}"
    );

    bar_panel(&dock).click(bar_panel(&dock).part(0));
    assert_eq!(last_line(&dock), "WiFi(false)");
    bar_panel(&dock).click(bar_panel(&dock).part(0));
    assert_eq!(last_line(&dock), "WiFi(true)");

    // With the keyboard: to the first control and back again.
    let press = |dock: &Driver, key: VIRTUAL_KEY| bar_panel(dock).tell(WM_KEYDOWN, key.0 as usize, (0, 0));
    press(&dock, VK_TAB);
    press(&dock, VK_SPACE);
    assert_eq!(last_line(&dock), "WiFi(false)");
    press(&dock, VK_TAB);
    press(&dock, VK_RETURN);
    assert_eq!(last_line(&dock), "Bluetooth(true)");
    press(&dock, VK_ESCAPE);
    assert!(!is_open(&dock) && !dock.sees("Dockcraft quick settings"));

    // The last link opens a page of Settings and closes the panel.
    toggle(&dock);
    press(&dock, VK_UP);
    press(&dock, VK_RETURN);
    assert!(last_line(&dock) == "Page(notifications)" && !is_open(&dock), "{}", dock.log());

    // A slider follows the mouse outside of the panel too.
    if quick_settings::volume().is_some() {
        toggle(&dock);
        let (x, y) = bar_panel(&dock).part(2);
        bar_panel(&dock).tell(WM_LBUTTONDOWN, 0, (x, y));
        bar_panel(&dock).tell(WM_MOUSEMOVE, 0, (-300, y));
        assert_eq!(last_line(&dock), "Volume(0.0)");
        bar_panel(&dock).tell(WM_MOUSEMOVE, 0, (3000, y));
        assert_eq!(last_line(&dock), "Volume(1.0)");
        bar_panel(&dock).tell(WM_LBUTTONUP, 0, (3000, y));
        bar_panel(&dock).tell(WM_MOUSEMOVE, 0, (0, 0));
        assert_eq!(last_line(&dock), "Volume(1.0)");
        toggle(&dock);
    }

    // The Wi-Fi list of Windows, and the menu of USB devices.
    let volume = quick_settings::volume().is_some() as usize;
    let first_link = 2 + volume + quick_settings::brightness().is_some() as usize;
    toggle(&dock);
    bar_panel(&dock).click(bar_panel(&dock).part(first_link));
    assert!(last_line(&dock) == "Flyout(WiFi)" && !is_open(&dock), "{}", dock.log());
    toggle(&dock);
    dock.ask(Test::SET_MENU_CHOICE, 0);
    bar_panel(&dock).click(bar_panel(&dock).part(first_link + 2));
    assert!(["Eject(", "Run(Page"].iter().any(|start| last_line(&dock).starts_with(start)) && !is_open(&dock));

    let clock = (dock.ask(Test::BAR, 0) >> 8) as usize - 1;
    bar(&dock).click(bar(&dock).part(clock));
    assert!(last_line(&dock) == "Flyout(Notifications)" && !is_open(&dock));
}

#[test]
#[ignore = "starts docks"]
fn drags_the_status_bar_between_its_places() {
    let mut dock = start_with_bar("drag-bar", 0);
    let [left, top, right, bottom] = dock.area;
    let spot = |dock: &Driver| dock.settings().status_bar_spot;
    let tell_at = |dock: &Driver, message: u32, (x, y): (i32, i32)| {
        dock.mouse(x, y);
        let place = bar(dock).place();
        bar(dock).tell(message, 0, (x - place.left, y - place.top));
    };
    let move_to = |dock: &Driver, from: (i32, i32), to: (i32, i32)| {
        for i in 1..=20 {
            tell_at(dock, WM_MOUSEMOVE, (from.0 + (to.0 - from.0) * i / 20, from.1 + (to.1 - from.1) * i / 20));
            sleep(Duration::from_millis(12));
        }
    };
    let grip = |dock: &Driver| {
        let (place, part) = (bar(dock).place(), bar(dock).part(0)); // The time, which is last, opens something else.
        (place.left + part.0, place.top + part.1)
    };
    let home = bar(&dock).place();
    let gap = right - home.right;

    // An unsteady click is still a click, and opens the panel.
    let start = grip(&dock);
    tell_at(&dock, WM_LBUTTONDOWN, start);
    tell_at(&dock, WM_MOUSEMOVE, (start.0 + 4, start.1 - 4));
    tell_at(&dock, WM_LBUTTONUP, (start.0 + 4, start.1 - 4));
    assert!(dock.ask(Test::BAR, 0) & 4 != 0 && bar(&dock).place() == home);

    // Let go away from its places, it springs back. The drag closes the panel and is not a click.
    let nowhere = (left + 300, (top + bottom) / 2);
    tell_at(&dock, WM_LBUTTONDOWN, start);
    move_to(&dock, start, nowhere);
    assert!(bar(&dock).place().left < home.left - 200 && dock.ask(Test::BAR, 0) & 4 == 0);
    tell_at(&dock, WM_LBUTTONUP, nowhere);
    dock.until("it springs back", |dock| bar(dock).place() == home && !dock.state().moving);
    assert!(spot(&dock) == BarSpot::BottomRight && dock.ask(Test::BAR, 0) & 4 == 0);

    // Near another place, that one becomes its own, and is remembered.
    let middle = (left + right) / 2;
    for (to, wanted) in [
        ((right - 60, top + 30), BarSpot::TopRight),
        ((middle, top + 30), BarSpot::TopMiddle),
        ((right - 60, bottom - 30), BarSpot::BottomRight),
    ] {
        let from = grip(&dock);
        tell_at(&dock, WM_LBUTTONDOWN, from);
        move_to(&dock, from, to);
        assert_eq!(spot(&dock), wanted);
        tell_at(&dock, WM_LBUTTONUP, to);
        dock.until("it lands", |dock| {
            let place = bar(dock).place();
            let across = match wanted {
                BarSpot::TopMiddle => ((place.left + place.right) / 2 - middle).abs() <= 1,
                _ => place.right == right - gap,
            };
            across && if wanted == BarSpot::BottomRight { place.bottom == bottom - gap } else { place.top == top + gap }
        });
    }
    assert_eq!(dock.ask(Test::BAR, 0) & 4, 0, "a drag is not a click");
}

#[test]
#[ignore = "shows docks on the screen"]
fn switches_windows() {
    let mut dock = start("switcher", 0);
    let [left, top, ..] = dock.area;
    open_samples(4, (left + 100, top + 100, 500, 320));

    // A quick tap goes to the first window, because none of them is in front, and shows nothing.
    dock.ask(Test::SWITCH_STEP, 1);
    dock.ask(Test::SWITCH_FINISH, 1);
    assert!(
        !dock.sees("Dockcraft switcher") && dock.log().ends_with("Switch(\"Dockcraft sample 0\")\n"),
        "{}",
        dock.log()
    );

    // Held for longer, it shows. Back from the first is the last.
    dock.ask(Test::SWITCH_STEP, 1);
    dock.until("it shows", |dock| dock.switcher().0 && dock.sees("Dockcraft switcher"));
    dock.ask(Test::SWITCH_STEP, -1);
    assert_eq!(dock.switcher().2, 3);
    dock.until("it stands still", |dock| !dock.switcher().1);
    dock.ask(Test::SWITCH_FINISH, 0);
    assert!(!dock.sees("Dockcraft switcher") && dock.log().lines().count() == 1, "cancelled");

    // A click on the first sign goes there.
    dock.ask(Test::SWITCH_STEP, 2);
    dock.until("it shows and stands still", |dock| dock.switcher().0 && !dock.switcher().1);
    let window = dock.window("Dockcraft switcher");
    let mut place = RECT::default();
    unsafe { GetWindowRect(window, &mut place).unwrap() };
    let (x, y) = dock.pair(Test::SIGN_PART);
    let at = LPARAM((y as isize) << 16 | x as isize);
    unsafe {
        SendMessageW(window, WM_MOUSEMOVE, WPARAM(0), LPARAM(0));
        SendMessageW(window, WM_MOUSEMOVE, WPARAM(0), at);
    }
    assert_eq!((dock.switcher().2, place.bottom - place.top), (0, dock.area[3] - dock.area[1] - 1), "pointing chooses");
    unsafe { SendMessageW(window, WM_LBUTTONDOWN, WPARAM(0), at) };
    assert!(
        !dock.switcher().0 && dock.log().lines().count() == 2 && dock.log().ends_with("sample 0\")\n"),
        "{}",
        dock.log()
    );

    // Another screen closes it.
    dock.ask(Test::SWITCH_STEP, 1);
    dock.until("it shows again", |dock| dock.switcher().0);
    let [left, top, right, bottom] = dock.area;
    dock.change_screen([left, top, right - 200, bottom], 100);
    dock.until("it closes", |dock| !dock.switcher().0);
    assert_eq!(dock.log().lines().count(), 2, "it goes to no window");
}

/// A window that the dock takes for the taskbar. The real one is left alone.
fn open_taskbar() -> HWND {
    unsafe extern "system" fn usual(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        DefWindowProcW(window, message, w, l)
    }
    let (tell, ready) = std::sync::mpsc::channel();
    std::thread::spawn(move || unsafe {
        let class =
            WNDCLASSW { lpfnWndProc: Some(usual), lpszClassName: w!("Dockcraft test taskbar"), ..Default::default() };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.lpszClassName,
            None,
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        tell.send(window.0 as isize).unwrap();
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).into() {
            DispatchMessageW(&message);
        }
    });
    HWND(ready.recv().unwrap() as _)
}

#[test]
#[ignore = "shows docks on the screen"]
fn gives_the_taskbar_back_whatever_happens() {
    let _turn = alone_with_the_taskbar();
    let taskbar = open_taskbar();
    let is_shown = || unsafe { IsWindowVisible(taskbar) }.as_bool();
    let hide = |dock: &mut Driver| {
        let (x, y) = dock.part(1);
        dock.ask(Test::SET_MENU_CHOICE, 6);
        dock.send(WM_RBUTTONUP, x, y);
        dock.until("the taskbar is gone", |_| !is_shown());
        assert_eq!(
            (dock.settings().hide_taskbar, dock.settings().taskbar_state_before),
            (true, Some(2)),
            "{}",
            dock.log()
        );
        assert!(dock.log().ends_with("Taskbar state 1\n"), "{}", dock.log());
        dock.child().expect("there is no safeguard")
    };
    let is_given_back = |dock: &mut Driver, why: &str| {
        let start = std::time::Instant::now();
        while dock.settings().taskbar_state_before.is_some() || !is_shown() {
            assert!(start.elapsed() < Duration::from_secs(5), "not after {why}");
            sleep(Duration::from_millis(15));
        }
        assert!(dock.log().ends_with("Taskbar state 2\n"), "{}", dock.log());
    };

    // From the menu, and Explorer showing it again.
    let mut dock = start("taskbar", 0);
    hide(&mut dock);
    unsafe {
        let _ = ShowWindow(taskbar, SW_SHOWNA);
    }
    dock.until("it is hidden again", |_| !is_shown());
    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, 6);
    dock.send(WM_RBUTTONUP, x, y);
    is_given_back(&mut dock, "the menu");
    assert!(!dock.settings().hide_taskbar);
    dock.until("the safeguard ends", |dock| dock.child().is_none());

    // A crash.
    hide(&mut dock);
    dock.process.kill().unwrap();
    is_given_back(&mut dock, "a crash");
    assert!(dock.settings().hide_taskbar, "it hides again with the next dock");

    // Ctrl+Alt+B, while the dock hangs or not.
    let mut dock = start("taskbar", 0);
    let guard = hide(&mut dock);
    sleep(Duration::from_millis(500)); // The safeguard listens by then.
    tell_threads(guard, WM_HOTKEY);
    is_given_back(&mut dock, "Ctrl+Alt+B");
    assert!(dock.process.try_wait().unwrap().is_some(), "the dock still runs");

    // Closing it, and Windows shutting down.
    for (message, w) in [(WM_CLOSE, 0), (WM_ENDSESSION, 1)] {
        let mut dock = start("taskbar", 0);
        hide(&mut dock);
        unsafe {
            let _ = PostMessageW(dock.window, message, WPARAM(w), None);
        }
        is_given_back(&mut dock, "closing");
        assert!(dock.settings().hide_taskbar);
    }

    // A crash that also damages the settings. A new dock comes, and it starts as for the person's other settings.
    let mut dock = start("taskbar", 0);
    let guard = hide(&mut dock);
    sleep(Duration::from_millis(500)); // The safeguard has read them by then.
    std::fs::write(dock.settings_file(), "{ broken").unwrap();
    crash(dock.process.id());
    dock.process.wait().unwrap();
    let start = std::time::Instant::now();
    let new = loop {
        let new = child_of(guard).filter(|new| unsafe { IsWindowVisible(window_of(*new, "Dockcraft")) }.as_bool());
        if let Some(new) = new {
            break new;
        }
        assert!(start.elapsed() < Duration::from_secs(8), "no new dock");
        sleep(Duration::from_millis(15));
    };
    let is_back = is_shown() && dock.log().ends_with("Taskbar state 2\n");
    crash(new);
    assert!(is_back, "{}", dock.log());
    assert!(dock.settings_file().with_extension("unreadable.json").exists());
}

#[test]
#[ignore = "shows docks on the screen"]
fn starts_over_when_drawing_fails() {
    let mut dock = start("failing", 0);
    unsafe {
        let _ = PostMessageW(dock.window, Test::MESSAGE, WPARAM(Test::FAIL), None);
    }
    let ended = dock.process.wait().unwrap();
    assert_eq!(ended.code(), Some(1));
    let second = dock.child().expect("no dock took over");
    let start = std::time::Instant::now();
    while !unsafe { IsWindowVisible(window_of(second, "Dockcraft")) }.as_bool() {
        assert!(start.elapsed() < Duration::from_secs(8), "the second dock does not show");
        sleep(Duration::from_millis(15));
    }
    // Failing again and again, it gives up.
    let (mut failing, mut count) = (second, 1);
    loop {
        unsafe {
            let _ = PostMessageW(window_of(failing, "Dockcraft"), Test::MESSAGE, WPARAM(Test::FAIL), None);
        }
        while !window_of(failing, "Dockcraft").is_invalid() {
            assert!(start.elapsed() < Duration::from_secs(40), "dock {count} goes on");
            sleep(Duration::from_millis(15));
        }
        let wait = std::time::Instant::now();
        let next = loop {
            let next = child_of(failing).filter(|next| !window_of(*next, "Dockcraft").is_invalid());
            if next.is_some() || wait.elapsed() > Duration::from_secs(4) {
                break next;
            }
            sleep(Duration::from_millis(15));
        };
        let Some(next) = next else { break };
        (failing, count) = (next, count + 1);
    }
    assert_eq!(count, 4, "new docks");
}

/// Ends a process the way a crash does, without a report to Microsoft.
fn crash(process: u32) {
    unsafe {
        let process = OpenProcess(PROCESS_TERMINATE, false, process).unwrap();
        TerminateProcess(process, 0xC000_0005).unwrap();
        let _ = CloseHandle(process);
    }
}

#[test]
#[ignore = "shows docks on the screen"]
fn joins_a_new_explorer() {
    let dock = start("explorer", 0);
    unsafe { SendMessageW(dock.window, RegisterWindowMessageW(w!("TaskbarCreated")), None, None) };
    assert_eq!(dock.log(), "Explorer is back\n");
}

#[test]
#[ignore = "shows docks on the screen"]
fn starts_with_damaged_settings() {
    for (i, text) in
        ["", "{ broken", "[]", r#"{"Edge":9,"Pinned":5}"#, "{\"Look\":null}", "\u{0}\u{0}\u{0}"].iter().enumerate()
    {
        let folder = Driver::new_folder(&format!("damaged-{i}"));
        std::fs::write(folder.join("settings.json"), text).unwrap();
        std::fs::write(folder.join("widgets.json"), text).unwrap();
        let program = std::path::Path::new(env!("CARGO_BIN_EXE_dockcraft"));
        let mut dock = Driver::start_in(folder, program, Driver::usual_area(), 0, 0);
        dock.until("it shows", |dock| !dock.state().away);
    }
}

#[test]
#[ignore = "shows docks on the screen"]
fn customizes_the_dock() {
    use dockcraft::look::{Along, Look, Piece, Size, Tint};
    let mut dock = start("customize", 0);
    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, 28);
    dock.send(WM_RBUTTONUP, x, y);
    assert!(dock.sees("Dockcraft Customize"));
    const ORIGINAL: usize = 8; // After the pages.
    const CLOSE: usize = 9;
    const FIRST: usize = 10;
    let [left, top, right, bottom] = dock.area;
    let still =
        |dock: &mut Driver| dock.until("it stands still", |dock| !dock.state().moving && !dock.state().scenery_away);

    // Along the edge, to a corner of the screen.
    dock.customize(FIRST + 4 + 2);
    still(&mut dock);
    let place = dock.place();
    assert!(
        right - place.right < 20 && bottom - place.bottom < 20 && dock.settings().look.along == Along::End,
        "{place:?}"
    );
    // Another side.
    dock.customize(FIRST + 2);
    still(&mut dock);
    let place = dock.place();
    assert!(
        place.left - left < 20 && bottom - place.bottom < 20 && place.top > top && dock.state().edge == 2,
        "{place:?}"
    );
    dock.customize(FIRST);
    still(&mut dock);

    // Sizes.
    let normal = dock.place();
    dock.customize(FIRST + 7 + 2);
    let large = dock.place();
    assert_eq!(dock.settings().look.size, Size::Large);
    assert!(
        large.bottom - large.top > normal.bottom - normal.top && large.right - large.left <= right - left,
        "{large:?}"
    );
    dock.customize(FIRST + 7 + 3);
    let largest = dock.place();
    assert!(
        dock.settings().look.size == Size::ExtraLarge
            && largest.bottom - largest.top > large.bottom - large.top
            && largest.right - largest.left <= right - left,
        "{largest:?}"
    );
    dock.customize(FIRST + 7);
    let small = dock.place();
    assert!(small.bottom - small.top < normal.bottom - normal.top, "{small:?}");

    // A color, and no scenery.
    dock.customize(1);
    dock.customize(FIRST + 1);
    dock.customize(2);
    dock.customize(FIRST + 3);
    assert!(dock.settings().look.tint == Tint::Night && dock.settings().look.no_scenery);

    // Pieces go and come back, and the last of a group takes its line with it.
    let parts = dock.state().parts;
    dock.customize(3);
    for i in 3..6 {
        dock.customize(FIRST + i);
    }
    assert_eq!(
        (dock.state().parts, dock.settings().look.hidden),
        (parts - 4, vec![Piece::Tray, Piece::Status, Piece::Clock])
    );
    dock.customize(FIRST + 5);
    assert_eq!(dock.state().parts, parts - 2);

    // Keys.
    dock.customize(4);
    dock.customize(FIRST);
    assert!(!dock.settings().windows_key_opens_panel);

    // Larger widgets.
    let size = |dock: &Driver| {
        let mut place = RECT::default();
        unsafe { GetWindowRect(dock.widget(Kind::Focus).unwrap().handle(), &mut place).unwrap() };
        place.right - place.left
    };
    dock.customize(6);
    let widgets = [11, 12, 13].map(|option| {
        dock.customize(FIRST + option);
        size(&dock)
    });
    assert!(widgets[0] < widgets[1] && widgets[1] < widgets[2], "{widgets:?}");

    // All of it is there again with the next dock, until the original look comes back.
    dock.customize(ORIGINAL);
    assert_eq!((dock.settings().look, dock.state().parts), (Look::default(), parts));
    assert!(!dock.settings().windows_key_opens_panel, "keys are not part of the look");
    assert_eq!(size(&dock), widgets[0]);
    still(&mut dock);
    dock.customize(CLOSE);
    assert!(!dock.sees("Dockcraft Customize"));
}

#[test]
#[ignore = "shows docks on the screen"]
fn welcomes_someone_new() {
    use dockcraft::look::Piece;
    use dockcraft::settings::EXPLORER;
    let _turn = alone_with_the_taskbar();
    let mut dock = Driver::start_with(env!("CARGO_BIN_EXE_dockcraft"), "new", Driver::usual_area(), 0, 0, None);
    dock.until("the setup opens", |dock| dock.sees("Dockcraft Customize"));
    let settings = dock.settings();
    let count = settings.pinned.len();
    assert!(count > 1 && settings.pinned[0] == EXPLORER && settings.look.hidden == [Piece::Usage], "{settings:?}");
    assert!(
        !settings.windows_key_opens_panel && !settings.alt_tab_opens_switcher && !settings.hide_taskbar,
        "nothing is taken from Windows"
    );

    // The first question is the taskbar. Then an app can stay off the dock.
    const NEXT: usize = 9; // After the pages.
    const FIRST: usize = 11;
    dock.customize(NEXT);
    assert!(dock.settings().hide_taskbar);
    dock.customize(FIRST + 1);
    assert_eq!(
        (dock.settings().pinned.len(), dock.settings().pinned.contains(&settings.pinned[1])),
        (count - 1, false)
    );
    dock.customize(FIRST + 1);
    assert_eq!(dock.settings().pinned.len(), count);

    // On to the keys, and to the status bar. Then the widgets, what is good to know, and it is done.
    (0..4).for_each(|_| dock.customize(NEXT));
    dock.customize(FIRST);
    assert!(dock.settings().windows_key_opens_panel);
    dock.customize(NEXT);
    assert!(dock.settings().show_status_bar && dock.sees("Dockcraft status bar"));
    dock.customize(FIRST);
    assert!(!dock.settings().show_status_bar && dock.sees("Dockcraft Customize"));
    dock.customize(NEXT);
    dock.customize(FIRST + 3);
    dock.until("the widget is saved", |dock| dock.widgets().0.is_shown(Kind::Weather));
    dock.customize(NEXT);
    assert!(dock.sees("Dockcraft Customize"));
    dock.customize(NEXT);
    assert!(!dock.sees("Dockcraft Customize"));

    // From then on, the menu opens the usual window, from its first page.
    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, 28);
    dock.send(WM_RBUTTONUP, x, y);
    dock.customize(2);
    dock.customize(10 + 1); // It has eight pages.
    assert_eq!(dock.settings().scene, dockcraft::scene::SceneKind::Grass);
    close(&mut dock);
}

/// Ends a dock the way a person does, so that it gives the taskbar back itself.
fn close(dock: &mut Driver) {
    unsafe { PostMessageW(dock.window, WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    dock.process.wait().unwrap();
}

#[test]
#[ignore = "shows docks on the screen"]
fn asks_someone_new_whether_the_dock_replaces_the_taskbar() {
    use dockcraft::install::Places;
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    const NEXT: usize = 9; // After the pages.
    const CLOSE: usize = 10;
    const YES: usize = 11;
    const NO: usize = 12;
    let _turn = alone_with_the_taskbar();
    unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }
        .unwrap(); // For the shortcut.
    let installed = |name: &str| {
        let folder = Driver::new_folder(name);
        let places = Places::pretended(&folder);
        places.install(&std::fs::read(env!("CARGO_BIN_EXE_dockcraft")).unwrap()).unwrap();
        let mut dock = Driver::start_in(folder, &places.program(), Driver::usual_area(), 0, 0);
        dock.until("the setup opens", |dock| dock.sees("Dockcraft Customize"));
        (dock, places)
    };
    // Whether the taskbar is to be hidden, and whether the dock starts with Windows.
    let chosen = |dock: &Driver, places: &Places| (dock.settings().hide_taskbar, places.starts_with_windows());
    let click_through = |dock: &Driver| {
        (0..9).for_each(|_| dock.customize(NEXT));
        assert!(!dock.sees("Dockcraft Customize"));
    };
    let hides = |dock: &Driver| dock.log().lines().filter(|line| *line == "Taskbar state 1").count();

    // Only clicking Next.
    let (mut dock, places) = installed("only-next");
    assert_eq!(chosen(&dock, &places), (false, false), "nothing is done before an answer");
    dock.customize(NEXT);
    assert_eq!(chosen(&dock, &places), (true, true), "{}", dock.log());
    click_through(&dock);
    assert_eq!((chosen(&dock, &places), hides(&dock)), ((true, true), 1), "{}", dock.log());
    close(&mut dock);

    // No, keep both.
    let (mut dock, places) = installed("keep-both");
    dock.customize(NO);
    assert_eq!(chosen(&dock, &places), (false, false));
    click_through(&dock);
    assert_eq!((chosen(&dock, &places), hides(&dock)), ((false, false), 0), "{}", dock.log());
    close(&mut dock);

    // Closed without an answer.
    let (mut dock, places) = installed("unanswered");
    dock.customize(CLOSE);
    assert!(!dock.sees("Dockcraft Customize"));
    assert_eq!((chosen(&dock, &places), hides(&dock)), ((false, false), 0), "{}", dock.log());
    close(&mut dock);

    // Yes, twice, and then No after all.
    let (mut dock, places) = installed("changed-mind");
    dock.customize(YES);
    dock.customize(YES);
    assert_eq!((chosen(&dock, &places), hides(&dock)), ((true, true), 1), "{}", dock.log());
    dock.customize(NO);
    assert_eq!((chosen(&dock, &places), dock.settings().taskbar_state_before), ((false, false), None));
    assert!(dock.log().contains("Taskbar state 2"), "{}", dock.log());
    click_through(&dock);
    assert_eq!(chosen(&dock, &places), (false, false), "Next keeps the answer");
    close(&mut dock);

    // Another page in the list, and Next with the keyboard, take the answer that shows as chosen.
    for (name, by_keyboard) in [("by-the-list", false), ("by-keyboard", true)] {
        let (mut dock, places) = installed(name);
        if by_keyboard {
            let window = dock.window("Dockcraft Customize");
            let press = |key: VIRTUAL_KEY| unsafe {
                SendMessageW(window, WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0));
            };
            (0..=NEXT).for_each(|_| press(VK_TAB));
            press(VK_RETURN);
        } else {
            dock.customize(3);
        }
        assert_eq!(chosen(&dock, &places), (true, true), "{name}: {}", dock.log());
        close(&mut dock);
    }
}

#[test]
#[ignore = "shows docks on the screen"]
fn starts_with_windows_reads_claude_and_goes_away_again() {
    use dockcraft::install::Places;
    use dockcraft::testing::{installer_of, use_installer};
    use windows::Win32::UI::Input::KeyboardAndMouse::*;
    let folder = Driver::new_folder("installed");
    let places = Places::pretended(&folder);
    std::fs::create_dir(folder.join("claude")).unwrap();
    std::fs::write(folder.join("settings.json"), "{}").unwrap();
    unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) }
        .unwrap(); // For the shortcut.
    places.install(&std::fs::read(env!("CARGO_BIN_EXE_dockcraft")).unwrap()).unwrap();
    let mut dock = Driver::start_in(folder.clone(), &places.program(), Driver::usual_area(), 0, 0);

    let (x, y) = dock.part(1);
    dock.ask(Test::SET_MENU_CHOICE, 28);
    dock.send(WM_RBUTTONUP, x, y);
    assert!(dock.sees("Dockcraft Customize"));
    const FIRST: usize = 10; // After eight pages and two buttons.
    dock.customize(4);
    dock.customize(FIRST + 3);
    assert!(places.starts_with_windows());
    dock.customize(FIRST + 3);
    assert!(!places.starts_with_windows());
    dock.customize(FIRST + 3);
    dock.customize(5);
    dock.customize(FIRST + 6);
    assert!(places.claude().unwrap().is_on());

    // Enter alone removes nothing. Then with the settings: the switch, and on to the button.
    let keys = [VK_RETURN, VK_TAB, VK_SPACE, VK_TAB, VK_TAB, VK_RETURN];
    let mut remover = use_installer(&places.program(), &["--uninstall"], &folder, dock.area, &[]);
    let window = installer_of(remover.id());
    unsafe { SendMessageW(window, WM_KEYDOWN, WPARAM(keys[0].0 as usize), LPARAM(0)) };
    assert!(places.program().exists());
    for key in &keys[1..] {
        unsafe { SendMessageW(window, WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0)) };
    }
    assert!(
        !places.folder.exists()
            && !folder.join("settings.json").exists()
            && !places.starts_with_windows()
            && !places.claude().unwrap().is_on()
    );
    assert!(dock.process.try_wait().unwrap().is_some(), "the dock has closed by itself");
    unsafe { SendMessageW(window, WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0)) };
    remover.wait().unwrap();
    for file in std::fs::read_dir(std::env::temp_dir()).unwrap().flatten() {
        if file.file_name().to_string_lossy().starts_with(&format!("dockcraft-old-{}-", remover.id())) {
            std::fs::remove_file(file.path()).unwrap(); // Windows would clean it up much later.
        }
    }
}

#[test]
#[ignore = "shows docks on the screen"]
fn installs_with_one_click() {
    use dockcraft::install::Places;
    use dockcraft::install_window::{self, Job};
    use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::HiDpi::*;
    // As in the installer, in both threads: Windows moves clicks between threads that see the scale of the screen differently.
    let see_scale = || unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    see_scale();
    let folder = Driver::new_folder("install-window");
    let places = Places::pretended(&folder);
    let [left, top, right, bottom] = Driver::usual_area();
    let window = {
        let places = places.clone();
        std::thread::spawn(move || {
            see_scale();
            unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
            install_window::run(
                Job::Install(b"not a real program"),
                places,
                RECT { left, top, right, bottom },
                1.25,
                true,
            )
            .unwrap();
        })
    };
    let shown = dockcraft::testing::installer_of(std::process::id());
    let at = |x: f32, y: f32| LPARAM(((y * 1.25) as isize) << 16 | (x * 1.25) as isize);
    unsafe { SendMessageW(shown, WM_LBUTTONUP, WPARAM(0), at(100.0, 80.0)) }; // The text does nothing.
    assert!(!places.program().exists());
    unsafe { PostMessageW(shown, WM_LBUTTONUP, WPARAM(0), at(350.0, 195.0)) }.unwrap();
    let start = std::time::Instant::now();
    while !window.is_finished() {
        assert!(start.elapsed() < Duration::from_secs(8), "the installer does not close");
        sleep(Duration::from_millis(15));
    }
    window.join().unwrap();
    assert_eq!(std::fs::read(places.program()).unwrap(), b"not a real program");
    Places::forget_pretended(&folder);
    std::fs::remove_dir_all(folder).unwrap();
}

#[test]
#[ignore = "shows docks on the screen"]
fn customize_fits_on_a_small_screen() {
    let mut dock = start("small", 0);
    let [left, top, ..] = dock.area;
    let area = [left, top, left + 1100, top + 560]; // Such as 1366 x 768 at 150 %, which has less room than the window wants.
    dock.change_screen(area, 150);
    dock.ask(Test::SET_MENU_CHOICE, 28);
    let (x, y) = dock.part(1);
    dock.send(WM_RBUTTONUP, x, y);
    let mut place = RECT::default();
    unsafe { GetWindowRect(dock.window("Dockcraft Customize"), &mut place).unwrap() };
    assert!(place.top >= area[1] && place.bottom <= area[3] && place.bottom - place.top > 500, "{place:?}");
    dock.customize(8 + 1); // The cross in its corner is where it is drawn.
    assert!(!dock.sees("Dockcraft Customize"));
}

#[test]
#[ignore = "shows docks on the screen"]
fn follows_a_changed_screen() {
    let mut dock = start_with_bar("screen", 0);
    let whole = dock.area;
    let [left, top, _, bottom] = whole;
    let small = [left + 100, top, left + 1000, bottom - 100];
    // With everything open that can be.
    dock.ask(Test::SET_MENU_CHOICE, 28);
    let (x, y) = dock.part(1);
    dock.send(WM_RBUTTONUP, x, y);
    dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.until("Start opens", |dock| dock.panel().open);
    for (area, percent) in [(small, 100), (whole, 130), ([0; 4], 100), (small, 115), (whole, 100)] {
        let is_real = area != [0; 4];
        let before = dock.place();
        dock.change_screen(area, percent);
        if !is_real {
            sleep(Duration::from_millis(200));
            assert_eq!(dock.place(), before, "without a screen it waits for the next");
            continue;
        }
        dock.until("it follows", |dock| dock.place() != before && !dock.panel().open && !dock.state().moving);
        assert!(dock.sees("Dockcraft Customize"));
        let mut customize = RECT::default();
        unsafe { GetWindowRect(dock.window("Dockcraft Customize"), &mut customize).unwrap() };
        let (place, bar) = (dock.place(), bar(&dock).place());
        for place in [place, bar, customize] {
            let is_inside =
                place.left >= area[0] && place.top >= area[1] && place.right <= area[2] && place.bottom <= area[3];
            assert!(is_inside, "{place:?} in {area:?} at {percent} %");
        }
        assert!(area[3] - place.bottom < 40 && place.right <= bar.left, "{place:?} beside {bar:?}");
        let (x, y) = dock.part(0);
        assert!(x > place.left && x < place.right && y > place.top && y < place.bottom);
    }
    dock.click(dock.part(0), WM_LBUTTONDOWN, WM_LBUTTONUP);
    dock.until("Start still opens", |dock| dock.panel().open && !dock.panel().moving);
}
