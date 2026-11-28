//! Month arithmetic for the date picker: which days a month's grid shows,
//! names of months and weekdays, and moving between months.

use chrono::{Datelike, NaiveDate};

pub const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// Weekday heads, Sunday first (as the browser's date picker draws them).
pub const WEEKDAYS: [&str; 7] = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"];

/// The month a date falls in, as `(year, month 1..=12)`.
pub fn month_of(date: NaiveDate) -> (i32, u32) {
    (date.year(), date.month())
}

/// `month` moved by `delta` months (negative goes back), wrapping the year.
pub fn shift(month: (i32, u32), delta: i32) -> (i32, u32) {
    let index = month.0 * 12 + month.1 as i32 - 1 + delta;
    (index.div_euclid(12), index.rem_euclid(12) as u32 + 1)
}

/// `November 2026`.
pub fn title(month: (i32, u32)) -> String {
    format!("{} {}", MONTHS[(month.1 as usize).clamp(1, 12) - 1], month.0)
}

/// The weeks of `month`, Sunday first; each day is `None` outside the month.
pub fn weeks(month: (i32, u32)) -> Vec<[Option<NaiveDate>; 7]> {
    let Some(first) = NaiveDate::from_ymd_opt(month.0, month.1, 1) else {
        return Vec::new();
    };
    let lead = first.weekday().num_days_from_sunday() as usize;
    let mut weeks = Vec::new();
    let mut week = [None; 7];
    let mut slot = lead;
    let mut day = first;
    while day.month() == month.1 {
        week[slot] = Some(day);
        slot += 1;
        if slot == 7 {
            weeks.push(week);
            week = [None; 7];
            slot = 0;
        }
        day = match day.succ_opt() {
            Some(next) => next,
            None => break,
        };
    }
    if slot > 0 {
        weeks.push(week);
    }
    weeks
}

/// `YYYY-MM-DD` text as a date; `None` when blank or not a date.
pub fn parse(text: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(text.trim(), "%Y-%m-%d").ok()
}

/// A date as the browser's date input shows it: `mm/dd/yyyy`.
pub fn display(date: NaiveDate) -> String {
    date.format("%m/%d/%Y").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(y: i32, m: u32, day: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, day).unwrap()
    }

    #[test]
    fn months_shift_across_years() {
        assert_eq!(shift((2026, 12), 1), (2027, 1));
        assert_eq!(shift((2026, 1), -1), (2025, 12));
        assert_eq!(shift((2026, 11), -23), (2024, 12));
        assert_eq!(title((2026, 11)), "November 2026");
    }

    #[test]
    fn a_month_grid_starts_on_the_right_weekday_and_holds_every_day() {
        // 1 November 2026 is a Sunday; 1 February 2026 too; 1 March 2026 too.
        let weeks = weeks((2026, 11));
        assert_eq!(weeks[0][0], Some(d(2026, 11, 1)));
        assert_eq!(weeks.iter().flatten().flatten().count(), 30);
        let weeks = super::weeks((2026, 9)); // 1 September 2026 is a Tuesday
        assert_eq!(weeks[0][1], None);
        assert_eq!(weeks[0][2], Some(d(2026, 9, 1)));
        assert_eq!(weeks.iter().flatten().flatten().count(), 30);
        assert_eq!(super::weeks((2024, 2)).iter().flatten().flatten().count(), 29);
    }

    #[test]
    fn dates_parse_and_display_like_the_browser_input() {
        assert_eq!(parse(" 2026-11-26 "), Some(d(2026, 11, 26)));
        assert_eq!(parse(""), None);
        assert_eq!(display(d(2026, 11, 6)), "11/06/2026");
    }
}
