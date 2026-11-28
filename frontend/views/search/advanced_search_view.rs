//! Advanced Search (artifact `asearchPage`): Include and Exclude condition
//! cards (words, dates, amounts, accounts, sources, statuses), Clear and
//! Search, recent searches, saved queries and the results. The matching lives
//! in `backend::accounting::advanced_search`.

use std::collections::HashMap;

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};

use crate::backend::accounting::advanced_search::{parse_amount, parse_date_text, source_of, status_of, SearchQuery, SOURCES};
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::repositories::document_repository::DocumentRepository;
use crate::backend::transactions::transaction::Transaction;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::card_blocks::{self, Cell, Col, Table};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{button as button_style, calendar, datepicker, dropdown, fonts, icons, inputs, labels, list_page, spacing, typography};
use crate::frontend::views::Ctx;

const STATUSES: [&str; 2] = ["Posted", "Draft"];
const NO_ACCOUNT: &str = "Select account...";
/// The recent searches kept.
const RECENT: usize = 5;
/// The `Queries` row shows at most this many buttons, each labelled with at
/// most this many characters of the search's summary.
const QUERY_BUTTONS: usize = 8;
const QUERY_LABEL_CHARS: usize = 28;

/// The conditions as typed (a saved or recent search keeps these).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Conditions {
    pub words: String,
    pub from: String,
    pub to: String,
    pub min: String,
    pub max: String,
    pub accounts: Vec<i64>,
    pub sources: Vec<String>,
    pub statuses: Vec<String>,
    pub exclude_accounts: Vec<i64>,
    pub exclude_sources: Vec<String>,
    pub exclude_statuses: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub entries: Vec<Transaction>,
    pub accounts: Vec<(i64, String)>,
    /// `(transaction id, document number)`.
    pub documents: Vec<(i64, String)>,
    pub conditions: Conditions,
    pub results: Vec<Transaction>,
    pub searched: bool,
    pub recent: Vec<(String, Conditions)>,
    pub saved: Vec<(String, String, Conditions)>,
    pub query_name: String,
    pub picker: datepicker::State,
    pub error: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Words(String),
    From(String),
    To(String),
    Picker(usize),
    PickerShift(i32),
    Pick(usize, Option<chrono::NaiveDate>),
    Min(String),
    Max(String),
    AddAccount(String),
    AddExcludedAccount(String),
    ToggleSource(String),
    ToggleStatus(String),
    ToggleExcludedSource(String),
    ToggleExcludedStatus(String),
    Search,
    Reset,
    RunRecent(usize),
    RunSaved(usize),
    QueryName(String),
    SaveQuery,
    /// Open the entry's dialog (the shell shows it).
    OpenEntry(i64),
}

pub fn load(ctx: &Ctx) -> State {
    let repo = AccountingRepository::new(ctx.db.clone());
    State {
        entries: repo.list_transactions_for_company(ctx.company_id).unwrap_or_default(),
        accounts: repo
            .list_accounts_for_company(ctx.company_id)
            .unwrap_or_default()
            .into_iter()
            .filter(|a| a.status == "Active")
            .filter_map(|a| a.id.map(|id| (id, format!("{} · {}", a.account_code, a.account_name))))
            .collect(),
        documents: DocumentRepository::new(ctx.db.clone()).posted_numbers(ctx.company_id).unwrap_or_default().into_iter().map(|(t, _, n)| (t, n)).collect(),
        ..State::default()
    }
}

fn toggled(list: &mut Vec<String>, value: String) {
    if let Some(i) = list.iter().position(|v| *v == value) {
        list.remove(i);
    } else {
        list.push(value);
    }
}

impl State {
    /// `JE-<document number>` or `JE-<id>`.
    pub fn entry_no(&self, e: &Transaction) -> String {
        let id = e.id.unwrap_or_default();
        match self.documents.iter().find(|(t, _)| *t == id) {
            Some((_, n)) => format!("JE-{n}"),
            None => format!("JE-{id}"),
        }
    }

    fn account_id(&self, label: &str) -> Option<i64> {
        self.accounts.iter().find(|(_, l)| l == label).map(|(id, _)| *id)
    }

    fn account_names(&self, ids: &[i64]) -> String {
        if ids.is_empty() {
            return "None added".into();
        }
        ids.iter()
            .filter_map(|id| self.accounts.iter().find(|(a, _)| a == id))
            .map(|(_, l)| l.split_once(" · ").map_or(l.clone(), |(_, n)| n.to_string()))
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// The conditions as typed, or what is wrong with them.
    pub fn query(&self) -> Result<SearchQuery, String> {
        let c = &self.conditions;
        Ok(SearchQuery {
            words: c.words.clone(),
            from: parse_date_text(&c.from)?,
            to: parse_date_text(&c.to)?,
            min_amount: parse_amount(&c.min)?,
            max_amount: parse_amount(&c.max)?,
            account_ids: c.accounts.clone(),
            sources: c.sources.clone(),
            statuses: c.statuses.clone(),
            exclude_account_ids: c.exclude_accounts.clone(),
            exclude_sources: c.exclude_sources.clone(),
            exclude_statuses: c.exclude_statuses.clone(),
        })
    }

    /// A line naming what is set (artifact `asumm`).
    pub fn summary(&self, c: &Conditions) -> String {
        let mut parts = Vec::new();
        if !c.words.is_empty() {
            parts.push(format!("\"{}\"", c.words));
        }
        if !c.from.is_empty() || !c.to.is_empty() {
            parts.push(format!("{} to {}", if c.from.is_empty() { "…" } else { &c.from }, if c.to.is_empty() { "…" } else { &c.to }));
        }
        if !c.accounts.is_empty() {
            parts.push(format!("{} account(s)", c.accounts.len()));
        }
        if !c.sources.is_empty() {
            parts.push(c.sources.join("/"));
        }
        if !c.statuses.is_empty() {
            parts.push(c.statuses.join("/"));
        }
        if !c.min.is_empty() || !c.max.is_empty() {
            parts.push(format!("amount {}–{}", if c.min.is_empty() { "0" } else { &c.min }, if c.max.is_empty() { "∞" } else { &c.max }));
        }
        if !c.exclude_accounts.is_empty() || !c.exclude_sources.is_empty() || !c.exclude_statuses.is_empty() {
            parts.push("with exclusions".into());
        }
        if parts.is_empty() { "All entries".into() } else { parts.join(", ") }
    }

    fn run(&mut self) -> bool {
        match self.query() {
            Ok(q) => {
                let numbers: HashMap<i64, String> = self.entries.iter().filter_map(|e| e.id.map(|id| (id, self.entry_no(e)))).collect();
                self.results = q.run_numbered(&self.entries, |e| e.id.and_then(|id| numbers.get(&id).cloned()).unwrap_or_default()).into_iter().cloned().collect();
                self.searched = true;
                self.error = None;
                true
            }
            Err(m) => {
                self.error = Some(m);
                false
            }
        }
    }
}

pub fn update(state: &mut State, message: Message, _ctx: &Ctx) {
    state.message = None;
    match message {
        Message::Words(v) => state.conditions.words = v,
        Message::From(v) => state.conditions.from = v,
        Message::To(v) => state.conditions.to = v,
        Message::Picker(which) => {
            let current = if which == 0 { state.conditions.from.clone() } else { state.conditions.to.clone() };
            state.picker.toggle(which, &current);
        }
        Message::PickerShift(delta) => state.picker.shift(delta),
        Message::Pick(which, date) => {
            let text = datepicker::text_of(date);
            state.picker.close();
            if which == 0 {
                state.conditions.from = text;
            } else {
                state.conditions.to = text;
            }
        }
        Message::Min(v) => state.conditions.min = v,
        Message::Max(v) => state.conditions.max = v,
        Message::AddAccount(label) => {
            if let Some(id) = state.account_id(&label) {
                if !state.conditions.accounts.contains(&id) {
                    state.conditions.accounts.push(id);
                }
            }
        }
        Message::AddExcludedAccount(label) => {
            if let Some(id) = state.account_id(&label) {
                if !state.conditions.exclude_accounts.contains(&id) {
                    state.conditions.exclude_accounts.push(id);
                }
            }
        }
        Message::ToggleSource(v) => toggled(&mut state.conditions.sources, v),
        Message::ToggleStatus(v) => toggled(&mut state.conditions.statuses, v),
        Message::ToggleExcludedSource(v) => toggled(&mut state.conditions.exclude_sources, v),
        Message::ToggleExcludedStatus(v) => toggled(&mut state.conditions.exclude_statuses, v),
        Message::Search => {
            if state.run() {
                let summary = state.summary(&state.conditions);
                state.recent.retain(|(s, _)| *s != summary);
                state.recent.insert(0, (summary, state.conditions.clone()));
                state.recent.truncate(RECENT);
            }
        }
        Message::Reset => {
            state.conditions = Conditions::default();
            state.results.clear();
            state.searched = false;
            state.error = None;
        }
        Message::RunRecent(i) => {
            if let Some((_, c)) = state.recent.get(i).cloned() {
                state.conditions = c;
                state.run();
            }
        }
        Message::RunSaved(i) => {
            if let Some((_, _, c)) = state.saved.get(i).cloned() {
                state.conditions = c;
                state.run();
            }
        }
        Message::QueryName(v) => state.query_name = v,
        Message::OpenEntry(_) => {}
        Message::SaveQuery => {
            let name = state.query_name.trim().to_string();
            if name.is_empty() {
                state.message = Some("Enter a query name first".into());
                return;
            }
            let summary = state.summary(&state.conditions);
            state.saved.push((name, summary, state.conditions.clone()));
            state.query_name.clear();
            state.error = None;
            state.message = Some("Query saved".into());
        }
    }
}

fn input<'a>(theme: Theme, label: &str, value: &str, placeholder: &'static str, portion: u16, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    card_blocks::field(
        theme,
        label,
        text_input(placeholder, value)
            .on_input(on)
            .on_submit(Message::Search)
            .style(inputs::text(theme))
            .size(typography::form_input())
            .padding([spacing::SPACE_10, spacing::SPACE_12])
            .width(Length::Fill)
            .into(),
        portion,
    )
}

/// A date field of the Include card: the date input, with its calendar
/// panel below while it is the open one.
fn date_field<'a>(state: &State, theme: Theme, label: &'static str, which: usize, value: &str) -> Element<'a, Message> {
    let open = state.picker.open == Some(which);
    let mut body = column![datepicker::field(theme, value, open, Message::Picker(which))].spacing(spacing::SPACE_6);
    if open {
        body = body.push(datepicker::panel(theme, state.picker, calendar::parse(value), Message::PickerShift, move |d| Message::Pick(which, d)));
    }
    card_blocks::field(theme, label, body.into(), 1)
}

fn account_picker<'a>(state: &State, theme: Theme, label: &str, hint: &str, on: fn(String) -> Message) -> Element<'a, Message> {
    let mut options = vec![NO_ACCOUNT.to_string()];
    options.extend(state.accounts.iter().map(|(_, l)| l.clone()));
    card_blocks::field(
        theme,
        label,
        column![
            dropdown::form_select(theme, options, Some(NO_ACCOUNT.to_string()), on),
            labels::muted(theme, hint.to_string(), typography::caption()),
        ]
        .spacing(spacing::SPACE_6)
        .into(),
        1,
    )
}

/// The artifact's `Queries` button row: one outlined button per recent
/// search (`Run: <summary>`) and saved query (`Saved: <name>`), up to eight,
/// each running it again. `None` when there is nothing to run.
fn queries_bar(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    let mut buttons: Vec<(String, Message)> = Vec::new();
    for (i, (summary, _)) in state.recent.iter().enumerate() {
        buttons.push((format!("Run: {}", summary.chars().take(QUERY_LABEL_CHARS).collect::<String>()), Message::RunRecent(i)));
    }
    for (i, (name, _, _)) in state.saved.iter().enumerate() {
        buttons.push((format!("Saved: {name}"), Message::RunSaved(i)));
    }
    buttons.truncate(QUERY_BUTTONS);
    if buttons.is_empty() {
        return None;
    }
    let buttons = buttons.into_iter().map(|(label, message)| {
        button(text(label).size(typography::caption()).font(fonts::MEDIUM).wrapping(iced::widget::text::Wrapping::None))
            .padding([spacing::SPACE_8, spacing::SPACE_10])
            .style(button_style::outlined(theme, false))
            .on_press(message)
            .into()
    });
    Some(
        row![
            text("Queries").size(typography::body()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            Space::with_width(Length::Fill),
            row(buttons).spacing(spacing::SPACE_10).wrap(),
        ]
        .spacing(spacing::SPACE_10)
        .align_y(Alignment::Center)
        .into(),
    )
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let c = &state.conditions;
    let check = |label: String, on: bool, m: Message| (1u16, card_blocks::check_field(theme, label, on, m));
    let mut include = vec![
        (2, input(theme, "Search entry number or narration", &c.words, "", 1, Message::Words)),
        (1, date_field(state, theme, "Date from", 0, &c.from)),
        (1, date_field(state, theme, "Date to", 1, &c.to)),
        (1, input(theme, "Amount from", &c.min, "", 1, Message::Min)),
        (1, input(theme, "Amount to", &c.max, "", 1, Message::Max)),
        (1, account_picker(state, theme, "Add account", &format!("Accounts: {}", state.account_names(&c.accounts)), Message::AddAccount)),
    ];
    for s in SOURCES {
        include.push(check(format!("Source: {s}"), c.sources.iter().any(|v| v == s), Message::ToggleSource(s.to_string())));
    }
    for s in STATUSES {
        include.push(check(format!("Status: {s}"), c.statuses.iter().any(|v| v == s), Message::ToggleStatus(s.to_string())));
    }
    let mut exclude = vec![(
        1,
        account_picker(state, theme, "Exclude account", &format!("Excluded accounts: {}", state.account_names(&c.exclude_accounts)), Message::AddExcludedAccount),
    )];
    for s in SOURCES {
        exclude.push(check(format!("Exclude source: {s}"), c.exclude_sources.iter().any(|v| v == s), Message::ToggleExcludedSource(s.to_string())));
    }
    for s in STATUSES {
        exclude.push(check(format!("Exclude status: {s}"), c.exclude_statuses.iter().any(|v| v == s), Message::ToggleExcludedStatus(s.to_string())));
    }
    let actions = row![
        Space::with_width(Length::Fill),
        list_page::tool_button(theme, "Clear", Message::Reset),
        button(
            row![
                icons::icon(icons::SEARCH).size(typography::label()),
                text("Search").size(typography::caption()).font(fonts::MEDIUM).wrapping(iced::widget::text::Wrapping::None),
            ]
            .spacing(spacing::SPACE_6)
            .align_y(Alignment::Center),
        )
        .padding([spacing::SPACE_8, spacing::SPACE_12])
        .style(button_style::primary(theme))
        .on_press(Message::Search),
    ]
    .spacing(spacing::SPACE_8)
    .align_y(Alignment::Center);
    let conditions = row![
        container(card_blocks::card(theme, "Include conditions", "All conditions must match.", card_blocks::grid(include, 3))).width(Length::FillPortion(2)),
        container(card_blocks::card(theme, "Exclude conditions", "Remove entries that match any of these.", card_blocks::grid(exclude, 1))).width(Length::FillPortion(1)),
    ]
    .spacing(spacing::SPACE_16)
    .align_y(Alignment::Start);

    let list = |title: &str, none: &str, rows: Vec<(String, String, Message)>| -> Element<'_, Message> {
        let mut body = column![].spacing(spacing::SPACE_12);
        if rows.is_empty() {
            body = body.push(labels::muted(theme, none.to_string(), typography::caption()));
        }
        for (t, s, m) in rows {
            body = body.push(
                button(
                    row![
                        column![
                            text(t).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
                            labels::muted(theme, s, typography::caption()),
                        ]
                        .spacing(spacing::SPACE_2)
                        .width(Length::Fill),
                        text("Run").size(typography::label()).font(fonts::MEDIUM).color(theme.primary_ink()),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(0)
                .width(Length::Fill)
                .style(button_style::bare(theme))
                .on_press(m),
            );
        }
        card_blocks::card(theme, title, "", body.into())
    };
    let recent = list(
        "Recent searches",
        "No recent searches yet.",
        state.recent.iter().enumerate().map(|(i, (s, _))| (s.clone(), "Click to run again".to_string(), Message::RunRecent(i))).collect(),
    );
    let saved = list(
        "My saved queries",
        "No saved queries yet. Set conditions and choose Save query.",
        state.saved.iter().enumerate().map(|(i, (n, s, _))| (n.clone(), s.clone(), Message::RunSaved(i))).collect(),
    );
    let queries = queries_bar(state, theme);
    let mut content = column![actions, conditions].spacing(spacing::SPACE_16);
    if let Some(bar) = queries {
        content = content.push(bar);
    }
    let mut content = column![
        content,
        row![container(recent).width(Length::FillPortion(1)), container(saved).width(Length::FillPortion(1))].spacing(spacing::SPACE_16).align_y(Alignment::Start),
        card_blocks::card(theme, "Save query", "", input(theme, "Query name", &state.query_name, "", 1, Message::QueryName)),
        row![
            Space::with_width(Length::Fill),
            list_page::tool_button(theme, "Save query", Message::SaveQuery),
        ],
    ]
    .spacing(spacing::SPACE_16);
    if let Some(error) = &state.error {
        content = content.push(text(error.clone()).color(theme.negative_front()));
    }
    if state.searched {
        let rows: Vec<Vec<Cell<Message>>> = state
            .results
            .iter()
            .map(|e| {
                let (status, tone) = (status_of(e), if status_of(e) == "Posted" { BadgeTone::Positive } else { BadgeTone::Warning });
                vec![
                    Cell::Link(state.entry_no(e), Message::OpenEntry(e.id.unwrap_or_default())),
                    Cell::Text(e.transaction_date.to_string()),
                    Cell::Text(e.description.clone().unwrap_or_default()),
                    Cell::Text(source_of(e.transaction_type).to_string()),
                    Cell::Text(card_blocks::group_thousands(&e.total_debits().round_dp(2).normalize().to_string())),
                    Cell::Tag(status.to_string(), tone),
                ]
            })
            .collect();
        content = content.push(card_blocks::table(
            theme,
            Table {
                title: "Results".into(),
                sub: format!("{} entries match", state.results.len()),
                buttons: vec![],
                cols: vec![Col::new("Entry", 2, false), Col::new("Date", 2, false), Col::new("Narration", 5, false), Col::new("Source", 2, false), Col::new("Amount", 2, true), Col::new("Status", 2, false)],
                rows,
                foot: vec![],
                empty: "No entries match these conditions.".into(),
            },
        ));
    }
    scrollable(
        container(column![list_page::title_block(theme, "Advanced Search", "Find journal entries by combining conditions."), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::transactions::transaction_lines::TransactionLine;
    use crate::backend::transactions::transaction_types::TransactionType;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        Ctx { db, company_id: 1, current_user_id: None, export_dir: PathBuf::from("."), uploads_dir: PathBuf::from(".") }
    }

    fn with_entries(state: &mut State) {
        let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let mut a = Transaction::new(1, TransactionType::SalesInvoice, day).with_line(TransactionLine::debit(1, rust_decimal::Decimal::from(10))).with_line(TransactionLine::credit(2, rust_decimal::Decimal::from(10)));
        a.id = Some(5);
        a.description = Some("Sale to Noor".into());
        let mut b = Transaction::new(1, TransactionType::ManualJournal, day).with_line(TransactionLine::debit(3, rust_decimal::Decimal::from(99))).with_line(TransactionLine::credit(2, rust_decimal::Decimal::from(99)));
        b.id = Some(6);
        state.entries = vec![a, b];
        state.accounts = vec![(1, "1010 · Cash".into()), (2, "4000 · Sales".into()), (3, "5100 · Rent".into())];
    }

    #[test]
    fn the_page_builds_before_and_after_a_search_in_both_themes() {
        let ctx = ctx();
        let mut state = load(&ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::Search, &ctx);
        assert!(state.searched && state.error.is_none());
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn the_date_pickers_set_the_dates_and_build_open() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Picker(0), &ctx);
        assert_eq!(state.picker.open, Some(0));
        for theme in [Theme::Light, Theme::Dark] {
            let _ = view(&state, theme);
        }
        update(&mut state, Message::Pick(0, chrono::NaiveDate::from_ymd_opt(2026, 3, 1)), &ctx);
        update(&mut state, Message::Pick(1, chrono::NaiveDate::from_ymd_opt(2026, 3, 31)), &ctx);
        assert_eq!((state.conditions.from.as_str(), state.conditions.to.as_str()), ("2026-03-01", "2026-03-31"));
        assert_eq!(state.picker.open, None);
    }

    #[test]
    fn the_queries_row_is_absent_until_there_is_a_query_and_capped_at_eight() {
        let mut state = State::default();
        assert!(queries_bar(&state, Theme::Light).is_none());
        for i in 0..6 {
            state.recent.push((format!("search {i}"), Conditions::default()));
            state.saved.push((format!("query {i}"), "All entries".into(), Conditions::default()));
        }
        assert!(queries_bar(&state, Theme::Light).is_some());
        let _: Element<'_, Message> = view(&state, Theme::Dark);
    }

    #[test]
    fn a_bad_amount_or_date_shows_a_message_and_does_not_search() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Min("abc".into()), &ctx);
        update(&mut state, Message::Search, &ctx);
        assert!(state.error.as_deref().unwrap().contains("amount"));
        assert!(!state.searched);
        update(&mut state, Message::Reset, &ctx);
        update(&mut state, Message::From("26/11".into()), &ctx);
        update(&mut state, Message::Search, &ctx);
        assert!(state.error.as_deref().unwrap().contains("date"));
    }

    #[test]
    fn include_and_exclude_conditions_recent_searches_and_saved_queries_work() {
        let ctx = ctx();
        let mut state = load(&ctx);
        with_entries(&mut state);
        update(&mut state, Message::ToggleSource("Sales".into()), &ctx);
        update(&mut state, Message::Search, &ctx);
        assert_eq!(state.results.len(), 1);
        assert_eq!(state.recent[0].0, "Sales");
        update(&mut state, Message::Reset, &ctx);
        update(&mut state, Message::AddExcludedAccount("5100 · Rent".into()), &ctx);
        update(&mut state, Message::Search, &ctx);
        assert_eq!(state.results.len(), 1, "the manual entry touches the excluded account");
        assert!(state.summary(&state.conditions).contains("with exclusions"));
        update(&mut state, Message::Words("je-5".into()), &ctx);
        update(&mut state, Message::Search, &ctx);
        assert_eq!(state.results.len(), 1, "the entry number is searched too");
        update(&mut state, Message::SaveQuery, &ctx);
        assert_eq!(state.message.as_deref(), Some("Enter a query name first"), "a name is needed");
        assert!(state.saved.is_empty());
        update(&mut state, Message::OpenEntry(5), &ctx);
        assert!(state.message.is_none(), "opening an entry is the shell's job and clears the note");
        update(&mut state, Message::QueryName("Mine".into()), &ctx);
        update(&mut state, Message::SaveQuery, &ctx);
        assert_eq!(state.saved.len(), 1);
        update(&mut state, Message::Reset, &ctx);
        update(&mut state, Message::RunSaved(0), &ctx);
        assert_eq!(state.results.len(), 1);
        update(&mut state, Message::RunRecent(0), &ctx);
        assert!(state.searched);
        let bar = queries_bar(&state, Theme::Dark);
        assert!(bar.is_some(), "a recent search and a saved query give the Queries row");
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }
}
