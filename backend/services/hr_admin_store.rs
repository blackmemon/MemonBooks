//! What HR Admin keeps beyond the generic lists: the biometric punch log
//! (Recent punches), the payroll run of each month (status and approval
//! steps) and the payslip template. Migration 2450.

use chrono::{NaiveDate, NaiveDateTime};
use rusqlite::{params, OptionalExtension};

use crate::backend::core::errors::{AppError, AppResult};
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2450,
    name: "hr_admin_store",
    sql: "CREATE TABLE biometric_punches (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            company_id  INTEGER NOT NULL REFERENCES companies(id),
            device      TEXT NOT NULL,
            code        TEXT NOT NULL,
            punched_at  TEXT NOT NULL,
            employee    TEXT NOT NULL DEFAULT '',
            result      TEXT NOT NULL
        );
        CREATE TABLE hr_payroll_runs (
            company_id   INTEGER NOT NULL REFERENCES companies(id),
            month        TEXT NOT NULL,
            status       TEXT NOT NULL DEFAULT 'Draft',
            submitted_on TEXT NOT NULL DEFAULT '',
            approved_on  TEXT NOT NULL DEFAULT '',
            approved_by  TEXT NOT NULL DEFAULT '',
            posted_on    TEXT NOT NULL DEFAULT '',
            paid_on      TEXT NOT NULL DEFAULT '',
            PRIMARY KEY (company_id, month)
        );
        CREATE TABLE payslip_template (
            company_id     INTEGER PRIMARY KEY REFERENCES companies(id),
            title          TEXT NOT NULL,
            language       TEXT NOT NULL,
            header         TEXT NOT NULL,
            footer         TEXT NOT NULL,
            show_company   INTEGER NOT NULL,
            show_attendance INTEGER NOT NULL,
            show_loan      INTEGER NOT NULL,
            show_leave     INTEGER NOT NULL,
            show_structure INTEGER NOT NULL,
            show_signature INTEGER NOT NULL
        );",
}];

fn invalid<T>(message: impl Into<String>) -> AppResult<T> {
    Err(AppError::Validation(message.into()))
}

// ------------------------------------------------------------- punches --

/// One stored punch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Punch {
    pub device: String,
    pub code: String,
    /// `YYYY-MM-DD HH:MM`.
    pub at: String,
    /// The employee's name, blank when the code is unknown.
    pub employee: String,
    /// `Matched` or `Unknown code`.
    pub result: String,
}

/// Every punch of a pasted log (`code, YYYY-MM-DD HH:MM`), unlike
/// `hr_rules::parse_punches` which keeps the first and last of each day.
pub fn parse_log(text: &str) -> (Vec<(String, NaiveDateTime)>, Vec<String>) {
    let (mut rows, mut bad) = (Vec::new(), Vec::new());
    for (i, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.to_lowercase().starts_with("code") {
            continue;
        }
        let parsed = line.split_once(',').and_then(|(code, when)| {
            let code = code.trim();
            let when = NaiveDateTime::parse_from_str(when.trim(), "%Y-%m-%d %H:%M").ok()?;
            (!code.is_empty()).then(|| (code.to_string(), when))
        });
        match parsed {
            Some(row) => rows.push(row),
            None => bad.push(format!("Line {}: expected `code, YYYY-MM-DD HH:MM`.", i + 1)),
        }
    }
    (rows, bad)
}

/// The two punches (in and out) the demo sync makes for the `index`-th active
/// employee on `day`, as a pasted-log text. Sundays make none.
pub fn simulated_log(codes: &[u32], day: NaiveDate) -> String {
    use chrono::Datelike;
    if day.weekday() == chrono::Weekday::Sun {
        return String::new();
    }
    let mut out = String::new();
    for (i, code) in codes.iter().enumerate() {
        let a = 9 * 60 + (i as i32 * 7) % 25 - 8;
        let b = 18 * 60 + (i as i32 * 3) % 20;
        for m in [a, b] {
            out.push_str(&format!("{code}, {day} {:02}:{:02}\n", m / 60, m % 60));
        }
    }
    out
}

// ------------------------------------------------------------ payroll runs --

pub const RUN_STATUSES: [&str; 5] = ["Draft", "Pending Approval", "Approved", "Posted", "Paid"];

/// The approval state of one month's payroll.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayrollRun {
    pub month: String,
    pub status: String,
    pub submitted_on: String,
    pub approved_on: String,
    pub approved_by: String,
    pub posted_on: String,
    pub paid_on: String,
}

impl PayrollRun {
    pub fn new(month: &str) -> Self {
        Self {
            month: month.to_string(),
            status: "Draft".into(),
            submitted_on: String::new(),
            approved_on: String::new(),
            approved_by: String::new(),
            posted_on: String::new(),
            paid_on: String::new(),
        }
    }

    /// Whether the step `action` can be taken now (the artifact's buttons).
    pub fn can(&self, action: RunAction) -> bool {
        let s = self.status.as_str();
        match action {
            RunAction::Submit => s == "Draft",
            RunAction::Approve => s == "Pending Approval",
            RunAction::SendBack => s == "Pending Approval" || s == "Approved",
            RunAction::Post => s == "Approved",
            RunAction::Pay => s == "Posted",
        }
    }

    /// The history lines: what happened and when.
    pub fn history(&self) -> Vec<(&'static str, String)> {
        let mut h = Vec::new();
        if !self.submitted_on.is_empty() {
            h.push(("Submitted", self.submitted_on.clone()));
        }
        if !self.approved_on.is_empty() {
            h.push(("Approved", format!("{} by {}", self.approved_on, self.approved_by)));
        }
        if !self.posted_on.is_empty() {
            h.push(("Posted to accounts", self.posted_on.clone()));
        }
        if !self.paid_on.is_empty() {
            h.push(("Paid", self.paid_on.clone()));
        }
        h
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunAction {
    Submit,
    Approve,
    SendBack,
    Post,
    Pay,
}

impl RunAction {
    pub const ALL: [RunAction; 5] = [Self::Submit, Self::Approve, Self::SendBack, Self::Post, Self::Pay];

    pub fn label(self) -> &'static str {
        match self {
            Self::Submit => "Submit for approval",
            Self::Approve => "Approve",
            Self::SendBack => "Send back",
            Self::Post => "Post to accounts",
            Self::Pay => "Mark as paid",
        }
    }
}

// ------------------------------------------------------ payslip template --

/// What appears on every payslip (the artifact's `hr.payslip`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PayslipTemplate {
    pub title: String,
    /// `en` or `ur`.
    pub language: String,
    pub header: String,
    pub footer: String,
    pub company: bool,
    pub attendance: bool,
    pub loan: bool,
    pub leave: bool,
    pub structure: bool,
    pub signature: bool,
}

impl Default for PayslipTemplate {
    fn default() -> Self {
        Self {
            title: "Payslip".into(),
            language: "en".into(),
            header: String::new(),
            footer: "This is a computer generated payslip.".into(),
            company: true,
            attendance: true,
            loan: true,
            leave: true,
            structure: false,
            signature: true,
        }
    }
}

#[derive(Clone)]
pub struct HrAdminStore {
    db: Database,
}

impl HrAdminStore {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// An HR setting of the company (`hr_levels`, `hr_ot_mult`, `hr_work_days`,
    /// `hr_tax_on`), or `default` while none is saved.
    pub fn config(&self, company: i64, key: &str, default: &str) -> String {
        self.db
            .with_connection(|c| {
                Ok(c.query_row("SELECT value FROM app_settings WHERE company_id=?1 AND key=?2", params![company, key], |r| r.get::<_, String>(0)).optional()?)
            })
            .unwrap_or(None)
            .unwrap_or_else(|| default.to_string())
    }

    pub fn set_config(&self, company: i64, key: &str, value: &str) -> AppResult<()> {
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO app_settings(company_id, key, value) VALUES (?1,?2,?3) ON CONFLICT(company_id, key) DO UPDATE SET value=excluded.value",
                params![company, key, value.trim()],
            )?;
            Ok(())
        })
    }

    /// Stores a pasted log's punches against `device`. `names` maps an
    /// employee code to the employee's name; other codes are `Unknown code`.
    /// Returns how many punches were stored; the device's name must be given.
    pub fn record_punches(&self, company: i64, device: &str, rows: &[(String, NaiveDateTime)], name_of: &dyn Fn(&str) -> Option<String>) -> AppResult<usize> {
        if device.trim().is_empty() {
            return invalid("Add a device first.");
        }
        self.db.with_connection(|c| {
            for (code, at) in rows {
                let who = name_of(code);
                c.execute(
                    "INSERT INTO biometric_punches(company_id, device, code, punched_at, employee, result) VALUES (?1,?2,?3,?4,?5,?6)",
                    params![
                        company,
                        device,
                        code,
                        at.format("%Y-%m-%d %H:%M").to_string(),
                        who.clone().unwrap_or_default(),
                        if who.is_some() { "Matched" } else { "Unknown code" }
                    ],
                )?;
            }
            Ok(())
        })?;
        Ok(rows.len())
    }

    /// The newest punches first, at most `limit`.
    pub fn recent_punches(&self, company: i64, limit: usize) -> Vec<Punch> {
        self.db
            .with_connection(|c| {
                let mut s = c.prepare(
                    "SELECT device, code, punched_at, employee, result FROM biometric_punches
                     WHERE company_id=?1 ORDER BY id DESC LIMIT ?2",
                )?;
                let rows = s
                    .query_map(params![company, limit as i64], |r| {
                        Ok(Punch { device: r.get(0)?, code: r.get(1)?, at: r.get(2)?, employee: r.get(3)?, result: r.get(4)? })
                    })?
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(rows)
            })
            .unwrap_or_default()
    }

    pub fn run(&self, company: i64, month: &str) -> PayrollRun {
        self.db
            .with_connection(|c| {
                Ok(c.query_row(
                    "SELECT status, submitted_on, approved_on, approved_by, posted_on, paid_on FROM hr_payroll_runs WHERE company_id=?1 AND month=?2",
                    params![company, month],
                    |r| {
                        Ok(PayrollRun {
                            month: month.to_string(),
                            status: r.get(0)?,
                            submitted_on: r.get(1)?,
                            approved_on: r.get(2)?,
                            approved_by: r.get(3)?,
                            posted_on: r.get(4)?,
                            paid_on: r.get(5)?,
                        })
                    },
                )
                .optional()?)
            })
            .ok()
            .flatten()
            .unwrap_or_else(|| PayrollRun::new(month))
    }

    fn save_run(&self, company: i64, run: &PayrollRun) -> AppResult<()> {
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO hr_payroll_runs(company_id, month, status, submitted_on, approved_on, approved_by, posted_on, paid_on)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8)
                 ON CONFLICT(company_id, month) DO UPDATE SET status=excluded.status, submitted_on=excluded.submitted_on,
                   approved_on=excluded.approved_on, approved_by=excluded.approved_by, posted_on=excluded.posted_on, paid_on=excluded.paid_on",
                params![company, run.month, run.status, run.submitted_on, run.approved_on, run.approved_by, run.posted_on, run.paid_on],
            )?;
            Ok(())
        })
    }

    /// Takes one step of the month's run: Draft, Submit, Pending Approval,
    /// Approve, Approved, Post, Posted, Pay, Paid; Send back returns to Draft
    /// and clears the later steps.
    pub fn step(&self, company: i64, month: &str, action: RunAction, who: &str, today: NaiveDate) -> AppResult<PayrollRun> {
        let mut run = self.run(company, month);
        if !run.can(action) {
            return invalid(format!("{} is not possible while the run is {}.", action.label(), run.status));
        }
        let on = today.to_string();
        match action {
            RunAction::Submit => {
                run.status = "Pending Approval".into();
                run.submitted_on = on;
            }
            RunAction::Approve => {
                run.status = "Approved".into();
                run.approved_on = on;
                run.approved_by = who.to_string();
            }
            RunAction::SendBack => {
                run = PayrollRun::new(month);
            }
            RunAction::Post => {
                run.status = "Posted".into();
                run.posted_on = on;
            }
            RunAction::Pay => {
                run.status = "Paid".into();
                run.paid_on = on;
            }
        }
        self.save_run(company, &run)?;
        Ok(run)
    }

    pub fn template(&self, company: i64) -> PayslipTemplate {
        self.db
            .with_connection(|c| {
                Ok(c.query_row(
                    "SELECT title, language, header, footer, show_company, show_attendance, show_loan, show_leave, show_structure, show_signature
                     FROM payslip_template WHERE company_id=?1",
                    params![company],
                    |r| {
                        Ok(PayslipTemplate {
                            title: r.get(0)?,
                            language: r.get(1)?,
                            header: r.get(2)?,
                            footer: r.get(3)?,
                            company: r.get(4)?,
                            attendance: r.get(5)?,
                            loan: r.get(6)?,
                            leave: r.get(7)?,
                            structure: r.get(8)?,
                            signature: r.get(9)?,
                        })
                    },
                )
                .optional()?)
            })
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn save_template(&self, company: i64, t: &PayslipTemplate) -> AppResult<()> {
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO payslip_template(company_id, title, language, header, footer, show_company, show_attendance, show_loan, show_leave, show_structure, show_signature)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)
                 ON CONFLICT(company_id) DO UPDATE SET title=excluded.title, language=excluded.language, header=excluded.header, footer=excluded.footer,
                   show_company=excluded.show_company, show_attendance=excluded.show_attendance, show_loan=excluded.show_loan,
                   show_leave=excluded.show_leave, show_structure=excluded.show_structure, show_signature=excluded.show_signature",
                params![company, t.title, t.language, t.header, t.footer, t.company, t.attendance, t.loan, t.leave, t.structure, t.signature],
            )?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> HrAdminStore {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR'), ('B','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        HrAdminStore::new(db)
    }

    fn day(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    #[test]
    fn a_log_is_read_line_by_line_and_bad_lines_are_named() {
        let (rows, bad) = parse_log("code, time\n3, 2026-11-25 08:57\n\nx\n4, 2026-11-25 9:00");
        assert_eq!(rows.len(), 2, "a one-digit hour is accepted");
        assert_eq!(rows[0].0, "3");
        assert_eq!(bad.len(), 1);
        assert!(bad[0].starts_with("Line 4"));
    }

    #[test]
    fn punches_are_stored_newest_first_with_their_result() {
        let s = store();
        let (rows, _) = parse_log("3, 2026-11-25 08:57\n9, 2026-11-25 09:10");
        let n = s.record_punches(1, "Front door", &rows, &|c| (c == "3").then(|| "Hira Malik".to_string())).unwrap();
        assert_eq!(n, 2);
        let recent = s.recent_punches(1, 10);
        assert_eq!(recent[0].code, "9");
        assert_eq!(recent[0].result, "Unknown code");
        assert_eq!(recent[1].employee, "Hira Malik");
        assert_eq!(recent[1].result, "Matched");
        assert!(s.recent_punches(2, 10).is_empty(), "per company");
        assert_eq!(s.recent_punches(1, 1).len(), 1);
        assert!(s.record_punches(1, " ", &rows, &|_| None).is_err());
    }

    #[test]
    fn the_demo_sync_makes_an_in_and_an_out_punch_but_none_on_sunday() {
        let text = simulated_log(&[1, 2], day("2026-11-25"));
        assert_eq!(text.lines().count(), 4);
        assert!(parse_log(&text).1.is_empty());
        assert!(simulated_log(&[1], day("2026-11-29")).is_empty());
    }

    #[test]
    fn a_payroll_run_goes_through_its_steps_in_order() {
        let s = store();
        let d = day("2026-11-28");
        assert_eq!(s.run(1, "2026-11").status, "Draft");
        assert!(s.step(1, "2026-11", RunAction::Approve, "Admin", d).is_err());
        assert!(s.step(1, "2026-11", RunAction::Pay, "Admin", d).is_err());
        s.step(1, "2026-11", RunAction::Submit, "Admin", d).unwrap();
        let r = s.step(1, "2026-11", RunAction::Approve, "Fatima", d).unwrap();
        assert_eq!(r.status, "Approved");
        assert_eq!(r.history(), vec![("Submitted", "2026-11-28".to_string()), ("Approved", "2026-11-28 by Fatima".to_string())]);
        s.step(1, "2026-11", RunAction::Post, "Admin", d).unwrap();
        assert!(s.step(1, "2026-11", RunAction::SendBack, "Admin", d).is_err(), "posted runs do not go back");
        let r = s.step(1, "2026-11", RunAction::Pay, "Admin", d).unwrap();
        assert_eq!(r.status, "Paid");
        assert_eq!(s.run(1, "2026-11"), r, "saved");
        assert_eq!(s.run(1, "2026-10").status, "Draft", "per month");
        assert_eq!(s.run(2, "2026-11").status, "Draft", "per company");
    }

    #[test]
    fn sending_back_clears_the_steps() {
        let s = store();
        let d = day("2026-11-28");
        s.step(1, "2026-11", RunAction::Submit, "A", d).unwrap();
        let r = s.step(1, "2026-11", RunAction::SendBack, "A", d).unwrap();
        assert_eq!(r, PayrollRun::new("2026-11"));
    }

    #[test]
    fn the_payslip_template_has_the_artifacts_defaults_and_is_saved_per_company() {
        let s = store();
        let t = s.template(1);
        assert_eq!(t.title, "Payslip");
        assert!(t.company && t.attendance && t.loan && t.leave && t.signature && !t.structure);
        let mut t2 = t.clone();
        t2.title = "Salary slip".into();
        t2.company = false;
        t2.structure = true;
        t2.footer = String::new();
        s.save_template(1, &t2).unwrap();
        assert_eq!(s.template(1), t2);
        assert_eq!(s.template(2), t, "other company untouched");
    }
}
