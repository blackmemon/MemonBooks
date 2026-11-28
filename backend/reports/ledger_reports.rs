//! Ledger-based reports of the artifact: Account Statement and Bank Book (one
//! account with a running balance), Customer and Vendor Ledger (a party's
//! invoices, returns and receipts or payments) and the Cash Flow Statement.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::accounting::accounting_rules::{AccountType, NormalBalance};
use crate::backend::reports::document_reports::ReportTable;
use crate::backend::transactions::documents::{get, Document};
use crate::backend::transactions::transaction::Transaction;
use crate::backend::transactions::transaction_status::TransactionStatus;

fn money(d: Decimal) -> String {
    format!("{:.2}", d.round_dp(2))
}

fn dec(text: &str) -> Decimal {
    text.trim().parse().unwrap_or_default()
}

/// The part of `entries` that counts: posted ones only (drafts never count).
fn posted(entries: &[Transaction]) -> impl Iterator<Item = &Transaction> {
    entries.iter().filter(|e| e.status != TransactionStatus::Draft)
}

/// Account Statement / Bank Book: the opening balance, every posted line on
/// `account_id` in the range with a running balance, and the closing balance.
pub fn account_statement(
    title: &str,
    entries: &[Transaction],
    account_id: i64,
    normal: NormalBalance,
    opening: Decimal,
    from: Option<NaiveDate>,
    to: Option<NaiveDate>,
) -> ReportTable {
    let sign = if normal == NormalBalance::Debit { Decimal::ONE } else { -Decimal::ONE };
    let mut sorted: Vec<&Transaction> = posted(entries).collect();
    sorted.sort_by_key(|e| (e.transaction_date, e.id));
    // Balance brought forward: everything before the range.
    let mut balance = opening;
    if let Some(from) = from {
        for e in sorted.iter().filter(|e| e.transaction_date < from) {
            for l in e.lines.iter().filter(|l| l.account_id == account_id) {
                balance += sign * (l.debit - l.credit);
            }
        }
    }
    let brought_forward = balance;
    let (mut dr, mut cr) = (Decimal::ZERO, Decimal::ZERO);
    let mut rows = vec![vec![
        String::new(),
        String::new(),
        "Balance brought forward".to_string(),
        String::new(),
        String::new(),
        money(brought_forward),
    ]];
    for e in sorted
        .iter()
        .filter(|e| from.is_none_or(|f| e.transaction_date >= f) && to.is_none_or(|t| e.transaction_date <= t))
    {
        for l in e.lines.iter().filter(|l| l.account_id == account_id) {
            balance += sign * (l.debit - l.credit);
            dr += l.debit;
            cr += l.credit;
            rows.push(vec![
                e.transaction_date.to_string(),
                e.id.map(|id| format!("JE-{id}")).unwrap_or_default(),
                l.description.clone().or_else(|| e.description.clone()).unwrap_or_default(),
                money(l.debit),
                money(l.credit),
                money(balance),
            ]);
        }
    }
    ReportTable {
        title: title.into(),
        columns: vec!["Date", "Entry", "Narration", "Debit", "Credit", "Balance"],
        rows,
        totals: Some(vec![
            String::new(),
            String::new(),
            "Closing balance".into(),
            money(dr),
            money(cr),
            money(balance),
        ]),
    }
}

/// Customer or Vendor Ledger as the artifact draws it: the party's opening
/// balance, then one row per posted invoice (or bill), return, receipt or
/// payment, oldest first, with a running balance. For a customer an invoice
/// debits the total and credits what was paid at once, a return credits its
/// total less the refund and a receipt credits; a vendor is the mirror image
/// and the balance is what is owed to them.
pub fn party_ledger(customer: bool, party: &str, opening: Decimal, docs: &[Document]) -> ReportTable {
    use crate::backend::transactions::documents::Kind::*;
    // (date, document, debit, credit)
    let mut lines: Vec<(String, String, Decimal, Decimal)> = Vec::new();
    let name_of = |raw: &str| raw.split_once(" · ").map_or(raw.to_string(), |(_, n)| n.to_string());
    let key = if customer { "Customer" } else { "Vendor" };
    for d in docs.iter().filter(|d| matches!(d.status.as_str(), "Posted" | "Paid")) {
        let date = d.get("Date").to_string();
        let total = dec(d.get("Total Amount"));
        match d.kind {
            SaleInvoice if customer && name_of(d.get(key)) == party => {
                lines.push((date, format!("Invoice {}", d.number), total, dec(d.get("Amount Received"))));
            }
            PurchaseInvoice if !customer && name_of(d.get(key)) == party => {
                lines.push((date, format!("Bill {}", d.number), dec(d.get("Amount Paid")), total));
            }
            SaleReturn if customer && name_of(d.get(key)) == party => {
                lines.push((date, format!("Return {}", d.number), Decimal::ZERO, total - dec(d.get("Refund Amount"))));
            }
            PurchaseReturn if !customer && name_of(d.get(key)) == party => {
                lines.push((date, format!("Return {}", d.number), total - dec(d.get("Refund Amount")), Decimal::ZERO));
            }
            CashReceipt | BankReceipt if customer => {
                for l in d.lines.iter().filter(|l| name_of(get(l, key)) == party) {
                    lines.push((date.clone(), format!("Receipt {}", d.number), Decimal::ZERO, dec(get(l, "Amount"))));
                }
            }
            CashPayment | BankPayment if !customer => {
                for l in d.lines.iter().filter(|l| name_of(get(l, key)) == party) {
                    lines.push((date.clone(), format!("Payment {}", d.number), dec(get(l, "Amount")), Decimal::ZERO));
                }
            }
            _ => {}
        }
    }
    lines.sort_by(|a, b| a.0.cmp(&b.0));
    let mut balance = opening;
    let (mut dr, mut cr) = (Decimal::ZERO, Decimal::ZERO);
    let blank = |v: Decimal| if v.is_zero() { String::new() } else { money(v) };
    let mut rows = vec![vec![String::new(), "Opening balance".to_string(), String::new(), String::new(), money(opening)]];
    for (date, document, debit, credit) in lines {
        balance += if customer { debit - credit } else { credit - debit };
        dr += debit;
        cr += credit;
        rows.push(vec![date, document, blank(debit), blank(credit), money(balance)]);
    }
    ReportTable {
        title: if customer { "Customer Ledger" } else { "Vendor Ledger" }.into(),
        columns: vec!["Date", "Document", "Debit", "Credit", "Balance"],
        rows,
        totals: Some(vec![String::new(), "Totals / closing balance".into(), money(dr), money(cr), money(balance)]),
    }
}

/// An account as the cash flow statement needs it.
#[derive(Debug, Clone)]
pub struct FlowAccount {
    pub id: i64,
    pub name: String,
    pub kind: AccountType,
    /// A cash or bank account (its movements are the cash flow).
    pub is_cash: bool,
    pub opening: Decimal,
}

/// Which activity the other side of a cash movement belongs to.
fn activity(account: &FlowAccount) -> usize {
    let name = account.name.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    match account.kind {
        AccountType::Equity => 2,
        AccountType::Liability if has(&["loan", "borrow", "capital", "debenture"]) => 2,
        AccountType::Asset if has(&["fixed", "equipment", "machin", "building", "property", "vehicle", "furniture", "land", "investment"]) => 1,
        _ => 0,
    }
}

/// Cash Flow Statement: opening cash and bank, the net cash movement of each
/// activity in the range (operating, investing, financing, by the account on
/// the other side), the net change and the closing balance.
pub fn cash_flow(entries: &[Transaction], accounts: &[FlowAccount], from: Option<NaiveDate>, to: Option<NaiveDate>) -> ReportTable {
    let find = |id: i64| accounts.iter().find(|a| a.id == id);
    let mut opening: Decimal = accounts.iter().filter(|a| a.is_cash).map(|a| a.opening).sum();
    let mut activities = [Decimal::ZERO; 3];
    for e in posted(entries) {
        let cash: Decimal = e.lines.iter().filter(|l| find(l.account_id).is_some_and(|a| a.is_cash)).map(|l| l.debit - l.credit).sum();
        if cash.is_zero() {
            continue;
        }
        if from.is_some_and(|f| e.transaction_date < f) {
            opening += cash;
            continue;
        }
        if to.is_some_and(|t| e.transaction_date > t) {
            continue;
        }
        let other = e
            .lines
            .iter()
            .filter_map(|l| find(l.account_id).filter(|a| !a.is_cash).map(|a| (a, (l.debit - l.credit).abs())))
            .max_by_key(|(_, amount)| *amount);
        if let Some((account, _)) = other {
            activities[activity(account)] += cash;
        }
    }
    let net: Decimal = activities.iter().sum();
    let line = |label: &str, value: Decimal| vec![label.to_string(), money(value)];
    ReportTable {
        title: "Cash Flow Statement".into(),
        columns: vec!["Item", "Amount"],
        rows: vec![
            line("Opening cash and bank", opening),
            line("Operating activities", activities[0]),
            line("Investing activities", activities[1]),
            line("Financing activities", activities[2]),
            line("Net change in cash", net),
            line("Closing cash and bank", opening + net),
        ],
        totals: None,
    }
}

/// A date box's text: blank is no limit, otherwise `YYYY-MM-DD`.
pub fn date_box(text: &str) -> Result<Option<NaiveDate>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d").map(Some).map_err(|_| format!("'{text}' is not a date (use YYYY-MM-DD)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::transactions::documents::{Document, Kind};
    use crate::backend::transactions::transaction_lines::TransactionLine;
    use crate::backend::transactions::transaction_types::TransactionType;
    use rust_decimal_macros::dec;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn entry(id: i64, date: &str, debit: i64, credit: i64, amount: Decimal) -> Transaction {
        let mut t = Transaction::new(1, TransactionType::ManualJournal, d(date))
            .with_line(TransactionLine::debit(debit, amount))
            .with_line(TransactionLine::credit(credit, amount));
        t.id = Some(id);
        t.status = TransactionStatus::Posted;
        t.description = Some(format!("entry {id}"));
        t
    }

    #[test]
    fn an_account_statement_runs_a_balance_and_brings_forward_earlier_days() {
        // Account 10 is cash (debit normal), opening 1000.
        let entries = vec![
            entry(1, "2026-10-01", 10, 40, dec!(500)),
            entry(2, "2026-11-05", 10, 40, dec!(200)),
            entry(3, "2026-11-10", 41, 10, dec!(300)),
        ];
        let all = account_statement("Account Statement", &entries, 10, NormalBalance::Debit, dec!(1000), None, None);
        assert_eq!(all.rows.last().unwrap()[5], "1400.00");
        let nov = account_statement("Bank Book", &entries, 10, NormalBalance::Debit, dec!(1000), Some(d("2026-11-01")), None);
        assert_eq!(nov.rows[0][5], "1500.00", "brought forward includes October");
        assert_eq!(nov.rows[1][5], "1700.00");
        assert_eq!(nov.rows[2][5], "1400.00");
        assert_eq!(nov.totals.unwrap()[5], "1400.00");
    }

    #[test]
    fn a_credit_normal_account_grows_on_credits_and_drafts_are_ignored() {
        let mut draft = entry(2, "2026-11-05", 10, 40, dec!(999));
        draft.status = TransactionStatus::Draft;
        let entries = vec![entry(1, "2026-10-01", 10, 40, dec!(500)), draft];
        let t = account_statement("A", &entries, 40, NormalBalance::Credit, Decimal::ZERO, None, None);
        assert_eq!(t.rows.last().unwrap()[5], "500.00");
    }

    fn invoice(number: &str, party: &str, total: &str, paid: &str, status: &str) -> Document {
        let mut s = Document::new(1, Kind::SaleInvoice);
        s.number = number.into();
        s.status = status.into();
        s.set("Customer", format!("1 · {party}"));
        s.set("Date", "2026-11-01");
        s.set("Total Amount", total);
        s.set("Amount Received", paid);
        s
    }

    #[test]
    fn a_customer_ledger_shows_invoices_receipts_and_the_balance_owed() {
        let mut receipt = Document::new(1, Kind::CashReceipt);
        receipt.number = "CR-1001".into();
        receipt.status = "Posted".into();
        receipt.set("Date", "2026-11-10");
        receipt.lines = vec![[("Customer".to_string(), "1 · Al-Noor".to_string()), ("Amount".to_string(), "300".to_string())].into_iter().collect()];
        let docs = vec![
            invoice("SI-1001", "Al-Noor", "1000", "200", "Posted"),
            invoice("SI-1002", "Comfort", "500", "0", "Posted"),
            invoice("SI-1003", "Al-Noor", "900", "0", "Draft"),
            receipt,
        ];
        let t = party_ledger(true, "Al-Noor", dec!(50), &docs);
        assert_eq!(t.columns, vec!["Date", "Document", "Debit", "Credit", "Balance"]);
        assert_eq!(t.rows.len(), 3, "opening, invoice, receipt: not the draft or another customer");
        assert_eq!(t.rows[0][1], "Opening balance");
        assert_eq!(t.rows[1][1], "Invoice SI-1001");
        assert_eq!((t.rows[1][2].as_str(), t.rows[1][3].as_str()), ("1000.00", "200.00"));
        assert_eq!(t.rows.last().unwrap()[4], "550.00");
        assert_eq!(t.totals.unwrap()[2], "1000.00");
    }

    #[test]
    fn a_vendor_ledger_balance_is_what_is_still_owed() {
        let mut bill = Document::new(1, Kind::PurchaseInvoice);
        bill.number = "PI-1001".into();
        bill.status = "Posted".into();
        bill.set("Vendor", "2 · Crescent");
        bill.set("Date", "2026-11-01");
        bill.set("Total Amount", "800");
        bill.set("Amount Paid", "300");
        let t = party_ledger(false, "Crescent", dec!(0), &[bill]);
        assert_eq!(t.rows.last().unwrap()[4], "500.00");
        assert_eq!(t.rows.last().unwrap()[1], "Bill PI-1001");
        assert_eq!(t.title, "Vendor Ledger");
    }

    #[test]
    fn cash_flow_classes_cash_movements_by_the_other_side() {
        let accounts = vec![
            FlowAccount { id: 10, name: "Cash in Hand".into(), kind: AccountType::Asset, is_cash: true, opening: dec!(1000) },
            FlowAccount { id: 40, name: "Sales Revenue".into(), kind: AccountType::Revenue, is_cash: false, opening: dec!(0) },
            FlowAccount { id: 50, name: "Rent Expense".into(), kind: AccountType::Expense, is_cash: false, opening: dec!(0) },
            FlowAccount { id: 15, name: "Fixed Assets".into(), kind: AccountType::Asset, is_cash: false, opening: dec!(0) },
            FlowAccount { id: 30, name: "Owner's Equity".into(), kind: AccountType::Equity, is_cash: false, opening: dec!(0) },
        ];
        let entries = vec![
            entry(1, "2026-11-01", 10, 40, dec!(900)),  // sale: cash in
            entry(2, "2026-11-02", 50, 10, dec!(200)),  // rent: cash out
            entry(3, "2026-11-03", 15, 10, dec!(300)),  // machine: investing out
            entry(4, "2026-11-04", 10, 30, dec!(500)),  // capital in: financing
            entry(5, "2026-11-05", 50, 40, dec!(99)),   // no cash: ignored
        ];
        let t = cash_flow(&entries, &accounts, None, None);
        let amount = |label: &str| t.rows.iter().find(|r| r[0].trim() == label).unwrap()[1].clone();
        assert_eq!(amount("Operating activities"), "700.00");
        assert_eq!(amount("Investing activities"), "-300.00");
        assert_eq!(amount("Financing activities"), "500.00");
        assert_eq!(amount("Net change in cash"), "900.00");
        assert_eq!(amount("Opening cash and bank"), "1000.00");
        assert_eq!(amount("Closing cash and bank"), "1900.00");
    }

    #[test]
    fn the_date_box_accepts_blank_and_rejects_nonsense() {
        assert_eq!(date_box(""), Ok(None));
        assert_eq!(date_box("2026-11-26"), Ok(Some(d("2026-11-26"))));
        assert!(date_box("soon").is_err());
    }
}
