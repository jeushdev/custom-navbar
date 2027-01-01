//! Opens apps, files and addresses through Windows, each on a thread of its own. Windows can first show a message, such as
//! about a shortcut whose app is gone, and doesn't return until it is answered. The dock must not wait for that, and the
//! message must not lie behind other windows.
use crate::input;
use crate::windows_list::Window;
use std::sync::Mutex;
use std::thread::{spawn, JoinHandle};
use std::time::Duration;
use windows::core::{w, Result, HSTRING, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE};
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::*;

const LOOK_AGAIN: Duration = Duration::from_millis(50);
const MOST_TRIES: i32 = 20;

/// What is being opened right now, and the window of the thread that waits for it.
static BUSY: Mutex<Vec<(String, Window)>> = Mutex::new(vec![]);

/// Belongs to the thread that opens something. Messages that Windows shows for it lie above the dock's windows, as this does.
pub struct Opener(HWND);

impl Opener {
    fn new() -> Result<Self> {
        unsafe {
            let (mut mouse, mut screen) = (POINT::default(), MONITORINFO { cbSize: 40, ..Default::default() });
            let _ = GetCursorPos(&mut mouse);
            let _ = GetMonitorInfoW(MonitorFromPoint(mouse, MONITOR_DEFAULTTOPRIMARY), &mut screen);
            let (x, y) = (
                (screen.rcWork.left + screen.rcWork.right) / 2, // Messages can show around it.
                (screen.rcWork.top + screen.rcWork.bottom) / 2,
            );
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
            let window = CreateWindowExW(
                style,
                w!("Static"),
                w!("Dockcraft opens"),
                WS_POPUP,
                x,
                y,
                0,
                0,
                None,
                None,
                None,
                None,
            )?;
            Ok(Opener(window))
        }
    }

    /// Returns whether it worked, once Windows is done with it.
    pub fn open(&self, what: &str, with: Option<&str>) -> bool {
        self.ask_windows(w!("open"), what, with)
    }

    pub fn open_as_administrator(&self, what: &str) {
        // Else Windows only shows its question as a button on the taskbar, which may be hidden.
        let _ = unsafe { ShowWindow(self.0, SW_SHOWNOACTIVATE) };
        input::take_focus(self.0);
        self.ask_windows(w!("runas"), what, None);
    }

    fn ask_windows(&self, verb: PCWSTR, what: &str, with: Option<&str>) -> bool {
        let (what, with) = (HSTRING::from(what), with.map(HSTRING::from));
        let mut wanted = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC, // The thread ends soon.
            hwnd: self.0,
            lpVerb: verb,
            lpFile: PCWSTR(what.as_ptr()),
            lpParameters: with.as_ref().map_or(PCWSTR::null(), |with| PCWSTR(with.as_ptr())),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        unsafe { ShellExecuteExW(&mut wanted) }.is_ok()
    }
}

impl Drop for Opener {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Does this on a thread of its own, unless the same is still waiting behind a message: then that comes to the front.
pub fn start(name: String, work: impl FnOnce(&Opener) + Send + 'static) {
    let waiting = BUSY.lock().unwrap().iter().filter(|(known, _)| *known == name).find_map(|(_, of)| message_of(*of));
    if let Some(message) = waiting {
        spawn(move || input::take_focus(message.handle())); // It can take a moment.
        return;
    }
    spawn(move || {
        let (tell, told) = std::sync::mpsc::channel();
        let opening = spawn(move || {
            let is_ready = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
            if let Ok(opener) = Opener::new() {
                let window = Window(opener.0 .0 as isize);
                BUSY.lock().unwrap().push((name, window));
                let _ = tell.send(window);
                work(&opener);
                BUSY.lock().unwrap().retain(|(_, known)| *known != window);
            }
            if is_ready {
                unsafe { CoUninitialize() };
            }
        });
        if let Ok(window) = told.recv() {
            bring_messages_up(window, &opening);
        }
    });
}

/// Until the thread is done, gives each new message of Windows the keyboard. Once it had that, the person may go elsewhere.
fn bring_messages_up(opener: Window, opening: &JoinHandle<()>) {
    let (mut seen, mut tries) = (None, 0);
    while !opening.is_finished() {
        let message = message_of(opener);
        if message != seen {
            (seen, tries) = (message, MOST_TRIES);
        }
        if let Some(message) = message.filter(|_| tries > 0) {
            input::take_focus(message.handle());
            tries = if Window::foreground() == message { 0 } else { tries - 1 };
        }
        std::thread::sleep(LOOK_AGAIN);
    }
}

/// The message that belongs to this opener. Windows may show it from another thread.
fn message_of(opener: Window) -> Option<Window> {
    struct Search(Window, Option<Window>);
    unsafe extern "system" fn look(window: HWND, search: LPARAM) -> BOOL {
        let search = &mut *(search.0 as *mut Search);
        let is_message = window != search.0.handle()
            && IsWindowVisible(window).as_bool()
            && GetAncestor(window, GA_ROOTOWNER) == search.0.handle();
        if is_message {
            search.1 = Some(Window(window.0 as isize));
        }
        (!is_message).into()
    }
    let mut search = Search(opener, None);
    let _ = unsafe { EnumWindows(Some(look), LPARAM(&mut search as *mut Search as isize)) };
    search.1
}
