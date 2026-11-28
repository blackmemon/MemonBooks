//! Business Setup (artifact `setupPage`): a segmented control over the eight
//! lists -- Tax Rates, Tax Codes, Asset Categories, Fixed Assets, Payment
//! Terms, Departments, Cost Centers, Currencies -- each a list page like
//! Customers. A row opens the record drawer, Edit and Add open the form
//! dialog (the artifact's `editDlg`), and the drawer's arrow opens the
//! full-page preview. Setup records are made inactive, never deleted (the
//! artifact has no Delete here). What each list holds, and its rules, are in
//! `backend::setup_lists`.

use std::collections::HashSet;

use iced::widget::{column, container, scrollable, text};
use iced::{Element, Length};

use crate::backend::accounting::parties::initials;
use crate::backend::services::fixed_asset_service::FixedAssetService;
use crate::backend::setup_lists::{self, Kind, SetupList, SetupLists, SetupRecord, Source};
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{self, Action, Field, FieldKind, Kind as ButtonKind};
use crate::frontend::components::record_preview::{self, Tone};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::{button as button_style, dialogs, fonts, icons, list_page, panels, spacing, states, tabs, typography};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE: usize = 10;
const TITLE: &str = "Business Setup";
const SUBTITLE: &str = "Tax, fixed assets and other master lists.";
/// `.note` under the segmented control (`SETUP_TABS` joined).
const NOTE: &str = "Tax Management: Tax Rates, Tax Codes  ·  Fixed Assets: Asset Categories, Fixed Assets  ·  Other Masters: Payment Terms, Departments, Cost Centers, Currencies";

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    /// `None` while adding.
    pub id: Option<i64>,
    /// One value per field of the list.
    pub values: Vec<String>,
    /// The status word of an edited record (`Active`, `Inactive`, ...).
    pub status: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct State {
    pub list: SetupList,
    records: Vec<SetupRecord>,
    column_labels: Vec<&'static str>,
    search: String,
    status_filter: StatusFilter,
    selected: HashSet<i64>,
    page: usize,
    page_size: usize,
    columns_open: bool,
    column_visible: Vec<bool>,
    drawer: Option<i64>,
    form: Option<Form>,
    preview: Option<i64>,
    preview_menu: bool,
    message: Option<String>,
    error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self::empty(SetupList::TaxRates)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    /// A segment of the control: the index into [`setup_lists::ALL`].
    Tab(usize),
    Open(i64),
    CloseDrawer,
    OpenPreview(i64),
    ClosePreview,
    TogglePreviewMenu,
    Copy(String),
    OpenForm(Option<i64>),
    CloseForm,
    FormField(usize, String),
    FormStatus(String),
    Save,
    SetActive(i64, bool),
    RecordDepreciation(i64),
    Selected(i64, bool),
    SelectAll(Vec<i64>, bool),
    BulkInactive,
    BulkActive,
    ExportCsv,
    PageSizeChanged(usize),
    PrevPage,
    GoToPage(usize),
    SearchChanged(String),
    StatusFilterChanged(StatusFilter),
    ResetAll,
    ToggleColumns,
    ColumnToggled(usize),
    SelectAllColumns,
    DeselectAllColumns,
    ResetColumns,
}

impl State {
    fn empty(list: SetupList) -> Self {
        let column_labels: Vec<&'static str> = list.columns().iter().map(|c| c.label).collect();
        Self {
            list,
            records: Vec::new(),
            column_visible: vec![true; column_labels.len()],
            column_labels,
            search: String::new(),
            status_filter: StatusFilter::All,
            selected: HashSet::new(),
            page: 0,
            page_size: 0,
            columns_open: false,
            drawer: None,
            form: None,
            preview: None,
            preview_menu: false,
            message: None,
            error: None,
        }
    }

    fn rows_per_page(&self) -> usize {
        if self.page_size == 0 {
            DEFAULT_PAGE_SIZE
        } else {
            self.page_size
        }
    }

    fn record(&self, id: i64) -> Option<&SetupRecord> {
        self.records.iter().find(|r| r.id == Some(id))
    }

    /// The first record's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.records.first().and_then(|r| r.id)
    }

    /// The index of the current list among the tabs.
    pub fn tab(&self) -> usize {
        setup_lists::ALL.iter().position(|l| *l == self.list).unwrap_or_default()
    }

    /// The label of a record's status (`Inactive`, `Disposed`, ...).
    fn status_label(&self, r: &SetupRecord) -> &'static str {
        let (on, off) = self.list.statuses();
        if r.active {
            on
        } else {
            off
        }
    }

    fn tone(r: &SetupRecord) -> BadgeTone {
        if r.active {
            BadgeTone::Positive
        } else {
            BadgeTone::Neutral
        }
    }

    fn visible(&self) -> Vec<bool> {
        if self.column_visible.len() == self.column_labels.len() {
            self.column_visible.clone()
        } else {
            vec![true; self.column_labels.len()]
        }
    }

    fn name_of(&self, r: &SetupRecord) -> String {
        self.list.name_of(r)
    }
}

fn lists(ctx: &Ctx) -> SetupLists {
    SetupLists::new(ctx.db.clone(), ctx.company_id)
}

pub fn load(ctx: &Ctx, list: SetupList) -> State {
    let mut state = State::empty(list);
    refresh(&mut state, ctx);
    state
}

fn refresh(state: &mut State, ctx: &Ctx) {
    match lists(ctx).load(state.list) {
        Ok(records) => state.records = records,
        Err(err) => state.error = Some(err.to_string()),
    }
}

/// What a column shows for a record.
fn cell_text(state: &State, r: &SetupRecord, column: usize) -> String {
    setup_lists::cell(state.list, r, &state.list.columns()[column])
}

/// The records passing the status tab and the search (every column's text).
fn filtered(state: &State) -> Vec<&SetupRecord> {
    let query = state.search.trim().to_lowercase();
    state
        .records
        .iter()
        .filter(|r| state.status_filter.matches(r.active))
        .filter(|r| {
            query.is_empty()
                || (0..state.list.columns().len()).any(|c| cell_text(state, r, c).to_lowercase().contains(&query))
        })
        .collect()
}

fn form_of(state: &State, ctx: &Ctx, id: Option<i64>) -> Form {
    match id.and_then(|id| state.record(id)) {
        Some(r) => Form { id: r.id, values: r.values.clone(), status: state.status_label(r).into(), errors: Vec::new() },
        None => Form {
            id: None,
            values: lists(ctx).defaults(state.list, chrono::Local::now().date_naive()),
            status: state.list.statuses().0.into(),
            errors: Vec::new(),
        },
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Tab(index) => {
            let list = setup_lists::ALL[index.min(setup_lists::ALL.len() - 1)];
            *state = load(ctx, list);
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
            state.preview_menu = false;
        }
        Message::ClosePreview => {
            state.preview = None;
            state.preview_menu = false;
        }
        Message::TogglePreviewMenu => state.preview_menu = !state.preview_menu,
        Message::Copy(_) => {}
        Message::OpenForm(id) => {
            state.drawer = None;
            state.preview_menu = false;
            state.form = Some(form_of(state, ctx, id));
        }
        Message::CloseForm => state.form = None,
        Message::FormField(index, value) => {
            if let Some(slot) = state.form.as_mut().and_then(|f| f.values.get_mut(index)) {
                *slot = value;
            }
        }
        Message::FormStatus(value) => {
            if let Some(form) = &mut state.form {
                form.status = value;
            }
        }
        Message::Save => save(state, ctx),
        Message::SetActive(id, active) => {
            state.selected = HashSet::from([id]);
            set_selected_active(state, ctx, active);
            state.selected.clear();
        }
        Message::RecordDepreciation(id) => record_depreciation(state, ctx, id),
        Message::Selected(id, checked) => {
            if checked {
                state.selected.insert(id);
            } else {
                state.selected.remove(&id);
            }
        }
        Message::SelectAll(ids, checked) => {
            for id in ids {
                if checked {
                    state.selected.insert(id);
                } else {
                    state.selected.remove(&id);
                }
            }
        }
        Message::BulkInactive => set_selected_active(state, ctx, false),
        Message::BulkActive => set_selected_active(state, ctx, true),
        Message::ExportCsv => export_csv(state, ctx),
        Message::PageSizeChanged(size) => {
            state.page_size = size;
            state.page = 0;
        }
        Message::PrevPage => state.page = state.page.saturating_sub(1),
        Message::GoToPage(index) => state.page = index,
        Message::SearchChanged(value) => {
            state.search = value;
            state.page = 0;
        }
        Message::StatusFilterChanged(filter) => {
            state.status_filter = filter;
            state.page = 0;
        }
        Message::ResetAll => {
            state.search.clear();
            state.status_filter = StatusFilter::All;
            state.column_visible = vec![true; state.column_labels.len()];
            state.page = 0;
        }
        Message::ToggleColumns => state.columns_open = !state.columns_open,
        Message::ColumnToggled(index) => {
            let mut visible = state.visible();
            if let Some(v) = visible.get_mut(index) {
                *v = !*v;
            }
            state.column_visible = visible;
        }
        Message::SelectAllColumns => state.column_visible = vec![true; state.column_labels.len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; state.column_labels.len()],
        Message::ResetColumns => state.column_visible = vec![true; state.column_labels.len()],
    }
}

fn save(state: &mut State, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let (on, _) = state.list.statuses();
    let active = form.id.is_none() || form.status == on;
    match lists(ctx).save(state.list, form.id, &form.values, active, chrono::Local::now().date_naive()) {
        Ok(saved) => {
            state.message = Some(format!("{} {}.", state.list.singular(), if form.id.is_some() { "saved" } else { "added" }));
            state.error = None;
            state.form = None;
            refresh(state, ctx);
            let _ = saved;
        }
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
        }
    }
}

fn set_selected_active(state: &mut State, ctx: &Ctx, active: bool) {
    state.message = None;
    state.error = None;
    let ids: Vec<i64> = state.selected.iter().copied().collect();
    let outcome = lists(ctx).set_active(state.list, &ids, active);
    refresh(state, ctx);
    state.selected.clear();
    let verb = if active { "set active" } else { "set to inactive" };
    if outcome.kept.is_empty() {
        state.message = Some(format!("{} {verb}.", outcome.changed));
    } else {
        state.error = Some(format!("Kept {} that cannot be changed: {}", outcome.kept.len(), outcome.kept.join("; ")));
    }
}

/// Posts one year's depreciation of an asset to the ledger.
fn record_depreciation(state: &mut State, ctx: &Ctx, id: i64) {
    state.message = None;
    state.error = None;
    match FixedAssetService::new(ctx.db.clone()).record_depreciation(id, chrono::Local::now().date_naive()) {
        Ok(Some(_)) => state.message = Some("Depreciation posted.".into()),
        Ok(None) => state.message = Some("Nothing left to depreciate.".into()),
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn file_name(list: SetupList) -> String {
    let stem: String = list.title().chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    format!("{stem}.csv")
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    let chosen: Vec<&SetupRecord> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.records.iter().filter(|r| r.id.is_some_and(|id| state.selected.contains(&id))).collect()
    };
    let visible = state.visible();
    let shown: Vec<usize> = (0..state.column_labels.len()).filter(|i| visible[*i]).collect();
    let headers: Vec<&str> = shown.iter().map(|i| state.column_labels[*i]).collect();
    let rows: Vec<Vec<String>> = chosen.iter().map(|r| shown.iter().map(|c| cell_text(state, r, *c)).collect()).collect();
    let path = ctx.export_path(&file_name(state.list));
    match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} record(s) to {}", chosen.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(id) = state.preview {
        if let Some(record) = state.record(id) {
            return preview_page(state, record, theme);
        }
    }
    list(state, theme)
}

fn segments() -> Vec<(String, Option<usize>)> {
    setup_lists::ALL.iter().map(|l| (l.title().to_string(), None)).collect()
}

/// `.note`: the grouping of the tabs, in a bordered card.
fn note(theme: Theme) -> Element<'static, Message> {
    container(text(NOTE).size(typography::label()).color(theme.text_primary()))
        .padding([spacing::SPACE_12, spacing::SPACE_16])
        .width(Length::Fill)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

fn bar(state: &State, theme: Theme) -> Element<'_, Message> {
    let list = state.list;
    let (on, off) = list.statuses();
    let active = state.records.iter().filter(|r| r.active).count();
    list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.records.len())),
            (on.into(), Some(active)),
            (off.into(), Some(state.records.len() - active)),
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
        search_placeholder: search_placeholder(list),
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ToggleColumns,
        on_export: Message::ExportCsv,
        add_label: add_label(list),
        on_add: Message::OpenForm(None),
        columns_button: true,
        after_search: None,
        leading_tools: Vec::new(),
    })
}

fn search_placeholder(list: SetupList) -> &'static str {
    match list {
        SetupList::TaxRates => "Search tax rates...",
        SetupList::TaxCodes => "Search tax codes...",
        SetupList::AssetCategories => "Search asset categories...",
        SetupList::FixedAssets => "Search fixed assets...",
        SetupList::PaymentTerms => "Search payment terms...",
        SetupList::Departments => "Search departments...",
        SetupList::CostCenters => "Search cost centers...",
        SetupList::Currencies => "Search currencies...",
    }
}

fn add_label(list: SetupList) -> &'static str {
    match list {
        SetupList::TaxRates => "Add Tax Rate",
        SetupList::TaxCodes => "Add Tax Code",
        SetupList::AssetCategories => "Add Asset Category",
        SetupList::FixedAssets => "Add Fixed Asset",
        SetupList::PaymentTerms => "Add Payment Term",
        SetupList::Departments => "Add Department",
        SetupList::CostCenters => "Add Cost Center",
        SetupList::Currencies => "Add Currency",
    }
}

/// "N selected" with the bulk buttons, when anything is ticked.
fn bulk_bar(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if state.selected.is_empty() {
        return None;
    }
    let bulk = |label: &'static str| {
        iced::widget::button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14])
    };
    Some(
        iced::widget::row![
            text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
            bulk("Set Inactive").style(button_style::neutral(theme)).on_press(Message::BulkInactive),
            bulk("Set Active").style(button_style::neutral(theme)).on_press(Message::BulkActive),
        ]
        .spacing(spacing::SPACE_12)
        .align_y(iced::Alignment::Center)
        .into(),
    )
}

fn list(state: &State, theme: Theme) -> Element<'_, Message> {
    let strip = tabs::segmented(theme, &segments(), state.tab(), Message::Tab);
    let mut content = column![
        iced::widget::row![strip].width(Length::Fill),
        note(theme),
        bar(state, theme),
    ]
    .spacing(spacing::SPACE_16);
    if let Some(bulk) = bulk_bar(state, theme) {
        content = content.push(bulk);
    }
    content = content.push(table_card(state, theme));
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

fn table_card(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let total = found.len();
    let size = state.rows_per_page();
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<&SetupRecord> = found.iter().skip(page * size).take(size).copied().collect();
    let specs = state.list.columns();
    let columns: Vec<ColumnDef> = specs
        .iter()
        .map(|c| {
            let def = ColumnDef::new(c.label, Length::FillPortion(3));
            if c.numeric {
                def.right()
            } else {
                def
            }
        })
        .collect();
    let rows: Vec<Row> = visible
        .iter()
        .map(|r| {
            let cells = specs
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let value = cell_text(state, r, i);
                    match c.source {
                        Source::Status => Cell::status(value, State::tone(r)),
                        _ if c.money => Cell::money(money(&value), false),
                        _ if i == 0 => Cell::strong(value),
                        _ => Cell::text(value),
                    }
                })
                .collect();
            Row::new(cells).highlighted(state.drawer == r.id).with_primary_action("Edit")
        })
        .collect();
    let ids: Vec<i64> = visible.iter().map(|r| r.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let (select_ids, row_ids, open_ids, edit_ids) = (ids.clone(), ids.clone(), ids.clone(), ids.clone());
    let table = data_table::view_flat(
        theme,
        columns,
        &state.visible(),
        rows,
        Some(flags),
        move |i, on| Message::Selected(row_ids[i], on),
        move |on| Message::SelectAll(select_ids.clone(), on),
        move |i| Message::Open(open_ids[i]),
        move |i| Message::OpenForm(Some(edit_ids[i])),
    );
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * size + 1 },
        to: page * size + visible.len(),
        total,
        page,
        pages,
        page_size: size,
        page_sizes: &PAGE_SIZES,
        on_previous: Message::PrevPage,
        on_next: Message::GoToPage(page + 1),
        on_page_size: Box::new(Message::PageSizeChanged),
    });
    list_page::card(theme, table, footer)
}

// -- drawer and dialog -----------------------------------------------------

pub fn overlay<'a>(state: &'a State, theme: Theme, ctx: &Ctx) -> Option<Element<'a, Message>> {
    if state.columns_open {
        return Some(dialogs::columns(dialogs::Columns {
            theme,
            labels: &state.column_labels,
            visible: &state.column_visible,
            on_toggle: Box::new(Message::ColumnToggled),
            on_select_all: Message::SelectAllColumns,
            on_deselect_all: Message::DeselectAllColumns,
            on_reset: Message::ResetColumns,
            on_done: Message::ToggleColumns,
        }));
    }
    if let Some(form) = &state.form {
        return Some(form_dialog(state, form, theme, ctx));
    }
    let record = state.record(state.drawer?)?;
    Some(details_drawer(state, record, theme))
}

fn details_drawer<'a>(state: &'a State, r: &'a SetupRecord, theme: Theme) -> Element<'a, Message> {
    let id = r.id.unwrap_or_default();
    let list = state.list;
    let sing = list.singular();
    let info = setup_lists::info(list, r);
    let name = state.name_of(r);
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
        Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
    ];
    if list == SetupList::FixedAssets {
        if r.active {
            actions.push(Action::new("Record Depreciation", ButtonKind::Outline, Message::RecordDepreciation(id)));
        }
    } else if r.active {
        actions.push(Action::new("Set Inactive", ButtonKind::Outline, Message::SetActive(id, false)));
    } else {
        actions.push(Action::new("Set Active", ButtonKind::Outline, Message::SetActive(id, true)));
    }
    record_drawer::details(record_drawer::Details {
        theme,
        title: format!("{sing} Details"),
        initials: initials(&name),
        name,
        subtitle: format!("{sing} · {}", r.display_id),
        aside: vec![(icons::CALENDAR, info[0].1.clone()), (icons::FILE_PLAIN, info.get(1).map(|i| i.1.clone()).unwrap_or_default())],
        info_title: format!("{sing} Info"),
        info,
        status: Some((state.status_label(r).into(), State::tone(r))),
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

fn form_dialog<'a>(state: &'a State, form: &'a Form, theme: Theme, ctx: &Ctx) -> Element<'a, Message> {
    let list = state.list;
    let sing = list.singular();
    let adding = form.id.is_none();
    let service = lists(ctx);
    let mut fields: Vec<Field<'a, Message>> = list
        .fields()
        .iter()
        .enumerate()
        .map(|(i, f)| Field {
            label: f.label.to_string(),
            value: form.values.get(i).cloned().unwrap_or_default(),
            kind: if f.kind == Kind::Select { FieldKind::Select(service.options(f.options)) } else { FieldKind::Text },
            wide: false,
            required: f.required,
            on_input: Box::new(move |v| Message::FormField(i, v)),
        })
        .collect();
    if !adding && list != SetupList::FixedAssets {
        let (on, off) = list.statuses();
        fields.push(Field {
            label: "Status".into(),
            value: form.status.clone(),
            kind: FieldKind::Select(vec![on.into(), off.into()]),
            wide: false,
            required: false,
            on_input: Box::new(Message::FormStatus),
        });
    }
    dialogs::form(dialogs::Form {
        theme,
        title: format!("{} {sing}", if adding { "Add" } else { "Edit" }),
        subtitle: if adding { "Fill in the details below. Fields marked * are required." } else { "Update the details below." }.into(),
        fields,
        errors: form.errors.clone(),
        cancel: Message::CloseForm,
        save_label: if adding { format!("Add {sing}") } else { "Save Changes".to_string() },
        on_save: Message::Save,
    })
}

// -- the preview page ------------------------------------------------------

/// The artifact's basic preview (`mlPreviewBasic`): the record's facts as a
/// Field / Value table under the profile card.
fn preview_page<'a>(state: &'a State, r: &'a SetupRecord, theme: Theme) -> Element<'a, Message> {
    let id = r.id.unwrap_or_default();
    let list = state.list;
    let sing = list.singular();
    let facts = setup_lists::info(list, r);
    let name = state.name_of(r);
    let card_values: Vec<(String, String, Tone)> = facts.iter().skip(2).take(3).map(|(k, v)| (k.clone(), v.clone(), Tone::Plain)).collect();
    let content = record_preview::table(
        theme,
        &[("Field", false), ("Value", true)],
        facts.iter().map(|(k, v)| vec![k.clone(), v.clone()]).collect(),
        "Nothing to show here.",
    );
    let department = if list == SetupList::CostCenters { facts.get(2).map(|f| f.1.clone()) } else { None };
    let (off_label, off_message) = if r.active { ("Set Inactive", Message::SetActive(id, false)) } else { ("Set Active", Message::SetActive(id, true)) };
    let mut menu_items = vec![("Open details".to_string(), Message::Open(id))];
    if list != SetupList::FixedAssets {
        menu_items.push((off_label.to_string(), off_message));
    }
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: initials(&name),
        name: name.clone(),
        line1: format!("{sing} · {}", r.display_id),
        line2: "—".into(),
        line3: department.unwrap_or_else(|| "—".into()),
        chips: vec![("Fields".into(), facts.len())],
        key1: facts[0].clone(),
        key2: facts.get(1).cloned().unwrap_or_default(),
        risk: vec![("Status".into(), state.status_label(r).into(), State::tone(r))],
        card_title: sing.into(),
        card_sub: r.display_id.clone(),
        card_values,
        on_copy: Message::Copy(String::new()),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Primary, Message::OpenForm(Some(id))),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items,
        tabs: vec![("Details".into(), facts.len())],
        active_tab: 0,
        on_tab: Box::new(|_| Message::TogglePreviewMenu),
        content,
    });
    scrollable(
        container(column![list_page::title_block_owned(theme, format!("{sing} Preview"), name), preview].width(Length::Fill))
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
    use rusqlite::params;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone()).create_company(&Company::new("Acme", "PKR")).unwrap().id.unwrap();
        db.with_connection(|c| {
            for (code, name) in [
                ("1000", "Cash"),
                ("1320", "Plant & Machinery"),
                ("1390", "Accumulated Depreciation - Equipment"),
                ("2200", "Sales Tax Payable"),
                ("1150", "Sales Tax Recoverable (Input)"),
                ("6080", "Depreciation Expense"),
            ] {
                c.execute(
                    "INSERT INTO accounts(company_id, account_code, account_name, account_type) VALUES (?1, ?2, ?3, 'asset')",
                    params![company_id, code, name],
                )?;
            }
            c.execute(
                "INSERT INTO fiscal_periods (company_id, name, start_date, end_date, status) VALUES (?1, 'All', '2000-01-01', '2099-12-31', 'open')",
                params![company_id],
            )?;
            Ok(())
        })
        .unwrap();
        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: std::env::temp_dir().join(format!("memonbooks_setup_view_test_{:?}", std::thread::current().id())),
            uploads_dir: PathBuf::from("."),
        }
    }

    fn fill(state: &mut State, ctx: &Ctx, values: &[&str]) {
        update(state, Message::OpenForm(None), ctx);
        for (i, v) in values.iter().enumerate() {
            update(state, Message::FormField(i, v.to_string()), ctx);
        }
        update(state, Message::Save, ctx);
    }

    #[test]
    fn a_tax_rate_is_added_listed_edited_and_made_inactive() {
        let ctx = ctx();
        let mut state = load(&ctx, SetupList::TaxRates);
        fill(&mut state, &ctx, &["GST 18%", "18", "Both"]);
        assert!(state.form.is_none(), "{:?}", state.form);
        assert_eq!(state.records.len(), 1);
        assert_eq!(cell_text(&state, &state.records[0], 1), "18%");
        assert_eq!(state.message.as_deref(), Some("Tax Rate added."));
        let id = state.records[0].id.unwrap();
        update(&mut state, Message::OpenForm(Some(id)), &ctx);
        update(&mut state, Message::FormField(1, "17".into()), &ctx);
        update(&mut state, Message::FormStatus("Inactive".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.message.as_deref(), Some("Tax Rate saved."));
        assert!(!state.records[0].active);
        assert_eq!(state.records[0].values[1], "17");
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert!(filtered(&state).is_empty());
    }

    #[test]
    fn the_form_shows_the_rules_of_the_list() {
        let ctx = ctx();
        let mut state = load(&ctx, SetupList::TaxRates);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.form.as_ref().unwrap().errors.contains(&"Rate Name is required.".to_string()));
        update(&mut state, Message::FormField(0, "X".into()), &ctx);
        update(&mut state, Message::FormField(1, "150".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.form.as_ref().unwrap().errors[0].contains("must be between 0 and 100"));
        assert!(state.records.is_empty());
        // A new record starts with 0 and the first choice.
        update(&mut state, Message::OpenForm(None), &ctx);
        assert_eq!(state.form.as_ref().unwrap().values, vec!["", "0", "Sales"]);
    }

    #[test]
    fn a_department_in_use_by_a_cost_center_cannot_be_made_inactive() {
        let ctx = ctx();
        let mut depts = load(&ctx, SetupList::Departments);
        fill(&mut depts, &ctx, &["SAL", "Sales"]);
        let mut centers = load(&ctx, SetupList::CostCenters);
        fill(&mut centers, &ctx, &["CC1", "Showroom", "Sales"]);
        assert_eq!(centers.records.len(), 1);
        let id = depts.records[0].id.unwrap();
        update(&mut depts, Message::SetActive(id, false), &ctx);
        assert!(depts.records[0].active);
        assert!(depts.error.as_deref().unwrap().contains("Cost centers still use this department"));
    }

    #[test]
    fn the_drawer_opens_the_preview_and_the_form() {
        let ctx = ctx();
        let mut state = load(&ctx, SetupList::PaymentTerms);
        fill(&mut state, &ctx, &["Net 30", "30"]);
        let id = state.records[0].id.unwrap();
        update(&mut state, Message::Open(id), &ctx);
        assert_eq!(state.drawer, Some(id));
        update(&mut state, Message::OpenPreview(id), &ctx);
        assert_eq!((state.drawer, state.preview), (None, Some(id)));
        update(&mut state, Message::ClosePreview, &ctx);
        update(&mut state, Message::Open(id), &ctx);
        update(&mut state, Message::OpenForm(Some(id)), &ctx);
        assert_eq!((state.drawer, state.form.is_some()), (None, true));
    }

    #[test]
    fn a_fixed_asset_is_bought_and_depreciated() {
        let ctx = ctx();
        let mut cats = load(&ctx, SetupList::AssetCategories);
        fill(&mut cats, &ctx, &["Machinery", "Straight line", "20"]);
        assert_eq!(cats.records.len(), 1, "{:?}", cats.form);
        let mut assets = load(&ctx, SetupList::FixedAssets);
        fill(&mut assets, &ctx, &["Cutting Machine", "Machinery", "2026-01-05", "350000"]);
        assert!(assets.form.is_none(), "{:?}", assets.form);
        assert_eq!(cell_text(&assets, &assets.records[0], 0), "FA-001");
        let id = assets.records[0].id.unwrap();
        update(&mut assets, Message::RecordDepreciation(id), &ctx);
        assert_eq!(assets.message.as_deref(), Some("Depreciation posted."), "{:?}", assets.error);
    }

    #[test]
    fn switching_tabs_loads_that_list_and_searching_covers_every_column() {
        let ctx = ctx();
        let mut state = load(&ctx, SetupList::TaxRates);
        fill(&mut state, &ctx, &["GST 18%", "18", "Both"]);
        fill(&mut state, &ctx, &["Reduced 5%", "5", "Purchase"]);
        update(&mut state, Message::SearchChanged("purch".into()), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::Tab(5), &ctx);
        assert_eq!(state.list, SetupList::Departments);
        assert!(state.search.is_empty() && state.records.is_empty());
        assert_eq!(state.tab(), 5);
    }

    #[test]
    fn exporting_writes_the_visible_columns() {
        let ctx = ctx();
        let mut state = load(&ctx, SetupList::TaxRates);
        fill(&mut state, &ctx, &["GST 18%", "18", "Both"]);
        update(&mut state, Message::ColumnToggled(2), &ctx);
        update(&mut state, Message::ExportCsv, &ctx);
        let text = std::fs::read_to_string(ctx.export_dir.join("Tax_Rates.csv")).unwrap();
        assert!(text.starts_with("Rate Name,Percentage,Status"), "{text}");
        assert!(text.contains("GST 18%,18%,Active"));
    }

    #[test]
    fn every_screen_state_builds_in_both_themes() {
        let ctx = ctx();
        for (n, list) in setup_lists::ALL.into_iter().enumerate() {
            let mut state = load(&ctx, list);
            update(&mut state, Message::Tab(n), &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
            match list {
                SetupList::TaxRates => {
                    fill(&mut state, &ctx, &["GST 18%", "18", "Both"]);
                    fill(&mut state, &ctx, &["Zero", "0", "Sales"]);
                }
                SetupList::TaxCodes => {
                    fill(&mut state, &ctx, &["GST18", "Standard", "18", "Both", "Output Tax"]);
                    fill(&mut state, &ctx, &["GST5", "Reduced", "5", "Purchase", "Input Tax"]);
                }
                SetupList::AssetCategories => {
                    fill(&mut state, &ctx, &["Machinery", "Straight line", "20"]);
                    fill(&mut state, &ctx, &["Vehicles", "Reducing balance", "25"]);
                }
                SetupList::FixedAssets => {
                    let mut cats = load(&ctx, SetupList::AssetCategories);
                    fill(&mut cats, &ctx, &["Machinery", "Straight line", "20"]);
                    fill(&mut state, &ctx, &["Cutting Machine", "Machinery", "2026-01-05", "350000"]);
                    fill(&mut state, &ctx, &["Press", "Machinery", "2026-01-06", "1200"]);
                }
                SetupList::PaymentTerms => {
                    fill(&mut state, &ctx, &["Net 30", "30"]);
                    fill(&mut state, &ctx, &["Net 15", "15"]);
                }
                SetupList::Departments => {
                    fill(&mut state, &ctx, &["SAL", "Sales"]);
                    fill(&mut state, &ctx, &["OPS", "Operations"]);
                }
                SetupList::CostCenters => {
                    let mut depts = load(&ctx, SetupList::Departments);
                    fill(&mut depts, &ctx, &["SAL", "Sales"]);
                    fill(&mut state, &ctx, &["CC1", "Showroom", "Sales"]);
                    fill(&mut state, &ctx, &["CC2", "Counter", "Sales"]);
                }
                SetupList::Currencies => {
                    fill(&mut state, &ctx, &["USD", "US Dollar", "$", "280"]);
                    fill(&mut state, &ctx, &["EUR", "Euro", "E", "300"]);
                }
            }
            assert_eq!(state.records.len(), 2, "{}: {:?}", list.title(), state.form);
            let id = state.records[0].id.unwrap();
            state.selected.insert(id);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::Open(id), &ctx);
                assert!(overlay(&state, theme, &ctx).is_some());
                update(&mut state, Message::OpenForm(Some(id)), &ctx);
                assert!(overlay(&state, theme, &ctx).is_some());
                update(&mut state, Message::OpenForm(None), &ctx);
                update(&mut state, Message::Save, &ctx);
                assert!(overlay(&state, theme, &ctx).is_some(), "errors show in the dialog");
                update(&mut state, Message::CloseForm, &ctx);
                update(&mut state, Message::ToggleColumns, &ctx);
                assert!(overlay(&state, theme, &ctx).is_some(), "the column chooser is a dialog");
                update(&mut state, Message::ToggleColumns, &ctx);
                update(&mut state, Message::OpenPreview(id), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::TogglePreviewMenu, &ctx);
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::ClosePreview, &ctx);
            }
        }
    }
}
