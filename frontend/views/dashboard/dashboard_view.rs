//! The dashboard (artifact `dashPage`): four figures with a line of
//! explanation, then the journal entries -- status-less tabs by source, a
//! toolbar and a paged table card -- beside the balances of the active
//! accounts.

use chrono::Utc;
use iced::widget::{button, column, container, row, scrollable, text};
use iced::{Alignment, Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::accounting_rules::AccountType;
use crate::backend::reports::dashboard::{self, Acct, Range, Summary};
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::services::document_service::DocumentService;
use crate::backend::transactions::transaction::Transaction;
use crate::backend::transactions::transaction_status::TransactionStatus;
use crate::backend::transactions::transaction_types::TransactionType;
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::{
    fonts, labels, list_page, panels, spacing, states, typography,
};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

/// Height of the four figure cards (the artifact's grid stretches them to the
/// tallest, which holds a two-line note).
const STAT_HEIGHT: f32 = 141.0;
/// Entries per page (the artifact's `per:5`).
const PER_PAGE: usize = 5;
/// The tabs, in order: All and the four sources.
const TABS: [&str; 5] = ["All entries", "Sales", "Purchases", "Receipts", "Payments"];
const COLUMN_LABELS: [&str; 6] = ["Entry", "Date", "Description", "Source", "Amount", "Status"];

#[derive(Debug, Clone, Default)]
pub struct State {
    pub entries: Vec<Transaction>,
    pub accounts: Vec<(i64, String, AccountType)>,
    /// Each account's opening balance, on its normal side.
    pub openings: std::collections::HashMap<i64, Decimal>,
    /// `(transaction id, document id, document number)` of posted documents.
    pub documents: Vec<(i64, i64, String)>,
    /// Entries the dialog's Reverse button is offered on.
    pub reversible: Vec<i64>,
    /// The entry whose dialog is open.
    pub open: Option<i64>,
    pub summary: Summary,
    /// Index into [`TABS`].
    pub tab: usize,
    pub search: String,
    pub page: usize,
    pub selected: Vec<i64>,
    pub column_visible: Vec<bool>,
    pub columns_open: bool,
    pub message: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Tab(usize),
    Search(String),
    Reset,
    Previous,
    Next,
    RowSelected(i64, bool),
    SelectAll(Vec<i64>, bool),
    ToggleColumns,
    ColumnToggled(usize),
    SelectAllColumns,
    DeselectAllColumns,
    ResetColumns,
    ExportCsv,
    NewJournalEntry,
    OpenLedger,
    /// The row of this entry was clicked: open its dialog.
    OpenEntry(i64),
    CloseEntry,
    /// "Open document" in the entry dialog: the document id.
    OpenDocument(i64),
    /// "Reverse" in the entry dialog: the entry id (asked first by the shell).
    Reverse(i64),
}

/// The tab an entry falls under: sales and POS sales, purchases, receipts
/// from customers, payments to vendors and for expenses, and the rest as
/// manual journals.
pub fn source_of(kind: TransactionType) -> &'static str {
    match kind {
        TransactionType::SalesInvoice | TransactionType::PosSale => "Sales",
        TransactionType::PurchaseBill => "Purchase",
        TransactionType::CustomerPayment => "Receipt",
        TransactionType::VendorPayment | TransactionType::Expense | TransactionType::Payroll => {
            "Payment"
        }
        _ => "Manual",
    }
}

/// The source each tab filters on (`None` for All).
fn tab_source(tab: usize) -> Option<&'static str> {
    match tab {
        1 => Some("Sales"),
        2 => Some("Purchase"),
        3 => Some("Receipt"),
        4 => Some("Payment"),
        _ => None,
    }
}

/// `JE-` and the number of the document that made the entry (`JE-SI-0001`),
/// or its id for an entry no document made.
fn entry_number(e: &Transaction, documents: &[(i64, i64, String)]) -> String {
    let Some(id) = e.id else { return String::new() };
    match documents.iter().find(|(t, _, _)| *t == id) {
        Some((_, _, number)) => format!("JE-{number}"),
        None => format!("JE-{id}"),
    }
}

fn acct(accounts: &[(i64, String, AccountType)], openings: &std::collections::HashMap<i64, Decimal>) -> Vec<Acct> {
    accounts
        .iter()
        .map(|(id, name, kind)| Acct {
            id: *id,
            name: name.split_once(' ').map_or(name.clone(), |(_, n)| n.to_string()),
            kind: *kind,
            opening: openings.get(id).copied().unwrap_or_default(),
        })
        .collect()
}

fn recompute(state: &mut State) {
    let today = Utc::now().date_naive();
    state.summary = dashboard::summary(&state.entries, &acct(&state.accounts, &state.openings), Range::All.from(today), today);
}

pub fn load(ctx: &Ctx) -> State {
    let repo = AccountingRepository::new(ctx.db.clone());
    let mut state = State {
        column_visible: vec![true; COLUMN_LABELS.len()],
        ..State::default()
    };
    match repo.list_transactions_for_company(ctx.company_id) {
        Ok(entries) => state.entries = entries,
        Err(err) => state.error = Some(err.to_string()),
    }
    state.documents = crate::backend::repositories::document_repository::DocumentRepository::new(ctx.db.clone())
        .posted_numbers(ctx.company_id)
        .unwrap_or_default();
    state.reversible = DocumentService::new(ctx.db.clone()).reversible_entries(ctx.company_id).unwrap_or_default();
    let accounts = repo.list_accounts_for_company(ctx.company_id).unwrap_or_default();
    state.openings = accounts.iter().filter_map(|a| a.id.map(|id| (id, a.opening_balance))).collect();
    state.accounts = accounts
        .into_iter()
        .filter_map(|a| a.id.map(|id| (id, format!("{} {}", a.account_code, a.account_name), a.account_type)))
        .collect();
    recompute(&mut state);
    state
}

impl State {
    /// Entries on the selected tab matching the search, newest first.
    pub fn filtered(&self) -> Vec<&Transaction> {
        let query = self.search.trim().to_lowercase();
        let source = tab_source(self.tab);
        let mut rows: Vec<&Transaction> = self
            .entries
            .iter()
            .filter(|e| source.is_none_or(|s| source_of(e.transaction_type) == s))
            .filter(|e| {
                query.is_empty()
                    || format!("{} {}", entry_number(e, &self.documents), e.description.clone().unwrap_or_default())
                        .to_lowercase()
                        .contains(&query)
            })
            .collect();
        rows.sort_by_key(|e| std::cmp::Reverse((e.transaction_date, e.id)));
        rows
    }

    /// The document that made this entry, if one did.
    pub fn document_of(&self, entry: i64) -> Option<i64> {
        self.documents.iter().find(|(t, _, _)| *t == entry).map(|(_, d, _)| *d)
    }

    /// How many entries each tab would list (ignoring the search).
    pub fn tab_count(&self, tab: usize) -> usize {
        match tab_source(tab) {
            None => self.entries.len(),
            Some(s) => self.entries.iter().filter(|e| source_of(e.transaction_type) == s).count(),
        }
    }

    fn pages(&self) -> usize {
        self.filtered().len().div_ceil(PER_PAGE).max(1)
    }

    /// The balance of each account with activity, in chart order.
    pub fn balances(&self) -> Vec<(String, String, Decimal)> {
        let mut balances: Vec<(String, String, Decimal)> = self
            .accounts
            .iter()
            .filter_map(|(id, name, kind)| {
                let (dr, cr) = self
                    .entries
                    .iter()
                    .filter(|e| e.status != TransactionStatus::Draft)
                    .flat_map(|e| e.lines.iter())
                    .filter(|l| l.account_id == *id)
                    .fold((Decimal::ZERO, Decimal::ZERO), |a, l| (a.0 + l.debit, a.1 + l.credit));
                let opening = self.openings.get(id).copied().unwrap_or_default();
                let balance = opening
                    + match kind {
                        AccountType::Asset | AccountType::Expense => dr - cr,
                        _ => cr - dr,
                    };
                let (code, title) = name.split_once(' ').unwrap_or(("", name));
                let kind = kind.as_str();
                let kind = format!("{}{}", kind[..1].to_uppercase(), &kind[1..]);
                (balance != Decimal::ZERO).then(|| (title.to_string(), format!("{code} · {kind}"), balance))
            })
            .collect();
        balances.sort_by(|a, b| a.1.cmp(&b.1));
        balances
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Refresh => {
            let (tab, search, visible) = (state.tab, state.search.clone(), state.column_visible.clone());
            *state = load(ctx);
            state.tab = tab;
            state.search = search;
            state.column_visible = visible;
        }
        Message::Tab(tab) => {
            state.tab = tab.min(TABS.len() - 1);
            state.page = 0;
        }
        Message::Search(value) => {
            state.search = value;
            state.page = 0;
        }
        Message::Reset => {
            state.tab = 0;
            state.search.clear();
            state.page = 0;
            state.selected.clear();
        }
        Message::Previous => state.page = state.page.saturating_sub(1),
        Message::Next => state.page = (state.page + 1).min(state.pages() - 1),
        Message::RowSelected(id, on) => {
            state.selected.retain(|x| *x != id);
            if on {
                state.selected.push(id);
            }
        }
        Message::SelectAll(ids, on) => state.selected = if on { ids } else { Vec::new() },
        Message::ToggleColumns => state.columns_open = !state.columns_open,
        Message::ColumnToggled(i) => {
            if i < state.column_visible.len() {
                state.column_visible[i] = !state.column_visible[i];
            }
        }
        Message::SelectAllColumns => state.column_visible = vec![true; COLUMN_LABELS.len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; COLUMN_LABELS.len()],
        Message::ResetColumns => state.column_visible = vec![true; COLUMN_LABELS.len()],
        Message::ExportCsv => {
            let chosen: Vec<&Transaction> = state
                .filtered()
                .into_iter()
                .filter(|e| state.selected.is_empty() || e.id.is_some_and(|id| state.selected.contains(&id)))
                .collect();
            let rows: Vec<Vec<String>> = chosen
                .iter()
                .map(|e| {
                    vec![
                        entry_number(e, &state.documents),
                        e.transaction_date.to_string(),
                        e.description.clone().unwrap_or_default(),
                        source_of(e.transaction_type).to_string(),
                        e.total_debits().to_string(),
                        status_label(e).to_string(),
                    ]
                })
                .collect();
            let path = ctx.export_path("journal_entries.csv");
            match std::fs::write(&path, csv::export_csv(&COLUMN_LABELS, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} entries to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Reverse(id) => {
            match DocumentService::new(ctx.db.clone()).reverse_entry(ctx.company_id, id, Utc::now().date_naive()) {
                Ok(reversal) => {
                    let number = state.entries.iter().find(|e| e.id == Some(id)).map(|e| entry_number(e, &state.documents)).unwrap_or_default();
                    let (tab, search, visible) = (state.tab, state.search.clone(), state.column_visible.clone());
                    *state = load(ctx);
                    state.tab = tab;
                    state.search = search;
                    state.column_visible = visible;
                    state.message = Some(format!("Reversed {number} (entry {}).", reversal.id.unwrap_or_default()));
                }
                Err(err) => {
                    state.open = None;
                    state.error = Some(err.to_string());
                }
            }
        }
        Message::OpenEntry(id) => state.open = Some(id),
        Message::CloseEntry => state.open = None,
        Message::NewJournalEntry | Message::OpenLedger | Message::OpenDocument(_) => {}
    }
}

fn status_label(e: &Transaction) -> &'static str {
    match e.status {
        TransactionStatus::Draft => "Draft",
        TransactionStatus::Reversed => "Reversed",
        _ => "Posted",
    }
}

fn status_tone(e: &Transaction) -> BadgeTone {
    match e.status {
        TransactionStatus::Draft => BadgeTone::Neutral,
        TransactionStatus::Reversed => BadgeTone::Negative,
        _ => BadgeTone::Positive,
    }
}

/// `.bkc`/`.card` stat: a muted label, a 24 px bold figure and a muted line.
fn stat<'a>(theme: Theme, label: &'static str, value: Decimal, note: &'static str) -> Element<'a, Message> {
    container(
        column![
            labels::muted(theme, label, typography::caption()),
            text(money(&value.to_string()))
                .size(typography::stat_value())
                .font(fonts::BOLD)
                .color(theme.text_primary()),
            labels::muted(theme, note, typography::caption()),
        ]
        .spacing(spacing::SPACE_8),
    )
    .padding(spacing::card_pad())
    .width(Length::FillPortion(1))
    .height(Length::Fixed(spacing::grown(STAT_HEIGHT)))
    .style(panels::card(theme, states::RADIUS_LG))
    .into()
}

/// The `Accounts` card: balances of the accounts that have any.
fn accounts_card(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut list = column![
        button(
            text("OPEN FULL LEDGER")
                .size(typography::caption())
                .font(fonts::MEDIUM)
                .color(theme.primary_ink())
        )
        .padding([spacing::SPACE_2, 0.0])
        .style(crate::frontend::components::button::bare(theme))
        .on_press(Message::OpenLedger),
    ]
    .spacing(spacing::SPACE_4)
    .align_x(Alignment::Center)
    .width(Length::Fill);
    let rows = state.balances();
    if rows.is_empty() {
        list = list.push(labels::muted(theme, "No postings yet.", typography::label()));
    }
    for (title, sub, balance) in rows {
        list = list.push(
            container(
                row![
                    column![
                        text(title).size(typography::label()).font(fonts::MEDIUM),
                        labels::muted(theme, sub, typography::caption()),
                    ]
                    .width(Length::Fill),
                    text(money(&balance.to_string())).size(typography::label()).font(fonts::SEMIBOLD),
                ]
                .align_y(Alignment::Center),
            )
            .padding([spacing::SPACE_10, 0.0])
            .width(Length::Fill),
        );
    }
    panels::section_card(theme, "Accounts", "Current balances", list.into())
}

/// The entry dialog (artifact `entryDlg`), when a row has been opened.
pub fn entry_dialog(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    use crate::frontend::components::dialogs::{self, Action, TableRow};
    let id = state.open?;
    let e = state.entries.iter().find(|e| e.id == Some(id))?;
    let name = |account: i64| {
        state
            .accounts
            .iter()
            .find(|(a, _, _)| *a == account)
            .map(|(_, n, _)| n.split_once(' ').map_or(n.clone(), |(_, t)| t.to_string()))
            .unwrap_or_default()
    };
    let amount = |v: Decimal| if v.is_zero() { String::new() } else { money(&v.to_string()) };
    let mut rows: Vec<TableRow> = e
        .lines
        .iter()
        .map(|l| TableRow { cells: [name(l.account_id), amount(l.debit), amount(l.credit)], bold: false })
        .collect();
    rows.push(TableRow {
        cells: ["Total".into(), money(&e.total_debits().to_string()), money(&e.total_credits().to_string())],
        bold: true,
    });
    let number = entry_number(e, &state.documents);
    let status = status_label(e);
    let mut actions = Vec::new();
    if let Some((_, doc, _)) = state.documents.iter().find(|(t, _, _)| *t == id) {
        actions.push(Action { label: "Open document", on_press: Message::OpenDocument(*doc), primary: false });
    }
    if state.reversible.contains(&id) {
        actions.push(Action { label: "Reverse", on_press: Message::Reverse(id), primary: false });
    }
    actions.push(Action { label: "Close", on_press: Message::CloseEntry, primary: true });
    Some(dialogs::info(dialogs::Info {
        theme,
        title: format!("Journal entry {number}"),
        subtitle: format!(
            "{} · {} · {}{}",
            e.transaction_date,
            source_of(e.transaction_type),
            status,
            if status == "Draft" { " (not counted in the books)" } else { "" }
        ),
        text: e.description.clone().unwrap_or_default(),
        headers: ["Account", "Debit", "Credit"],
        rows,
        actions,
        on_close: Message::CloseEntry,
    }))
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(error) = &state.error {
        return container(text(format!("Could not load dashboard: {error}")).color(theme.negative_front()))
            .padding(spacing::SPACE_20)
            .into();
    }
    let s = &state.summary;
    let width = crate::frontend::components::font_scale::window_width();
    let cards = [
        stat(theme, "Cash & bank", s.cash_and_bank, "Cash in hand plus bank balances"),
        stat(theme, "Receivables", s.receivables, "Money customers owe"),
        stat(theme, "Payables", s.payables, "Money owed to vendors"),
        stat(theme, "Net profit", s.net_profit(), "Revenue minus cost of goods sold and expenses"),
    ];
    // `.s3` spans three of twelve columns, six under 1180 px, all twelve under
    // 540 px.
    let stats: Element<'_, Message> = if width < 540.0 {
        column(cards).spacing(spacing::SPACE_16).into()
    } else if width < 1180.0 {
        let [a, b, c, d] = cards;
        column![row![a, b].spacing(spacing::SPACE_16), row![c, d].spacing(spacing::SPACE_16)]
            .spacing(spacing::SPACE_16)
            .into()
    } else {
        row(cards).spacing(spacing::SPACE_16).into()
    };

    let filtered = state.filtered();
    let total = filtered.len();
    let pages = state.pages();
    let page = state.page.min(pages - 1);
    let visible: Vec<&Transaction> = filtered.iter().skip(page * PER_PAGE).take(PER_PAGE).copied().collect();
    let ids: Vec<i64> = visible.iter().map(|e| e.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let rows: Vec<Row> = visible
        .iter()
        .map(|e| {
            Row::new(vec![
                Cell::text(entry_number(e, &state.documents)),
                Cell::date(e.transaction_date.to_string()),
                Cell::text(e.description.clone().unwrap_or_default()),
                Cell::text(source_of(e.transaction_type)),
                Cell::money(money(&e.total_debits().to_string()), false),
                Cell::status(status_label(e), status_tone(e)),
            ])
        })
        .collect();
    let select_ids = ids.clone();
    let row_ids = ids.clone();
    let open_ids = ids.clone();
    let table = data_table::view_flat(
        theme,
        vec![
            ColumnDef::new(COLUMN_LABELS[0], Length::FillPortion(3)),
            ColumnDef::new(COLUMN_LABELS[1], Length::FillPortion(3)),
            ColumnDef::new(COLUMN_LABELS[2], Length::FillPortion(6)),
            ColumnDef::new(COLUMN_LABELS[3], Length::FillPortion(3)),
            ColumnDef::new(COLUMN_LABELS[4], Length::FillPortion(3)).right(),
            ColumnDef::new(COLUMN_LABELS[5], Length::FillPortion(2)),
        ],
        &state.column_visible,
        rows,
        Some(flags),
        move |i, on| Message::RowSelected(row_ids[i], on),
        move |on| Message::SelectAll(select_ids.clone(), on),
        move |i| Message::OpenEntry(open_ids[i]),
        |_| Message::Refresh,
    );
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * PER_PAGE + 1 },
        to: page * PER_PAGE + visible.len(),
        total,
        page,
        pages,
        page_size: PER_PAGE,
        page_sizes: &[],
        on_previous: Message::Previous,
        on_next: Message::Next,
        on_page_size: Box::new(|_| Message::Refresh),
    });
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: (0..TABS.len())
            .map(|i| (TABS[i].to_string(), Some(state.tab_count(i))))
            .collect(),
        active_tab: state.tab,
        on_tab: Box::new(Message::Tab),
        search: &state.search,
        search_placeholder: "Search by entry number or description...",
        on_search: Box::new(Message::Search),
        on_reset: Message::Reset,
        on_columns: Message::ToggleColumns,
        on_export: Message::ExportCsv,
        add_label: "New journal entry",
        on_add: Message::NewJournalEntry,
        columns_button: true,
        after_search: None,
        leading_tools: Vec::new(),
    });
    let mut left = column![].spacing(spacing::SPACE_16);
    if state.columns_open {
        left = left.push(data_table::columns_panel(
            theme,
            &COLUMN_LABELS,
            &state.column_visible,
            Message::ColumnToggled,
            Message::SelectAllColumns,
            Message::DeselectAllColumns,
            Message::ResetColumns,
        ));
    }
    left = left.push(list_page::card(theme, table, footer));
    if let Some(message) = &state.message {
        left = left.push(text(message.clone()).color(theme.positive_front()));
    }
    scrollable(
        container(
            column![
                list_page::title_block(theme, "Dashboard", "A quick view of cash, receivables, payables and profit."),
                column![
                    stats,
                    bar,
                    if width < 1180.0 {
                        // `.s8` and `.s4` span all twelve columns: stacked.
                        Element::from(column![left, accounts_card(state, theme)].spacing(spacing::SPACE_16))
                    } else {
                        row![
                            container(left).width(Length::FillPortion(2)),
                            container(accounts_card(state, theme)).width(Length::FillPortion(1)).align_y(iced::alignment::Vertical::Top),
                        ]
                        .spacing(spacing::SPACE_16)
                        .into()
                    },
                ]
                .spacing(spacing::SPACE_16),
            ]
            .width(Length::Fill),
        )
        .padding(iced::Padding { top: spacing::page_gutter(), right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() })
        .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::accounting::chart_of_accounts::Account;
    use crate::backend::accounting::fiscal_periods::FiscalPeriod;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::backend::transactions::transaction_lines::TransactionLine;
    use crate::backend::transactions::transaction_types::TransactionType;
    use crate::database::database::Database;
    use rust_decimal_macros::dec;
    use std::path::PathBuf;

    fn ctx_with_activity() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("A", "PKR"))
            .unwrap()
            .id
            .unwrap();
        let repo = AccountingRepository::new(db.clone());
        let today = Utc::now().date_naive();
        repo.create_fiscal_period(&FiscalPeriod::new(
            company,
            "Open",
            today - chrono::Duration::days(400),
            today + chrono::Duration::days(300),
        ))
        .unwrap();
        let cash = repo.create_account(&Account::new(company, "1010", "Cash in Hand", AccountType::Asset)).unwrap().id.unwrap();
        let sales = repo.create_account(&Account::new(company, "4000", "Sales Revenue", AccountType::Revenue)).unwrap().id.unwrap();
        let rent = repo.create_account(&Account::new(company, "5100", "Rent Expense", AccountType::Expense)).unwrap().id.unwrap();
        for (debit, credit, amount, days_ago) in [(cash, sales, dec!(1000), 3), (rent, cash, dec!(200), 2), (cash, sales, dec!(500), 200)] {
            let t = Transaction::new(company, TransactionType::ManualJournal, today - chrono::Duration::days(days_ago))
                .with_line(TransactionLine::debit(debit, amount))
                .with_line(TransactionLine::credit(credit, amount));
            repo.post_transaction(&t).unwrap();
        }
        Ctx { db, company_id: company, current_user_id: None, export_dir: PathBuf::from("."), uploads_dir: PathBuf::from(".") }
    }

    #[test]
    fn the_dashboard_builds_empty_and_with_data_in_both_themes() {
        let ctx = ctx_with_activity();
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&State::default(), theme);
            let _: Element<'_, Message> = view(&load(&ctx), theme);
        }
    }

    #[test]
    fn a_posted_entry_is_reversed_from_its_dialog_once() {
        let ctx = ctx_with_activity();
        let mut state = load(&ctx);
        let id = state.entries.iter().find(|e| e.status == TransactionStatus::Posted).and_then(|e| e.id).unwrap();
        assert!(state.reversible.contains(&id));
        update(&mut state, Message::OpenEntry(id), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(entry_dialog(&state, theme).is_some());
        }
        update(&mut state, Message::Reverse(id), &ctx);
        assert_eq!(state.error, None);
        assert!(!state.reversible.contains(&id), "already reversed");
        assert_eq!(state.entries.iter().find(|e| e.id == Some(id)).unwrap().status, TransactionStatus::Reversed);
        update(&mut state, Message::Reverse(id), &ctx);
        assert!(state.error.is_some(), "a second reversal is refused");
    }

    #[test]
    fn the_profit_covers_all_entries_like_the_artifact() {
        let ctx = ctx_with_activity();
        let state = load(&ctx);
        assert_eq!(state.summary.net_profit(), dec!(1300), "1000 + 500 - 200, whatever the date");
        assert_eq!(state.summary.cash_and_bank, dec!(1300));
    }

    #[test]
    fn tabs_search_and_paging_narrow_the_entries_and_balances_follow_the_ledger() {
        let ctx = ctx_with_activity();
        let mut state = load(&ctx);
        assert_eq!(state.filtered().len(), 3);
        assert_eq!(state.tab_count(0), 3);
        update(&mut state, Message::Tab(1), &ctx);
        assert!(state.filtered().is_empty(), "the test entries are manual journals");
        update(&mut state, Message::Reset, &ctx);
        update(&mut state, Message::Search("nothing like this".into()), &ctx);
        assert!(state.filtered().is_empty());
        update(&mut state, Message::Reset, &ctx);
        assert_eq!(state.filtered().len(), 3);
        update(&mut state, Message::Next, &ctx);
        assert_eq!(state.page, 0, "one page only");
        let balances = state.balances();
        let cash = balances.iter().find(|(n, _, _)| n.contains("Cash")).unwrap();
        assert_eq!(cash.2, dec!(1300));
        assert_eq!(cash.1, "1010 · Asset");
        update(&mut state, Message::Tab(0), &ctx);
        update(&mut state, Message::Refresh, &ctx);
        assert_eq!(state.tab, 0);
    }

    #[test]
    fn sources_group_the_transaction_types_into_the_artifacts_tabs() {
        assert_eq!(source_of(TransactionType::PosSale), "Sales");
        assert_eq!(source_of(TransactionType::PurchaseBill), "Purchase");
        assert_eq!(source_of(TransactionType::CustomerPayment), "Receipt");
        assert_eq!(source_of(TransactionType::Expense), "Payment");
        assert_eq!(source_of(TransactionType::ManualJournal), "Manual");
    }

    #[test]
    fn exporting_writes_the_listed_entries() {
        let mut ctx = ctx_with_activity();
        ctx.export_dir = std::env::temp_dir().join("memonbooks_dashboard_export_test");
        let mut state = load(&ctx);
        update(&mut state, Message::ExportCsv, &ctx);
        let text = std::fs::read_to_string(ctx.export_dir.join("journal_entries.csv")).unwrap();
        assert!(text.starts_with("Entry,Date,Description,Source,Amount,Status"));
        assert_eq!(text.lines().count(), 4);
    }
}
