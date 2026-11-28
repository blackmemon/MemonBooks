//! Advanced Search: find journal entries by combining conditions -- words
//! in the description, a date range, an amount range and chosen accounts.
//! A condition left empty does not filter; every condition that is set must
//! match (they are combined with AND).

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::transactions::transaction::Transaction;
use crate::backend::transactions::transaction_status::TransactionStatus;
use crate::backend::transactions::transaction_types::TransactionType;

/// The sources an entry is grouped under (artifact `SOURCES`).
pub const SOURCES: [&str; 5] = ["Sales", "Purchase", "Receipt", "Payment", "Manual"];

/// Where an entry comes from: sales and POS sales, purchases, receipts from
/// customers, payments to vendors and for expenses, and the rest as manual.
pub fn source_of(kind: TransactionType) -> &'static str {
    match kind {
        TransactionType::SalesInvoice | TransactionType::PosSale => "Sales",
        TransactionType::PurchaseBill => "Purchase",
        TransactionType::CustomerPayment => "Receipt",
        TransactionType::VendorPayment | TransactionType::Expense | TransactionType::Payroll => "Payment",
        _ => "Manual",
    }
}

/// `Posted` or `Draft`.
pub fn status_of(entry: &Transaction) -> &'static str {
    if entry.status == TransactionStatus::Draft { "Draft" } else { "Posted" }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SearchQuery {
    /// Every word must appear in the entry's description (case-insensitive).
    pub words: String,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub min_amount: Option<Decimal>,
    pub max_amount: Option<Decimal>,
    /// The entry must touch at least one of these accounts (none = any).
    pub account_ids: Vec<i64>,
    /// The entry's source must be one of these (none = any).
    pub sources: Vec<String>,
    /// The entry's status must be one of these (none = any).
    pub statuses: Vec<String>,
    /// Entries touching any of these accounts, or from these sources or with
    /// these statuses, are left out.
    pub exclude_account_ids: Vec<i64>,
    pub exclude_sources: Vec<String>,
    pub exclude_statuses: Vec<String>,
}

impl SearchQuery {
    pub fn is_empty(&self) -> bool {
        *self == SearchQuery::default()
    }

    pub fn matches(&self, entry: &Transaction) -> bool {
        self.matches_numbered(entry, "")
    }

    /// [`SearchQuery::matches`] where the words may also be found in the
    /// entry's number.
    pub fn matches_numbered(&self, entry: &Transaction, number: &str) -> bool {
        let description = format!("{} {}", number, entry.description.clone().unwrap_or_default()).to_lowercase();
        if !self
            .words
            .split_whitespace()
            .all(|word| description.contains(&word.to_lowercase()))
        {
            return false;
        }
        let source = source_of(entry.transaction_type);
        let status = status_of(entry);
        if (!self.sources.is_empty() && !self.sources.iter().any(|s| s == source))
            || (!self.statuses.is_empty() && !self.statuses.iter().any(|s| s == status))
            || self.exclude_sources.iter().any(|s| s == source)
            || self.exclude_statuses.iter().any(|s| s == status)
            || entry.lines.iter().any(|l| self.exclude_account_ids.contains(&l.account_id))
        {
            return false;
        }
        if self.from.is_some_and(|from| entry.transaction_date < from)
            || self.to.is_some_and(|to| entry.transaction_date > to)
        {
            return false;
        }
        let amount = entry.total_debits();
        if self.min_amount.is_some_and(|min| amount < min)
            || self.max_amount.is_some_and(|max| amount > max)
        {
            return false;
        }
        self.account_ids.is_empty()
            || entry
                .lines
                .iter()
                .any(|line| self.account_ids.contains(&line.account_id))
    }

    pub fn run<'a>(&self, entries: &'a [Transaction]) -> Vec<&'a Transaction> {
        self.run_numbered(entries, |_| String::new())
    }

    pub fn run_numbered<'a>(&self, entries: &'a [Transaction], number: impl Fn(&Transaction) -> String) -> Vec<&'a Transaction> {
        let mut found: Vec<&Transaction> = entries.iter().filter(|e| self.matches_numbered(e, &number(e))).collect();
        found.sort_by_key(|e| std::cmp::Reverse(e.transaction_date));
        found
    }
}

/// Parses the text of an amount or date box: blank is "no condition", text
/// that is not a valid value is an error the form can show.
pub fn parse_amount(text: &str) -> Result<Option<Decimal>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    text.parse::<Decimal>()
        .map(Some)
        .map_err(|_| format!("\"{text}\" is not a valid amount"))
}

pub fn parse_date_text(text: &str) -> Result<Option<NaiveDate>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    NaiveDate::parse_from_str(text, "%Y-%m-%d")
        .map(Some)
        .map_err(|_| format!("\"{text}\" is not a date (use YYYY-MM-DD)"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::transactions::transaction_lines::TransactionLine;
    use crate::backend::transactions::transaction_types::TransactionType;
    use rust_decimal_macros::dec;

    fn entry(date: &str, description: &str, amount: Decimal, debit: i64, credit: i64) -> Transaction {
        let mut t = Transaction::new(
            1,
            TransactionType::ManualJournal,
            NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap(),
        )
        .with_line(TransactionLine::debit(debit, amount))
        .with_line(TransactionLine::credit(credit, amount));
        t.description = Some(description.into());
        t
    }

    fn entries() -> Vec<Transaction> {
        vec![
            entry("2026-10-01", "SI-1001 Sale to Al-Noor", dec!(1000), 11, 40),
            entry("2026-10-15", "PI-1001 Purchase from Crescent", dec!(400), 12, 21),
            entry("2026-11-02", "CR-1001 Receipt Al-Noor", dec!(250), 10, 11),
        ]
    }

    #[test]
    fn sources_statuses_exclusions_and_entry_numbers_narrow_the_search() {
        let mut all = entries();
        all[1].transaction_type = TransactionType::PurchaseBill;
        all[2].status = TransactionStatus::Posted;
        let q = |f: &dyn Fn(&mut SearchQuery)| {
            let mut q = SearchQuery::default();
            f(&mut q);
            q.run(&all).len()
        };
        assert_eq!(q(&|q| q.sources = vec!["Purchase".into()]), 1);
        assert_eq!(q(&|q| q.sources = vec!["Purchase".into(), "Manual".into()]), 3);
        assert_eq!(q(&|q| q.statuses = vec!["Posted".into()]), 1, "only the entry marked posted");
        assert_eq!(q(&|q| q.exclude_sources = vec!["Manual".into()]), 1);
        assert_eq!(q(&|q| q.exclude_statuses = vec!["Draft".into()]), 1);
        assert_eq!(q(&|q| q.exclude_account_ids = vec![11]), 1, "two entries touch account 11");
        let numbered = SearchQuery { words: "je-77".into(), ..SearchQuery::default() };
        let found = numbered.run_numbered(&all, |e| if e.transaction_date.to_string() == "2026-11-02" { "JE-77".into() } else { String::new() });
        assert_eq!(found.len(), 1, "the words are also looked for in the entry number");
        assert_eq!(source_of(TransactionType::PosSale), "Sales");
    }

    #[test]
    fn an_empty_query_matches_everything_newest_first() {
        let all = entries();
        let found = SearchQuery::default().run(&all);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].description.as_deref(), Some("CR-1001 Receipt Al-Noor"));
        assert!(SearchQuery::default().is_empty());
    }

    #[test]
    fn words_must_all_appear_in_any_order_ignoring_case() {
        let all = entries();
        let query = SearchQuery { words: "al-noor SALE".into(), ..Default::default() };
        assert_eq!(query.run(&all).len(), 1);
        let none = SearchQuery { words: "al-noor purchase".into(), ..Default::default() };
        assert!(none.run(&all).is_empty());
    }

    #[test]
    fn date_and_amount_ranges_are_inclusive() {
        let all = entries();
        let q = SearchQuery {
            from: NaiveDate::from_ymd_opt(2026, 10, 15),
            to: NaiveDate::from_ymd_opt(2026, 11, 2),
            min_amount: Some(dec!(250)),
            max_amount: Some(dec!(400)),
            ..Default::default()
        };
        assert_eq!(q.run(&all).len(), 2);
        let q = SearchQuery { min_amount: Some(dec!(500)), ..Default::default() };
        assert_eq!(q.run(&all).len(), 1);
    }

    #[test]
    fn conditions_combine_with_and_including_accounts() {
        let all = entries();
        let q = SearchQuery {
            words: "al-noor".into(),
            account_ids: vec![11],
            ..Default::default()
        };
        assert_eq!(q.run(&all).len(), 2, "both Al-Noor entries touch account 11");
        let q = SearchQuery {
            words: "al-noor".into(),
            account_ids: vec![11],
            max_amount: Some(dec!(300)),
            ..Default::default()
        };
        assert_eq!(q.run(&all).len(), 1);
    }

    #[test]
    fn box_text_parses_or_reports_what_is_wrong() {
        assert_eq!(parse_amount(""), Ok(None));
        assert_eq!(parse_amount(" 12.5 "), Ok(Some(dec!(12.5))));
        assert!(parse_amount("abc").is_err());
        assert_eq!(parse_date_text(""), Ok(None));
        assert!(parse_date_text("2026-13-45").is_err());
        assert_eq!(
            parse_date_text("2026-11-26"),
            Ok(NaiveDate::from_ymd_opt(2026, 11, 26))
        );
    }
}
