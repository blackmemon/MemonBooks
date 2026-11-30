//! One list-and-form page for every small master list (Units, Item
//! Categories, Stores, Payment Terms, Tax Codes, Asset Categories,
//! Departments, Cost Centers, Currencies); the list's fields come from
//! `ListKind`.

use std::collections::HashSet;

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Length};

use crate::backend::master_lists::hr_rules::{expiry_state, Expiry};
use crate::backend::master_lists::{ListKind, MasterRecord};
use crate::backend::services::hr_service::HrService;
use crate::backend::transactions::documents::parse_date;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::database::exports::csv;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{Field, FieldKind};
use crate::frontend::components::{
    button as button_style, dialogs, inputs, labels, list_page, spacing, typography,
};
use crate::frontend::views::hr::hr_list_profile::{self as hr, Do, Kind as ColKind, Profile};
use crate::frontend::views::Ctx;

const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];

#[derive(Debug, Clone)]
pub struct State {
    pub list: ListKind,
    pub records: Vec<MasterRecord>,
    pub search: String,
    pub editing: Option<MasterRecord>,
    /// The employee on the open form is fixed (opened from a self-service button).
    pub name_locked: bool,
    /// Names of the employees (for lists whose name is an employee).
    pub employees: Vec<String>,
    /// The reason or comment typed for the next workflow step.
    pub note: String,
    /// Show only records whose `field` equals `value`.
    pub filter: Option<(&'static str, &'static str)>,
    pub message: Option<String>,
    pub error: Option<String>,
    add_label: String,
    /// 0 All, 1 Active, 2 Archived.
    pub status_tab: usize,
    pub page: usize,
    pub page_size: usize,
    /// The chosen value of each filter of an HR page ("" = all).
    pub filters: Vec<String>,
    /// Ticked records (ids), for the HR pages' bulk buttons.
    pub selected: HashSet<i64>,
    pub columns_open: bool,
    /// Columns of an HR page switched off.
    pub hidden: Vec<bool>,
    /// What the column chooser lists (filled when it opens).
    column_names: Vec<&'static str>,
    column_flags: Vec<bool>,
    /// Ids waiting for a yes before they are deleted.
    pub confirm: Option<Vec<i64>>,
    /// Basic salaries and working days (overtime amounts).
    pub facts: hr::Facts,
}

impl Default for State {
    fn default() -> Self {
        Self::empty(ListKind::Units)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SearchChanged(String),
    Add,
    Edit(usize),
    NameChanged(String),
    FieldChanged(usize, String),
    StatusChanged(String),
    Save,
    Delete,
    Cancel,
    NoteChanged(String),
    Act(&'static str),
    StatusTab(usize),
    ResetAll,
    ExportCsv,
    PageSize(usize),
    GoToPage(usize),
    /// An HR page's filter dropdown: which one and the value.
    Filter(usize, String),
    Select(i64, bool),
    SelectAll(bool),
    AskDelete(Vec<i64>),
    ConfirmDelete,
    CancelDelete,
    /// A workflow button of a row: the record index and the step.
    RowStep(usize, &'static str),
    ToggleColumns,
    Column(usize),
    ColumnsAll(bool),
    ColumnsReset,
    /// Approve every ticked record that is waiting.
    BulkApprove,
}

impl State {
    fn empty(list: ListKind) -> Self {
        Self {
            list,
            records: Vec::new(),
            search: String::new(),
            editing: None,
            name_locked: false,
            employees: Vec::new(),
            note: String::new(),
            filter: None,
            message: None,
            error: None,
            add_label: format!("Add to {}", list.title()),
            status_tab: 0,
            page: 0,
            page_size: PAGE_SIZES[0],
            filters: Vec::new(),
            selected: HashSet::new(),
            columns_open: false,
            hidden: Vec::new(),
            column_names: Vec::new(),
            column_flags: Vec::new(),
            confirm: None,
            facts: hr::Facts { basics: Vec::new(), working_days: 26, structures: Vec::new() },
        }
    }

    /// The HR page this list is drawn as, when it has one.
    pub fn profile(&self) -> Option<Profile> {
        hr::of(self.list, self.filter == Some(("Kind", "Advance")))
    }

    fn visible(&self) -> Vec<usize> {
        if let Some(profile) = self.profile() {
            return self.visible_hr(&profile);
        }
        let query = self.search.trim().to_lowercase();
        self.records
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.filter.is_none_or(|(field, wanted)| {
                    self.list
                        .fields()
                        .iter()
                        .position(|f| *f == field)
                        .and_then(|i| r.values.get(i))
                        .is_some_and(|v| v == wanted)
                })
            })
            .filter(|(_, r)| match self.status_tab {
                1 => r.is_active(),
                2 => !r.is_active(),
                _ => true,
            })
            .filter(|(_, r)| {
                query.is_empty()
                    || r.name.to_lowercase().contains(&query)
                    || r.code.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }

    /// The records an HR page lists, in the artifact's order: its status
    /// tab, filters and search applied.
    fn visible_hr(&self, profile: &Profile) -> Vec<usize> {
        let query = self.search.trim().to_lowercase();
        let today = chrono::Local::now().date_naive();
        let tab = profile.tabs.get(self.status_tab).copied().unwrap_or("All");
        let mut found: Vec<usize> = self
            .records
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.filter.is_none_or(|(field, wanted)| hr::field(r, field) == wanted)
                    && hr::in_tab(r, tab, today)
                    && profile.filters.iter().enumerate().all(|(i, f)| hr::passes(r, f, self.filters.get(i).map_or("", String::as_str)))
                    && (query.is_empty() || hr::cells(r, today, &self.facts).join(" ").to_lowercase().contains(&query))
            })
            .map(|(i, _)| i)
            .collect();
        if self.list == ListKind::SalaryStructures {
            let mut seen = HashSet::new();
            found.retain(|i| seen.insert(self.records[*i].name.clone()));
        }
        match self.list {
            ListKind::Holidays => found.sort_by(|a, b| hr::field(&self.records[*a], "Date").cmp(hr::field(&self.records[*b], "Date"))),
            ListKind::TaxSlabs => found.sort_by_key(|i| hr::field(&self.records[*i], "From").parse::<f64>().map_or(0, |n| n as i64)),
            ListKind::LeaveRequests | ListKind::Overtime | ListKind::Separations => found.reverse(),
            _ => {}
        }
        found
    }

    /// How many records of the page are in each status tab.
    pub fn tab_counts(&self, profile: &Profile) -> Vec<usize> {
        let today = chrono::Local::now().date_naive();
        profile
            .tabs
            .iter()
            .map(|t| self.records.iter().filter(|r| self.filter.is_none_or(|(f, w)| hr::field(r, f) == w) && hr::in_tab(r, t, today)).count())
            .collect()
    }
}

pub fn load(ctx: &Ctx, list: ListKind) -> State {
    let mut state = State::empty(list);
    let service = HrService::new(ctx.db.clone());
    match service.list(ctx.company_id, list) {
        Ok(records) => state.records = records,
        Err(err) => state.error = Some(err.to_string()),
    }
    if list == ListKind::SalaryStructures {
        for r in &state.records {
            if state.facts.structures.iter().any(|(n, ..)| *n == r.name) {
                continue;
            }
            let parts: Vec<&MasterRecord> = state.records.iter().filter(|x| x.name == r.name).collect();
            let component = |x: &&MasterRecord| hr::field(x, "Component").to_string();
            let earn = parts.iter().filter(|x| hr::field(x, "Kind") != "Deduction").count();
            state.facts.structures.push((r.name.clone(), parts.iter().map(component).collect::<Vec<_>>().join(", "), earn, parts.len() - earn));
        }
    }
    if list.name_is_employee() {
        let people = service.employees(ctx.company_id);
        state.facts.basics = people.iter().map(|(_, name, basic)| (name.clone(), *basic)).collect();
        state.employees = people.into_iter().map(|(_, name, _)| name).collect();
    }
    state
}

fn reload(state: &mut State, ctx: &Ctx) {
    let fresh = load(ctx, state.list);
    state.records = fresh.records;
    state.employees = fresh.employees;
    state.facts = fresh.facts;
    state.selected.clear();
}

/// The signed-in person's name for approval history lines.
fn actor(ctx: &Ctx) -> String {
    ctx.current_user_id
        .map_or("Administrator".to_string(), |id| format!("User {id}"))
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    let service = HrService::new(ctx.db.clone());
    let today = chrono::Utc::now().date_naive();
    match message {
        Message::SearchChanged(value) => {
            state.search = value;
            state.page = 0;
        }
        Message::StatusTab(tab) => {
            state.status_tab = tab.min(state.profile().map_or(2, |p| p.tabs.len().saturating_sub(1)));
            state.selected.clear();
            state.page = 0;
        }
        Message::ResetAll => {
            state.search.clear();
            state.filters.clear();
            state.selected.clear();
            state.status_tab = 0;
            state.page = 0;
            state.page_size = PAGE_SIZES[0];
        }
        Message::PageSize(size) => {
            state.page_size = size;
            state.page = 0;
        }
        Message::GoToPage(page) => state.page = page,
        Message::Filter(index, value) => {
            let all = state.profile().and_then(|p| p.filters.get(index).map(|f| f.label)).unwrap_or("");
            if state.filters.len() <= index {
                state.filters.resize(index + 1, String::new());
            }
            state.filters[index] = if value == all { String::new() } else { value };
            state.page = 0;
        }
        Message::Select(id, on) => {
            if on {
                state.selected.insert(id);
            } else {
                state.selected.remove(&id);
            }
        }
        Message::SelectAll(on) => {
            let ids: Vec<i64> = page_indices(state).into_iter().filter_map(|i| state.records[i].id).collect();
            for id in ids {
                if on {
                    state.selected.insert(id);
                } else {
                    state.selected.remove(&id);
                }
            }
        }
        Message::AskDelete(ids) => state.confirm = Some(ids),
        Message::CancelDelete => state.confirm = None,
        Message::ConfirmDelete => {
            let ids = state.confirm.take().unwrap_or_default();
            let repository = crate::backend::master_lists::MasterListRepository::new(ctx.db.clone());
            let mut failed = None;
            for id in &ids {
                if let Err(err) = repository.delete(ctx.company_id, *id) {
                    failed = Some(err.to_string());
                    break;
                }
            }
            match failed {
                None => {
                    state.message = Some(if ids.len() == 1 { "Deleted.".into() } else { format!("Deleted {} records.", ids.len()) });
                    state.error = None;
                }
                Some(err) => state.error = Some(err),
            }
            reload(state, ctx);
        }
        Message::RowStep(index, step) => {
            state.editing = state.records.get(index).cloned();
            state.note.clear();
            state.message = None;
            state.error = None;
            // Rejecting needs a reason: the form (with its reason box) opens.
            if !matches!(step, "Reject") {
                update(state, Message::Act(step), ctx);
            }
        }
        Message::BulkApprove => {
            let ids: Vec<i64> = state.selected.iter().copied().collect();
            let (mut done, mut skipped) = (0, 0);
            for record in state.records.clone().iter().filter(|r| r.id.is_some_and(|id| ids.contains(&id))) {
                if HrService::actions(record).contains(&"Approve") && service.act(ctx.company_id, &actor(ctx), today, record, "Approve", "").is_ok() {
                    done += 1;
                } else {
                    skipped += 1;
                }
            }
            state.message = Some(format!("Approved {done} record(s){}.", if skipped > 0 { format!(", {skipped} could not be approved") } else { String::new() }));
            reload(state, ctx);
        }
        Message::ToggleColumns => {
            state.columns_open = !state.columns_open;
            sync_columns(state);
        }
        Message::Column(i) => {
            if state.hidden.len() <= i {
                state.hidden.resize(i + 1, false);
            }
            state.hidden[i] = !state.hidden[i];
            sync_columns(state);
        }
        Message::ColumnsAll(on) => {
            let n = state.profile().map_or(0, |p| p.columns.len());
            state.hidden = vec![!on; n];
            sync_columns(state);
        }
        Message::ColumnsReset => {
            state.hidden.clear();
            sync_columns(state);
        }
        Message::ExportCsv if state.profile().is_some() => {
            let profile = state.profile().unwrap_or_else(|| unreachable!());
            let today = chrono::Local::now().date_naive();
            let headers: Vec<&str> = profile.columns.iter().map(|c| c.header).collect();
            let rows: Vec<Vec<String>> = state.visible().iter().map(|&i| hr::cells(&state.records[i], today, &state.facts)).collect();
            let path = ctx.export_path(&format!("{}.csv", state.list.title().replace(' ', "_")));
            match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} record(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::ExportCsv => {
            let mut headers = vec!["Code", state.list.name_label()];
            headers.extend(state.list.fields().iter().copied());
            headers.push("Active");
            let rows: Vec<Vec<String>> = state
                .visible()
                .iter()
                .map(|&i| {
                    let r = &state.records[i];
                    let mut row = vec![r.code.clone(), r.name.clone()];
                    row.extend(r.values.iter().cloned());
                    row.push(r.status.clone());
                    row
                })
                .collect();
            let path = ctx.export_path(&format!("{}.csv", state.list.title().replace(' ', "_")));
            match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} record(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Add => {
            state.name_locked = false;
            state.editing = Some(MasterRecord::new(ctx.company_id, state.list));
            state.message = None;
            state.error = None;
        }
        Message::Edit(index) => {
            state.name_locked = false;
            state.editing = state.records.get(index).cloned();
            state.message = None;
            state.error = None;
        }
        Message::NameChanged(name) => {
            if let Some(record) = &mut state.editing {
                record.name = name;
            }
        }
        Message::FieldChanged(index, value) => {
            if let Some(record) = &mut state.editing {
                if let Some(slot) = record.values.get_mut(index) {
                    *slot = value;
                }
            }
        }
        Message::StatusChanged(status) => {
            if let Some(record) = &mut state.editing {
                record.status = status;
            }
        }
        Message::Save => {
            let Some(record) = state.editing.clone() else {
                return;
            };
            match service.save(ctx.company_id, &actor(ctx), today, &record) {
                Ok(saved) => {
                    state.message = Some(format!("{} saved.", saved.name));
                    state.error = None;
                    state.editing = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Delete => {
            let Some(id) = state.editing.as_ref().and_then(|r| r.id) else {
                return;
            };
            match crate::backend::master_lists::MasterListRepository::new(ctx.db.clone())
                .delete(ctx.company_id, id)
            {
                Ok(()) => {
                    state.message = Some("Deleted.".into());
                    state.error = None;
                    state.editing = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Cancel => {
            state.editing = None;
            state.error = None;
            state.note.clear();
        }
        Message::NoteChanged(note) => state.note = note,
        Message::Act(action) => {
            let Some(record) = state.editing.clone() else {
                return;
            };
            match service.act(ctx.company_id, &actor(ctx), today, &record, action, &state.note) {
                Ok(done) => {
                    state.message = Some(format!("{} is now: {}.", done.name, action_result(action)));
                    state.error = None;
                    state.editing = None;
                    state.note.clear();
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
    }
}

/// A boxed button style for a workflow step.
type StepStyle = Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>;

fn action_result(action: &str) -> &str {
    match action {
        "Approve" => "approved",
        "Reject" => "rejected",
        "Cancel" => "cancelled",
        "Pay out" => "paid out",
        "Close" => "closed",
        "Renew" => "renewed",
        "Start clearance" => "in clearance",
        "Settle" => "settled",
        other => other,
    }
}

/// Refreshes what the column chooser shows.
fn sync_columns(state: &mut State) {
    state.column_names = state.profile().map(|p| p.columns.iter().map(|c| c.header).collect()).unwrap_or_default();
    state.column_flags = (0..state.column_names.len()).map(|i| !state.hidden.get(i).copied().unwrap_or(false)).collect();
}

/// The records shown on the current page of an HR list.
fn page_indices(state: &State) -> Vec<usize> {
    let found = state.visible();
    let size = state.page_size.max(1);
    let pages = found.len().div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    found.into_iter().skip(page * size).take(size).collect()
}

/// The list page with its own title (standalone lists).
pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    scrollable(
        container(
            column![list_page::title_block(theme, state.list.title(), state.list.subtitle()), content(state, theme)]
                .width(Length::Fill),
        )
        .padding(page_padding())
        .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// The list without a title, for pages that own one (HR Admin, Settings).
pub fn view_embedded(state: &State, theme: Theme) -> Element<'_, Message> {
    scrollable(container(content(state, theme)).padding(page_padding()).width(Length::Fill))
        .height(Length::Fill)
        .into()
}

/// The list without its own scroll area, for a page that stacks it with
/// other cards inside one scrolling page (Fill height does not fit there).
pub fn view_inline(state: &State, theme: Theme) -> Element<'_, Message> {
    container(content(state, theme)).padding(page_padding()).width(Length::Fill).into()
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

fn content(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(profile) = state.profile() {
        return hr_content(state, theme, profile);
    }
    let active = state.records.iter().filter(|r| r.is_active()).count();
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.records.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.records.len() - active)),
        ],
        active_tab: state.status_tab,
        on_tab: Box::new(Message::StatusTab),
        search: &state.search,
        search_placeholder: "Search by code or name...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ResetAll,
        on_export: Message::ExportCsv,
        add_label: &state.add_label,
        on_add: Message::Add,
        columns_button: false,
        after_search: None,
        leading_tools: Vec::new(),
    });
    column![bar, table_card(state, theme)].spacing(spacing::SPACE_16).into()
}

/// An HR page: the artifact's `hrList` -- status tabs, search, filters, Reset
/// All / Columns / Add / Export CSV, the bulk bar and the table.
fn hr_content(state: &State, theme: Theme, profile: Profile) -> Element<'_, Message> {
    use crate::frontend::components::dropdown;
    let tabs: Vec<(String, Option<usize>)> = profile.tabs.iter().zip(state.tab_counts(&profile)).map(|(t, n)| ((*t).to_string(), Some(n))).collect();
    let mut filters = row![].spacing(spacing::SPACE_10);
    for (index, filter) in profile.filters.iter().enumerate() {
        let current = state.filters.get(index).filter(|v| !v.is_empty()).cloned().unwrap_or_else(|| filter.label.to_string());
        filters = filters.push(
            container(dropdown::form_select(theme, hr::choices(&state.records, filter), Some(current), move |v| Message::Filter(index, v)))
                .width(Length::Fixed(spacing::SEARCH_WIDTH * 0.6)),
        );
    }
    let bar = list_page::bar_add_first(
        list_page::Bar {
            theme,
            tabs,
            active_tab: state.status_tab,
            on_tab: Box::new(Message::StatusTab),
            search: &state.search,
            search_placeholder: profile.placeholder,
            on_search: Box::new(Message::SearchChanged),
            on_reset: Message::ResetAll,
            on_columns: Message::ToggleColumns,
            on_export: Message::ExportCsv,
            add_label: profile.add,
            on_add: Message::Add,
            columns_button: true,
            after_search: (!profile.filters.is_empty()).then(|| filters.into()),
            leading_tools: Vec::new(),
        },
        list_page::Extras { export_label: "Export CSV", second_row: Vec::new(), add_in_second_row: false },
    );
    let mut out = column![bar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| button(text(label).size(typography::label()).font(crate::frontend::components::fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
        let mut buttons = row![text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front())]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center);
        if matches!(state.list, ListKind::LeaveRequests | ListKind::Overtime) {
            buttons = buttons.push(bulk("Approve Selected").style(button_style::primary(theme)).on_press(Message::BulkApprove));
        }
        if hr::bulk_delete(state.list) {
            buttons = buttons.push(bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::AskDelete(state.selected.iter().copied().collect())));
        }
        out = out.push(buttons);
    }
    out.push(hr_table(state, theme, &profile)).into()
}

fn hr_table<'a>(state: &'a State, theme: Theme, profile: &Profile) -> Element<'a, Message> {
    let today = chrono::Local::now().date_naive();
    let found = state.visible();
    let total = found.len();
    let size = state.page_size.max(1);
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<usize> = found.iter().skip(page * size).take(size).copied().collect();
    let shown: Vec<bool> = (0..profile.columns.len()).map(|i| !state.hidden.get(i).copied().unwrap_or(false)).collect();

    let columns: Vec<ColumnDef<'static>> = profile
        .columns
        .iter()
        .map(|c| {
            let def = ColumnDef::new(c.header, Length::FillPortion(1));
            if matches!(c.kind, ColKind::Number | ColKind::Money) {
                def.right()
            } else {
                def
            }
        })
        .collect();
    let mut steps: Vec<Vec<Do>> = Vec::new();
    let rows: Vec<Row> = visible
        .iter()
        .map(|&i| {
            let record = &state.records[i];
            let texts = hr::cells(record, today, &state.facts);
            let cells: Vec<Cell> = profile
                .columns
                .iter()
                .zip(texts)
                .map(|(c, t)| match c.kind {
                    ColKind::Tag => Cell::status(t.clone(), hr::tone(&t)),
                    ColKind::Money => Cell::money(crate::frontend::views::workflows::workflow_view::money(&t), false),
                    ColKind::Text | ColKind::Number => Cell::text(t),
                })
                .collect();
            let buttons = hr::buttons(record);
            steps.push(buttons.iter().map(|b| b.1).collect());
            let mut row = Row::new(cells);
            if let Some(first) = buttons.first() {
                row = row.with_primary_action(first.0);
            }
            row.with_extra_actions(buttons.iter().skip(1).map(|b| b.0.to_string()).collect())
        })
        .collect();

    let ids: Vec<Option<i64>> = visible.iter().map(|&i| state.records[i].id).collect();
    let group_of = |i: usize| -> Vec<i64> {
        let record = &state.records[i];
        if record.list == ListKind::SalaryStructures {
            state.records.iter().filter(|r| r.name == record.name).filter_map(|r| r.id).collect()
        } else {
            record.id.into_iter().collect()
        }
    };
    let fire = {
        let visible = visible.clone();
        let steps = steps.clone();
        let deletes: Vec<Vec<i64>> = visible.iter().map(|&i| group_of(i)).collect();
        move |row: usize, n: usize| -> Message {
            match steps.get(row).and_then(|s| s.get(n)) {
                Some(Do::Edit) | None => Message::Edit(visible[row]),
                Some(Do::Delete) => Message::AskDelete(deletes[row].clone()),
                Some(Do::Step(step)) => Message::RowStep(visible[row], step),
            }
        }
    };
    let selected = hr::has_ticks(state.list).then(|| ids.iter().map(|id| id.is_some_and(|id| state.selected.contains(&id))).collect::<Vec<bool>>());
    let (select_ids, open_ids) = (ids.clone(), visible.clone());
    let (on_primary, on_extra) = (fire.clone(), fire);
    let table: Element<'_, Message> = if total == 0 {
        container(labels::muted(theme, profile.empty, typography::label()))
            .width(Length::Fill)
            .height(Length::Fixed(spacing::grown(96.0)))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(spacing::grown(96.0)))
            .into()
    } else {
        data_table::view_flat_actions(
            theme,
            columns,
            &shown,
            rows,
            selected,
            move |i, on| select_ids.get(i).copied().flatten().map_or(Message::Cancel, |id| Message::Select(id, on)),
            Message::SelectAll,
            move |i| Message::Edit(open_ids[i]),
            move |i| on_primary(i, 0),
            move |i, n| on_extra(i, n + 1),
        )
    };
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * size + 1 },
        to: page * size + visible.len(),
        total,
        page,
        pages,
        page_size: size,
        page_sizes: &PAGE_SIZES,
        on_previous: Message::GoToPage(page.saturating_sub(1)),
        on_next: Message::GoToPage(page + 1),
        on_page_size: Box::new(Message::PageSize),
    });
    list_page::card(theme, table, footer)
}

fn table_card(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = state.visible();
    let total = found.len();
    let size = state.page_size.max(1);
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<usize> = found.iter().skip(page * size).take(size).copied().collect();

    let mut columns = vec![
        ColumnDef::new("Code", Length::FillPortion(1)),
        ColumnDef::new(state.list.name_label(), Length::FillPortion(2)),
    ];
    for field in state.list.fields() {
        columns.push(ColumnDef::new(field, Length::FillPortion(2)));
    }
    columns.push(ColumnDef::new("Active", Length::FillPortion(1)));
    let rows: Vec<Row> = visible
        .iter()
        .map(|&i| {
            let r = &state.records[i];
            let mut cells = vec![Cell::strong(r.code.clone()), Cell::text(r.name.clone())];
            for (field, value) in state.list.fields().iter().zip(&r.values) {
                if *field == "Status" && !value.is_empty() {
                    cells.push(Cell::status(
                        value.clone(),
                        crate::frontend::views::workflows::workflow_view::status_tone(value),
                    ));
                } else if state.list == ListKind::EmployeeDocuments && *field == "Expiry date" {
                    let tone = match expiry_state(parse_date(value).ok(), chrono::Utc::now().date_naive()) {
                        Expiry::Expired => BadgeTone::Negative,
                        Expiry::Soon => BadgeTone::Warning,
                        Expiry::Ok => BadgeTone::Neutral,
                    };
                    cells.push(Cell::status(if value.is_empty() { "—".to_string() } else { value.clone() }, tone));
                } else if state.list == ListKind::LeaveRequests && *field == "History" {
                    cells.push(Cell::text(format!("{} step(s)", value.lines().count())));
                } else {
                    cells.push(Cell::text(if value.is_empty() { "—" } else { value }));
                }
            }
            cells.push(Cell::status(
                r.status.clone(),
                if r.is_active() { BadgeTone::Positive } else { BadgeTone::Neutral },
            ));
            Row::new(cells).with_primary_action("Edit")
        })
        .collect();
    let (open_ids, edit_ids) = (visible.clone(), visible.clone());
    let all_columns = vec![true; state.list.fields().len() + 3];
    let table: Element<'_, Message> = if total == 0 {
        container(labels::muted(theme, format!("No {} yet", state.list.title().to_lowercase()), typography::label()))
            .width(Length::Fill)
            .height(Length::Fixed(spacing::grown(96.0)))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(spacing::grown(96.0)))
            .into()
    } else {
        data_table::view_flat(
            theme,
            columns,
            &all_columns,
            rows,
            None,
            |_, _| Message::Cancel,
            |_| Message::Cancel,
            move |i| Message::Edit(open_ids[i]),
            move |i| Message::Edit(edit_ids[i]),
        )
    };
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * size + 1 },
        to: page * size + visible.len(),
        total,
        page,
        pages,
        page_size: size,
        page_sizes: &PAGE_SIZES,
        on_previous: Message::GoToPage(page.saturating_sub(1)),
        on_next: Message::GoToPage(page + 1),
        on_page_size: Box::new(Message::PageSize),
    });
    list_page::card(theme, table, footer)
}

/// The Add/Edit dialog (artifact `editDlg`), with the workflow steps and
/// Delete the record's kind allows; `None` while no record is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if state.columns_open {
        return Some(dialogs::columns(dialogs::Columns {
            theme,
            labels: &state.column_names,
            visible: &state.column_flags,
            on_toggle: Box::new(Message::Column),
            on_select_all: Message::ColumnsAll(true),
            on_deselect_all: Message::ColumnsAll(false),
            on_reset: Message::ColumnsReset,
            on_done: Message::ToggleColumns,
        }));
    }
    if let Some(ids) = &state.confirm {
        let what = state.list.title().to_lowercase();
        return Some(dialogs::notice(
            theme,
            "Delete".into(),
            String::new(),
            vec![if ids.len() == 1 { format!("Delete this record from {what}? This cannot be undone.") } else { format!("Delete {} selected records from {what}? This cannot be undone.", ids.len()) }],
            vec![
                dialogs::Action { label: "Cancel", on_press: Message::CancelDelete, primary: false },
                dialogs::Action { label: "Delete", on_press: Message::ConfirmDelete, primary: true },
            ],
            Message::CancelDelete,
        ));
    }
    let record = state.editing.as_ref()?;
    let list = state.list;
    let mut fields: Vec<Field<'_, Message>> = Vec::new();
    let name = if list.name_is_employee() && state.name_locked {
        Field::new(list.name_label(), &record.name, FieldKind::Select(vec![record.name.clone()]), Box::new(Message::NameChanged))
    } else if list.name_is_employee() {
        Field::new(list.name_label(), &record.name, FieldKind::Select(state.employees.clone()), Box::new(Message::NameChanged))
    } else {
        Field::new(list.name_label(), &record.name, FieldKind::Text, Box::new(Message::NameChanged))
    };
    fields.push(name.required());
    for (index, field) in list.fields().iter().enumerate() {
        let choices = list.choices(field);
        let kind = if choices.is_empty() {
            FieldKind::Text
        } else {
            FieldKind::Select(choices.iter().map(|c| c.to_string()).collect())
        };
        let value = record.values.get(index).map(String::as_str).unwrap_or("");
        fields.push(Field::new(field, value, kind, Box::new(move |v| Message::FieldChanged(index, v))));
    }
    fields.push(Field::new(
        "Status",
        &record.status,
        FieldKind::Select(vec!["Active".to_string(), "Archived".to_string()]),
        Box::new(Message::StatusChanged),
    ));
    let steps = HrService::actions(record);
    let extra: Option<Element<'_, Message>> = (!steps.is_empty()).then(|| {
        let mut buttons = row![].spacing(spacing::SPACE_8);
        for step in steps {
            let style: StepStyle = match step {
                "Reject" | "Cancel" => Box::new(button_style::destructive(theme)),
                "Approve" | "Pay out" | "Settle" => Box::new(button_style::positive(theme)),
                _ => Box::new(button_style::outlined(theme, false)),
            };
            buttons = buttons.push(
                button(text(step).size(typography::label()))
                    .padding([spacing::SPACE_8, spacing::SPACE_16])
                    .style(move |t, s| style(t, s))
                    .on_press(Message::Act(step)),
            );
        }
        column![
            labels::field_label(theme, "Reason or comment"),
            text_input("Needed to reject", &state.note)
                .on_input(Message::NoteChanged)
                .style(inputs::text(theme))
                .size(typography::form_input())
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill),
            buttons,
        ]
        .spacing(spacing::SPACE_8)
        .into()
    });
    let adding = record.id.is_none();
    Some(dialogs::form_with(
        dialogs::Form {
            theme,
            title: if adding { format!("Add {}", list.title()) } else { format!("Edit {}", record.code) },
            subtitle: list.subtitle().to_string(),
            fields,
            errors: state.error.iter().cloned().collect(),
            cancel: Message::Cancel,
            save_label: if adding { "Add".into() } else { "Save".into() },
            on_save: Message::Save,
        },
        extra,
        (!adding).then_some(Message::Delete),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::master_lists::ALL;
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
        Ctx {
            db,
            company_id: 1,
            current_user_id: None,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn every_list_builds_empty_and_with_a_form_open_in_both_themes() {
        let ctx = ctx();
        for list in ALL {
            let mut state = load(&ctx, list);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                let _ = view_embedded(&state, theme);
                let _ = overlay(&state, theme);
            }
            update(&mut state, Message::Add, &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                let _ = view_embedded(&state, theme);
                let _ = overlay(&state, theme);
            }
        }
    }

    #[test]
    fn adding_editing_searching_and_deleting_a_record_works_end_to_end() {
        let ctx = ctx();
        let mut state = load(&ctx, ListKind::Stores);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::NameChanged("Clifton Outlet".into()), &ctx);
        update(&mut state, Message::FieldChanged(0, "Karachi".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.records.len(), 1);
        assert_eq!(state.records[0].code, "ST-01");

        update(&mut state, Message::Edit(0), &ctx);
        update(&mut state, Message::StatusChanged("Archived".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(!state.records[0].is_active());

        state.search = "nothing".into();
        assert!(state.visible().is_empty());
        state.search = "clif".into();
        assert_eq!(state.visible(), vec![0]);

        update(&mut state, Message::Edit(0), &ctx);
        update(&mut state, Message::Delete, &ctx);
        assert!(state.records.is_empty());
    }

    #[test]
    fn a_blank_name_shows_the_validation_message_and_keeps_the_form_open() {
        let ctx = ctx();
        let mut state = load(&ctx, ListKind::Units);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.as_deref().unwrap().contains("Name"));
        assert!(state.editing.is_some());
    }
}
