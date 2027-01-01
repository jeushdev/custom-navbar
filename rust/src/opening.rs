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
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Shell::{ShellExecuteExW, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW};
use windows::Win32::UI::WindowsAndMessaging::*;

const LOOK_AGAIN: Duration = Duration::from_millis(50);

/// What is being opened right now, and the thread that waits for it.
static BUSY: Mutex<Vec<(String, u32)>> = Mutex::new(vec![]);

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
    let waiting = BUSY.lock().unwrap().iter().filter(|(known, _)| *known == name).find_map(|(_, id)| message_of(*id));
    if let Some(message) = waiting {
        spawn(move || input::take_focus(message.handle())); // It can take a moment.
        return;
    }
    spawn(move || {
        let (tell, told) = std::sync::mpsc::channel();
        let opening = spawn(move || {
            let id = unsafe { GetCurrentThreadId() };
            BUSY.lock().unwrap().push((name, id));
            let _ = tell.send(id);
            unsafe {
                let is_ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok();
                if let Ok(opener) = Opener::new() {
                    work(&opener);
                }
                if is_ready {
                    CoUninitialize();
                }
            }
            BUSY.lock().unwrap().retain(|(_, known)| *known != id);
        });
        if let Ok(id) = told.recv() {
            bring_messages_up(id, &opening);
        }
    });
}

/// Until the thread is done, gives each new message of Windows the keyboard, once.
fn bring_messages_up(id: u32, opening: &JoinHandle<()>) {
    let mut seen = None;
    while !opening.is_finished() {
        let message = message_of(id);
        if let Some(new) = message.filter(|_| message != seen) {
            input::take_focus(new.handle());
        }
        seen = message;
        std::thread::sleep(LOOK_AGAIN);
    }
}

/// The message that a thread shows.
fn message_of(id: u32) -> Option<Window> {
    unsafe extern "system" fn look(window: HWND, found: LPARAM) -> BOOL {
        let window = Window(window.0 as isize);
        let is_message = IsWindowVisible(window.handle()).as_bool() && window.class() == "#32770";
        if is_message {
            *(found.0 as *mut Option<Window>) = Some(window);
        }
        (!is_message).into()
    }
    let mut found = None;
    let _ = unsafe { EnumThreadWindows(id, Some(look), LPARAM(&mut found as *mut Option<Window> as isize)) };
    found
}
