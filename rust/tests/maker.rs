//! Runs the real dock beyond the left side of all screens and makes scenes with it, so nothing shows and nothing of the person
//! is touched: cargo test --test maker -- --ignored
use dockcraft::design::{Design, Ground};
use dockcraft::scene::SceneKind;
use dockcraft::scene_files as files;
use dockcraft::starters::STARTERS;
use dockcraft::testing::{open_samples, Driver, Test};
use dockcraft::windows_list::Window;
use std::path::Path;
use windows::core::HSTRING;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::Xps::{PrintWindow, PRINT_WINDOW_FLAGS};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

const AREA: [i32; 4] = [-6000, 100, -4080, 1140];
const CLASS: &str = "Dockcraft Scene Maker";
const MAKE: isize = 29; // In the dock's menu, after the scenes of the person.

// What can be clicked, in this order: the pages, then these, then what is on the page.
const ASK: usize = 1;
const COLORS: usize = 2;
const LAND: usize = 3;
const DRAW: usize = 4;
const SHARE: usize = 5;
const UNDO: usize = 7;
const CLOSE: usize = 9;
const FIRST: usize = 10;

fn start(name: &str, settings: &str) -> Driver {
    Driver::start_with(env!("CARGO_BIN_EXE_dockcraft"), name, AREA, 0, 0, Some(settings))
}

fn open(dock: &Driver) {
    menu(dock, MAKE + files::list(&folder(dock)).len() as isize);
    assert!(dock.sees(CLASS));
}

fn menu(dock: &Driver, entry: isize) {
    dock.ask(Test::SET_MENU_CHOICE, entry);
    let (x, y) = dock.part(1);
    dock.send(WM_RBUTTONUP, x, y);
}

fn tell(dock: &Driver, message: u32, w: usize, (x, y): (i32, i32)) {
    let place = LPARAM((y as isize) << 16 | x as u16 as isize);
    unsafe { SendMessageW(dock.window(CLASS), message, WPARAM(w), place) };
}

fn click(dock: &Driver, i: usize) {
    let at = dock.pair(Test::MAKER_PART + i);
    [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP].into_iter().for_each(|message| tell(dock, message, 0, at));
}

fn write(dock: &Driver, text: &str) {
    text.encode_utf16().for_each(|unit| tell(dock, WM_CHAR, unit as usize, (0, 0)));
}

fn folder(dock: &Driver) -> std::path::PathBuf {
    files::folder(&dock.settings_file())
}

fn in_use(dock: &Driver) -> Option<Design> {
    let id = dock.settings().own_scene?;
    files::load(&folder(dock), &id).ok()
}

#[test]
#[ignore = "starts a dock"]
fn makes_changes_and_deletes_scenes() {
    let dock = start("make", "{}");
    open(&dock);
    assert!(in_use(&dock).is_none() && !folder(&dock).exists(), "looking around makes nothing");

    // Each start takes the place of the one before, as long as nothing was changed.
    click(&dock, FIRST + 1);
    assert_eq!(in_use(&dock), Some(Design::from(&STARTERS[0])));
    click(&dock, FIRST + 2);
    assert_eq!((in_use(&dock), files::list(&folder(&dock)).len()), (Some(Design::from(&STARTERS[1])), 1));

    // Every change is kept at once.
    click(&dock, LAND);
    click(&dock, FIRST + 5);
    assert_eq!(in_use(&dock).unwrap().ground, Ground::Bricks);
    click(&dock, UNDO);
    assert_eq!(in_use(&dock).unwrap().ground, Ground::Dunes);
    click(&dock, DRAW);
    let before = in_use(&dock).unwrap();
    let (x, y) = dock.pair(Test::MAKER_PART + FIRST + 3); // The middle of the grid.
    tell(&dock, WM_LBUTTONDOWN, 0, (x, y));
    tell(&dock, WM_MOUSEMOVE, 0, (x + 90, y - 90));
    assert_eq!(in_use(&dock).unwrap(), before, "a stroke counts when it is done");
    tell(&dock, WM_LBUTTONUP, 0, (x + 90, y - 90));
    assert_ne!(in_use(&dock).unwrap(), before);
    click(&dock, 6);
    write(&dock, "Fox 🦊 land");
    tell(&dock, WM_KEYDOWN, VK_RETURN.0 as usize, (0, 0));
    assert_eq!(in_use(&dock).unwrap().name, "Fox 🦊 land");

    // The scene goes to somebody else as text, and comes back as a second one.
    click(&dock, SHARE);
    click(&dock, FIRST);
    click(&dock, FIRST + 2);
    let all = files::list(&folder(&dock));
    assert!(all.len() == 2 && all[0].1 == all[1].1);

    // The request to an AI chat is not an answer.
    click(&dock, ASK);
    click(&dock, FIRST);
    write(&dock, "a library with an owl");
    click(&dock, FIRST + 1);
    click(&dock, FIRST + 2);
    assert_eq!(files::list(&folder(&dock)).len(), 2);

    // Deleted only at the second click. The dock wears one of its own scenes then.
    click(&dock, SHARE);
    click(&dock, FIRST + 3);
    assert_eq!(files::list(&folder(&dock)).len(), 2);
    click(&dock, FIRST + 3);
    assert!(files::list(&folder(&dock)).len() == 1 && dock.settings().own_scene.is_none());
    assert_eq!(dock.settings().scene, SceneKind::Snow);
    click(&dock, CLOSE);
    assert!(!dock.sees(CLASS));

    // The one that is left can be put on in the menu, and any ready one takes it off.
    menu(&dock, 3);
    assert_eq!(in_use(&dock).unwrap().name, "Fox 🦊 land");
    menu(&dock, 1);
    assert!(dock.settings().own_scene.is_none() && dock.settings().scene == SceneKind::Grass);
}

#[test]
#[ignore = "starts docks"]
fn starts_with_a_scene_that_is_gone_or_broken() {
    let whole = Design::from(&STARTERS[2]).text();
    let damages: [Option<String>; 6] = [
        None,
        Some(String::new()),
        Some("{".repeat(30_000)),
        Some(whole[..whole.len() / 2].into()),
        Some(whole.replace("ground", "grund")),
        Some("\u{0}\u{FFFD}".repeat(200_000)),
    ];
    for (i, text) in damages.into_iter().enumerate() {
        let new = Driver::new_folder(&format!("broken-scene-{i}"));
        std::fs::write(new.join("settings.json"), r#"{"OwnScene":"moon","Scene":"Grass"}"#).unwrap();
        if let Some(text) = text {
            std::fs::create_dir_all(new.join("scenes")).unwrap();
            std::fs::write(new.join("scenes/moon.dockscene.json"), text).unwrap();
        }
        let mut dock = Driver::start_in(new, Path::new(env!("CARGO_BIN_EXE_dockcraft")), AREA, 0, 1);
        dock.until("it shows", |dock| !dock.state().away);
        assert_eq!(dock.settings().scene, SceneKind::Grass, "{i}");
        open(&dock);
    }
}

/// Each page of the maker and the dock with its scene, as pictures in the folder for temporary files.
#[test]
#[ignore = "writes pictures to look at"]
fn pictures() {
    let mut dock = start("maker-pictures", "{}");
    for (percent, name) in [(100, "maker"), (150, "maker-large")] {
        dock.change_screen(AREA, percent);
        open(&dock);
        click(&dock, FIRST + 1);
        click(&dock, FIRST);
        click(&dock, FIRST + 1 + percent as usize / 100);
        for page in [0, ASK, COLORS, LAND, DRAW, SHARE] {
            click(&dock, page);
            if page == ASK {
                click(&dock, FIRST);
                write(&dock, "a cozy library at night with a sleepy owl");
            }
            std::thread::sleep(std::time::Duration::from_millis(150));
            picture(dock.window(CLASS), &format!("{name}-{page}"));
        }
        click(&dock, CLOSE);
        dock.until("all has grown", |dock| dock.ask(Test::GROWTH, 0) == 1000);
        picture(dock.window("Dockcraft"), &format!("{name}-dock"));
        menu(&dock, MAKE - 1 + files::list(&folder(&dock)).len() as isize);
        dock.customize(2);
        std::thread::sleep(std::time::Duration::from_millis(150));
        picture(dock.window("Dockcraft Customize"), &format!("{name}-customize"));
        dock.customize(8);
    }
}

/// The same for the dock at different sides, its widgets and Alt+Tab, all with a scene that somebody made.
#[test]
#[ignore = "writes pictures to look at"]
fn pictures_of_scenes() {
    let [left, top, ..] = AREA;
    open_samples(4, (left + 100, top + 100, 500, 320));
    for (start, edge) in [(0, 1), (1, 0), (2, 2), (3, 0)] {
        let new = Driver::new_folder(&format!("scene-{start}"));
        std::fs::write(new.join("settings.json"), r#"{"OwnScene":"one"}"#).unwrap();
        files::save(&new.join("scenes"), "one", &Design::from(&STARTERS[start])).unwrap();
        let mut dock = Driver::start_in(new, Path::new(env!("CARGO_BIN_EXE_dockcraft")), AREA, edge, 0);
        dock.until("all has grown", |dock| !dock.state().away && dock.ask(Test::GROWTH, 0) == 1000);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let shown = |class: &str, title: &str| {
            let (class, title) = (HSTRING::from(class), HSTRING::from(title));
            let mut window = HWND::default();
            loop {
                window = unsafe { FindWindowExW(None, window, &class, &title) }.expect("the window is there");
                if Window(window.0 as isize).process() == dock.process.id() {
                    return window;
                }
            }
        };
        picture(shown("Dockcraft", "Dockcraft picture"), &format!("scene-{start}-dock"));
        picture(shown("Dockcraft widget", "Dockcraft widgets"), &format!("scene-{start}-widgets"));
        picture(shown("Dockcraft card picture", "Dockcraft card picture"), &format!("scene-{start}-bar"));
        dock.ask(Test::SWITCH_STEP, 1);
        dock.until("it shows and stands still", |dock| dock.switcher().0 && !dock.switcher().1);
        picture(dock.window("Dockcraft switcher"), &format!("scene-{start}-switcher"));
        dock.ask(Test::SWITCH_FINISH, 0);
    }
}

fn picture(window: HWND, name: &str) {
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
