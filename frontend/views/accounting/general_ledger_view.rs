//! General Ledger (artifact `ledgerPage`): an Account and period card, the
//! posted entries of the chosen account with a running balance, the account's
//! details and its recent entries. The balance brought forward holds the
//! opening balance and everything before the From date.

use chrono::NaiveDate;
use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::accounting_rules::AccountType;
use crate::backend::accounting::general_ledger::GeneralLedgerEntry;
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::repositories::document_repository::DocumentRepository;
use crate::database::exports::csv;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::card_blocks::{self, Cell, Col, Table};
use crate::frontend::components::{calendar, datepicker, dropdown, list_page, spacing};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, PartialEq)]
pub struct Account {
    pub id: i64,
    pub label: String,
    pub name: String,
    pub kind: AccountType,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    accounts: Vec<Account>,
    /// `(transaction id, document number)` of the entries documents made.
    documents: Vec<(i64, String)>,
    selected: Option<i64>,
    from: String,
    to: String,
    picker: datepicker::State,
    entries: Vec<GeneralLedgerEntry>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Account(String),
    From(String),
    To(String),
    /// Opens (or closes) the From (0) or To (1) calendar.
    Picker(usize),
    /// Moves the open calendar by months.
    PickerShift(i32),
    /// A day chosen (or cleared) in the calendar of field 0 or 1.
    Pick(usize, Option<NaiveDate>),
    ExportCsv,
}

pub fn load(ctx: &Ctx) -> State {
    let repo = AccountingRepository::new(ctx.db.clone());
    let mut state = State::default();
    match repo.list_accounts_for_company(ctx.company_id) {
        Ok(list) => {
            state.accounts = list
                .into_iter()
                .filter(|a| a.status == "Active")
                .filter_map(|a| a.id.map(|id| Account { id, label: format!("{} · {}", a.account_code, a.account_name), name: a.account_name.clone(), kind: a.account_type }))
                .collect();
        }
        Err(e) => state.error = Some(e.to_string()),
    }
    state.documents = DocumentRepository::new(ctx.db.clone())
        .posted_numbers(ctx.company_id)
        .unwrap_or_default()
        .into_iter()
        .map(|(t, _, n)| (t, n))
        .collect();
    state.selected = state.accounts.first().map(|a| a.id);
    reload(&mut state, ctx);
    state
}

fn day(text: &str) -> Option<NaiveDate> {
    text.trim().parse().ok()
}

fn reload(state: &mut State, ctx: &Ctx) {
    state.error = None;
    let Some(id) = state.selected else {
        state.entries.clear();
        return;
    };
    let to = if state.to.trim().is_empty() { chrono::Utc::now().date_naive() + chrono::Duration::days(3650) } else { day(&state.to).unwrap_or(chrono::Utc::now().date_naive()) };
    match AccountingRepository::new(ctx.db.clone()).general_ledger_for_account(id, Decimal::ZERO, to) {
        Ok(entries) => state.entries = entries,
        Err(e) => state.error = Some(e.to_string()),
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Account(label) => {
            state.selected = state.accounts.iter().find(|a| a.label == label).map(|a| a.id);
            reload(state, ctx);
        }
        Message::From(v) => state.from = v,
        Message::To(v) => {
            state.to = v;
            reload(state, ctx);
        }
        Message::Picker(which) => {
            let current = if which == 0 { state.from.clone() } else { state.to.clone() };
            state.picker.toggle(which, &current);
        }
        Message::PickerShift(delta) => state.picker.shift(delta),
        Message::Pick(which, date) => {
            let text = datepicker::text_of(date);
            state.picker.close();
            if which == 0 {
                state.from = text;
            } else {
                state.to = text;
                reload(state, ctx);
            }
        }
        Message::ExportCsv => export(state, ctx),
    }
}

/// The ledger as shown: the balance brought forward and the entries from the
/// From date on, each with its running balance.
struct Shown<'a> {
    brought_forward: Decimal,
    entries: Vec<&'a GeneralLedgerEntry>,
    debits: Decimal,
    credits: Decimal,
    closing: Decimal,
}

fn shown(state: &State) -> Shown<'_> {
    let from = day(&state.from);
    let opening_of = |e: &GeneralLedgerEntry| e.running_balance - sign(state) * (e.debit - e.credit);
    let first_in = state.entries.iter().position(|e| from.is_none_or(|f| e.transaction_date >= f));
    let brought_forward = match (first_in, state.entries.first()) {
        (Some(i), _) => opening_of(&state.entries[i]),
        (None, Some(_)) => state.entries.last().map(|e| e.running_balance).unwrap_or_default(),
        (None, None) => state.selected_account().map_or(Decimal::ZERO, |_| Decimal::ZERO),
    };
    let entries: Vec<&GeneralLedgerEntry> = first_in.map(|i| state.entries[i..].iter().collect()).unwrap_or_default();
    let debits = entries.iter().map(|e| e.debit).sum();
    let credits = entries.iter().map(|e| e.credit).sum();
    let closing = entries.last().map(|e| e.running_balance).unwrap_or(brought_forward);
    Shown { brought_forward, entries, debits, credits, closing }
}

/// `+1` when a debit raises the account's balance, `-1` when a credit does.
fn sign(state: &State) -> Decimal {
    match state.selected_account().map(|a| a.kind) {
        Some(AccountType::Liability | AccountType::Equity | AccountType::Revenue) => -Decimal::ONE,
        _ => Decimal::ONE,
    }
}

impl State {
    fn selected_account(&self) -> Option<&Account> {
        self.selected.and_then(|id| self.accounts.iter().find(|a| a.id == id))
    }

    fn entry_no(&self, e: &GeneralLedgerEntry) -> String {
        match self.documents.iter().find(|(t, _)| *t == e.transaction_id) {
            Some((_, n)) => format!("JE-{n}"),
            None => format!("JE-{}", e.transaction_id),
        }
    }
}

fn export(state: &mut State, ctx: &Ctx) {
    let s = shown(state);
    let mut rows = vec![vec![String::new(), String::new(), "Balance brought forward".to_string(), String::new(), String::new(), s.brought_forward.to_string()]];
    for e in &s.entries {
        rows.push(vec![e.transaction_date.to_string(), state.entry_no(e), e.description.clone().unwrap_or_default(), e.debit.to_string(), e.credit.to_string(), e.running_balance.to_string()]);
    }
    let path = ctx.export_path("general_ledger.csv");
    match std::fs::write(&path, csv::export_csv(&["Date", "Entry", "Narration", "Debit", "Credit", "Balance"], &rows)) {
        Ok(()) => state.message = Some(format!("Exported to {}", path.display())),
        Err(e) => state.error = Some(e.to_string()),
    }
}

/// A date field of the period card: the date input, with its calendar
/// panel below while it is the open one.
fn date_field<'a>(theme: Theme, state: &State, label: &'static str, which: usize, value: &str) -> Element<'a, Message> {
    let open = state.picker.open == Some(which);
    let mut body = column![datepicker::field(theme, value, open, Message::Picker(which))].spacing(spacing::SPACE_6);
    if open {
        body = body.push(datepicker::panel(theme, state.picker, calendar::parse(value), Message::PickerShift, move |d| Message::Pick(which, d)));
    }
    card_blocks::field(theme, label, body.into(), 1)
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

/// What the Recent entries card shows: the latest `RECENT` entries, newest
/// first, each with the amount signed by the account's normal side.
const RECENT: usize = 5;

fn recent_rows(state: &State, entries: &[&GeneralLedgerEntry]) -> Vec<(String, String, String)> {
    let sign = sign(state);
    entries
        .iter()
        .rev()
        .take(RECENT)
        .map(|e| {
            (
                state.entry_no(e),
                format!("{} · {}", e.transaction_date, e.description.clone().unwrap_or_default()),
                money(&(sign * (e.debit - e.credit)).to_string()),
            )
        })
        .collect()
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let labels_list: Vec<String> = state.accounts.iter().map(|a| a.label.clone()).collect();
    let picker = card_blocks::field(theme, "Account", dropdown::form_select(theme, labels_list, state.selected_account().map(|a| a.label.clone()), Message::Account).into(), 1);
    let period = card_blocks::card(
        theme,
        "Account and period",
        "Choose an account and a date range.",
        row![picker, date_field(theme, state, "From", 0, &state.from), date_field(theme, state, "To", 1, &state.to), Space::with_width(Length::FillPortion(1))].spacing(spacing::SPACE_16).align_y(Alignment::Start).into(),
    );
    let mut body = column![period].spacing(spacing::SPACE_16);
    if let Some(a) = state.selected_account() {
        let s = shown(state);
        let mut rows = vec![vec![
            Cell::Text("—".into()),
            Cell::Text(String::new()),
            Cell::Text("Balance brought forward".into()),
            Cell::Text(String::new()),
            Cell::Text(String::new()),
            Cell::Text(plain(s.brought_forward)),
        ]];
        for e in &s.entries {
            rows.push(vec![
                Cell::Text(e.transaction_date.to_string()),
                Cell::Mono(state.entry_no(e)),
                Cell::Text(e.description.clone().unwrap_or_default()),
                Cell::Text(if e.debit.is_zero() { String::new() } else { plain(e.debit) }),
                Cell::Text(if e.credit.is_zero() { String::new() } else { plain(e.credit) }),
                Cell::Text(plain(e.running_balance)),
            ]);
        }
        let ledger = card_blocks::table(
            theme,
            Table {
                title: a.label.clone(),
                sub: format!("{} posted lines", s.entries.len()),
                buttons: vec![("Export CSV".into(), Message::ExportCsv)],
                cols: vec![Col::new("Date", 2, false), Col::new("Entry", 2, false), Col::new("Narration", 5, false), Col::new("Debit", 2, true), Col::new("Credit", 2, true), Col::new("Balance", 2, true)],
                rows,
                foot: vec![vec![String::new(), String::new(), "Totals / closing balance".into(), plain(s.debits), plain(s.credits), plain(s.closing)]],
                empty: String::new(),
            },
        );
        let current = state.entries.last().map_or(s.closing, |e| e.running_balance);
        let kind = format!("{}{}", a.kind.as_str()[..1].to_uppercase(), &a.kind.as_str()[1..]);
        let details = card_blocks::kv_card(
            theme,
            "Account details",
            vec![
                ("Current balance", money(&current.to_string())),
                ("Debits in period", money(&s.debits.to_string())),
                ("Credits in period", money(&s.credits.to_string())),
                ("Normal balance", if sign(state) > Decimal::ZERO { "Debit" } else { "Credit" }.to_string()),
                ("Type", kind),
            ],
        );
        body = body.push(row![container(ledger).width(Length::FillPortion(2)), container(details).width(Length::FillPortion(1))].spacing(spacing::SPACE_16).align_y(Alignment::Start));
        let recent = card_blocks::items_card(theme, "Recent entries", recent_rows(state, &s.entries), "No posted entries in this period.");
        body = body.push(row![container(recent).width(Length::FillPortion(1)), Space::with_width(Length::FillPortion(2))].spacing(spacing::SPACE_16));
    }
    if let Some(m) = &state.message {
        body = body.push(text(m.clone()).color(theme.positive_front()));
    }
    if let Some(e) = &state.error {
        body = body.push(text(e.clone()).color(theme.negative_front()));
    }
    scrollable(
        container(column![list_page::title_block(theme, "General Ledger", "Posted entries for any account, with a running balance."), body].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// `1,234.5` without the currency (whole amounts have no decimals).
fn plain(amount: Decimal) -> String {
    card_blocks::amount(&amount.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::accounting::chart_of_accounts::Account as Ledger;
    use crate::backend::accounting::fiscal_periods::FiscalPeriod;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::backend::transactions::transaction::Transaction;
    use crate::backend::transactions::transaction_lines::TransactionLine;
    use crate::backend::transactions::transaction_types::TransactionType;
    use crate::database::database::Database;
    use rust_decimal_macros::dec;
    use std::path::PathBuf;

    fn ctx() -> (Ctx, i64, i64) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone()).create_company(&Company::new("Acme", "PKR")).unwrap().id.unwrap();
        let repo = AccountingRepository::new(db.clone());
        let today = chrono::Utc::now().date_naive();
        repo.create_fiscal_period(&FiscalPeriod::new(company_id, "Open", today - chrono::Duration::days(60), today + chrono::Duration::days(60))).unwrap();
        let mut cash = Ledger::new(company_id, "1010", "Cash in Hand", AccountType::Asset);
        cash.opening_balance = dec!(150);
        let cash = repo.create_account(&cash).unwrap().id.unwrap();
        let sales = repo.create_account(&Ledger::new(company_id, "4000", "Sales", AccountType::Revenue)).unwrap().id.unwrap();
        for (days, amount) in [(30, dec!(100)), (5, dec!(40))] {
            let t = Transaction::new(company_id, TransactionType::ManualJournal, today - chrono::Duration::days(days))
                .with_line(TransactionLine::debit(cash, amount))
                .with_line(TransactionLine::credit(sales, amount));
            repo.post_transaction(&t).unwrap();
        }
        (Ctx { db, company_id, current_user_id: None, export_dir: std::env::temp_dir().join("memonbooks_gl_test"), uploads_dir: PathBuf::from(".") }, cash, sales)
    }

    #[test]
    fn the_ledger_starts_from_the_opening_balance_and_runs() {
        let (ctx, _, _) = ctx();
        let state = load(&ctx);
        let s = shown(&state);
        assert_eq!(s.brought_forward, dec!(150), "the opening balance is brought forward");
        assert_eq!(s.entries.len(), 2);
        assert_eq!((s.debits, s.credits, s.closing), (dec!(140), dec!(0), dec!(290)));
    }

    #[test]
    fn an_entry_without_line_notes_shows_the_entrys_own_narration() {
        let (ctx, cash, sales) = ctx();
        let repo = AccountingRepository::new(ctx.db.clone());
        let mut t = Transaction::new(ctx.company_id, TransactionType::ManualJournal, chrono::Utc::now().date_naive())
            .with_line(TransactionLine::debit(cash, dec!(5)))
            .with_line(TransactionLine::credit(sales, dec!(5)));
        t.description = Some("Float top-up".into());
        repo.post_transaction(&t).unwrap();
        let state = load(&ctx);
        assert_eq!(state.entries.last().unwrap().description.as_deref(), Some("Float top-up"));
        let rows = recent_rows(&state, &shown(&state).entries);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].1.ends_with("Float top-up"));
        assert_eq!(plain(dec!(50000.00)), "50,000");
    }

    #[test]
    fn the_from_date_folds_earlier_entries_into_the_brought_forward_balance() {
        let (ctx, _, _) = ctx();
        let mut state = load(&ctx);
        let from = (chrono::Utc::now().date_naive() - chrono::Duration::days(10)).to_string();
        update(&mut state, Message::From(from), &ctx);
        let s = shown(&state);
        assert_eq!(s.brought_forward, dec!(250), "150 opening + the 100 posted before the range");
        assert_eq!(s.entries.len(), 1);
        assert_eq!(s.closing, dec!(290));
    }

    #[test]
    fn a_credit_account_runs_on_its_credit_side_and_every_state_builds() {
        let (ctx, _, _) = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Account("4000 · Sales".into()), &ctx);
        let s = shown(&state);
        assert_eq!((s.debits, s.credits, s.closing), (dec!(0), dec!(140), dec!(140)));
        update(&mut state, Message::ExportCsv, &ctx);
        assert!(state.message.is_some());
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&State::default(), theme);
            let _: Element<'_, Message> = view(&state, theme);
        }
    }
}
