//! For tests: --settings file  --area left,top,right,bottom  --edge 0 to 3  --scene 0 to 2
//! With an area, the dock stays there and leaves the mouse, the taskbar and other programs alone.
#![windows_subsystem = "windows"]
use dockcraft::dock::{self, Options};
use dockcraft::settings::{self, Settings};
use windows::core::Result;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::*;

fn main() -> Result<()> {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let test_area = option("--area").and_then(|text| {
        let sides: Vec<i32> = text.split(',').filter_map(|side| side.parse().ok()).collect();
        <[i32; 4]>::try_from(sides).ok().map(|[left, top, right, bottom]| (left, top, right, bottom))
    });
    let usual = if test_area.is_some() { std::env::temp_dir().join("dockcraft-test") } else { settings::folder() };
    let settings_file = option("--settings").map_or_else(|| usual.join("settings.json"), Into::into);
    let mut settings = Settings::load(&settings_file);
    settings.edge = choice("--edge").unwrap_or(settings.edge);
    settings.scene = choice("--scene").unwrap_or(settings.scene);
    dock::run(Options { settings, settings_file, test_area })
}

fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

fn choice<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&option(name)?).ok()
}
