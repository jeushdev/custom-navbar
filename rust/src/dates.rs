//! Days as numbers since 1 January 1970, and how the person's own Windows writes them.
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::GetLocalTime;

/// Counts with years that start in March, so that a leap day comes last.
pub fn day_number(year: i64, month: i64, day: i64) -> i64 {
    let (year, month) = if month > 2 { (year, month - 3) } else { (year - 1, month + 9) };
    365 * year + year.div_euclid(4) - year.div_euclid(100) + year.div_euclid(400) + (153 * month + 2) / 5 + day
        - 1
        - 719_468
}

/// The year, month and day.
pub fn date_of(day: i64) -> (i64, i64, i64) {
    let day = day + 719_468;
    let (era, day_of_era) = (day.div_euclid(146_097), day.rem_euclid(146_097));
    let year_of_era = (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month = (5 * day_of_year + 2) / 153;
    let year = era * 400 + year_of_era + (month >= 10) as i64;
    (year, if month < 10 { month + 3 } else { month - 9 }, day_of_year - (153 * month + 2) / 5 + 1)
}

/// From 0 for Monday.
pub fn weekday(day: i64) -> i64 {
    (day + 3).rem_euclid(7)
}

/// The same day some months later, or the last day of a shorter month.
pub fn months_later(day: i64, months: i64) -> i64 {
    let (year, month, date) = date_of(day);
    let first = first_of_month(year, month - 1 + months);
    let (next_year, next_month, _) = date_of(first + 31);
    let length = day_number(next_year, next_month, 1) - first;
    first + (date - 1).min(length - 1)
}

/// Months count from 0 here, and may be outside of the year.
fn first_of_month(year: i64, month: i64) -> i64 {
    day_number(year + month.div_euclid(12), month.rem_euclid(12) + 1, 1)
}

/// The day and the hour with its part, where the person is.
pub fn now() -> (i64, f64) {
    let now = unsafe { GetLocalTime() };
    (day_number(now.wYear as i64, now.wMonth as i64, now.wDay as i64), now.wHour as f64 + now.wMinute as f64 / 60.0)
}

fn written(day: i64, format: PCWSTR) -> String {
    let (year, month, day) = date_of(day);
    let date = SYSTEMTIME { wYear: year as u16, wMonth: month as u16, wDay: day as u16, ..Default::default() };
    let mut text = [0u16; 64];
    let length =
        unsafe { GetDateFormatEx(None, ENUM_DATE_FORMATS_FLAGS(0), Some(&date), format, Some(&mut text), None) };
    String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)])
}

/// Such as December 2026.
pub fn month_and_year(day: i64) -> String {
    written(day, w!("MMMM yyyy"))
}

/// Such as 5 Dec 2026.
pub fn short_date(day: i64) -> String {
    written(day, w!("d MMM yyyy"))
}

fn locale(what: u32) -> String {
    let mut text = [0u16; 32];
    let length = unsafe { GetLocaleInfoEx(None, what, Some(&mut text)) };
    String::from_utf16_lossy(&text[..(length as usize).saturating_sub(1)])
}

/// The day that weeks start with in the person's country, from 0 for Monday.
pub fn first_weekday() -> i64 {
    locale(LOCALE_IFIRSTDAYOFWEEK).parse().unwrap_or(0)
}

/// Such as Mo, from 0 for Monday.
pub fn weekday_name(weekday: i64) -> String {
    locale(LOCALE_SSHORTESTDAYNAME1 + weekday as u32)
}

pub fn uses_fahrenheit() -> bool {
    locale(LOCALE_IMEASURE) == "1"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_days_both_ways() {
        assert_eq!((day_number(1970, 1, 1), weekday(0)), (0, 3));
        for day in (-200_000..200_000).step_by(13) {
            let (year, month, date) = date_of(day);
            assert_eq!(day_number(year, month, date), day);
        }
        assert_eq!(date_of(day_number(2024, 2, 28) + 1), (2024, 2, 29));
    }

    #[test]
    fn moves_by_months_within_the_month() {
        let moved = |from: (i64, i64, i64), months| date_of(months_later(day_number(from.0, from.1, from.2), months));
        assert_eq!(moved((2026, 1, 31), 1), (2026, 2, 28));
        assert_eq!(moved((2026, 12, 15), 1), (2027, 1, 15));
        assert_eq!(moved((2026, 1, 31), -2), (2025, 11, 30));
        assert_eq!(moved((2026, 11, 30), 1), (2026, 12, 30));
    }
}
