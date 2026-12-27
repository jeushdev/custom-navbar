//! The keyboard languages the person has set up, and switching between them.
use crate::windows_list::Window;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Globalization::{GetLocaleInfoEx, LCIDToLocaleName, LOCALE_SLOCALIZEDDISPLAYNAME};
use windows::Win32::System::Registry::{RegGetValueW, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyboardLayout, GetKeyboardLayoutList, HKL};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW, WM_INPUTLANGCHANGEREQUEST};

/// A language with its keys. Windows calls it by this number.
#[derive(Clone, Debug, PartialEq)]
pub struct Language {
    pub name: String,
    pub number: isize,
}

fn numbers() -> Vec<isize> {
    unsafe {
        let mut found = vec![HKL::default(); GetKeyboardLayoutList(None).max(0) as usize];
        let count = GetKeyboardLayoutList(Some(&mut found)).max(0) as usize;
        found.iter().take(count).map(|layout| layout.0 as isize).collect()
    }
}

pub fn has_several() -> bool {
    unsafe { GetKeyboardLayoutList(None) > 1 }
}

pub fn all() -> Vec<Language> {
    let numbers = numbers();
    let names: Vec<String> = numbers.iter().map(|number| language_name(*number as u32 & 0xFFFF)).collect();
    numbers
        .iter()
        .zip(&names)
        .map(|(number, name)| {
            let is_only = names.iter().filter(|other| *other == name).count() == 1;
            let keys = if is_only { None } else { keys_name(*number as u32 >> 16) };
            Language { name: keys.map_or_else(|| name.clone(), |keys| format!("{name}, {keys}")), number: *number }
        })
        .collect()
}

/// The one that this window types with.
pub fn of(window: Window) -> isize {
    unsafe { GetKeyboardLayout(GetWindowThreadProcessId(window.handle(), None)).0 as isize }
}

/// Asks the window to go on in this language, as the taskbar does.
pub fn switch(window: Window, number: isize) {
    window.bring_up();
    let _ = unsafe { PostMessageW(window.handle(), WM_INPUTLANGCHANGEREQUEST, WPARAM(0), LPARAM(number)) };
}

fn language_name(language: u32) -> String {
    let (mut short, mut name) = ([0u16; 85], [0u16; 200]);
    unsafe {
        LCIDToLocaleName(language, Some(&mut short), 0);
        let length = GetLocaleInfoEx(PCWSTR(short.as_ptr()), LOCALE_SLOCALIZEDDISPLAYNAME, Some(&mut name));
        String::from_utf16_lossy(&name[..(length as usize).saturating_sub(1)])
    }
}

/// None for the few that Windows numbers in another way.
fn keys_name(keys: u32) -> Option<String> {
    let path = HSTRING::from(format!(r"SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{keys:08x}"));
    let mut name = [0u16; 200];
    let mut size = size_of_val(&name) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &path,
            &HSTRING::from("Layout Text"),
            RRF_RT_REG_SZ,
            None,
            Some(name.as_mut_ptr() as _),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(String::from_utf16_lossy(&name[..(size as usize / 2).saturating_sub(1)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_languages_and_keys() {
        assert!(!language_name(0x409).is_empty() && language_name(0x409) != language_name(0x407));
        assert_eq!(keys_name(0x409).as_deref(), Some("US"));
        assert_eq!(keys_name(0xF123), None);
        assert_eq!(all().len(), numbers().len());
    }
}
