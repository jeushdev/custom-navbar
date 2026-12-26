//! Claude Code sends plan usage to its status line command, which saves the last reading in a file.
use serde::Deserialize;
use std::path::Path;
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

#[derive(Clone, Debug, PartialEq)]
pub struct Usage {
    pub used_percent: f64,
    /// In seconds since 1970, in UTC.
    pub resets_at: i64,
}

#[derive(Deserialize)]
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_csharp_dock_saved() {
        let usage = parse(br#"{"UsedPercent":42.5,"ResetsAt":"2026-12-26T13:00:00+00:00"}"#);
        assert_eq!(usage, Some(Usage { used_percent: 42.5, resets_at: 1_798_290_000 }));
    }

    #[test]
    fn reads_times_in_any_zone() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2024-02-29T08:00:00.123+08:00"), Some(1_709_164_800));
        assert_eq!(seconds("2024-02-28T19:00:00-05:00"), Some(1_709_164_800));
        assert_eq!(seconds("soon"), None);
    }
}
