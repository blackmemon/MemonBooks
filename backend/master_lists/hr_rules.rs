//! HR Admin rules from the system guide (section 10): working days, leave
//! checks and the approval flow, attendance status, overtime pay, loan and
//! advance limits, income tax from slabs, document expiry, contract
//! renewal, lunch tables, biometric punch import and payslip labels. All
//! pure functions over plain values, so each rule is tested on its own.

use chrono::{Datelike, Duration, NaiveDate, NaiveTime, Weekday};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

use crate::backend::core::errors::{AppError, AppResult};

fn invalid<T>(message: impl Into<String>) -> AppResult<T> {
    Err(AppError::Validation(message.into()))
}

// ---------------------------------------------------------- leave days --

/// Days in `from..=to` that are working days: Sundays (weekly off) and
/// holidays are skipped.
pub fn working_days(from: NaiveDate, to: NaiveDate, holidays: &[NaiveDate]) -> u32 {
    let mut days = 0;
    let mut day = from;
    while day <= to {
        if day.weekday() != Weekday::Sun && !holidays.contains(&day) {
            days += 1;
        }
        day += Duration::days(1);
    }
    days
}

/// Checks a new leave request: valid dates, at least one working day, no
/// overlap with `existing` leave, and enough paid-leave balance.
#[allow(clippy::too_many_arguments)]
pub fn validate_leave(
    from: NaiveDate,
    to: NaiveDate,
    holidays: &[NaiveDate],
    existing: &[(NaiveDate, NaiveDate)],
    paid: bool,
    days_per_year: Decimal,
    already_taken: Decimal,
) -> AppResult<u32> {
    if to < from {
        return invalid("The end date is before the start date.");
    }
    let days = working_days(from, to, holidays);
    if days == 0 {
        return invalid("There are no working days in that range.");
    }
    if existing.iter().any(|(f, t)| from <= *t && *f <= to) {
        return invalid("This leave overlaps another leave of the employee.");
    }
    if paid && already_taken + Decimal::from(days) > days_per_year {
        return invalid(format!(
            "Not enough paid-leave balance: {} left, {} requested.",
            days_per_year - already_taken,
            days
        ));
    }
    Ok(days)
}

/// What a leave approval step does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeaveAction {
    Approve,
    Reject,
    Cancel,
}

/// The status after `action` on a request in `status` with `levels`
/// (1 or 2) approval levels. Rejecting needs a reason.
pub fn leave_next_status(
    status: &str,
    levels: u8,
    action: LeaveAction,
    note: &str,
) -> AppResult<&'static str> {
    match (status, action) {
        ("Pending Manager", LeaveAction::Approve) => Ok(if levels >= 2 { "Pending HR" } else { "Approved" }),
        ("Pending HR", LeaveAction::Approve) => Ok("Approved"),
        ("Pending Manager" | "Pending HR", LeaveAction::Reject) => {
            if note.trim().is_empty() {
                invalid("Rejecting needs a reason.")
            } else {
                Ok("Rejected")
            }
        }
        ("Pending Manager" | "Pending HR" | "Approved", LeaveAction::Cancel) => Ok("Cancelled"),
        _ => invalid(format!("A request that is {status} cannot do that.")),
    }
}

/// Appends one approval step to the history text: `date | who | action | note`.
pub fn history_line(history: &str, date: NaiveDate, who: &str, action: &str, note: &str) -> String {
    let line = format!("{date} | {who} | {action} | {note}");
    if history.trim().is_empty() {
        line
    } else {
        format!("{history}\n{line}")
    }
}

/// What approved leave does to attendance: paid leave is marked Leave,
/// unpaid leave is marked Absent.
pub fn leave_attendance_mark(paid: bool) -> &'static str {
    if paid {
        "Leave"
    } else {
        "Absent"
    }
}

// ---------------------------------------------------------- attendance --

/// Present or Late: late when the in-time is after shift start plus grace.
pub fn attendance_status(shift_start: NaiveTime, grace_minutes: i64, in_time: NaiveTime) -> &'static str {
    if in_time > shift_start + Duration::minutes(grace_minutes) {
        "Late"
    } else {
        "Present"
    }
}

/// A day's status before any punch: Sundays and holidays are Off.
pub fn default_day_status(day: NaiveDate, holidays: &[NaiveDate]) -> &'static str {
    if day.weekday() == Weekday::Sun || holidays.contains(&day) {
        "Off"
    } else {
        "Absent"
    }
}

// ------------------------------------------------------------ overtime --

/// Hourly rate: basic divided by working days and 8 hours.
pub fn hourly_rate(basic: Decimal, working_days_in_month: u32) -> Decimal {
    if working_days_in_month == 0 {
        return Decimal::ZERO;
    }
    basic / Decimal::from(working_days_in_month) / Decimal::from(8)
}

/// Pay for approved overtime: hours at the hourly rate times the multiplier.
pub fn overtime_pay(basic: Decimal, working_days_in_month: u32, hours: Decimal, multiplier: Decimal) -> Decimal {
    (hourly_rate(basic, working_days_in_month) * hours * multiplier).round_dp(2)
}

// --------------------------------------------------------------- loans --

/// Loan and advance limits: an advance is at most one month of basic and
/// three instalments; a loan is at most twelve months of basic.
pub fn validate_loan(kind: &str, amount: Decimal, months: u32, basic: Decimal) -> AppResult<()> {
    if amount <= Decimal::ZERO || months == 0 {
        return invalid("Enter an amount and a number of months above zero.");
    }
    match kind {
        "Advance" => {
            if amount > basic {
                return invalid("An advance is at most one month of basic salary.");
            }
            if months > 3 {
                return invalid("An advance is repaid in at most 3 instalments.");
            }
        }
        _ => {
            if amount > basic * Decimal::from(12) {
                return invalid("A loan is at most 12 months of basic salary.");
            }
        }
    }
    Ok(())
}

/// The repayment schedule: equal instalments, the last one taking any
/// rounding.
pub fn instalments(amount: Decimal, months: u32) -> Vec<Decimal> {
    if months == 0 {
        return vec![];
    }
    let each = (amount / Decimal::from(months)).round_dp(2);
    let mut schedule = vec![each; months as usize];
    let paid: Decimal = schedule.iter().take(months as usize - 1).sum();
    schedule[months as usize - 1] = amount - paid;
    schedule
}

// ----------------------------------------------------------------- tax --

/// One annual slab: income `from` up to `up_to` (0 = no limit), `rate` percent
/// on the excess over `from`, plus a `fixed` amount.
#[derive(Debug, Clone, PartialEq)]
pub struct Slab {
    pub from: Decimal,
    pub up_to: Decimal,
    pub rate: Decimal,
    pub fixed: Decimal,
}

/// Annual tax on `income` from the slab containing it.
pub fn annual_tax(slabs: &[Slab], income: Decimal) -> Decimal {
    slabs
        .iter()
        .find(|s| income > s.from && (s.up_to == Decimal::ZERO || income <= s.up_to))
        .map(|s| s.fixed + (income - s.from) * s.rate / Decimal::from(100))
        .unwrap_or_default()
        .round_dp(2)
}

/// Monthly tax: tax on (monthly gross x 12), divided by 12.
pub fn monthly_tax(slabs: &[Slab], monthly_gross: Decimal) -> Decimal {
    (annual_tax(slabs, monthly_gross * Decimal::from(12)) / Decimal::from(12)).round_dp(2)
}

// ------------------------------------------------------------ documents --

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Expiry {
    Ok,
    /// Expires within 30 days.
    Soon,
    Expired,
}

pub fn expiry_state(expiry: Option<NaiveDate>, today: NaiveDate) -> Expiry {
    match expiry {
        None => Expiry::Ok,
        Some(day) if day < today => Expiry::Expired,
        Some(day) if (day - today).num_days() <= 30 => Expiry::Soon,
        Some(_) => Expiry::Ok,
    }
}

// ----------------------------------------------------------- contracts --

pub fn validate_contract(kind: &str, start: NaiveDate, end: Option<NaiveDate>) -> AppResult<()> {
    if kind == "Fixed term" && end.is_none() {
        return invalid("A fixed-term contract needs an end date.");
    }
    if end.is_some_and(|end| end < start) {
        return invalid("The end date is before the start date.");
    }
    Ok(())
}

/// Renewing ends the old contract (Renewed) and starts a new one the next day.
pub fn renewed_start(old_end: NaiveDate) -> NaiveDate {
    old_end + Duration::days(1)
}

// --------------------------------------------------------------- lunch --

/// Seats at each lunch table.
pub const LUNCH_SEATS: usize = 4;

/// Whether one more booking fits at `table` on `date` given the bookings
/// already made as `(date, table)`.
pub fn lunch_has_room(bookings: &[(NaiveDate, u8)], date: NaiveDate, table: u8) -> bool {
    bookings.iter().filter(|b| **b == (date, table)).count() < LUNCH_SEATS
}

// ----------------------------------------------------------- biometric --

/// One day of one employee code from a device log.
#[derive(Debug, Clone, PartialEq)]
pub struct Punches {
    pub code: u32,
    pub date: NaiveDate,
    pub first: NaiveTime,
    pub last: NaiveTime,
}

/// Parses pasted `code, YYYY-MM-DD HH:MM` lines. The first punch of a day is
/// the in-time and the last the out-time. Bad lines are returned as errors
/// with their line number.
pub fn parse_punches(text: &str) -> (Vec<Punches>, Vec<String>) {
    let mut days: BTreeMap<(u32, NaiveDate), (NaiveTime, NaiveTime)> = BTreeMap::new();
    let mut errors = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let parsed = line.split_once(',').and_then(|(code, when)| {
            let code = code.trim().parse::<u32>().ok()?;
            let when = chrono::NaiveDateTime::parse_from_str(when.trim(), "%Y-%m-%d %H:%M").ok()?;
            Some((code, when))
        });
        match parsed {
            Some((code, when)) => {
                let entry = days.entry((code, when.date())).or_insert((when.time(), when.time()));
                entry.0 = entry.0.min(when.time());
                entry.1 = entry.1.max(when.time());
            }
            None => errors.push(format!("Line {}: expected `code, YYYY-MM-DD HH:MM`.", index + 1)),
        }
    }
    let punches = days
        .into_iter()
        .map(|((code, date), (first, last))| Punches { code, date, first, last })
        .collect();
    (punches, errors)
}

/// The numeric code in an employee number (`EMP-003` is code 3).
pub fn employee_code(number: &str) -> Option<u32> {
    number.rsplit('-').next()?.parse().ok()
}

// ------------------------------------------------------------ payslips --

/// The label set of a payslip: English or Roman Urdu (the bundled font has no
/// Urdu script, so the Urdu set is written in Latin letters).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PayslipLanguage {
    English,
    RomanUrdu,
}

pub struct PayslipLabels {
    pub title: &'static str,
    pub employee: &'static str,
    pub month: &'static str,
    pub earnings: &'static str,
    pub deductions: &'static str,
    pub net: &'static str,
    pub basic: &'static str,
    pub allowances: &'static str,
    pub overtime: &'static str,
    pub gross: &'static str,
    pub tax: &'static str,
    pub signature: &'static str,
}

impl PayslipLanguage {
    pub fn labels(self) -> PayslipLabels {
        match self {
            PayslipLanguage::English => PayslipLabels {
                title: "Payslip",
                employee: "Employee",
                month: "Month",
                earnings: "Earnings",
                deductions: "Deductions",
                net: "Net pay",
                basic: "Basic salary",
                allowances: "Allowances",
                overtime: "Overtime",
                gross: "Gross salary",
                tax: "Income tax",
                signature: "Signature",
            },
            PayslipLanguage::RomanUrdu => PayslipLabels {
                title: "Tankhwah Parchi",
                employee: "Mulazim",
                month: "Mahina",
                earnings: "Aamdan",
                deductions: "Katautiyan",
                net: "Khalis tankhwah",
                basic: "Buniyadi tankhwah",
                allowances: "Bhatte",
                overtime: "Overtime",
                gross: "Kul tankhwah",
                tax: "Income tax",
                signature: "Dastakhat",
            },
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PayslipLanguage::English => "English",
            PayslipLanguage::RomanUrdu => "Roman Urdu",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn working_days_skip_sundays_and_holidays() {
        // 2026-11-23 is a Monday; the week to Sunday the 29th has six working days.
        assert_eq!(working_days(d("2026-11-23"), d("2026-11-29"), &[]), 6);
        assert_eq!(working_days(d("2026-11-23"), d("2026-11-29"), &[d("2026-11-25")]), 5);
        assert_eq!(working_days(d("2026-11-29"), d("2026-11-29"), &[]), 0);
    }

    #[test]
    fn a_leave_request_is_checked_for_dates_overlap_and_balance() {
        let ok = validate_leave(d("2026-12-01"), d("2026-12-03"), &[], &[], true, dec!(14), dec!(0));
        assert_eq!(ok.unwrap(), 3);
        assert!(validate_leave(d("2026-12-03"), d("2026-12-01"), &[], &[], true, dec!(14), dec!(0)).is_err());
        assert!(validate_leave(d("2026-11-29"), d("2026-11-29"), &[], &[], true, dec!(14), dec!(0)).is_err(), "only a Sunday");
        let existing = [(d("2026-12-02"), d("2026-12-04"))];
        assert!(validate_leave(d("2026-12-01"), d("2026-12-02"), &[], &existing, true, dec!(14), dec!(0)).is_err());
        assert!(validate_leave(d("2026-12-01"), d("2026-12-03"), &[], &[], true, dec!(14), dec!(12)).is_err());
        assert!(validate_leave(d("2026-12-01"), d("2026-12-03"), &[], &[], false, dec!(14), dec!(12)).is_ok(), "unpaid leave ignores the balance");
    }

    #[test]
    fn two_level_approval_goes_manager_then_hr_and_rejection_needs_a_reason() {
        assert_eq!(leave_next_status("Pending Manager", 2, LeaveAction::Approve, "").unwrap(), "Pending HR");
        assert_eq!(leave_next_status("Pending HR", 2, LeaveAction::Approve, "").unwrap(), "Approved");
        assert_eq!(leave_next_status("Pending Manager", 1, LeaveAction::Approve, "").unwrap(), "Approved");
        assert!(leave_next_status("Pending HR", 2, LeaveAction::Reject, " ").is_err());
        assert_eq!(leave_next_status("Pending HR", 2, LeaveAction::Reject, "No cover").unwrap(), "Rejected");
        assert_eq!(leave_next_status("Approved", 1, LeaveAction::Cancel, "").unwrap(), "Cancelled");
        assert!(leave_next_status("Rejected", 1, LeaveAction::Approve, "").is_err());
    }

    #[test]
    fn approval_history_keeps_every_step_in_order() {
        let h = history_line("", d("2026-12-01"), "Hira", "Approved", "ok");
        let h = history_line(&h, d("2026-12-02"), "HR", "Approved", "");
        assert_eq!(h.lines().count(), 2);
        assert!(h.starts_with("2026-12-01 | Hira | Approved | ok"));
        assert_eq!(leave_attendance_mark(true), "Leave");
        assert_eq!(leave_attendance_mark(false), "Absent");
    }

    #[test]
    fn late_is_after_shift_start_plus_grace() {
        let start = NaiveTime::from_hms_opt(9, 0, 0).unwrap();
        let t = |h, m| NaiveTime::from_hms_opt(h, m, 0).unwrap();
        assert_eq!(attendance_status(start, 15, t(9, 15)), "Present");
        assert_eq!(attendance_status(start, 15, t(9, 16)), "Late");
        assert_eq!(default_day_status(d("2026-11-29"), &[]), "Off");
        assert_eq!(default_day_status(d("2026-11-25"), &[d("2026-11-25")]), "Off");
        assert_eq!(default_day_status(d("2026-11-25"), &[]), "Absent");
    }

    #[test]
    fn overtime_is_basic_over_days_and_eight_hours_times_the_multiplier() {
        assert_eq!(hourly_rate(dec!(52000), 26), dec!(250));
        assert_eq!(overtime_pay(dec!(52000), 26, dec!(4), dec!(1.5)), dec!(1500.00));
        assert_eq!(overtime_pay(dec!(52000), 0, dec!(4), dec!(1.5)), dec!(0.00));
    }

    #[test]
    fn loan_and_advance_limits_follow_the_guide() {
        assert!(validate_loan("Advance", dec!(50000), 3, dec!(50000)).is_ok());
        assert!(validate_loan("Advance", dec!(50001), 3, dec!(50000)).is_err());
        assert!(validate_loan("Advance", dec!(10000), 4, dec!(50000)).is_err());
        assert!(validate_loan("Loan", dec!(600000), 12, dec!(50000)).is_ok());
        assert!(validate_loan("Loan", dec!(600001), 12, dec!(50000)).is_err());
        assert!(validate_loan("Loan", dec!(0), 12, dec!(50000)).is_err());
    }

    #[test]
    fn instalments_are_equal_and_the_last_takes_the_rounding() {
        let plan = instalments(dec!(100), 3);
        assert_eq!(plan, vec![dec!(33.33), dec!(33.33), dec!(33.34)]);
        assert_eq!(plan.iter().sum::<Decimal>(), dec!(100));
        assert!(instalments(dec!(100), 0).is_empty());
    }

    #[test]
    fn income_tax_comes_from_the_slab_and_is_taken_monthly() {
        let slabs = vec![
            Slab { from: dec!(0), up_to: dec!(600000), rate: dec!(0), fixed: dec!(0) },
            Slab { from: dec!(600000), up_to: dec!(1200000), rate: dec!(5), fixed: dec!(0) },
            Slab { from: dec!(1200000), up_to: dec!(2200000), rate: dec!(15), fixed: dec!(30000) },
            Slab { from: dec!(2200000), up_to: dec!(0), rate: dec!(25), fixed: dec!(180000) },
        ];
        assert_eq!(annual_tax(&slabs, dec!(500000)), dec!(0));
        assert_eq!(annual_tax(&slabs, dec!(1000000)), dec!(20000));
        assert_eq!(annual_tax(&slabs, dec!(2000000)), dec!(150000));
        assert_eq!(annual_tax(&slabs, dec!(3000000)), dec!(380000));
        // 100,000 a month = 1,200,000 a year: the 5 % slab is the last one that includes it.
        assert_eq!(monthly_tax(&slabs, dec!(100000)), dec!(2500.00));
    }

    #[test]
    fn documents_are_flagged_expired_or_soon() {
        let today = d("2026-11-26");
        assert_eq!(expiry_state(None, today), Expiry::Ok);
        assert_eq!(expiry_state(Some(d("2026-11-25")), today), Expiry::Expired);
        assert_eq!(expiry_state(Some(d("2026-12-26")), today), Expiry::Soon);
        assert_eq!(expiry_state(Some(d("2026-12-27")), today), Expiry::Ok);
    }

    #[test]
    fn a_fixed_term_contract_needs_an_end_and_renewal_starts_the_next_day() {
        assert!(validate_contract("Fixed term", d("2026-01-01"), None).is_err());
        assert!(validate_contract("Permanent", d("2026-01-01"), None).is_ok());
        assert!(validate_contract("Fixed term", d("2026-01-01"), Some(d("2025-12-31"))).is_err());
        assert_eq!(renewed_start(d("2026-12-31")), d("2027-01-01"));
    }

    #[test]
    fn a_lunch_table_seats_four() {
        let day = d("2026-11-26");
        let mut bookings = vec![];
        for _ in 0..4 {
            assert!(lunch_has_room(&bookings, day, 1));
            bookings.push((day, 1));
        }
        assert!(!lunch_has_room(&bookings, day, 1));
        assert!(lunch_has_room(&bookings, day, 2));
        assert!(lunch_has_room(&bookings, d("2026-11-27"), 1));
    }

    #[test]
    fn punches_become_first_and_last_per_person_and_day() {
        let text = "3, 2026-11-26 09:02\n3, 2026-11-26 18:10\n3, 2026-11-26 13:00\n\nbad line\n4, 2026-11-26 09:30";
        let (punches, errors) = parse_punches(text);
        assert_eq!(punches.len(), 2);
        assert_eq!(punches[0].code, 3);
        assert_eq!(punches[0].first, NaiveTime::from_hms_opt(9, 2, 0).unwrap());
        assert_eq!(punches[0].last, NaiveTime::from_hms_opt(18, 10, 0).unwrap());
        assert_eq!(errors, vec!["Line 5: expected `code, YYYY-MM-DD HH:MM`."]);
        assert_eq!(employee_code("EMP-003"), Some(3));
        assert_eq!(employee_code("EMP-x"), None);
    }

    #[test]
    fn the_payslip_has_an_english_and_a_roman_urdu_label_set() {
        let en = PayslipLanguage::English.labels();
        let ur = PayslipLanguage::RomanUrdu.labels();
        assert_eq!(en.net, "Net pay");
        assert_ne!(en.net, ur.net);
        assert_ne!(en.title, ur.title);
        assert!(ur.title.is_ascii(), "no Urdu script: the bundled font cannot draw it");
    }
}
