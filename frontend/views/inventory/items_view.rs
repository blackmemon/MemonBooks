//! Items / Products (artifact `ML.items`): a list like Customers with the
//! record drawer (Pricing and Stock tabs), the Add/Edit drawer, and the
//! full-page preview. Category and unit come from the Item Categories and
//! Units of Measure lists; the reorder level and the wholesale price are
//! kept on the product. Quantities on hand come from stock movements.

use std::collections::{HashMap, HashSet};

use iced::widget::{column, container, row, scrollable, text};
use iced::{Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::parties::initials;
use crate::backend::inventory::items::{self, StockLevel};
use crate::backend::inventory::products::Product;
use crate::backend::master_lists::{ListKind, MasterListRepository};
use crate::backend::services::inventory_service::InventoryService;
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{self, Action, Field, FieldKind, Kind as ButtonKind, Tile};
use crate::frontend::components::record_preview::{self, Tone};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::{button as button_style, confirmation, fonts, icons, list_page, spacing, typography};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE: usize = 10;
const COLUMNS: [&str; 11] = [
    "Code", "Name", "Category", "Unit", "Cost Price", "Sale Price", "Stock Qty", "Reorder Level", "Status", "Wholesale Price", "Stock Value",
];
const PORTIONS: [u16; 11] = [5, 6, 4, 3, 4, 4, 3, 3, 3, 4, 4];
const COL_COST: usize = 4;
const COL_VALUE: usize = 10;
const TABS: [&str; 2] = ["Pricing", "Stock"];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    /// `None` while adding.
    pub id: Option<i64>,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub cost: String,
    pub sale: String,
    pub wholesale: String,
    pub reorder: String,
    pub status: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Category,
    Unit,
    Cost,
    Sale,
    Wholesale,
    Reorder,
    Status,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    products: Vec<Product>,
    stock: HashMap<i64, Decimal>,
    category_names: HashMap<i64, String>,
    /// Active names of the Item Categories and Units lists.
    categories: Vec<String>,
    units: Vec<String>,
    search: String,
    status_filter: StatusFilter,
    selected: HashSet<i64>,
    page: usize,
    page_size: usize,
    column_visible: Vec<bool>,
    columns_open: bool,
    drawer: Option<i64>,
    drawer_tab: usize,
    form: Option<Form>,
    preview: Option<i64>,
    preview_menu: bool,
    confirm_delete: Vec<i64>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Open(i64),
    CloseDrawer,
    DrawerTab(usize),
    OpenPreview(i64),
    ClosePreview,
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
    ToggleColumns,
    ColumnToggled(usize),
    SelectAllColumns,
    DeselectAllColumns,
    ResetColumns,
}

fn default_visible() -> Vec<bool> {
    (0..COLUMNS.len()).map(|i| i < COL_COST + 5).collect()
}

impl State {
    fn rows_per_page(&self) -> usize {
        if self.page_size == 0 {
            DEFAULT_PAGE_SIZE
        } else {
            self.page_size
        }
    }

    fn visible(&self) -> Vec<bool> {
        if self.column_visible.len() == COLUMNS.len() {
            self.column_visible.clone()
        } else {
            default_visible()
        }
    }

    fn product(&self, id: i64) -> Option<&Product> {
        self.products.iter().find(|p| p.id == Some(id))
    }

    /// The first item's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.products.first().and_then(|p| p.id)
    }

    fn on_hand(&self, p: &Product) -> Decimal {
        p.id.and_then(|id| self.stock.get(&id).copied()).unwrap_or_default()
    }

    fn category_of(&self, p: &Product) -> String {
        items::category_of(p, &self.category_names).to_string()
    }

    fn level(&self, p: &Product) -> StockLevel {
        items::stock_level(self.on_hand(p), p.reorder_level)
    }

    fn stock_value(&self, p: &Product) -> Decimal {
        self.on_hand(p) * p.cost_price
    }
}

pub fn load(ctx: &Ctx) -> State {
    let mut state = State::default();
    refresh(&mut state, ctx);
    state
}

fn refresh(state: &mut State, ctx: &Ctx) {
    match InventoryService::new(ctx.db.clone()).list_products(ctx.company_id) {
        Ok(products) => state.products = products,
        Err(err) => state.error = Some(err.to_string()),
    }
    let catalog = items::ItemCatalog::new(ctx.db.clone());
    state.stock = catalog.stock(ctx.company_id).unwrap_or_default();
    state.category_names = catalog.category_names(ctx.company_id).unwrap_or_default();
    let lists = MasterListRepository::new(ctx.db.clone());
    let active = |kind| {
        lists
            .list(ctx.company_id, kind)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.is_active())
            .map(|r| r.name)
            .collect::<Vec<_>>()
    };
    state.categories = active(ListKind::Categories);
    state.units = active(ListKind::Units);
}

/// Opens the Add drawer with a category already chosen (the "+" on a
/// category card).
pub fn start_in_category(state: &mut State, category: &str) {
    let mut form = form_of(state, None);
    form.category = category.to_string();
    state.form = Some(form);
}

fn number(value: &Decimal) -> String {
    if value.is_zero() {
        String::new()
    } else {
        value.normalize().to_string()
    }
}

fn form_of(state: &State, id: Option<i64>) -> Form {
    match id.and_then(|id| state.product(id)) {
        Some(p) => Form {
            id: p.id,
            name: p.name.clone(),
            category: state.category_of(p),
            unit: p.unit_of_measure.clone(),
            cost: number(&p.cost_price),
            sale: number(&p.sale_price),
            wholesale: number(&p.wholesale_price),
            reorder: number(&p.reorder_level),
            status: if p.is_active { "Active" } else { "Archived" }.into(),
            errors: Vec::new(),
        },
        None => Form { unit: state.units.first().cloned().unwrap_or_default(), status: "Active".into(), ..Form::default() },
    }
}

fn parse(label: &str, value: &str, required: bool, errors: &mut Vec<String>) -> Decimal {
    let value = value.trim();
    if value.is_empty() {
        if required {
            errors.push(format!("{label} is required."));
        }
        return Decimal::ZERO;
    }
    match value.replace(',', "").parse::<Decimal>() {
        Ok(n) if n >= Decimal::ZERO => n,
        _ => {
            errors.push(format!("{label} must be a number, zero or more."));
            Decimal::ZERO
        }
    }
}

/// Checks the form and builds the product it describes, or lists what is wrong.
fn product_from(form: &Form, state: &State, ctx: &Ctx) -> Result<Product, Vec<String>> {
    let mut errors = Vec::new();
    let name = form.name.trim();
    if name.is_empty() {
        errors.push("Item Name is required.".to_string());
    } else if state.products.iter().any(|p| p.id != form.id && p.name.trim().eq_ignore_ascii_case(name)) {
        errors.push("An item with this name already exists.".to_string());
    }
    if form.category.trim().is_empty() {
        errors.push("Category is required.".to_string());
    }
    if form.unit.trim().is_empty() {
        errors.push("Unit of Measure is required.".to_string());
    }
    let cost = parse("Cost Price", &form.cost, true, &mut errors);
    let sale = parse("Sale Price", &form.sale, true, &mut errors);
    let wholesale = parse("Wholesale Price", &form.wholesale, false, &mut errors);
    let reorder = parse("Reorder Level", &form.reorder, false, &mut errors);
    if !errors.is_empty() {
        return Err(errors);
    }
    let category_id = items::ItemCatalog::new(ctx.db.clone()).category_id(ctx.company_id, &form.category).map_err(|e| vec![e.to_string()])?;
    let mut product = match form.id.and_then(|id| state.product(id)) {
        Some(p) => p.clone(),
        None => Product::new(ctx.company_id, items::next_code(state.products.iter().map(|p| p.sku.as_str())), name),
    };
    product.name = name.to_string();
    product.category_id = category_id;
    product.unit_of_measure = form.unit.trim().to_string();
    product.cost_price = cost;
    product.sale_price = sale;
    product.wholesale_price = wholesale;
    product.reorder_level = reorder;
    product.is_active = form.id.is_none() || form.status == "Active";
    Ok(product)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Open(id) => {
            state.drawer = Some(id);
            state.drawer_tab = 0;
            state.message = None;
            state.error = None;
        }
        Message::CloseDrawer => state.drawer = None,
        Message::DrawerTab(tab) => state.drawer_tab = tab.min(TABS.len() - 1),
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
            state.form = Some(form_of(state, id));
        }
        Message::CloseForm => state.form = None,
        Message::FormField(which, value) => {
            if let Some(form) = &mut state.form {
                match which {
                    FormField::Name => form.name = value,
                    FormField::Category => form.category = value,
                    FormField::Unit => form.unit = value,
                    FormField::Cost => form.cost = value,
                    FormField::Sale => form.sale = value,
                    FormField::Wholesale => form.wholesale = value,
                    FormField::Reorder => form.reorder = value,
                    FormField::Status => form.status = value,
                }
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
        Message::SelectAllColumns => state.column_visible = vec![true; COLUMNS.len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; COLUMNS.len()],
        Message::ResetColumns => state.column_visible = default_visible(),
    }
}

fn save(state: &mut State, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let product = match product_from(&form, state, ctx) {
        Ok(product) => product,
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
            return;
        }
    };
    let service = InventoryService::new(ctx.db.clone());
    let result = if product.id.is_some() { service.update_product(&product) } else { service.create_product(&product).map(|_| ()) };
    match result {
        Ok(()) => {
            state.message = Some(format!("{} saved.", product.name));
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
    let service = InventoryService::new(ctx.db.clone());
    let ids = std::mem::take(&mut state.confirm_delete);
    let (mut deleted, mut kept) = (0, Vec::new());
    for id in ids {
        let Some(p) = state.product(id).cloned() else { continue };
        match service.delete_product(id) {
            Ok(()) => {
                deleted += 1;
                state.selected.remove(&id);
            }
            Err(_) => kept.push(format!("{}: it is used in documents or stock", p.name)),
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
    let service = InventoryService::new(ctx.db.clone());
    let (mut changed, mut failures) = (0, Vec::new());
    for id in state.selected.clone() {
        let Some(p) = state.product(id).cloned() else { continue };
        if p.is_active == active {
            continue;
        }
        let mut updated = p;
        updated.is_active = active;
        match service.update_product(&updated) {
            Ok(()) => changed += 1,
            Err(err) => failures.push(err.to_string()),
        }
    }
    refresh(state, ctx);
    let verb = if active { "Restored" } else { "Archived" };
    if failures.is_empty() {
        state.message = Some(format!("{verb} {changed}."));
    } else {
        state.error = Some(format!("{verb} {changed}; {}", failures.join("; ")));
    }
}

fn cell_text(state: &State, p: &Product, col: usize) -> String {
    match col {
        0 => p.sku.clone(),
        1 => p.name.clone(),
        2 => state.category_of(p),
        3 => p.unit_of_measure.clone(),
        4 => money(&p.cost_price.to_string()),
        5 => money(&p.sale_price.to_string()),
        6 => state.on_hand(p).round_dp(0).to_string(),
        7 => p.reorder_level.round_dp(0).to_string(),
        8 => if p.is_active { "Active" } else { "Archived" }.to_string(),
        9 => money(&p.wholesale_price.to_string()),
        _ => money(&state.stock_value(p).to_string()),
    }
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    let chosen: Vec<&Product> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.products.iter().filter(|p| p.id.is_some_and(|id| state.selected.contains(&id))).collect()
    };
    let rows: Vec<Vec<String>> = chosen.iter().map(|p| (0..COLUMNS.len()).map(|c| cell_text(state, p, c)).collect()).collect();
    let path = ctx.export_path("items.csv");
    match std::fs::write(&path, csv::export_csv(&COLUMNS, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} item(s) to {}", chosen.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn filtered(state: &State) -> Vec<&Product> {
    let query = state.search.trim().to_lowercase();
    state
        .products
        .iter()
        .filter(|p| state.status_filter.matches(p.is_active))
        .filter(|p| {
            query.is_empty()
                || p.sku.to_lowercase().contains(&query)
                || p.name.to_lowercase().contains(&query)
                || p.unit_of_measure.to_lowercase().contains(&query)
                || state.category_of(p).to_lowercase().contains(&query)
        })
        .collect()
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(p) = state.preview.and_then(|id| state.product(id)) {
        return preview_page(state, p, theme);
    }
    list(state, theme)
}

fn status_tone(active: bool) -> BadgeTone {
    if active {
        BadgeTone::Positive
    } else {
        BadgeTone::Neutral
    }
}

fn list(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let total = found.len();
    let size = state.rows_per_page();
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<&Product> = found.iter().skip(page * size).take(size).copied().collect();
    let visible_columns = state.visible();
    let active = state.products.iter().filter(|p| p.is_active).count();

    let columns: Vec<ColumnDef> = COLUMNS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let c = ColumnDef::new(label, Length::FillPortion(PORTIONS[i]));
            if matches!(i, COL_COST | 5 | 6 | 7 | 9 | COL_VALUE) {
                c.right()
            } else {
                c
            }
        })
        .collect();
    let rows: Vec<Row> = visible
        .iter()
        .map(|p| {
            let cells = (0..COLUMNS.len())
                .map(|col| match col {
                    0 => Cell::strong(cell_text(state, p, col)),
                    COL_COST | 5 | 9 | COL_VALUE => Cell::money(cell_text(state, p, col), false),
                    8 => Cell::status(cell_text(state, p, col), status_tone(p.is_active)),
                    _ => Cell::text(cell_text(state, p, col)),
                })
                .collect();
            Row::new(cells).highlighted(state.drawer == p.id).with_primary_action("Edit")
        })
        .collect();
    let ids: Vec<i64> = visible.iter().map(|p| p.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let (select_ids, row_ids, open_ids, edit_ids) = (ids.clone(), ids.clone(), ids.clone(), ids.clone());
    let table = data_table::view_flat(
        theme,
        columns,
        &visible_columns,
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
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.products.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.products.len() - active)),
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
        search_placeholder: "Search items / products…",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ToggleColumns,
        on_export: Message::ExportCsv,
        add_label: "Add Item",
        on_add: Message::OpenForm(None),
        columns_button: true,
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
    if state.columns_open {
        content = content.push(data_table::columns_panel(
            theme,
            &COLUMNS,
            &visible_columns,
            Message::ColumnToggled,
            Message::SelectAllColumns,
            Message::DeselectAllColumns,
            Message::ResetColumns,
        ));
    }
    content = content.push(list_page::card(theme, table, footer));
    if let Some(message) = &state.message {
        content = content.push(text(message.clone()).color(theme.positive_front()));
    }
    if let Some(error) = &state.error {
        content = content.push(text(error.clone()).color(theme.negative_front()));
    }
    scrollable(
        container(column![list_page::title_block(theme, "Items / Products", "Goods you buy and sell, with prices and stock."), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

// -- drawers and dialogs --------------------------------------------------

pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.confirm_delete.is_empty() {
        let what = if state.confirm_delete.len() == 1 {
            state.product(state.confirm_delete[0]).map(|p| p.name.clone()).unwrap_or_default()
        } else {
            format!("{} items", state.confirm_delete.len())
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
    let product = state.product(state.drawer?)?;
    Some(details_drawer(state, product, theme))
}

fn pct(p: &Product) -> String {
    format!("{}%", items::margin_percent(p.sale_price, p.cost_price))
}

/// The facts of the Pricing and Stock tabs (artifact `kv`).
fn tab_facts(state: &State, p: &Product) -> [Vec<(String, String)>; 2] {
    let on_hand = state.on_hand(p);
    let k = |a: &str, b: String| (a.to_string(), b);
    [
        vec![
            k("Cost price", money(&p.cost_price.to_string())),
            k("Sale price", money(&p.sale_price.to_string())),
            k("Wholesale price", money(&p.wholesale_price.to_string())),
            k("Margin", money(&items::margin(p.sale_price, p.cost_price).to_string())),
            k("Margin %", pct(p)),
        ],
        vec![
            k("Quantity on hand", format!("{} {}", on_hand.round_dp(0), p.unit_of_measure)),
            k("Reorder level", p.reorder_level.round_dp(0).to_string()),
            k("Stock value", money(&state.stock_value(p).to_string())),
            k("Stock level", state.level(p).label().to_string()),
        ],
    ]
}

fn head(state: &State, p: &Product) -> Vec<(String, String)> {
    vec![("Category".into(), state.category_of(p)), ("Unit".into(), p.unit_of_measure.clone())]
}

fn details_drawer<'a>(state: &'a State, p: &'a Product, theme: Theme) -> Element<'a, Message> {
    let id = p.id.unwrap_or_default();
    let facts = tab_facts(state, p);
    let tiles = facts[state.drawer_tab.min(1)]
        .iter()
        .map(|(label, value)| Tile {
            label: label.clone(),
            value: value.clone(),
            icon: record_drawer::tile_icon(label),
            negative: label == "Stock level" && state.level(p) != StockLevel::In,
        })
        .collect();
    let toggle = if p.is_active {
        Action::new("Archive", ButtonKind::Outline, Message::SetActive(id, false))
    } else {
        Action::new("Restore", ButtonKind::Outline, Message::SetActive(id, true))
    };
    record_drawer::details(record_drawer::Details {
        theme,
        title: "Item Details".into(),
        initials: initials(&p.name),
        name: p.name.clone(),
        subtitle: format!("Item · {}", p.sku),
        aside: vec![(icons::PACKAGE, state.category_of(p)), (icons::NAV_TAX_RATES, p.unit_of_measure.clone())],
        info_title: "Item Info".into(),
        info: head(state, p),
        status: Some((if p.is_active { "Active" } else { "Archived" }.into(), status_tone(p.is_active))),
        tabs: TABS.iter().map(|t| t.to_string()).collect(),
        active_tab: state.drawer_tab,
        on_tab: Box::new(Message::DrawerTab),
        on_next: Message::DrawerTab((state.drawer_tab + 1) % TABS.len()),
        tiles,
        actions: vec![
            Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
            Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
            toggle,
            Action::new("Delete", ButtonKind::Destructive, Message::AskDelete(vec![id])),
        ],
        on_expand: Message::OpenPreview(id),
        on_close: Message::CloseDrawer,
    })
}

fn form_drawer<'a>(state: &'a State, form: &'a Form, theme: Theme) -> Element<'a, Message> {
    let text_field = |label: &str, value: &str, required: bool, f: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Text,
        wide: false,
        required,
        on_input: Box::new(move |v| Message::FormField(f, v)),
    };
    let select = |label: &str, value: &str, options: Vec<String>, f: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Select(options),
        wide: false,
        required: true,
        on_input: Box::new(move |v| Message::FormField(f, v)),
    };
    let mut categories = state.categories.clone();
    if !form.category.is_empty() && !categories.contains(&form.category) {
        categories.push(form.category.clone());
    }
    let mut units = state.units.clone();
    if !form.unit.is_empty() && !units.contains(&form.unit) {
        units.push(form.unit.clone());
    }
    let mut fields = vec![
        Field { wide: true, ..text_field("Item Name", &form.name, true, FormField::Name) },
        select("Category", &form.category, categories, FormField::Category),
        select("Unit of Measure", &form.unit, units, FormField::Unit),
        text_field("Cost Price", &form.cost, true, FormField::Cost),
        text_field("Sale Price (Retail)", &form.sale, true, FormField::Sale),
        text_field("Wholesale Price", &form.wholesale, false, FormField::Wholesale),
        text_field("Reorder Level", &form.reorder, false, FormField::Reorder),
    ];
    if form.id.is_some() {
        fields.push(Field {
            label: "Status".into(),
            value: form.status.clone(),
            kind: FieldKind::Select(vec!["Active".into(), "Archived".into()]),
            wide: false,
            required: false,
            on_input: Box::new(|v| Message::FormField(FormField::Status, v)),
        });
    }
    let name = form.name.trim();
    let adding = form.id.is_none();
    record_drawer::form(record_drawer::Form {
        theme,
        title: format!("{} Item", if adding { "Add" } else { "Edit" }),
        initials: if name.is_empty() { "+".into() } else { initials(name) },
        name: if name.is_empty() { format!("{} item", if adding { "New" } else { "Edit" }) } else { name.to_string() },
        subtitle: form.id.and_then(|id| state.product(id)).map(|p| p.sku.clone()).unwrap_or_else(|| "New item".into()),
        section_title: "Item Info".into(),
        fields,
        tabs: Vec::new(),
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseForm),
        on_next: Message::CloseForm,
        tab_fields: Vec::new(),
        errors: form.errors.clone(),
        actions: vec![
            Action::new("Cancel", ButtonKind::Outline, Message::CloseForm),
            Action::new(if adding { "Save Item" } else { "Save Changes" }, ButtonKind::Primary, Message::Save),
        ],
        on_close: Message::CloseForm,
    })
}

// -- the preview page ------------------------------------------------------

fn preview_page<'a>(state: &'a State, p: &'a Product, theme: Theme) -> Element<'a, Message> {
    let id = p.id.unwrap_or_default();
    let [pricing, stock] = tab_facts(state, p);
    let facts: Vec<(String, String)> = head(state, p).into_iter().chain(pricing).chain(stock).collect();
    let low = state.level(p) != StockLevel::In;
    let content = record_preview::table(
        theme,
        &[("Field", false), ("Value", true)],
        facts.iter().map(|(k, v)| vec![k.clone(), v.clone()]).collect(),
        "Nothing to show here.",
    );
    let toggle = if p.is_active { ("Archive", Message::SetActive(id, false)) } else { ("Restore", Message::SetActive(id, true)) };
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: initials(&p.name),
        name: p.name.clone(),
        line1: format!("Item · {}", p.sku),
        line2: state.category_of(p),
        line3: p.unit_of_measure.clone(),
        chips: vec![("Fields".into(), facts.len())],
        key1: ("Sale price".into(), money(&p.sale_price.to_string())),
        key2: ("On hand".into(), format!("{} {}", state.on_hand(p).round_dp(0), p.unit_of_measure)),
        risk: vec![
            ("Stock level".into(), state.level(p).label().into(), if low { BadgeTone::Negative } else { BadgeTone::Positive }),
            ("Status".into(), if p.is_active { "Active" } else { "Archived" }.into(), status_tone(p.is_active)),
        ],
        card_title: "Item".into(),
        card_sub: p.sku.clone(),
        card_values: vec![
            ("Cost price".into(), money(&p.cost_price.to_string()), Tone::Plain),
            ("Margin %".into(), pct(p), Tone::Good),
            ("Stock value".into(), money(&state.stock_value(p).to_string()), Tone::Plain),
        ],
        on_copy: Message::Copy(p.sku.clone()),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Primary, Message::OpenForm(Some(id))),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![("Open details".into(), Message::Open(id)), (toggle.0.into(), toggle.1)],
        tabs: vec![("Details".into(), facts.len())],
        active_tab: 0,
        on_tab: Box::new(|_| Message::TogglePreviewMenu),
        content,
    });
    scrollable(
        container(column![list_page::title_block_owned(theme, "Item Preview".to_string(), p.name.clone()), preview].width(Length::Fill))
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

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone()).create_company(&Company::new("Acme", "PKR")).unwrap().id.unwrap();
        let dir = std::env::temp_dir().join(format!("mb-items-{company_id}-{}", std::process::id()));
        Ctx { db, company_id, current_user_id: None, export_dir: dir.clone(), uploads_dir: dir }
    }

    fn add(state: &mut State, ctx: &Ctx, name: &str, cost: &str, sale: &str) {
        update(state, Message::OpenForm(None), ctx);
        for (f, v) in [
            (FormField::Name, name),
            (FormField::Category, "Bedsheets"),
            (FormField::Unit, "Set"),
            (FormField::Cost, cost),
            (FormField::Sale, sale),
            (FormField::Wholesale, "90"),
            (FormField::Reorder, "5"),
        ] {
            update(state, Message::FormField(f, v.into()), ctx);
        }
        update(state, Message::Save, ctx);
    }

    #[test]
    fn a_saved_item_keeps_its_category_unit_reorder_level_and_wholesale_price() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Cotton Sheet", "60", "100");
        assert!(state.form.is_none(), "{:?}", state.form);
        let p = &state.products[0];
        assert_eq!(p.sku, "ITM-001");
        assert_eq!(p.unit_of_measure, "Set");
        assert_eq!(p.reorder_level, Decimal::from(5));
        assert_eq!(p.wholesale_price, Decimal::from(90));
        assert_eq!(state.category_of(p), "Bedsheets");
        assert_eq!(pct(p), "40%");
        add(&mut state, &ctx, "Cotton Sheet", "1", "2");
        assert!(state.form.as_ref().unwrap().errors.iter().any(|e| e.contains("already exists")));
    }

    #[test]
    fn a_name_category_and_prices_are_required_and_numeric() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::FormField(FormField::Cost, "abc".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        let errors = &state.form.as_ref().unwrap().errors;
        assert!(errors.iter().any(|e| e.contains("Item Name")));
        assert!(errors.iter().any(|e| e.contains("Category")));
        assert!(errors.iter().any(|e| e.contains("Cost Price must be")));
        assert!(errors.iter().any(|e| e.contains("Sale Price is required")));
    }

    #[test]
    fn archive_restore_and_delete_work_and_the_add_in_category_prefills() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Towel", "10", "20");
        let id = state.first_id().unwrap();
        update(&mut state, Message::SetActive(id, false), &ctx);
        assert!(!state.products[0].is_active);
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert!(filtered(&state).is_empty());
        update(&mut state, Message::SetActive(id, true), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        start_in_category(&mut state, "Linen");
        assert_eq!(state.form.as_ref().unwrap().category, "Linen");
        update(&mut state, Message::AskDelete(vec![id]), &ctx);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert!(state.products.is_empty());
    }

    #[test]
    fn every_screen_state_builds_in_both_themes() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Towel", "10", "20");
        let id = state.first_id().unwrap();
        state.selected.insert(id);
        update(&mut state, Message::ToggleColumns, &ctx);
        update(&mut state, Message::SelectAllColumns, &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
            for (m, drawer) in [
                (Message::Open(id), true),
                (Message::DrawerTab(1), true),
                (Message::OpenForm(Some(id)), true),
                (Message::OpenForm(None), true),
                (Message::CloseForm, false),
                (Message::AskDelete(vec![id]), true),
                (Message::CancelDelete, false),
            ] {
                update(&mut state, m, &ctx);
                assert_eq!(overlay(&state, theme).is_some(), drawer);
            }
            update(&mut state, Message::OpenPreview(id), &ctx);
            update(&mut state, Message::TogglePreviewMenu, &ctx);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::ClosePreview, &ctx);
        }
        update(&mut state, Message::ExportCsv, &ctx);
        assert!(state.message.as_deref().unwrap_or("").starts_with("Exported 1"));
    }
}
