//! Claude Code sends plan usage to its status line command, which saves the last reading in a file.
use serde::{Deserialize, Serialize};
use crate::watch::local_time;
use serde_json::Value;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Command, Stdio};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub used_percent: f64,
    /// In seconds since 1970, in UTC.
    pub resets_at: i64,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Saved {
    used_percent: f64,
    resets_at: String,
}

/// The last reading, if its limit has not been reset since.
pub fn read(file: &Path) -> Option<Usage> {
    parse(&std::fs::read(file).ok()?).filter(|usage| usage.resets_at > now())
}

fn parse(text: &[u8]) -> Option<Usage> {
    let saved: Saved = serde_json::from_slice(text).ok()?;
    Some(Usage { used_percent: saved.used_percent, resets_at: seconds(&saved.resets_at)? })
}

/// Claude Code allows one status line command, so this also runs the one that was there before, if given.
pub fn save_from_status_line(next: Option<&str>, file: &Path) {
    let mut text = vec![];
    let _ = std::io::stdin().read_to_end(&mut text);
    if let Some(next) = next {
        pass_on(next, &text);
    }
    let Some(usage) = parse_status_line(&text) else { return };
    let saved = Saved { used_percent: usage.used_percent, resets_at: written(usage.resets_at) };
    if let (Some(folder), Ok(text)) = (file.parent(), serde_json::to_vec(&saved)) {
        let _ = std::fs::create_dir_all(folder).and_then(|_| std::fs::write(file, text)); // The next reading comes soon.
    }
    let _ = write!(std::io::stdout(), "5-hour limit: {:.0}% used, resets {}", usage.used_percent, local_time(usage.resets_at));
}

fn pass_on(command: &str, text: &[u8]) {
    let started = Command::new("cmd.exe").arg("/c").arg(command.replace('/', "\\")).stdin(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0).spawn();
    let Ok(mut process) = started else { return };
    if let Some(mut input) = process.stdin.take() {
        let _ = input.write_all(text); // The command may finish without reading it.
    }
    let _ = process.wait();
}

fn parse_status_line(text: &[u8]) -> Option<Usage> {
    let text = text.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(text);
    let status: Value = serde_json::from_slice(text).ok()?;
    let limit = status.get("rate_limits")?.get("five_hour")?;
    Some(Usage { used_percent: limit.get("used_percentage")?.as_f64()?, resets_at: limit.get("resets_at")?.as_f64()? as i64 })
}

pub fn now() -> i64 {
    let time = unsafe { GetSystemTimeAsFileTime() };
    let ticks = (time.dwHighDateTime as i64) << 32 | time.dwLowDateTime as i64;
    ticks / 10_000_000 - 11_644_473_600
}

/// Reads a time such as 2026-12-26T21:00:00+08:00.
fn seconds(text: &str) -> Option<i64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let time = number(11, 13)? * 3600 + number(14, 16)? * 60 + number(17, 19)?;
    let zone = text.get(19..)?.trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone.as_bytes().first()? {
        b'Z' => 0,
        sign @ (b'+' | b'-') => {
            let minutes = zone.get(1..3)?.parse::<i64>().ok()? * 60 + zone.get(4..6)?.parse::<i64>().ok()?;
            if *sign == b'+' { minutes * 60 } else { -minutes * 60 }
        }
        _ => return None,
    };
    // Counts days with years that start in March, so that a leap day comes last.
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    let days = 365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (153 * month + 2) / 5 + day - 1 - 719_468;
    Some(days * 86_400 + time - offset)
}

/// Writes a time as 2026-12-26T13:00:00+00:00.
fn written(seconds: i64) -> String {
    let (days, time) = (seconds.div_euclid(86_400) + 719_468, seconds.rem_euclid(86_400));
    // As above, a year starts in March here.
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month + 2) / 5 + 1;
    let year = era * 400 + year_of_era + (month >= 10) as i64;
    let month = if month < 10 { month + 3 } else { month - 9 };
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}+00:00", time / 3600, time / 60 % 60, time % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_csharp_dock_saved() {
        let usage = parse(br#"{"UsedPercent":42.5,"ResetsAt":"2026-12-26T13:00:00+00:00"}"#);
        assert_eq!(usage, Some(Usage { used_percent: 42.5, resets_at: 1_798_290_000 }));
    }

    #[test]
    fn writes_times_that_it_reads_again() {
        assert_eq!(written(1_798_290_000), "2026-12-26T13:00:00+00:00");
        for time in [0, 1_709_164_799, 1_709_164_800, 1_709_251_200, 4_102_444_799] {
            assert_eq!(seconds(&written(time)), Some(time));
        }
    }

    #[test]
    fn finds_the_limit_in_what_claude_code_sends() {
        let text = br#"{"model":{},"rate_limits":{"five_hour":{"used_percentage":12.5,"resets_at":1798290000}}}"#;
        assert_eq!(parse_status_line(text), Some(Usage { used_percent: 12.5, resets_at: 1_798_290_000 }));
        assert_eq!(parse_status_line(b"{}"), None);
    }

    #[test]
    fn reads_times_in_any_zone() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2024-02-29T08:00:00.123+08:00"), Some(1_709_164_800));
        assert_eq!(seconds("2024-02-28T19:00:00-05:00"), Some(1_709_164_800));
        assert_eq!(seconds("soon"), None);
    }
}
