//! Windows' own popup menus, in dark.
use crate::scene::DockEdge;
use windows::core::{w, HSTRING, PCSTR};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::UI::WindowsAndMessaging::*;

pub enum Entry<T> {
    Line,
    Do {
        text: String,
        checked: bool,
        action: T,
    },
    /// Opens more entries beside it.
    More(String, Vec<Entry<T>>),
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
        let mut actions = vec![];
        let menu = fill(entries, &mut actions)?;
        let _ = SetForegroundWindow(owner); // Without focus, the menu would not notice a click elsewhere.
        let (x, y, align) = match edge {
            DockEdge::Bottom => (place.left, place.top, TPM_LEFTALIGN | TPM_BOTTOMALIGN),
            DockEdge::Top => (place.left, place.bottom, TPM_LEFTALIGN | TPM_TOPALIGN),
            DockEdge::Left => (place.right, place.top, TPM_LEFTALIGN | TPM_TOPALIGN),
            DockEdge::Right => (place.left, place.top, TPM_RIGHTALIGN | TPM_TOPALIGN),
        };
        let chosen =
            TrackPopupMenuEx(menu, (align | TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0, x, y, owner, None).0
                as usize;
        let _ = DestroyMenu(menu);
        actions.into_iter().nth(chosen.checked_sub(1)?)
    }
}

/// Makes Windows' menu, with the entries numbered from 1 in the order of the actions.
unsafe fn fill<T>(entries: Vec<Entry<T>>, actions: &mut Vec<T>) -> Option<HMENU> {
    let menu = CreatePopupMenu().ok()?;
    let shown = |text: String| HSTRING::from(text.replace('&', "&&")); // Else it underlines a letter.
    for entry in entries {
        let _ = match entry {
            Entry::Line => AppendMenuW(menu, MF_SEPARATOR, 0, None),
            Entry::Do { text, checked, action } => {
                actions.push(action);
                AppendMenuW(
                    menu,
                    MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                    actions.len(),
                    &shown(text),
                )
            }
            Entry::More(text, entries) => {
                let Some(more) = fill(entries, actions) else { continue };
                AppendMenuW(menu, MF_POPUP, more.0 as usize, &shown(text)) // Closing the menu closes this one too.
            }
        };
    }
    Some(menu)
}

/// What a test chooses, counted from the top. Lines and the titles of submenus count too, and the entries of a submenu
/// come after its title.
pub fn pick<T>(entries: Vec<Entry<T>>, mut index: usize) -> Option<T> {
    fn walk<T>(entries: Vec<Entry<T>>, index: &mut usize) -> Option<Option<T>> {
        for entry in entries {
            let found = *index == 0;
            *index = index.wrapping_sub(1);
            match entry {
                Entry::Do { action, .. } if found => return Some(Some(action)),
                _ if found => return Some(None),
                Entry::More(_, entries) => {
                    if let Some(chosen) = walk(entries, index) {
                        return Some(chosen);
                    }
                }
                _ => (),
            }
        }
        None
    }
    walk(entries, &mut index).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_from_submenus() {
        let entries = || {
            vec![Entry::new("a", 1), Entry::More("b".into(), vec![Entry::Line, Entry::new("c", 2)]), Entry::new("d", 3)]
        };
        let picked: Vec<_> = (0..6).map(|i| pick(entries(), i)).collect();
        assert_eq!(picked, [Some(1), None, None, Some(2), Some(3), None]);
    }
}
