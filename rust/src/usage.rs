//! Claude Code sends plan usage to its status line command, which saves the last reading in a file.
use crate::claude_code;
use crate::dates::{date_of, day_number};
use crate::saved;
use crate::watch::local_time;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;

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

/// Claude Code allows one status line command, so this also runs the one that was there before: the given one, or the one
/// that was kept when the person connected the dock.
pub fn save_from_status_line(next: Option<&str>, file: &Path) {
    let mut text = vec![];
    let _ = std::io::stdin().read_to_end(&mut text);
    if let Some(next) = next {
        pass_on(next, &text);
    }
    let kept = if next.is_some() { None } else { file.parent().and_then(claude_code::kept_command) };
    if let Some(kept) = &kept {
        run(shell(kept), &text);
    }
    let Some(usage) = parse_status_line(&text) else { return };
    let saved = Saved { used_percent: usage.used_percent, resets_at: written(usage.resets_at) };
    let _ = saved::save(&saved, file); // The next reading comes soon.
    if kept.is_some() {
        return; // The person's own status line stays as they made it.
    }
    let _ = write!(
        std::io::stdout(),
        "5-hour limit: {:.0}% used, resets {}",
        usage.used_percent,
        local_time(usage.resets_at)
    );
}

fn pass_on(command: &str, text: &[u8]) {
    let mut cmd = Command::new("cmd.exe");
    cmd.arg("/c").arg(command.replace('/', "\\"));
    run(cmd, text);
}

/// The one that Claude Code would use for a status line: Git Bash, or PowerShell without it.
fn shell(command: &str) -> Command {
    let under = |name: &str, path: &str| std::env::var_os(name).map(|folder| PathBuf::from(folder).join(path));
    let places = [
        std::env::var_os("CLAUDE_CODE_GIT_BASH_PATH").map(PathBuf::from),
        under("ProgramFiles", r"Git\bin\bash.exe"),
        under("LOCALAPPDATA", r"Programs\Git\bin\bash.exe"),
    ];
    let bash = places.into_iter().flatten().find(|path| path.is_file());
    let mut shell = Command::new(bash.as_deref().unwrap_or(Path::new("powershell.exe")));
    if bash.is_some() {
        shell.args(["-c", command])
    } else {
        shell.args(["-NoProfile", "-Command", command])
    };
    shell
}

fn run(mut command: Command, text: &[u8]) {
    let started = command.stdin(Stdio::piped()).creation_flags(CREATE_NO_WINDOW.0).spawn();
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
    Some(Usage {
        used_percent: limit.get("used_percentage")?.as_f64()?,
        resets_at: limit.get("resets_at")?.as_f64()? as i64,
    })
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
            if *sign == b'+' {
                minutes * 60
            } else {
                -minutes * 60
            }
        }
        _ => return None,
    };
    let days = day_number(year, month, day);
    Some(days * 86_400 + time - offset)
}

/// Writes a time as 2026-12-26T13:00:00+00:00.
pub fn written(seconds: i64) -> String {
    let (year, month, day) = date_of(seconds.div_euclid(86_400));
    let time = seconds.rem_euclid(86_400);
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
