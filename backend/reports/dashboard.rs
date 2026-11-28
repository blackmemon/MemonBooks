//! Dashboard figures from the ledger: cash and bank, receivables, payables,
//! net profit for a date range, and revenue against expenses by month for
//! the chart. Only posted entries count.

use chrono::{Datelike, Duration, NaiveDate};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

use crate::backend::accounting::accounting_rules::AccountType;
use crate::backend::transactions::transaction::Transaction;
use crate::backend::transactions::transaction_status::TransactionStatus;

/// The date ranges of the dashboard's filter (`range` in the artifact).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Range {
    Days7,
    #[default]
    Days30,
    Days90,
    Year,
    All,
}

pub const RANGES: [Range; 5] = [Range::Days7, Range::Days30, Range::Days90, Range::Year, Range::All];

impl Range {
    pub fn label(self) -> &'static str {
        match self {
            Range::Days7 => "7D",
            Range::Days30 => "30D",
            Range::Days90 => "90D",
            Range::Year => "1Y",
            Range::All => "All",
        }
    }

    /// First day of the range ending `today`; `None` means from the beginning.
    pub fn from(self, today: NaiveDate) -> Option<NaiveDate> {
        match self {
            Range::Days7 => Some(today - Duration::days(6)),
            Range::Days30 => Some(today - Duration::days(29)),
            Range::Days90 => Some(today - Duration::days(89)),
            Range::Year => Some(today - Duration::days(364)),
            Range::All => None,
        }
    }
}

/// An account as the dashboard needs it.
#[derive(Debug, Clone)]
pub struct Acct {
    pub id: i64,
    pub name: String,
    pub kind: AccountType,
    /// The opening balance, on the account's normal side.
    pub opening: Decimal,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Summary {
    pub cash_and_bank: Decimal,
    pub receivables: Decimal,
    pub payables: Decimal,
    pub revenue: Decimal,
    pub expenses: Decimal,
}

impl Summary {
    pub fn net_profit(&self) -> Decimal {
        self.revenue - self.expenses
    }
}

fn posted(entries: &[Transaction]) -> impl Iterator<Item = &Transaction> {
    entries.iter().filter(|e| e.status != TransactionStatus::Draft)
}

fn is_cash(a: &Acct) -> bool {
    let n = a.name.to_lowercase();
    a.kind == AccountType::Asset && (n.contains("cash") || n.contains("bank"))
}

/// Balances as of `to` (cash, receivables, payables) and profit within the range.
pub fn summary(entries: &[Transaction], accounts: &[Acct], from: Option<NaiveDate>, to: NaiveDate) -> Summary {
    let by_id = |id: i64| accounts.iter().find(|a| a.id == id);
    let mut s = Summary::default();
    // Opening balances: what the books started with counts in the balances,
    // and in revenue and expenses only when no range narrows them.
    for a in accounts {
        let name = a.name.to_lowercase();
        if is_cash(a) {
            s.cash_and_bank += a.opening;
        } else if a.kind == AccountType::Asset && name.contains("receivable") {
            s.receivables += a.opening;
        } else if a.kind == AccountType::Liability && name.contains("payable") && !name.contains("tax") && !name.contains("salar") && !name.contains("deduction") {
            s.payables += a.opening;
        }
        if from.is_none() {
            match a.kind {
                AccountType::Revenue => s.revenue += a.opening,
                AccountType::Expense => s.expenses += a.opening,
                _ => {}
            }
        }
    }
    for e in posted(entries) {
        for l in &e.lines {
            let Some(a) = by_id(l.account_id) else { continue };
            let name = a.name.to_lowercase();
            if e.transaction_date <= to {
                if is_cash(a) {
                    s.cash_and_bank += l.debit - l.credit;
                } else if a.kind == AccountType::Asset && name.contains("receivable") {
                    s.receivables += l.debit - l.credit;
                } else if a.kind == AccountType::Liability && name.contains("payable") && !name.contains("tax") && !name.contains("salar") && !name.contains("deduction") {
                    s.payables += l.credit - l.debit;
                }
            }
            if e.transaction_date <= to && from.is_none_or(|f| e.transaction_date >= f) {
                match a.kind {
                    AccountType::Revenue => s.revenue += l.credit - l.debit,
                    AccountType::Expense => s.expenses += l.debit - l.credit,
                    _ => {}
                }
            }
        }
    }
    s
}

/// One month of the chart.
#[derive(Debug, Clone, PartialEq)]
pub struct MonthPoint {
    pub label: String,
    pub revenue: Decimal,
    pub expenses: Decimal,
}

/// Revenue and expenses per month inside the range, oldest first. Months
/// with no entries inside the range are still listed so the chart has no gaps.
pub fn monthly(entries: &[Transaction], accounts: &[Acct], from: Option<NaiveDate>, to: NaiveDate) -> Vec<MonthPoint> {
    let mut months: BTreeMap<(i32, u32), (Decimal, Decimal)> = BTreeMap::new();
    let first = from.or_else(|| posted(entries).map(|e| e.transaction_date).min()).unwrap_or(to);
    let (mut y, mut m) = (first.year(), first.month());
    while (y, m) <= (to.year(), to.month()) {
        months.insert((y, m), (Decimal::ZERO, Decimal::ZERO));
        if m == 12 {
            y += 1;
            m = 1;
        } else {
            m += 1;
        }
    }
    for e in posted(entries) {
        if e.transaction_date > to || from.is_some_and(|f| e.transaction_date < f) {
            continue;
        }
        let key = (e.transaction_date.year(), e.transaction_date.month());
        let Some(slot) = months.get_mut(&key) else { continue };
        for l in &e.lines {
            match accounts.iter().find(|a| a.id == l.account_id).map(|a| a.kind) {
                Some(AccountType::Revenue) => slot.0 += l.credit - l.debit,
                Some(AccountType::Expense) => slot.1 += l.debit - l.credit,
                _ => {}
            }
        }
    }
    months
        .into_iter()
        .map(|((y, m), (revenue, expenses))| MonthPoint {
            label: format!("{y}-{m:02}"),
            revenue,
            expenses,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::transactions::transaction_lines::TransactionLine;
    use crate::backend::transactions::transaction_types::TransactionType;
    use rust_decimal_macros::dec;

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn accounts() -> Vec<Acct> {
        vec![
            Acct { id: 1, name: "Cash in Hand".into(), kind: AccountType::Asset, opening: Decimal::ZERO },
            Acct { id: 2, name: "Accounts Receivable".into(), kind: AccountType::Asset, opening: Decimal::ZERO },
            Acct { id: 3, name: "Accounts Payable".into(), kind: AccountType::Liability, opening: Decimal::ZERO },
            Acct { id: 4, name: "Sales Revenue".into(), kind: AccountType::Revenue, opening: Decimal::ZERO },
            Acct { id: 5, name: "Rent Expense".into(), kind: AccountType::Expense, opening: Decimal::ZERO },
            Acct { id: 6, name: "Output Tax".into(), kind: AccountType::Liability, opening: Decimal::ZERO },
        ]
    }

    fn entry(date: &str, debit: i64, credit: i64, amount: Decimal) -> Transaction {
        let mut t = Transaction::new(1, TransactionType::ManualJournal, d(date))
            .with_line(TransactionLine::debit(debit, amount))
            .with_line(TransactionLine::credit(credit, amount));
        t.status = TransactionStatus::Posted;
        t
    }

    fn entries() -> Vec<Transaction> {
        vec![
            entry("2026-10-05", 2, 4, dec!(1000)), // sale on credit
            entry("2026-11-10", 1, 2, dec!(400)),  // receipt
            entry("2026-11-12", 5, 1, dec!(150)),  // rent paid
            entry("2026-11-20", 5, 3, dec!(100)),  // rent on account
            entry("2026-11-22", 1, 6, dec!(50)),   // tax: not payables
        ]
    }

    #[test]
    fn opening_balances_count_in_the_figures_and_in_profit_only_for_all_time() {
        let accts = vec![
            Acct { id: 1, name: "Cash in Hand".into(), kind: AccountType::Asset, opening: Decimal::from(100) },
            Acct { id: 2, name: "Accounts Receivable".into(), kind: AccountType::Asset, opening: Decimal::from(40) },
            Acct { id: 3, name: "Accounts Payable".into(), kind: AccountType::Liability, opening: Decimal::from(30) },
            Acct { id: 4, name: "Sales Revenue".into(), kind: AccountType::Revenue, opening: Decimal::from(500) },
            Acct { id: 5, name: "Rent Expense".into(), kind: AccountType::Expense, opening: Decimal::from(200) },
        ];
        let today = chrono::NaiveDate::from_ymd_opt(2026, 6, 1).unwrap();
        let all = summary(&[], &accts, None, today);
        assert_eq!((all.cash_and_bank, all.receivables, all.payables), (Decimal::from(100), Decimal::from(40), Decimal::from(30)));
        assert_eq!(all.net_profit(), Decimal::from(300));
        let month = summary(&[], &accts, Some(today - chrono::Duration::days(30)), today);
        assert_eq!(month.net_profit(), Decimal::ZERO, "a range leaves out what was there before it");
        assert_eq!(month.cash_and_bank, Decimal::from(100));
    }

    #[test]
    fn balances_are_as_of_the_end_date_and_profit_is_for_the_range() {
        let s = summary(&entries(), &accounts(), Some(d("2026-11-01")), d("2026-11-26"));
        assert_eq!(s.cash_and_bank, dec!(300), "400 + 50 - 150 whatever the range");
        assert_eq!(s.receivables, dec!(600));
        assert_eq!(s.payables, dec!(100), "output tax is not payables");
        assert_eq!(s.revenue, dec!(0), "the sale was in October");
        assert_eq!(s.expenses, dec!(250));
        assert_eq!(s.net_profit(), dec!(-250));
        let all = summary(&entries(), &accounts(), None, d("2026-11-26"));
        assert_eq!(all.net_profit(), dec!(750));
    }

    #[test]
    fn drafts_and_future_entries_do_not_count() {
        let mut draft = entry("2026-11-11", 1, 4, dec!(999));
        draft.status = TransactionStatus::Draft;
        let mut all = entries();
        all.push(draft);
        all.push(entry("2026-12-30", 1, 4, dec!(777)));
        let s = summary(&all, &accounts(), None, d("2026-11-26"));
        assert_eq!(s.revenue, dec!(1000));
        assert_eq!(s.cash_and_bank, dec!(300));
    }

    #[test]
    fn the_chart_has_a_point_for_every_month_with_no_gaps() {
        let points = monthly(&entries(), &accounts(), None, d("2026-12-15"));
        let labels: Vec<&str> = points.iter().map(|p| p.label.as_str()).collect();
        assert_eq!(labels, vec!["2026-10", "2026-11", "2026-12"]);
        assert_eq!(points[0].revenue, dec!(1000));
        assert_eq!(points[1].expenses, dec!(250));
        assert_eq!(points[2].revenue, dec!(0), "an empty month is a zero point");
    }

    #[test]
    fn each_range_starts_the_right_number_of_days_back() {
        let today = d("2026-11-26");
        assert_eq!(Range::Days7.from(today), Some(d("2026-11-20")));
        assert_eq!(Range::Days30.from(today), Some(d("2026-10-28")));
        assert_eq!(Range::Year.from(today), Some(d("2025-11-27")));
        assert_eq!(Range::All.from(today), None);
        assert_eq!(RANGES.map(Range::label), ["7D", "30D", "90D", "1Y", "All"]);
        assert_eq!(Range::default(), Range::Days30);
    }
}
