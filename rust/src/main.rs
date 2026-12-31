//! --claude-statusline [next command]  saves the plan usage that Claude Code sends, instead of showing a dock
//! --uninstall                         asks whether to remove the installed dock
//! --guard process                     waits for that dock to end and brings the taskbar back
//! For tests: --settings file  --area left,top,right,bottom  --edge 0 to 3  --scene 0 to 2
//! With an area, the dock stays there and leaves the mouse, the taskbar and other programs alone.
#![windows_subsystem = "windows"]
use dockcraft::dock::{self, Options};
use dockcraft::install::Places;
use dockcraft::install_window::{self, Job};
use dockcraft::settings::{self, Settings};
use dockcraft::{problems, recovery, taskbar, usage};
use windows::core::{w, Result};
use windows::Win32::Foundation::{WAIT_ABANDONED, WAIT_OBJECT_0};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
use windows::Win32::UI::HiDpi::*;

fn main() -> Result<()> {
    if has("--claude-statusline") {
        usage::save_from_status_line(
            option("--claude-statusline").as_deref(),
            &settings::folder().join("claude-usage.json"),
        );
        return Ok(());
    }
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let test_area = option("--area").and_then(|text| {
        let sides: Vec<i32> = text.split(',').filter_map(|side| side.parse().ok()).collect();
        <[i32; 4]>::try_from(sides).ok().map(|[left, top, right, bottom]| (left, top, right, bottom))
    });
    if has("--uninstall") {
        // A test gives the folder that it installed to.
        let places = option("--places").map_or_else(Places::usual, |folder| Places::pretended(folder.as_ref()));
        let area = dock::rect(test_area.unwrap_or_else(dock::free_area));
        return install_window::run(
            Job::Remove,
            places,
            area,
            dock::scale_at((area.left, area.top, area.right, area.bottom)),
            test_area.is_some(),
        );
    }
    let usual = if test_area.is_some() { std::env::temp_dir().join("dockcraft-test") } else { settings::folder() };
    let settings_file = option("--settings").map_or_else(|| usual.join("settings.json"), Into::into);
    if let Some(dock) = option("--guard").and_then(|id| id.parse().ok()) {
        taskbar::guard(dock, &settings_file, has("--test"));
        return Ok(());
    }
    if test_area.is_none() {
        if !problems::is_windows_new_enough() {
            return Ok(());
        }
        problems::note_crashes(problems::usual_log());
    }
    // Two docks would fight over the taskbar and the keys. The C# dock has this name too. It is held until the end.
    let _only_one = if test_area.is_none() {
        let wait = if has(recovery::RESTARTED) { 10_000 } else { 0 }; // Until the one that failed has ended.
        let mutex = unsafe { CreateMutexW(None, false, w!("CustomDock.SingleInstance"))? };
        let answer = unsafe { WaitForSingleObject(mutex, wait) };
        if answer != WAIT_OBJECT_0 && answer != WAIT_ABANDONED {
            dock::call_running(); // Else opening it again would seem to do nothing.
            return Ok(());
        }
        Some(mutex)
    } else {
        None
    };
    if test_area.is_none() && !has("--settings") {
        settings::take_over();
    }
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    std::thread::sleep(recovery::wait(&arguments, test_area.is_some()));
    let is_new = !settings_file.exists();
    let mut settings = if is_new {
        Settings::for_new_person(settings_file.with_file_name("claude-usage.json").exists())
    } else {
        Settings::load(&settings_file)
    };
    settings.edge = choice("--edge").unwrap_or(settings.edge);
    settings.scene = choice("--scene").unwrap_or(settings.scene);
    let start = std::time::Instant::now();
    // Right after signing in, Windows may not be ready to draw yet.
    dock::run(Options { settings, settings_file, test_area, is_new }).inspect_err(|problem| {
        if test_area.is_none() {
            problems::note(&problems::usual_log(), &format!("the dock could not start: {problem}"));
        }
        recovery::start_another(&arguments, start.elapsed())
    })
}

fn has(name: &str) -> bool {
    std::env::args().any(|a| a == name)
}

fn option(name: &str) -> Option<String> {
    std::env::args().skip_while(|a| a != name).nth(1)
}

fn choice<T: serde::de::DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_str(&option(name)?).ok()
}
