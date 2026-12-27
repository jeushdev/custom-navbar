//! Windows has no official way to list tray icons. Apps send them to the first "Shell_TrayWnd" window they find, so this
//! puts a hidden one in front, reads each message, and passes it on to the real taskbar unchanged. It has a thread of its
//! own, so a taskbar that is slow to answer never holds up the dock.
use crate::icon::{self, Icon};
use crate::windows_list::Window;
use std::cell::RefCell;
use std::ffi::c_void;
use std::sync::mpsc::channel;
use std::sync::{Arc, Mutex};
use std::thread;
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::UI::Shell::{SHAppBarMessage, APPBARDATA};
use windows::Win32::UI::WindowsAndMessaging::*;

const SIGNATURE: u32 = 0x34753423;
const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SET_VERSION: u32 = 4;
const HAS_CALLBACK: u32 = 0x1;
const HAS_ICON: u32 = 0x2;
const HAS_TIP: u32 = 0x4;
const HAS_STATE: u32 = 0x8;
const HAS_GUID: u32 = 0x20;

#[derive(Clone, Debug, PartialEq)]
pub struct TrayIcon {
    key: String,
    window: Window,
    id: u32,
    callback: u32,
    version: u32,
    pub tip: String,
    pub image: Option<Arc<Icon>>,
    hidden: bool,
}

/// What an app sends. It is the same for 32-bit and 64-bit apps, so the handles are always 32 bits.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TrayMessage {
    pub signature: u32,
    pub message: u32,
    pub size: u32,
    pub window: u32,
    pub id: u32,
    pub flags: u32,
    pub callback: u32,
    pub icon: u32,
    pub tip: [u16; 128],
    pub state: u32,
    pub state_mask: u32,
    pub info: [u16; 256],
    pub version: u32,
    pub info_title: [u16; 64],
    pub info_flags: u32,
    pub guid: GUID,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct PackedEdgeData {
    size: u32,
    window: u32,
    callback: u32,
    edge: u32,
    bounds: RECT,
    param: i64,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct EdgeMessage {
    data: PackedEdgeData,
    message: u32,
    shared: HANDLE,
    process: u32,
}

type Shared = Arc<Mutex<Vec<TrayIcon>>>;

pub struct Tray {
    icons: Shared,
    window: Window,
}

struct Host {
    icons: Shared,
    window: HWND,
    class: HSTRING,
    changed: Box<dyn Fn()>,
}

thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });

impl Tray {
    /// Sends the message to the window whenever the icons change. A test gives another class name than the taskbar's, and
    /// then no app sends anything here.
    pub fn start(tell: Window, message: u32, test_class: Option<&str>) -> Self {
        let icons = Shared::default();
        let class = HSTRING::from(test_class.unwrap_or("Shell_TrayWnd"));
        let is_real = test_class.is_none();
        let (send, made) = channel();
        let shared = icons.clone();
        thread::spawn(move || unsafe {
            let changed = Box::new(move || {
                let _ = PostMessageW(tell.handle(), message, None, None);
            });
            let window = open(&class).expect("a window for the tray icons");
            HOST.with(|host| *host.borrow_mut() = Some(Host { icons: shared, window, class, changed }));
            let _ = send.send(Window(window.0 as isize));
            stay_in_front();
            SetTimer(window, 1, 1000, None);
            if is_real {
                // Asks running apps to send their icons again.
                let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), None, None);
            }
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).into() {
                DispatchMessageW(&message);
            }
        });
        Tray { icons, window: made.recv().expect("the tray's thread") }
    }

    pub fn visible(&self) -> Vec<TrayIcon> {
        self.icons.lock().unwrap().iter().filter(|icon| !icon.hidden && icon.image.is_some()).cloned().collect()
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = unsafe { PostMessageW(self.window.handle(), WM_CLOSE, None, None) };
    }
}

impl TrayIcon {
    /// Tells the app that its icon was clicked at this place.
    pub fn click(&self, right: bool, twice: bool, (x, y): (i32, i32)) {
        let send = |mouse: u32| {
            let (w, l) = if self.version >= 4 {
                ((y as usize & 0xFFFF) << 16 | (x as usize & 0xFFFF), (self.id as isize) << 16 | mouse as isize)
            } else {
                (self.id as usize, mouse as isize)
            };
            let _ = unsafe { SendNotifyMessageW(self.window.handle(), self.callback, WPARAM(w), LPARAM(l)) };
        };
        unsafe {
            let mut process = 0;
            GetWindowThreadProcessId(self.window.handle(), Some(&mut process));
            let _ = AllowSetForegroundWindow(process);
        }
        const SELECTED: u32 = WM_USER;
        if right {
            send(WM_RBUTTONDOWN);
            send(WM_RBUTTONUP);
            if self.version >= 3 {
                send(WM_CONTEXTMENU);
            }
        } else {
            send(if twice { WM_LBUTTONDBLCLK } else { WM_LBUTTONDOWN });
            send(WM_LBUTTONUP);
            if self.version >= 3 && !twice {
                send(SELECTED);
            }
        }
    }
}

unsafe fn open(class: &HSTRING) -> Result<HWND> {
    let module = GetModuleHandleW(None)?;
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(on_message),
        hInstance: module.into(),
        lpszClassName: PCWSTR(class.as_ptr()),
        ..Default::default()
    });
    CreateWindowExW(
        WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        class,
        None,
        WS_POPUP,
        0,
        0,
        0,
        0,
        None,
        None,
        module,
        None,
    )
}

/// The window's own handle, class and list. Nothing stays borrowed, because messages can come in at any time.
fn host() -> Option<(HWND, HSTRING, Shared)> {
    HOST.with(|host| host.borrow().as_ref().map(|host| (host.window, host.class.clone(), host.icons.clone())))
}

fn tell_change() {
    HOST.with(|host| {
        if let Some(host) = host.borrow().as_ref() {
            (host.changed)()
        }
    });
}

/// The real taskbar sometimes raises itself, and apps would then stop finding this window.
fn stay_in_front() {
    let Some((own, class, icons)) = host() else { return };
    unsafe {
        if FindWindowExW(None, None, &class, None).unwrap_or_default() != own {
            let _ = SetWindowPos(own, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
        }
    }
    let mut icons = icons.lock().unwrap();
    let before = icons.len();
    icons.retain(|icon| unsafe { IsWindow(icon.window.handle()) }.as_bool());
    if icons.len() < before {
        tell_change();
    }
}

fn real_taskbar(own: HWND, class: &HSTRING) -> Option<HWND> {
    if class != "Shell_TrayWnd" {
        return None; // The next one belongs to another test.
    }
    let mut found = HWND::default();
    loop {
        found = unsafe { FindWindowExW(None, found, class, None) }.ok()?;
        if found != own {
            return Some(found);
        }
    }
}

extern "system" fn on_message(window: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_TIMER => {
                stay_in_front();
                return LRESULT(0);
            }
            WM_CLOSE => {
                let _ = DestroyWindow(window);
                return LRESULT(0);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WM_COPYDATA | WM_COMMAND | WM_USER.. => (),
            _ => return DefWindowProcW(window, message, w, l),
        }
        if message == WM_COPYDATA {
            let copy = &*(l.0 as *const COPYDATASTRUCT);
            if copy.dwData == 0 && copy.cbData as usize == size_of::<EdgeMessage>() {
                return LRESULT(pass_on_edge_request((copy.lpData as *const EdgeMessage).read_unaligned()) as isize);
            }
            if copy.dwData == 1 && copy.cbData as usize >= size_of::<TrayMessage>() {
                read_icon(&(copy.lpData as *const TrayMessage).read_unaligned());
            }
        }
        match host().and_then(|(own, class, _)| real_taskbar(own, &class)) {
            Some(real) => SendMessageW(real, message, w, l),
            None => LRESULT(0),
        }
    }
}

/// Requests to reserve a screen edge arrive here too. The answer goes back through memory shared with this process only,
/// so the request is made again to the real taskbar and its answer copied back.
unsafe fn pass_on_edge_request(request: EdgeMessage) -> usize {
    let Some((own, ..)) = host() else { return 0 };
    let asked = request.data;
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: handle(asked.window),
        uCallbackMessage: asked.callback,
        uEdge: asked.edge,
        rc: asked.bounds,
        lParam: LPARAM(asked.param as isize),
    };
    let _ = SetWindowPos(own, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE);
    let result = SHAppBarMessage(request.message, &mut data);
    stay_in_front();
    if !request.shared.0.is_null() {
        copy_answer(&request, data.rc);
    }
    result
}

unsafe fn copy_answer(request: &EdgeMessage, bounds: RECT) {
    const LOCK_SHARED: usize = 8;
    const UNLOCK_SHARED: usize = 9;
    let Ok(library) = LoadLibraryW(w!("shlwapi.dll")) else { return };
    let find = |number: usize| GetProcAddress(library, PCSTR(number as *const u8));
    let (Some(lock), Some(unlock)) = (find(LOCK_SHARED), find(UNLOCK_SHARED)) else { return };
    let lock: extern "system" fn(HANDLE, u32) -> *mut c_void = std::mem::transmute(lock);
    let unlock: extern "system" fn(*mut c_void) -> BOOL = std::mem::transmute(unlock);
    let answer = lock(request.shared, request.process) as *mut PackedEdgeData;
    if !answer.is_null() {
        (&raw mut (*answer).bounds).write_unaligned(bounds);
        let _ = unlock(answer as _);
    }
}

fn handle(short: u32) -> HWND {
    HWND(short as i32 as isize as *mut c_void)
}

fn text(letters: &[u16]) -> String {
    let end = letters.iter().position(|letter| *letter == 0).unwrap_or(letters.len());
    String::from_utf16_lossy(&letters[..end])
}

/// Windows' own volume, network and battery icons. Its other ones, such as the one to remove hardware safely, are shown.
const IN_THE_DOCK: [&str; 3] = ["7820ae73-", "7820ae74-", "7820ae75-"];

fn read_icon(data: &TrayMessage) {
    if data.signature != SIGNATURE {
        return;
    }
    let has = |flag| data.flags & flag != 0;
    let key =
        if has(HAS_GUID) { format!("{:?}", data.guid).to_lowercase() } else { format!("{}:{}", data.window, data.id) };
    if IN_THE_DOCK.iter().any(|own| key.starts_with(own)) {
        return;
    }
    let Some((.., icons)) = host() else { return };
    let mut icons = icons.lock().unwrap();
    let known = icons.iter().position(|icon| icon.key == key);
    match (data.message, known) {
        (DELETE, Some(i)) => {
            icons.remove(i);
        }
        (SET_VERSION, Some(i)) => icons[i].version = data.version,
        (ADD | MODIFY, _) => {
            let i = known.unwrap_or_else(|| {
                icons.push(TrayIcon {
                    key,
                    window: Window(0),
                    id: 0,
                    callback: 0,
                    version: 0,
                    tip: String::new(),
                    image: None,
                    hidden: false,
                });
                icons.len() - 1
            });
            let icon = &mut icons[i];
            (icon.window, icon.id) = (Window(handle(data.window).0 as isize), data.id);
            if has(HAS_CALLBACK) {
                icon.callback = data.callback;
            }
            if has(HAS_ICON) {
                icon.image = icon::copy(HICON(handle(data.icon).0)).map(Arc::new).or(icon.image.take());
            }
            if has(HAS_TIP) {
                icon.tip = text(&data.tip);
            }
            if has(HAS_STATE) && data.state_mask & 1 != 0 {
                icon.hidden = data.state & 1 != 0;
            }
        }
        _ => return,
    }
    drop(icons);
    tell_change();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_have_the_size_that_windows_uses() {
        assert_eq!((size_of::<TrayMessage>(), size_of::<EdgeMessage>()), (960, 64));
    }
}
