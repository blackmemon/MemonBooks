//! Chart of Accounts (artifact `coaTreePage`, `ML.coa`): the shared toolbar
//! (type filter, Expand all, Collapse all) over a tree table of type, group
//! and account rows with rolled-up balances; an account opens the record
//! drawer; Add and Edit use the form drawer; the drawer's arrow opens the
//! full-page preview with the account's ledger.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{NaiveDate, Utc};
use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Background, Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::accounting_rules::{AccountType, NormalBalance};
use crate::backend::accounting::chart_of_accounts::{sub_group, sub_groups, type_heading, Account, STATUS_ACTIVE, STATUS_INACTIVE};
use crate::backend::accounting::general_ledger::GeneralLedgerEntry;
use crate::backend::accounting::trial_balance::TrialBalanceLine;
use crate::backend::core::validation::Validate;
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::database::exports::csv;
use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::record_drawer::{self, Action, Field, FieldKind, Kind as ButtonKind};
use crate::frontend::components::record_preview::{self, InfoCard, TAccount, Tone};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::{
    button as button_style, checkbox as checkbox_style, confirmation, fonts, icons, labels, list_page, panels, spacing, states,
    typography,
};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

const PREVIEW_TABS: [&str; 6] = ["Open Tasks", "Documents", "Unposted Entries", "Balance", "Trial Balance", "T-Account"];
const TYPES: [AccountType; 5] = [AccountType::Asset, AccountType::Liability, AccountType::Equity, AccountType::Revenue, AccountType::Expense];
const TYPE_ALL: &str = "All types";
/// The width of a type icon box (`.ctic`).
const ICON_BOX: f32 = 26.0;
/// How far each level of the tree is indented (`ind: lvl*24`).
const INDENT: f32 = 24.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    pub id: Option<i64>,
    pub code: String,
    pub kind: String,
    pub name: String,
    pub status: String,
    pub opening: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Code,
    Kind,
    Name,
    Status,
    Opening,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    accounts: Vec<Account>,
    /// `(debit, credit)` of each account in the trial balance, opening balance included.
    moves: HashMap<i64, (Decimal, Decimal)>,
    today: Option<NaiveDate>,
    search: String,
    type_filter: String,
    status_filter: StatusFilter,
    /// Keys of the folded rows (`Asset`, `Asset/Current Assets`).
    collapsed: HashSet<String>,
    selected: HashSet<i64>,
    drawer: Option<i64>,
    form: Option<Form>,
    preview: Option<i64>,
    preview_tab: usize,
    preview_menu: bool,
    trial_balance: Vec<TrialBalanceLine>,
    ledger: Vec<GeneralLedgerEntry>,
    confirm_delete: Vec<i64>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Toggle(String),
    ExpandAll,
    CollapseAll,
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
    Save,
    SetActive(i64, bool),
    AskDelete(Vec<i64>),
    CancelDelete,
    ConfirmDelete,
    Selected(Vec<i64>, bool),
    BulkArchive,
    BulkRestore,
    ExportCsv,
    SearchChanged(String),
    TypeFilterChanged(String),
    StatusFilterChanged(StatusFilter),
    ResetAll,
    /// "New Journal": a new journal voucher.
    OpenDocument,
}

impl State {
    fn today(&self) -> NaiveDate {
        self.today.unwrap_or_else(|| Utc::now().date_naive())
    }

    fn account(&self, id: i64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == Some(id))
    }

    /// What an account stands at, on its normal side. The trial balance
    /// already counts the opening balance, so this is its figure as it is.
    fn balance(&self, a: &Account) -> Decimal {
        match a.id.and_then(|id| self.moves.get(&id)) {
            Some((dr, cr)) => match a.account_type.normal_balance() {
                NormalBalance::Debit => dr - cr,
                NormalBalance::Credit => cr - dr,
            },
            None => a.opening_balance,
        }
    }

    /// What the postings moved an account by (artifact `Movement`).
    fn movement(&self, a: &Account) -> Decimal {
        self.balance(a) - a.opening_balance
    }

    /// The debit and credit totals, opening balance included (the preview's
    /// ledger balance card).
    fn sides(&self, a: &Account) -> (Decimal, Decimal) {
        a.id.and_then(|id| self.moves.get(&id)).copied().unwrap_or_default()
    }

    /// The first account's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.accounts.first().and_then(|a| a.id)
    }
}

fn normal_text(a: &Account) -> &'static str {
    match a.account_type.normal_balance() {
        NormalBalance::Debit => "Debit",
        NormalBalance::Credit => "Credit",
    }
}

fn type_text(t: AccountType) -> String {
    let s = t.as_str();
    format!("{}{}", s[..1].to_uppercase(), &s[1..])
}

fn is_active(a: &Account) -> bool {
    a.status == STATUS_ACTIVE
}

pub fn load(ctx: &Ctx) -> State {
    let repo = AccountingRepository::new(ctx.db.clone());
    let mut state = State { today: Some(Utc::now().date_naive()), type_filter: TYPE_ALL.into(), ..State::default() };
    reload(&mut state, &repo, ctx);
    state
}

fn reload(state: &mut State, repo: &AccountingRepository, ctx: &Ctx) {
    match repo.list_accounts_for_company(ctx.company_id) {
        Ok(mut accounts) => {
            accounts.sort_by(|a, b| a.account_code.cmp(&b.account_code));
            state.accounts = accounts;
        }
        Err(err) => state.error = Some(err.to_string()),
    }
    let tb = repo.trial_balance_as_of(ctx.company_id, state.today()).map(|t| t.lines).unwrap_or_default();
    state.moves = tb.iter().map(|l| (l.account_id, (l.debit, l.credit))).collect();
    state.trial_balance = tb;
}

fn form_of(state: &State, id: Option<i64>) -> Form {
    match id.and_then(|id| state.account(id)) {
        Some(a) => Form {
            id: a.id,
            code: a.account_code.clone(),
            kind: type_text(a.account_type),
            name: a.account_name.clone(),
            status: a.status.clone(),
            opening: a.opening_balance.normalize().to_string(),
            errors: Vec::new(),
        },
        None => Form { kind: type_text(AccountType::Asset), status: STATUS_ACTIVE.into(), opening: "0".into(), ..Form::default() },
    }
}

fn parse_type(label: &str) -> Option<AccountType> {
    TYPES.into_iter().find(|t| type_text(*t).eq_ignore_ascii_case(label.trim()))
}

/// Checks the form and builds the account it describes (artifact rules: a
/// code and a name are required and unique, the type is one of the five).
fn account_from(form: &Form, existing: &[Account], company_id: i64) -> Result<Account, Vec<String>> {
    let mut errors = Vec::new();
    let code = form.code.trim();
    let name = form.name.trim();
    if code.is_empty() {
        errors.push("Account Code is required.".to_string());
    } else if existing.iter().any(|a| a.id != form.id && a.account_code.trim().eq_ignore_ascii_case(code)) {
        errors.push("An account with this code already exists.".to_string());
    }
    if name.is_empty() {
        errors.push("Account Name is required.".to_string());
    } else if existing.iter().any(|a| a.id != form.id && a.account_name.trim().eq_ignore_ascii_case(name)) {
        errors.push("An account with this name already exists.".to_string());
    }
    let opening = match form.opening.trim() {
        "" => Decimal::ZERO,
        v => v.parse::<Decimal>().unwrap_or_else(|_| {
            errors.push("Opening Balance must be a number.".to_string());
            Decimal::ZERO
        }),
    };
    let Some(kind) = parse_type(&form.kind) else {
        errors.push("Choose an account type.".to_string());
        return Err(errors);
    };
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut account = existing
        .iter()
        .find(|a| a.id.is_some() && a.id == form.id)
        .cloned()
        .unwrap_or_else(|| Account::new(company_id, code, name, kind));
    account.account_code = code.to_string();
    account.account_name = name.to_string();
    account.account_type = kind;
    account.opening_balance = opening;
    account.status = if form.status == STATUS_INACTIVE { STATUS_INACTIVE } else { STATUS_ACTIVE }.to_string();
    account.validate().map_err(|e| vec![e.to_string()])?;
    Ok(account)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    let repo = AccountingRepository::new(ctx.db.clone());
    match message {
        Message::Toggle(key) => {
            if !state.collapsed.remove(&key) {
                state.collapsed.insert(key);
            }
        }
        Message::ExpandAll => state.collapsed.clear(),
        Message::CollapseAll => {
            for t in TYPES {
                state.collapsed.insert(group_key(t, None));
                for g in sub_groups(t) {
                    state.collapsed.insert(group_key(t, Some(g)));
                }
            }
        }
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
            state.ledger = repo.general_ledger_for_account(id, Decimal::ZERO, state.today()).unwrap_or_default();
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
                    FormField::Code => form.code = value,
                    FormField::Kind => form.kind = value,
                    FormField::Name => form.name = value,
                    FormField::Status => form.status = value,
                    FormField::Opening => form.opening = value,
                }
            }
        }
        Message::Save => save(state, &repo, ctx),
        Message::SetActive(id, active) => {
            state.selected = HashSet::from([id]);
            set_selected_active(state, &repo, ctx, active);
            state.selected.clear();
        }
        Message::AskDelete(ids) => {
            state.drawer = None;
            state.confirm_delete = ids;
        }
        Message::CancelDelete => state.confirm_delete.clear(),
        Message::ConfirmDelete => delete(state, &repo, ctx),
        Message::Selected(ids, on) => {
            for id in ids {
                if on {
                    state.selected.insert(id);
                } else {
                    state.selected.remove(&id);
                }
            }
        }
        Message::BulkArchive => set_selected_active(state, &repo, ctx, false),
        Message::BulkRestore => set_selected_active(state, &repo, ctx, true),
        Message::ExportCsv => export_csv(state, ctx),
        Message::SearchChanged(value) => state.search = value,
        Message::TypeFilterChanged(value) => state.type_filter = value,
        Message::StatusFilterChanged(filter) => state.status_filter = filter,
        Message::ResetAll => {
            state.search.clear();
            state.type_filter = TYPE_ALL.into();
            state.status_filter = StatusFilter::All;
        }
    }
}

fn save(state: &mut State, repo: &AccountingRepository, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let account = match account_from(&form, &state.accounts, ctx.company_id) {
        Ok(account) => account,
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
            return;
        }
    };
    let result = match account.id {
        Some(_) => repo.update_account(&account),
        None => repo.create_account(&account).map(|_| ()),
    };
    match result {
        Ok(()) => {
            state.message = Some(if form.id.is_some() { "Saved changes." } else { "Account added." }.into());
            state.form = None;
            reload(state, repo, ctx);
        }
        Err(err) => {
            if let Some(f) = &mut state.form {
                f.errors = vec![err.to_string()];
            }
        }
    }
}

fn delete(state: &mut State, repo: &AccountingRepository, ctx: &Ctx) {
    let (mut deleted, mut failures) = (0, Vec::new());
    for id in std::mem::take(&mut state.confirm_delete) {
        let name = state.account(id).map(|a| a.account_name.clone()).unwrap_or_default();
        match repo.delete_account(id) {
            Ok(()) => deleted += 1,
            Err(_) => failures.push(format!("{name}: it still has a balance or entries")),
        }
        state.selected.remove(&id);
    }
    reload(state, repo, ctx);
    if failures.is_empty() {
        state.message = Some(format!("Deleted {deleted} account(s)."));
    } else {
        state.error = Some(format!("Deleted {deleted}; {}", failures.join("; ")));
    }
}

fn set_selected_active(state: &mut State, repo: &AccountingRepository, ctx: &Ctx, active: bool) {
    state.message = None;
    state.error = None;
    let mut changed = 0;
    for id in state.selected.clone() {
        let Some(a) = state.account(id) else { continue };
        if is_active(a) == active {
            continue;
        }
        let mut account = a.clone();
        account.status = if active { STATUS_ACTIVE } else { STATUS_INACTIVE }.to_string();
        match repo.update_account(&account) {
            Ok(()) => changed += 1,
            Err(err) => state.error = Some(err.to_string()),
        }
    }
    reload(state, repo, ctx);
    if state.error.is_none() {
        state.message = Some(format!("{} {changed} account(s).", if active { "Set Active:" } else { "Set Inactive:" }));
    }
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    let chosen: Vec<&Account> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.accounts.iter().filter(|a| a.id.is_some_and(|id| state.selected.contains(&id))).collect()
    };
    let headers = ["Code", "Name", "Type", "Normal Balance", "Current Balance", "Status"];
    let rows: Vec<Vec<String>> = chosen
        .iter()
        .map(|a| vec![a.account_code.clone(), a.account_name.clone(), type_text(a.account_type), normal_text(a).to_string(), state.balance(a).to_string(), a.status.clone()])
        .collect();
    let path = ctx.export_path("chart_of_accounts_export.csv");
    match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} account(s) to {}", rows.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

/// The accounts passing the tab, the type filter and the search.
fn filtered(state: &State) -> Vec<&Account> {
    let query = state.search.trim().to_lowercase();
    state
        .accounts
        .iter()
        .filter(|a| state.status_filter.matches(is_active(a)))
        .filter(|a| state.type_filter == TYPE_ALL || type_text(a.account_type) == state.type_filter)
        .filter(|a| {
            query.is_empty()
                || [a.account_code.clone(), a.account_name.clone(), type_text(a.account_type), normal_text(a).to_string()]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
        })
        .collect()
}

fn group_key(t: AccountType, group: Option<&str>) -> String {
    match group {
        Some(g) => format!("{}/{g}", t.as_str()),
        None => t.as_str().to_string(),
    }
}

const TITLE: &str = "Chart of Accounts";
const SUBTITLE: &str = "The accounts your books are kept in.";

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(id) = state.preview {
        if let Some(a) = state.account(id) {
            return preview_page(state, a, theme);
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

/// `.ctic`: the letter box of a row, tinted by type.
fn letter_box<'a, M: 'a>(theme: Theme, letter: String, tone: usize) -> Element<'a, M> {
    container(text(letter).size(typography::caption()).font(fonts::SEMIBOLD).color(theme.series(tone)))
        .center_x(Length::Fixed(ICON_BOX))
        .center_y(Length::Fixed(ICON_BOX))
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(Background::Color(theme.series(tone).scale_alpha(0.18))),
            border: iced::Border { radius: states::RADIUS_MD.into(), ..iced::Border::default() },
            ..Default::default()
        })
        .into()
}

fn type_tone(t: AccountType) -> usize {
    TYPES.iter().position(|x| *x == t).unwrap_or(0)
}

/// One row of the tree: its box, an optional fold arrow, the icon and name,
/// and the five fixed columns.
#[allow(clippy::too_many_arguments)]
fn tree_row<'a>(
    theme: Theme,
    level: usize,
    fold: Option<(String, bool)>,
    letter: String,
    tone: usize,
    name: String,
    strong: bool,
    cells: [Element<'a, Message>; 5],
    checked: bool,
    on_check: Message,
    on_open: Option<Message>,
) -> Element<'a, Message> {
    let [kind, code, normal, balance, status] = cells;
    let chevron: Element<'a, Message> = match &fold {
        Some((key, closed)) => button(icons::icon(if *closed { icons::CHEVRON_RIGHT } else { icons::CARET_DOWN }).size(typography::label()).color(theme.neutral_front()))
            .padding(spacing::SPACE_2)
            .style(button_style::plain(theme))
            .on_press(Message::Toggle(key.clone()))
            .into(),
        None => Space::with_width(Length::Fixed(spacing::SPACE_20)).into(),
    };
    let label = text(name).size(typography::label()).font(if strong { fonts::SEMIBOLD } else { fonts::DEFAULT }).color(theme.text_primary());
    let name_cell: Element<'a, Message> = row![
        Space::with_width(Length::Fixed(INDENT * level as f32)),
        chevron,
        letter_box(theme, letter, tone),
        label,
    ]
    .spacing(spacing::SPACE_8)
    .align_y(Alignment::Center)
    .into();
    let line = row![
        checkbox_style::select_box(
            theme,
            if checked { checkbox_style::CheckState::Checked } else { checkbox_style::CheckState::Unchecked },
            on_check,
        ),
        container(name_cell).width(Length::FillPortion(5)),
        container(kind).width(Length::FillPortion(2)),
        container(code).width(Length::FillPortion(2)),
        container(normal).width(Length::FillPortion(2)),
        container(balance).width(Length::FillPortion(3)).align_x(iced::alignment::Horizontal::Right),
        container(status).width(Length::FillPortion(2)).padding([0.0, spacing::SPACE_8]),
    ]
    .spacing(spacing::MD)
    .align_y(Alignment::Center);
    let body = container(line).padding([0.0, spacing::MD]).height(Length::Fixed(spacing::grown(ROW_HEIGHT))).center_y(Length::Fixed(spacing::grown(ROW_HEIGHT)));
    match on_open {
        Some(msg) => button(body).padding(0).width(Length::Fill).style(crate::frontend::components::table::row_with_selection(theme, false, checked)).on_press(msg).into(),
        None => body.width(Length::Fill).into(),
    }
}

/// `.tb` rows of the tree are 48 px.
const ROW_HEIGHT: f32 = 48.0;

fn muted_text<'a>(theme: Theme, value: impl Into<String>) -> Element<'a, Message> {
    text(value.into()).size(typography::label()).color(theme.text_primary()).into()
}

fn list(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let active = state.accounts.iter().filter(|a| is_active(a)).count();
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.accounts.len())),
            ("Active".into(), Some(active)),
            ("Inactive".into(), Some(state.accounts.len() - active)),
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
        search_placeholder: "Search chart of accounts...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ResetAll,
        on_export: Message::ExportCsv,
        add_label: "Add Account",
        on_add: Message::OpenForm(None),
        columns_button: false,
        after_search: Some(container(crate::frontend::components::dropdown::form_select(
            theme,
            std::iter::once(TYPE_ALL.to_string()).chain(TYPES.iter().map(|t| type_text(*t))).collect::<Vec<String>>(),
            Some(state.type_filter.clone()),
            Message::TypeFilterChanged,
        ))
        .width(Length::Fixed(spacing::SEARCH_WIDTH * 0.6))
        .into()),
        leading_tools: vec![
            list_page::tool_button(theme, "Expand all", Message::ExpandAll),
            list_page::tool_button(theme, "Collapse all", Message::CollapseAll),
        ],
    });
    let toolbar = bar;

    // The tree: type > group > account, folded rows hide what is under them.
    let searching = !state.search.trim().is_empty();
    let mut rows = column![].spacing(0);
    let mut first = true;
    let by_type: BTreeMap<usize, Vec<&Account>> = found.iter().fold(BTreeMap::new(), |mut m, a| {
        m.entry(type_tone(a.account_type)).or_default().push(*a);
        m
    });
    let divider = || -> Element<'_, Message> { crate::frontend::components::table::divider_line_full(theme) };
    for (tone, of_type) in &by_type {
        let t = TYPES[*tone];
        let ids: Vec<i64> = of_type.iter().filter_map(|a| a.id).collect();
        let total: Decimal = of_type.iter().map(|a| nat(state, a)).sum();
        let key = group_key(t, None);
        let closed = !searching && state.collapsed.contains(&key);
        if !first {
            rows = rows.push(divider());
        }
        first = false;
        rows = rows.push(tree_row(
            theme,
            0,
            Some((key, closed)),
            type_heading(t)[..1].to_string(),
            *tone,
            type_heading(t).to_string(),
            true,
            group_cells(theme, of_type.len(), total),
            ids.iter().all(|i| state.selected.contains(i)),
            Message::Selected(ids.clone(), !ids.iter().all(|i| state.selected.contains(i))),
            None,
        ));
        if closed {
            continue;
        }
        for g in sub_groups(t) {
            let members: Vec<&Account> = of_type.iter().copied().filter(|a| sub_group(t, &a.account_code) == *g).collect();
            if members.is_empty() {
                continue;
            }
            let gids: Vec<i64> = members.iter().filter_map(|a| a.id).collect();
            let gkey = group_key(t, Some(g));
            let gclosed = !searching && state.collapsed.contains(&gkey);
            let gtotal: Decimal = members.iter().map(|a| nat(state, a)).sum();
            rows = rows.push(divider());
            rows = rows.push(tree_row(
                theme,
                1,
                Some((gkey, gclosed)),
                g[..1].to_string(),
                *tone,
                g.to_string(),
                true,
                group_cells(theme, members.len(), gtotal),
                gids.iter().all(|i| state.selected.contains(i)),
                Message::Selected(gids.clone(), !gids.iter().all(|i| state.selected.contains(i))),
                None,
            ));
            if gclosed {
                continue;
            }
            for a in members {
                let id = a.id.unwrap_or_default();
                let bal = state.balance(a);
                rows = rows.push(divider());
                rows = rows.push(tree_row(
                    theme,
                    2,
                    None,
                    a.account_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                    *tone,
                    a.account_name.clone(),
                    false,
                    [
                        muted_text(theme, type_text(a.account_type)),
                        muted_text(theme, a.account_code.clone()),
                        muted_text(theme, normal_text(a)),
                        text(money(&bal.to_string())).size(typography::label()).color(if bal < Decimal::ZERO { theme.negative_front() } else { theme.text_primary() }).into(),
                        if is_active(a) { badges::status_pill(theme, "Active", BadgeTone::Positive) } else { badges::status_pill(theme, "Inactive", BadgeTone::Neutral) },
                    ],
                    state.selected.contains(&id),
                    Message::Selected(vec![id], !state.selected.contains(&id)),
                    Some(Message::Open(id)),
                ));
            }
        }
    }
    if found.is_empty() {
        rows = rows.push(container(labels::muted(theme, "No accounts match.", typography::label())).padding(spacing::SPACE_16));
    }
    let header = container(
        row![
            Space::with_width(Length::Fixed(spacing::SPACE_20)),
            container(labels::muted(theme, "Account", typography::caption())).width(Length::FillPortion(5)),
            container(labels::muted(theme, "Type", typography::caption())).width(Length::FillPortion(2)),
            container(labels::muted(theme, "Code", typography::caption())).width(Length::FillPortion(2)),
            container(labels::muted(theme, "Normal Balance", typography::caption())).width(Length::FillPortion(2)),
            container(labels::muted(theme, "Balance", typography::caption())).width(Length::FillPortion(3)).align_x(iced::alignment::Horizontal::Right),
            container(labels::muted(theme, "Status", typography::caption())).width(Length::FillPortion(2)).padding([0.0, spacing::SPACE_8]),
        ]
        .spacing(spacing::MD)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_10, spacing::MD]);
    let footer = container(labels::muted(theme, format!("{} accounts", found.len()), typography::caption())).padding([spacing::SPACE_12, spacing::SPACE_20]);
    let card = list_page::card(theme, column![header, crate::frontend::components::table::divider_line_full(theme), rows].into(), footer.into());

    let mut content = column![toolbar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
        content = content.push(
            row![
                text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
                bulk("Set Inactive").style(button_style::neutral(theme)).on_press(Message::BulkArchive),
                bulk("Set Active").style(button_style::neutral(theme)).on_press(Message::BulkRestore),
                bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::AskDelete(state.selected.iter().copied().collect())),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center),
        );
    }
    content = content.push(card);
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

/// The balance shown against a heading: a debit-normal account counts as
/// is, a credit-normal one is turned over (artifact `nat`), so the rolled-up
/// figure is the net of debits.
fn nat(state: &State, a: &Account) -> Decimal {
    let b = state.balance(a);
    match a.account_type.normal_balance() {
        NormalBalance::Debit => b,
        NormalBalance::Credit => -b,
    }
}

fn group_cells<'a>(theme: Theme, count: usize, total: Decimal) -> [Element<'a, Message>; 5] {
    [
        container(text(format!("{count} {}", if count == 1 { "account" } else { "accounts" })).size(typography::caption()).font(fonts::SEMIBOLD).color(theme.text_primary()))
            .padding([spacing::SPACE_2, spacing::SPACE_8])
            .style(badges::count(theme, false))
            .into(),
        Space::with_width(Length::Shrink).into(),
        Space::with_width(Length::Shrink).into(),
        text(money(&total.to_string())).size(typography::label()).color(theme.text_primary()).into(),
        Space::with_width(Length::Shrink).into(),
    ]
}

// -- drawers -----------------------------------------------------------------

pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.confirm_delete.is_empty() {
        let what = if state.confirm_delete.len() == 1 {
            state.account(state.confirm_delete[0]).map(|a| a.account_name.clone()).unwrap_or_default()
        } else {
            format!("{} accounts", state.confirm_delete.len())
        };
        return Some(confirmation::dialog(
            theme,
            "Please confirm",
            format!("Delete {what}? This cannot be undone."),
            "Yes, delete",
            true,
            Message::ConfirmDelete,
            Message::CancelDelete,
        ));
    }
    if let Some(form) = &state.form {
        return Some(form_drawer(form, theme));
    }
    let a = state.account(state.drawer?)?;
    Some(details_drawer(state, a, theme))
}

fn details_drawer<'a>(state: &'a State, a: &'a Account, theme: Theme) -> Element<'a, Message> {
    let id = a.id.unwrap_or_default();
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
        Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
    ];
    actions.push(if is_active(a) {
        Action::new("Set Inactive", ButtonKind::Outline, Message::SetActive(id, false))
    } else {
        Action::new("Set Active", ButtonKind::Outline, Message::SetActive(id, true))
    });
    actions.push(Action::new("Delete", ButtonKind::Destructive, Message::AskDelete(vec![id])));
    record_drawer::details(record_drawer::Details {
        theme,
        title: "Account Details".into(),
        initials: crate::backend::accounting::parties::initials(&a.account_name),
        name: a.account_name.clone(),
        subtitle: format!("Account · {}", a.account_code),
        aside: vec![(icons::CALENDAR, a.account_code.clone()), (icons::FILE_PLAIN, type_text(a.account_type))],
        info_title: "Account Info".into(),
        info: vec![
            ("Code".into(), a.account_code.clone()),
            ("Type".into(), type_text(a.account_type)),
            ("Normal balance".into(), normal_text(a).to_string()),
            ("Opening balance".into(), money(&a.opening_balance.to_string())),
            ("Current balance".into(), money(&state.balance(a).to_string())),
            ("Movement".into(), money(&state.movement(a).to_string())),
        ],
        status: Some(if is_active(a) { ("Active".into(), BadgeTone::Positive) } else { ("Inactive".into(), BadgeTone::Neutral) }),
        tabs: Vec::new(),
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseDrawer),
        on_next: Message::CloseDrawer,
        tiles: Vec::new(),
        actions,
        on_expand: Message::OpenPreview(id),
        on_close: Message::CloseDrawer,
    })
}

fn form_drawer(form: &Form, theme: Theme) -> Element<'_, Message> {
    let text_field = |label: &str, value: &str, which: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Text,
        wide: false,
        required: true,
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
    let name = form.name.trim();
    let adding = form.id.is_none();
    record_drawer::form(record_drawer::Form {
        theme,
        title: if adding { "Add Account" } else { "Edit Account" }.into(),
        initials: if name.is_empty() { "+".into() } else { crate::backend::accounting::parties::initials(name) },
        name: if name.is_empty() { if adding { "New account".into() } else { "Edit account".into() } } else { name.to_string() },
        subtitle: if form.code.is_empty() { "New account".into() } else { form.code.clone() },
        section_title: "Account Info".into(),
        fields: vec![
            text_field("Account Code", &form.code, FormField::Code),
            select("Account Type", &form.kind, TYPES.iter().map(|t| type_text(*t)).collect(), FormField::Kind),
            text_field("Account Name", &form.name, FormField::Name),
            select("Status", &form.status, vec![STATUS_ACTIVE.into(), STATUS_INACTIVE.into()], FormField::Status),
        ],
        tabs: vec!["Balance".to_string()],
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseForm),
        on_next: Message::CloseForm,
        tab_fields: vec![Field {
            label: "Opening Balance".into(),
            value: form.opening.clone(),
            kind: FieldKind::Text,
            wide: false,
            required: false,
            on_input: Box::new(|v| Message::FormField(FormField::Opening, v)),
        }],
        errors: form.errors.clone(),
        actions: vec![
            Action::new("Cancel", ButtonKind::Outline, Message::CloseForm),
            Action::new(if adding { "Save Account" } else { "Save Changes" }, ButtonKind::Primary, Message::Save),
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

fn preview_page<'a>(state: &'a State, a: &'a Account, theme: Theme) -> Element<'a, Message> {
    let id = a.id.unwrap_or_default();
    let (dr, cr) = state.sides(a);
    let bal = state.balance(a);
    let tab = state.preview_tab.min(PREVIEW_TABS.len() - 1);
    let tabs: Vec<(String, usize)> = [0, state.ledger.len(), 0, 2, state.trial_balance.len(), state.ledger.len()]
        .iter()
        .enumerate()
        .map(|(i, n)| (PREVIEW_TABS[i].to_string(), *n))
        .collect();
    let content: Element<'a, Message> = match tab {
        0 | 2 => record_preview::tasks(theme, Vec::new(), "Nothing is pending."),
        1 => record_preview::table(
            theme,
            &[("Date", false), ("Description", false), ("Debit", true), ("Credit", true), ("Balance", true)],
            state
                .ledger
                .iter()
                .rev()
                .map(|e| vec![e.transaction_date.to_string(), e.description.clone().unwrap_or_default(), e.debit.round_dp(0).to_string(), e.credit.round_dp(0).to_string(), e.running_balance.round_dp(0).to_string()])
                .collect(),
            "No documents in this period.",
        ),
        3 => record_preview::info_cards(
            theme,
            vec![
                InfoCard { title: "Opening balance".into(), key: "Opening".into(), value: money(&a.opening_balance.to_string()), bad: false },
                InfoCard { title: "Movement".into(), key: "Since opening".into(), value: money(&state.movement(a).to_string()), bad: bal < a.opening_balance },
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
                state
                    .ledger
                    .iter()
                    .filter(|e| if debit { e.debit > Decimal::ZERO } else { e.credit > Decimal::ZERO })
                    .map(|e| (e.transaction_date.to_string(), format!("TX-{}", e.transaction_id), (if debit { e.debit } else { e.credit }).round_dp(0).to_string()))
                    .collect()
            };
            record_preview::t_account(
                theme,
                TAccount { title: a.account_name.clone(), left: side(true), right: side(false), total: dr.round_dp(0).to_string(), balance: balance_text(dr - cr), bad: dr > cr },
            )
        }
    };
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: crate::backend::accounting::parties::initials(&a.account_name),
        name: a.account_name.clone(),
        line1: format!("{} · {} balance", type_text(a.account_type), normal_text(a)),
        line2: a.account_code.clone(),
        line3: format!("Status {}", a.status),
        chips: vec![("Documents".into(), state.ledger.len()), ("Open".into(), 0), ("Tasks".into(), 0)],
        key1: ("Opening Balance".into(), money(&a.opening_balance.to_string())),
        key2: ("Current Balance".into(), money(&bal.to_string())),
        risk: vec![
            ("Type".into(), type_text(a.account_type), BadgeTone::Positive),
            ("Status".into(), a.status.clone(), if is_active(a) { BadgeTone::Positive } else { BadgeTone::Neutral }),
        ],
        card_title: "Ledger Balance".into(),
        card_sub: a.account_code.clone(),
        card_values: vec![
            ("Debit".into(), money(&dr.to_string()), Tone::Bad),
            ("Credit".into(), money(&cr.to_string()), Tone::Plain),
            ("Balance".into(), balance_text(dr - cr), if dr > cr { Tone::Bad } else { Tone::Plain }),
        ],
        on_copy: Message::Copy(a.account_code.clone()),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
            Action::new("New Journal", ButtonKind::Primary, Message::OpenDocument),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![("Open details".into(), Message::Open(id))],
        tabs,
        active_tab: tab,
        on_tab: Box::new(Message::PreviewTab),
        content,
    });
    let _ = panels::card;
    scrollable(
        container(column![list_page::title_block_owned(theme, "Account Preview".to_string(), a.account_name.clone()), preview].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone()).create_company(&Company::new("Acme", "PKR")).unwrap().id.unwrap();
        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: std::env::temp_dir().join(format!("memonbooks_coa_view_test_{:?}", std::thread::current().id())),
            uploads_dir: PathBuf::from("."),
        }
    }

    fn add(state: &mut State, ctx: &Ctx, code: &str, kind: &str, name: &str) {
        update(state, Message::OpenForm(None), ctx);
        update(state, Message::FormField(FormField::Code, code.into()), ctx);
        update(state, Message::FormField(FormField::Kind, kind.into()), ctx);
        update(state, Message::FormField(FormField::Name, name.into()), ctx);
        update(state, Message::Save, ctx);
    }

    #[test]
    fn a_code_and_a_name_are_required_and_unique() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::Save, &ctx);
        let errors = state.form.as_ref().unwrap().errors.clone();
        assert!(errors.contains(&"Account Code is required.".to_string()));
        assert!(errors.contains(&"Account Name is required.".to_string()));
        update(&mut state, Message::CloseForm, &ctx);
        add(&mut state, &ctx, "1010", "Asset", "Cash in Hand");
        add(&mut state, &ctx, "1010", "Asset", "Other");
        assert_eq!(state.accounts.len(), 1);
        assert!(state.form.as_ref().unwrap().errors.iter().any(|e| e.contains("code already exists")));
        update(&mut state, Message::CloseForm, &ctx);
        add(&mut state, &ctx, "1011", "Asset", "cash in hand");
        assert!(state.form.as_ref().unwrap().errors.iter().any(|e| e.contains("name already exists")));
    }

    #[test]
    fn folding_a_type_hides_its_accounts_and_expand_all_shows_them_again() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "1010", "Asset", "Cash in Hand");
        add(&mut state, &ctx, "2100", "Liability", "Accounts Payable");
        update(&mut state, Message::CollapseAll, &ctx);
        assert!(state.collapsed.contains("asset") && state.collapsed.contains("asset/Current Assets"));
        update(&mut state, Message::ExpandAll, &ctx);
        assert!(state.collapsed.is_empty());
        update(&mut state, Message::Toggle("liability".into()), &ctx);
        assert!(state.collapsed.contains("liability"));
    }

    #[test]
    fn the_opening_balance_counts_in_every_balance_and_in_the_rolled_up_totals() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        for (f, v) in [(FormField::Code, "1010"), (FormField::Name, "Cash"), (FormField::Opening, "1200")] {
            update(&mut state, Message::FormField(f, v.into()), &ctx);
        }
        update(&mut state, Message::Save, &ctx);
        add(&mut state, &ctx, "2100", "Liability", "Payable");
        let payable_id = state.accounts[1].id.unwrap();
        update(&mut state, Message::OpenForm(Some(payable_id)), &ctx);
        update(&mut state, Message::FormField(FormField::Opening, "300".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        let state = load(&ctx);
        let (cash, payable) = (&state.accounts[0], &state.accounts[1]);
        assert_eq!(cash.opening_balance, rust_decimal_macros::dec!(1200));
        assert_eq!(state.balance(cash), rust_decimal_macros::dec!(1200));
        assert_eq!(state.movement(cash), Decimal::ZERO);
        assert_eq!(state.sides(cash), (rust_decimal_macros::dec!(1200), Decimal::ZERO), "an asset opens on the debit side");
        assert_eq!(state.sides(payable), (Decimal::ZERO, rust_decimal_macros::dec!(300)), "a liability on the credit side");
        assert_eq!(nat(&state, cash), rust_decimal_macros::dec!(1200));
        assert_eq!(nat(&state, payable), rust_decimal_macros::dec!(-300), "a credit balance rolls up as a negative");
    }

    #[test]
    fn the_type_filter_the_tabs_and_the_search_narrow_the_tree() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "1010", "Asset", "Cash in Hand");
        add(&mut state, &ctx, "2100", "Liability", "Accounts Payable");
        update(&mut state, Message::TypeFilterChanged("Liability".into()), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::SearchChanged("cash".into()), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::ResetAll, &ctx);
        let id = state.accounts[0].id.unwrap();
        update(&mut state, Message::SetActive(id, false), &ctx);
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert_eq!(filtered(&state).len(), 1);
    }

    #[test]
    fn balances_follow_the_normal_side_and_the_views_build_in_both_themes() {
        use crate::backend::transactions::transaction::Transaction;
        use crate::backend::transactions::transaction_lines::TransactionLine;
        use crate::backend::transactions::transaction_types::TransactionType;
        use crate::backend::accounting::fiscal_periods::FiscalPeriod;
        let ctx = ctx();
        let repo = AccountingRepository::new(ctx.db.clone());
        let today = Utc::now().date_naive();
        repo.create_fiscal_period(&FiscalPeriod::new(ctx.company_id, "Open", today - chrono::Duration::days(30), today + chrono::Duration::days(30))).unwrap();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "1010", "Asset", "Cash in Hand");
        add(&mut state, &ctx, "4000", "Revenue", "Sales");
        let (cash, sales) = (state.accounts[0].id.unwrap(), state.accounts[1].id.unwrap());
        let t = Transaction::new(ctx.company_id, TransactionType::ManualJournal, today)
            .with_line(TransactionLine::debit(cash, rust_decimal_macros::dec!(500)))
            .with_line(TransactionLine::credit(sales, rust_decimal_macros::dec!(500)));
        repo.post_transaction(&t).unwrap();
        update(&mut state, Message::ResetAll, &ctx);
        let mut state = load(&ctx);
        assert_eq!(state.balance(&state.accounts[0]), rust_decimal_macros::dec!(500));
        assert_eq!(state.balance(&state.accounts[1]), rust_decimal_macros::dec!(500), "revenue counts on its credit side");
        update(&mut state, Message::ExportCsv, &ctx);
        let text = std::fs::read_to_string(ctx.export_dir.join("chart_of_accounts_export.csv")).unwrap();
        assert!(text.starts_with("Code,Name,Type,Normal Balance,Current Balance,Status"));
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&State::default(), theme);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::Open(cash), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::OpenForm(Some(cash)), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::OpenPreview(cash), &ctx);
            for tab in 0..PREVIEW_TABS.len() {
                update(&mut state, Message::PreviewTab(tab), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::ClosePreview, &ctx);
        }
        update(&mut state, Message::AskDelete(vec![cash]), &ctx);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert!(state.error.is_some(), "an account with postings cannot be deleted");
    }
}
