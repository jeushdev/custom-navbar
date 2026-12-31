//! The few values that the dock keeps in the person's own part of the registry, and the version of Windows.
use windows::core::{Result, HSTRING};
use windows::Win32::System::Registry::*;

pub fn read(key: &str, name: &str) -> Option<String> {
    read_in(HKEY_CURRENT_USER, key, name)
}

/// What Windows says about itself.
pub fn of_windows(name: &str) -> Option<String> {
    read_in(HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", name)
}

fn read_in(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut text = [0u16; 2048];
    let mut size = size_of_val(&text) as u32;
    unsafe {
        RegGetValueW(
            root,
            &HSTRING::from(key),
            &HSTRING::from(name),
            RRF_RT_REG_SZ,
            None,
            Some(text.as_mut_ptr() as _),
            Some(&mut size),
        )
    }
    .ok()
    .ok()?;
    Some(String::from_utf16_lossy(&text[..(size as usize / 2).saturating_sub(1)]))
}

pub fn write(key: &str, name: &str, text: &str) -> Result<()> {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_SZ.0,
            Some(wide.as_ptr() as _),
            wide.len() as u32 * 2,
        )
    }
    .ok()
}

pub fn write_number(key: &str, name: &str, number: u32) -> Result<()> {
    unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &HSTRING::from(key),
            &HSTRING::from(name),
            REG_DWORD.0,
            Some(&number as *const _ as _),
            4,
        )
    }
    .ok()
}

/// Nothing happens if it isn't there.
pub fn remove(key: &str, name: &str) {
    let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(name)) };
}

/// With everything in it.
pub fn remove_key(key: &str) {
    let _ = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &HSTRING::from(key)) };
}
