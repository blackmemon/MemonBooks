//! Customers and vendors, without any screen: the ids the lists show, the
//! payment-terms label, a party's balance and ledger worked out from the
//! document records (the artifact's `partyBal`), the open invoices, the
//! documents and the tasks the preview lists.
//!
//! For a customer an invoice is a debit and a receipt or a return a credit;
//! for a vendor a bill is a credit and a payment or a return a debit. Only
//! posted records count. The net balance is what the customer owes (opening
//! balance plus debits less credits) or what is owed the vendor (opening
//! balance plus credits less debits). It must stay free of UI.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::parties::customers::Customer;
use crate::backend::parties::vendors::Vendor;
use crate::backend::transactions::documents::{get, Document, Kind};

/// Which side of the books a party is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Customer,
    Vendor,
}

impl Side {
    /// `CUS-` or `VEN-`.
    pub fn prefix(self) -> &'static str {
        match self {
            Side::Customer => "CUS-",
            Side::Vendor => "VEN-",
        }
    }

    /// The document field naming the party.
    fn field(self) -> &'static str {
        match self {
            Side::Customer => "Customer",
            Side::Vendor => "Vendor",
        }
    }
}

/// `CUS-001`: the list's ID for customer number `id`.
pub fn display_id(id: i64) -> String {
    Side::Customer.display_id(id)
}

impl Side {
    /// `CUS-001` / `VEN-001`.
    pub fn display_id(self, id: i64) -> String {
        format!("{}{id:03}", self.prefix())
    }
}

/// What the ledger needs to know of a customer or a vendor.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    pub id: Option<i64>,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub address: Option<String>,
    pub ntn: Option<String>,
    pub credit_limit: Decimal,
    pub opening_balance: Decimal,
    pub created_on: Option<NaiveDate>,
}

impl From<&Customer> for Profile {
    fn from(c: &Customer) -> Self {
        Self {
            id: c.id,
            phone: c.phone.clone(),
            email: c.email.clone(),
            address: c.mailing_address.clone(),
            ntn: c.tax_id.clone(),
            credit_limit: c.credit_limit,
            opening_balance: c.opening_balance,
            created_on: c.created_on,
        }
    }
}

impl From<&Vendor> for Profile {
    fn from(v: &Vendor) -> Self {
        Self {
            id: v.id,
            phone: v.phone.clone(),
            email: v.email.clone(),
            address: v.mailing_address.clone(),
            ntn: v.tax_id.clone(),
            credit_limit: v.credit_limit,
            opening_balance: v.opening_balance,
            created_on: v.created_on,
        }
    }
}

/// The payment-terms name for a number of days (`Net 30`; `Due on receipt`
/// for none).
pub fn terms_label(days: i32) -> String {
    if days <= 0 {
        "Due on receipt".to_string()
    } else {
        format!("Net {days}")
    }
}

/// The initials of a name's first two words (`Al-Noor Textiles` → `AT`).
pub fn initials(name: &str) -> String {
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let first = words.next().and_then(|w| w.chars().next());
    let second = words.next().and_then(|w| w.chars().next());
    match (first, second) {
        (Some(a), Some(b)) => format!("{a}{b}").to_uppercase(),
        (Some(a), None) => a.to_uppercase().to_string(),
        _ => "?".to_string(),
    }
}

fn dec(text: &str) -> Decimal {
    text.trim().parse().unwrap_or_default()
}

/// Whether the document counts in the books (`isPostedDoc`).
fn counts(d: &Document) -> bool {
    matches!(d.status.as_str(), "Posted" | "Paid")
}

/// Whether a `Customer` or `Vendor` field value (`7 · Al-Noor`) names party `id`.
fn is_party(value: &str, id: i64) -> bool {
    value.split(" · ").next().and_then(|n| n.parse::<i64>().ok()) == Some(id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    pub side: Side,
    pub opening: Decimal,
    /// The debits of the posted documents (without the opening balance).
    pub dr: Decimal,
    /// The credits of the posted documents.
    pub cr: Decimal,
    pub limit: Decimal,
}

impl Balance {
    /// What the customer owes, or what is owed the vendor.
    pub fn net(&self) -> Decimal {
        match self.side {
            Side::Customer => self.opening + self.dr - self.cr,
            Side::Vendor => self.opening + self.cr - self.dr,
        }
    }

    /// The debit side with the opening balance, as the preview card shows it.
    pub fn debit_total(&self) -> Decimal {
        match self.side {
            Side::Customer => self.opening + self.dr,
            Side::Vendor => self.dr,
        }
    }

    /// The credit side with the opening balance.
    pub fn credit_total(&self) -> Decimal {
        match self.side {
            Side::Customer => self.cr,
            Side::Vendor => self.opening + self.cr,
        }
    }

    /// The credit limit still unused (`avail`).
    pub fn available(&self) -> Decimal {
        self.limit - self.net()
    }

    /// How much of the limit is used, in whole percent (0 when there is none).
    pub fn used_percent(&self) -> i64 {
        if self.limit > Decimal::ZERO {
            use rust_decimal::prelude::ToPrimitive;
            (self.net().max(Decimal::ZERO) / self.limit * Decimal::from(100))
                .round()
                .to_i64()
                .unwrap_or(0)
        } else {
            0
        }
    }
}

/// One line of the ledger.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub date: String,
    pub number: String,
    pub detail: String,
    pub debit: Decimal,
    pub credit: Decimal,
    pub balance: Decimal,
}

/// An invoice or bill still to be settled.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenInvoice {
    pub number: String,
    pub date: String,
    pub due: String,
    pub total: Decimal,
    pub outstanding: Decimal,
    pub overdue: bool,
}

/// A document that touches the party (the preview's Documents tab).
#[derive(Debug, Clone, PartialEq)]
pub struct DocumentRow {
    pub id: Option<i64>,
    pub number: String,
    pub description: String,
    pub date: String,
    pub due: String,
    pub amount: Decimal,
}

/// Something to do about the party (the preview's Open Tasks tab).
#[derive(Debug, Clone, PartialEq)]
pub struct Task {
    pub title: String,
    pub when: String,
    /// `Open`, `Overdue`, `Info needed`, `Attention` or a document status.
    pub status: String,
    pub overdue: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ledger {
    pub balance: Balance,
    pub entries: Vec<Entry>,
    pub open_invoices: Vec<OpenInvoice>,
    pub documents: Vec<DocumentRow>,
    pub tasks: Vec<Task>,
}

/// The documents of `docs` that name the party, with what each does to the
/// ledger: `(document, detail, debit, credit)`.
fn postings(side: Side, id: i64, docs: &[Document]) -> Vec<(&Document, String, Decimal, Decimal)> {
    let field = side.field();
    let mut out = Vec::new();
    for d in docs.iter().filter(|d| counts(d)) {
        match (side, d.kind) {
            (Side::Customer, Kind::SaleInvoice) if is_party(d.get(field), id) => {
                out.push((d, "Sale invoice".to_string(), dec(d.get("Total Amount")), Decimal::ZERO));
                let paid = dec(d.get("Amount Received"));
                if paid > Decimal::ZERO {
                    out.push((d, "Paid at invoice".to_string(), Decimal::ZERO, paid));
                }
            }
            (Side::Customer, Kind::SaleReturn) if is_party(d.get(field), id) => {
                let credit = dec(d.get("Total Amount")) - dec(d.get("Refund Amount"));
                out.push((d, "Sale return".to_string(), Decimal::ZERO, credit));
            }
            (Side::Customer, Kind::CashReceipt | Kind::BankReceipt) | (Side::Vendor, Kind::CashPayment | Kind::BankPayment) => {
                let detail = if side == Side::Customer { "Receipt" } else { "Payment" };
                for l in d.lines.iter().filter(|l| is_party(get(l, field), id)) {
                    out.push((d, detail.to_string(), if side == Side::Customer { Decimal::ZERO } else { dec(get(l, "Amount")) }, if side == Side::Customer { dec(get(l, "Amount")) } else { Decimal::ZERO }));
                }
            }
            (Side::Vendor, Kind::PurchaseInvoice) if is_party(d.get(field), id) => {
                out.push((d, "Purchase invoice".to_string(), Decimal::ZERO, dec(d.get("Total Amount"))));
                let paid = dec(d.get("Amount Paid"));
                if paid > Decimal::ZERO {
                    out.push((d, "Paid at invoice".to_string(), paid, Decimal::ZERO));
                }
            }
            (Side::Vendor, Kind::PurchaseReturn) if is_party(d.get(field), id) => {
                let debit = dec(d.get("Total Amount")) - dec(d.get("Refund Amount"));
                out.push((d, "Purchase return".to_string(), debit, Decimal::ZERO));
            }
            _ => {}
        }
    }
    out
}

/// The party's balance from the posted documents.
pub fn balance(side: Side, profile: &Profile, docs: &[Document]) -> Balance {
    let (mut dr, mut cr) = (Decimal::ZERO, Decimal::ZERO);
    if let Some(id) = profile.id {
        for (_, _, d, c) in postings(side, id, docs) {
            dr += d;
            cr += c;
        }
    }
    Balance { side, opening: profile.opening_balance, dr, cr, limit: profile.credit_limit }
}

fn total_of(d: &Document) -> Decimal {
    dec(d.get("Total Amount"))
}

/// The ledger, open invoices, documents and tasks of one party, as of
/// `today`.
pub fn ledger(side: Side, profile: &Profile, docs: &[Document], today: NaiveDate) -> Ledger {
    let balance = balance(side, profile, docs);
    let Some(id) = profile.id else {
        return Ledger { balance, entries: Vec::new(), open_invoices: Vec::new(), documents: Vec::new(), tasks: Vec::new() };
    };
    let field = side.field();

    let mut lines = postings(side, id, docs);
    lines.sort_by(|a, b| a.0.get("Date").cmp(b.0.get("Date")).then(a.0.number.cmp(&b.0.number)));
    // The running balance is what the customer owes / what is owed the vendor.
    let sign = if side == Side::Customer { Decimal::ONE } else { -Decimal::ONE };
    let mut running = Decimal::ZERO;
    let mut entries = Vec::new();
    if profile.opening_balance != Decimal::ZERO {
        running = profile.opening_balance;
        let (debit, credit) = if side == Side::Customer { (profile.opening_balance, Decimal::ZERO) } else { (Decimal::ZERO, profile.opening_balance) };
        entries.push(Entry {
            date: profile.created_on.map(|d| d.to_string()).unwrap_or_default(),
            number: String::new(),
            detail: "Opening balance".into(),
            debit,
            credit,
            balance: running,
        });
    }
    for (d, detail, debit, credit) in lines {
        running += sign * (debit - credit);
        entries.push(Entry { date: d.get("Date").to_string(), number: d.number.clone(), detail, debit, credit, balance: running });
    }

    let touches = |d: &Document| match (side, d.kind) {
        (Side::Customer, Kind::CashReceipt | Kind::BankReceipt) | (Side::Vendor, Kind::CashPayment | Kind::BankPayment) => {
            d.lines.iter().any(|l| is_party(get(l, field), id))
        }
        (Side::Customer, Kind::Quotation | Kind::SaleOrder | Kind::DeliveryChallan | Kind::SaleInvoice | Kind::SaleReturn)
        | (Side::Vendor, Kind::PurchaseOrder | Kind::GoodsReceipt | Kind::PurchaseInvoice | Kind::PurchaseReturn) => {
            is_party(d.get(field), id)
        }
        _ => false,
    };
    let invoice_kind = if side == Side::Customer { Kind::SaleInvoice } else { Kind::PurchaseInvoice };
    let paid_field = if side == Side::Customer { "Amount Received" } else { "Amount Paid" };
    let mut mine: Vec<&Document> = docs.iter().filter(|d| touches(d)).collect();
    mine.sort_by(|a, b| b.get("Date").cmp(a.get("Date")).then(b.number.cmp(&a.number)));

    let today_text = today.to_string();
    let mut open_invoices = Vec::new();
    let mut tasks = Vec::new();
    for d in &mine {
        if d.kind == invoice_kind && counts(d) {
            let outstanding = total_of(d) - dec(d.get(paid_field));
            if outstanding > Decimal::ZERO {
                let due = d.get("Due Date").to_string();
                let overdue = !due.is_empty() && due < today_text;
                open_invoices.push(OpenInvoice { number: d.number.clone(), date: d.get("Date").to_string(), due: due.clone(), total: total_of(d), outstanding, overdue });
                tasks.push(Task {
                    title: format!("{} {}", if side == Side::Customer { "Collect payment for" } else { "Pay bill" }, d.number),
                    when: format!("Due {due}"),
                    status: if overdue { "Overdue" } else { "Open" }.into(),
                    overdue,
                });
            }
        } else if !counts(d) && d.kind == invoice_kind && d.status != "Cancelled" {
            tasks.push(Task {
                title: format!("Post {} {}", if side == Side::Customer { "sale invoice" } else { "purchase invoice" }, d.number),
                when: d.get("Date").to_string(),
                status: d.status.clone(),
                overdue: false,
            });
        }
    }
    for (label, value) in [
        ("phone number", profile.phone.as_deref()),
        ("email", profile.email.as_deref()),
        ("address", profile.address.as_deref()),
        ("NTN", profile.ntn.as_deref()),
    ] {
        if value.is_none_or(|v| v.trim().is_empty()) {
            tasks.push(Task { title: format!("Add {label}"), when: "Missing".into(), status: "Info needed".into(), overdue: false });
        }
    }
    if profile.credit_limit > Decimal::ZERO && balance.net() > profile.credit_limit {
        tasks.push(Task {
            title: "Review credit limit".into(),
            when: format!("Over by {:.2}", (balance.net() - profile.credit_limit).round_dp(2)),
            status: "Attention".into(),
            overdue: true,
        });
    }

    let documents = mine
        .iter()
        .map(|d| DocumentRow {
            id: d.id,
            number: d.number.clone(),
            description: format!("{} · {}", d.kind.label(), d.status),
            date: d.get("Date").to_string(),
            due: d.get("Due Date").to_string(),
            amount: match d.kind {
                Kind::CashReceipt | Kind::BankReceipt | Kind::CashPayment | Kind::BankPayment => {
                    d.lines.iter().filter(|l| is_party(get(l, field), id)).map(|l| dec(get(l, "Amount"))).sum()
                }
                _ => total_of(d),
            },
        })
        .collect();

    Ledger { balance, entries, open_invoices, documents, tasks }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn customer() -> Profile {
        Profile {
            id: Some(7),
            credit_limit: dec!(500),
            opening_balance: dec!(100),
            created_on: NaiveDate::from_ymd_opt(2026, 1, 1),
            ..Profile::default()
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn doc(kind: Kind, number: &str, party: &str, total: &str, paid: &str, status: &str, date: &str, due: &str) -> Document {
        let mut d = Document::new(1, kind);
        d.number = number.into();
        d.status = status.into();
        let field = if matches!(kind, Kind::PurchaseInvoice | Kind::PurchaseReturn) { "Vendor" } else { "Customer" };
        d.set(field, party);
        d.set("Total Amount", total);
        d.set("Amount Received", paid);
        d.set("Amount Paid", paid);
        d.set("Date", date);
        d.set("Due Date", due);
        d
    }

    fn invoice(number: &str, customer: &str, total: &str, paid: &str, status: &str, date: &str, due: &str) -> Document {
        doc(Kind::SaleInvoice, number, customer, total, paid, status, date, due)
    }

    fn line_doc(kind: Kind, number: &str, field: &str, party: &str, amount: &str) -> Document {
        let mut d = Document::new(1, kind);
        d.number = number.into();
        d.status = "Posted".into();
        d.set("Date", "2026-02-10");
        let mut line = std::collections::BTreeMap::new();
        line.insert(field.to_string(), party.to_string());
        line.insert("Amount".to_string(), amount.to_string());
        d.lines = vec![line.into_iter().collect()];
        d
    }

    fn receipt(number: &str, customer: &str, amount: &str) -> Document {
        line_doc(Kind::CashReceipt, number, "Customer", customer, amount)
    }

    #[test]
    fn ids_terms_and_initials_follow_the_artifact() {
        assert_eq!(display_id(1), "CUS-001");
        assert_eq!(Side::Vendor.display_id(12), "VEN-012");
        assert_eq!(display_id(1234), "CUS-1234");
        assert_eq!(terms_label(30), "Net 30");
        assert_eq!(terms_label(0), "Due on receipt");
        assert_eq!(initials("Al-Noor Textiles"), "AN");
        assert_eq!(initials("Walk-in Customer"), "WI", "a hyphen splits words, as in the artifact");
        assert_eq!(initials("solo"), "S");
        assert_eq!(initials(""), "?");
    }

    #[test]
    fn a_customers_balance_counts_the_opening_balance_posted_invoices_receipts_and_returns() {
        let docs = vec![
            invoice("SI-1", "7 · Al-Noor", "300", "50", "Posted", "2026-02-01", "2026-03-01"),
            invoice("SI-2", "7 · Al-Noor", "999", "0", "Draft", "2026-02-02", "2026-03-02"),
            invoice("SI-3", "8 · Other", "40", "0", "Posted", "2026-02-02", "2026-03-02"),
            receipt("CR-1", "7 · Al-Noor", "120"),
            receipt("CR-2", "9 · Someone", "5"),
        ];
        let b = balance(Side::Customer, &customer(), &docs);
        assert_eq!((b.dr, b.cr), (dec!(300), dec!(170)), "300 invoiced; 50 paid at the invoice + 120 received");
        assert_eq!(b.net(), dec!(230), "opening 100 + 300 - 170");
        assert_eq!((b.debit_total(), b.credit_total()), (dec!(400), dec!(170)));
        assert_eq!(b.available(), dec!(270));
        assert_eq!(b.used_percent(), 46);
    }

    #[test]
    fn a_vendors_balance_is_what_is_owed_it() {
        let docs = vec![
            doc(Kind::PurchaseInvoice, "PI-1", "7 · Crescent", "1000", "200", "Posted", "2026-02-01", "2026-03-01"),
            line_doc(Kind::BankPayment, "BP-1", "Vendor", "7 · Crescent", "300"),
            doc(Kind::PurchaseInvoice, "PI-2", "7 · Crescent", "5", "0", "Draft", "2026-02-02", "2026-03-01"),
        ];
        let b = balance(Side::Vendor, &customer(), &docs);
        assert_eq!((b.dr, b.cr), (dec!(500), dec!(1000)), "200 paid at the bill + 300 paid; 1000 billed");
        assert_eq!(b.net(), dec!(600), "opening 100 + 1000 - 500");
        assert_eq!((b.debit_total(), b.credit_total()), (dec!(500), dec!(1100)));
        let l = ledger(Side::Vendor, &customer(), &docs, NaiveDate::from_ymd_opt(2026, 4, 1).unwrap());
        assert_eq!(l.entries[0].credit, dec!(100), "the opening balance is a credit for a vendor");
        assert_eq!(l.entries.last().unwrap().balance, dec!(600));
        assert!(l.tasks.iter().any(|t| t.title == "Pay bill PI-1" && t.status == "Overdue"));
        assert_eq!(l.open_invoices[0].outstanding, dec!(800));
    }

    #[test]
    fn a_return_credits_what_was_not_refunded() {
        let mut ret = Document::new(1, Kind::SaleReturn);
        ret.status = "Posted".into();
        ret.set("Customer", "7 · Al-Noor");
        ret.set("Total Amount", "80");
        ret.set("Refund Amount", "30");
        let b = balance(Side::Customer, &customer(), &[ret]);
        assert_eq!(b.cr, dec!(50));
    }

    #[test]
    fn the_ledger_runs_the_balance_and_lists_open_invoices_and_tasks() {
        let docs = vec![
            invoice("SI-1", "7 · Al-Noor", "300", "50", "Posted", "2026-02-01", "2026-02-20"),
            receipt("CR-1", "7 · Al-Noor", "120"),
        ];
        let today = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let l = ledger(Side::Customer, &customer(), &docs, today);
        assert_eq!(l.entries.len(), 4, "opening, invoice, paid at invoice, receipt");
        assert_eq!(l.entries[0].detail, "Opening balance");
        assert_eq!(l.entries.last().unwrap().balance, l.balance.net());
        assert_eq!(l.open_invoices.len(), 1);
        assert_eq!(l.open_invoices[0].outstanding, dec!(250));
        assert!(l.open_invoices[0].overdue);
        assert!(l.tasks.iter().any(|t| t.title == "Collect payment for SI-1" && t.status == "Overdue"));
        assert!(l.tasks.iter().any(|t| t.title == "Add phone number"), "a missing phone is a task");
        assert_eq!(l.documents.len(), 2);
        assert_eq!(l.documents[0].number, "CR-1", "newest first");
    }

    #[test]
    fn a_party_over_the_limit_gets_a_review_task_and_no_limit_means_zero_percent() {
        let docs = vec![invoice("SI-1", "7 · Al-Noor", "900", "0", "Posted", "2026-02-01", "2026-03-01")];
        let today = NaiveDate::from_ymd_opt(2026, 2, 5).unwrap();
        let l = ledger(Side::Customer, &customer(), &docs, today);
        assert!(l.tasks.iter().any(|t| t.title == "Review credit limit" && t.status == "Attention"));
        let free = Profile { credit_limit: Decimal::ZERO, ..customer() };
        assert_eq!(balance(Side::Customer, &free, &docs).used_percent(), 0);
    }
}
