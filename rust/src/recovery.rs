//! Brings the dock back after it failed. Drawing fails when the graphics driver is updated, for example, and that can take
//! a while, so each new dock waits longer than the one before. After too many failures in a row the Windows taskbar stays.
use crate::problems;
use std::ffi::OsString;
use std::process::Command;
use std::time::Duration;

/// Given to a dock that takes the place of one that failed, with the number of failures in a row.
pub const RESTARTED: &str = "--restarted";
/// Before each new dock, in seconds.
const WAITS: [u64; 4] = [0, 2, 10, 30];
/// A dock that lived this long had started well.
const GOOD_START: Duration = Duration::from_secs(30);

/// How long a dock with these arguments waits before it opens. A test does not wait for long.
pub fn wait(arguments: &[OsString], is_test: bool) -> Duration {
    let seconds = failures(arguments).checked_sub(1).and_then(|i| WAITS.get(i)).copied().unwrap_or(0);
    if is_test {
        Duration::from_millis(seconds * 10)
    } else {
        Duration::from_secs(seconds)
    }
}

/// Starts a new dock in place of one with these arguments. If too many have failed, it says so.
pub fn start_another(arguments: &[OsString], lived: Duration) {
    if let (Some(arguments), Ok(program)) = (next(arguments, lived), std::env::current_exe()) {
        let _ = Command::new(program).args(arguments).spawn();
    } else if !arguments.iter().any(|argument| argument == "--area") {
        problems::tell(&format!(
            "Dockcraft could not start, so Windows keeps its own taskbar.\n\nWhat went wrong is in this file:\n{}\n\nYou can report it at {}/issues",
            problems::usual_log().display(),
            env!("CARGO_PKG_REPOSITORY"),
        ));
    }
}

/// Whether a process that ended with this code crashed. One that was ended by a person or by Windows did not.
pub fn is_crash(code: u32) -> bool {
    const ENDED_BY_A_PROGRAM: u32 = u32::MAX;
    const DRAWING: u32 = 0x87A;
    (code >= 0x8000_0000 && code != ENDED_BY_A_PROGRAM) || code == DRAWING
}

fn failures(arguments: &[OsString]) -> usize {
    let number = arguments.iter().skip_while(|argument| *argument != RESTARTED).nth(1);
    number.and_then(|number| number.to_str()?.parse().ok()).unwrap_or(0)
}

fn next(arguments: &[OsString], lived: Duration) -> Option<Vec<OsString>> {
    let failures = if lived > GOOD_START { 1 } else { failures(arguments) + 1 };
    if failures > WAITS.len() {
        return None;
    }
    let mut next = arguments.to_vec();
    if let Some(at) = next.iter().position(|argument| argument == RESTARTED) {
        next.drain(at..(at + 2).min(next.len()));
    }
    next.extend([RESTARTED.into(), failures.to_string().into()]);
    Some(next)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tries_a_few_times_and_starts_counting_again_after_a_good_start() {
        let mut arguments: Vec<OsString> = vec!["--edge".into(), "1".into()];
        let mut waits = vec![];
        while let Some(next) = next(&arguments, Duration::from_secs(1)) {
            waits.push(wait(&next, false).as_secs());
            arguments = next;
        }
        assert_eq!(waits, WAITS);
        assert_eq!(arguments, ["--edge", "1", RESTARTED, "4"]);
        assert_eq!(next(&arguments, Duration::from_secs(60)).unwrap(), ["--edge", "1", RESTARTED, "1"]);
    }

    #[test]
    fn only_a_crash_brings_it_back() {
        assert!([0xC000_0409, 0xC000_0005, 0x87A].into_iter().all(is_crash));
        // Closed, ended in Task Manager, ended by PowerShell, and signed out.
        assert!(![0, 1, u32::MAX, 0x4001_0004].into_iter().any(is_crash));
    }
}
