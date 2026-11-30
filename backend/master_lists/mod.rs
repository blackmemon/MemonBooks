//! The artifact's small master lists: Units of Measure, Item Categories,
//! Stores, Payment Terms, Tax Codes, Asset Categories, Departments, Cost
//! Centers and Currencies. Each is a short table of records with a code, a
//! name, a few list-specific fields and an Active/Archived status; one
//! generic table stores them all (`master_records`).

pub mod hr_reports;
pub mod hr_rules;
pub mod settings_store;

use rusqlite::{params, OptionalExtension};

use crate::backend::core::errors::{AppError, AppResult};
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2100,
    name: "master_lists",
    sql: "
    CREATE TABLE master_records (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        company_id  INTEGER NOT NULL REFERENCES companies(id),
        list        TEXT NOT NULL,
        code        TEXT NOT NULL,
        name        TEXT NOT NULL,
        f1          TEXT NOT NULL DEFAULT '',
        f2          TEXT NOT NULL DEFAULT '',
        f3          TEXT NOT NULL DEFAULT '',
        f4          TEXT NOT NULL DEFAULT '',
        status      TEXT NOT NULL DEFAULT 'Active',
        UNIQUE (company_id, list, code)
    );",
},
Migration {
    version: 2101,
    name: "master_lists_more_fields",
    sql: "
    ALTER TABLE master_records ADD COLUMN f5 TEXT NOT NULL DEFAULT '';
    ALTER TABLE master_records ADD COLUMN f6 TEXT NOT NULL DEFAULT '';
    ALTER TABLE master_records ADD COLUMN f7 TEXT NOT NULL DEFAULT '';
    ALTER TABLE master_records ADD COLUMN f8 TEXT NOT NULL DEFAULT '';",
}];

/// What one list looks like: its texts and fields. Every list is data, so a
/// new list is one `Spec` and one `ListKind` variant.
pub struct Spec {
    pub key: &'static str,
    pub title: &'static str,
    pub subtitle: &'static str,
    pub prefix: &'static str,
    /// What the record's name is called ("Name", "Employee", "Shift name").
    pub name_label: &'static str,
    /// The fields after the name, in order: at most [`MAX_FIELDS`].
    pub fields: &'static [&'static str],
    /// Fields that must be a number that is not negative.
    pub numeric: &'static [&'static str],
    /// Fields that must be a date (`YYYY-MM-DD`) when filled.
    pub dates: &'static [&'static str],
    /// Fixed choices per field (a dropdown).
    pub choices: &'static [(&'static str, &'static [&'static str])],
}

/// Most fields a list may have after its name (`f1`..`f8`).
pub const MAX_FIELDS: usize = 8;

const YES_NO: &[&str] = &["Yes", "No"];

macro_rules! spec {
    ($key:expr, $title:expr, $sub:expr, $prefix:expr, $name:expr, $fields:expr, $num:expr, $dates:expr, $choices:expr) => {
        &Spec {
            key: $key,
            title: $title,
            subtitle: $sub,
            prefix: $prefix,
            name_label: $name,
            fields: $fields,
            numeric: $num,
            dates: $dates,
            choices: $choices,
        }
    };
}

/// Which list a record belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListKind {
    Units,
    Categories,
    Stores,
    PaymentTerms,
    TaxCodes,
    AssetCategories,
    Departments,
    CostCenters,
    Currencies,
    Shifts,
    Holidays,
    LeaveTypes,
    Attendance,
    LeaveRequests,
    EmployeeDocuments,
    Contracts,
    BiometricDevices,
    Overtime,
    SalaryStructures,
    IncrementRules,
    IncrementRuns,
    EmployeeIncrements,
    Loans,
    TaxSlabs,
    DeductionRules,
    Notifications,
    LunchBookings,
    Separations,
    PrintTemplates,
    EmailTemplates,
}

pub const ALL: [ListKind; 30] = [
    ListKind::Units,
    ListKind::Categories,
    ListKind::Stores,
    ListKind::PaymentTerms,
    ListKind::TaxCodes,
    ListKind::AssetCategories,
    ListKind::Departments,
    ListKind::CostCenters,
    ListKind::Currencies,
    ListKind::Shifts,
    ListKind::Holidays,
    ListKind::LeaveTypes,
    ListKind::Attendance,
    ListKind::LeaveRequests,
    ListKind::EmployeeDocuments,
    ListKind::Contracts,
    ListKind::BiometricDevices,
    ListKind::Overtime,
    ListKind::SalaryStructures,
    ListKind::IncrementRules,
    ListKind::IncrementRuns,
    ListKind::EmployeeIncrements,
    ListKind::Loans,
    ListKind::TaxSlabs,
    ListKind::DeductionRules,
    ListKind::Notifications,
    ListKind::LunchBookings,
    ListKind::Separations,
    ListKind::PrintTemplates,
    ListKind::EmailTemplates,
];

impl ListKind {
    pub fn spec(self) -> &'static Spec {
        match self {
            Self::Units => spec!("units", "Units of Measure", "Units that items are counted in.", "UOM", "Name", &["Description"], &[], &[], &[]),
            Self::Categories => spec!("categories", "Item Categories", "Groups that items belong to.", "CAT", "Name", &["Description"], &[], &[], &[]),
            Self::Stores => spec!("stores", "Stores", "Shops and outlets; the Point of Sale uses them.", "ST", "Name", &["City", "Manager", "Phone"], &[], &[], &[]),
            Self::PaymentTerms => spec!("payment_terms", "Payment Terms", "Terms that set the due date on invoices.", "PT", "Name", &["Days"], &["Days"], &[], &[]),
            Self::TaxCodes => spec!("tax_codes", "Tax Codes", "Tax codes and the account each one posts to.", "TC", "Name", &["Description", "Rate %", "Applies to", "Account"], &["Rate %"], &[], &[("Applies to", &["Sales", "Purchase", "Both"])]),
            Self::AssetCategories => spec!("asset_categories", "Asset Categories", "How each kind of fixed asset is depreciated.", "AC", "Name", &["Method", "Rate %"], &["Rate %"], &[], &[("Method", &["Straight line", "Reducing balance", "None"])]),
            Self::Departments => spec!("departments", "Departments", "Departments of the business.", "D", "Name", &["Required headcount"], &["Required headcount"], &[], &[]),
            Self::CostCenters => spec!("cost_centers", "Cost Centers", "Cost centers, each under a department.", "CC", "Name", &["Department"], &[], &[], &[]),
            Self::Currencies => spec!("currencies", "Currencies", "Currencies and their rate against the base currency.", "CUR", "Name", &["Symbol", "Rate"], &["Rate"], &[], &[]),
            Self::Shifts => spec!("shifts", "Shifts", "Working hours; late marking and overtime use them.", "SH", "Shift name", &["Start", "End", "Grace minutes", "Break minutes"], &["Grace minutes", "Break minutes"], &[], &[]),
            Self::Holidays => spec!("holidays", "Holidays", "Paid days off; they show as Off in attendance.", "HOL", "Holiday", &["Date", "Type"], &[], &["Date"], &[("Type", &["Public", "Company", "Optional"])]),
            Self::LeaveTypes => spec!("leave_types", "Leave types", "Days per year, paid or unpaid, carry forward and encashment.", "LT", "Leave type", &["Days per year", "Paid", "Carry forward days", "Encashable"], &["Days per year", "Carry forward days"], &[], &[("Paid", YES_NO), ("Encashable", YES_NO)]),
            Self::Attendance => spec!("attendance", "Attendance", "One status per employee per day.", "ATT", "Employee", &["Date", "Status", "In time", "Out time", "Note"], &[], &["Date"], &[("Status", &["Present", "Late", "Half Day", "Absent", "Leave", "Off"])]),
            Self::LeaveRequests => spec!("leave_requests", "Leave requests", "Requests move through one or two approval levels.", "LR", "Employee", &["Leave type", "From", "To", "Days", "Levels", "Status", "Reason", "History"], &["Days"], &["From", "To"], &[("Levels", &["1", "2"]), ("Status", &["Pending Manager", "Pending HR", "Approved", "Rejected", "Cancelled"])]),
            Self::EmployeeDocuments => spec!("employee_documents", "Documents", "Employees' papers; expired ones are flagged.", "DOC", "Employee", &["Type", "Number", "Issue date", "Expiry date", "File name", "Document"], &[], &["Issue date", "Expiry date"], &[("Type", &["CNIC", "Passport", "Certificate", "Visa / permit", "Medical", "Offer letter", "Bank details", "Other"])]),
            Self::Contracts => spec!("contracts", "Contracts", "Terms of employment and notice periods.", "CON", "Employee", &["Type", "Start date", "End date", "Probation days", "Notice days", "Terms", "Status"], &["Probation days", "Notice days"], &["Start date", "End date"], &[("Type", &["Permanent", "Fixed term", "Probation", "Part-time", "Consultant"]), ("Status", &["Active", "Ended", "Renewed"])]),
            Self::BiometricDevices => spec!("biometric_devices", "Biometric devices", "Devices whose punch log is imported as CSV.", "BIO", "Device", &["Type", "Location", "IP address"], &[], &[], &[]),
            Self::Overtime => spec!("overtime", "Overtime", "Only approved overtime is paid.", "OT", "Employee", &["Month", "Hours", "Multiplier", "Status"], &["Hours", "Multiplier"], &[], &[("Status", &["Pending", "Approved", "Rejected"])]),
            Self::SalaryStructures => spec!("salary_structures", "Salary structures", "Extra earnings and deductions, fixed or a percent of basic.", "SS", "Structure", &["Component", "Kind", "Value type", "Value"], &["Value"], &[], &[("Kind", &["Earning", "Deduction"]), ("Value type", &["Fixed", "Percent"])]),
            Self::IncrementRules => spec!("increment_rules", "Increment rules", "Automatic increments by percent or amount.", "INC", "Rule", &["Type", "Value", "Minimum months", "Department"], &["Value", "Minimum months"], &[], &[("Type", &["Percent", "Amount"])]),
            Self::IncrementRuns => spec!("increment_runs", "Increment history", "Every automatic increment run, newest last.", "IN", "Run", &["Date", "Rule", "Employees", "Extra per month"], &["Employees", "Extra per month"], &["Date"], &[]),
            Self::EmployeeIncrements => spec!("employee_increments", "Employee increments", "Each increase to an employee's basic salary; entries are never edited.", "EI", "Employee", &["Effective date", "Previous basic", "Increment", "New basic", "Reason"], &["Previous basic", "New basic"], &["Effective date"], &[]),
            Self::Loans => spec!("loans", "Loans and advances", "Requested, approved, then paid out.", "LN", "Employee", &["Kind", "Amount", "Months", "Status", "Instalment", "Reason"], &["Amount", "Months", "Instalment"], &[], &[("Kind", &["Loan", "Advance"]), ("Status", &["Requested", "Approved", "Paid out", "Rejected", "Closed"])]),
            Self::TaxSlabs => spec!("tax_slabs", "Tax slabs", "Annual income tax slabs (samples: confirm current rates).", "TS", "Slab", &["From", "Up to", "Rate %", "Fixed tax"], &["From", "Up to", "Rate %", "Fixed tax"], &[], &[]),
            Self::DeductionRules => spec!("deduction_rules", "Deduction rules", "Fixed or percent deductions taken in payroll.", "DR", "Rule", &["Kind", "Value", "Monthly cap", "Active"], &["Value", "Monthly cap"], &[], &[("Kind", &["Fixed", "Percent"]), ("Active", YES_NO)]),
            Self::Notifications => spec!("notifications", "Notifications", "Saved in the app; sending needs a mail or SMS service.", "NT", "Subject", &["Recipient", "Channel", "Message", "Status", "Type", "Priority", "Send date"], &[], &["Send date"], &[("Channel", &["Email", "SMS", "In-app"]), ("Status", &["Draft", "Saved", "Read"]), ("Type", &["Info", "Reminder", "Warning", "Holiday"]), ("Priority", &["Low", "Normal", "High"])]),
            Self::LunchBookings => spec!("lunch_bookings", "Lunch booking", "Three tables with four seats each.", "LB", "Employee", &["Date", "Table"], &[], &["Date"], &[("Table", &["1", "2", "3"])]),
            Self::PrintTemplates => spec!("print_templates", "Document templates", "How documents print: header, footer, QR code, barcode, watermark, page.", "TP", "Template name", &["Document type", "Header text", "Footer text", "Show QR code", "Show barcode", "Watermark", "Page size", "Orientation"], &[], &[], &[("Document type", &["Invoice", "Quotation", "Purchase Order", "Delivery Challan", "Receipt", "Payment Voucher", "Credit Note", "Debit Note"]), ("Show QR code", YES_NO), ("Show barcode", YES_NO), ("Watermark", &["None", "Automatic", "Draft", "Paid", "Overdue", "Custom"]), ("Page size", &["A3", "A4", "A5", "Letter", "Thermal 80mm", "Thermal 58mm", "Custom"]), ("Orientation", &["Portrait", "Landscape"])]),
            Self::EmailTemplates => spec!("email_templates", "Email templates", "Emails about invoices, quotations and payment reminders. Placeholders: {customer} {document_no} {date} {amount} {due_date} {days_overdue} {company}.", "ET", "Template name", &["Template type", "Subject", "Body", "Language", "Default"], &[], &[], &[("Template type", &["Invoice", "Quotation", "Payment Reminder"]), ("Language", &["English", "Roman Urdu", "French"]), ("Default", YES_NO)]),
            Self::Separations => spec!("separations", "Separation", "Resignation or termination, clearance, then settlement.", "SEP", "Employee", &["Type", "Request date", "Last working day", "Reason", "Status", "Clearance"], &[], &["Request date", "Last working day"], &[("Type", &["Resignation", "Termination"]), ("Status", &["Submitted", "Approved", "Clearance", "Settled", "Rejected"])]),
        }
    }

    pub fn key(self) -> &'static str {
        self.spec().key
    }

    pub fn title(self) -> &'static str {
        self.spec().title
    }

    pub fn subtitle(self) -> &'static str {
        self.spec().subtitle
    }

    /// Prefix of the generated code, e.g. `UOM-01`.
    pub fn code_prefix(self) -> &'static str {
        self.spec().prefix
    }

    pub fn name_label(self) -> &'static str {
        self.spec().name_label
    }

    pub fn fields(self) -> &'static [&'static str] {
        self.spec().fields
    }

    pub fn numeric_fields(self) -> &'static [&'static str] {
        self.spec().numeric
    }

    pub fn date_fields(self) -> &'static [&'static str] {
        self.spec().dates
    }

    pub fn choices(self, field: &str) -> &'static [&'static str] {
        self.spec()
            .choices
            .iter()
            .find(|(f, _)| *f == field)
            .map_or(&[], |(_, c)| c)
    }

    /// Whether two records of the list may not share a name (setup lists do;
    /// per-employee and per-day records, and structure components, do not).
    pub fn unique_names(self) -> bool {
        !self.name_is_employee()
            && !matches!(
                self,
                Self::SalaryStructures | Self::Notifications | Self::IncrementRuns | Self::PrintTemplates
            )
    }

    /// Whether the record's name is an employee (a dropdown of employees).
    pub fn name_is_employee(self) -> bool {
        self.spec().name_label == "Employee"
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MasterRecord {
    pub id: Option<i64>,
    pub company_id: i64,
    pub list: ListKind,
    pub code: String,
    pub name: String,
    /// Values of [`ListKind::fields`], in order (shorter lists leave the rest empty).
    pub values: Vec<String>,
    pub status: String,
}

impl MasterRecord {
    pub fn new(company_id: i64, list: ListKind) -> Self {
        Self {
            id: None,
            company_id,
            list,
            code: String::new(),
            name: String::new(),
            values: vec![String::new(); list.fields().len()],
            status: "Active".into(),
        }
    }

    pub fn is_active(&self) -> bool {
        self.status == "Active"
    }

    pub fn validate(&self) -> AppResult<()> {
        if self.name.trim().is_empty() {
            return Err(AppError::Validation("Name must not be empty".into()));
        }
        for (field, value) in self.list.fields().iter().zip(&self.values) {
            if self.list.numeric_fields().contains(field) && !value.trim().is_empty() {
                match value.trim().parse::<f64>() {
                    Ok(n) if n >= 0.0 => {}
                    _ => {
                        return Err(AppError::Validation(format!(
                            "{field} must be a number that is not negative"
                        )))
                    }
                }
            }
            if self.list.date_fields().contains(field) && !value.trim().is_empty() {
                chrono::NaiveDate::parse_from_str(value.trim(), "%Y-%m-%d").map_err(|_| {
                    AppError::Validation(format!("{field} must be a date (YYYY-MM-DD)"))
                })?;
            }
            let choices = self.list.choices(field);
            if !choices.is_empty() && !value.is_empty() && !choices.contains(&value.as_str()) {
                return Err(AppError::Validation(format!("Choose a valid {field}")));
            }
        }
        if !["Active", "Archived"].contains(&self.status.as_str()) {
            return Err(AppError::Validation("Status must be Active or Archived".into()));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct MasterListRepository {
    db: Database,
}

impl MasterListRepository {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn list(&self, company_id: i64, list: ListKind) -> AppResult<Vec<MasterRecord>> {
        self.db.with_connection(|c| {
            let mut q = c.prepare(
                "SELECT id, code, name, f1, f2, f3, f4, f5, f6, f7, f8, status FROM master_records
                 WHERE company_id = ?1 AND list = ?2 ORDER BY code",
            )?;
            let rows = q
                .query_map(params![company_id, list.key()], |r| {
                    let fields = [r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?, r.get(10)?];
                    Ok(MasterRecord {
                        id: Some(r.get(0)?),
                        company_id,
                        list,
                        code: r.get(1)?,
                        name: r.get(2)?,
                        values: Vec::from(fields)
                            .into_iter()
                            .take(list.fields().len())
                            .collect(),
                        status: r.get(11)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// The next free code of the list: its prefix and a two-digit counter.
    pub fn next_code(&self, company_id: i64, list: ListKind) -> AppResult<String> {
        let existing = self.list(company_id, list)?;
        let prefix = format!("{}-", list.code_prefix());
        let highest = existing
            .iter()
            .filter_map(|r| r.code.strip_prefix(&prefix).and_then(|n| n.parse::<u32>().ok()))
            .max()
            .unwrap_or(0);
        // Templates count in three digits (`TP-001`), the other lists in two.
        let width = if matches!(list, ListKind::PrintTemplates | ListKind::EmailTemplates) { 3 } else { 2 };
        Ok(format!("{prefix}{:0width$}", highest + 1))
    }

    /// Inserts a new record (assigning its code) or updates an existing one.
    pub fn save(&self, record: &MasterRecord) -> AppResult<MasterRecord> {
        record.validate()?;
        let mut record = record.clone();
        let mut values = record.values.clone();
        values.resize(MAX_FIELDS, String::new());
        let name_taken = record.list.unique_names()
            && self
            .list(record.company_id, record.list)?
            .iter()
            .any(|r| r.id != record.id && r.name.eq_ignore_ascii_case(record.name.trim()));
        if name_taken {
            return Err(AppError::Validation(format!(
                "{} already has a record called {}",
                record.list.title(),
                record.name.trim()
            )));
        }
        record.name = record.name.trim().to_string();
        let before = record.id.and_then(|id| self.list(record.company_id, record.list).ok()?.into_iter().find(|r| r.id == Some(id)));
        match record.id {
            Some(id) => {
                self.db.with_connection(|c| {
                    c.execute(
                        "UPDATE master_records SET name=?1, f1=?2, f2=?3, f3=?4, f4=?5, f5=?6, f6=?7, f7=?8, f8=?9, status=?10,
                         code=COALESCE(NULLIF(?13, ''), code)
                         WHERE id=?11 AND company_id=?12",
                        params![record.name, values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7], record.status, id, record.company_id, record.code.trim()],
                    )?;
                    Ok(())
                })?;
            }
            None => {
                // A code the caller typed (Tax Codes, Departments, Cost Centers,
                // Currencies) is kept; otherwise the next free one is made.
                record.code = if record.code.trim().is_empty() {
                    self.next_code(record.company_id, record.list)?
                } else {
                    record.code.trim().to_string()
                };
                let id = self.db.with_connection(|c| {
                    c.execute(
                        "INSERT INTO master_records(company_id, list, code, name, f1, f2, f3, f4, f5, f6, f7, f8, status)
                         VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)",
                        params![record.company_id, record.list.key(), record.code, record.name, values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7], record.status],
                    )?;
                    Ok(c.last_insert_rowid())
                })?;
                record.id = Some(id);
            }
        }
        match before {
            Some(before) => {
                let mut changes: Vec<(String, String, String)> = vec![(record.list.name_label().to_string(), before.name.clone(), record.name.clone())];
                for (i, field) in record.list.fields().iter().enumerate() {
                    changes.push((field.to_string(), before.values.get(i).cloned().unwrap_or_default(), values[i].clone()));
                }
                changes.push(("Status".to_string(), before.status.clone(), record.status.clone()));
                let refs: Vec<(&str, &str, &str)> = changes.iter().map(|(f, o, n)| (f.as_str(), o.as_str(), n.as_str())).collect();
                crate::backend::audit::audit_logs::record_field_changes(&self.db, None, "list_updated", record.list.title(), &record.code, &refs);
            }
            None => crate::backend::audit::audit_logs::record_change(&self.db, None, "list_created", record.list.title(), &record.code, &record.name),
        }
        Ok(record)
    }

    pub fn delete(&self, company_id: i64, id: i64) -> AppResult<()> {
        self.db.with_connection(|c| {
            let found: Option<i64> = c
                .query_row(
                    "SELECT id FROM master_records WHERE id=?1 AND company_id=?2",
                    params![id, company_id],
                    |r| r.get(0),
                )
                .optional()?;
            if found.is_none() {
                return Err(AppError::NotFound("record not found".into()));
            }
            c.execute("DELETE FROM master_records WHERE id=?1", params![id])?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> MasterListRepository {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        MasterListRepository::new(db)
    }

    #[test]
    fn records_get_sequential_codes_per_list() {
        let repo = repo();
        let mut unit = MasterRecord::new(1, ListKind::Units);
        unit.name = "Pcs".into();
        assert_eq!(repo.save(&unit).unwrap().code, "UOM-01");
        unit.name = "Meter".into();
        assert_eq!(repo.save(&unit).unwrap().code, "UOM-02");
        let mut store = MasterRecord::new(1, ListKind::Stores);
        store.name = "Clifton Outlet".into();
        assert_eq!(repo.save(&store).unwrap().code, "ST-01");
    }

    #[test]
    fn a_record_can_be_edited_archived_and_deleted() {
        let repo = repo();
        let mut term = MasterRecord::new(1, ListKind::PaymentTerms);
        term.name = "Net 30".into();
        term.values = vec!["30".into()];
        let mut saved = repo.save(&term).unwrap();
        saved.values = vec!["45".into()];
        saved.status = "Archived".into();
        repo.save(&saved).unwrap();
        let listed = repo.list(1, ListKind::PaymentTerms).unwrap();
        assert_eq!(listed[0].values, vec!["45".to_string()]);
        assert!(!listed[0].is_active());
        repo.delete(1, saved.id.unwrap()).unwrap();
        assert!(repo.list(1, ListKind::PaymentTerms).unwrap().is_empty());
    }

    #[test]
    fn validation_rejects_blank_duplicate_and_bad_numbers() {
        let repo = repo();
        let blank = MasterRecord::new(1, ListKind::Units);
        assert!(repo.save(&blank).is_err());
        let mut unit = MasterRecord::new(1, ListKind::Units);
        unit.name = "Pcs".into();
        repo.save(&unit).unwrap();
        assert!(repo.save(&unit).is_err(), "duplicate name");
        let mut term = MasterRecord::new(1, ListKind::PaymentTerms);
        term.name = "Bad".into();
        term.values = vec!["-3".into()];
        assert!(repo.save(&term).is_err());
        let mut tax = MasterRecord::new(1, ListKind::TaxCodes);
        tax.name = "X".into();
        tax.values = vec!["".into(), "18".into(), "Everyone".into(), "".into()];
        assert!(repo.save(&tax).is_err(), "applies-to must be a listed choice");
    }

    #[test]
    fn lists_are_kept_apart_by_company_and_kind() {
        let repo = repo();
        let mut unit = MasterRecord::new(1, ListKind::Units);
        unit.name = "Pcs".into();
        repo.save(&unit).unwrap();
        assert!(repo.list(1, ListKind::Categories).unwrap().is_empty());
        assert!(repo.list(2, ListKind::Units).unwrap().is_empty());
    }
}
