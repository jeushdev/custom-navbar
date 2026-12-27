//! The open windows of apps: which there are, what they are called and which app they belong to.
use crate::icon::{self, Icon};
use std::ffi::c_void;
use windows::core::PWSTR;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;

/// A window's handle. Unlike Windows' own type, other threads may have it too.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct Window(pub isize);

impl Window {
    pub fn handle(self) -> HWND {
        HWND(self.0 as *mut c_void)
    }

    pub fn foreground() -> Self {
        Window(unsafe { GetForegroundWindow() }.0 as isize)
    }

    pub fn title(self) -> String {
        let mut text = [0u16; 256];
        let length = unsafe { GetWindowTextW(self.handle(), &mut text) } as usize;
        String::from_utf16_lossy(&text[..length]).trim().to_string()
    }

    /// Whether Windows would show it in the taskbar.
    pub fn is_app(self) -> bool {
        unsafe {
            if !IsWindowVisible(self.handle()).as_bool() {
                return false;
            }
            let style = WINDOW_EX_STYLE(GetWindowLongPtrW(self.handle(), GWL_EXSTYLE) as u32);
            let is_owned = GetWindow(self.handle(), GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
            if !style.contains(WS_EX_APPWINDOW)
                && (style.contains(WS_EX_TOOLWINDOW) || style.contains(WS_EX_NOACTIVATE) || is_owned)
            {
                return false;
            }
            // Suspended Store apps and windows on other desktops stay "visible" but are cloaked.
            self.attribute::<u32>(DWMWA_CLOAKED).is_none_or(|cloaked| cloaked == 0)
        }
    }

    pub fn is_desktop(self) -> bool {
        matches!(self.class().as_str(), "Progman" | "WorkerW")
    }

    pub fn class(self) -> String {
        let mut name = [0u16; 64];
        let length = unsafe { GetClassNameW(self.handle(), &mut name) } as usize;
        String::from_utf16_lossy(&name[..length])
    }

    /// The number of the process it belongs to.
    pub fn process(self) -> u32 {
        let mut id = 0;
        unsafe { GetWindowThreadProcessId(self.handle(), Some(&mut id)) };
        id
    }

    pub fn attribute<T: Default>(self, which: DWMWINDOWATTRIBUTE) -> Option<T> {
        let mut value = T::default();
        unsafe { DwmGetWindowAttribute(self.handle(), which, &mut value as *mut T as _, size_of::<T>() as u32) }
            .ok()?;
        Some(value)
    }

    pub fn process_path(self) -> Option<String> {
        self.with_process(|process| unsafe {
            let mut path = [0u16; 1024];
            let mut length = path.len() as u32;
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).ok()?;
            Some(String::from_utf16_lossy(&path[..length as usize]))
        })
    }

    /// The ID Windows groups this window by: set on the window itself, or by the app's Store package.
    pub fn app_id(self) -> Option<String> {
        let own = unsafe {
            SHGetPropertyStoreForWindow::<_, IPropertyStore>(self.handle())
                .and_then(|store| store.GetValue(&PKEY_AppUserModel_ID))
        };
        if let Some(id) = own.ok().map(|value| value.to_string()).filter(|id| !id.is_empty()) {
            return Some(id);
        }
        self.with_process(|process| unsafe {
            let mut id = [0u16; 256];
            let mut length = id.len() as u32;
            let found = GetApplicationUserModelId(process, &mut length, PWSTR(id.as_mut_ptr())) == ERROR_SUCCESS;
            found.then(|| String::from_utf16_lossy(&id[..(length as usize).saturating_sub(1)]))
        })
    }

    fn with_process<T>(self, read: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
        unsafe {
            let mut id = 0;
            GetWindowThreadProcessId(self.handle(), Some(&mut id));
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
            let result = read(process);
            let _ = CloseHandle(process);
            result
        }
    }

    /// Brings it to the front, also if it was minimized.
    pub fn bring_up(self) {
        unsafe {
            if self.is_minimized() {
                let _ = ShowWindowAsync(self.handle(), SW_RESTORE);
            }
            let _ = SetForegroundWindow(self.handle());
        }
    }

    pub fn is_minimized(self) -> bool {
        unsafe { IsIconic(self.handle()) }.as_bool()
    }

    pub fn minimize(self) {
        let _ = unsafe { ShowWindowAsync(self.handle(), SW_MINIMIZE) };
    }

    /// Asks it to close. It can still ask about unsaved work.
    pub fn close(self) {
        let _ = unsafe { PostMessageW(self.handle(), WM_CLOSE, None, None) };
    }

    /// The icon the window itself has: the big one, the small one of its class, or its small one.
    pub fn icon(self) -> Option<Icon> {
        const SMALL_FROM_CLASS: usize = 2;
        let asked = [ICON_BIG as usize, SMALL_FROM_CLASS, ICON_SMALL as usize].into_iter().map(|size| {
            let mut answer = 0;
            unsafe {
                SendMessageTimeoutW(
                    self.handle(),
                    WM_GETICON,
                    WPARAM(size),
                    LPARAM(0),
                    SMTO_ABORTIFHUNG,
                    100,
                    Some(&mut answer),
                )
            };
            answer
        });
        let of_class =
            [GCLP_HICON, GCLP_HICONSM].into_iter().map(|which| unsafe { GetClassLongPtrW(self.handle(), which) });
        let found = asked.chain(of_class).find(|icon| *icon != 0)?;
        icon::copy(HICON(found as *mut c_void))
    }
}

/// Calls back for each window on the screen, from the top down, until told to stop.
fn each(mut visit: impl FnMut(Window) -> bool) {
    unsafe extern "system" fn next(window: HWND, visit: LPARAM) -> BOOL {
        let visit = &mut *(visit.0 as *mut &mut dyn FnMut(Window) -> bool);
        visit(Window(window.0 as isize)).into()
    }
    let mut visit: &mut dyn FnMut(Window) -> bool = &mut visit;
    let _ = unsafe { EnumWindows(Some(next), LPARAM(&mut visit as *mut _ as isize)) };
    // Stopping early counts as an error.
}

pub fn windows_of_class(class: &str) -> Vec<Window> {
    let mut found = vec![];
    each(|window| {
        if window.class() == class {
            found.push(window);
        }
        true
    });
    found
}

pub fn app_windows() -> Vec<Window> {
    let mut found = vec![];
    each(|window| {
        if window.is_app() {
            found.push(window);
        }
        true
    });
    found
}

/// The highest window on the screen that is one of these.
pub fn highest(is_one: impl Fn(Window) -> bool) -> Option<Window> {
    let mut found = None;
    each(|window| {
        if unsafe { IsWindowVisible(window.handle()) }.as_bool() && is_one(window) {
            found = Some(window);
        }
        found.is_none()
    });
    found
}

impl Window {
    /// The whole screen that most of it is on.
    pub fn screen(self) -> RECT {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = unsafe { GetMonitorInfoW(MonitorFromWindow(self.handle(), MONITOR_DEFAULTTOPRIMARY), &mut info) };
        info.rcMonitor
    }
}

/// Whether any app window reaches into this part of the screen. "Show desktop" lifts the desktop above the apps, so the
/// search goes from the top down and ends there.
pub fn is_covered(place: RECT) -> bool {
    let mut covered = false;
    each(|window| {
        if !unsafe { IsWindowVisible(window.handle()) }.as_bool() || unsafe { IsIconic(window.handle()) }.as_bool() {
            return true;
        }
        let is_app = window.is_app();
        if !is_app && !window.is_desktop() {
            return true;
        }
        // Without the invisible border that Windows adds for resizing.
        let Some(r) = window.attribute::<RECT>(DWMWA_EXTENDED_FRAME_BOUNDS) else { return true };
        if r.left >= place.right || r.right <= place.left || r.top >= place.bottom || r.bottom <= place.top {
            return true;
        }
        covered = is_app;
        false
    });
    covered
}
