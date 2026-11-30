//! HR Admin on top of the generic lists: saving a record runs the rules of its
//! list (leave days and balance, loan limits, lunch seats, contract dates), and
//! `act` moves a record through its workflow (approve, reject, cancel, pay out,
//! renew, settle) with the history kept.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::master_lists::hr_rules::{self, LeaveAction};
use crate::backend::master_lists::{ListKind, MasterListRepository, MasterRecord};
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::services::document_service::DocumentService;
use crate::backend::services::hr_admin_store;
use crate::backend::transactions::documents::{parse_date, Document, Kind};
use crate::backend::transactions::transaction::Transaction;
use crate::backend::transactions::transaction_lines::TransactionLine;
use crate::backend::transactions::transaction_types::TransactionType;
use crate::database::database::Database;

/// A step a record can take; the button label is the action's name.
pub const APPROVE: &str = "Approve";
pub const REJECT: &str = "Reject";
pub const CANCEL: &str = "Cancel";
pub const PAY_OUT: &str = "Pay out";
pub const CLOSE: &str = "Close";
pub const RENEW: &str = "Renew";
pub const START_CLEARANCE: &str = "Start clearance";
pub const SETTLE: &str = "Settle";

fn invalid<T>(message: impl Into<String>) -> AppResult<T> {
    Err(AppError::Validation(message.into()))
}

fn field<'a>(record: &'a MasterRecord, name: &str) -> &'a str {
    record
        .list
        .fields()
        .iter()
        .position(|f| *f == name)
        .and_then(|i| record.values.get(i))
        .map_or("", String::as_str)
}

fn set_field(record: &mut MasterRecord, name: &str, value: impl Into<String>) {
    if let Some(i) = record.list.fields().iter().position(|f| *f == name) {
        if record.values.len() <= i {
            record.values.resize(i + 1, String::new());
        }
        record.values[i] = value.into();
    }
}

fn dec(text: &str) -> Decimal {
    text.trim().parse().unwrap_or_default()
}

/// One employee an increment rule would raise on a given date.
#[derive(Debug, Clone, PartialEq)]
pub struct EligibleIncrement {
    pub employee_id: i64,
    pub name: String,
    pub department: String,
    /// The last increment date, or the hire date when there is none.
    pub since: String,
    pub months: i64,
    pub basic: Decimal,
    pub increase: Decimal,
    pub new_basic: Decimal,
}

/// One leave type's balance for an employee in a year.
#[derive(Debug, Clone, PartialEq)]
pub struct LeaveBalance {
    pub leave_type: String,
    pub entitled: Decimal,
    pub used: Decimal,
    pub pending: Decimal,
    pub balance: Decimal,
}

/// One line of "My requests".
#[derive(Debug, Clone, PartialEq)]
pub struct PortalRequest {
    pub kind: String,
    pub details: String,
    pub status: String,
    /// The leave request that can still be cancelled by the employee.
    pub cancel: Option<MasterRecord>,
}

/// Everything an employee sees about themselves (the artifact's
/// self-service page).
#[derive(Debug, Clone, PartialEq)]
pub struct Portal {
    pub name: String,
    pub profile: Vec<(&'static str, String)>,
    pub net_pay: Decimal,
    pub gross_pay: Decimal,
    pub leave: Vec<LeaveBalance>,
    pub loan_balance: Decimal,
    pub active_loans: usize,
    pub open_requests: usize,
    /// Days in the month per attendance status.
    pub attendance: Vec<(&'static str, usize)>,
    pub requests: Vec<PortalRequest>,
}

/// Whole months from `from` to `to`, not counting a month that is not yet
/// complete (the artifact's `hrIncList`).
pub fn months_between(from: NaiveDate, to: NaiveDate) -> i64 {
    use chrono::Datelike;
    let months = (to.year() - from.year()) as i64 * 12 + to.month() as i64 - from.month() as i64;
    months - i64::from(to.day() < from.day())
}

#[derive(Clone)]
pub struct HrService {
    db: Database,
    lists: MasterListRepository,
}

impl HrService {
    pub fn new(db: Database) -> Self {
        Self {
            lists: MasterListRepository::new(db.clone()),
            db,
        }
    }

    pub fn list(&self, company: i64, list: ListKind) -> AppResult<Vec<MasterRecord>> {
        self.lists.list(company, list)
    }

    /// `(employee number, name, basic salary)` of every employee record.
    pub fn employees(&self, company: i64) -> Vec<(String, String, Decimal)> {
        DocumentService::new(self.db.clone())
            .list(company, Kind::Employee)
            .unwrap_or_default()
            .into_iter()
            .map(|e| {
                (
                    e.number.clone(),
                    format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string(),
                    dec(e.get("Basic Salary / Hourly Rate")),
                )
            })
            .collect()
    }

    /// The shift an employee works: the one named in their own "Shift" field,
    /// or the first active shift when none is set (or the name is gone), as
    /// every employee had before shifts were per employee.
    pub fn shift_of(&self, company: i64, employee: &Document) -> Option<MasterRecord> {
        let shifts: Vec<MasterRecord> = self
            .lists
            .list(company, ListKind::Shifts)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.status != "Inactive")
            .collect();
        let own = employee.get("Shift").trim();
        shifts
            .iter()
            .find(|s| !own.is_empty() && s.name == own)
            .or_else(|| shifts.first())
            .cloned()
    }

    fn basic_of(&self, company: i64, name: &str) -> Decimal {
        self.employees(company)
            .into_iter()
            .find(|(_, n, _)| n == name)
            .map(|(_, _, basic)| basic)
            .unwrap_or_default()
    }

    fn holidays(&self, company: i64) -> Vec<NaiveDate> {
        self.lists
            .list(company, ListKind::Holidays)
            .unwrap_or_default()
            .iter()
            .filter_map(|h| parse_date(field(h, "Date")).ok())
            .collect()
    }

    /// Active employees `rule` raises on `on`: those whose months since their
    /// last increment (or hire date) reach the rule's minimum.
    pub fn eligible_increments(
        &self,
        company: i64,
        rule: &MasterRecord,
        on: NaiveDate,
    ) -> AppResult<Vec<EligibleIncrement>> {
        let min_months = dec(field(rule, "Minimum months"));
        let value = dec(field(rule, "Value"));
        let percent = field(rule, "Type") != "Amount";
        let department = field(rule, "Department");
        let history = self.lists.list(company, ListKind::EmployeeIncrements)?;
        let mut out = Vec::new();
        for e in DocumentService::new(self.db.clone()).list(company, Kind::Employee)? {
            let name = format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string();
            if e.status != "Active" || (!department.is_empty() && e.get("Department") != department) {
                continue;
            }
            let last_increment = history
                .iter()
                .filter(|h| h.name == name)
                .filter_map(|h| parse_date(field(h, "Effective date")).ok())
                .max();
            let Some(since) = last_increment.or_else(|| parse_date(e.get("Hire Date")).ok()) else {
                continue;
            };
            let months = months_between(since, on);
            if Decimal::from(months) < min_months {
                continue;
            }
            let basic = dec(e.get("Basic Salary / Hourly Rate"));
            let increase = if percent { basic * value / Decimal::from(100) } else { value }.round_dp(2);
            out.push(EligibleIncrement {
                employee_id: e.id.unwrap_or_default(),
                name,
                department: e.get("Department").to_string(),
                since: since.to_string(),
                months,
                basic,
                increase,
                new_basic: basic + increase,
            });
        }
        Ok(out)
    }

    /// An employee's own data for `month` (`YYYY-MM`): pay, leave balances,
    /// loans, attendance and requests. Only that employee's records.
    pub fn portal(&self, company: i64, employee: &Document, month: &str) -> AppResult<Portal> {
        let name = format!("{} {}", employee.get("First Name"), employee.get("Last Name")).trim().to_string();
        let mine = |list: ListKind| -> AppResult<Vec<MasterRecord>> {
            Ok(self.lists.list(company, list)?.into_iter().filter(|r| r.name == name).collect())
        };
        let documents = DocumentService::new(self.db.clone());
        let payroll = documents.payroll_for(employee, month)?;
        let year = month.get(..4).unwrap_or_default();
        let leaves = mine(ListKind::LeaveRequests)?;
        let leave = self
            .lists
            .list(company, ListKind::LeaveTypes)?
            .into_iter()
            .filter(|t| t.status != "Inactive")
            .map(|t| {
                let days = |statuses: &[&str]| -> Decimal {
                    leaves
                        .iter()
                        .filter(|r| field(r, "Leave type") == t.name && field(r, "From").starts_with(year))
                        .filter(|r| statuses.contains(&field(r, "Status")))
                        .map(|r| dec(field(r, "Days")))
                        .sum()
                };
                let (entitled, used, pending) = (dec(field(&t, "Days per year")), days(&["Approved"]), days(&["Pending Manager", "Pending HR"]));
                LeaveBalance { leave_type: t.name.clone(), entitled, used, pending, balance: entitled - used - pending }
            })
            .collect();
        let loans = mine(ListKind::Loans)?;
        let recovered: Decimal = documents
            .list(company, Kind::Payroll)?
            .iter()
            .filter(|p| p.get("Employee Name") == name)
            .map(|p| dec(p.get("Loan Deduction")))
            .sum();
        let paid_out: Vec<&MasterRecord> = loans.iter().filter(|l| field(l, "Status") == "Paid out").collect();
        let loan_balance = (paid_out.iter().map(|l| dec(field(l, "Amount"))).sum::<Decimal>() - recovered).max(Decimal::ZERO);
        let separations = mine(ListKind::Separations)?;
        let open_requests = leaves.iter().filter(|r| field(r, "Status").starts_with("Pending")).count()
            + loans.iter().filter(|l| field(l, "Status") == "Requested").count()
            + separations.iter().filter(|s| !matches!(field(s, "Status"), "Settled" | "Rejected")).count();
        let attendance = ["Present", "Late", "Half Day", "Leave", "Absent"]
            .into_iter()
            .map(|status| {
                let days = mine(ListKind::Attendance).unwrap_or_default().iter()
                    .filter(|r| field(r, "Date").starts_with(month) && field(r, "Status") == status)
                    .count();
                (status, days)
            })
            .collect();
        let mut requests: Vec<PortalRequest> = leaves
            .iter()
            .map(|r| PortalRequest {
                kind: format!("Leave {}", r.code),
                details: format!("{} to {} ({} day(s))", field(r, "From"), field(r, "To"), field(r, "Days")),
                status: field(r, "Status").to_string(),
                cancel: field(r, "Status").starts_with("Pending").then(|| r.clone()),
            })
            .collect();
        requests.extend(loans.iter().map(|l| PortalRequest {
            kind: format!("{} {}", field(l, "Kind"), l.code),
            details: format!("{} in {} instalment(s)", field(l, "Amount"), field(l, "Months")),
            status: field(l, "Status").to_string(),
            cancel: None,
        }));
        requests.extend(separations.iter().map(|s| PortalRequest {
            kind: format!("{} {}", field(s, "Type"), s.code),
            details: format!("Last day {}", field(s, "Last working day")),
            status: field(s, "Status").to_string(),
            cancel: None,
        }));
        let shift = self
            .shift_of(company, employee)
            .map(|sh| format!("{} ({} to {})", sh.name, field(&sh, "Start"), field(&sh, "End")))
            .unwrap_or_default();
        let profile = vec![
            ("Employee ID", employee.number.clone()),
            ("Designation", employee.get("Designation").to_string()),
            ("Department", employee.get("Department").to_string()),
            ("Joined", employee.get("Hire Date").to_string()),
            ("Phone", employee.get("Mobile No").to_string()),
            ("Email", employee.get("Email Address").to_string()),
            ("Today's shift", shift),
        ];
        Ok(Portal {
            name,
            profile,
            net_pay: dec(payroll.get("Net Pay")),
            gross_pay: dec(payroll.get("Gross Salary")),
            leave,
            loan_balance,
            active_loans: paid_out.len(),
            open_requests,
            attendance,
            requests,
        })
    }

    /// Why a run cannot be applied: a message, or `None` when it can.
    pub fn increment_block(
        rule: Option<&MasterRecord>,
        eligible: usize,
        on: NaiveDate,
        today: NaiveDate,
    ) -> Option<&'static str> {
        use chrono::Datelike;
        if rule.is_none() {
            Some("Add an active rule first.")
        } else if on < NaiveDate::from_ymd_opt(today.year(), today.month(), 1).unwrap_or(today) {
            Some("The effective date cannot be before the current month.")
        } else if eligible == 0 {
            Some("No employee qualifies on this date.")
        } else {
            None
        }
    }

    /// Applies `rule` on `on`: raises each eligible employee's basic salary,
    /// records each increase in their history, and records the run.
    pub fn apply_increments(
        &self,
        company: i64,
        today: NaiveDate,
        rule: &MasterRecord,
        on: NaiveDate,
    ) -> AppResult<MasterRecord> {
        let eligible = self.eligible_increments(company, rule, on)?;
        if let Some(why) = Self::increment_block(Some(rule), eligible.len(), on, today) {
            return invalid(why);
        }
        let documents = DocumentService::new(self.db.clone());
        for e in &eligible {
            let mut employee = documents.get(company, e.employee_id)?;
            employee.set("Basic Salary / Hourly Rate", e.new_basic.normalize().to_string());
            documents.save(&employee)?;
            let mut entry = MasterRecord::new(company, ListKind::EmployeeIncrements);
            entry.name = e.name.clone();
            entry.values = vec![
                on.to_string(),
                e.basic.to_string(),
                e.increase.to_string(),
                e.new_basic.to_string(),
                format!("Automatic: {}", rule.name),
            ];
            self.lists.save(&entry)?;
        }
        let mut run = MasterRecord::new(company, ListKind::IncrementRuns);
        run.name = format!(
            "IN-{:02}",
            self.lists.list(company, ListKind::IncrementRuns)?.len() + 1
        );
        run.values = vec![
            on.to_string(),
            rule.name.clone(),
            eligible.len().to_string(),
            eligible.iter().map(|e| e.increase).sum::<Decimal>().to_string(),
        ];
        self.lists.save(&run)
    }

    /// One employee's increment (artifact `incrDlg`): a signed amount or percent
    /// of the current basic, a reason, an effective date. Raises (or cuts) the
    /// basic and appends the history entry, which is never edited.
    pub fn add_increment(
        &self,
        company: i64,
        employee_id: i64,
        on: NaiveDate,
        percent: bool,
        value: Decimal,
        reason: &str,
    ) -> AppResult<MasterRecord> {
        if value.is_zero() {
            return invalid("Enter an amount or percent other than zero.");
        }
        if reason.trim().is_empty() {
            return invalid("A reason is required.");
        }
        let documents = DocumentService::new(self.db.clone());
        let mut employee = documents.get(company, employee_id)?;
        let basic = dec(employee.get("Basic Salary / Hourly Rate"));
        let change = if percent { basic * value / Decimal::from(100) } else { value }.round_dp(2);
        let next = basic + change;
        if next <= Decimal::ZERO {
            return invalid("The new basic salary must be above zero.");
        }
        employee.set("Basic Salary / Hourly Rate", next.normalize().to_string());
        documents.save(&employee)?;
        let mut entry = MasterRecord::new(company, ListKind::EmployeeIncrements);
        entry.name = format!("{} {}", employee.get("First Name"), employee.get("Last Name")).trim().to_string();
        entry.values = vec![on.to_string(), basic.to_string(), change.to_string(), next.to_string(), reason.trim().to_string()];
        self.lists.save(&entry)
    }

    /// Which actions the record can take now.
    pub fn actions(record: &MasterRecord) -> Vec<&'static str> {
        if record.id.is_none() {
            return vec![];
        }
        match record.list {
            ListKind::LeaveRequests => match field(record, "Status") {
                "Pending Manager" | "Pending HR" => vec![APPROVE, REJECT, CANCEL],
                "Approved" => vec![CANCEL],
                _ => vec![],
            },
            ListKind::Overtime => match field(record, "Status") {
                "Pending" => vec![APPROVE, REJECT],
                _ => vec![],
            },
            ListKind::Loans => match field(record, "Status") {
                "Requested" => vec![APPROVE, REJECT],
                "Approved" => vec![PAY_OUT],
                "Paid out" => vec![CLOSE],
                _ => vec![],
            },
            ListKind::Contracts => match field(record, "Status") {
                "Active" => vec![RENEW],
                _ => vec![],
            },
            ListKind::Separations => match field(record, "Status") {
                "Submitted" => vec![APPROVE, REJECT],
                "Approved" => vec![START_CLEARANCE],
                "Clearance" => vec![SETTLE],
                _ => vec![],
            },
            _ => vec![],
        }
    }

    /// Saves a record after the rules of its list.
    pub fn save(&self, company: i64, who: &str, today: NaiveDate, record: &MasterRecord) -> AppResult<MasterRecord> {
        let mut record = record.clone();
        match record.list {
            ListKind::LeaveRequests => self.prepare_leave(company, who, today, &mut record)?,
            ListKind::Loans => self.prepare_loan(company, &mut record)?,
            ListKind::LunchBookings => self.check_lunch(company, &record)?,
            ListKind::Contracts => {
                let start = parse_date(field(&record, "Start date"))?;
                let end = (!field(&record, "End date").is_empty())
                    .then(|| parse_date(field(&record, "End date")))
                    .transpose()?;
                hr_rules::validate_contract(field(&record, "Type"), start, end)?;
            }
            ListKind::Overtime => {
                if field(&record, "Status").is_empty() {
                    set_field(&mut record, "Status", "Pending");
                }
            }
            ListKind::Separations => {
                if field(&record, "Status").is_empty() {
                    set_field(&mut record, "Status", "Submitted");
                }
                let open = self.lists.list(company, ListKind::Separations)?.into_iter().any(|s| {
                    s.id != record.id
                        && s.name == record.name
                        && !matches!(field(&s, "Status"), "Settled" | "Rejected")
                });
                if open {
                    return invalid("This employee already has an open separation request.");
                }
            }
            _ => {}
        }
        self.lists.save(&record)
    }

    fn prepare_leave(&self, company: i64, _who: &str, _today: NaiveDate, record: &mut MasterRecord) -> AppResult<()> {
        if record.name.trim().is_empty() {
            return invalid("Choose the employee.");
        }
        let from = parse_date(field(record, "From"))?;
        let to = parse_date(field(record, "To"))?;
        let types = self.lists.list(company, ListKind::LeaveTypes)?;
        let kind = types
            .iter()
            .find(|t| t.name == field(record, "Leave type"))
            .ok_or_else(|| AppError::Validation("Choose a leave type.".into()))?;
        let per_year = dec(field(kind, "Days per year"));
        let paid = field(kind, "Paid") != "No";
        let all = self.lists.list(company, ListKind::LeaveRequests)?;
        let mine: Vec<&MasterRecord> = all
            .iter()
            .filter(|r| r.id != record.id && r.name == record.name && !matches!(field(r, "Status"), "Rejected" | "Cancelled"))
            .collect();
        let ranges: Vec<(NaiveDate, NaiveDate)> = mine
            .iter()
            .filter_map(|r| Some((parse_date(field(r, "From")).ok()?, parse_date(field(r, "To")).ok()?)))
            .collect();
        let taken: Decimal = mine
            .iter()
            .filter(|r| field(r, "Leave type") == kind.name)
            .map(|r| dec(field(r, "Days")))
            .sum();
        let days = hr_rules::validate_leave(from, to, &self.holidays(company), &ranges, paid, per_year, taken)?;
        set_field(record, "Days", days.to_string());
        if field(record, "Levels").is_empty() {
            let levels = crate::backend::services::hr_admin_store::HrAdminStore::new(self.db.clone()).config(company, "hr_levels", "2");
            set_field(record, "Levels", if levels == "1" { "1" } else { "2" });
        }
        if record.id.is_none() || field(record, "Status").is_empty() {
            set_field(record, "Status", "Pending Manager");
        }
        Ok(())
    }

    fn prepare_loan(&self, company: i64, record: &mut MasterRecord) -> AppResult<()> {
        if record.name.trim().is_empty() {
            return invalid("Choose the employee.");
        }
        let amount = dec(field(record, "Amount"));
        let months: u32 = field(record, "Months").trim().parse().unwrap_or(0);
        let basic = self.basic_of(company, &record.name);
        hr_rules::validate_loan(field(record, "Kind"), amount, months, basic)?;
        let first = hr_rules::instalments(amount, months).first().copied().unwrap_or_default();
        set_field(record, "Instalment", first.to_string());
        if field(record, "Status").is_empty() {
            set_field(record, "Status", "Requested");
        }
        Ok(())
    }

    fn check_lunch(&self, company: i64, record: &MasterRecord) -> AppResult<()> {
        let date = parse_date(field(record, "Date"))?;
        let table: u8 = field(record, "Table").parse().unwrap_or(0);
        if !(1..=3).contains(&table) {
            return invalid("Choose table 1, 2 or 3.");
        }
        let bookings: Vec<(NaiveDate, u8)> = self
            .lists
            .list(company, ListKind::LunchBookings)?
            .iter()
            .filter(|b| b.id != record.id)
            .filter_map(|b| Some((parse_date(field(b, "Date")).ok()?, field(b, "Table").parse().ok()?)))
            .collect();
        if !hr_rules::lunch_has_room(&bookings, date, table) {
            return invalid(format!("Table {table} is full on {date}."));
        }
        Ok(())
    }

    /// Takes `action` on the record; `note` is the reason or comment.
    pub fn act(&self, company: i64, who: &str, today: NaiveDate, record: &MasterRecord, action: &str, note: &str) -> AppResult<MasterRecord> {
        if !Self::actions(record).contains(&action) {
            return invalid(format!("{action} is not possible for this record now."));
        }
        let mut next = record.clone();
        match (record.list, action) {
            (ListKind::LeaveRequests, a) => {
                let step = match a {
                    APPROVE => LeaveAction::Approve,
                    REJECT => LeaveAction::Reject,
                    _ => LeaveAction::Cancel,
                };
                let levels: u8 = field(record, "Levels").parse().unwrap_or(1);
                let status = hr_rules::leave_next_status(field(record, "Status"), levels, step, note)?;
                set_field(&mut next, "Status", status);
                let history = hr_rules::history_line(field(record, "History"), today, who, a, note);
                set_field(&mut next, "History", history);
                if status == "Approved" {
                    self.mark_attendance(company, &next)?;
                }
            }
            (ListKind::Overtime, a) => {
                if a == REJECT && note.trim().is_empty() {
                    return invalid("Rejecting needs a reason.");
                }
                set_field(&mut next, "Status", if a == APPROVE { "Approved" } else { "Rejected" });
            }
            (ListKind::Loans, a) => match a {
                APPROVE => set_field(&mut next, "Status", "Approved"),
                REJECT => {
                    if note.trim().is_empty() {
                        return invalid("Rejecting needs a reason.");
                    }
                    set_field(&mut next, "Status", "Rejected");
                }
                PAY_OUT => {
                    self.post_loan_payout(company, today, record)?;
                    set_field(&mut next, "Status", "Paid out");
                }
                _ => set_field(&mut next, "Status", "Closed"),
            },
            (ListKind::Contracts, _) => {
                let end = parse_date(field(record, "End date")).map_err(|_| {
                    AppError::Validation("Only a contract with an end date can be renewed.".into())
                })?;
                set_field(&mut next, "Status", "Renewed");
                let mut renewed = MasterRecord::new(company, ListKind::Contracts);
                renewed.name = record.name.clone();
                renewed.values = record.values.clone();
                let start = hr_rules::renewed_start(end);
                set_field(&mut renewed, "Start date", start.to_string());
                set_field(&mut renewed, "End date", "");
                set_field(&mut renewed, "Status", "Active");
                self.lists.save(&renewed)?;
            }
            (ListKind::Separations, a) => match a {
                APPROVE => set_field(&mut next, "Status", "Approved"),
                REJECT => {
                    if note.trim().is_empty() {
                        return invalid("Rejecting needs a reason.");
                    }
                    set_field(&mut next, "Status", "Rejected");
                }
                START_CLEARANCE => {
                    set_field(&mut next, "Status", "Clearance");
                    set_field(&mut next, "Clearance", "IT,Finance,HR,Assets: pending");
                }
                _ => set_field(&mut next, "Status", "Settled"),
            },
            _ => return invalid("Nothing to do."),
        }
        self.lists.save(&next)
    }

    /// Imports a pasted punch log (`code, YYYY-MM-DD HH:MM`): one attendance
    /// row per employee and day, Late when the first punch is after the shift
    /// start plus grace. Days that already have a row are left alone, so
    /// leave marks are never overwritten. Returns `(created, skipped, problems)`.
    pub fn import_punches(&self, company: i64, text: &str) -> AppResult<(usize, usize, Vec<String>)> {
        let (punches, mut problems) = hr_rules::parse_punches(text);
        let employees = self.employees(company);
        let documents = DocumentService::new(self.db.clone()).list(company, Kind::Employee)?;
        let shift_start_and_grace = |shift: Option<MasterRecord>| {
            shift
                .as_ref()
                .map(|sh| {
                    (
                        chrono::NaiveTime::parse_from_str(field(sh, "Start"), "%H:%M")
                            .unwrap_or_else(|_| chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
                        field(sh, "Grace minutes").parse::<i64>().unwrap_or(15),
                    )
                })
                .unwrap_or_else(|| (chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(), 15))
        };
        let existing = self.lists.list(company, ListKind::Attendance)?;
        let (mut created, mut skipped) = (0, 0);
        for punch in punches {
            let Some((number, name, _)) = employees
                .iter()
                .find(|(number, _, _)| hr_rules::employee_code(number) == Some(punch.code))
            else {
                problems.push(format!("Unknown code {}", punch.code));
                continue;
            };
            let own = documents.iter().find(|e| &e.number == number);
            let (start, grace) = shift_start_and_grace(own.and_then(|e| self.shift_of(company, e)));
            let date = punch.date.to_string();
            if existing.iter().any(|a| &a.name == name && field(a, "Date") == date) {
                skipped += 1;
                continue;
            }
            let mut row = MasterRecord::new(company, ListKind::Attendance);
            row.name = name.clone();
            set_field(&mut row, "Date", date);
            set_field(&mut row, "Status", hr_rules::attendance_status(start, grace, punch.first));
            set_field(&mut row, "In time", punch.first.format("%H:%M").to_string());
            set_field(&mut row, "Out time", punch.last.format("%H:%M").to_string());
            self.lists.save(&row)?;
            created += 1;
        }
        Ok((created, skipped, problems))
    }

    /// Stores every punch of the pasted log for `device` (Recent punches on
    /// the Biometric page) and updates attendance from it. Returns
    /// `(punches stored, days created, days skipped, problems)`.
    pub fn sync_punches(&self, company: i64, device: &str, text: &str) -> AppResult<(usize, usize, usize, Vec<String>)> {
        let (rows, bad) = hr_admin_store::parse_log(text);
        if !bad.is_empty() {
            return invalid(bad.join(" "));
        }
        if rows.is_empty() {
            return invalid("Paste the punches first.");
        }
        let employees = self.employees(company);
        let name_of = |code: &str| {
            let code: u32 = code.parse().ok()?;
            employees.iter().find(|(number, _, _)| hr_rules::employee_code(number) == Some(code)).map(|(_, name, _)| name.clone())
        };
        let stored = hr_admin_store::HrAdminStore::new(self.db.clone()).record_punches(company, device, &rows, &name_of)?;
        let (created, skipped, problems) = self.import_punches(company, text)?;
        Ok((stored, created, skipped, problems))
    }

    /// The artifact's "Simulate device sync": today's in and out punches
    /// for every active employee, stored and applied like a real import.
    pub fn simulate_sync(&self, company: i64, device: &str, today: NaiveDate) -> AppResult<(usize, usize, usize, Vec<String>)> {
        let docs = DocumentService::new(self.db.clone()).list(company, Kind::Employee)?;
        let codes: Vec<u32> = docs.iter().filter(|e| e.status == "Active").filter_map(|e| hr_rules::employee_code(&e.number)).collect();
        let text = hr_admin_store::simulated_log(&codes, today);
        if text.is_empty() {
            return invalid("Nothing to simulate today.");
        }
        self.sync_punches(company, device, &text)
    }

    /// The artifact's `attSave`: marks `status` (with the in and out times
    /// and a note) for the employee on each day from `from` to `to`,
    /// skipping Sundays and replacing a day's earlier mark. A Present mark
    /// whose in-time is past the employee's shift start plus grace becomes
    /// Late. Returns the number of days marked.
    #[allow(clippy::too_many_arguments)]
    pub fn mark_attendance_range(
        &self,
        company: i64,
        employee: &str,
        from: &str,
        to: &str,
        today: NaiveDate,
        status: &str,
        in_time: &str,
        out_time: &str,
        note: &str,
    ) -> AppResult<usize> {
        use chrono::Datelike;
        if employee.trim().is_empty() {
            return invalid("Choose the employee.");
        }
        let (Ok(from), Ok(to)) = (parse_date(from), parse_date(to)) else {
            return invalid("Choose the dates.");
        };
        if to < from {
            return invalid("The end date cannot be before the start date.");
        }
        if to > today {
            return invalid("You cannot mark a future date.");
        }
        let time = |t: &str| chrono::NaiveTime::parse_from_str(t.trim(), "%H:%M").ok();
        let (first, last) = (time(in_time), time(out_time));
        if status == "Present" && first.is_none() {
            return invalid("Present needs an in-time.");
        }
        if first.zip(last).is_some_and(|(a, b)| b <= a) {
            return invalid("Out-time must be after in-time.");
        }
        let (start, grace) = DocumentService::new(self.db.clone())
            .list(company, Kind::Employee)?
            .iter()
            .find(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim() == employee)
            .and_then(|e| self.shift_of(company, e))
            .map(|sh| {
                (
                    chrono::NaiveTime::parse_from_str(field(&sh, "Start"), "%H:%M").unwrap_or_else(|_| chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap()),
                    field(&sh, "Grace minutes").parse::<i64>().unwrap_or(15),
                )
            })
            .unwrap_or_else(|| (chrono::NaiveTime::from_hms_opt(9, 0, 0).unwrap(), 15));
        let mark = match (status, first) {
            ("Present", Some(first)) => hr_rules::attendance_status(start, grace, first),
            _ => status,
        };
        let existing = self.lists.list(company, ListKind::Attendance)?;
        let (mut day, mut count) = (from, 0);
        while day <= to {
            if day.weekday() != chrono::Weekday::Sun {
                let date = day.to_string();
                let mut row = existing
                    .iter()
                    .find(|a| a.name == employee && field(a, "Date") == date)
                    .cloned()
                    .unwrap_or_else(|| MasterRecord::new(company, ListKind::Attendance));
                row.name = employee.to_string();
                set_field(&mut row, "Date", date);
                set_field(&mut row, "Status", mark);
                set_field(&mut row, "In time", in_time.trim());
                set_field(&mut row, "Out time", out_time.trim());
                set_field(&mut row, "Note", note.trim());
                self.lists.save(&row)?;
                count += 1;
            }
            day += chrono::Duration::days(1);
        }
        Ok(count)
    }

    /// Approved leave marks attendance: Leave when paid, Absent when unpaid.
    fn mark_attendance(&self, company: i64, request: &MasterRecord) -> AppResult<()> {
        let from = parse_date(field(request, "From"))?;
        let to = parse_date(field(request, "To"))?;
        let paid = self
            .lists
            .list(company, ListKind::LeaveTypes)?
            .iter()
            .find(|t| t.name == field(request, "Leave type"))
            .is_none_or(|t| field(t, "Paid") != "No");
        let mark = hr_rules::leave_attendance_mark(paid);
        let holidays = self.holidays(company);
        let mut day = from;
        while day <= to {
            if hr_rules::default_day_status(day, &holidays) != "Off" {
                let mut row = MasterRecord::new(company, ListKind::Attendance);
                row.name = request.name.clone();
                set_field(&mut row, "Date", day.to_string());
                set_field(&mut row, "Status", mark);
                self.lists.save(&row)?;
            }
            day += chrono::Duration::days(1);
        }
        Ok(())
    }

    /// Paying out a loan: debit Staff Loans and Advances, credit the pay account.
    fn post_loan_payout(&self, company: i64, today: NaiveDate, loan: &MasterRecord) -> AppResult<()> {
        let accounting = AccountingRepository::new(self.db.clone());
        let accounts = accounting.list_accounts_for_company(company)?;
        let find = |names: &[&str]| {
            accounts
                .iter()
                .find(|a| names.contains(&a.account_name.as_str()))
                .and_then(|a| a.id)
        };
        let loans = find(&["Staff Loans and Advances"])
            .ok_or_else(|| AppError::Validation("Add an account named Staff Loans and Advances.".into()))?;
        let pay = find(&["Cash in Hand", "Cash", "Bank – Main"])
            .ok_or_else(|| AppError::Validation("Add a Cash in Hand account to pay from.".into()))?;
        let amount = dec(field(loan, "Amount"));
        let mut transaction = Transaction::new(company, TransactionType::ManualJournal, today)
            .with_line(TransactionLine::debit(loans, amount))
            .with_line(TransactionLine::credit(pay, amount));
        transaction.description = Some(format!("{} paid out to {}", field(loan, "Kind"), loan.name));
        accounting.post_transaction(&transaction)?;
        Ok(())
    }
}

/// How one day shows in the month grid of the Attendance tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    Present,
    Late,
    Absent,
    Leave,
    Half,
    /// Sunday (the weekly off) or a day marked "Off".
    Off,
    /// A day after today: nothing to show yet.
    Upcoming,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GridRow {
    pub name: String,
    pub role: String,
    pub marks: Vec<Mark>,
}

/// The artifact's `hrAttGrid`: a row per active employee, a mark per day.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MonthGrid {
    /// Day of the month and whether it is a Sunday.
    pub days: Vec<(u32, bool)>,
    pub rows: Vec<GridRow>,
    /// Totals over the rows shown (a late day also counts as present).
    pub present: usize,
    pub absent: usize,
    pub leave: usize,
    pub half: usize,
    pub late: usize,
}

/// The mark a status stands for; days with no record count as present.
fn mark_of(status: &str) -> Mark {
    match status {
        "Absent" => Mark::Absent,
        "Leave" => Mark::Leave,
        "Half Day" => Mark::Half,
        "Late" => Mark::Late,
        "Off" => Mark::Off,
        _ => Mark::Present,
    }
}

/// Builds the month grid (`month` is `YYYY-MM`) for the active employees
/// whose name, designation or department contain `query`; a `status` other
/// than "" keeps only employees with at least one such day. `None` for a
/// month that does not parse.
pub fn month_grid(
    records: &[MasterRecord],
    team: &[Document],
    month: &str,
    today: NaiveDate,
    status: &str,
    query: &str,
) -> Option<MonthGrid> {
    use chrono::{Datelike, Weekday};
    let first = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").ok()?;
    let dates: Vec<NaiveDate> = (0..31).filter_map(|i| first.with_day(1 + i)).collect();
    let mut grid = MonthGrid {
        days: dates.iter().map(|d| (d.day(), d.weekday() == Weekday::Sun)).collect(),
        ..MonthGrid::default()
    };
    let query = query.trim().to_lowercase();
    for e in team.iter().filter(|e| e.status == "Active") {
        let name = format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string();
        let hay = format!("{name} {} {}", e.get("Designation"), e.get("Department")).to_lowercase();
        if !query.is_empty() && !hay.contains(&query) {
            continue;
        }
        let marks: Vec<Mark> = dates
            .iter()
            .map(|date| {
                if date.weekday() == Weekday::Sun {
                    return Mark::Off;
                }
                if *date > today {
                    return Mark::Upcoming;
                }
                let day = date.format("%Y-%m-%d").to_string();
                records
                    .iter()
                    .find(|r| r.name == name && field(r, "Date") == day)
                    .map_or(Mark::Present, |r| mark_of(field(r, "Status")))
            })
            .collect();
        let wanted = match status {
            "" => None,
            s => Some(mark_of(s)),
        };
        if wanted.is_some_and(|w| !marks.contains(&w)) {
            continue;
        }
        for (i, m) in marks.iter().enumerate() {
            if grid.days[i].1 {
                continue;
            }
            match m {
                Mark::Present => grid.present += 1,
                Mark::Late => {
                    grid.late += 1;
                    grid.present += 1;
                }
                Mark::Absent => grid.absent += 1,
                Mark::Leave => grid.leave += 1,
                Mark::Half => grid.half += 1,
                Mark::Off | Mark::Upcoming => {}
            }
        }
        grid.rows.push(GridRow { name, role: e.get("Designation").to_string(), marks });
    }
    Some(grid)
}

/// Marked days of the month: present (late and half days included), absent
/// and leave -- the Overview's "Present Days" and "Absent Days" cards.
pub fn month_marks(records: &[MasterRecord], month: &str) -> (usize, usize, usize) {
    let mut marks = (0, 0, 0);
    for r in records.iter().filter(|r| field(r, "Date").starts_with(month)) {
        match field(r, "Status") {
            "Present" | "Late" | "Half Day" => marks.0 += 1,
            "Absent" => marks.1 += 1,
            "Leave" => marks.2 += 1,
            _ => {}
        }
    }
    marks
}

/// Sundays of the month up to and including `today` (the Overview's
/// "Holiday" note under Present Days).
pub fn sundays_passed(month: &str, today: NaiveDate) -> usize {
    use chrono::{Datelike, Weekday};
    let Ok(first) = NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d") else {
        return 0;
    };
    (1..=31)
        .filter_map(|d| first.with_day(d))
        .filter(|d| *d <= today && d.weekday() == Weekday::Sun)
        .count()
}

/// Bonus and commission of the month's payroll that is approved or later
/// (the Overview's "Total Bonus" and "Total Commission").
pub fn payroll_totals(payrolls: &[Document], month: &str) -> (Decimal, Decimal) {
    payrolls
        .iter()
        .filter(|p| p.get("Period") == month && matches!(p.status.as_str(), "Approved" | "Posted" | "Paid"))
        .fold((Decimal::ZERO, Decimal::ZERO), |(b, c), p| (b + dec(p.get("Bonus")), c + dec(p.get("Commission"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::accounting::accounting_rules::AccountType;
    use crate::backend::accounting::chart_of_accounts::Account;
    use crate::backend::accounting::fiscal_periods::FiscalPeriod;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::backend::transactions::documents::Document;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn setup() -> (HrService, i64) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("Acme", "PKR"))
            .unwrap()
            .id
            .unwrap();
        let accounting = AccountingRepository::new(db.clone());
        accounting
            .create_fiscal_period(&FiscalPeriod::new(company, "2026", d("2026-01-01"), d("2026-12-31")))
            .unwrap();
        for (code, name, kind) in [
            ("1010", "Cash in Hand", AccountType::Asset),
            ("1400", "Staff Loans and Advances", AccountType::Asset),
        ] {
            accounting.create_account(&Account::new(company, code, name, kind)).unwrap();
        }
        let mut emp = Document::new(company, Kind::Employee);
        emp.set("First Name", "Hira");
        emp.set("Last Name", "Malik");
        emp.set("Basic Salary / Hourly Rate", "50000");
        DocumentService::new(db.clone()).save(&emp).unwrap();
        let service = HrService::new(db);
        let mut leave_type = MasterRecord::new(company, ListKind::LeaveTypes);
        leave_type.name = "Annual".into();
        leave_type.values = vec!["14".into(), "Yes".into(), "0".into(), "No".into()];
        service.lists.save(&leave_type).unwrap();
        (service, company)
    }

    fn request(company: i64, from: &str, to: &str) -> MasterRecord {
        let mut r = MasterRecord::new(company, ListKind::LeaveRequests);
        r.name = "Hira Malik".into();
        set_field(&mut r, "Leave type", "Annual");
        set_field(&mut r, "From", from);
        set_field(&mut r, "To", to);
        r
    }

    #[test]
    fn marking_a_range_skips_sundays_replaces_marks_and_flags_late_arrivals() {
        let (s, c) = setup();
        let today = d("2026-11-26");
        // 2026-11-21 is a Saturday, 22 a Sunday, 23 a Monday.
        let n = s.mark_attendance_range(c, "Hira Malik", "2026-11-21", "2026-11-23", today, "Present", "09:40", "18:00", "Traffic").unwrap();
        assert_eq!(n, 2);
        let rows = s.list(c, ListKind::Attendance).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| field(r, "Status") == "Late" && field(r, "Note") == "Traffic"));
        let again = s.mark_attendance_range(c, "Hira Malik", "2026-11-23", "2026-11-23", today, "Absent", "", "", "").unwrap();
        assert_eq!(again, 1);
        let rows = s.list(c, ListKind::Attendance).unwrap();
        assert_eq!(rows.len(), 2, "the day's mark is replaced, not added");
        assert!(rows.iter().any(|r| field(r, "Date") == "2026-11-23" && field(r, "Status") == "Absent"));
    }

    #[test]
    fn marking_attendance_checks_the_dates_and_times() {
        let (s, c) = setup();
        let today = d("2026-11-26");
        let bad = |from: &str, to: &str, status: &str, a: &str, b: &str| s.mark_attendance_range(c, "Hira Malik", from, to, today, status, a, b, "").unwrap_err().to_string();
        assert!(bad("", "2026-11-23", "Absent", "", "").contains("Choose the dates"));
        assert!(bad("2026-11-24", "2026-11-23", "Absent", "", "").contains("end date"));
        assert!(bad("2026-11-27", "2026-11-27", "Absent", "", "").contains("future"));
        assert!(bad("2026-11-23", "2026-11-23", "Present", "", "").contains("in-time"));
        assert!(bad("2026-11-23", "2026-11-23", "Absent", "10:00", "09:00").contains("Out-time"));
    }

    #[test]
    fn a_leave_request_gets_its_days_and_starts_pending_with_two_levels() {
        let (s, c) = setup();
        let saved = s.save(c, "Hira", d("2026-11-26"), &request(c, "2026-12-01", "2026-12-03")).unwrap();
        assert_eq!(field(&saved, "Days"), "3");
        assert_eq!(field(&saved, "Status"), "Pending Manager");
        assert_eq!(field(&saved, "Levels"), "2");
    }

    #[test]
    fn leave_is_refused_when_it_overlaps_or_exceeds_the_balance() {
        let (s, c) = setup();
        s.save(c, "x", d("2026-11-26"), &request(c, "2026-12-01", "2026-12-03")).unwrap();
        assert!(s.save(c, "x", d("2026-11-26"), &request(c, "2026-12-03", "2026-12-05")).is_err());
        assert!(s.save(c, "x", d("2026-11-26"), &request(c, "2027-01-04", "2027-01-30")).is_err());
    }

    #[test]
    fn two_level_approval_marks_leave_in_attendance_and_keeps_the_history() {
        let (s, c) = setup();
        let saved = s.save(c, "x", d("2026-11-26"), &request(c, "2026-12-01", "2026-12-02")).unwrap();
        let first = s.act(c, "Hira (manager)", d("2026-11-27"), &saved, APPROVE, "ok").unwrap();
        assert_eq!(field(&first, "Status"), "Pending HR");
        assert!(s.list(c, ListKind::Attendance).unwrap().is_empty());
        let second = s.act(c, "HR", d("2026-11-28"), &first, APPROVE, "").unwrap();
        assert_eq!(field(&second, "Status"), "Approved");
        assert_eq!(field(&second, "History").lines().count(), 2);
        let attendance = s.list(c, ListKind::Attendance).unwrap();
        assert_eq!(attendance.len(), 2);
        assert!(attendance.iter().all(|a| field(a, "Status") == "Leave"));
    }

    #[test]
    fn rejecting_needs_a_reason_and_a_finished_request_cannot_be_acted_on_again() {
        let (s, c) = setup();
        let saved = s.save(c, "x", d("2026-11-26"), &request(c, "2026-12-01", "2026-12-02")).unwrap();
        assert!(s.act(c, "HR", d("2026-11-27"), &saved, REJECT, "").is_err());
        let rejected = s.act(c, "HR", d("2026-11-27"), &saved, REJECT, "No cover").unwrap();
        assert_eq!(field(&rejected, "Status"), "Rejected");
        assert!(s.act(c, "HR", d("2026-11-27"), &rejected, APPROVE, "").is_err());
        assert!(HrService::actions(&rejected).is_empty());
    }

    #[test]
    fn a_loan_follows_requested_approved_paid_out_closed_and_posts_a_voucher() {
        let (s, c) = setup();
        let mut loan = MasterRecord::new(c, ListKind::Loans);
        loan.name = "Hira Malik".into();
        set_field(&mut loan, "Kind", "Advance");
        set_field(&mut loan, "Amount", "30000");
        set_field(&mut loan, "Months", "3");
        let saved = s.save(c, "x", d("2026-11-26"), &loan).unwrap();
        assert_eq!(field(&saved, "Instalment"), "10000");
        let approved = s.act(c, "HR", d("2026-11-26"), &saved, APPROVE, "").unwrap();
        let paid = s.act(c, "HR", d("2026-11-26"), &approved, PAY_OUT, "").unwrap();
        assert_eq!(field(&paid, "Status"), "Paid out");
        let entries = AccountingRepository::new(s.db.clone()).list_transactions_for_company(c).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].total_debits(), Decimal::from(30000));
        let closed = s.act(c, "HR", d("2026-11-26"), &paid, CLOSE, "").unwrap();
        assert_eq!(field(&closed, "Status"), "Closed");
    }

    #[test]
    fn loan_limits_use_the_employees_basic_salary() {
        let (s, c) = setup();
        let mut loan = MasterRecord::new(c, ListKind::Loans);
        loan.name = "Hira Malik".into();
        set_field(&mut loan, "Kind", "Advance");
        set_field(&mut loan, "Amount", "50001");
        set_field(&mut loan, "Months", "2");
        assert!(s.save(c, "x", d("2026-11-26"), &loan).is_err());
    }

    fn rule(company: i64, kind: &str, value: &str, months: &str) -> MasterRecord {
        let mut r = MasterRecord::new(company, ListKind::IncrementRules);
        r.name = "Annual".into();
        r.values = vec![kind.into(), value.into(), months.into(), String::new()];
        r.status = "Active".into();
        r
    }

    #[test]
    fn one_employee_increment_changes_basic_and_keeps_history() {
        let (s, c) = setup();
        let docs = DocumentService::new(s.db.clone());
        let id = docs.list(c, Kind::Employee).unwrap()[0].id.unwrap();
        let day = d("2026-11-26");
        assert!(s.add_increment(c, id, day, false, Decimal::ZERO, "x").is_err());
        assert!(s.add_increment(c, id, day, false, Decimal::from(100), " ").is_err());
        assert!(s.add_increment(c, id, day, true, Decimal::from(-100), "cut").is_err());
        let entry = s.add_increment(c, id, day, true, Decimal::from(10), "Annual review").unwrap();
        assert_eq!(field(&entry, "Increment"), "5000");
        assert_eq!(field(&entry, "New basic"), "55000");
        s.add_increment(c, id, day, false, Decimal::from(-5000), "Correction").unwrap();
        assert_eq!(docs.get(c, id).unwrap().get("Basic Salary / Hourly Rate"), "50000");
        assert_eq!(s.list(c, ListKind::EmployeeIncrements).unwrap().len(), 2);
    }

    #[test]
    fn an_increment_run_raises_basic_pay_once_and_keeps_the_history() {
        let (s, c) = setup();
        // The test employee has no hire date: nobody qualifies yet.
        let r = rule(c, "Percent", "10", "12");
        assert!(s.eligible_increments(c, &r, d("2026-11-26")).unwrap().is_empty());
        assert!(s.apply_increments(c, d("2026-11-26"), &r, d("2026-11-26")).is_err());

        let docs = DocumentService::new(s.db.clone());
        let mut emp = docs.list(c, Kind::Employee).unwrap().remove(0);
        emp.set("Hire Date", "2025-06-15");
        docs.save(&emp).unwrap();

        let eligible = s.eligible_increments(c, &r, d("2026-11-26")).unwrap();
        assert_eq!(eligible.len(), 1);
        assert_eq!(eligible[0].months, 17);
        assert_eq!(eligible[0].increase, Decimal::from(5000));
        assert_eq!(eligible[0].new_basic, Decimal::from(55000));

        // Back-dated runs are refused.
        assert!(s.apply_increments(c, d("2026-11-26"), &r, d("2026-10-31")).is_err());

        let run = s.apply_increments(c, d("2026-11-26"), &r, d("2026-11-26")).unwrap();
        assert_eq!(field(&run, "Employees"), "1");
        assert_eq!(field(&run, "Extra per month"), "5000");
        let after = docs.list(c, Kind::Employee).unwrap().remove(0);
        assert_eq!(after.get("Basic Salary / Hourly Rate"), "55000");
        // The same rule does not raise them again: the clock restarts.
        assert!(s.eligible_increments(c, &r, d("2026-11-26")).unwrap().is_empty());
        assert_eq!(s.list(c, ListKind::EmployeeIncrements).unwrap().len(), 1);
        assert_eq!(s.list(c, ListKind::IncrementRuns).unwrap().len(), 1);
        // A fixed-amount rule for a later date, after the minimum months.
        let top_up = rule(c, "Amount", "3000", "6");
        let later = s.eligible_increments(c, &top_up, d("2027-06-01")).unwrap();
        assert_eq!(later[0].new_basic, Decimal::from(58000));
    }

    #[test]
    fn the_portal_shows_only_that_employees_balances_requests_and_pay() {
        let (s, c) = setup();
        let employee = DocumentService::new(s.db.clone()).list(c, Kind::Employee).unwrap().remove(0);
        let mut request = request(c, "2026-11-23", "2026-11-24");
        set_field(&mut request, "Levels", "1");
        let saved = s.save(c, "x", d("2026-11-20"), &request).unwrap();
        // Someone else's request must not appear.
        let mut other = request.clone();
        other.name = "Someone Else".into();
        s.lists.save(&other).unwrap();

        let portal = s.portal(c, &employee, "2026-11").unwrap();
        assert_eq!(portal.name, "Hira Malik");
        assert_eq!(portal.requests.len(), 1);
        assert!(portal.requests[0].cancel.is_some(), "a pending request can be cancelled");
        assert_eq!(portal.open_requests, 1);
        let annual = portal.leave.iter().find(|l| l.leave_type == "Annual").unwrap();
        assert_eq!((annual.entitled, annual.pending, annual.balance), (Decimal::from(14), Decimal::from(2), Decimal::from(12)));
        assert!(portal.net_pay > Decimal::ZERO);

        s.act(c, "HR", d("2026-11-20"), &saved, REJECT, "no").unwrap();
        let portal = s.portal(c, &employee, "2026-11").unwrap();
        assert_eq!(portal.open_requests, 0);
        assert!(portal.requests[0].cancel.is_none());
    }

    #[test]
    fn todays_shift_is_the_employees_own_and_falls_back_to_the_first() {
        let (s, c) = setup();
        for (name, start, end) in [("Day", "09:00", "18:00"), ("Evening", "14:00", "22:00")] {
            let mut shift = MasterRecord::new(c, ListKind::Shifts);
            shift.name = name.into();
            shift.values = vec![start.into(), end.into(), "15".into(), "60".into()];
            s.save(c, "x", d("2026-11-26"), &shift).unwrap();
        }
        let docs = DocumentService::new(s.db.clone());
        let mut employee = docs.list(c, Kind::Employee).unwrap().remove(0);
        let shown = |s: &HrService, e: &Document| {
            s.portal(c, e, "2026-11").unwrap().profile.into_iter().find(|(k, _)| *k == "Today's shift").unwrap().1
        };
        assert_eq!(shown(&s, &employee), "Day (09:00 to 18:00)", "no shift set: the first one");
        employee.set("Shift", "Evening");
        assert_eq!(shown(&s, &employee), "Evening (14:00 to 22:00)");
        employee.set("Shift", "Gone");
        assert_eq!(shown(&s, &employee), "Day (09:00 to 18:00)", "a removed shift falls back");
        // Late marking follows the employee's own shift.
        let mut saved = employee.clone();
        saved.set("Shift", "Evening");
        docs.save(&saved).unwrap();
        s.import_punches(c, "1001, 2026-11-23 13:50").unwrap();
        let rows = s.list(c, ListKind::Attendance).unwrap();
        assert_eq!(field(&rows[0], "Status"), "Present", "13:50 is on time for the 14:00 shift");
    }

    #[test]
    fn months_between_counts_only_complete_months() {
        assert_eq!(months_between(d("2025-06-15"), d("2026-06-14")), 11);
        assert_eq!(months_between(d("2025-06-15"), d("2026-06-15")), 12);
    }

    #[test]
    fn a_lunch_table_refuses_the_fifth_booking() {
        let (s, c) = setup();
        for _ in 0..4 {
            let mut b = MasterRecord::new(c, ListKind::LunchBookings);
            b.name = "Hira Malik".into();
            set_field(&mut b, "Date", "2026-11-27");
            set_field(&mut b, "Table", "2");
            s.save(c, "x", d("2026-11-26"), &b).unwrap();
        }
        let mut fifth = MasterRecord::new(c, ListKind::LunchBookings);
        fifth.name = "Hira Malik".into();
        set_field(&mut fifth, "Date", "2026-11-27");
        set_field(&mut fifth, "Table", "2");
        assert!(s.save(c, "x", d("2026-11-26"), &fifth).unwrap_err().to_string().contains("full"));
    }

    #[test]
    fn renewing_a_contract_ends_the_old_one_and_starts_a_new_one_the_next_day() {
        let (s, c) = setup();
        let mut contract = MasterRecord::new(c, ListKind::Contracts);
        contract.name = "Hira Malik".into();
        set_field(&mut contract, "Type", "Fixed term");
        set_field(&mut contract, "Start date", "2026-01-01");
        set_field(&mut contract, "End date", "2026-12-31");
        set_field(&mut contract, "Status", "Active");
        let saved = s.save(c, "x", d("2026-11-26"), &contract).unwrap();
        let renewed = s.act(c, "HR", d("2026-11-26"), &saved, RENEW, "").unwrap();
        assert_eq!(field(&renewed, "Status"), "Renewed");
        let all = s.list(c, ListKind::Contracts).unwrap();
        let new = all.iter().find(|r| field(r, "Status") == "Active").unwrap();
        assert_eq!(field(new, "Start date"), "2027-01-01");
    }

    #[test]
    fn only_one_open_separation_per_employee_and_the_steps_run_in_order() {
        let (s, c) = setup();
        let mut sep = MasterRecord::new(c, ListKind::Separations);
        sep.name = "Hira Malik".into();
        set_field(&mut sep, "Type", "Resignation");
        set_field(&mut sep, "Request date", "2026-11-26");
        set_field(&mut sep, "Last working day", "2026-12-26");
        let saved = s.save(c, "x", d("2026-11-26"), &sep).unwrap();
        assert!(s.save(c, "x", d("2026-11-26"), &sep).is_err());
        let approved = s.act(c, "HR", d("2026-11-26"), &saved, APPROVE, "").unwrap();
        let clearance = s.act(c, "HR", d("2026-11-26"), &approved, START_CLEARANCE, "").unwrap();
        let settled = s.act(c, "HR", d("2026-11-26"), &clearance, SETTLE, "").unwrap();
        assert_eq!(field(&settled, "Status"), "Settled");
    }

    #[test]
    fn imported_punches_mark_late_unknown_codes_and_never_overwrite_leave() {
        let (s, c) = setup();
        let mut shift = MasterRecord::new(c, ListKind::Shifts);
        shift.name = "Day".into();
        shift.values = vec!["09:00".into(), "18:00".into(), "15".into(), "60".into()];
        s.save(c, "x", d("2026-11-26"), &shift).unwrap();
        // The test employee is EMP-1001 (code 1001).
        let log = "1001, 2026-11-23 09:40\n1001, 2026-11-23 18:05\n1001, 2026-11-24 08:55\n7, 2026-11-24 09:00";
        let (created, skipped, problems) = s.import_punches(c, log).unwrap();
        assert_eq!((created, skipped), (2, 0));
        assert_eq!(problems, vec!["Unknown code 7"]);
        let rows = s.list(c, ListKind::Attendance).unwrap();
        let first = rows.iter().find(|r| field(r, "Date") == "2026-11-23").unwrap();
        assert_eq!(field(first, "Status"), "Late");
        assert_eq!(field(first, "Out time"), "18:05");
        // Importing again changes nothing.
        let (created, skipped, _) = s.import_punches(c, log).unwrap();
        assert_eq!((created, skipped), (0, 2));
    }

    #[test]
    fn a_sync_stores_every_punch_and_a_simulated_sync_covers_active_employees() {
        let (s, c) = setup();
        let store = hr_admin_store::HrAdminStore::new(s.db.clone());
        let log = "1001, 2026-11-23 09:40\n1001, 2026-11-23 13:00\n1001, 2026-11-23 18:05\n7, 2026-11-23 09:00";
        let (stored, created, skipped, problems) = s.sync_punches(c, "Front door", log).unwrap();
        assert_eq!((stored, created, skipped), (4, 1, 0));
        assert_eq!(problems, vec!["Unknown code 7"]);
        let recent = store.recent_punches(c, 10);
        assert_eq!(recent.len(), 4, "all punches kept, not only the first and last");
        assert_eq!(recent[0].result, "Unknown code");
        assert_eq!(recent[1].employee, "Hira Malik");
        assert!(s.sync_punches(c, "Front door", "nonsense").is_err());
        assert!(s.sync_punches(c, "", "").is_err());
        // Wednesday: both punches of the one active employee; Sunday: nothing.
        let (stored, created, _, _) = s.simulate_sync(c, "Front door", d("2026-11-25")).unwrap();
        assert_eq!((stored, created), (2, 1));
        assert!(s.simulate_sync(c, "Front door", d("2026-11-29")).is_err());
    }

    #[test]
    fn overtime_is_approved_or_rejected_once() {
        let (s, c) = setup();
        let mut ot = MasterRecord::new(c, ListKind::Overtime);
        ot.name = "Hira Malik".into();
        set_field(&mut ot, "Month", "2026-11");
        set_field(&mut ot, "Hours", "4");
        set_field(&mut ot, "Multiplier", "1.5");
        let saved = s.save(c, "x", d("2026-11-26"), &ot).unwrap();
        assert_eq!(field(&saved, "Status"), "Pending");
        let approved = s.act(c, "HR", d("2026-11-26"), &saved, APPROVE, "").unwrap();
        assert!(HrService::actions(&approved).is_empty());
    }
    #[test]
    fn the_month_grid_marks_sundays_future_days_and_unmarked_days_as_present() {
        let (service, company) = setup();
        let team = DocumentService::new(service.db.clone()).list(company, Kind::Employee).unwrap();
        let mut absent = MasterRecord::new(company, ListKind::Attendance);
        absent.name = "Hira Malik".into();
        set_field(&mut absent, "Date", "2026-11-03");
        set_field(&mut absent, "Status", "Absent");
        let mut late = absent.clone();
        set_field(&mut late, "Date", "2026-11-04");
        set_field(&mut late, "Status", "Late");
        let records = vec![absent, late];
        let grid = month_grid(&records, &team, "2026-11", d("2026-11-10"), "", "").unwrap();
        assert_eq!(grid.days.len(), 30);
        let marks = &grid.rows[0].marks;
        assert_eq!(marks[0], Mark::Off, "1 Nov 2026 is a Sunday");
        assert_eq!(marks[2], Mark::Absent);
        assert_eq!(marks[3], Mark::Late);
        assert_eq!(marks[4], Mark::Present);
        assert_eq!(marks[10], Mark::Upcoming);
        // Working days 2..=10 are 8: one absent, so 7 present (one of them late).
        assert_eq!((grid.present, grid.absent, grid.late), (7, 1, 1));
        // The status filter keeps only employees with such a day; the query narrows by name.
        assert_eq!(month_grid(&records, &team, "2026-11", d("2026-11-10"), "Absent", "").unwrap().rows.len(), 1);
        assert_eq!(month_grid(&records, &team, "2026-11", d("2026-11-10"), "Leave", "").unwrap().rows.len(), 0);
        assert_eq!(month_grid(&records, &team, "2026-11", d("2026-11-10"), "", "zzz").unwrap().rows.len(), 0);
        assert_eq!(month_grid(&records, &team, "2026-11", d("2026-11-10"), "", "malik").unwrap().rows.len(), 1);
        assert!(month_grid(&records, &team, "bad", d("2026-11-10"), "", "").is_none());
        assert_eq!(month_marks(&records, "2026-11"), (1, 1, 0));
        assert_eq!(month_marks(&records, "2026-10"), (0, 0, 0));
        assert_eq!(sundays_passed("2026-11", d("2026-11-10")), 2);
        assert_eq!(sundays_passed("2026-11", d("2026-12-31")), 5);
        assert_eq!(sundays_passed("2026-12", d("2026-11-10")), 0);
    }

    #[test]
    fn payroll_totals_count_only_approved_payroll_of_the_month() {
        let mk = |period: &str, status: &str, bonus: &str, commission: &str| {
            let mut p = Document::new(1, Kind::Payroll);
            p.status = status.into();
            p.set("Period", period);
            p.set("Bonus", bonus);
            p.set("Commission", commission);
            p
        };
        let payrolls = vec![
            mk("2026-11", "Approved", "15000", "500"),
            mk("2026-11", "Paid", "8000", "500"),
            mk("2026-11", "Draft", "99999", "99999"),
            mk("2026-10", "Paid", "1", "1"),
        ];
        assert_eq!(payroll_totals(&payrolls, "2026-11"), (Decimal::from(23000), Decimal::from(1000)));
    }
}
