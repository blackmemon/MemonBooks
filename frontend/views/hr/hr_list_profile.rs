//! How each HR list page reads, as the artifact's `hrList` specs say: the
//! columns (and how a record fills them), the status tabs, the filters, the
//! search and Add texts and the buttons at the end of a row. The generic list
//! (`setup::master_list_view`) draws a page from one of these.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::master_lists::hr_rules::{expiry_state, Expiry};
use crate::backend::master_lists::{ListKind, MasterRecord};
use crate::backend::transactions::documents::parse_date;
use crate::frontend::components::badges::BadgeTone;

/// How a column's text is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    /// Right-aligned.
    Number,
    /// Right-aligned amount.
    Money,
    /// A pill.
    Tag,
}

#[derive(Debug, Clone, Copy)]
pub struct Col {
    pub header: &'static str,
    pub kind: Kind,
}

const fn col(header: &'static str, kind: Kind) -> Col {
    Col { header, kind }
}

/// Where a filter's choices come from.
#[derive(Debug, Clone, Copy)]
pub enum Source {
    /// The distinct record names (the employees).
    Names,
    /// The distinct values of a field.
    Field(&'static str),
    Fixed(&'static [&'static str]),
}

#[derive(Debug, Clone, Copy)]
pub struct Filter {
    /// The first choice ("All leave types").
    pub label: &'static str,
    pub source: Source,
}

#[derive(Debug, Clone)]
pub struct Profile {
    /// Status tabs, "All" first; none for a plain list.
    pub tabs: &'static [&'static str],
    pub placeholder: &'static str,
    pub add: &'static str,
    pub columns: &'static [Col],
    pub filters: &'static [Filter],
    /// A second button next to Add (Overtime's "Suggest from attendance").
    pub extra: Option<&'static str>,
    /// Rows per page (the tax slabs show ten and no page size).
    pub empty: &'static str,
}

/// What a row button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    Edit,
    Delete,
    /// A workflow step of the record (`HrService::act`).
    Step(&'static str),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    /// `.btn`
    Primary,
    /// `.btn.out`
    Outline,
    /// `.btn.des`
    Destructive,
}

const EMPTY: &str = "Nothing found. Try a different search or filter.";

const SHIFTS: &[Col] = &[
    col("Code", Kind::Text),
    col("Shift", Kind::Text),
    col("Starts", Kind::Text),
    col("Ends", Kind::Text),
    col("Hours", Kind::Number),
    col("Grace (min)", Kind::Number),
    col("Break (min)", Kind::Number),
    col("Type", Kind::Text),
    col("Employees", Kind::Number),
    col("Status", Kind::Tag),
];
const HOLIDAYS: &[Col] = &[
    col("Date", Kind::Text),
    col("Day", Kind::Text),
    col("Holiday", Kind::Text),
    col("Type", Kind::Text),
    col("Status", Kind::Tag),
];
const LEAVE_TYPES: &[Col] = &[
    col("Code", Kind::Text),
    col("Leave type", Kind::Text),
    col("Days per year", Kind::Number),
    col("Pay", Kind::Tag),
    col("Carry forward", Kind::Number),
    col("Encashable", Kind::Tag),
    col("Status", Kind::Tag),
];
const LEAVE_REQUESTS: &[Col] = &[
    col("Request", Kind::Text),
    col("Employee", Kind::Text),
    col("Leave type", Kind::Text),
    col("From", Kind::Text),
    col("To", Kind::Text),
    col("Days", Kind::Number),
    col("Stage", Kind::Text),
    col("Reason", Kind::Text),
    col("Status", Kind::Tag),
];
const DOCUMENTS: &[Col] = &[
    col("Record", Kind::Text),
    col("Employee", Kind::Text),
    col("Type", Kind::Text),
    col("Document", Kind::Text),
    col("Number", Kind::Text),
    col("Issued", Kind::Text),
    col("Expires", Kind::Text),
    col("Time left", Kind::Text),
    col("Validity", Kind::Tag),
    col("File", Kind::Text),
    col("Status", Kind::Tag),
];
const CONTRACTS: &[Col] = &[
    col("Contract", Kind::Text),
    col("Employee", Kind::Text),
    col("Type", Kind::Text),
    col("Start", Kind::Text),
    col("End", Kind::Text),
    col("Probation days", Kind::Number),
    col("Notice days", Kind::Number),
    col("Validity", Kind::Tag),
    col("Status", Kind::Tag),
];
const DEVICES: &[Col] = &[
    col("Device", Kind::Text),
    col("Name", Kind::Text),
    col("Type", Kind::Text),
    col("Location", Kind::Text),
    col("IP address", Kind::Text),
    col("Last import", Kind::Text),
    col("Status", Kind::Tag),
];
const OVERTIME: &[Col] = &[
    col("Request", Kind::Text),
    col("Employee", Kind::Text),
    col("Month", Kind::Text),
    col("Hours", Kind::Number),
    col("Amount", Kind::Money),
    col("Status", Kind::Tag),
];
const STRUCTURES: &[Col] = &[
    col("Code", Kind::Text),
    col("Structure", Kind::Text),
    col("Components", Kind::Text),
    col("Earnings", Kind::Number),
    col("Deductions", Kind::Number),
    col("Employees", Kind::Number),
    col("Status", Kind::Tag),
];
const INCREMENT_RULES: &[Col] = &[
    col("Rule", Kind::Text),
    col("Increment rule", Kind::Text),
    col("Type", Kind::Text),
    col("Value", Kind::Number),
    col("Minimum months", Kind::Number),
    col("Department", Kind::Text),
    col("Status", Kind::Tag),
];
const LOANS: &[Col] = &[
    col("Record", Kind::Text),
    col("Employee", Kind::Text),
    col("Amount", Kind::Money),
    col("Instalments", Kind::Number),
    col("Instalment", Kind::Money),
    col("Reason", Kind::Text),
    col("Status", Kind::Tag),
];
const TAX_SLABS: &[Col] = &[
    col("Annual income from", Kind::Money),
    col("Up to", Kind::Text),
    col("Rate on excess", Kind::Text),
    col("Fixed tax", Kind::Money),
];
const DEDUCTION_RULES: &[Col] = &[
    col("Rule", Kind::Text),
    col("Deduction rule", Kind::Text),
    col("Type", Kind::Text),
    col("Value", Kind::Number),
    col("Monthly cap", Kind::Number),
    col("Status", Kind::Tag),
];
const SEPARATIONS: &[Col] = &[
    col("Request", Kind::Text),
    col("Employee", Kind::Text),
    col("Type", Kind::Text),
    col("Requested", Kind::Text),
    col("Last working day", Kind::Text),
    col("Reason", Kind::Text),
    col("Clearance", Kind::Text),
    col("Settlement", Kind::Money),
    col("Status", Kind::Tag),
];

const EMAIL_TEMPLATES: &[Col] = &[
    col("ID", Kind::Text),
    col("Template", Kind::Text),
    col("Used for", Kind::Text),
    col("Subject", Kind::Text),
    col("Language", Kind::Text),
    col("Default", Kind::Tag),
    col("Status", Kind::Tag),
];

const DOCUMENT_TYPES: &[&str] = &["CNIC", "Passport", "Certificate", "Visa / permit", "Medical", "Offer letter", "Bank details", "Other"];

/// The page of an HR list, `None` for lists the generic page serves as is.
pub fn of(list: ListKind, advances: bool) -> Option<Profile> {
    let p = |tabs, placeholder, add, columns, filters, extra| Profile { tabs, placeholder, add, columns, filters, extra, empty: EMPTY };
    Some(match list {
        ListKind::Shifts => p(&[], "Search shifts...", "Add shift", SHIFTS, &[], None),
        ListKind::Holidays => p(&["All", "Upcoming", "Past"], "Search holidays...", "Add holiday", HOLIDAYS, &[], None),
        ListKind::LeaveTypes => p(&[], "Search leave types...", "Add leave type", LEAVE_TYPES, &[], None),
        ListKind::LeaveRequests => p(
            &["All", "Pending", "Approved", "Rejected", "Cancelled"],
            "Search leave requests...",
            "New leave request",
            LEAVE_REQUESTS,
            &[
                Filter { label: "All leave types", source: Source::Field("Leave type") },
                Filter { label: "All employees", source: Source::Names },
            ],
            None,
        ),
        ListKind::EmployeeDocuments => p(
            &["All", "Expired", "Expiring soon", "Valid"],
            "Search documents...",
            "Add document",
            DOCUMENTS,
            &[Filter { label: "All types", source: Source::Fixed(DOCUMENT_TYPES) }, Filter { label: "All employees", source: Source::Names }],
            None,
        ),
        ListKind::Contracts => p(&["All", "Active", "Ended", "Renewed"], "Search contracts...", "Add contract", CONTRACTS, &[], None),
        ListKind::BiometricDevices => p(&[], "Search devices...", "Add device", DEVICES, &[], None),
        ListKind::EmailTemplates => p(
            &["All", "Invoice", "Quotation", "Payment Reminder"],
            "Search email templates...",
            "New email template",
            EMAIL_TEMPLATES,
            &[],
            None,
        ),
        ListKind::Overtime => p(
            &["All", "Pending", "Approved", "Rejected"],
            "Search overtime...",
            "New request",
            OVERTIME,
            &[Filter { label: "All months", source: Source::Field("Month") }],
            Some("Suggest from attendance"),
        ),
        ListKind::SalaryStructures => p(&[], "Search structures...", "Add structure", STRUCTURES, &[], None),
        ListKind::IncrementRules => p(&[], "Search rules...", "Add rule", INCREMENT_RULES, &[], None),
        ListKind::Loans if advances => p(
            &["All", "Pending", "Approved", "Active", "Closed", "Rejected"],
            "Search advances...",
            "New advance",
            LOANS,
            &[],
            None,
        ),
        ListKind::Loans => p(
            &["All", "Pending", "Approved", "Active", "Closed", "Rejected"],
            "Search loans...",
            "New loan",
            LOANS,
            &[],
            None,
        ),
        ListKind::TaxSlabs => p(&[], "Search slabs...", "Add slab", TAX_SLABS, &[], None),
        ListKind::DeductionRules => p(&[], "Search deduction rules...", "Add deduction rule", DEDUCTION_RULES, &[], None),
        ListKind::Separations => p(
            &["All", "Submitted", "Approved", "Clearance", "Settled", "Rejected"],
            "Search requests...",
            "New request",
            SEPARATIONS,
            &[],
            None,
        ),
        _ => return None,
    })
}

/// The value of a record's field (blank when the list has no such field).
pub fn field<'a>(record: &'a MasterRecord, name: &str) -> &'a str {
    record.list.fields().iter().position(|f| *f == name).and_then(|i| record.values.get(i)).map_or("", String::as_str)
}

/// The artifact's `hrExp`: No expiry, Expired, Expiring soon or Valid.
pub fn validity(date: &str, today: NaiveDate) -> &'static str {
    match parse_date(date).ok() {
        None => "No expiry",
        Some(d) => match expiry_state(Some(d), today) {
            Expiry::Expired => "Expired",
            Expiry::Soon => "Expiring soon",
            Expiry::Ok => "Valid",
        },
    }
}

/// The artifact's `hrDaysLeft`.
pub fn days_left(date: &str, today: NaiveDate) -> String {
    match parse_date(date).ok() {
        None => "\u{2014}".into(),
        Some(d) => {
            let n = (d - today).num_days();
            if n < 0 {
                format!("{} days ago", -n)
            } else {
                format!("{n} days")
            }
        }
    }
}

fn number(text: &str) -> Decimal {
    text.trim().parse().unwrap_or_default()
}

/// Whole numbers without decimals ("14"), others as typed ("0.5").
fn plain(value: &str) -> String {
    let n = number(value);
    if n.fract().is_zero() {
        n.trunc().to_string()
    } else {
        n.normalize().to_string()
    }
}

/// Thousands separated, whole ("85,000").
pub fn grouped(value: &str) -> String {
    crate::frontend::components::card_blocks::group_thousands(&number(value).round().to_string())
}

fn hours_of(start: &str, end: &str, brk: &str) -> String {
    let minutes = |t: &str| -> Option<i64> {
        let (h, m) = t.split_once(':')?;
        Some(h.trim().parse::<i64>().ok()? * 60 + m.trim().parse::<i64>().ok()?)
    };
    let (Some(a), Some(b)) = (minutes(start), minutes(end)) else { return "\u{2014}".into() };
    let mut m = b - a;
    if m <= 0 {
        m += 1440;
    }
    let hours = Decimal::from(m - number(brk).round().to_string().parse::<i64>().unwrap_or(0)) / Decimal::from(60);
    plain(&hours.round_dp(2).to_string())
}

/// `Overnight` when a shift ends before it starts.
pub fn shift_kind(start: &str, end: &str) -> &'static str {
    if end < start {
        "Overnight"
    } else {
        "Day"
    }
}

const WEEKDAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

fn weekday(date: &str) -> String {
    use chrono::Datelike;
    parse_date(date).ok().map_or("\u{2014}".into(), |d| WEEKDAYS[d.weekday().num_days_from_monday() as usize].to_string())
}

/// What a status or yes/no word shows as: the pending steps read "Pending".
pub fn status_word(status: &str) -> &str {
    match status {
        "Pending Manager" | "Pending HR" | "Requested" => "Pending",
        "Paid out" => "Active",
        other => other,
    }
}

/// The pill tone of a word (`STC` of the artifact).
pub fn tone(word: &str) -> BadgeTone {
    match word {
        "Active" | "Paid" | "Yes" | "Valid" | "Settled" | "Matched" | "Earning" => BadgeTone::Positive,
        "Approved" | "Renewed" | "Clearance" | "Leave" => BadgeTone::Info,
        "Rejected" | "Cancelled" | "Expired" => BadgeTone::Negative,
        "Pending" | "Unpaid" | "Expiring soon" | "Submitted" | "Deduction" => BadgeTone::Warning,
        _ => BadgeTone::Neutral,
    }
}

/// What a record's data adds to its row: the company's pay basics.
#[derive(Debug, Clone, Default)]
pub struct Facts {
    /// `(employee name, basic salary)`.
    pub basics: Vec<(String, Decimal)>,
    /// Working days per month (26) and the overtime multiplier of the settings.
    pub working_days: u32,
    /// `(structure name, component names, earnings, deductions)`.
    pub structures: Vec<(String, String, usize, usize)>,
}

impl Facts {
    fn basic_of(&self, name: &str) -> Decimal {
        self.basics.iter().find(|(n, _)| n == name).map_or(Decimal::ZERO, |(_, b)| *b)
    }
}

/// The text of every column of a record, in the profile's order.
pub fn cells(record: &MasterRecord, today: NaiveDate, facts: &Facts) -> Vec<String> {
    let f = |name: &str| field(record, name);
    let dash = || "\u{2014}".to_string();
    let or_dash = |v: &str| if v.trim().is_empty() { dash() } else { v.to_string() };
    let active = status_word(&record.status).to_string();
    match record.list {
        ListKind::Shifts => vec![
            record.code.clone(),
            record.name.clone(),
            f("Start").into(),
            f("End").into(),
            hours_of(f("Start"), f("End"), f("Break minutes")),
            plain(f("Grace minutes")),
            plain(f("Break minutes")),
            shift_kind(f("Start"), f("End")).into(),
            "0".into(),
            active,
        ],
        ListKind::Holidays => vec![f("Date").into(), weekday(f("Date")), record.name.clone(), f("Type").into(), active],
        ListKind::LeaveTypes => vec![
            record.code.clone(),
            record.name.clone(),
            plain(f("Days per year")),
            if f("Paid") == "No" { "Unpaid".into() } else { "Paid".into() },
            plain(f("Carry forward days")),
            if f("Encashable") == "Yes" { "Yes".into() } else { "No".into() },
            active,
        ],
        ListKind::LeaveRequests => {
            let stage = match f("Status") {
                "Pending Manager" => format!("Level 1 of {}", or_levels(f("Levels"))),
                "Pending HR" => format!("Level 2 of {}", or_levels(f("Levels"))),
                _ => dash(),
            };
            vec![
                record.code.clone(),
                record.name.clone(),
                f("Leave type").into(),
                f("From").into(),
                f("To").into(),
                plain(f("Days")),
                stage,
                f("Reason").into(),
                status_word(f("Status")).into(),
            ]
        }
        ListKind::EmployeeDocuments => vec![
            record.code.clone(),
            record.name.clone(),
            f("Type").into(),
            f("Document").into(),
            f("Number").into(),
            f("Issue date").into(),
            or_dash(f("Expiry date")),
            days_left(f("Expiry date"), today),
            validity(f("Expiry date"), today).into(),
            or_dash(f("File name")),
            active,
        ],
        ListKind::Contracts => vec![
            record.code.clone(),
            record.name.clone(),
            f("Type").into(),
            f("Start date").into(),
            if f("End date").is_empty() { "Open".into() } else { f("End date").into() },
            plain(f("Probation days")),
            plain(f("Notice days")),
            if f("Status") != "Active" { f("Status").into() } else { validity(f("End date"), today).into() },
            active,
        ],
        ListKind::EmailTemplates => vec![
            record.code.clone(),
            record.name.clone(),
            f("Template type").into(),
            f("Subject").into(),
            or_dash(f("Language")),
            if f("Default") == "Yes" { "Default".into() } else { dash() },
            active,
        ],
        ListKind::BiometricDevices => vec![
            record.code.clone(),
            record.name.clone(),
            f("Type").into(),
            f("Location").into(),
            f("IP address").into(),
            "Never".into(),
            active,
        ],
        ListKind::Overtime => {
            let rate = crate::backend::master_lists::hr_rules::overtime_pay(
                facts.basic_of(&record.name),
                facts.working_days.max(1),
                number(f("Hours")),
                if f("Multiplier").is_empty() { Decimal::new(15, 1) } else { number(f("Multiplier")) },
            );
            vec![record.code.clone(), record.name.clone(), f("Month").into(), plain(f("Hours")), rate.to_string(), f("Status").into()]
        }
        ListKind::SalaryStructures => {
            let (parts, earn, ded) = facts
                .structures
                .iter()
                .find(|(n, ..)| *n == record.name)
                .map_or((String::new(), 0, 0), |(_, p, e, d)| (p.clone(), *e, *d));
            vec![record.code.clone(), record.name.clone(), parts, earn.to_string(), ded.to_string(), "0".into(), active]
        }
        ListKind::IncrementRules => vec![
            record.code.clone(),
            record.name.clone(),
            f("Type").into(),
            if f("Type") == "Percent" { format!("{}%", plain(f("Value"))) } else { grouped(f("Value")) },
            plain(f("Minimum months")),
            if f("Department").is_empty() { "All".into() } else { f("Department").into() },
            active,
        ],
        ListKind::Loans => vec![
            record.code.clone(),
            record.name.clone(),
            number(f("Amount")).to_string(),
            plain(f("Months")),
            number(f("Instalment")).to_string(),
            or_dash(f("Reason")),
            status_word(f("Status")).into(),
        ],
        ListKind::TaxSlabs => vec![
            number(f("From")).to_string(),
            if number(f("Up to")).is_zero() { "No limit".into() } else { crate::frontend::views::workflows::workflow_view::money(f("Up to")) },
            format!("{}%", plain(f("Rate %"))),
            number(f("Fixed tax")).to_string(),
        ],
        ListKind::DeductionRules => vec![
            record.code.clone(),
            record.name.clone(),
            if f("Kind") == "Percent" { "Percent of gross".into() } else { f("Kind").into() },
            if f("Kind") == "Fixed" { grouped(f("Value")) } else { format!("{}%", plain(f("Value"))) },
            if number(f("Monthly cap")).is_zero() { "None".into() } else { grouped(f("Monthly cap")) },
            if f("Active") == "No" { "Inactive".into() } else { "Active".into() },
        ],
        ListKind::Separations => vec![
            record.code.clone(),
            record.name.clone(),
            f("Type").into(),
            f("Request date").into(),
            f("Last working day").into(),
            f("Reason").into(),
            clearance_count(f("Clearance")),
            "0".into(),
            f("Status").into(),
        ],
        _ => vec![record.code.clone(), record.name.clone()],
    }
}

fn or_levels(levels: &str) -> &str {
    if levels.is_empty() {
        "2"
    } else {
        levels
    }
}

/// "2 of 4": the clearance steps that are done (`IT,Finance: done` style text).
pub fn clearance_count(text: &str) -> String {
    let done = text.split(',').filter(|part| part.trim().to_lowercase().contains("done")).count();
    format!("{done} of 4")
}

/// Whether the record belongs to a status tab (`All` always does).
pub fn in_tab(record: &MasterRecord, tab: &str, today: NaiveDate) -> bool {
    if tab == "All" {
        return true;
    }
    let f = |name: &str| field(record, name);
    match record.list {
        ListKind::Holidays => {
            let upcoming = parse_date(f("Date")).map(|d| d >= today).unwrap_or(false);
            (tab == "Upcoming") == upcoming
        }
        ListKind::EmployeeDocuments => validity(f("Expiry date"), today) == tab,
        ListKind::Contracts => f("Status") == tab,
        ListKind::EmailTemplates => f("Template type").eq_ignore_ascii_case(tab),
        ListKind::LeaveRequests => status_word(f("Status")) == tab,
        ListKind::Overtime | ListKind::Separations => f("Status") == tab,
        ListKind::Loans => status_word(f("Status")) == tab || (tab == "Approved" && f("Status") == "Approved"),
        _ => true,
    }
}

/// Whether a record passes the filter's chosen value.
pub fn passes(record: &MasterRecord, filter: &Filter, value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    match filter.source {
        Source::Names => record.name == value,
        Source::Field(name) => field(record, name) == value,
        Source::Fixed(_) => field(record, "Type") == value,
    }
}

/// The choices of a filter, the first being "all".
pub fn choices(records: &[MasterRecord], filter: &Filter) -> Vec<String> {
    let mut out = vec![filter.label.to_string()];
    match filter.source {
        Source::Fixed(list) => out.extend(list.iter().map(|s| s.to_string())),
        Source::Names => {
            for r in records {
                if !out.contains(&r.name) {
                    out.push(r.name.clone());
                }
            }
        }
        Source::Field(name) => {
            let mut seen: Vec<String> = records.iter().map(|r| field(r, name).to_string()).filter(|v| !v.is_empty()).collect();
            seen.sort();
            seen.dedup();
            out.extend(seen);
        }
    }
    out
}

/// The buttons at the end of a row, left to right (`rowBtns`).
pub fn buttons(record: &MasterRecord) -> Vec<(&'static str, Do, Look)> {
    let status = field(record, "Status");
    let edit = ("Edit", Do::Edit, Look::Outline);
    let delete = ("Delete", Do::Delete, Look::Destructive);
    match record.list {
        ListKind::LeaveRequests => match status {
            "Pending Manager" | "Pending HR" => vec![("Approve", Do::Step("Approve"), Look::Primary), ("Reject", Do::Step("Reject"), Look::Destructive)],
            "Approved" => vec![("Cancel", Do::Step("Cancel"), Look::Outline)],
            _ => vec![],
        },
        ListKind::Overtime => match status {
            "Pending" => vec![("Approve", Do::Step("Approve"), Look::Primary), ("Reject", Do::Step("Reject"), Look::Destructive)],
            _ => vec![],
        },
        ListKind::Contracts => {
            let mut out = vec![edit];
            if status == "Active" && !field(record, "End date").is_empty() {
                out.push(("Renew", Do::Step("Renew"), Look::Primary));
            }
            out.push(delete);
            out
        }
        ListKind::Loans => match status {
            "Requested" => vec![("Approve", Do::Step("Approve"), Look::Primary), ("Reject", Do::Step("Reject"), Look::Destructive), edit],
            "Approved" => vec![("Pay out", Do::Step("Pay out"), Look::Primary)],
            "Paid out" => vec![("Close", Do::Step("Close"), Look::Outline)],
            _ => vec![],
        },
        ListKind::Separations => match status {
            "Submitted" => vec![("Approve", Do::Step("Approve"), Look::Primary), ("Reject", Do::Step("Reject"), Look::Destructive)],
            "Approved" => vec![("Start clearance", Do::Step("Start clearance"), Look::Primary)],
            "Clearance" => vec![("Settle", Do::Step("Settle"), Look::Primary)],
            _ => vec![],
        },
        _ => vec![edit, delete],
    }
}

/// Whether ticking rows offers Delete Selected (the artifact's `bulk`).
pub fn bulk_delete(list: ListKind) -> bool {
    !matches!(list, ListKind::LeaveRequests | ListKind::Overtime | ListKind::Separations)
}

/// Whether the table has a tick column at all (`noBulk`).
pub fn has_ticks(list: ListKind) -> bool {
    !matches!(list, ListKind::Separations)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(list: ListKind, name: &str, values: &[(&str, &str)]) -> MasterRecord {
        let mut r = MasterRecord::new(1, list);
        r.code = "X-01".into();
        r.name = name.into();
        for (field, value) in values {
            let i = list.fields().iter().position(|f| f == field).unwrap();
            r.values[i] = (*value).into();
        }
        r
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn every_hr_list_has_a_cell_for_each_column() {
        for list in crate::backend::master_lists::ALL {
            let Some(profile) = of(list, false) else { continue };
            let r = MasterRecord::new(1, list);
            assert_eq!(cells(&r, day("2026-11-25"), &Facts::default()).len(), profile.columns.len(), "{list:?}");
        }
    }

    #[test]
    fn a_shift_reads_hours_break_and_overnight_like_the_artifact() {
        let day_shift = record(ListKind::Shifts, "Morning", &[("Start", "09:00"), ("End", "18:00"), ("Grace minutes", "10"), ("Break minutes", "60")]);
        let c = cells(&day_shift, day("2026-11-25"), &Facts::default());
        assert_eq!(&c[2..8], ["09:00", "18:00", "8", "10", "60", "Day"]);
        let night = record(ListKind::Shifts, "Night", &[("Start", "22:00"), ("End", "06:00"), ("Break minutes", "45")]);
        let c = cells(&night, day("2026-11-25"), &Facts::default());
        assert_eq!((c[4].as_str(), c[7].as_str()), ("7.25", "Overnight"));
    }

    #[test]
    fn documents_are_valid_expiring_expired_or_without_expiry() {
        let today = day("2026-11-25");
        assert_eq!(validity("", today), "No expiry");
        assert_eq!(validity("2026-11-15", today), "Expired");
        assert_eq!(validity("2026-12-20", today), "Expiring soon");
        assert_eq!(validity("2031-01-03", today), "Valid");
        assert_eq!(days_left("2026-11-15", today), "10 days ago");
        assert_eq!(days_left("2026-12-20", today), "25 days");
        let doc = record(ListKind::EmployeeDocuments, "Hira", &[("Expiry date", "2026-12-20")]);
        assert!(in_tab(&doc, "Expiring soon", today) && !in_tab(&doc, "Valid", today) && in_tab(&doc, "All", today));
    }

    #[test]
    fn leave_requests_show_the_stage_and_the_buttons_of_their_step() {
        let r = record(ListKind::LeaveRequests, "Sana", &[("Status", "Pending Manager"), ("Levels", "2")]);
        let c = cells(&r, day("2026-11-25"), &Facts::default());
        assert_eq!((c[6].as_str(), c[8].as_str()), ("Level 1 of 2", "Pending"));
        assert!(in_tab(&r, "Pending", day("2026-11-25")));
        let labels: Vec<_> = buttons(&r).iter().map(|b| b.0).collect();
        assert_eq!(labels, ["Approve", "Reject"]);
        let done = record(ListKind::LeaveRequests, "Sana", &[("Status", "Approved")]);
        assert_eq!(buttons(&done).iter().map(|b| b.0).collect::<Vec<_>>(), ["Cancel"]);
    }

    #[test]
    fn a_contract_offers_renew_only_while_active_with_an_end() {
        let r = record(ListKind::Contracts, "Hira", &[("Status", "Active"), ("End date", "2027-01-04")]);
        assert_eq!(buttons(&r).iter().map(|b| b.0).collect::<Vec<_>>(), ["Edit", "Renew", "Delete"]);
        let open = record(ListKind::Contracts, "Imran", &[("Status", "Active")]);
        assert_eq!(buttons(&open).iter().map(|b| b.0).collect::<Vec<_>>(), ["Edit", "Delete"]);
        assert_eq!(cells(&open, day("2026-11-25"), &Facts::default())[4], "Open");
    }

    #[test]
    fn overtime_amount_follows_the_basic_salary() {
        let facts = Facts { basics: vec![("Bilal".into(), Decimal::from(26_000))], working_days: 26, structures: Vec::new() };
        let r = record(ListKind::Overtime, "Bilal", &[("Hours", "8"), ("Multiplier", "1.5"), ("Status", "Pending")]);
        assert_eq!(cells(&r, day("2026-11-25"), &facts)[4].parse::<Decimal>().unwrap(), Decimal::from(1500));
    }

    #[test]
    fn filters_offer_the_distinct_values_and_narrow_the_rows() {
        let a = record(ListKind::LeaveRequests, "Sana", &[("Leave type", "Sick leave")]);
        let b = record(ListKind::LeaveRequests, "Hira", &[("Leave type", "Annual leave")]);
        let profile = of(ListKind::LeaveRequests, false).unwrap();
        let types = choices(&[a.clone(), b.clone()], &profile.filters[0]);
        assert_eq!(types, ["All leave types", "Annual leave", "Sick leave"]);
        assert!(passes(&a, &profile.filters[0], "Sick leave") && !passes(&b, &profile.filters[0], "Sick leave"));
        assert!(passes(&b, &profile.filters[1], ""));
        assert!(passes(&b, &profile.filters[1], "Hira") && !passes(&a, &profile.filters[1], "Hira"));
    }
}
