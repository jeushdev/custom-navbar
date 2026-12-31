//! The file that people download. It has the whole dock in it and asks once before it installs.
//! For tests: --area left,top,right,bottom  --places folder  installs into that folder only and starts nothing.
#![windows_subsystem = "windows"]
use dockcraft::install::Places;
use dockcraft::{dock, install_window, problems};
use windows::core::Result;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::HiDpi::*;

static PROGRAM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dockcraft.exe"));

fn main() -> Result<()> {
    assert!(!PROGRAM.is_empty(), "build it with build.ps1");
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let option = |name: &str| std::env::args().skip_while(|a| a != name).nth(1);
    let pretended = option("--places").map(|folder| Places::pretended(folder.as_ref()));
    let is_test = pretended.is_some();
    if !is_test && !problems::is_windows_new_enough() {
        return Ok(());
    }
    let sides: Vec<i32> =
        option("--area").unwrap_or_default().split(',').filter_map(|side| side.parse().ok()).collect();
    let area = <[i32; 4]>::try_from(sides)
        .map_or_else(|_| dock::free_area(), |[left, top, right, bottom]| (left, top, right, bottom));
    install_window::run(
        install_window::Job::Install(PROGRAM),
        pretended.unwrap_or_else(Places::usual),
        dock::rect(area),
        dock::scale_at(area),
        is_test,
    )
    .inspect_err(|problem| {
        if !is_test {
            problems::tell(&format!("The installer could not open its window: {}", problem.message()));
        }
    })
}
