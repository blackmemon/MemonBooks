//! Application workflows; Iced never accesses workflow tables directly.
use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::repositories::{
    accounting_repository::AccountingRepository,
    document_repository::{linked_id, DocumentRepository},
};
use crate::backend::transactions::documents::*;
use crate::backend::transactions::{
    transaction::Transaction, transaction_lines::TransactionLine,
    transaction_status::TransactionStatus, transaction_types::TransactionType,
};
use crate::database::database::Database;
use rust_decimal::Decimal;
#[derive(Clone)]
pub struct DocumentService {
    db: Database,
    repo: DocumentRepository,
    accounting: AccountingRepository,
}
impl DocumentService {
    pub fn import(
        &self,
        company: i64,
        kind: Kind,
        rows: &[Vec<String>],
    ) -> AppResult<(usize, usize)> {
        if !MASTERS.contains(&kind) {
            return invalid("Imports are available for Maintain records");
        }
        let Some(headers) = rows.first() else {
            return invalid("The import file is empty");
        };
        let allowed = kind.headers();
        let mut drafts = vec![];
        let mut skipped = 0;
        for row in &rows[1..] {
            let mut d = Document::new(company, kind);
            for (index, header) in headers.iter().enumerate() {
                if let Some(key) = allowed
                    .iter()
                    .find(|k| k.eq_ignore_ascii_case(header.trim()))
                {
                    d.set(key, row.get(index).cloned().unwrap_or_default());
                }
            }
            if d.get(allowed[0]).trim().is_empty() {
                skipped += 1;
                continue;
            }
            d.validate()?;
            drafts.push(d);
        }
        let count = drafts.len();
        for d in drafts {
            self.save(&d)?;
        }
        Ok((count, skipped))
    }
    pub fn stock_report(&self, company: i64, location: &str) -> AppResult<String> {
        self.repo.stock_report(company, linked_id(location)?)
    }
    pub fn account_tree(&self, company: i64) -> AppResult<String> {
        let accounts = self.accounting.list_accounts_for_company(company)?;
        let mut output = String::new();
        for a in &accounts {
            let mut depth = 0;
            let mut parent = a.parent_account;
            let mut seen = std::collections::BTreeSet::new();
            while let Some(id) = parent {
                if !seen.insert(id) {
                    break;
                }
                depth += 1;
                parent = accounts
                    .iter()
                    .find(|a| a.id == Some(id))
                    .and_then(|a| a.parent_account);
            }
            output.push_str(&format!(
                "{}{} — {} ({})\n",
                "    ".repeat(depth),
                a.account_code,
                a.account_name,
                a.status
            ));
        }
        Ok(output)
    }
    pub fn new(db: Database) -> Self {
        Self {
            repo: DocumentRepository::new(db.clone()),
            accounting: AccountingRepository::new(db.clone()),
            db,
        }
    }
    /// The number a new document of `kind` would get now (the form shows it
    /// and lets the user change it).
    pub fn next_number(&self, company: i64, kind: Kind) -> String {
        self.db.with_connection(|c| crate::backend::settings::numbering::next_number(c, company, kind)).unwrap_or_default()
    }
    pub fn list(&self, company: i64, kind: Kind) -> AppResult<Vec<Document>> {
        self.repo.list(company, kind)
    }
    /// An item's unit and category must come from the Units of Measure and
    /// Item Categories lists once those lists have records.
    fn check_item_masters(&self, d: &Document) -> AppResult<()> {
        use crate::backend::master_lists::{ListKind, MasterListRepository};
        if d.kind != Kind::Item {
            return Ok(());
        }
        let lists = MasterListRepository::new(self.db.clone());
        for (list, field, what) in [
            (ListKind::Units, "Unit of Measure", "unit from Units of Measure"),
            (ListKind::Categories, "Category", "category from Item Categories"),
        ] {
            let names: Vec<String> = lists
                .list(d.company_id, list)?
                .into_iter()
                .filter(|r| r.is_active())
                .map(|r| r.name)
                .collect();
            if !names.is_empty() && !names.iter().any(|n| n == d.get(field)) {
                return Err(AppError::Validation(format!("Choose a {what}.")));
            }
        }
        Ok(())
    }

    pub fn save(&self, d: &Document) -> AppResult<Document> {
        let mut d = d.clone();
        d.validate()?;
        self.check_item_masters(&d)?;
        let auto_post = d.kind == Kind::Payroll
            && d.status == "Approved"
            && crate::backend::master_lists::settings_store::SettingsStore::new(self.db.clone())
                .payroll_auto_post(d.company_id);
        let posting = if (d.status == "Posted" && d.kind.posts()) || d.status == "Paid" || auto_post {
            Some(self.posting(&d)?)
        } else {
            None
        };
        let before = d.id.and_then(|id| self.repo.get(d.company_id, id).ok());
        let saved = self.repo.save(&d, posting.as_ref())?;
        match before {
            Some(before) => {
                let mut changes: Vec<(String, String, String)> = vec![("Status".into(), before.status.clone(), saved.status.clone())];
                if before.number != saved.number {
                    changes.push(("Number".into(), before.number.clone(), saved.number.clone()));
                }
                let keys: std::collections::BTreeSet<&String> = before.fields.keys().chain(saved.fields.keys()).collect();
                for key in keys {
                    let old = before.fields.get(key).cloned().unwrap_or_default();
                    let new = saved.fields.get(key).cloned().unwrap_or_default();
                    changes.push((key.clone(), old, new));
                }
                if before.lines != saved.lines {
                    let count = |d: &Document| format!("{} line(s)", d.lines.len());
                    let edited = if before.lines.len() == saved.lines.len() { format!("{}, edited", count(&saved)) } else { count(&saved) };
                    changes.push(("Lines".into(), count(&before), edited));
                }
                let refs: Vec<(&str, &str, &str)> = changes.iter().map(|(f, o, n)| (f.as_str(), o.as_str(), n.as_str())).collect();
                crate::backend::audit::audit_logs::record_field_changes(&self.db, None, "document_updated", saved.kind.label(), &saved.number, &refs);
            }
            None => crate::backend::audit::audit_logs::record_change(&self.db, None, "document_created", saved.kind.label(), &saved.number, &saved.status),
        }
        Ok(saved)
    }
    /// Whether a record can be unposted: it posted to the ledger and has not
    /// been unposted yet.
    pub fn can_unpost(d: &Document) -> bool {
        d.kind.posts() && d.transaction_id.is_some() && d.status != d.kind.statuses()[0]
    }

    /// Unpost: the ledger entry is reversed (a new entry dated `on`, the
    /// original stays as history), sub-ledger rows and stock go back, and the
    /// record is a Draft again that can be edited.
    pub fn unpost(&self, company: i64, id: i64, on: chrono::NaiveDate) -> AppResult<Document> {
        let d = self.repo.get(company, id)?;
        if !Self::can_unpost(&d) {
            return invalid("Only a posted record can be unposted");
        }
        let transaction_id = d
            .transaction_id
            .ok_or_else(|| AppError::Validation("This record has no posting to undo".into()))?;
        // A voucher already reversed through Reverse keeps that reversal.
        if self.accounting.get_transaction(transaction_id)?.status == TransactionStatus::Posted {
            self.accounting.reverse_transaction(transaction_id, on)?;
        }
        let unposted = self.repo.mark_unposted(company, id)?;
        crate::backend::audit::audit_logs::record_change(&self.db, None, "document_unposted", unposted.kind.label(), &unposted.number, "Back to Draft; ledger entry reversed");
        Ok(unposted)
    }

    /// Whether the record's ledger entry can be reversed while the record
    /// stays on file: a journal voucher that is Posted and not yet reversed.
    pub fn can_reverse(&self, d: &Document) -> bool {
        d.kind == Kind::JournalVoucher
            && d.status == "Posted"
            && d.transaction_id.is_some_and(|t| {
                self.accounting
                    .get_transaction(t)
                    .is_ok_and(|t| t.status == TransactionStatus::Posted)
            })
    }

    /// Ledger entries the Reverse action is offered on: posted, not themselves
    /// a reversal, and either made by a posted journal voucher or entered
    /// directly (a manual journal). Entries a trade or money document made are
    /// taken back by that document's Unpost, which also fixes its sub-ledgers.
    pub fn reversible_entries(&self, company: i64) -> AppResult<Vec<i64>> {
        let vouchers: std::collections::HashSet<i64> = self
            .repo
            .transactions_of(company, Kind::JournalVoucher)?
            .into_iter()
            .filter(|(_, status)| status == "Posted")
            .map(|(t, _)| t)
            .collect();
        let made_by_documents: std::collections::HashSet<i64> =
            self.repo.posted_numbers(company)?.into_iter().map(|(t, _, _)| t).collect();
        Ok(self
            .accounting
            .list_transactions_for_company(company)?
            .into_iter()
            .filter(|t| t.status == TransactionStatus::Posted && t.reverses_transaction_id.is_none())
            .filter_map(|t| {
                let id = t.id?;
                (vouchers.contains(&id)
                    || (!made_by_documents.contains(&id) && t.transaction_type == TransactionType::ManualJournal))
                .then_some(id)
            })
            .collect())
    }

    /// Reverses one ledger entry (a new entry dated `on` that mirrors it; the
    /// original is marked Reversed and kept as history).
    pub fn reverse_entry(&self, company: i64, transaction_id: i64, on: chrono::NaiveDate) -> AppResult<Transaction> {
        if !self.reversible_entries(company)?.contains(&transaction_id) {
            return invalid("Only a posted journal entry that is not yet reversed can be reversed; unpost the document that made any other entry");
        }
        let reversal = self.accounting.reverse_transaction(transaction_id, on)?;
        crate::backend::audit::audit_logs::record_change(
            &self.db,
            None,
            "entry_reversed",
            "Journal entry",
            &transaction_id.to_string(),
            &format!("Reversed by entry {}", reversal.id.unwrap_or_default()),
        );
        Ok(reversal)
    }

    /// Reverses a posted journal voucher's entry; the voucher stays Posted
    /// on file and the books net to nothing.
    pub fn reverse(&self, company: i64, id: i64, on: chrono::NaiveDate) -> AppResult<Transaction> {
        let d = self.repo.get(company, id)?;
        if d.kind != Kind::JournalVoucher {
            return invalid("Only a journal voucher can be reversed; unpost other records");
        }
        let transaction_id = d.transaction_id.filter(|_| d.status == "Posted");
        let Some(transaction_id) = transaction_id else {
            return invalid("Only a posted journal voucher can be reversed");
        };
        self.reverse_entry(company, transaction_id, on)
    }

    /// Archive (`true`) or restore (`false`) records; returns how many changed.
    pub fn set_archived(&self, company: i64, ids: &[i64], archived: bool) -> AppResult<usize> {
        let changed = self.repo.set_archived(company, ids, archived)?;
        if changed > 0 {
            crate::backend::audit::audit_logs::record_change(
                &self.db,
                None,
                if archived { "document_archived" } else { "document_restored" },
                "Documents",
                &changed.to_string(),
                if archived { "Archived" } else { "Restored" },
            );
        }
        Ok(changed)
    }

    pub fn get(&self, company: i64, id: i64) -> AppResult<Document> {
        self.repo.get(company, id)
    }

    pub fn delete(&self, company: i64, ids: &[i64]) -> AppResult<usize> {
        self.repo.delete(company, ids)
    }
    pub fn save_template(&self, d: &Document, name: &str) -> AppResult<()> {
        self.repo.save_template(d, name)
    }
    pub fn templates(&self, company: i64, kind: Kind) -> AppResult<Vec<String>> {
        self.repo.templates(company, kind)
    }
    pub fn template(&self, company: i64, kind: Kind, name: &str) -> AppResult<Document> {
        self.repo.template(company, kind, name)
    }
    pub fn payroll_for(&self, employee: &Document, period: &str) -> AppResult<Document> {
        let mut d = Document::new(employee.company_id, Kind::Payroll);
        for key in d.kind.headers() {
            if employee.fields.contains_key(key) {
                d.set(key, employee.get(key));
            }
        }
        d.set(
            "Employee",
            format!(
                "{} · {} {}",
                employee
                    .id
                    .ok_or_else(|| AppError::Validation("Save employee first".into()))?,
                employee.get("First Name"),
                employee.get("Last Name")
            ),
        );
        d.set(
            "Employee Name",
            format!(
                "{} {}",
                employee.get("First Name"),
                employee.get("Last Name")
            ),
        );
        d.set("Period", period);
        d.set("Basic Salary", employee.get("Basic Salary / Hourly Rate"));
        d.recalculate()?;
        d.set("Days Worked", d.get("Days in Month").to_string());
        d.recalculate()?;
        Ok(d)
    }
    pub fn generate_payroll(
        &self,
        company: i64,
        period: &str,
        employee_ids: &[i64],
    ) -> AppResult<(usize, usize)> {
        let employees = self.list(company, Kind::Employee)?;
        let existing = self.list(company, Kind::Payroll)?;
        let mut created = 0;
        let mut skipped = 0;
        for e in employees
            .iter()
            .filter(|e| e.status == "Active" && e.id.is_some_and(|id| employee_ids.contains(&id)))
        {
            let d = self.payroll_for(e, period)?;
            if existing
                .iter()
                .any(|p| p.get("Employee") == d.get("Employee") && p.get("Period") == period)
            {
                skipped += 1;
            } else {
                self.save(&d)?;
                created += 1;
            }
        }
        Ok((created, skipped))
    }
    /// The accounting entries `d` would make: `(account name, debit, credit)`,
    /// for the form's Preview Entries. `None` for a kind that does not post.
    pub fn preview_entries(&self, d: &Document) -> AppResult<Option<Vec<(String, Decimal, Decimal)>>> {
        let mut d = d.clone();
        d.validate()?;
        if !d.kind.posts() {
            return Ok(None);
        }
        let entry = self.posting(&d)?;
        let accounts = self.accounting.list_accounts_for_company(d.company_id)?;
        Ok(Some(
            entry
                .lines
                .iter()
                .map(|l| {
                    let name = accounts
                        .iter()
                        .find(|a| a.id == Some(l.account_id))
                        .map(|a| format!("{} {}", a.account_code, a.account_name))
                        .unwrap_or_else(|| format!("Account {}", l.account_id));
                    (name, l.debit, l.credit)
                })
                .collect(),
        ))
    }
    fn posting(&self, d: &Document) -> AppResult<Transaction> {
        use Kind::*;
        let accounts = self.accounting.list_accounts_for_company(d.company_id)?;
        let account = |names: &[&str]| -> AppResult<i64> {
            accounts
                .iter()
                .find(|a| a.status == "Active" && names.contains(&a.account_name.as_str()))
                .and_then(|a| a.id)
                .ok_or_else(|| {
                    AppError::Validation(format!("Add an active account named {}", names[0]))
                })
        };
        let date = if d.kind == Payroll {
            parse_date(d.get("Payment Date"))?
        } else {
            parse_date(d.get("Date"))?
        };
        let mut t = Transaction::new(
            d.company_id,
            match d.kind {
                PurchaseInvoice | PurchaseReturn => TransactionType::PurchaseBill,
                SaleInvoice | SaleReturn => TransactionType::SalesInvoice,
                CashReceipt | BankReceipt => TransactionType::CustomerPayment,
                CashPayment | BankPayment => TransactionType::VendorPayment,
                Payroll => TransactionType::Payroll,
                _ => TransactionType::ManualJournal,
            },
            date,
        );
        let total = num(&d.fields, "Total Amount")?;
        match d.kind {
            JournalVoucher => {
                for l in &d.lines {
                    let mut line =
                        TransactionLine::debit(linked_id(get(l, "Account"))?, num(l, "Debit")?);
                    line.credit = num(l, "Credit")?;
                    line.description = Some(get(l, "Narration").into());
                    t.lines.push(line);
                }
            }
            PurchaseInvoice | SaleInvoice => {
                let sale = d.kind == SaleInvoice;
                let control = if sale {
                    account(&["Accounts Receivable (Debtors)", "Accounts Receivable"])?
                } else {
                    account(&["Accounts Payable (Creditors)", "Accounts Payable"])?
                };
                let other = if sale {
                    account(&["Sales", "Sales Revenue"])?
                } else {
                    account(&["Inventory"])?
                };
                t.lines.push(TransactionLine::debit(
                    if sale { control } else { other },
                    total,
                ));
                t.lines.push(TransactionLine::credit(
                    if sale { other } else { control },
                    total,
                ));
                let paid = num(
                    &d.fields,
                    if sale {
                        "Amount Received"
                    } else {
                        "Amount Paid"
                    },
                )?;
                if paid > Decimal::ZERO {
                    let bank = linked_id(d.get("Payment Account"))?;
                    t.lines.push(TransactionLine::debit(
                        if sale { bank } else { control },
                        paid,
                    ));
                    t.lines.push(TransactionLine::credit(
                        if sale { control } else { bank },
                        paid,
                    ));
                }
            }
            PurchaseReturn | SaleReturn => {
                let sale = d.kind == SaleReturn;
                let control = if sale {
                    account(&["Accounts Receivable (Debtors)", "Accounts Receivable"])?
                } else {
                    account(&["Accounts Payable (Creditors)", "Accounts Payable"])?
                };
                let other = if sale {
                    account(&["Sales", "Sales Revenue"])?
                } else {
                    account(&["Inventory"])?
                };
                t.lines.push(TransactionLine::debit(
                    if sale { other } else { control },
                    total,
                ));
                t.lines.push(TransactionLine::credit(
                    if sale { control } else { other },
                    total,
                ));
                let refund = num(&d.fields, "Refund Amount")?;
                if refund > total {
                    return invalid("Refund exceeds return amount");
                }
                if refund > Decimal::ZERO {
                    let bank = linked_id(d.get("Refund Account"))?;
                    t.lines.push(TransactionLine::debit(
                        if sale { control } else { bank },
                        refund,
                    ));
                    t.lines.push(TransactionLine::credit(
                        if sale { bank } else { control },
                        refund,
                    ));
                }
            }
            CashReceipt | BankReceipt | CashPayment | BankPayment => {
                let receipt = matches!(d.kind, CashReceipt | BankReceipt);
                let bank = linked_id(d.get(if matches!(d.kind, BankReceipt | BankPayment) {
                    "Bank Account"
                } else {
                    "Cash Account"
                }))?;
                let contra = if d.is_account_type() {
                    linked_id(d.get("Contra Account"))?
                } else if receipt {
                    account(&["Accounts Receivable (Debtors)", "Accounts Receivable"])?
                } else {
                    account(&["Accounts Payable (Creditors)", "Accounts Payable"])?
                };
                if receipt {
                    t.lines.push(TransactionLine::debit(bank, total));
                    t.lines.push(TransactionLine::credit(contra, total));
                } else {
                    let withholding = num(&d.fields, "WHT Amount")?;
                    if withholding > total {
                        return invalid("Withholding exceeds payment");
                    }
                    t.lines.push(TransactionLine::debit(contra, total));
                    if total > withholding {
                        t.lines
                            .push(TransactionLine::credit(bank, total - withholding));
                    }
                    if withholding > Decimal::ZERO {
                        t.lines.push(TransactionLine::credit(
                            account(&["Taxes Payable"])?,
                            withholding,
                        ));
                    }
                }
            }
            Payroll => {
                let gross = num(&d.fields, "Gross Salary")?;
                let deductions = num(&d.fields, "Total Deductions")?;
                t.lines.push(TransactionLine::debit(
                    linked_id(d.get("Salary Expense Account"))?,
                    gross,
                ));
                if deductions > Decimal::ZERO {
                    t.lines.push(TransactionLine::credit(
                        linked_id(d.get("Deductions Account"))?,
                        deductions,
                    ));
                }
                let net = num(&d.fields, "Net Pay")?;
                if net > Decimal::ZERO {
                    t.lines.push(TransactionLine::credit(
                        linked_id(d.get("Payment Account"))?,
                        net,
                    ));
                }
            }
            _ => return invalid("This document does not post to the ledger"),
        }
        Ok(t)
    }
}
