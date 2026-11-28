//! Units of Measure, Item Categories and Stores (artifact `ML.units`,
//! `ML.cats`, `ML.stores` and their pages). Units are a list like Customers;
//! categories are a grid of picture cards (a favourite heart, a "+" that
//! adds an item to the category); stores are picture cards with city
//! filtering and a details panel. A card or row opens the record drawer,
//! Edit and Add use the form drawer, and the drawer's arrow opens the
//! full-page preview. The records live in the generic master list table.

use std::collections::{HashMap, HashSet};

use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::parties::initials;
use crate::backend::inventory::items::{self, category_usage, Usage};
use crate::backend::inventory::products::Product;
use crate::backend::master_lists::{ListKind, MasterListRepository, MasterRecord};
use crate::backend::services::inventory_service::InventoryService;
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{self, Action, Editor, Field, FieldKind, Kind as ButtonKind};
use crate::frontend::components::record_preview::{self, Tone};
use crate::frontend::components::tile_card::{self, CategoryCard, StoreCard, StorePanel};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::{
    button as button_style, confirmation, dropdown, fonts, icons, labels, list_page, panels, spacing, states, typography,
};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE: usize = 10;
const UNIT_COLUMNS: [&str; 5] = ["Code", "Name", "Description", "Items Using", "Status"];
const COL_USED: usize = 3;
/// `.ddsel`: the city filter.
const CITY_FILTER_WIDTH: f32 = 220.0;
const ALL_CITIES: &str = "All cities";

/// Which of the three lists the page shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Which {
    #[default]
    Units,
    Categories,
    Stores,
}

impl Which {
    pub fn list(self) -> ListKind {
        match self {
            Self::Units => ListKind::Units,
            Self::Categories => ListKind::Categories,
            Self::Stores => ListKind::Stores,
        }
    }

    /// The artifact's `ML.<key>.title`.
    pub fn title(self) -> &'static str {
        match self {
            Self::Units => "Units of Measure",
            Self::Categories => "Item Categories",
            Self::Stores => "Stores",
        }
    }

    fn subtitle(self) -> &'static str {
        match self {
            Self::Units => "Units used on items.",
            Self::Categories => "Groups for your items.",
            Self::Stores => "Shops and outlets.",
        }
    }

    /// `ML.<key>.sing`.
    fn sing(self) -> &'static str {
        match self {
            Self::Units => "Unit of Measure",
            Self::Categories => "Item Category",
            Self::Stores => "Store",
        }
    }

    fn add_label(self) -> &'static str {
        match self {
            Self::Units => "Add Unit of Measure",
            Self::Categories => "Add Item Category",
            Self::Stores => "Add Store",
        }
    }

    fn search_placeholder(self) -> &'static str {
        match self {
            Self::Units => "Search units of measure...",
            Self::Categories => "Search item categories...",
            Self::Stores => "Search stores...",
        }
    }

    /// `stA`: units and categories are made inactive, stores archived.
    fn off_label(self) -> &'static str {
        if self == Self::Stores {
            "Archived"
        } else {
            "Inactive"
        }
    }

    fn file(self) -> &'static str {
        match self {
            Self::Units => "units_export.csv",
            Self::Categories => "item_categories_export.csv",
            Self::Stores => "stores_export.csv",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    /// `None` while adding.
    pub id: Option<i64>,
    pub name: String,
    pub description: Editor,
    pub city: String,
    pub manager: String,
    pub phone: String,
    pub status: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Description,
    City,
    Manager,
    Phone,
    Status,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    pub which: Which,
    records: Vec<MasterRecord>,
    products: Vec<Product>,
    /// Items, stock and stock value per category name (lower case).
    categories: HashMap<String, Usage>,
    search: String,
    status_filter: StatusFilter,
    selected: HashSet<i64>,
    page: usize,
    page_size: usize,
    favourites: HashSet<i64>,
    city: String,
    /// The store whose panel is open.
    picked: Option<i64>,
    drawer: Option<i64>,
    form: Option<Form>,
    preview: Option<i64>,
    preview_menu: bool,
    trial_balance: Vec<crate::backend::accounting::trial_balance::TrialBalanceLine>,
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
    TogglePreviewMenu,
    Copy(String),
    OpenForm(Option<i64>),
    CloseForm,
    FormField(FormField, String),
    FormEdit(FormField, iced::widget::text_editor::Action),
    Save,
    SetActive(i64, bool),
    AskDelete(Vec<i64>),
    CancelDelete,
    ConfirmDelete,
    Selected(i64, bool),
    SelectAll(Vec<i64>, bool),
    BulkArchive,
    BulkRestore,
    ExportCsv,
    PageSizeChanged(usize),
    PrevPage,
    GoToPage(usize),
    SearchChanged(String),
    StatusFilterChanged(StatusFilter),
    ResetAll,
    Favourite(i64),
    City(String),
    Pick(i64),
    ClosePanel,
    /// The "+" on a category card: add an item in that category.
    AddItemFor(String),
}

impl State {
    fn rows_per_page(&self) -> usize {
        if self.page_size == 0 {
            DEFAULT_PAGE_SIZE
        } else {
            self.page_size
        }
    }

    fn record(&self, id: i64) -> Option<&MasterRecord> {
        self.records.iter().find(|r| r.id == Some(id))
    }

    /// The first record's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.records.first().and_then(|r| r.id)
    }

    /// Items using a unit or category (zero for a store).
    fn used_by(&self, r: &MasterRecord) -> usize {
        match self.which {
            Which::Units => items::using_unit(&self.products, &r.name),
            Which::Categories => self.usage(r).items,
            Which::Stores => 0,
        }
    }

    fn usage(&self, r: &MasterRecord) -> Usage {
        self.categories.get(&r.name.trim().to_lowercase()).copied().unwrap_or_default()
    }

    /// The label of a record's status (`Inactive` or `Archived` for an off one).
    fn status_label(&self, r: &MasterRecord) -> &'static str {
        if r.is_active() {
            "Active"
        } else {
            self.which.off_label()
        }
    }

    fn cities(&self) -> Vec<String> {
        let mut cities: Vec<String> = self.records.iter().map(|r| city_of(&field(r, 0))).filter(|c| c != "–").collect();
        cities.sort();
        cities.dedup();
        cities
    }

    fn city_now(&self) -> String {
        if self.cities().contains(&self.city) {
            self.city.clone()
        } else {
            ALL_CITIES.to_string()
        }
    }
}

/// The value of field `index` of a record (empty when it has none).
fn field(r: &MasterRecord, index: usize) -> String {
    r.values.get(index).cloned().unwrap_or_default()
}

/// `cityOf`: the part after the last comma, or a dash.
pub fn city_of(address: &str) -> String {
    let last = address.rsplit(',').next().unwrap_or("").trim();
    if last.is_empty() {
        "–".into()
    } else {
        last.to_string()
    }
}

/// `cityFull`: the last two comma parts, or a dash.
pub fn city_full(address: &str) -> String {
    let parts: Vec<&str> = address.split(',').collect();
    let from = parts.len().saturating_sub(2);
    let joined = parts[from..].join(",");
    let joined = joined.trim();
    if joined.is_empty() {
        "–".into()
    } else {
        joined.to_string()
    }
}

pub fn load(ctx: &Ctx, which: Which) -> State {
    let mut state = State { which, ..State::default() };
    refresh(&mut state, ctx);
    state
}

fn refresh(state: &mut State, ctx: &Ctx) {
    match MasterListRepository::new(ctx.db.clone()).list(ctx.company_id, state.which.list()) {
        Ok(records) => state.records = records,
        Err(err) => state.error = Some(err.to_string()),
    }
    state.products = InventoryService::new(ctx.db.clone()).list_products(ctx.company_id).unwrap_or_default();
    if state.which == Which::Categories {
        let catalog = items::ItemCatalog::new(ctx.db.clone());
        let names = catalog.category_names(ctx.company_id).unwrap_or_default();
        let stock = catalog.stock(ctx.company_id).unwrap_or_default();
        state.categories = category_usage(&state.products, &names, &stock);
    }
}

fn form_of(state: &State, id: Option<i64>) -> Form {
    match id.and_then(|id| state.record(id)) {
        Some(r) => Form {
            id: r.id,
            name: r.name.clone(),
            description: Editor::new(&field(r, 0)),
            city: field(r, 0),
            manager: field(r, 1),
            phone: field(r, 2),
            status: state.status_label(r).into(),
            errors: Vec::new(),
        },
        None => Form { status: "Active".into(), ..Form::default() },
    }
}

/// Checks the form and builds the record it describes, or lists what is
/// wrong: a name is required and unique; a store needs a city.
fn record_from(form: &Form, state: &State, company_id: i64) -> Result<MasterRecord, Vec<String>> {
    let mut errors = Vec::new();
    let name = form.name.trim();
    if name.is_empty() {
        errors.push("Name is required.".to_string());
    } else if state.records.iter().any(|r| r.id != form.id && r.name.trim().eq_ignore_ascii_case(name)) {
        errors.push(format!("A {} with this name already exists.", state.which.sing().to_lowercase()));
    }
    if state.which == Which::Stores && form.city.trim().is_empty() {
        errors.push("City / Address is required.".to_string());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut record = form
        .id
        .and_then(|id| state.record(id))
        .cloned()
        .unwrap_or_else(|| MasterRecord::new(company_id, state.which.list()));
    record.name = name.to_string();
    record.values = match state.which {
        Which::Stores => vec![form.city.trim().into(), form.manager.trim().into(), form.phone.trim().into()],
        _ => vec![form.description.text().trim().to_string()],
    };
    record.status = if form.status == "Active" || form.id.is_none() { "Active" } else { "Archived" }.into();
    record.validate().map_err(|e| vec![e.to_string()])?;
    Ok(record)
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
            state.preview_menu = false;
            state.trial_balance = crate::backend::repositories::accounting_repository::AccountingRepository::new(ctx.db.clone())
                .trial_balance_as_of(ctx.company_id, chrono::Utc::now().date_naive())
                .map(|tb| tb.lines)
                .unwrap_or_default();
        }
        Message::ClosePreview => {
            state.preview = None;
            state.preview_menu = false;
        }
        Message::TogglePreviewMenu => state.preview_menu = !state.preview_menu,
        Message::Copy(_) | Message::AddItemFor(_) => {}
        Message::OpenForm(id) => {
            state.drawer = None;
            state.preview_menu = false;
            state.form = Some(form_of(state, id));
        }
        Message::CloseForm => state.form = None,
        Message::FormField(which, value) => {
            if let Some(form) = &mut state.form {
                match which {
                    FormField::Name => form.name = value,
                    FormField::City => form.city = value,
                    FormField::Manager => form.manager = value,
                    FormField::Phone => form.phone = value,
                    FormField::Status => form.status = value,
                    FormField::Description => {}
                }
            }
        }
        Message::FormEdit(_, action) => {
            if let Some(form) = &mut state.form {
                form.description.perform(action);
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
        Message::BulkArchive => set_selected_active(state, ctx, false),
        Message::BulkRestore => set_selected_active(state, ctx, true),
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
            state.city = ALL_CITIES.into();
            state.page = 0;
        }
        Message::Favourite(id) => {
            if !state.favourites.remove(&id) {
                state.favourites.insert(id);
            }
        }
        Message::City(city) => state.city = city,
        Message::Pick(id) => state.picked = Some(id),
        Message::ClosePanel => state.picked = None,
    }
}

fn save(state: &mut State, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let record = match record_from(&form, state, ctx.company_id) {
        Ok(record) => record,
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
            return;
        }
    };
    match MasterListRepository::new(ctx.db.clone()).save(&record) {
        Ok(saved) => {
            state.message = Some(format!("{} saved.", saved.name));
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
    let repo = MasterListRepository::new(ctx.db.clone());
    let ids = std::mem::take(&mut state.confirm_delete);
    let (mut deleted, mut kept) = (0, Vec::new());
    for id in ids {
        let Some(record) = state.record(id).cloned() else { continue };
        if state.used_by(&record) > 0 {
            kept.push(format!("{}: it is still used by items", record.name));
            continue;
        }
        match repo.delete(ctx.company_id, id) {
            Ok(()) => {
                deleted += 1;
                state.selected.remove(&id);
            }
            Err(err) => kept.push(format!("{}: {err}", record.name)),
        }
    }
    refresh(state, ctx);
    if kept.is_empty() {
        state.message = Some(format!("Deleted {deleted}."));
    } else {
        state.error = Some(format!("Deleted {deleted}; kept {}", kept.join("; ")));
    }
}

fn set_selected_active(state: &mut State, ctx: &Ctx, active: bool) {
    state.message = None;
    state.error = None;
    let repo = MasterListRepository::new(ctx.db.clone());
    let mut changed = 0;
    let mut failures = Vec::new();
    for id in state.selected.clone() {
        let Some(record) = state.record(id).cloned() else { continue };
        if record.is_active() == active {
            continue;
        }
        let mut updated = record;
        updated.status = if active { "Active" } else { "Archived" }.into();
        match repo.save(&updated) {
            Ok(_) => changed += 1,
            Err(err) => failures.push(err.to_string()),
        }
    }
    refresh(state, ctx);
    let verb = if active { "Restored" } else { "Set inactive:" };
    let verb = if state.which == Which::Stores && !active { "Archived" } else { verb };
    if failures.is_empty() {
        state.message = Some(format!("{verb} {changed}."));
    } else {
        state.error = Some(format!("{verb} {changed}; {}", failures.join("; ")));
    }
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    let chosen: Vec<&MasterRecord> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.records.iter().filter(|r| r.id.is_some_and(|id| state.selected.contains(&id))).collect()
    };
    let (headers, rows) = export_rows(state, &chosen);
    let path = ctx.export_path(state.which.file());
    match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} record(s) to {}", chosen.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn export_rows(state: &State, chosen: &[&MasterRecord]) -> (Vec<&'static str>, Vec<Vec<String>>) {
    match state.which {
        Which::Units | Which::Categories => (
            vec!["Code", "Name", "Description", "Items Using", "Status"],
            chosen
                .iter()
                .map(|r| vec![r.code.clone(), r.name.clone(), field(r, 0), state.used_by(r).to_string(), state.status_label(r).to_string()])
                .collect(),
        ),
        Which::Stores => (
            vec!["Store ID", "Name", "City / Address", "Manager", "Phone", "Status"],
            chosen
                .iter()
                .map(|r| vec![r.code.clone(), r.name.clone(), field(r, 0), field(r, 1), field(r, 2), state.status_label(r).to_string()])
                .collect(),
        ),
    }
}

/// The records passing the tab, the city and the search.
fn filtered(state: &State) -> Vec<&MasterRecord> {
    let query = state.search.trim().to_lowercase();
    let city = state.city_now();
    state
        .records
        .iter()
        .filter(|r| state.status_filter.matches(r.is_active()))
        .filter(|r| state.which != Which::Stores || city == ALL_CITIES || city_of(&field(r, 0)) == city)
        .filter(|r| {
            query.is_empty()
                || r.code.to_lowercase().contains(&query)
                || r.name.to_lowercase().contains(&query)
                || r.values.iter().any(|v| v.to_lowercase().contains(&query))
        })
        .collect()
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

fn bar(state: &State, theme: Theme) -> Element<'_, Message> {
    let active = state.records.iter().filter(|r| r.is_active()).count();
    list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.records.len())),
            ("Active".into(), Some(active)),
            (state.which.off_label().into(), Some(state.records.len() - active)),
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
        search_placeholder: state.which.search_placeholder(),
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ResetAll,
        on_export: Message::ExportCsv,
        add_label: state.which.add_label(),
        on_add: Message::OpenForm(None),
        columns_button: false,
        after_search: None,
        leading_tools: Vec::new(),
    })
}

/// "N selected" with the bulk buttons, when anything is ticked.
fn bulk_bar(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if state.selected.is_empty() {
        return None;
    }
    let bulk = |label: &'static str| iced::widget::button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
    let off = if state.which == Which::Stores { "Archive Selected" } else { "Set Inactive" };
    let on = if state.which == Which::Stores { "Restore Selected" } else { "Set Active" };
    Some(
        row![
            text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
            bulk(off).style(button_style::neutral(theme)).on_press(Message::BulkArchive),
            bulk(on).style(button_style::neutral(theme)).on_press(Message::BulkRestore),
            bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::AskDelete(state.selected.iter().copied().collect())),
        ]
        .spacing(spacing::SPACE_12)
        .align_y(iced::Alignment::Center)
        .into(),
    )
}

fn notes(state: &State, theme: Theme) -> Vec<Element<'_, Message>> {
    let mut out = Vec::new();
    if let Some(message) = &state.message {
        out.push(text(message.clone()).color(theme.positive_front()).into());
    }
    if let Some(error) = &state.error {
        out.push(text(error.clone()).color(theme.negative_front()).into());
    }
    out
}

fn list(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut content = column![bar(state, theme)].spacing(spacing::SPACE_16);
    if let Some(bulk) = bulk_bar(state, theme) {
        content = content.push(bulk);
    }
    content = content.push(match state.which {
        Which::Units => units_table(state, theme),
        Which::Categories => categories_card(state, theme),
        Which::Stores => stores_card(state, theme),
    });
    for note in notes(state, theme) {
        content = content.push(note);
    }
    scrollable(
        container(column![list_page::title_block(theme, state.which.title(), state.which.subtitle()), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

fn units_table(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let total = found.len();
    let size = state.rows_per_page();
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<&MasterRecord> = found.iter().skip(page * size).take(size).copied().collect();
    let columns: Vec<ColumnDef> = UNIT_COLUMNS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let c = ColumnDef::new(label, Length::FillPortion(if i == 2 { 5 } else { 3 }));
            if i == COL_USED {
                c.right()
            } else {
                c
            }
        })
        .collect();
    let rows: Vec<Row> = visible
        .iter()
        .map(|r| {
            Row::new(vec![
                Cell::strong(r.code.clone()),
                Cell::text(r.name.clone()),
                Cell::text(dash(&field(r, 0))),
                Cell::text(state.used_by(r).to_string()),
                status_cell(state, r),
            ])
            .highlighted(state.drawer == r.id)
        })
        .collect();
    let ids: Vec<i64> = visible.iter().map(|r| r.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let (select_ids, row_ids, open_ids) = (ids.clone(), ids.clone(), ids.clone());
    let table = data_table::view_flat(
        theme,
        columns,
        &[true; 5],
        rows,
        Some(flags),
        move |i, on| Message::Selected(row_ids[i], on),
        move |on| Message::SelectAll(select_ids.clone(), on),
        move |i| Message::Open(open_ids[i]),
        |_| Message::Open(0),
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

fn status_cell(state: &State, r: &MasterRecord) -> Cell {
    Cell::status(state.status_label(r), if r.is_active() { BadgeTone::Positive } else { BadgeTone::Neutral })
}

fn dash(value: &str) -> String {
    if value.trim().is_empty() {
        "—".into()
    } else {
        value.to_string()
    }
}

/// The card that holds a grid: 20 px padding, the "N of M" count on top.
fn grid_card<'a>(theme: Theme, count: String, body: Element<'a, Message>) -> Element<'a, Message> {
    container(column![labels::muted(theme, count, typography::caption()), body].spacing(spacing::SPACE_16))
        .padding(spacing::CARD_PAD)
        .width(Length::Fill)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

fn none_found<'a>(theme: Theme, what: &'a str) -> Element<'a, Message> {
    labels::muted(theme, format!("No {what} found. Try a different search or filter."), typography::caption()).into()
}

fn categories_card(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut found = filtered(state);
    found.sort_by_key(|r| !r.id.is_some_and(|id| state.favourites.contains(&id)));
    let count = format!("{} of {} categor{}", found.len(), state.records.len(), if state.records.len() == 1 { "y" } else { "ies" });
    if found.is_empty() {
        return grid_card(theme, count, none_found(theme, "categories"));
    }
    let mut grid = row![].spacing(spacing::SPACE_16);
    for r in found {
        let id = r.id.unwrap_or_default();
        let usage = state.usage(r);
        let index = state.records.iter().position(|x| x.id == r.id).unwrap_or_default();
        grid = grid.push(tile_card::category(CategoryCard {
            theme,
            width: tile_card::CATEGORY_MIN_WIDTH + spacing::SPACE_5,
            tone: index,
            value: money(&usage.value.round_dp(0).to_string()),
            name: r.name.clone(),
            code: r.code.clone(),
            inactive: (!r.is_active()).then(|| state.status_label(r).to_string()),
            meta: format!("{} item{} · {} in stock", usage.items, if usage.items == 1 { "" } else { "s" }, group(usage.stock)),
            favourite: state.favourites.contains(&id),
            checked: state.selected.contains(&id),
            on_open: Message::Open(id),
            on_check: Box::new(move |on| Message::Selected(id, on)),
            on_add: Message::AddItemFor(r.name.clone()),
            on_favourite: Message::Favourite(id),
        }));
    }
    grid_card(theme, count, grid.wrap().into())
}

/// A whole number with thousands separators (`2,010`).
fn group(value: Decimal) -> String {
    let digits = value.round_dp(0).abs().to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    if value.is_sign_negative() && !value.is_zero() {
        out.insert(0, '-');
    }
    out
}

fn stores_card(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let count = format!("{} of {} store(s)", found.len(), state.records.len());
    let cities = state.cities();
    let mut options = vec![ALL_CITIES.to_string()];
    options.extend(cities);
    let selected = state.city_now();
    let filter = container(dropdown::form_select(theme, options, Some(selected), Message::City)).width(Length::Fixed(CITY_FILTER_WIDTH));
    let mut body = column![filter].spacing(spacing::SPACE_12);
    if found.is_empty() {
        body = body.push(none_found(theme, "stores"));
    } else {
        let mut grid = row![].spacing(spacing::SPACE_14);
        for r in &found {
            let id = r.id.unwrap_or_default();
            let index = state.records.iter().position(|x| x.id == r.id).unwrap_or_default();
            grid = grid.push(tile_card::store(StoreCard {
                theme,
                tone: index,
                name: r.name.clone(),
                city: city_full(&field(r, 0)),
                inactive: (!r.is_active()).then(|| state.status_label(r).to_string()),
                selected: state.picked == Some(id),
                checked: state.selected.contains(&id),
                on_pick: Message::Pick(id),
                on_check: Box::new(move |on| Message::Selected(id, on)),
            }));
        }
        body = body.push(grid.wrap());
    }
    if let Some(r) = state.picked.and_then(|id| found.iter().find(|r| r.id == Some(id))) {
        let id = r.id.unwrap_or_default();
        let index = state.records.iter().position(|x| x.id == r.id).unwrap_or_default();
        body = body.push(tile_card::store_panel(StorePanel {
            theme,
            tone: index,
            name: r.name.clone(),
            stats: store_stats(state, r),
            on_close: Message::ClosePanel,
            on_details: Message::Open(id),
            on_edit: Message::OpenForm(Some(id)),
        }));
    }
    grid_card(theme, count, body.into())
}

fn store_stats(state: &State, r: &MasterRecord) -> Vec<(String, String)> {
    vec![
        ("Manager".into(), dash_short(&field(r, 1))),
        ("Phone".into(), dash_short(&field(r, 2))),
        ("City".into(), city_full(&field(r, 0))),
        ("Code".into(), r.code.clone()),
        ("Status".into(), state.status_label(r).into()),
    ]
}

fn dash_short(value: &str) -> String {
    if value.trim().is_empty() {
        "–".into()
    } else {
        value.to_string()
    }
}

// -- drawers and dialogs --------------------------------------------------

pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.confirm_delete.is_empty() {
        let what = if state.confirm_delete.len() == 1 {
            state.record(state.confirm_delete[0]).map(|r| r.name.clone()).unwrap_or_default()
        } else {
            format!("{} records", state.confirm_delete.len())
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
        return Some(form_drawer(state, form, theme));
    }
    let record = state.record(state.drawer?)?;
    Some(details_drawer(state, record, theme))
}

/// The artifact's `drawer(...).head`: the labelled facts of a record.
fn head(state: &State, r: &MasterRecord) -> Vec<(String, String)> {
    match state.which {
        Which::Units | Which::Categories => vec![
            ("Code".into(), r.code.clone()),
            ("Description".into(), dash(&field(r, 0))),
            ("Items using it".into(), state.used_by(r).to_string()),
        ],
        Which::Stores => vec![
            ("Manager".into(), dash(&field(r, 1))),
            ("Phone".into(), dash(&field(r, 2))),
            ("City".into(), city_full(&field(r, 0))),
            ("Code".into(), r.code.clone()),
        ],
    }
}

fn details_drawer<'a>(state: &'a State, r: &'a MasterRecord, theme: Theme) -> Element<'a, Message> {
    let id = r.id.unwrap_or_default();
    let info = head(state, r);
    let which = state.which;
    let off = if which == Which::Stores { ("Archive", "Restore") } else { ("Set Inactive", "Set Active") };
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
        Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
    ];
    actions.push(if r.is_active() {
        Action::new(off.0, ButtonKind::Outline, Message::SetActive(id, false))
    } else {
        Action::new(off.1, ButtonKind::Outline, Message::SetActive(id, true))
    });
    actions.push(Action::new("Delete", ButtonKind::Destructive, Message::AskDelete(vec![id])));
    record_drawer::details(record_drawer::Details {
        theme,
        title: format!("{} Details", which.sing()),
        initials: initials(&r.name),
        name: r.name.clone(),
        subtitle: format!("{} · {}", which.sing(), r.code),
        aside: vec![(icons::CALENDAR, info[0].1.clone()), (icons::FILE_PLAIN, info[1].1.clone())],
        info_title: format!("{} Info", which.sing()),
        info,
        status: Some((state.status_label(r).into(), if r.is_active() { BadgeTone::Positive } else { BadgeTone::Neutral })),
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

fn form_drawer<'a>(state: &'a State, form: &'a Form, theme: Theme) -> Element<'a, Message> {
    let which = state.which;
    let text_field = |label: &str, value: &str, wide: bool, required: bool, f: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Text,
        wide,
        required,
        on_input: Box::new(move |v| Message::FormField(f, v)),
    };
    let mut fields = Vec::new();
    match which {
        Which::Stores => {
            fields.push(text_field("Store Name", &form.name, false, true, FormField::Name));
            fields.push(text_field("City / Address", &form.city, false, true, FormField::City));
            fields.push(text_field("Manager", &form.manager, false, false, FormField::Manager));
            fields.push(text_field("Phone", &form.phone, false, false, FormField::Phone));
        }
        _ => {
            fields.push(text_field("Name", &form.name, true, true, FormField::Name));
            fields.push(Field {
                label: "Description".into(),
                value: String::new(),
                kind: FieldKind::Area(&form.description, Box::new(|a| Message::FormEdit(FormField::Description, a))),
                wide: true,
                required: false,
                on_input: Box::new(|_| Message::CloseForm),
            });
        }
    }
    if form.id.is_some() {
        fields.push(Field {
            label: "Status".into(),
            value: form.status.clone(),
            kind: FieldKind::Select(vec!["Active".into(), which.off_label().into()]),
            wide: false,
            required: false,
            on_input: Box::new(|v| Message::FormField(FormField::Status, v)),
        });
    }
    let name = form.name.trim();
    let adding = form.id.is_none();
    let sing = which.sing();
    record_drawer::form(record_drawer::Form {
        theme,
        title: format!("{} {sing}", if adding { "Add" } else { "Edit" }),
        initials: if name.is_empty() { "+".into() } else { initials(name) },
        name: if name.is_empty() { format!("{} {}", if adding { "New" } else { "Edit" }, sing.to_lowercase()) } else { name.to_string() },
        subtitle: form.id.and_then(|id| state.record(id)).map(|r| r.code.clone()).unwrap_or_else(|| format!("New {}", sing.to_lowercase())),
        section_title: format!("{sing} Info"),
        fields,
        tabs: Vec::new(),
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseForm),
        on_next: Message::CloseForm,
        tab_fields: Vec::new(),
        errors: form.errors.clone(),
        actions: vec![
            Action::new("Cancel", ButtonKind::Outline, Message::CloseForm),
            Action::new(if adding { format!("Save {sing}") } else { "Save Changes".to_string() }, ButtonKind::Primary, Message::Save),
        ],
        on_close: Message::CloseForm,
    })
}

// -- the preview page ------------------------------------------------------

/// The artifact's basic preview (`mlPreviewBasic`): the record's facts as a
/// Field / Value table under the profile card.
fn preview_page<'a>(state: &'a State, r: &'a MasterRecord, theme: Theme) -> Element<'a, Message> {
    let id = r.id.unwrap_or_default();
    let facts = head(state, r);
    let which = state.which;
    let pool: Vec<(String, String)> = facts.iter().skip(2).cloned().collect();
    let card_values: Vec<(String, String, Tone)> = pool.iter().take(3).map(|(k, v)| (k.clone(), v.clone(), Tone::Plain)).collect();
    let content = record_preview::table(
        theme,
        &[("Field", false), ("Value", true)],
        facts.iter().map(|(k, v)| vec![k.clone(), v.clone()]).collect(),
        "Nothing to show here.",
    );
    let off = if which == Which::Stores { ("Archive", "Restore") } else { ("Set Inactive", "Set Active") };
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: initials(&r.name),
        name: r.name.clone(),
        line1: format!("{} · {}", which.sing(), r.code),
        line2: if which == Which::Stores { dash(&field(r, 2)) } else { "—".into() },
        line3: if which == Which::Stores { dash(&field(r, 0)) } else { "—".into() },
        chips: vec![("Fields".into(), facts.len())],
        key1: (facts[0].0.clone(), facts[0].1.clone()),
        key2: (facts[1].0.clone(), facts[1].1.clone()),
        risk: vec![("Status".into(), state.status_label(r).into(), if r.is_active() { BadgeTone::Positive } else { BadgeTone::Neutral })],
        card_title: which.sing().into(),
        card_sub: r.code.clone(),
        card_values,
        on_copy: Message::Copy(field(r, 2)),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Primary, Message::OpenForm(Some(id))),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![
            ("Open details".into(), Message::Open(id)),
            if r.is_active() { (off.0.into(), Message::SetActive(id, false)) } else { (off.1.into(), Message::SetActive(id, true)) },
        ],
        tabs: vec![("Details".into(), facts.len())],
        active_tab: 0,
        on_tab: Box::new(|_| Message::TogglePreviewMenu),
        content,
    });
    scrollable(
        container(column![list_page::title_block_owned(theme, format!("{} Preview", which.sing()), r.name.clone()), preview].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::inventory::products::Product;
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
            export_dir: std::env::temp_dir().join(format!("memonbooks_lists_view_test_{:?}", std::thread::current().id())),
            uploads_dir: PathBuf::from("."),
        }
    }

    fn add(state: &mut State, ctx: &Ctx, name: &str) {
        update(state, Message::OpenForm(None), ctx);
        update(state, Message::FormField(FormField::Name, name.into()), ctx);
        if state.which == Which::Stores {
            update(state, Message::FormField(FormField::City, "Gulberg III, Lahore".into()), ctx);
        }
        update(state, Message::Save, ctx);
    }

    #[test]
    fn cities_come_from_the_end_of_the_address() {
        assert_eq!(city_of("Clifton, Karachi"), "Karachi");
        assert_eq!(city_full("Block 4, Clifton, Karachi"), "Clifton, Karachi");
        assert_eq!(city_full("Karachi"), "Karachi");
        assert_eq!(city_of(""), "–");
        assert_eq!(city_full(" "), "–");
    }

    #[test]
    fn a_name_is_required_unique_and_a_store_needs_a_city() {
        let ctx = ctx();
        let mut units = load(&ctx, Which::Units);
        update(&mut units, Message::OpenForm(None), &ctx);
        update(&mut units, Message::Save, &ctx);
        assert_eq!(units.form.as_ref().unwrap().errors, vec!["Name is required.".to_string()]);
        add(&mut units, &ctx, "Pcs");
        add(&mut units, &ctx, "pcs");
        assert_eq!(units.records.len(), 1);
        assert!(units.form.as_ref().unwrap().errors[0].contains("already exists"));

        let mut stores = load(&ctx, Which::Stores);
        update(&mut stores, Message::OpenForm(None), &ctx);
        update(&mut stores, Message::FormField(FormField::Name, "Clifton Outlet".into()), &ctx);
        update(&mut stores, Message::Save, &ctx);
        assert!(stores.form.as_ref().unwrap().errors.contains(&"City / Address is required.".to_string()));
        assert!(stores.records.is_empty());
    }

    #[test]
    fn a_saved_unit_keeps_its_description_and_codes_count_up() {
        let ctx = ctx();
        let mut state = load(&ctx, Which::Units);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::FormField(FormField::Name, "Meter".into()), &ctx);
        let paste = iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(std::sync::Arc::new("Length\nin metres".to_string())));
        update(&mut state, Message::FormEdit(FormField::Description, paste), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.form.is_none());
        assert_eq!(state.records[0].code, "UOM-01");
        assert_eq!(load(&ctx, Which::Units).records[0].values[0], "Length\nin metres");
        add(&mut state, &ctx, "Box");
        assert_eq!(state.records[1].code, "UOM-02");
    }

    #[test]
    fn a_unit_or_category_in_use_cannot_be_deleted_but_a_free_one_can() {
        let ctx = ctx();
        let mut state = load(&ctx, Which::Units);
        add(&mut state, &ctx, "Set");
        add(&mut state, &ctx, "Roll");
        let mut product = Product::new(ctx.company_id, "ITM-001", "Bedsheet");
        product.unit_of_measure = "Set".into();
        InventoryService::new(ctx.db.clone()).create_product(&product).unwrap();
        refresh(&mut state, &ctx);
        let id_of = |name: &str| state.records.iter().find(|r| r.name == name).and_then(|r| r.id).unwrap();
        let (set, roll) = (id_of("Set"), id_of("Roll"));
        assert_eq!(state.used_by(state.records.iter().find(|r| r.name == "Set").unwrap()), 1);
        update(&mut state, Message::AskDelete(vec![set, roll]), &ctx);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert_eq!(state.records.len(), 1, "Roll went, Set stayed");
        assert!(state.error.as_deref().unwrap().contains("still used by items"));
    }

    #[test]
    fn categories_count_their_items_and_stock_value() {
        let ctx = ctx();
        let mut state = load(&ctx, Which::Categories);
        add(&mut state, &ctx, "Fabric");
        let catalog = items::ItemCatalog::new(ctx.db.clone());
        let mut product = Product::new(ctx.company_id, "ITM-001", "Roll");
        product.category_id = catalog.category_id(ctx.company_id, "Fabric").unwrap();
        product.cost_price = rust_decimal_macros::dec!(100);
        let id = InventoryService::new(ctx.db.clone()).create_product(&product).unwrap().id.unwrap();
        let wh = crate::backend::repositories::inventory_repository::InventoryRepository::new(ctx.db.clone())
            .create_warehouse(&crate::backend::inventory::warehouses::Warehouse::new(ctx.company_id, "W", "WH-01"))
            .unwrap()
            .id
            .unwrap();
        crate::backend::repositories::inventory_repository::InventoryRepository::new(ctx.db.clone())
            .record_movement(&crate::backend::inventory::stock_movements::StockMovement::new(
                ctx.company_id,
                id,
                wh,
                chrono::Utc::now().date_naive(),
                crate::backend::inventory::stock_movements::MovementType::Purchase,
                rust_decimal_macros::dec!(4),
            ))
            .unwrap();
        refresh(&mut state, &ctx);
        let usage = state.usage(&state.records[0]);
        assert_eq!((usage.items, usage.stock, usage.value), (1, rust_decimal_macros::dec!(4), rust_decimal_macros::dec!(400)));
    }

    #[test]
    fn the_drawer_leads_to_edit_preview_inactive_and_delete() {
        let ctx = ctx();
        let mut state = load(&ctx, Which::Units);
        add(&mut state, &ctx, "Pcs");
        let id = state.records[0].id.unwrap();
        update(&mut state, Message::Open(id), &ctx);
        assert_eq!(state.drawer, Some(id));
        update(&mut state, Message::SetActive(id, false), &ctx);
        assert!(!state.records[0].is_active());
        assert_eq!(state.status_label(&state.records[0]), "Inactive");
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert!(filtered(&state).is_empty());
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::OpenPreview(id), &ctx);
        assert_eq!((state.drawer, state.preview), (None, Some(id)));
        update(&mut state, Message::ClosePreview, &ctx);
        update(&mut state, Message::AskDelete(vec![id]), &ctx);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert!(state.records.is_empty());
    }

    #[test]
    fn stores_filter_by_city_and_open_a_panel() {
        let ctx = ctx();
        let mut state = load(&ctx, Which::Stores);
        add(&mut state, &ctx, "Gulberg Shop");
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::FormField(FormField::Name, "Clifton Outlet".into()), &ctx);
        update(&mut state, Message::FormField(FormField::City, "Clifton, Karachi".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.cities(), vec!["Karachi".to_string(), "Lahore".to_string()]);
        update(&mut state, Message::City("Karachi".into()), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::City("Nowhere".into()), &ctx);
        assert_eq!(filtered(&state).len(), 2, "an unknown city falls back to all");
        let id = state.records[0].id.unwrap();
        update(&mut state, Message::Pick(id), &ctx);
        assert_eq!(state.picked, Some(id));
        update(&mut state, Message::ClosePanel, &ctx);
        assert_eq!(state.picked, None);
    }

    #[test]
    fn exporting_writes_the_columns_of_the_list() {
        let ctx = ctx();
        let mut state = load(&ctx, Which::Stores);
        add(&mut state, &ctx, "Gulberg Shop");
        update(&mut state, Message::ExportCsv, &ctx);
        let text = std::fs::read_to_string(ctx.export_dir.join("stores_export.csv")).unwrap();
        assert!(text.starts_with("Store ID,Name,City / Address,Manager,Phone,Status"));
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn grouping_a_quantity_adds_thousands_separators() {
        assert_eq!(group(rust_decimal_macros::dec!(2010)), "2,010");
        assert_eq!(group(rust_decimal_macros::dec!(0)), "0");
        assert_eq!(group(rust_decimal_macros::dec!(-1200)), "-1,200");
    }

    #[test]
    fn every_screen_state_builds_in_both_themes() {
        let ctx = ctx();
        for which in [Which::Units, Which::Categories, Which::Stores] {
            let mut state = load(&ctx, which);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
            add(&mut state, &ctx, "Alpha");
            add(&mut state, &ctx, "Beta");
            let id = state.records[0].id.unwrap();
            state.selected.insert(id);
            update(&mut state, Message::Pick(id), &ctx);
            update(&mut state, Message::Favourite(id), &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::Open(id), &ctx);
                assert!(overlay(&state, theme).is_some());
                update(&mut state, Message::OpenForm(Some(id)), &ctx);
                assert!(overlay(&state, theme).is_some());
                update(&mut state, Message::OpenForm(None), &ctx);
                assert!(overlay(&state, theme).is_some());
                update(&mut state, Message::CloseForm, &ctx);
                update(&mut state, Message::AskDelete(vec![id]), &ctx);
                assert!(overlay(&state, theme).is_some());
                update(&mut state, Message::CancelDelete, &ctx);
                update(&mut state, Message::SetActive(id, false), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::SetActive(id, true), &ctx);
                update(&mut state, Message::OpenPreview(id), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::TogglePreviewMenu, &ctx);
                let _: Element<'_, Message> = view(&state, theme);
                update(&mut state, Message::ClosePreview, &ctx);
            }
        }
    }
}
