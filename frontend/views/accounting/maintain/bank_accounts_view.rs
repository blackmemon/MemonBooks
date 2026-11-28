//! Bank Accounts (artifact `banksPage`, `ML.banks`): the shared toolbar over
//! a grid of cards ("My Cards"); a card opens the record drawer; Add and Edit
//! use the form drawer; the drawer's arrow opens the full-page preview with
//! the account's ledger. The on/off switch on a card archives or restores it.

use std::collections::HashSet;

use chrono::{NaiveDate, Utc};
use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::accounting_rules::AccountType;
use crate::backend::accounting::trial_balance::TrialBalanceLine;
use crate::backend::banking::bank_accounts::{BankAccount, BankAccountType, ACCOUNT_KINDS, PAKISTANI_BANKS};
use crate::backend::banking::bank_ledger::{BankBalances, BankLedger};
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::services::banking_service::BankingService;
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::bank_card::{self, Card, Tone as CardTone};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::record_drawer::{self, Action, Editor, Field, FieldKind, Kind as ButtonKind, Tile};
use crate::frontend::components::record_preview::{self, InfoCard, TAccount, Tone};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::{button as button_style, confirmation, dropdown, fonts, icons, list_page, spacing, typography};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

const PREVIEW_TABS: [&str; 6] = ["Open Tasks", "Documents", "Unposted Entries", "Balance", "Trial Balance", "T-Account"];
const FORM_TABS: [&str; 1] = ["Balances"];

/// A ledger account the form can link the bank account to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: i64,
    pub label: String,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

/// An account with what is worked out from its ledger.
#[derive(Debug, Clone)]
struct Summary {
    account: BankAccount,
    balances: BankBalances,
    ledger: BankLedger,
}

impl Summary {
    fn id(&self) -> i64 {
        self.account.id.unwrap_or_default()
    }

    fn net(&self) -> Decimal {
        self.balances.net()
    }

    /// The debit side with the opening balance when it is a debit account.
    fn debit_total(&self) -> Decimal {
        self.balances.debit + if self.account.account_type == BankAccountType::Debit { self.balances.opening } else { Decimal::ZERO }
    }

    fn credit_total(&self) -> Decimal {
        self.balances.credit + if self.account.account_type == BankAccountType::Credit { self.balances.opening } else { Decimal::ZERO }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    pub id: Option<i64>,
    pub bank: String,
    pub kind: String,
    pub title: String,
    pub number: String,
    pub branch: String,
    pub ledger: Option<i64>,
    pub status: String,
    pub opening: String,
    pub opened: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Bank,
    Kind,
    Title,
    Number,
    Branch,
    Status,
    Opening,
    Opened,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    accounts: Vec<Summary>,
    gl_accounts: Vec<Choice>,
    currency: String,
    today: Option<NaiveDate>,
    search: String,
    status_filter: StatusFilter,
    selected: HashSet<i64>,
    drawer: Option<i64>,
    form: Option<Form>,
    preview: Option<i64>,
    preview_tab: usize,
    preview_menu: bool,
    trial_balance: Vec<TrialBalanceLine>,
    confirm_delete: Vec<i64>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Open(i64),
    CloseDrawer,
    OpenPreview(i64),
    ClosePreview,
    PreviewTab(usize),
    TogglePreviewMenu,
    Copy(String),
    OpenForm(Option<i64>),
    CloseForm,
    FormField(FormField, String),
    FormLedger(Choice),
    Save,
    SetActive(i64, bool),
    AskDelete(Vec<i64>),
    CancelDelete,
    ConfirmDelete,
    Selected(i64, bool),
    BulkArchive,
    BulkRestore,
    ExportCsv,
    SearchChanged(String),
    StatusFilterChanged(StatusFilter),
    ResetAll,
    /// "New Payment": a new bank payment.
    OpenDocument,
}

impl State {
    fn today(&self) -> NaiveDate {
        self.today.unwrap_or_else(|| Utc::now().date_naive())
    }

    fn summary(&self, id: i64) -> Option<&Summary> {
        self.accounts.iter().find(|s| s.id() == id)
    }

    /// The first account's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.accounts.first().map(Summary::id)
    }
}

/// `BA-001`: the id the drawer and preview show.
pub fn display_id(id: i64) -> String {
    format!("BA-{id:03}")
}

/// `0101 **** **** 8-01` style: the first and last four of a long number.
pub fn mask(number: &str) -> String {
    let n = number.trim();
    let count = n.chars().count();
    if n.is_empty() || n == "—" || n == "-" {
        "—".into()
    } else if count >= 8 {
        format!("{} **** **** {}", n.chars().take(4).collect::<String>(), n.chars().skip(count - 4).collect::<String>())
    } else {
        format!("**** {}", n.chars().skip(count.saturating_sub(4)).collect::<String>())
    }
}

pub fn load(ctx: &Ctx) -> State {
    let service = BankingService::new(ctx.db.clone());
    let mut state = State { today: Some(Utc::now().date_naive()), ..State::default() };
    state.gl_accounts = service
        .list_gl_accounts(ctx.company_id)
        .map(|accounts| {
            accounts
                .iter()
                .filter(|a| a.account_type == AccountType::Asset)
                .map(|a| Choice { id: a.id.unwrap_or_default(), label: format!("{} - {}", a.account_code, a.account_name) })
                .collect()
        })
        .unwrap_or_default();
    state.currency = service.company_currency(ctx.company_id).unwrap_or_else(|_| "PKR".into());
    refresh(&mut state, ctx);
    state
}

fn refresh(state: &mut State, ctx: &Ctx) {
    let service = BankingService::new(ctx.db.clone());
    match service.list_bank_accounts(ctx.company_id) {
        Ok(mut accounts) => {
            accounts.sort_by_key(|a| a.id);
            state.accounts = accounts
                .into_iter()
                .map(|account| {
                    let ledger = service.bank_ledger(account.id.unwrap_or_default()).unwrap_or_default();
                    Summary { balances: ledger.balances(), ledger, account }
                })
                .collect();
        }
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn form_of(state: &State, id: Option<i64>) -> Form {
    match id.and_then(|id| state.summary(id)) {
        Some(s) => {
            let a = &s.account;
            Form {
                id: a.id,
                bank: a.bank_name.clone(),
                kind: a.account_kind.clone(),
                title: a.account_title.clone(),
                number: a.account_number.clone(),
                branch: a.branch.clone(),
                ledger: Some(a.gl_account_id),
                status: if a.is_active { "Active" } else { "Archived" }.into(),
                opening: a.opening_balance.normalize().to_string(),
                opened: a.opened_on.map(|d| d.to_string()).unwrap_or_default(),
                errors: Vec::new(),
            }
        }
        None => Form {
            bank: PAKISTANI_BANKS[0].into(),
            kind: ACCOUNT_KINDS[0].into(),
            ledger: state.gl_accounts.first().map(|c| c.id),
            status: "Active".into(),
            opening: "0".into(),
            opened: state.today().to_string(),
            ..Form::default()
        },
    }
}

/// Checks the form and builds the account it describes, or lists what is
/// wrong (artifact rules: bank, type and title are required; the title is
/// unique; the opening balance is a number; the date is a date).
fn account_from(form: &Form, existing: &[Summary], company_id: i64, currency: &str) -> Result<BankAccount, Vec<String>> {
    let mut errors = Vec::new();
    if form.bank.trim().is_empty() {
        errors.push("Bank Name is required.".to_string());
    }
    let title = form.title.trim();
    if title.is_empty() {
        errors.push("Account Title is required.".to_string());
    } else if existing.iter().any(|s| s.account.id != form.id && s.account.display_title().trim().eq_ignore_ascii_case(title)) {
        errors.push("An account with this title already exists.".to_string());
    }
    let opening = match form.opening.trim() {
        "" => Decimal::ZERO,
        v => v.parse::<Decimal>().unwrap_or_else(|_| {
            errors.push("Opening Balance must be a number.".to_string());
            Decimal::ZERO
        }),
    };
    let opened = match form.opened.trim() {
        "" => None,
        v => match v.parse::<NaiveDate>() {
            Ok(d) => Some(d),
            Err(_) => {
                errors.push("Date Opened must be a date (YYYY-MM-DD).".to_string());
                None
            }
        },
    };
    let Some(ledger) = form.ledger else {
        errors.push("Choose the ledger account it posts to.".to_string());
        return Err(errors);
    };
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut account = existing
        .iter()
        .find(|s| s.account.id.is_some() && s.account.id == form.id)
        .map(|s| s.account.clone())
        .unwrap_or_else(|| BankAccount::new(company_id, ledger, form.bank.trim(), "", currency));
    account.gl_account_id = ledger;
    account.bank_name = form.bank.trim().to_string();
    account.account_kind = form.kind.clone();
    account.account_title = title.to_string();
    account.account_number = form.number.trim().to_string();
    account.branch = form.branch.trim().to_string();
    account.is_active = form.status != "Archived";
    account.opening_balance = opening;
    account.opened_on = opened;
    crate::backend::core::validation::Validate::validate(&account).map_err(|e| vec![e.to_string()])?;
    Ok(account)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Open(id) => {
            state.drawer = Some(id);
            state.message = None;
            state.error = None;
        }
        Message::CloseDrawer => state.drawer = None,
        Message::OpenPreview(id) => {
            state.drawer = None;
            state.form = None;
            state.preview = Some(id);
            state.preview_tab = 0;
            state.preview_menu = false;
            state.trial_balance = AccountingRepository::new(ctx.db.clone())
                .trial_balance_as_of(ctx.company_id, state.today())
                .map(|tb| tb.lines)
                .unwrap_or_default();
        }
        Message::ClosePreview => {
            state.preview = None;
            state.preview_menu = false;
        }
        Message::PreviewTab(i) => {
            state.preview_tab = i.min(PREVIEW_TABS.len() - 1);
            state.preview_menu = false;
        }
        Message::TogglePreviewMenu => state.preview_menu = !state.preview_menu,
        Message::Copy(_) | Message::OpenDocument => {}
        Message::OpenForm(id) => {
            state.drawer = None;
            state.preview_menu = false;
            state.form = Some(form_of(state, id));
        }
        Message::CloseForm => state.form = None,
        Message::FormField(field, value) => {
            if let Some(form) = &mut state.form {
                match field {
                    FormField::Bank => form.bank = value,
                    FormField::Kind => form.kind = value,
                    FormField::Title => form.title = value,
                    FormField::Number => form.number = value,
                    FormField::Branch => form.branch = value,
                    FormField::Status => form.status = value,
                    FormField::Opening => form.opening = value,
                    FormField::Opened => form.opened = value,
                }
            }
        }
        Message::FormLedger(choice) => {
            if let Some(form) = &mut state.form {
                form.ledger = Some(choice.id);
            }
        }
        Message::Save => save(state, ctx),
        Message::SetActive(id, active) => {
            state.selected = HashSet::from([id]);
            set_selected_active(state, ctx, active);
            state.selected.clear();
        }
        Message::AskDelete(ids) => {
            state.drawer = None;
            state.confirm_delete = ids;
        }
        Message::CancelDelete => state.confirm_delete.clear(),
        Message::ConfirmDelete => delete(state, ctx),
        Message::Selected(id, on) => {
            if on {
                state.selected.insert(id);
            } else {
                state.selected.remove(&id);
            }
        }
        Message::BulkArchive => set_selected_active(state, ctx, false),
        Message::BulkRestore => set_selected_active(state, ctx, true),
        Message::ExportCsv => export_csv(state, ctx),
        Message::SearchChanged(value) => state.search = value,
        Message::StatusFilterChanged(filter) => state.status_filter = filter,
        Message::ResetAll => {
            state.search.clear();
            state.status_filter = StatusFilter::All;
        }
    }
}

fn save(state: &mut State, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let account = match account_from(&form, &state.accounts, ctx.company_id, &state.currency) {
        Ok(account) => account,
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
            return;
        }
    };
    let service = BankingService::new(ctx.db.clone());
    let result = match account.id {
        Some(_) => service.update_bank_account(&account),
        None => service.create_bank_account(&account).map(|_| ()),
    };
    match result {
        Ok(()) => {
            state.message = Some(if form.id.is_some() { "Saved changes." } else { "Bank account added." }.into());
            state.form = None;
            refresh(state, ctx);
        }
        Err(err) => {
            if let Some(f) = &mut state.form {
                f.errors = vec![err.to_string()];
            }
        }
    }
}

fn delete(state: &mut State, ctx: &Ctx) {
    use crate::backend::repositories::banking_repository::Removal;
    let service = BankingService::new(ctx.db.clone());
    let (mut deleted, mut archived, mut failures) = (0, 0, Vec::new());
    for id in std::mem::take(&mut state.confirm_delete) {
        match service.remove_bank_account(id) {
            Ok(Removal::Deleted) => deleted += 1,
            Ok(Removal::Archived) => archived += 1,
            Err(err) => failures.push(err.to_string()),
        }
        state.selected.remove(&id);
    }
    refresh(state, ctx);
    if failures.is_empty() {
        state.message = Some(format!("Deleted {deleted}; archived {archived} that have transactions."));
    } else {
        state.error = Some(failures.join("; "));
    }
}

fn set_selected_active(state: &mut State, ctx: &Ctx, active: bool) {
    state.message = None;
    state.error = None;
    let service = BankingService::new(ctx.db.clone());
    let mut changed = 0;
    for id in state.selected.clone() {
        let Some(s) = state.summary(id) else { continue };
        if s.account.is_active == active {
            continue;
        }
        let mut account = s.account.clone();
        account.is_active = active;
        match service.update_bank_account(&account) {
            Ok(()) => changed += 1,
            Err(err) => state.error = Some(err.to_string()),
        }
    }
    refresh(state, ctx);
    if state.error.is_none() {
        state.message = Some(format!("{} {changed} bank account(s).", if active { "Restored" } else { "Archived" }));
    }
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    let chosen: Vec<&Summary> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.accounts.iter().filter(|s| state.selected.contains(&s.id())).collect()
    };
    let headers = ["ID", "Bank Name", "Account Title", "Type", "Account Number", "Branch", "Opening Balance", "Current Balance", "Status", "Opened"];
    let rows: Vec<Vec<String>> = chosen
        .iter()
        .map(|s| {
            let a = &s.account;
            vec![
                display_id(s.id()),
                a.bank_name.clone(),
                a.display_title().to_string(),
                a.account_kind.clone(),
                a.account_number.clone(),
                a.branch.clone(),
                a.opening_balance.to_string(),
                s.net().to_string(),
                if a.is_active { "Active" } else { "Archived" }.into(),
                a.opened_on.map(|d| d.to_string()).unwrap_or_default(),
            ]
        })
        .collect();
    let path = ctx.export_path("bank_accounts_export.csv");
    match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} bank account(s) to {}", rows.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn filtered(state: &State) -> Vec<&Summary> {
    let query = state.search.trim().to_lowercase();
    state
        .accounts
        .iter()
        .filter(|s| state.status_filter.matches(s.account.is_active))
        .filter(|s| {
            let a = &s.account;
            query.is_empty()
                || [display_id(s.id()), a.bank_name.clone(), a.display_title().to_string(), a.account_kind.clone(), a.account_number.clone(), a.branch.clone()]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
        })
        .collect()
}

const TITLE: &str = "Bank Accounts";
const SUBTITLE: &str = "Bank and cash accounts used on receipts and payments.";

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(id) = state.preview {
        if let Some(s) = state.summary(id) {
            return preview_page(state, s, theme);
        }
    }
    list(state, theme)
}

pub fn page_header_view_with_switcher<'a, ParentMessage: Clone + 'a>(
    state: &'a State,
    theme: Theme,
    switcher: Element<'a, ParentMessage>,
    wrap: impl Fn(Message) -> ParentMessage + 'a,
) -> Element<'a, ParentMessage> {
    let _ = switcher;
    view(state, theme).map(wrap)
}

fn list(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let active = state.accounts.iter().filter(|s| s.account.is_active).count();
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.accounts.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.accounts.len() - active)),
        ],
        active_tab: match state.status_filter {
            StatusFilter::All => 0,
            StatusFilter::Active => 1,
            StatusFilter::Inactive => 2,
        },
        on_tab: Box::new(|i| {
            Message::StatusFilterChanged(match i {
                0 => StatusFilter::All,
                1 => StatusFilter::Active,
                _ => StatusFilter::Inactive,
            })
        }),
        search: &state.search,
        search_placeholder: "Search bank accounts...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ResetAll,
        on_export: Message::ExportCsv,
        add_label: "Add Bank Account",
        on_add: Message::OpenForm(None),
        columns_button: false,
        after_search: None,
        leading_tools: Vec::new(),
    });
    let mut content = column![bar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| iced::widget::button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
        content = content.push(
            row![
                text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
                bulk("Archive Selected").style(button_style::neutral(theme)).on_press(Message::BulkArchive),
                bulk("Restore Selected").style(button_style::neutral(theme)).on_press(Message::BulkRestore),
                bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::AskDelete(state.selected.iter().copied().collect())),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center),
        );
    }
    content = content.push(text("My Cards").size(typography::subtitle()).font(fonts::BOLD).color(theme.text_primary()));
    if found.is_empty() {
        content = content.push(text("No bank accounts found. Try a different search or filter.").size(typography::label()).color(theme.neutral_front()));
    } else {
        let cards: Vec<Element<'_, Message>> = found
            .iter()
            .map(|s| {
                let id = s.id();
                let a = &s.account;
                let net = s.net();
                bank_card::view(Card {
                    theme,
                    tone: if !a.is_active {
                        CardTone::Grey
                    } else if net < Decimal::ZERO {
                        CardTone::Red
                    } else {
                        CardTone::Green
                    },
                    net: format!("{}{}", if net < Decimal::ZERO { "-" } else { "" }, plain(net.abs())),
                    negative: net < Decimal::ZERO,
                    debit: plain(s.debit_total()),
                    credit: plain(s.credit_total()),
                    company: if a.bank_name.is_empty() { "—".into() } else { a.bank_name.clone() },
                    holder: a.display_title().to_string(),
                    since: a.opened_on.map(|d| d.format("%m/%y").to_string()).unwrap_or_default(),
                    number: mask(&a.account_number),
                    active: a.is_active,
                    checked: state.selected.contains(&id),
                    on_open: Message::Open(id),
                    on_check: Box::new(move |on| Message::Selected(id, on)),
                    on_toggle: Message::SetActive(id, !a.is_active),
                })
            })
            .collect();
        let mut grid = row![].spacing(spacing::SPACE_16);
        for card in cards {
            grid = grid.push(card);
        }
        content = content.push(grid.wrap());
    }
    if let Some(message) = &state.message {
        content = content.push(text(message.clone()).color(theme.positive_front()));
    }
    if let Some(error) = &state.error {
        content = content.push(text(error.clone()).color(theme.negative_front()));
    }
    scrollable(
        container(column![list_page::title_block(theme, TITLE, SUBTITLE), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// `1,234.50` without the currency.
fn plain(amount: Decimal) -> String {
    money(&amount.to_string()).trim_start_matches("Rs ").to_string()
}

// -- drawers --------------------------------------------------------------

pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.confirm_delete.is_empty() {
        let what = if state.confirm_delete.len() == 1 {
            state.summary(state.confirm_delete[0]).map(|s| s.account.display_title().to_string()).unwrap_or_default()
        } else {
            format!("{} bank accounts", state.confirm_delete.len())
        };
        return Some(confirmation::dialog(
            theme,
            "Please confirm",
            format!("Delete {what}? An account with transactions is archived instead."),
            "Yes, delete",
            true,
            Message::ConfirmDelete,
            Message::CancelDelete,
        ));
    }
    if let Some(form) = &state.form {
        return Some(form_drawer(state, form, theme));
    }
    let s = state.summary(state.drawer?)?;
    Some(details_drawer(s, theme))
}

fn details_drawer(s: &Summary, theme: Theme) -> Element<'_, Message> {
    let a = &s.account;
    let id = s.id();
    let name = a.display_title().to_string();
    let opened = a.opened_on.map(|d| d.to_string()).unwrap_or_else(|| "—".into());
    let movement = s.net() - a.opening_balance;
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
        Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
    ];
    actions.push(if a.is_active {
        Action::new("Archive", ButtonKind::Outline, Message::SetActive(id, false))
    } else {
        Action::new("Restore", ButtonKind::Outline, Message::SetActive(id, true))
    });
    actions.push(Action::new("Delete", ButtonKind::Destructive, Message::AskDelete(vec![id])));
    record_drawer::details(record_drawer::Details {
        theme,
        title: "Bank Account Details".into(),
        initials: crate::backend::accounting::parties::initials(&name),
        name,
        subtitle: format!("Bank Account · {}", display_id(id)),
        aside: vec![(icons::CALENDAR, a.bank_name.clone()), (icons::FILE_PLAIN, a.account_kind.clone())],
        info_title: "Bank Account Info".into(),
        info: vec![
            ("Bank".into(), a.bank_name.clone()),
            ("Type".into(), a.account_kind.clone()),
            ("Account number".into(), mask(&a.account_number)),
            ("Branch".into(), a.branch.clone()),
            ("Opened".into(), opened),
            ("Balance".into(), money(&s.net().to_string())),
            ("Opening balance".into(), money(&a.opening_balance.to_string())),
            ("Movement".into(), money(&movement.to_string())),
            ("Currency".into(), a.currency_code.clone()),
        ],
        status: Some(if a.is_active { ("Active".into(), BadgeTone::Positive) } else { ("Archived".into(), BadgeTone::Neutral) }),
        tabs: Vec::new(),
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseDrawer),
        on_next: Message::CloseDrawer,
        tiles: Vec::<Tile>::new(),
        actions,
        on_expand: Message::OpenPreview(id),
        on_close: Message::CloseDrawer,
    })
}

fn form_drawer<'a>(state: &'a State, form: &'a Form, theme: Theme) -> Element<'a, Message> {
    let text_field = |label: &str, value: &str, wide: bool, required: bool, which: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Text,
        wide,
        required,
        on_input: Box::new(move |v| Message::FormField(which, v)),
    };
    let select = |label: &str, value: &str, options: Vec<String>, which: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Select(options),
        wide: false,
        required: false,
        on_input: Box::new(move |v| Message::FormField(which, v)),
    };
    let banks = dropdown::options_with(PAKISTANI_BANKS.iter().copied(), &form.bank);
    let name = form.title.trim();
    let adding = form.id.is_none();
    let mut fields = vec![
        select("Bank Name", &form.bank, banks, FormField::Bank),
        select("Account Type", &form.kind, ACCOUNT_KINDS.iter().map(|k| k.to_string()).collect(), FormField::Kind),
        text_field("Account Title", &form.title, true, true, FormField::Title),
        text_field("Account Number", &form.number, false, false, FormField::Number),
        text_field("Branch", &form.branch, false, false, FormField::Branch),
        select("Status", &form.status, vec!["Active".into(), "Archived".into()], FormField::Status),
    ];
    let ledger_label = state.gl_accounts.iter().find(|c| Some(c.id) == form.ledger).map(|c| c.label.clone()).unwrap_or_default();
    let choices = state.gl_accounts.clone();
    fields.push(Field {
        label: "Ledger Account".into(),
        value: ledger_label,
        kind: FieldKind::Select(choices.iter().map(|c| c.label.clone()).collect()),
        wide: true,
        required: true,
        on_input: Box::new(move |label| {
            Message::FormLedger(choices.iter().find(|c| c.label == label).cloned().unwrap_or(Choice { id: 0, label }))
        }),
    });
    record_drawer::form(record_drawer::Form {
        theme,
        title: if adding { "Add Bank Account" } else { "Edit Bank Account" }.into(),
        initials: if name.is_empty() { "+".into() } else { crate::backend::accounting::parties::initials(name) },
        name: if name.is_empty() { if adding { "New bank account".into() } else { "Edit bank account".into() } } else { name.to_string() },
        subtitle: form.id.map(display_id).unwrap_or_else(|| "New bank account".into()),
        section_title: "Account Info".into(),
        fields,
        tabs: FORM_TABS.iter().map(|t| t.to_string()).collect(),
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseForm),
        on_next: Message::CloseForm,
        tab_fields: vec![
            text_field("Opening Balance", &form.opening, false, false, FormField::Opening),
            text_field("Date Opened", &form.opened, false, false, FormField::Opened),
        ],
        errors: form.errors.clone(),
        actions: vec![
            Action::new("Cancel", ButtonKind::Outline, Message::CloseForm),
            Action::new(if adding { "Save Bank Account" } else { "Save Changes" }, ButtonKind::Primary, Message::Save),
        ],
        on_close: Message::CloseForm,
    })
}

// -- preview -----------------------------------------------------------------

fn balance_text(net: Decimal) -> String {
    if net.is_zero() {
        "Nil".into()
    } else {
        format!("{} {}", money(&net.abs().to_string()), if net > Decimal::ZERO { "Dr" } else { "Cr" })
    }
}

fn preview_page<'a>(state: &'a State, s: &'a Summary, theme: Theme) -> Element<'a, Message> {
    let a = &s.account;
    let id = s.id();
    let name = a.display_title().to_string();
    let net = s.net();
    let (dr, cr) = (s.debit_total(), s.credit_total());
    let movement = net - a.opening_balance;
    let tab = state.preview_tab.min(PREVIEW_TABS.len() - 1);
    let tabs: Vec<(String, usize)> = [0, s.ledger.entries.len(), 0, 2, state.trial_balance.len(), s.ledger.entries.len()]
        .iter()
        .enumerate()
        .map(|(i, n)| (PREVIEW_TABS[i].to_string(), *n))
        .collect();
    let content: Element<'a, Message> = match tab {
        0 => record_preview::tasks(theme, Vec::new(), "Nothing is pending."),
        1 => record_preview::table(
            theme,
            &[("Reference", false), ("Description", false), ("Date", false), ("Debit", true), ("Credit", true), ("Balance", true)],
            s.ledger
                .entries
                .iter()
                .rev()
                .map(|e| vec![e.reference.clone(), format!("{} · {}", e.kind, e.description), e.date.to_string(), e.debit.round_dp(0).to_string(), e.credit.round_dp(0).to_string(), e.running_balance.round_dp(0).to_string()])
                .collect(),
            "No documents in this period.",
        ),
        2 => record_preview::tasks(theme, Vec::new(), "Nothing is pending."),
        3 => record_preview::info_cards(
            theme,
            vec![
                InfoCard { title: "Opening balance".into(), key: "Opening".into(), value: money(&a.opening_balance.to_string()), bad: false },
                InfoCard { title: "Movement".into(), key: "Since opening".into(), value: money(&movement.to_string()), bad: net < a.opening_balance },
            ],
            "",
        ),
        4 => record_preview::table(
            theme,
            &[("Code", false), ("Account", false), ("Debit", true), ("Credit", true)],
            state
                .trial_balance
                .iter()
                .map(|l| vec![l.account_code.clone(), l.account_name.clone(), if l.debit.is_zero() { "–".into() } else { l.debit.round_dp(0).to_string() }, if l.credit.is_zero() { "–".into() } else { l.credit.round_dp(0).to_string() }])
                .collect(),
            "No accounts yet.",
        ),
        _ => {
            let side = |debit: bool| -> Vec<(String, String, String)> {
                s.ledger
                    .entries
                    .iter()
                    .filter(|e| if debit { e.debit > Decimal::ZERO } else { e.credit > Decimal::ZERO })
                    .map(|e| (e.date.to_string(), e.reference.clone(), (if debit { e.debit } else { e.credit }).round_dp(0).to_string()))
                    .collect()
            };
            record_preview::t_account(
                theme,
                TAccount {
                    title: a.bank_name.clone(),
                    left: side(true),
                    right: side(false),
                    total: dr.round_dp(0).to_string(),
                    balance: balance_text(dr - cr),
                    bad: dr > cr,
                },
            )
        }
    };
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: crate::backend::accounting::parties::initials(&name),
        name: name.clone(),
        line1: format!("{} · {}", a.bank_name, a.account_kind),
        line2: if a.account_number.is_empty() { "—".into() } else { a.account_number.clone() },
        line3: if a.branch.is_empty() { "—".into() } else { a.branch.clone() },
        chips: vec![("Documents".into(), s.ledger.entries.len()), ("Open".into(), 0), ("Tasks".into(), 0)],
        key1: ("Opened".into(), a.opened_on.map(|d| d.to_string()).unwrap_or_else(|| "—".into())),
        key2: ("Opening Balance".into(), money(&a.opening_balance.to_string())),
        risk: vec![
            ("Balance".into(), if net < Decimal::ZERO { "Overdrawn" } else { "Positive" }.into(), if net < Decimal::ZERO { BadgeTone::Negative } else { BadgeTone::Positive }),
            ("Status".into(), if a.is_active { "Active" } else { "Archived" }.into(), if a.is_active { BadgeTone::Positive } else { BadgeTone::Neutral }),
        ],
        card_title: a.bank_name.clone(),
        card_sub: display_id(id),
        card_values: vec![
            ("Debit".into(), money(&dr.to_string()), Tone::Bad),
            ("Credit".into(), money(&cr.to_string()), Tone::Plain),
            ("Balance".into(), balance_text(dr - cr), if dr > cr { Tone::Bad } else { Tone::Plain }),
        ],
        on_copy: Message::Copy(a.account_number.clone()),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
            Action::new("New Payment", ButtonKind::Primary, Message::OpenDocument),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![("Open details".into(), Message::Open(id))],
        tabs,
        active_tab: tab,
        on_tab: Box::new(Message::PreviewTab),
        content,
    });
    let _ = Editor::default;
    scrollable(
        container(column![list_page::title_block_owned(theme, "Bank Account Preview".to_string(), name), preview].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::accounting::chart_of_accounts::Account;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx_with_gl() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone()).create_company(&Company::new("Acme", "PKR")).unwrap().id.unwrap();
        AccountingRepository::new(db.clone())
            .create_account(&Account::new(company_id, "1020", "Bank - Main", AccountType::Asset))
            .unwrap();
        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: std::env::temp_dir().join(format!("memonbooks_bank_view_test_{:?}", std::thread::current().id())),
            uploads_dir: PathBuf::from("."),
        }
    }

    fn add(state: &mut State, ctx: &Ctx, title: &str, number: &str) {
        update(state, Message::OpenForm(None), ctx);
        update(state, Message::FormField(FormField::Title, title.into()), ctx);
        update(state, Message::FormField(FormField::Number, number.into()), ctx);
        update(state, Message::Save, ctx);
    }

    #[test]
    fn numbers_are_masked_like_the_artifact() {
        assert_eq!(mask("0101123456789801"), "0101 **** **** 9801");
        assert_eq!(mask("12345"), "**** 2345");
        assert_eq!(mask(""), "—");
        assert_eq!(display_id(2), "BA-002");
    }

    #[test]
    fn a_title_is_required_and_unique_and_a_cash_account_needs_no_number() {
        let ctx = ctx_with_gl();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::FormField(FormField::Opening, "abc".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        let errors = state.form.as_ref().unwrap().errors.clone();
        assert!(errors.contains(&"Account Title is required.".to_string()));
        assert!(errors.contains(&"Opening Balance must be a number.".to_string()));
        update(&mut state, Message::CloseForm, &ctx);
        add(&mut state, &ctx, "Cash in Hand", "");
        assert_eq!(state.accounts.len(), 1);
        assert_eq!(state.accounts[0].account.account_kind, "Current");
        add(&mut state, &ctx, "cash in hand", "");
        assert_eq!(state.accounts.len(), 1);
        assert!(state.form.as_ref().unwrap().errors.iter().any(|e| e.contains("already exists")));
    }

    #[test]
    fn the_switch_archives_and_restores_and_the_tabs_filter_the_cards() {
        let ctx = ctx_with_gl();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Main", "0101-1");
        let id = state.accounts[0].id();
        update(&mut state, Message::SetActive(id, false), &ctx);
        assert!(!state.accounts[0].account.is_active);
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert!(filtered(&state).is_empty());
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::SearchChanged("0101".into()), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::SetActive(id, true), &ctx);
        assert!(state.accounts[0].account.is_active);
    }

    #[test]
    fn the_opening_balance_shows_in_the_balance_and_on_the_debit_side() {
        let ctx = ctx_with_gl();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::FormField(FormField::Title, "Main".into()), &ctx);
        update(&mut state, Message::FormField(FormField::Opening, "1500".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        let s = &state.accounts[0];
        assert_eq!(s.net(), rust_decimal_macros::dec!(1500));
        assert_eq!(s.debit_total(), rust_decimal_macros::dec!(1500));
    }

    #[test]
    fn exporting_deleting_and_every_view_state_work() {
        let ctx = ctx_with_gl();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Main", "0101");
        update(&mut state, Message::ExportCsv, &ctx);
        let text = std::fs::read_to_string(ctx.export_dir.join("bank_accounts_export.csv")).unwrap();
        assert!(text.starts_with("ID,Bank Name,Account Title,Type,Account Number,Branch,Opening Balance,Current Balance,Status,Opened"));
        let id = state.accounts[0].id();
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&State::default(), theme);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::Open(id), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::OpenForm(Some(id)), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::OpenPreview(id), &ctx);
            for tab in 0..PREVIEW_TABS.len() {
                update(&mut state, Message::PreviewTab(tab), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::ClosePreview, &ctx);
        }
        update(&mut state, Message::AskDelete(vec![id]), &ctx);
        assert!(overlay(&state, Theme::Dark).is_some());
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert!(state.accounts.is_empty());
    }
}
