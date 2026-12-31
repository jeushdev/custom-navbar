//! What someone sees and can pass on when something goes wrong: a plain message instead of nothing at all, and a short log
//! that stays on this PC.
use crate::usage::{now, written};
use crate::{registry, settings};
use std::io::Write;
use std::path::Path;
use windows::core::{w, HSTRING};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONINFORMATION, MB_SETFOREGROUND};

/// Beside the settings.
pub const LOG: &str = "problems.log";
/// A longer log starts over.
const LARGEST_LOG: u64 = 50_000;
/// The first build of Windows 11. Older ones can't draw the glass.
const WINDOWS_11: u32 = 22_000;

/// The number of this Windows, such as 26100.
fn build() -> Option<u32> {
    registry::of_windows("CurrentBuildNumber")?.parse().ok()
}

/// Whether the dock can run here. Else it says why not. A Windows that doesn't tell its number gets the benefit of the doubt.
pub fn is_windows_new_enough() -> bool {
    let is_new = is_new_enough(build());
    if !is_new {
        tell("Dockcraft needs Windows 11, and this PC has an older Windows. Nothing was changed.");
    }
    is_new
}

fn is_new_enough(build: Option<u32>) -> bool {
    build.is_none_or(|build| build >= WINDOWS_11)
}

/// Shows a message and waits until it is closed.
pub fn tell(text: &str) {
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Dockcraft"), MB_ICONINFORMATION | MB_SETFOREGROUND) };
}

/// Writes down where the program broke off, from now on.
pub fn note_crashes(file: std::path::PathBuf) {
    std::panic::set_hook(Box::new(move |panic| note(&file, &panic.to_string())));
}

/// Adds a line to the log with the time and the versions.
pub fn note(file: &Path, problem: &str) {
    let is_long = std::fs::metadata(file).is_ok_and(|data| data.len() > LARGEST_LOG);
    let mut how = std::fs::OpenOptions::new();
    let log = if is_long { how.write(true).truncate(true) } else { how.append(true) }.create(true).open(file);
    let Ok(mut log) = log else { return }; // Without a folder or room, there is no log.
    let windows = build().map_or("?".into(), |build| build.to_string());
    let line = problem.replace(['\r', '\n'], " ");
    let _ = writeln!(log, "{} Dockcraft {} Windows {windows}: {line}", written(now()), env!("CARGO_PKG_VERSION"));
}

/// Where the log of a dock in use is.
pub fn usual_log() -> std::path::PathBuf {
    settings::folder().join(LOG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_windows_11() {
        assert!(build().is_some_and(|build| build > 10_000));
        assert!(is_new_enough(Some(22_000)) && is_new_enough(Some(26_200)) && is_new_enough(None));
        assert!(!is_new_enough(Some(19_045)), "the last Windows 10");
    }

    #[test]
    fn the_log_has_one_line_for_each_problem_and_stays_short() {
        let file = std::env::temp_dir().join(format!("dockcraft-log-{}.log", std::process::id()));
        let _ = std::fs::remove_file(&file);
        note(&file, "first\nwith two lines");
        note(&file, "second");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.lines().count() == 2 && text.contains("first with two lines"), "{text}");
        std::fs::write(&file, "x".repeat(LARGEST_LOG as usize + 1)).unwrap();
        note(&file, "third");
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.lines().count() == 1 && text.contains("third"), "{text}");
        std::fs::remove_file(file).unwrap();
    }
}
