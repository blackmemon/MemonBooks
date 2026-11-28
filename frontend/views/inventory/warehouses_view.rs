//! Warehouses (artifact `whPage`, `ML.whs`): four tabs. *Warehouse list* is
//! the shared toolbar over a card of warehouses (status chips, "Space used"
//! bars, an opener for the pallets held); *Layout & racks* draws the racks of
//! one warehouse, which fill by themselves from its stock, with the rack
//! setting form and the racks by product; *Summary* totals every warehouse;
//! *Stock* has Products, Transfer Stock, Check Availability and Stock
//! Reports. A warehouse opens the record drawer, Add and Edit use the form
//! drawer, and the drawer's arrow opens the full-page preview.

use std::collections::HashSet;

use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Background, Element, Length};
use rust_decimal::Decimal;

use crate::backend::inventory::warehouses::{Warehouse, WAREHOUSE_TYPES};
use crate::backend::services::inventory_service::{InventoryService, WarehouseRacks};
use crate::backend::warehouse_layout::racks::{pallets, Fill, RackSetting, Status};
use crate::backend::warehouse_layout::repository::WarehouseLayoutRepository;
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::record_drawer::{self, Action, Editor, Field, FieldKind, Kind as ButtonKind, Tile};
use crate::frontend::components::record_preview::{self, InfoCard, TaskCard, Tone};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::card_blocks::{self, Cell, Col};
use crate::frontend::components::{
    borders, button as button_style, confirmation, dropdown, fonts, icons, labels, list_page, panels, spacing, states, table, tabs,
    typography,
};
use crate::frontend::views::inventory::warehouse_stock_view;
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

const TABS: [&str; 4] = ["Warehouse list", "Layout & racks", "Summary", "Stock"];
const SEGMENTS: [&str; 4] = ["Products", "Transfer Stock", "Check Availability", "Stock Reports"];
const CHIPS: [&str; 3] = ["All", "Available", "Full"];
const DRAWER_TABS: [&str; 2] = ["Racks", "Stock"];
const PREVIEW_TABS: [&str; 6] = ["Open Tasks", "Documents", "Pending Receipts", "Stock Programs", "Trial Balance", "T-Account"];
/// `.rk` cell: one rack space.
const RACK: f32 = 30.0;
/// The room the level labels take.
const LEVEL_LABEL: f32 = 70.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    pub id: Option<i64>,
    pub name: String,
    pub kind: String,
    pub manager: String,
    pub contact: String,
    pub phone: String,
    pub email: String,
    pub city: String,
    pub address: Editor,
    pub notes: Editor,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Kind,
    Manager,
    Contact,
    Phone,
    Email,
    City,
    Address,
    Notes,
}

/// The four numbers of the rack-setting form, as typed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RackForm {
    pub levels: String,
    pub positions: String,
    pub per_level: String,
    pub qty_per: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RackField {
    Levels,
    Positions,
    PerLevel,
    QtyPer,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    warehouses: Vec<WarehouseRacks>,
    tab: usize,
    segment: usize,
    /// The warehouse the layout and stock tabs show.
    current: Option<i64>,
    chip: usize,
    status_filter: StatusFilter,
    search: String,
    open: HashSet<i64>,
    selected: HashSet<i64>,
    drawer: Option<i64>,
    drawer_tab: usize,
    form: Option<Form>,
    preview: Option<i64>,
    preview_tab: usize,
    preview_menu: bool,
    rack_form_open: bool,
    rack_form: Option<RackForm>,
    confirm_delete: Vec<i64>,
    /// The item chosen in Check Availability.
    check_item: Option<String>,
    /// The company trial balance, for a warehouse preview's Trial Balance tab.
    trial_balance: Vec<crate::backend::accounting::trial_balance::TrialBalanceLine>,
    /// Goods receipts into the previewed warehouse that are not posted yet: `(number, date)`.
    pending: Vec<(String, String)>,
    stock: warehouse_stock_view::State,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(usize),
    Segment(usize),
    Chip(usize),
    Toggle(i64),
    Pick(String),
    Open(i64),
    CloseDrawer,
    DrawerTab(usize),
    NextDrawerTab,
    OpenPreview(i64),
    ClosePreview,
    PreviewTab(usize),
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
    BulkArchive,
    BulkRestore,
    ExportCsv,
    SearchChanged(String),
    StatusFilterChanged(StatusFilter),
    ResetAll,
    ToggleRackForm,
    RackField(RackField, String),
    SaveRack,
    /// "Products" in the summary: that warehouse's stock.
    ViewProducts(i64),
    CheckItem(String),
    /// Transfer this product (id) out of the current warehouse.
    TransferProduct(i64),
    Stock(warehouse_stock_view::Message),
    /// "New Transfer": the transfer segment.
    OpenTransfer,
}

impl State {
    fn racks(&self, id: i64) -> Option<&WarehouseRacks> {
        self.warehouses.iter().find(|w| w.warehouse.id == Some(id))
    }

    fn active(&self) -> impl Iterator<Item = &WarehouseRacks> {
        self.warehouses.iter().filter(|w| w.warehouse.is_active)
    }

    /// The warehouse the layout and stock tabs show: the chosen active one,
    /// else the first active one.
    fn current(&self) -> Option<&WarehouseRacks> {
        self.current.and_then(|id| self.racks(id).filter(|w| w.warehouse.is_active)).or_else(|| self.active().next())
    }

    /// The first warehouse's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.warehouses.first().and_then(|w| w.warehouse.id)
    }
}

/// `WH-01`: what the list shows as the warehouse's code.
fn code_of(w: &Warehouse) -> String {
    w.code.clone()
}

/// A warehouse is full when it has racks and none is empty.
fn is_full(w: &WarehouseRacks) -> bool {
    w.info.total > 0 && w.info.empty == 0
}

pub fn load(ctx: &Ctx) -> State {
    let mut state = State { stock: warehouse_stock_view::load(ctx), ..State::default() };
    refresh(&mut state, ctx);
    state
}

fn refresh(state: &mut State, ctx: &Ctx) {
    match InventoryService::new(ctx.db.clone()).warehouse_racks(ctx.company_id) {
        Ok(w) => state.warehouses = w,
        Err(err) => state.error = Some(err.to_string()),
    }
    state.stock = {
        let mut fresh = warehouse_stock_view::load(ctx);
        fresh.from = state.stock.from.clone();
        fresh.to = state.stock.to.clone();
        fresh.product = state.stock.product.clone();
        fresh.quantity = state.stock.quantity.clone();
        fresh
    };
}

fn form_of(state: &State, id: Option<i64>) -> Form {
    match id.and_then(|id| state.racks(id)) {
        Some(r) => {
            let w = &r.warehouse;
            Form {
                id: w.id,
                name: w.name.clone(),
                kind: w.warehouse_type.clone(),
                manager: w.manager.clone().unwrap_or_default(),
                contact: w.contact_person.clone().unwrap_or_default(),
                phone: w.phone.clone().unwrap_or_default(),
                email: w.email.clone().unwrap_or_default(),
                city: w.city.clone().unwrap_or_default(),
                address: Editor::new(&w.address.clone().unwrap_or_default()),
                notes: Editor::new(&w.notes.clone().unwrap_or_default()),
                errors: Vec::new(),
            }
        }
        None => Form { kind: WAREHOUSE_TYPES[0].into(), ..Form::default() },
    }
}

fn blank_to_none(value: &str) -> Option<String> {
    let v = value.trim();
    (!v.is_empty()).then(|| v.to_string())
}

/// The next free `WH-NN` code.
fn next_code(existing: &[WarehouseRacks]) -> String {
    let mut n = existing.len() + 1;
    loop {
        let code = format!("WH-{n:02}");
        if !existing.iter().any(|w| w.warehouse.code == code) {
            return code;
        }
        n += 1;
    }
}

/// Checks the form and builds the warehouse it describes (artifact rules: a
/// name and a city are required, the name is unique, the email looks like one).
fn warehouse_from(form: &Form, existing: &[WarehouseRacks], company_id: i64) -> Result<Warehouse, Vec<String>> {
    let mut errors = Vec::new();
    let name = form.name.trim();
    if name.is_empty() {
        errors.push("Warehouse Name is required.".to_string());
    } else if existing.iter().any(|w| w.warehouse.id != form.id && w.warehouse.name.trim().eq_ignore_ascii_case(name)) {
        errors.push("A warehouse with this name already exists.".to_string());
    }
    if form.city.trim().is_empty() {
        errors.push("City is required.".to_string());
    }
    let email = form.email.trim();
    if !email.is_empty() && !(email.contains('@') && email.rsplit('@').next().is_some_and(|d| d.contains('.'))) {
        errors.push("Enter a valid email address.".to_string());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut w = existing
        .iter()
        .find(|w| w.warehouse.id.is_some() && w.warehouse.id == form.id)
        .map(|w| w.warehouse.clone())
        .unwrap_or_else(|| Warehouse::new(company_id, name, next_code(existing)));
    w.name = name.to_string();
    w.warehouse_type = form.kind.clone();
    w.manager = blank_to_none(&form.manager);
    w.contact_person = blank_to_none(&form.contact);
    w.phone = blank_to_none(&form.phone);
    w.email = blank_to_none(email);
    w.city = blank_to_none(&form.city);
    w.address = blank_to_none(&form.address.text());
    w.notes = blank_to_none(&form.notes.text());
    crate::backend::core::validation::Validate::validate(&w).map_err(|e| vec![e.to_string()])?;
    Ok(w)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Tab(i) => {
            state.tab = i.min(TABS.len() - 1);
            refresh(state, ctx);
        }
        Message::Segment(i) => state.segment = i.min(SEGMENTS.len() - 1),
        Message::Chip(i) => state.chip = i.min(CHIPS.len() - 1),
        Message::Toggle(id) => {
            if !state.open.remove(&id) {
                state.open.insert(id);
            }
        }
        Message::Pick(label) => {
            state.current = state
                .warehouses
                .iter()
                .find(|w| w.warehouse.name == label)
                .and_then(|w| w.warehouse.id);
            state.rack_form = None;
        }
        Message::Open(id) => {
            state.drawer = Some(id);
            state.drawer_tab = 0;
            state.message = None;
            state.error = None;
        }
        Message::CloseDrawer => state.drawer = None,
        Message::DrawerTab(i) => state.drawer_tab = i.min(DRAWER_TABS.len() - 1),
        Message::NextDrawerTab => state.drawer_tab = (state.drawer_tab + 1) % DRAWER_TABS.len(),
        Message::OpenPreview(id) => {
            state.drawer = None;
            state.form = None;
            state.preview = Some(id);
            state.preview_tab = 0;
            state.preview_menu = false;
            state.trial_balance = crate::backend::repositories::accounting_repository::AccountingRepository::new(ctx.db.clone())
                .trial_balance_as_of(ctx.company_id, chrono::Utc::now().date_naive())
                .map(|t| t.lines)
                .unwrap_or_default();
            let name = state.racks(id).map(|r| r.warehouse.name.clone()).unwrap_or_default();
            state.pending = crate::backend::services::document_service::DocumentService::new(ctx.db.clone())
                .list(ctx.company_id, crate::backend::transactions::documents::Kind::GoodsReceipt)
                .unwrap_or_default()
                .into_iter()
                .filter(|d| d.status == "Draft" && (d.get("Location") == name || d.get("Location").split(" · ").next() == Some(&id.to_string())))
                .map(|d| (d.number.clone(), d.get("Date").to_string()))
                .collect();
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
        Message::Copy(_) => {}
        Message::OpenForm(id) => {
            state.drawer = None;
            state.preview_menu = false;
            state.form = Some(form_of(state, id));
        }
        Message::CloseForm => state.form = None,
        Message::FormField(field, value) => {
            if let Some(f) = &mut state.form {
                match field {
                    FormField::Name => f.name = value,
                    FormField::Kind => f.kind = value,
                    FormField::Manager => f.manager = value,
                    FormField::Contact => f.contact = value,
                    FormField::Phone => f.phone = value,
                    FormField::Email => f.email = value,
                    FormField::City => f.city = value,
                    FormField::Address | FormField::Notes => {}
                }
            }
        }
        Message::FormEdit(field, action) => {
            if let Some(f) = &mut state.form {
                match field {
                    FormField::Address => f.address.perform(action),
                    FormField::Notes => f.notes.perform(action),
                    _ => {}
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
        Message::SearchChanged(v) => state.search = v,
        Message::StatusFilterChanged(f) => state.status_filter = f,
        Message::ResetAll => {
            state.search.clear();
            state.status_filter = StatusFilter::All;
            state.chip = 0;
        }
        Message::ToggleRackForm => {
            state.rack_form_open = !state.rack_form_open;
            state.rack_form = None;
        }
        Message::RackField(field, value) => {
            let Some(setting) = state.current().map(|w| w.setting) else { return };
            let f = state.rack_form.get_or_insert_with(|| RackForm {
                levels: setting.levels.to_string(),
                positions: setting.positions.to_string(),
                per_level: setting.per_level.to_string(),
                qty_per: setting.qty_per.to_string(),
            });
            match field {
                RackField::Levels => f.levels = value,
                RackField::Positions => f.positions = value,
                RackField::PerLevel => f.per_level = value,
                RackField::QtyPer => f.qty_per = value,
            }
        }
        Message::SaveRack => save_rack(state, ctx),
        Message::ViewProducts(id) => {
            state.current = Some(id);
            state.tab = 3;
            state.segment = 0;
        }
        Message::CheckItem(item) => state.check_item = Some(item),
        Message::TransferProduct(product_id) => {
            // The Products table's Transfer button: the Transfer Stock form
            // with this warehouse and product chosen.
            let pick = |choices: &[String], id: i64| choices.iter().find(|c| c.split(" · ").next().and_then(|n| n.parse::<i64>().ok()) == Some(id)).cloned();
            state.stock.product = pick(&state.stock.product_choices, product_id);
            if let Some(from) = state.current {
                state.stock.from = pick(&state.stock.warehouse_choices, from);
            }
            state.segment = 1;
        }
        Message::Stock(inner) => {
            warehouse_stock_view::update(&mut state.stock, inner, ctx);
            refresh(state, ctx);
        }
        Message::OpenTransfer => {
            state.preview = None;
            state.tab = 3;
            state.segment = 1;
        }
    }
}

fn save_rack(state: &mut State, ctx: &Ctx) {
    let Some(id) = state.current().and_then(|w| w.warehouse.id) else { return };
    let Some(form) = state.rack_form.clone() else {
        state.error = Some("Nothing was changed.".into());
        return;
    };
    let parse = |v: &str| v.trim().parse::<f64>().ok().map(|n| n.round().max(0.0) as u32);
    let (Some(levels), Some(positions), Some(per_level), Some(qty_per)) =
        (parse(&form.levels), parse(&form.positions), parse(&form.per_level), parse(&form.qty_per))
    else {
        state.error = Some("Use whole numbers: levels 1–10, positions 1–30, and others above zero".into());
        return;
    };
    let setting = RackSetting { levels, positions, per_level, qty_per };
    match WarehouseLayoutRepository::new(ctx.db.clone()).save_rack_setting(id, setting) {
        Ok(()) => {
            state.rack_form = None;
            state.error = None;
            state.message = Some("Rack setting saved".into());
            refresh(state, ctx);
        }
        Err(err) => state.error = Some(err.to_string()),
    }
}

fn save(state: &mut State, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let warehouse = match warehouse_from(&form, &state.warehouses, ctx.company_id) {
        Ok(w) => w,
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
            return;
        }
    };
    let service = InventoryService::new(ctx.db.clone());
    let result = match warehouse.id {
        Some(_) => service.update_warehouse(&warehouse),
        None => service.create_warehouse(&warehouse).map(|_| ()),
    };
    match result {
        Ok(()) => {
            state.message = Some(if form.id.is_some() { "Saved changes." } else { "Warehouse added." }.into());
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
    let (mut deleted, mut failures) = (0, Vec::new());
    for id in std::mem::take(&mut state.confirm_delete) {
        let Some(r) = state.racks(id) else { continue };
        if r.info.quantity > Decimal::ZERO {
            failures.push(format!("{}: it still holds stock", r.warehouse.name));
            continue;
        }
        match service.delete_warehouse(id) {
            Ok(()) => deleted += 1,
            Err(err) => failures.push(format!("{}: {err}", r.warehouse.name)),
        }
        state.selected.remove(&id);
    }
    refresh(state, ctx);
    if failures.is_empty() {
        state.message = Some(format!("Deleted {deleted} warehouse(s)."));
    } else {
        state.error = Some(format!("Deleted {deleted}; {}", failures.join("; ")));
    }
}

fn set_selected_active(state: &mut State, ctx: &Ctx, active: bool) {
    state.message = None;
    state.error = None;
    let service = InventoryService::new(ctx.db.clone());
    let mut changed = 0;
    for id in state.selected.clone() {
        let Some(r) = state.racks(id) else { continue };
        if r.warehouse.is_active == active {
            continue;
        }
        if !active && r.info.quantity > Decimal::ZERO {
            state.error = Some(format!("{} still holds stock.", r.warehouse.name));
            continue;
        }
        let mut w = r.warehouse.clone();
        w.is_active = active;
        match service.update_warehouse(&w) {
            Ok(()) => changed += 1,
            Err(err) => state.error = Some(err.to_string()),
        }
    }
    refresh(state, ctx);
    if state.error.is_none() {
        state.message = Some(format!("{} {changed} warehouse(s).", if active { "Restored" } else { "Archived" }));
    }
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    let chosen: Vec<&WarehouseRacks> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.warehouses.iter().filter(|w| w.warehouse.id.is_some_and(|id| state.selected.contains(&id))).collect()
    };
    let headers = ["Code", "Name", "Type", "Manager", "Contact Person", "Phone", "Email", "City", "Address", "Status"];
    let rows: Vec<Vec<String>> = chosen
        .iter()
        .map(|r| {
            let w = &r.warehouse;
            vec![
                code_of(w),
                w.name.clone(),
                w.warehouse_type.clone(),
                w.manager.clone().unwrap_or_default(),
                w.contact_person.clone().unwrap_or_default(),
                w.phone.clone().unwrap_or_default(),
                w.email.clone().unwrap_or_default(),
                w.city.clone().unwrap_or_default(),
                w.address.clone().unwrap_or_default(),
                if w.is_active { "Active" } else { "Archived" }.into(),
            ]
        })
        .collect();
    let path = ctx.export_path("warehouses_export.csv");
    match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} warehouse(s) to {}", rows.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

/// The warehouses passing the tab, the chip and the search.
fn filtered(state: &State) -> Vec<&WarehouseRacks> {
    let query = state.search.trim().to_lowercase();
    state
        .warehouses
        .iter()
        .filter(|r| state.status_filter.matches(r.warehouse.is_active))
        .filter(|r| match state.chip {
            1 => !is_full(r),
            2 => is_full(r),
            _ => true,
        })
        .filter(|r| {
            let w = &r.warehouse;
            query.is_empty()
                || [code_of(w), w.name.clone(), w.warehouse_type.clone(), w.manager.clone().unwrap_or_default(), w.city.clone().unwrap_or_default(), w.address.clone().unwrap_or_default()]
                    .iter()
                    .any(|v| v.to_lowercase().contains(&query))
        })
        .collect()
}

const TITLE: &str = "Warehouses";
const SUBTITLE: &str = "Layout, racks, summary and stock by warehouse.";

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(id) = state.preview {
        if let Some(r) = state.racks(id) {
            return preview_page(state, r, theme);
        }
    }
    let strip = tabs::segmented(theme, &TABS.map(|t| (t.to_string(), None)), state.tab, Message::Tab);
    let body: Element<'_, Message> = match state.tab {
        0 => list_tab(state, theme),
        1 => layout_tab(state, theme),
        2 => summary_tab(state, theme),
        _ => stock_tab(state, theme),
    };
    let mut content = column![strip, body].spacing(spacing::SPACE_16);
    if let Some(m) = &state.message {
        content = content.push(text(m.clone()).color(theme.positive_front()));
    }
    if let Some(e) = &state.error {
        content = content.push(text(e.clone()).color(theme.negative_front()));
    }
    scrollable(
        container(column![list_page::title_block(theme, TITLE, SUBTITLE), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// Same as [`view`]; the sidebar names the page.
pub fn page_header_view_with_switcher<'a, ParentMessage: Clone + 'a>(
    state: &'a State,
    theme: Theme,
    wrap: impl Fn(Message) -> ParentMessage + 'a,
) -> Element<'a, ParentMessage> {
    view(state, theme).map(wrap)
}

/// A card with a heading (`.cd` with a title and an optional line).
fn card<'a>(theme: Theme, title: impl Into<String>, sub: &str, body: Element<'a, Message>) -> Element<'a, Message> {
    let mut head = column![text(title.into()).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary())].spacing(spacing::SPACE_4);
    if !sub.is_empty() {
        head = head.push(labels::muted(theme, sub.to_string(), typography::caption()));
    }
    container(column![head, body].spacing(spacing::SPACE_16))
        .padding(spacing::SPACE_20)
        .width(Length::Fill)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

/// `.dotr` / `.dotg`: the red or green dot of a status.
fn dot<'a>(theme: Theme, full: bool) -> Element<'a, Message> {
    let color = if full { theme.negative_bg() } else { theme.positive_bg() };
    container(Space::with_width(Length::Fixed(spacing::SPACE_8)))
        .height(Length::Fixed(spacing::SPACE_8))
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(Background::Color(color)),
            border: iced::Border { radius: states::RADIUS_PILL.into(), ..iced::Border::default() },
            ..Default::default()
        })
        .into()
}

fn bar<'a>(theme: Theme, pct: u32) -> Element<'a, Message> {
    let tone = if pct >= 90 { BadgeTone::Negative } else { BadgeTone::Positive };
    panels::progress_bar(theme, pct as f32 / 100.0, tone)
}

fn status_tone(s: Status) -> BadgeTone {
    match s {
        Status::Ok => BadgeTone::Positive,
        Status::Pending => BadgeTone::Warning,
        Status::Error => BadgeTone::Negative,
    }
}

fn list_tab(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = filtered(state);
    let active = state.warehouses.iter().filter(|w| w.warehouse.is_active).count();
    let toolbar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.warehouses.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.warehouses.len() - active)),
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
        search_placeholder: "Search warehouses...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ResetAll,
        on_export: Message::ExportCsv,
        add_label: "Add Warehouse",
        on_add: Message::OpenForm(None),
        columns_button: false,
        after_search: None,
        leading_tools: Vec::new(),
    });
    let mut chips = row![].spacing(spacing::SPACE_8).align_y(Alignment::Center);
    for (i, label) in CHIPS.iter().enumerate() {
        let on = state.chip == i;
        let mut content = row![].spacing(spacing::SPACE_6).align_y(Alignment::Center);
        if i > 0 {
            content = content.push(dot(theme, i == 2));
        }
        content = content.push(text(*label).size(typography::small()).color(theme.text_primary()));
        chips = chips.push(
            button(content)
                .padding([spacing::SPACE_6, spacing::SPACE_14])
                .style(tabs::segment_button(theme, on))
                .on_press(Message::Chip(i)),
        );
    }
    let mut list = column![].spacing(spacing::SPACE_12);
    if found.is_empty() {
        list = list.push(labels::muted(theme, "No warehouses found. Try a different search or filter.", typography::label()));
    }
    for r in found {
        let id = r.warehouse.id.unwrap_or_default();
        let full = is_full(r);
        let opened = state.open.contains(&id);
        let head = row![
            iced::widget::mouse_area(crate::frontend::components::checkbox::select_box(
                theme,
                if state.selected.contains(&id) { crate::frontend::components::checkbox::CheckState::Checked } else { crate::frontend::components::checkbox::CheckState::Unchecked },
                Message::Selected(id, !state.selected.contains(&id)),
            )),
            container(icons::icon(icons::PACKAGE).size(typography::emphasis()).color(theme.text_primary()))
                .center_x(Length::Fixed(spacing::icon_button_size()))
                .center_y(Length::Fixed(spacing::icon_button_size()))
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    border: borders::card(theme, states::RADIUS_MD),
                    ..Default::default()
                }),
            column![
                text(format!("{} · {}", r.warehouse.name, code_of(&r.warehouse))).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                row![
                    dot(theme, full),
                    labels::muted(
                        theme,
                        if !r.warehouse.is_active { "Archived" } else if full { "Full" } else { "Available" },
                        typography::caption()
                    ),
                ]
                .spacing(spacing::SPACE_6)
                .align_y(Alignment::Center),
            ]
            .width(Length::Fill),
            icons::icon(if opened { icons::CHEVRON_LEFT } else { icons::CARET_DOWN }).size(typography::label()).color(theme.text_primary()),
        ]
        .spacing(spacing::SPACE_12)
        .align_y(Alignment::Center);
        let used = row![
            labels::muted(theme, "Space used", typography::small()),
            container(bar(theme, r.info.pct)).width(Length::Fill),
            text(format!("{}%", r.info.pct)).size(typography::small()).font(fonts::MEDIUM).color(theme.text_primary()),
        ]
        .spacing(spacing::SPACE_12)
        .align_y(Alignment::Center);
        let mut body = column![head, used].spacing(spacing::SPACE_12);
        if opened {
            let pl = pallets(r.setting, &r.info);
            let table_rows: Vec<Vec<String>> = pl
                .iter()
                .map(|p| vec![p.section.clone(), p.number.clone(), p.name.clone(), p.quantity.normalize().to_string(), match p.status { Status::Ok => "Done", Status::Pending => "Pending", Status::Error => "Error" }.to_string()])
                .collect();
            let grid: Element<'_, Message> = if table_rows.is_empty() {
                labels::muted(theme, "No pallets: this warehouse holds no stock.", typography::label()).into()
            } else {
                table::grid_tagged(theme, &["Section", "Pallet", "Product", "Quantity", "Status"], &[2, 2, 4, 1, 1], &[3], table_rows, 4, |s| match s {
                    "Done" => BadgeTone::Positive,
                    "Pending" => BadgeTone::Warning,
                    _ => BadgeTone::Negative,
                })
            };
            body = body.push(grid).push(
                row![
                    Space::with_width(Length::Fill),
                    button(text("Details").size(typography::small()).font(fonts::MEDIUM))
                        .padding([spacing::SPACE_6, spacing::SPACE_12])
                        .style(button_style::outlined(theme, false))
                        .on_press(Message::Open(id)),
                ],
            );
        }
        list = list.push(
            button(container(body).padding(spacing::SPACE_16))
                .padding(0)
                .width(Length::Fill)
                .style(move |_: &iced::Theme, _| iced::widget::button::Style {
                    border: borders::card(theme, states::RADIUS_LG),
                    text_color: theme.text_primary(),
                    ..Default::default()
                })
                .on_press(Message::Toggle(id)),
        );
    }
    let mut col = column![toolbar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
        col = col.push(
            row![
                text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
                bulk("Archive Selected").style(button_style::neutral(theme)).on_press(Message::BulkArchive),
                bulk("Restore Selected").style(button_style::neutral(theme)).on_press(Message::BulkRestore),
                bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::AskDelete(state.selected.iter().copied().collect())),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center),
        );
    }
    col.push(card(theme, "Warehouse operations", "", column![chips, list].spacing(spacing::SPACE_16).into())).into()
}

fn picker<'a>(state: &State, theme: Theme) -> Element<'a, Message> {
    let names: Vec<String> = state.active().map(|w| w.warehouse.name.clone()).collect();
    let current = state.current().map(|w| w.warehouse.name.clone());
    container(dropdown::form_select(theme, names, current, Message::Pick)).width(Length::Fixed(spacing::SEARCH_WIDTH * 0.8)).into()
}

fn rack_cell<'a>(theme: Theme, n: usize, fill: Fill) -> Element<'a, Message> {
    let color = match fill {
        Fill::Full | Fill::Over => Some(theme.negative_bg()),
        Fill::Part => Some(theme.warning_bg()),
        Fill::Empty => None,
    };
    container(text(n.to_string()).size(typography::caption()).color(if color.is_some() { theme.accent_front() } else { theme.neutral_front() }))
        .center_x(Length::Fixed(RACK))
        .center_y(Length::Fixed(spacing::SPACE_24))
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: color.map(Background::Color),
            border: if color.is_none() { borders::card(theme, states::RADIUS_MD) } else { iced::Border { radius: states::RADIUS_MD.into(), ..iced::Border::default() } },
            ..Default::default()
        })
        .into()
}

fn stat<'a>(theme: Theme, label: &str, value: String) -> Element<'a, Message> {
    container(
        column![
            labels::muted(theme, label.to_string(), typography::caption()),
            text(value).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary()),
        ]
        .spacing(spacing::SPACE_4),
    )
    .padding([spacing::SPACE_10, spacing::SPACE_14])
    .style(move |_: &iced::Theme| iced::widget::container::Style { border: borders::card(theme, states::RADIUS_LG), ..Default::default() })
    .into()
}

fn layout_tab(state: &State, theme: Theme) -> Element<'_, Message> {
    let Some(r) = state.current() else {
        return card(theme, "Warehouse layout", "", labels::muted(theme, "No warehouses yet.", typography::label()).into());
    };
    let i = &r.info;
    let mut levels = column![].spacing(spacing::SPACE_8);
    for (li, racks) in i.levels.iter().enumerate() {
        let mut cells = row![].spacing(spacing::SPACE_4);
        for (ci, rack) in racks.iter().enumerate() {
            cells = cells.push(rack_cell(theme, ci + 1, rack.fill));
        }
        levels = levels.push(
            row![
                container(text(format!("Level {}", li + 1)).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary())).width(Length::Fixed(LEVEL_LABEL)),
                cells.wrap(),
            ]
            .align_y(Alignment::Center),
        );
    }
    let legend = row![
        legend_item(theme, BadgeTone::Negative, "Rack is Full"),
        legend_item(theme, BadgeTone::Neutral, "Empty Rack"),
        legend_item(theme, BadgeTone::Warning, "Rack Not Full"),
        labels::muted(theme, "Each row is one level", typography::caption()),
    ]
    .spacing(spacing::SPACE_20)
    .align_y(Alignment::Center);
    let stats = row![
        stat(theme, "Full racks", i.full.to_string()),
        stat(theme, "Not full racks", i.part.to_string()),
        stat(theme, "Empty racks", i.empty.to_string()),
        stat(theme, "Space used", format!("{}%", i.pct)),
        stat(theme, "Products on each level", r.setting.per_level.to_string()),
        stat(theme, "Product capacity", i.capacity.to_string()),
    ]
    .spacing(spacing::SPACE_12);
    let head = row![
        text(format!("Warehouse layout: {}", r.warehouse.name)).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary()),
        Space::with_width(Length::Fill),
        picker(state, theme),
        button(text(if state.rack_form_open { "Hide rack setting" } else { "Rack setting" }).size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::primary(theme))
            .on_press(Message::ToggleRackForm),
    ]
    .spacing(spacing::SPACE_12)
    .align_y(Alignment::Center);
    let layout = container(
        column![
            head,
            legend,
            container(stats).width(Length::Fill),
            labels::muted(
                theme,
                format!("{} full · {} not full · {} empty · {}% of rack space used. Racks fill by themselves from the stock held.", i.full, i.part, i.empty, i.pct),
                typography::caption()
            ),
            levels,
        ]
        .spacing(spacing::SPACE_12),
    )
    .padding(spacing::SPACE_20)
    .width(Length::Fill)
    .style(panels::card(theme, states::RADIUS_LG));
    let mut col = column![layout].spacing(spacing::SPACE_16);
    if state.rack_form_open {
        let f = state.rack_form.clone().unwrap_or_else(|| RackForm {
            levels: r.setting.levels.to_string(),
            positions: r.setting.positions.to_string(),
            per_level: r.setting.per_level.to_string(),
            qty_per: r.setting.qty_per.to_string(),
        });
        let input = |label: &'static str, value: String, which: RackField| -> Element<'_, Message> {
            column![
                text(label).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
                iced::widget::text_input("", &value)
                    .on_input(move |v| Message::RackField(which, v))
                    .style(crate::frontend::components::inputs::text(theme))
                    .size(typography::form_input())
                    .padding([spacing::SPACE_10, spacing::SPACE_12])
                    .width(Length::Fill),
            ]
            .spacing(spacing::SPACE_6)
            .into()
        };
        col = col.push(
            container(card(
                theme,
                "Rack setting",
                "Racks fill by themselves from the stock held.",
                column![
                    input("Levels", f.levels, RackField::Levels),
                    input("Rack positions per level", f.positions, RackField::Positions),
                    input("Products per level", f.per_level, RackField::PerLevel),
                    input("Quantity per rack", f.qty_per, RackField::QtyPer),
                ]
                .spacing(spacing::SPACE_12)
                .into(),
            ))
            .width(Length::Fixed(spacing::SEARCH_WIDTH * 1.2)),
        );
        col = col.push(row![
            Space::with_width(Length::Fill),
            button(text("Save rack setting").size(typography::label()).font(fonts::MEDIUM))
                .padding([spacing::SPACE_8, spacing::SPACE_16])
                .style(button_style::primary(theme))
                .on_press(Message::SaveRack),
        ]);
    }
    let rows: Vec<Vec<String>> = i
        .lines
        .iter()
        .map(|(p, status, need)| vec![p.code.clone(), p.name.clone(), p.quantity.normalize().to_string(), need.to_string(), status.label().to_string()])
        .collect();
    let products: Element<'_, Message> = if rows.is_empty() {
        labels::muted(theme, "This warehouse holds no stock.", typography::label()).into()
    } else {
        table::grid_tagged(theme, &["Code", "Product", "Quantity", "Racks needed", "Status"], &[2, 4, 1, 1, 2], &[2, 3], rows, 4, |s| match s {
            "In stock" => BadgeTone::Positive,
            "Error" => BadgeTone::Negative,
            _ => BadgeTone::Warning,
        })
    };
    col.push(card(theme, "Racks by product", "Low stock shows as Pending. No rack space left shows as Error.", products)).into()
}

fn legend_item<'a>(theme: Theme, tone: BadgeTone, label: &'static str) -> Element<'a, Message> {
    let color = match tone {
        BadgeTone::Negative => theme.negative_bg(),
        BadgeTone::Warning => theme.warning_bg(),
        _ => theme.neutral_border(),
    };
    row![
        container(Space::with_width(Length::Fixed(spacing::SPACE_30)))
            .height(Length::Fixed(spacing::SPACE_4))
            .style(move |_: &iced::Theme| iced::widget::container::Style {
                background: Some(Background::Color(color)),
                border: iced::Border { radius: states::RADIUS_PILL.into(), ..iced::Border::default() },
                ..Default::default()
            }),
        text(label).size(typography::label()).color(theme.text_primary()),
    ]
    .spacing(spacing::SPACE_8)
    .align_y(Alignment::Center)
    .into()
}

fn summary_tab(state: &State, theme: Theme) -> Element<'_, Message> {
    let mut infos: Vec<&WarehouseRacks> = state.active().collect();
    infos.sort_by_key(|w| std::cmp::Reverse(w.info.products));
    let sum = |f: fn(&WarehouseRacks) -> usize| infos.iter().map(|w| f(w)).sum::<usize>();
    let qty: Decimal = infos.iter().map(|w| w.info.quantity).sum();
    let value: Decimal = infos.iter().map(|w| w.info.value).sum();
    let headers = ["Warehouse", "Products", "Quantity", "Stock value", "Low stock", "Pallets", "Errors / Pending", "Rack spaces used", "Product capacity"];
    let mut rows = vec![vec![
        "All warehouses".to_string(),
        sum(|w| w.info.products).to_string(),
        qty.normalize().to_string(),
        money(&value.to_string()),
        sum(|w| w.info.low).to_string(),
        sum(|w| w.info.pallets).to_string(),
        format!("{} / {}", sum(|w| w.info.errors), sum(|w| w.info.pending)),
        format!("{} / {}", sum(|w| w.info.pallets), sum(|w| w.info.total)),
        sum(|w| w.info.capacity).to_string(),
    ]];
    for w in &infos {
        let i = &w.info;
        rows.push(vec![
            w.warehouse.name.clone(),
            i.products.to_string(),
            i.quantity.normalize().to_string(),
            money(&i.value.to_string()),
            i.low.to_string(),
            i.pallets.to_string(),
            format!("{} / {}", i.errors, i.pending),
            format!("{} / {} ({}%)", i.pallets, i.total, i.pct),
            i.capacity.to_string(),
        ]);
    }
    let grid: Element<'_, Message> = if infos.is_empty() {
        labels::muted(theme, "No warehouses yet.", typography::label()).into()
    } else {
        table::grid(theme, &headers, &[3, 1, 1, 2, 1, 1, 2, 2, 1], &[1, 2, 3, 4, 5, 6, 7, 8], rows, None)
    };
    let mut buttons = column![].spacing(spacing::SPACE_8);
    for w in &infos {
        buttons = buttons.push(
            button(text(format!("{} products", w.warehouse.name)).size(typography::small()))
                .padding([spacing::SPACE_6, spacing::SPACE_12])
                .style(button_style::outlined(theme, false))
                .on_press(Message::ViewProducts(w.warehouse.id.unwrap_or_default())),
        );
    }
    card(
        theme,
        "Warehouse Summary",
        "All warehouses together. Every number comes from the stock in each warehouse and updates by itself.",
        column![grid, buttons].spacing(spacing::SPACE_16).into(),
    )
}

fn stock_tab(state: &State, theme: Theme) -> Element<'_, Message> {
    let segments = tabs::segmented(theme, &SEGMENTS.map(|t| (t.to_string(), None)), state.segment, Message::Segment);
    let body: Element<'_, Message> = match state.segment {
        0 => {
            let Some(r) = state.current() else {
                return column![segments, labels::muted(theme, "No warehouses yet.", typography::label())].spacing(spacing::SPACE_16).into();
            };
            let rows: Vec<Vec<Cell<Message>>> = r
                .info
                .lines
                .iter()
                .map(|(p, _, _)| {
                    let low = p.quantity <= p.reorder;
                    vec![
                        Cell::Text(p.code.clone()),
                        Cell::Text(p.name.clone()),
                        Cell::Text(card_blocks::amount(&p.quantity.to_string())),
                        Cell::Text(money(&p.cost.to_string())),
                        Cell::Text(money(&(p.quantity * p.cost).to_string())),
                        Cell::Tag(if low { "Low" } else { "In stock" }.to_string(), if low { BadgeTone::Warning } else { BadgeTone::Positive }),
                        Cell::Button("Transfer".to_string(), Message::TransferProduct(p.product_id)),
                    ]
                })
                .collect();
            let columns = [("Code", 2, false), ("Product", 4, false), ("Qty", 1, true), ("Rate", 2, true), ("Value", 2, true), ("Status", 2, false), ("", 2, true)]
                .map(|(l, w, right)| Col::new(l, w, right))
                .into();
            column![
                card(theme, "Warehouse", "", column![labels::field_label(theme, "Warehouse"), picker(state, theme)].spacing(spacing::SPACE_8).into()),
                card_blocks::table(
                    theme,
                    card_blocks::Table {
                        title: format!("{} {} products", r.warehouse.name, icons::EN_DASH),
                        sub: String::new(),
                        buttons: Vec::new(),
                        cols: columns,
                        rows,
                        foot: Vec::new(),
                        empty: "No products are held in this warehouse.".to_string(),
                    },
                ),
            ]
            .spacing(spacing::SPACE_16)
            .into()
        }
        1 => warehouse_stock_view::transfer_view(&state.stock, theme).map(Message::Stock),
        2 => {
            let items: Vec<String> = state.stock.rows.iter().map(|r| format!("{} · {}", r.code, r.name)).collect();
            let mut out = column![
                labels::field_label(theme, "Item"),
                container(dropdown::form_select(theme, items, state.check_item.clone(), Message::CheckItem)).width(Length::Fixed(spacing::SEARCH_WIDTH * 1.2)),
            ]
            .spacing(spacing::SPACE_8);
            if let Some(chosen) = &state.check_item {
                if let Some(row) = state.stock.rows.iter().find(|r| &format!("{} · {}", r.code, r.name) == chosen) {
                    let rows: Vec<Vec<String>> = state
                        .stock
                        .warehouses
                        .iter()
                        .zip(&row.quantities)
                        .map(|(n, q)| vec![n.clone(), q.normalize().to_string(), if *q > Decimal::ZERO { "Available" } else { "Not in stock" }.to_string()])
                        .collect();
                    out = out.push(table::grid(theme, &["Warehouse", "Quantity", "Status"], &[3, 1, 2], &[1], rows, None));
                }
            }
            card(theme, "Check Availability", "Pick an item to see it in every warehouse.", out.into())
        }
        _ => {
            let infos: Vec<&WarehouseRacks> = state.active().collect();
            let qty: Decimal = infos.iter().map(|w| w.info.quantity).sum();
            let value: Decimal = infos.iter().map(|w| w.info.value).sum();
            let text_row = |cells: Vec<String>| -> Vec<Cell<Message>> { cells.into_iter().map(Cell::Text).collect() };
            let rows: Vec<Vec<Cell<Message>>> = infos
                .iter()
                .map(|w| {
                    text_row(vec![
                        w.warehouse.name.clone(),
                        w.info.products.to_string(),
                        card_blocks::amount(&w.info.quantity.to_string()),
                        money(&w.info.value.to_string()),
                        w.info.low.to_string(),
                    ])
                })
                .collect();
            let totals = vec![
                "Total".to_string(),
                infos.iter().map(|w| w.info.products).sum::<usize>().to_string(),
                card_blocks::amount(&qty.to_string()),
                money(&value.to_string()),
                infos.iter().map(|w| w.info.low).sum::<usize>().to_string(),
            ];
            let by_warehouse = card_blocks::table(
                theme,
                card_blocks::Table {
                    title: "Stock by warehouse".to_string(),
                    sub: String::new(),
                    buttons: Vec::new(),
                    cols: [("Warehouse", 4, false), ("Products", 1, true), ("Quantity", 1, true), ("Value", 2, true), ("Low stock", 1, true)].map(|(l, w, r)| Col::new(l, w, r)).into(),
                    rows,
                    foot: vec![totals],
                    empty: String::new(),
                },
            );
            let mut cols = vec![Col::new("Product", 3, false)];
            cols.extend(state.stock.warehouses.iter().map(|n| Col::new(n, 1, true)));
            cols.push(Col::new("Total", 1, true));
            let product_rows: Vec<Vec<Cell<Message>>> = state
                .stock
                .rows
                .iter()
                .map(|r| {
                    let mut cells = vec![Cell::Text(r.name.clone())];
                    cells.extend(r.quantities.iter().map(|q| Cell::Text(card_blocks::amount(&q.to_string()))));
                    cells.push(Cell::Text(card_blocks::amount(&r.total().to_string())));
                    cells
                })
                .collect();
            let by_product = card_blocks::table(
                theme,
                card_blocks::Table {
                    title: "Product by warehouse".to_string(),
                    sub: String::new(),
                    buttons: Vec::new(),
                    cols,
                    rows: product_rows,
                    foot: Vec::new(),
                    empty: "No items or warehouses yet.".to_string(),
                },
            );
            column![by_warehouse, by_product].spacing(spacing::SPACE_16).into()
        }
    };
    column![segments, body].spacing(spacing::SPACE_16).into()
}

// -- drawers -----------------------------------------------------------------

pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.confirm_delete.is_empty() {
        let what = if state.confirm_delete.len() == 1 {
            state.racks(state.confirm_delete[0]).map(|r| r.warehouse.name.clone()).unwrap_or_default()
        } else {
            format!("{} warehouses", state.confirm_delete.len())
        };
        return Some(confirmation::dialog(
            theme,
            "Please confirm",
            format!("Delete {what}? A warehouse that holds stock cannot be deleted."),
            "Yes, delete",
            true,
            Message::ConfirmDelete,
            Message::CancelDelete,
        ));
    }
    if let Some(form) = &state.form {
        return Some(form_drawer(form, theme));
    }
    let r = state.racks(state.drawer?)?;
    Some(details_drawer(state, r, theme))
}

fn dash(v: &Option<String>) -> String {
    v.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "—".into())
}

fn details_drawer<'a>(state: &'a State, r: &'a WarehouseRacks, theme: Theme) -> Element<'a, Message> {
    let w = &r.warehouse;
    let id = w.id.unwrap_or_default();
    let i = &r.info;
    let tab = state.drawer_tab.min(DRAWER_TABS.len() - 1);
    let tile = |label: &str, value: String| Tile { icon: record_drawer::tile_icon(label), label: label.to_string(), value, negative: false };
    let tiles = if tab == 0 {
        vec![
            tile("Full", i.full.to_string()),
            tile("Not full", i.part.to_string()),
            tile("Empty", i.empty.to_string()),
            tile("Space used", format!("{}%", i.pct)),
        ]
    } else {
        vec![
            tile("Products", i.products.to_string()),
            tile("Total quantity", i.quantity.normalize().to_string()),
            tile("Stock value", money(&i.value.to_string())),
            tile("Low or out items", i.low.to_string()),
        ]
    };
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
        Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
    ];
    actions.push(if w.is_active {
        Action::new("Archive", ButtonKind::Outline, Message::SetActive(id, false))
    } else {
        Action::new("Restore", ButtonKind::Outline, Message::SetActive(id, true))
    });
    actions.push(Action::new("Delete", ButtonKind::Destructive, Message::AskDelete(vec![id])));
    record_drawer::details(record_drawer::Details {
        theme,
        title: "Warehouse Details".into(),
        initials: crate::backend::accounting::parties::initials(&w.name),
        name: w.name.clone(),
        subtitle: format!("Warehouse · {}", code_of(w)),
        aside: vec![(icons::CALENDAR, dash(&w.manager)), (icons::FILE_PLAIN, dash(&w.city))],
        info_title: "Warehouse Info".into(),
        info: vec![("Manager".into(), dash(&w.manager)), ("Phone".into(), dash(&w.phone)), ("City".into(), dash(&w.city))],
        status: Some(if w.is_active { ("Active".into(), BadgeTone::Positive) } else { ("Archived".into(), BadgeTone::Neutral) }),
        tabs: DRAWER_TABS.iter().map(|t| t.to_string()).collect(),
        active_tab: tab,
        on_tab: Box::new(Message::DrawerTab),
        on_next: Message::NextDrawerTab,
        tiles,
        actions,
        on_expand: Message::OpenPreview(id),
        on_close: Message::CloseDrawer,
    })
}

fn form_drawer(form: &Form, theme: Theme) -> Element<'_, Message> {
    let text_field = |label: &str, value: &str, wide: bool, required: bool, which: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind: FieldKind::Text,
        wide,
        required,
        on_input: Box::new(move |v| Message::FormField(which, v)),
    };
    let name = form.name.trim();
    let adding = form.id.is_none();
    record_drawer::form(record_drawer::Form {
        theme,
        title: if adding { "Add Warehouse" } else { "Edit Warehouse" }.into(),
        initials: if name.is_empty() { "+".into() } else { crate::backend::accounting::parties::initials(name) },
        name: if name.is_empty() { if adding { "New warehouse".into() } else { "Edit warehouse".into() } } else { name.to_string() },
        subtitle: if adding { "New warehouse".into() } else { form.name.clone() },
        section_title: "Warehouse Info".into(),
        fields: vec![
            text_field("Warehouse Name", &form.name, true, true, FormField::Name),
            Field {
                label: "Type".into(),
                value: form.kind.clone(),
                kind: FieldKind::Select(WAREHOUSE_TYPES.iter().map(|t| t.to_string()).collect()),
                wide: false,
                required: true,
                on_input: Box::new(|v| Message::FormField(FormField::Kind, v)),
            },
            text_field("Manager", &form.manager, false, false, FormField::Manager),
            text_field("Contact Person", &form.contact, false, false, FormField::Contact),
            text_field("Phone", &form.phone, false, false, FormField::Phone),
            text_field("Email", &form.email, false, false, FormField::Email),
            text_field("City", &form.city, false, true, FormField::City),
            Field {
                label: "Address".into(),
                value: String::new(),
                kind: FieldKind::Area(&form.address, Box::new(|a| Message::FormEdit(FormField::Address, a))),
                wide: true,
                required: false,
                on_input: Box::new(|_| Message::CloseForm),
            },
        ],
        tabs: vec!["Notes".to_string()],
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseForm),
        on_next: Message::CloseForm,
        tab_fields: vec![Field {
            label: "Notes".into(),
            value: String::new(),
            kind: FieldKind::Area(&form.notes, Box::new(|a| Message::FormEdit(FormField::Notes, a))),
            wide: true,
            required: false,
            on_input: Box::new(|_| Message::CloseForm),
        }],
        errors: form.errors.clone(),
        actions: vec![
            Action::new("Cancel", ButtonKind::Outline, Message::CloseForm),
            Action::new(if adding { "Save Warehouse" } else { "Save Changes" }, ButtonKind::Primary, Message::Save),
        ],
        on_close: Message::CloseForm,
    })
}

// -- preview -----------------------------------------------------------------

fn preview_page<'a>(state: &'a State, r: &'a WarehouseRacks, theme: Theme) -> Element<'a, Message> {
    let w = &r.warehouse;
    let id = w.id.unwrap_or_default();
    let i = &r.info;
    let tab = state.preview_tab.min(PREVIEW_TABS.len() - 1);
    let tasks: Vec<TaskCard<Message>> = i
        .lines
        .iter()
        .filter(|(_, s, _)| *s != Status::Ok)
        .map(|(p, s, _)| TaskCard {
            title: if *s == Status::Error { format!("Make room for {}", p.name) } else { format!("Reorder {}", p.name) },
            date: format!("Stock {} · reorder at {}", p.quantity.normalize(), p.reorder.normalize()),
            status: if *s == Status::Error { "Error" } else { "Low stock" }.into(),
            tone: status_tone(*s),
            action: "Layout".into(),
            on_action: Message::ViewProducts(id),
        })
        .collect();
    let tabs: Vec<(String, usize)> = [tasks.len(), r.movements.len(), state.pending.len(), 2, state.trial_balance.len(), r.movements.len()]
        .iter()
        .enumerate()
        .map(|(n, c)| (PREVIEW_TABS[n].to_string(), *c))
        .collect();
    let content: Element<'a, Message> = match tab {
        0 => record_preview::tasks(theme, tasks, "Nothing is pending."),
        1 => record_preview::table(
            theme,
            &[("Reference", false), ("Description", false), ("Date", false), ("Quantity", true)],
            r.movements
                .iter()
                .rev()
                .map(|(m, product)| vec![m.reference.clone().unwrap_or_else(|| format!("SM-{}", m.id.unwrap_or_default())), format!("{} · {}", m.movement_type.as_str().replace('_', " "), product), m.movement_date.to_string(), m.quantity_delta.normalize().to_string()])
                .collect(),
            "No documents in this period.",
        ),
        2 => record_preview::info_cards(
            theme,
            state.pending.iter().map(|(n, d)| InfoCard { title: n.clone(), key: format!("Goods receipt · {d}"), value: "Not posted yet".into(), bad: false }).collect(),
            "Nothing is pending.",
        ),
        3 => record_preview::info_cards(
            theme,
            vec![
                InfoCard { title: "Rack usage".into(), key: "Space used".into(), value: format!("{}% · {} full, {} part, {} empty", i.pct, i.full, i.part, i.empty), bad: false },
                InfoCard { title: "Layout".into(), key: "Levels · positions".into(), value: format!("{} levels · {} positions · {} racks", r.setting.levels, r.setting.positions, i.total), bad: false },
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
            let side = |incoming: bool| -> Vec<(String, String, String)> {
                r.movements
                    .iter()
                    .filter(|(m, _)| (m.quantity_delta >= Decimal::ZERO) == incoming)
                    .map(|(m, _)| (m.movement_date.to_string(), m.reference.clone().unwrap_or_else(|| format!("SM-{}", m.id.unwrap_or_default())), m.quantity_delta.abs().normalize().to_string()))
                    .collect()
            };
            record_preview::t_account(
                theme,
                record_preview::TAccount {
                    title: w.name.clone(),
                    left: side(true),
                    right: side(false),
                    total: r.stock_in.normalize().to_string(),
                    balance: format!("{} on hand", (r.stock_in - r.stock_out).normalize()),
                    bad: false,
                },
            )
        }
    };
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: crate::backend::accounting::parties::initials(&w.name),
        name: w.name.clone(),
        line1: format!("Manager: {}", dash(&w.manager)),
        line2: dash(&w.phone),
        line3: dash(&w.address),
        chips: vec![("Documents".into(), r.movements.len()), ("Open".into(), state.pending.len()), ("Tasks".into(), tasks_len(i))],
        key1: ("Racks".into(), i.total.to_string()),
        key2: ("Space Used".into(), format!("{}%", i.pct)),
        risk: vec![
            ("Full".into(), i.full.to_string(), if i.full > 0 { BadgeTone::Warning } else { BadgeTone::Positive }),
            ("Empty".into(), i.empty.to_string(), BadgeTone::Positive),
        ],
        card_title: w.name.clone(),
        card_sub: code_of(w),
        card_values: vec![
            ("Stock in".into(), r.stock_in.normalize().to_string(), Tone::Plain),
            ("Stock out".into(), r.stock_out.normalize().to_string(), Tone::Plain),
            ("On hand".into(), (r.stock_in - r.stock_out).normalize().to_string(), if r.stock_in < r.stock_out { Tone::Bad } else { Tone::Plain }),
        ],
        on_copy: Message::Copy(dash(&w.phone)),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
            Action::new("New Transfer", ButtonKind::Primary, Message::OpenTransfer),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![("Open details".into(), Message::Open(id))],
        tabs,
        active_tab: tab,
        on_tab: Box::new(Message::PreviewTab),
        content,
    });
    scrollable(
        container(column![list_page::title_block_owned(theme, "Warehouse Preview".to_string(), w.name.clone()), preview].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

fn tasks_len(i: &crate::backend::warehouse_layout::racks::RackInfo) -> usize {
    i.lines.iter().filter(|(_, s, _)| *s != Status::Ok).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::inventory::products::Product;
    use crate::backend::inventory::stock_movements::{MovementType, StockMovement};
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::inventory_repository::InventoryRepository;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::database::database::Database;
    use rust_decimal_macros::dec;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone()).create_company(&Company::new("Acme", "PKR")).unwrap().id.unwrap();
        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: std::env::temp_dir().join(format!("memonbooks_wh_view_test_{:?}", std::thread::current().id())),
            uploads_dir: PathBuf::from("."),
        }
    }

    fn add(state: &mut State, ctx: &Ctx, name: &str, city: &str) {
        update(state, Message::OpenForm(None), ctx);
        update(state, Message::FormField(FormField::Name, name.into()), ctx);
        update(state, Message::FormField(FormField::City, city.into()), ctx);
        update(state, Message::Save, ctx);
    }

    fn stock(ctx: &Ctx, warehouse: i64, sku: &str, qty: Decimal, reorder: Decimal) {
        let repo = InventoryRepository::new(ctx.db.clone());
        let mut p = Product::new(ctx.company_id, sku, format!("Item {sku}"));
        p.reorder_level = reorder;
        let p = repo.create_product(&p).unwrap();
        repo.record_movement(&StockMovement::new(ctx.company_id, p.id.unwrap(), warehouse, chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(), MovementType::Purchase, qty)).unwrap();
    }

    #[test]
    fn a_name_and_a_city_are_required_and_the_name_is_unique_codes_count_up() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::Save, &ctx);
        let errors = state.form.as_ref().unwrap().errors.clone();
        assert!(errors.contains(&"Warehouse Name is required.".to_string()) && errors.contains(&"City is required.".to_string()));
        update(&mut state, Message::CloseForm, &ctx);
        add(&mut state, &ctx, "Main Warehouse", "Karachi");
        add(&mut state, &ctx, "Lahore Warehouse", "Lahore");
        add(&mut state, &ctx, "main warehouse", "Multan");
        assert!(state.form.as_ref().unwrap().errors.iter().any(|e| e.contains("already exists")));
        assert_eq!(state.warehouses.iter().map(|w| w.warehouse.code.clone()).collect::<Vec<_>>(), ["WH-01", "WH-02"]);
    }

    #[test]
    fn racks_fill_from_stock_and_the_rack_setting_is_checked_and_saved() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Main", "Karachi");
        let id = state.first_id().unwrap();
        stock(&ctx, id, "ITM-001", dec!(250), dec!(10));
        stock(&ctx, id, "ITM-002", dec!(5), dec!(10));
        update(&mut state, Message::Tab(1), &ctx);
        let r = state.current().unwrap();
        assert_eq!((r.info.full, r.info.part), (2, 2), "250 = 2 full + 1 part; 5 = 1 part");
        assert_eq!((r.info.low, r.info.pending, r.info.errors), (1, 1, 0));
        update(&mut state, Message::ToggleRackForm, &ctx);
        update(&mut state, Message::RackField(RackField::Levels, "11".into()), &ctx);
        update(&mut state, Message::SaveRack, &ctx);
        assert!(state.error.is_some(), "levels above 10 are refused");
        update(&mut state, Message::RackField(RackField::Levels, "1".into()), &ctx);
        update(&mut state, Message::RackField(RackField::Positions, "2".into()), &ctx);
        update(&mut state, Message::SaveRack, &ctx);
        let r = state.current().unwrap();
        assert_eq!(r.setting.total(), 2);
        assert!(r.info.errors > 0, "four racks of stock in two spaces: no room is an Error");
        assert_eq!(state.message.as_deref(), Some("Rack setting saved"));
    }

    #[test]
    fn a_warehouse_holding_stock_cannot_be_archived_or_deleted_and_the_filters_work() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Main", "Karachi");
        add(&mut state, &ctx, "Spare", "Lahore");
        let (main, spare) = (state.warehouses[0].warehouse.id.unwrap(), state.warehouses[1].warehouse.id.unwrap());
        stock(&ctx, main, "ITM-001", dec!(10), dec!(0));
        update(&mut state, Message::Tab(0), &ctx);
        update(&mut state, Message::SetActive(main, false), &ctx);
        assert!(state.error.as_deref().unwrap().contains("still holds stock"));
        update(&mut state, Message::AskDelete(vec![main]), &ctx);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert_eq!(state.warehouses.len(), 2);
        update(&mut state, Message::SetActive(spare, false), &ctx);
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::Chip(2), &ctx);
        assert!(filtered(&state).is_empty(), "no warehouse is full");
        update(&mut state, Message::ExportCsv, &ctx);
        assert!(std::fs::read_to_string(ctx.export_dir.join("warehouses_export.csv")).unwrap().starts_with("Code,Name,Type"));
    }

    #[test]
    fn every_tab_drawer_and_preview_builds_in_both_themes() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Main", "Karachi");
        let id = state.first_id().unwrap();
        stock(&ctx, id, "ITM-001", dec!(500), dec!(10));
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&State::default(), theme);
            for tab in 0..TABS.len() {
                update(&mut state, Message::Tab(tab), &ctx);
                for seg in 0..SEGMENTS.len() {
                    update(&mut state, Message::Segment(seg), &ctx);
                    let _: Element<'_, Message> = view(&state, theme);
                }
            }
            update(&mut state, Message::Tab(0), &ctx);
            update(&mut state, Message::Toggle(id), &ctx);
            update(&mut state, Message::ToggleRackForm, &ctx);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::Open(id), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::NextDrawerTab, &ctx);
            update(&mut state, Message::OpenForm(Some(id)), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::OpenPreview(id), &ctx);
            for tab in 0..PREVIEW_TABS.len() {
                update(&mut state, Message::PreviewTab(tab), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::ClosePreview, &ctx);
        }
    }

    #[test]
    fn the_products_transfer_button_opens_the_transfer_form_with_the_product_and_warehouse() {
        let ctx = ctx();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Main", "Karachi");
        let id = state.first_id().unwrap();
        stock(&ctx, id, "ITM-001", dec!(500), dec!(10));
        update(&mut state, Message::Tab(3), &ctx);
        update(&mut state, Message::ViewProducts(id), &ctx);
        let held = state.current().unwrap().info.lines[0].0.product_id;
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::TransferProduct(held), &ctx);
        assert_eq!(state.segment, 1);
        assert!(state.stock.product.as_deref().is_some_and(|p| p.starts_with(&format!("{held} · "))));
        assert!(state.stock.from.as_deref().is_some_and(|p| p.starts_with(&format!("{id} · "))));
    }
}
