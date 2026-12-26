//! Windows' own popup menus, in dark.
use crate::scene::DockEdge;
use windows::core::{w, HSTRING, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Entry<T> {
    Line,
    Do { text: String, checked: bool, action: T },
}

impl<T> Entry<T> {
    pub fn new(text: impl Into<String>, action: T) -> Self {
        Entry::Do { text: text.into(), checked: false, action }
    }

    pub fn checked(text: &str, checked: bool, action: T) -> Self {
        Entry::Do { text: text.into(), checked, action }
    }
}

/// Lets this program's menus be dark. Windows has no official way, so without this one they are just light.
pub fn allow_dark() {
    unsafe {
        let Ok(theme) = LoadLibraryW(w!("uxtheme.dll")) else { return };
        const SET_PREFERRED_APP_MODE: usize = 135;
        const FORCE_DARK: i32 = 2;
        if let Some(set) = GetProcAddress(theme, PCSTR(SET_PREFERRED_APP_MODE as *const u8)) {
            let set: extern "system" fn(i32) -> i32 = std::mem::transmute(set);
            set(FORCE_DARK);
        }
    }
}

/// Opens a menu beside this place, away from the dock's edge, and waits for a choice. Messages go on being handled
/// meanwhile, so nothing of the dock may be borrowed.
pub fn choose<T>(owner: HWND, place: RECT, edge: DockEdge, entries: Vec<Entry<T>>) -> Option<T> {
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for (i, entry) in entries.iter().enumerate() {
            let _ = match entry {
                Entry::Line => AppendMenuW(menu, MF_SEPARATOR, 0, None),
                Entry::Do { text, checked, .. } => {
                    let flags = MF_STRING | if *checked { MF_CHECKED } else { MF_UNCHECKED };
                    AppendMenuW(menu, flags, i + 1, &HSTRING::from(text.replace('&', "&&"))) // Else it underlines a letter.
                }
            };
        }
        let _ = SetForegroundWindow(owner); // Without focus, the menu would not notice a click elsewhere.
        let (x, y, align) = match edge {
            DockEdge::Bottom => (place.left, place.top, TPM_LEFTALIGN | TPM_BOTTOMALIGN),
            DockEdge::Top => (place.left, place.bottom, TPM_LEFTALIGN | TPM_TOPALIGN),
            DockEdge::Left => (place.right, place.top, TPM_LEFTALIGN | TPM_TOPALIGN),
            DockEdge::Right => (place.left, place.top, TPM_RIGHTALIGN | TPM_TOPALIGN),
        };
        let chosen = TrackPopupMenuEx(menu, (align | TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0, x, y, owner, None).0 as usize;
        let _ = DestroyMenu(menu);
        match entries.into_iter().nth(chosen.checked_sub(1)?)? {
            Entry::Do { action, .. } => Some(action),
            Entry::Line => None,
        }
    }
}
