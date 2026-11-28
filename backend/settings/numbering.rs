//! Document numbering (Settings, Templates, Numbering): a prefix and a
//! number of digits for each of the fourteen document types, and the first
//! number a new prefix starts from. The next number of a type is the highest
//! number in use with its prefix plus one, never below the first number.

use std::collections::BTreeMap;

use rusqlite::{params, Connection};

use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::transactions::documents::Kind;
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2302,
    name: "document_numbering",
    sql: "CREATE TABLE document_numbering (
            company_id INTEGER NOT NULL,
            kind       TEXT NOT NULL,
            prefix     TEXT NOT NULL DEFAULT '',
            digits     INTEGER NOT NULL DEFAULT 0,
            PRIMARY KEY (company_id, kind)
        );
        CREATE TABLE numbering_start (
            company_id INTEGER PRIMARY KEY,
            first      INTEGER NOT NULL
        );",
}];

/// The numbered document types, in the artifact's order.
pub const KINDS: [Kind; 14] = [
    Kind::Quotation,
    Kind::SaleOrder,
    Kind::DeliveryChallan,
    Kind::SaleInvoice,
    Kind::SaleReturn,
    Kind::PurchaseOrder,
    Kind::GoodsReceipt,
    Kind::PurchaseInvoice,
    Kind::PurchaseReturn,
    Kind::CashReceipt,
    Kind::BankReceipt,
    Kind::CashPayment,
    Kind::BankPayment,
    Kind::JournalVoucher,
];

/// The first number when none is set.
pub const DEFAULT_START: u64 = 1001;

/// The prefix a type has until one is chosen (`SI-`).
pub fn default_prefix(kind: Kind) -> String {
    format!("{}-", kind.prefix())
}

/// The numbering as the form edits it: typed text, so a half-typed value can
/// be shown and refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Numbering {
    pub start: String,
    /// Kind label -> (prefix, digits); a missing or empty entry is the default.
    pub rules: BTreeMap<String, (String, String)>,
}

impl Default for Numbering {
    fn default() -> Self {
        Self { start: DEFAULT_START.to_string(), rules: BTreeMap::new() }
    }
}

impl Numbering {
    pub fn prefix_text(&self, kind: Kind) -> String {
        self.rules.get(kind.label()).map(|r| r.0.clone()).unwrap_or_default()
    }

    pub fn digits_text(&self, kind: Kind) -> String {
        self.rules.get(kind.label()).map(|r| r.1.clone()).unwrap_or_default()
    }

    pub fn set_prefix(&mut self, kind: Kind, value: String) {
        self.rules.entry(kind.label().to_string()).or_default().0 = value;
    }

    pub fn set_digits(&mut self, kind: Kind, value: String) {
        self.rules.entry(kind.label().to_string()).or_default().1 = value;
    }

    /// The prefix in use: the one typed, or the default.
    pub fn prefix(&self, kind: Kind) -> String {
        let typed = self.prefix_text(kind);
        let typed = typed.trim();
        if typed.is_empty() { default_prefix(kind) } else { typed.to_string() }
    }

    /// Digits to pad to; 0 is no padding.
    pub fn digits(&self, kind: Kind) -> usize {
        self.digits_text(kind).trim().parse::<usize>().ok().filter(|n| (1..=10).contains(n)).unwrap_or(0)
    }

    pub fn first(&self) -> u64 {
        self.start.trim().parse::<u64>().ok().filter(|n| *n >= 1).unwrap_or(DEFAULT_START)
    }

    /// The checks the form applies before saving, as messages.
    pub fn problems(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.start.trim().parse::<u64>().is_ok_and(|n| (1..=999_999_999).contains(&n)) {
            out.push("The first number must be from 1 to 999999999.".to_string());
        }
        let mut used: BTreeMap<String, &str> = BTreeMap::new();
        for kind in KINDS {
            let typed = self.prefix_text(kind);
            let typed = typed.trim();
            if !typed.is_empty() && !(typed.len() <= 8 && typed.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')) {
                out.push(format!("{} prefix: use 1 to 8 letters, numbers, - or _.", kind.label()));
            }
            let digits = self.digits_text(kind);
            let digits = digits.trim();
            if !digits.is_empty() && !digits.parse::<u32>().is_ok_and(|n| n <= 10) {
                out.push(format!("{} digits must be from 0 to 10.", kind.label()));
            }
            let effective = self.prefix(kind);
            if let Some(other) = used.get(&effective) {
                out.push(format!("{} and {other} use the same prefix \"{effective}\".", kind.label()));
            } else {
                used.insert(effective, kind.label());
            }
        }
        out
    }

    /// A number made of the prefix, the figure and the padding.
    pub fn format(&self, kind: Kind, figure: u64) -> String {
        format!("{}{:0>width$}", self.prefix(kind), figure, width = self.digits(kind))
    }

    /// The next number of `kind` given the highest figure in use with its
    /// prefix.
    pub fn next(&self, kind: Kind, highest_in_use: u64) -> String {
        self.format(kind, highest_in_use.max(self.first() - 1) + 1)
    }
}

/// The saved numbering of a company.
pub fn load_with(c: &Connection, company: i64) -> Numbering {
    let mut n = Numbering::default();
    if let Ok(first) = c.query_row("SELECT first FROM numbering_start WHERE company_id=?1", [company], |r| r.get::<_, i64>(0)) {
        n.start = first.to_string();
    }
    if let Ok(mut q) = c.prepare("SELECT kind, prefix, digits FROM document_numbering WHERE company_id=?1") {
        if let Ok(rows) = q.query_map([company], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) {
            for (kind, prefix, digits) in rows.flatten() {
                n.rules.insert(kind, (prefix, if digits > 0 { digits.to_string() } else { String::new() }));
            }
        }
    }
    n
}

pub fn load(db: &Database, company: i64) -> Numbering {
    db.with_connection(|c| Ok(load_with(c, company))).unwrap_or_default()
}

/// Saves the numbering after its checks; rules left at the defaults are not
/// stored.
pub fn save(db: &Database, company: i64, numbering: &Numbering) -> AppResult<()> {
    let problems = numbering.problems();
    if !problems.is_empty() {
        return Err(AppError::Validation(problems.join("\n")));
    }
    let before = load(db, company);
    db.with_connection(|c| {
        c.execute(
            "INSERT INTO numbering_start (company_id, first) VALUES (?1, ?2) ON CONFLICT(company_id) DO UPDATE SET first=excluded.first",
            params![company, numbering.first() as i64],
        )?;
        c.execute("DELETE FROM document_numbering WHERE company_id=?1", [company])?;
        for kind in KINDS {
            let prefix = numbering.prefix_text(kind).trim().to_string();
            let digits = numbering.digits(kind) as i64;
            if !prefix.is_empty() || digits > 0 {
                c.execute(
                    "INSERT INTO document_numbering (company_id, kind, prefix, digits) VALUES (?1, ?2, ?3, ?4)",
                    params![company, kind.label(), prefix, digits],
                )?;
            }
        }
        Ok(())
    })?;
    let mut changes: Vec<(String, String, String)> = vec![("First number".into(), before.first().to_string(), numbering.first().to_string())];
    for kind in KINDS {
        changes.push((format!("{} prefix", kind.label()), before.prefix(kind), numbering.prefix(kind)));
        changes.push((format!("{} digits", kind.label()), before.digits(kind).to_string(), numbering.digits(kind).to_string()));
    }
    let refs: Vec<(&str, &str, &str)> = changes.iter().map(|(f, o, n)| (f.as_str(), o.as_str(), n.as_str())).collect();
    crate::backend::audit::audit_logs::record_field_changes(db, None, "numbering_updated", "Document numbering", "", &refs);
    Ok(())
}

/// The next number of `kind`, from the document numbers already in use.
pub fn next_number(c: &Connection, company: i64, kind: Kind) -> AppResult<String> {
    let numbering = load_with(c, company);
    let prefix = if KINDS.contains(&kind) { numbering.prefix(kind) } else { default_prefix(kind) };
    let mut q = c.prepare("SELECT number FROM workflow_documents WHERE company_id=? AND kind=? AND number IS NOT NULL")?;
    let highest = q
        .query_map(params![company, kind.label()], |r| r.get::<_, String>(0))?
        .filter_map(Result::ok)
        .filter_map(|n| n.strip_prefix(&prefix).and_then(|t| t.parse::<u64>().ok()))
        .max()
        .unwrap_or(0);
    if KINDS.contains(&kind) {
        Ok(numbering.next(kind, highest))
    } else {
        Ok(format!("{prefix}{}", highest.max(DEFAULT_START - 1) + 1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_the_prefix_and_1001() {
        let n = Numbering::default();
        assert_eq!(n.next(Kind::SaleInvoice, 0), "SI-1001");
        assert_eq!(n.next(Kind::SaleInvoice, 1004), "SI-1005");
    }

    #[test]
    fn a_prefix_digits_and_first_number_change_the_next_number() {
        let mut n = Numbering { start: "5".into(), ..Numbering::default() };
        n.set_prefix(Kind::Quotation, "QUO-".into());
        n.set_digits(Kind::Quotation, "4".into());
        assert_eq!(n.next(Kind::Quotation, 0), "QUO-0005");
        assert_eq!(n.next(Kind::Quotation, 7), "QUO-0008");
        assert!(n.problems().is_empty());
    }

    #[test]
    fn bad_prefixes_digits_start_and_duplicates_are_refused() {
        let mut n = Numbering { start: "0".into(), ..Numbering::default() };
        n.set_prefix(Kind::Quotation, "TOO-LONG-PREFIX".into());
        n.set_prefix(Kind::SaleOrder, "SI-".into());
        n.set_digits(Kind::DeliveryChallan, "11".into());
        let problems = n.problems();
        assert!(problems.iter().any(|p| p.contains("first number")), "{problems:?}");
        assert!(problems.iter().any(|p| p.contains("Quotation prefix")));
        assert!(problems.iter().any(|p| p.contains("same prefix")));
        assert!(problems.iter().any(|p| p.contains("Delivery Challan digits")));
    }

    #[test]
    fn saved_numbering_is_used_for_the_next_document_number_and_logged() {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let mut n = Numbering::default();
        n.set_prefix(Kind::SaleInvoice, "INV".into());
        n.set_digits(Kind::SaleInvoice, "5".into());
        save(&db, 1, &n).unwrap();
        assert_eq!(load(&db, 1).prefix(Kind::SaleInvoice), "INV");
        assert_eq!(db.with_connection(|c| next_number(c, 1, Kind::SaleInvoice)).unwrap(), "INV01001");
        assert_eq!(db.with_connection(|c| next_number(c, 1, Kind::Quotation)).unwrap(), "QT-1001");
        let changes = crate::backend::audit::audit_logs::search(&db, "change.", "INV", 10).unwrap();
        assert!(changes.iter().any(|r| r.field == "Sale Invoice prefix" && r.old_value == "SI-" && r.new_value == "INV"), "{changes:?}");
        n.start = "x".into();
        assert!(save(&db, 1, &n).is_err());
    }
}
