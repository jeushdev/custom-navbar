//! Runs the real dock with its widgets beyond the left side of all screens, so nothing shows and nothing of the person is
//! touched: cargo test --test widgets -- --ignored
use dockcraft::dates;
use dockcraft::testing::{Driver, Test};
use dockcraft::widget_cards::{card, Card, Field, Live, Song, What, PIXEL};
use dockcraft::widget_state::{Kind, State};
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const AREA: [i32; 4] = [-6000, 100, -4080, 1140];
/// Where the widgets start in the dock's menu.
const FIRST_ENTRY: usize = 17;

struct Desk(Driver);

impl Desk {
    fn new(name: &str, scene: i32) -> Self {
        // Else Windows tells other places and sizes than the real ones.
        let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        Desk(Driver::start(env!("CARGO_BIN_EXE_dockcraft"), name, AREA, 0, scene))
    }

    fn toggle(&self, kind: Kind) {
        let entry = FIRST_ENTRY + Kind::ALL.iter().position(|known| *known == kind).unwrap();
        self.0.ask(Test::SET_MENU_CHOICE, entry as isize);
        self.0.click(self.0.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
    }

    fn state(&self) -> State {
        sleep(Duration::from_millis(1000)); // It saves twice a second, and a busy PC is slower.
        self.0.widgets().0
    }

    fn card(&self, kind: Kind, state: &State, typing: Option<Field>) -> Card {
        let (today, hour) = dates::now();
        let song = Some(Song { title: "A".into(), artist: "B".into(), playing: true, at: 0.5 });
        card(kind, state, &Live { today, hour, song, typing, ..Live::default() })
    }

    fn rect(&self, kind: Kind) -> RECT {
        let mut place = RECT::default();
        unsafe { GetWindowRect(self.0.widget(kind).unwrap().handle(), &mut place).unwrap() };
        place
    }

    /// The middle of what can be clicked, in the widget.
    fn middle(&self, kind: Kind, what: What) -> (i32, i32) {
        let place =
            self.card(kind, &self.state(), None).place_of(what).unwrap_or_else(|| panic!("{what:?} is not there"));
        let place = place.scaled((self.rect(kind).right - self.rect(kind).left) as f32 / (73.0 * PIXEL));
        ((place.x + place.width / 2.0) as i32, (place.y + place.height / 2.0) as i32)
    }

    fn send(&self, kind: Kind, message: u32, w: usize, (x, y): (i32, i32)) {
        self.0.tell_widget(kind, message, w, (y as i16 as u16 as isize) << 16 | x as i16 as u16 as isize);
    }

    fn click(&self, kind: Kind, what: What) {
        let at = self.middle(kind, what);
        self.send(kind, WM_MOUSEMOVE, 0, at);
        self.send(kind, WM_LBUTTONDOWN, 1, at);
        self.send(kind, WM_LBUTTONUP, 0, at);
    }

    fn choose(&self, kind: Kind, at: (i32, i32), entry: usize) {
        self.0.tell_widget(kind, Test::MESSAGE, Test::SET_MENU_CHOICE, entry as isize);
        self.send(kind, WM_RBUTTONUP, 0, at);
    }

    fn type_text(&self, kind: Kind, text: &str) {
        text.encode_utf16().for_each(|unit| {
            self.0.tell_widget(kind, WM_CHAR, unit as usize, 0);
        });
    }

    fn key(&self, kind: Kind, key: VIRTUAL_KEY) {
        self.0.tell_widget(kind, WM_KEYDOWN, key.0 as usize, 0);
    }

    /// Saves what the widgets' window shows, for a look: raw BGRA pixels in the temp folder.
    fn picture(&self, name: &str) {
        unsafe {
            let window = FindWindowExW(
                None,
                None,
                windows::core::w!("Dockcraft widget"),
                windows::core::w!("Dockcraft widgets"),
            );
            let mut window = window.unwrap_or_default();
            while !window.is_invalid()
                && dockcraft::windows_list::Window(window.0 as isize).process() != self.0.process.id()
            {
                window = FindWindowExW(
                    None,
                    window,
                    windows::core::w!("Dockcraft widget"),
                    windows::core::w!("Dockcraft widgets"),
                )
                .unwrap_or_default();
            }
            self.picture_of(window, name);
        }
    }

    fn picture_of(&self, window: HWND, name: &str) {
        unsafe {
            let mut place = RECT::default();
            GetWindowRect(window, &mut place).unwrap();
            let (width, height) = (place.right - place.left, place.bottom - place.top);
            let screen = GetDC(None);
            let memory = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, width, height);
            SelectObject(memory, bitmap);
            assert!(PrintWindow(window, memory, PRINT_WINDOW_FLAGS(2)).as_bool());
            let mut info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: 40,
                    biWidth: width,
                    biHeight: -height,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            GetDIBits(memory, bitmap, 0, height as u32, Some(pixels.as_mut_ptr() as _), &mut info, DIB_RGB_COLORS);
            let _ = (DeleteDC(memory), DeleteObject(bitmap), ReleaseDC(None, screen));
            std::fs::write(std::env::temp_dir().join(format!("{name}-{width}x{height}.bgra")), pixels).unwrap();
        }
    }
}

#[test]
#[ignore = "starts a dock"]
fn shows_hides_and_moves_widgets() {
    let desk = Desk::new("widgets-move", 0);
    assert!([Kind::Music, Kind::Focus, Kind::Buddy].into_iter().all(|kind| desk.0.widget(kind).is_some()));
    assert!(desk.0.widget(Kind::Note).is_none());
    desk.toggle(Kind::Note);
    assert!(desk.0.widget(Kind::Note).is_some());

    // A click that shakes a little is still a click.
    let before = desk.rect(Kind::Buddy);
    desk.send(Kind::Buddy, WM_LBUTTONDOWN, 1, (100, 60));
    desk.send(Kind::Buddy, WM_MOUSEMOVE, 1, (102, 61));
    assert_eq!(desk.rect(Kind::Buddy), before);
    desk.send(Kind::Buddy, WM_LBUTTONUP, 0, (102, 61));

    // The window goes along, so each step is seen from its new place.
    desk.send(Kind::Buddy, WM_LBUTTONDOWN, 1, (100, 60));
    for _ in 0..20 {
        desk.send(Kind::Buddy, WM_MOUSEMOVE, 1, (100 - 40, 60 + 20));
    }
    desk.send(Kind::Buddy, WM_LBUTTONUP, 0, (100, 60));
    let after = desk.rect(Kind::Buddy);
    assert_eq!((after.left - before.left, after.top - before.top), (-800, 400.min(AREA[3] - before.bottom)));
    desk.toggle(Kind::Buddy);
    assert!(desk.0.widget(Kind::Buddy).is_none() && !desk.state().is_shown(Kind::Buddy));
    desk.toggle(Kind::Buddy);
    let back = desk.rect(Kind::Buddy);
    assert!(
        (back.left - after.left).abs() <= 1 && (back.top - after.top).abs() <= 1,
        "it remembers its place: {back:?} {after:?}"
    );

    // Off the screen it comes back.
    desk.send(Kind::Buddy, WM_LBUTTONDOWN, 1, (100, 60));
    desk.send(Kind::Buddy, WM_MOUSEMOVE, 1, (-9000, -9000));
    desk.send(Kind::Buddy, WM_LBUTTONUP, 0, (0, 0));
    assert_eq!((desk.rect(Kind::Buddy).left, desk.rect(Kind::Buddy).top), (AREA[0], AREA[1]));
}

#[test]
#[ignore = "starts a dock"]
fn follows_a_changed_screen() {
    let mut desk = Desk::new("widgets-screen", 0);
    let shown = [Kind::Music, Kind::Focus, Kind::Buddy];
    desk.toggle(Kind::Tasks);
    desk.click(Kind::Tasks, What::Type(Field::NewTask));
    for letter in "tea".encode_utf16() {
        desk.send(Kind::Tasks, WM_CHAR, letter as usize, (0, 0));
    }
    let [left, top, right, bottom] = AREA;
    for (area, percent) in [([left, top, right - 400, bottom - 100], 100), (AREA, 150), (AREA, 100)] {
        let before = desk.rect(Kind::Buddy);
        desk.0.change_screen(area, percent);
        let start = std::time::Instant::now();
        // While it makes them anew, some have no window yet and it answers nothing.
        let drawn = loop {
            assert!(start.elapsed() < Duration::from_secs(5), "the widgets stay where they were");
            sleep(Duration::from_millis(20));
            let are_there = shown.iter().chain([&Kind::Tasks]).all(|kind| desk.0.widget(*kind).is_some());
            if are_there && desk.rect(Kind::Buddy) != before {
                match desk.0.tell_widget(Kind::Buddy, Test::MESSAGE, Test::DRAWN_WIDGETS, 0) {
                    0 => (),
                    drawn => break drawn,
                }
            }
        };
        assert_eq!(drawn, shown.len() as isize + 1, "nothing of the old screen stays at {area:?} {percent} %");
        for kind in shown {
            let place = desk.rect(kind);
            assert!(
                place.left >= area[0] && place.top >= area[1] && place.right <= area[2] && place.bottom <= area[3],
                "{kind:?} {place:?} in {area:?}"
            );
        }
    }
    assert_eq!(desk.state().tasks.last().map(|task| task.name.as_str()), Some("tea"), "what was typed is kept");
}

#[test]
#[ignore = "starts a dock"]
fn clicks_and_typing_do_what_they_say() {
    let desk = Desk::new("widgets-click", 1);
    for kind in [Kind::Tasks, Kind::Habits, Kind::Countdown, Kind::Note, Kind::Weather] {
        desk.toggle(kind);
    }
    desk.click(Kind::Music, What::PlayOrPause);
    desk.click(Kind::Music, What::Next);
    assert_eq!(desk.0.widgets().1.lines().collect::<Vec<_>>(), ["PlayOrPause", "Next"]);

    desk.click(Kind::Focus, What::StartOrPause);
    assert!(desk.state().focus.ends_at.is_some());
    desk.choose(Kind::Focus, (50, 50), 0);
    let focus = desk.state().focus;
    assert_eq!((focus.minutes, focus.ends_at, focus.left), (5, None, 300));

    // One task after the other, and nothing for an empty one.
    let height = desk.rect(Kind::Tasks).bottom - desk.rect(Kind::Tasks).top;
    desk.click(Kind::Tasks, What::Type(Field::NewTask));
    for name in ["Choose widgets", "Record the demo \u{1F600}", ""] {
        desk.type_text(Kind::Tasks, name);
        desk.key(Kind::Tasks, VK_RETURN);
    }
    assert!(desk.rect(Kind::Tasks).bottom - desk.rect(Kind::Tasks).top > height);
    desk.click(Kind::Tasks, What::Task(1));
    let tasks = desk.state().tasks;
    assert_eq!(
        tasks.iter().map(|task| (task.name.as_str(), task.done)).collect::<Vec<_>>(),
        [("Choose widgets", false), ("Record the demo \u{1F600}", true)]
    );
    desk.choose(Kind::Tasks, desk.middle(Kind::Tasks, What::Task(0)), 0);
    desk.type_text(Kind::Tasks, "Place them");
    desk.key(Kind::Tasks, VK_RETURN);
    desk.choose(Kind::Tasks, (20, 10), 0);
    assert_eq!(
        desk.state().tasks.iter().map(|task| task.name.as_str()).collect::<Vec<_>>(),
        ["Place them"],
        "the finished one is gone"
    );

    desk.click(Kind::Habits, What::Habit(1));
    assert_eq!(desk.state().habits[1].days, [dates::now().0]);

    let day = desk.state().countdown(dates::now().0).day;
    desk.click(Kind::Countdown, What::Later { months: 0, days: 1 });
    desk.click(Kind::Countdown, What::Type(Field::Countdown));
    desk.type_text(Kind::Countdown, "Beach trip");
    desk.key(Kind::Countdown, VK_ESCAPE);
    assert_eq!(
        desk.state().countdown.unwrap(),
        dockcraft::widget_state::Countdown { name: "New Year".into(), day: day + 1 }
    );

    desk.click(Kind::Note, What::Type(Field::Note));
    desk.type_text(Kind::Note, "Water the plants.");
    desk.key(Kind::Note, VK_RETURN);
    desk.type_text(Kind::Note, "Call Sam");
    desk.key(Kind::Note, VK_HOME);
    desk.key(Kind::Note, VK_UP);
    desk.type_text(Kind::Note, "> ");
    assert_eq!(desk.state().note, "> Water the plants.\nCall Sam");

    desk.click(Kind::Weather, What::Type(Field::Town));
    desk.type_text(Kind::Weather, "Nowhere");
    desk.key(Kind::Weather, VK_RETURN);
    assert_eq!(desk.state().town, None);
    desk.click(Kind::Weather, What::Type(Field::Town));
    desk.type_text(Kind::Weather, "Sampleville");
    desk.key(Kind::Weather, VK_RETURN);
    assert_eq!(desk.state().town.map(|town| town.name).as_deref(), Some("Sampleville"));
}

#[test]
#[ignore = "starts a dock"]
fn its_buttons_change_and_hide_a_widget() {
    let desk = Desk::new("widgets-buttons", 0);
    desk.toggle(Kind::Tasks);
    desk.toggle(Kind::Calendar);

    // Larger ones make room for each other, and the usual size has its places back.
    let shown = [Kind::Music, Kind::Focus, Kind::Buddy, Kind::Tasks, Kind::Calendar];
    let before = shown.map(|kind| desk.rect(kind));
    desk.0.ask(Test::SET_MENU_CHOICE, 28);
    desk.0.click(desk.0.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
    desk.0.customize(6);
    desk.0.customize(10 + 13);
    let large = shown.map(|kind| desk.rect(kind));
    for (i, a) in large.iter().enumerate() {
        assert!(a.right - a.left > before[i].right - before[i].left);
        for b in &large[..i] {
            assert!(a.left >= b.right || b.left >= a.right || a.top >= b.bottom || b.top >= a.bottom, "{large:?}");
        }
    }
    desk.0.customize(10 + 11);
    assert_eq!(shown.map(|kind| desk.rect(kind)), before);
    desk.0.customize(9);

    // Minutes, in steps and typed. Only numbers count, and the same number changes nothing.
    desk.click(Kind::Focus, What::Minutes(1));
    assert_eq!(desk.state().focus.minutes, 30);
    desk.click(Kind::Focus, What::Minutes(-1));
    desk.click(Kind::Focus, What::Minutes(-1));
    assert_eq!(desk.state().focus.left, 20 * 60);
    desk.click(Kind::Focus, What::Type(Field::Minutes));
    desk.type_text(Kind::Focus, "4x0");
    desk.key(Kind::Focus, VK_RETURN);
    let focus = desk.state().focus;
    assert_eq!((focus.minutes, focus.left), (40, 40 * 60));
    desk.click(Kind::Focus, What::StartOrPause);
    desk.click(Kind::Focus, What::Type(Field::Minutes));
    desk.key(Kind::Focus, VK_RETURN);
    assert!(desk.state().focus.ends_at.is_some(), "it still runs");

    // Twelve tasks are the most, until one is removed.
    desk.click(Kind::Tasks, What::Type(Field::NewTask));
    for i in 0..13 {
        desk.type_text(Kind::Tasks, &format!("Task {i}"));
        desk.key(Kind::Tasks, VK_RETURN);
    }
    let state = desk.state();
    assert_eq!(state.tasks.len(), 12);
    assert_eq!(desk.card(Kind::Tasks, &state, None).place_of(What::Type(Field::NewTask)), None);
    desk.click(Kind::Tasks, What::RemoveTask(3));
    desk.click(Kind::Tasks, What::Task(0));
    desk.click(Kind::Tasks, What::Task(1));
    desk.click(Kind::Tasks, What::RemoveDone);
    let state = desk.state();
    let names: Vec<_> = state.tasks.iter().map(|task| task.name.as_str()).collect();
    assert_eq!((names.len(), &names[..2]), (9, &["Task 2", "Task 4"][..]));

    // The button for the menu, and the one that hides.
    desk.0.tell_widget(Kind::Tasks, Test::MESSAGE, Test::SET_MENU_CHOICE, 0);
    desk.click(Kind::Tasks, What::Menu);
    assert!(!desk.state().movement, "the first entry stops the moving");
    desk.click(Kind::Calendar, What::Hide);
    assert!(desk.0.widget(Kind::Calendar).is_none() && !desk.state().is_shown(Kind::Calendar));
}

#[test]
#[ignore = "starts docks and saves pictures"]
fn pictures() {
    for scene in 0..3 {
        let desk = Desk::new(&format!("widgets-look-{scene}"), scene);
        for kind in Kind::ALL.into_iter().filter(|kind| desk.0.widget(*kind).is_none()) {
            desk.toggle(kind);
        }
        desk.click(Kind::Tasks, What::Type(Field::NewTask));
        for name in ["Pick a name", "Choose widgets", "Record the demo"] {
            desk.type_text(Kind::Tasks, name);
            desk.key(Kind::Tasks, VK_RETURN);
        }
        desk.click(Kind::Tasks, What::Task(0));
        desk.click(Kind::Habits, What::Habit(0));
        desk.click(Kind::Weather, What::Type(Field::Town));
        desk.type_text(Kind::Weather, "Sampleville");
        desk.key(Kind::Weather, VK_RETURN);
        desk.click(Kind::Note, What::Type(Field::Note));
        desk.type_text(Kind::Note, "Water the plants. Call grandma on Sunday!");
        desk.click(Kind::Focus, What::StartOrPause);
        let (tasks, countdown) = (desk.rect(Kind::Tasks), desk.rect(Kind::Countdown));
        assert!(
            tasks.top >= countdown.bottom || countdown.top >= tasks.bottom || tasks.left != countdown.left,
            "the list grows into free room: {tasks:?} {countdown:?}"
        );
        sleep(Duration::from_millis(2500));
        desk.picture(&format!("widgets-{scene}"));

        desk.0.ask(Test::SET_MENU_CHOICE, 28);
        desk.0.click(desk.0.part(1), WM_RBUTTONDOWN, WM_RBUTTONUP);
        for page in [0, 6, 7] {
            desk.0.customize(page);
            sleep(Duration::from_millis(500));
            desk.picture_of(desk.0.window("Dockcraft Customize"), &format!("customize-{scene}-{page}"));
        }
        desk.0.customize(6);
        desk.0.customize(10 + 13); // Extra large widgets.
        sleep(Duration::from_millis(2500));
        desk.picture(&format!("widgets-{scene}-largest"));
    }
}
