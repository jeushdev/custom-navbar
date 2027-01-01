//! Opens real files through Windows, and lets Windows show a message that the dock must not wait for:
//! cargo test --test opening -- --ignored
use dockcraft::windows_list::Window;
use dockcraft::{apps, search};
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::core::{h, Interface, HSTRING};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::Win32::UI::WindowsAndMessaging::*;

/// The visible messages of this program.
fn messages() -> Vec<Window> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let window = Window(window.0 as isize);
        if window.process() == std::process::id()
            && window.class() == "#32770"
            && IsWindowVisible(window.handle()).as_bool()
        {
            (*(found.0 as *mut Vec<Window>)).push(window);
        }
        true.into()
    }
    let mut found = vec![];
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&mut found as *mut Vec<Window> as isize)) };
    found
}

fn until(what: &str, is_so: impl Fn() -> bool) {
    let start = Instant::now();
    while !is_so() {
        assert!(start.elapsed() < Duration::from_secs(20), "it never happened that {what}");
        sleep(Duration::from_millis(30));
    }
}

fn shortcut(folder: &Path, name: &str, target: &Path) -> PathBuf {
    let file = folder.join(name);
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_ALL).unwrap();
        link.SetPath(&HSTRING::from(target)).unwrap();
        link.SetDescription(h!("For a test of Dockcraft")).unwrap();
        link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(file.as_path()), true).unwrap();
    }
    file
}

#[test]
#[ignore = "shows a message of Windows"]
fn a_message_of_windows_comes_to_the_front_and_nothing_waits_for_it() {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.unwrap();
    let folder = std::env::temp_dir().join(format!("dockcraft-opening-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();

    // What is there opens.
    let (script, proof) = (folder.join("works.cmd"), folder.join("proof.txt"));
    std::fs::write(&script, "@echo done> \"%~dp0proof.txt\"\r\n").unwrap();
    search::open(shortcut(&folder, "Works.lnk", &script).to_str().unwrap());
    until("the shortcut opens", || proof.exists());
    assert!(messages().is_empty());

    // The app behind this shortcut is gone, so Windows asks what to do with it.
    let broken = shortcut(&folder, "Gone.lnk", &folder.join("gone").join("gone.exe"));
    let start = Instant::now();
    apps::launch(broken.to_str().unwrap(), false);
    assert!(start.elapsed() < Duration::from_millis(500), "the dock goes on: {:?}", start.elapsed());
    until("Windows says so", || messages().len() == 1);
    let message = messages()[0];
    sleep(Duration::from_millis(3000));
    let front = Window::foreground();
    let about = |window: Window| (window, window.class(), window.title(), window.process_path());
    // Windows lets nothing come before the page that sets up a new PC, which one of GitHub's PCs shows.
    let is_set_up = front.process_path().is_none_or(|path| !path.ends_with("WWAHost.exe"));
    if is_set_up {
        assert_eq!(about(front), about(message), "it comes to the front");
    } else {
        println!("NOT CHECKED: whether it comes to the front, because {:?} is there", about(front));
    }
    let style = unsafe { GetWindowLongPtrW(message.handle(), GWL_EXSTYLE) } as u32;
    assert!(style & WS_EX_TOPMOST.0 != 0, "the windows of the dock can't cover it");
    let mut place = RECT::default();
    unsafe { GetWindowRect(message.handle(), &mut place) }.unwrap();
    assert!(place.left >= 0 && place.top >= 0 && place.right > place.left, "{place:?}");

    // The same once more only shows the message again.
    apps::launch(broken.to_str().unwrap(), false);
    sleep(Duration::from_millis(1500));
    assert_eq!(messages(), [message]);

    // Another shortcut still opens meanwhile.
    std::fs::remove_file(&proof).unwrap();
    search::open(folder.join("Works.lnk").to_str().unwrap());
    until("the other one opens", || proof.exists());

    unsafe { PostMessageW(message.handle(), WM_CLOSE, WPARAM(0), LPARAM(0)) }.unwrap();
    until("it closes", || messages().is_empty());
    sleep(Duration::from_millis(500));
    std::fs::remove_dir_all(folder).unwrap();
}
