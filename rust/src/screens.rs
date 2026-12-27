//! The screens of this PC, and which one the dock is on.
use windows::Win32::Foundation::{BOOL, LPARAM, RECT, TRUE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

type Area = (i32, i32, i32, i32);

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// What Windows calls it.
    pub name: String,
    pub is_main: bool,
    pub whole: Area,
    /// The part without a visible taskbar.
    pub free: Area,
    pub scale: f32,
}

pub fn all() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
        let all = &mut *(all.0 as *mut Vec<Screen>);
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, &mut info as *mut _ as _).as_bool() {
            let (mut dpi, mut dpi_y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
            let sides = |r: RECT| (r.left, r.top, r.right, r.bottom);
            let name = info.szDevice.iter().take_while(|unit| **unit != 0).copied().collect::<Vec<_>>();
            all.push(Screen {
                name: String::from_utf16_lossy(&name),
                is_main: info.monitorInfo.dwFlags & 1 != 0, // MONITORINFOF_PRIMARY
                whole: sides(info.monitorInfo.rcMonitor),
                free: sides(info.monitorInfo.rcWork),
                scale: dpi as f32 / 96.0,
            });
        }
        TRUE
    }
    let mut all: Vec<Screen> = vec![];
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut all as *mut _ as isize)) };
    all
}

/// The chosen screen, or the main one while that is not connected.
pub fn pick(all: &[Screen], chosen: Option<&str>) -> Option<Screen> {
    let is_chosen = |screen: &&Screen| chosen == Some(screen.name.as_str());
    all.iter().find(is_chosen).or(all.iter().find(|screen| screen.is_main)).cloned()
}

pub fn contains((left, top, right, bottom): Area, (x, y): (i32, i32)) -> bool {
    (left..right).contains(&x) && (top..bottom).contains(&y)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn goes_back_to_the_main_screen_while_the_chosen_one_is_gone() {
        let screen = |name: &str, is_main| Screen {
            name: name.into(),
            is_main,
            whole: (0, 0, 1, 1),
            free: (0, 0, 1, 1),
            scale: 1.0,
        };
        let both = [screen("a", false), screen("b", true)];
        let name = |all: &[Screen], chosen| pick(all, chosen).map(|screen| screen.name);
        assert_eq!(name(&both, None).as_deref(), Some("b"));
        assert_eq!(name(&both, Some("a")).as_deref(), Some("a"));
        assert_eq!(name(&both[1..], Some("a")).as_deref(), Some("b"));
        assert_eq!(name(&[], None), None);
    }
}
