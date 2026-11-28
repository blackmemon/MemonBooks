//! Customers (artifact `ML.customers`): the list with its tabs, search and
//! columns; a click opens the record drawer (balances, terms, notes); Edit
//! and Add Customer open the form drawer; the drawer's arrow opens the
//! full-page preview with the customer ledger. Archive, restore and delete
//! work on one customer or on a selection.

use std::collections::HashSet;

use chrono::{NaiveDate, Utc};
use iced::widget::{column, container, scrollable, text};
use iced::{Element, Length};
use rust_decimal::Decimal;

use crate::backend::accounting::parties::{self as ledger_rules, Balance, Ledger, Profile, Side};
use crate::backend::accounting::trial_balance::TrialBalanceLine;
use crate::backend::core::validation::Validate;
use crate::backend::parties::customers::Customer;
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::services::document_service::DocumentService;
use crate::backend::services::party_service::PartyService;
use crate::backend::transactions::documents::{Document, Kind};
use crate::database::exports::csv;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{self, Action, Editor, Field, FieldKind, Kind as ButtonKind, Tile};
use crate::frontend::components::record_preview::{self, InfoCard, TAccount, TaskCard, Tone};
use crate::frontend::components::toolbar::StatusFilter;
use crate::frontend::components::{
    button as button_style, confirmation, dropdown, fonts, icons, list_page, spacing, typography,
};
use crate::frontend::views::workflows::workflow_view::money;
use crate::frontend::views::Ctx;

/// Every column of the list, in order; the last five are hidden at first
/// (`hid:1`).
const COLUMN_LABELS: [&str; 15] = [
    "ID",
    "Name",
    "Company",
    "Phone",
    "Email",
    "Mailing Address",
    "Debit",
    "Credit",
    "Net Balance",
    "Status",
    "Contact Person",
    "NTN",
    "Payment Terms",
    "Credit Limit",
    "Created",
];
const COL_DEBIT: usize = 6;
const COL_CREDIT: usize = 7;
const COL_NET: usize = 8;
const COL_STATUS: usize = 9;
const COL_CREDIT_LIMIT: usize = 13;
const DEFAULT_COLUMN_VISIBLE: usize = 10;
/// Relative widths of the columns.
const COLUMN_PORTIONS: [u16; 15] = [2, 3, 3, 3, 4, 4, 3, 3, 3, 3, 3, 3, 3, 3, 3];
const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];
const DEFAULT_PAGE_SIZE: usize = 10;
/// The payment terms the form offers.
const TERMS: [&str; 5] = ["Due on receipt", "Net 15", "Net 30", "Net 45", "Net 60"];
/// The preview's tabs.
const PREVIEW_TABS: [&str; 6] = [
    "Open Tasks",
    "Documents",
    "Open Invoices",
    "Credit & Terms",
    "Trial Balance",
    "T-Account",
];
const DRAWER_TABS: [&str; 3] = ["Balances", "Terms", "Notes"];
const FORM_TABS: [&str; 2] = ["Balances", "Notes"];

/// What the Add/Edit drawer edits, as text.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Form {
    /// `None` while adding.
    pub id: Option<i64>,
    pub name: String,
    pub company: String,
    pub contact: String,
    pub phone: String,
    pub email: String,
    pub address: Editor,
    pub ntn: String,
    pub terms: String,
    pub status: String,
    pub credit: String,
    pub opening: String,
    pub notes: Editor,
    pub errors: Vec<String>,
}

/// Which text of the form a message edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormField {
    Name,
    Company,
    Contact,
    Phone,
    Email,
    Address,
    Ntn,
    Terms,
    Status,
    Credit,
    Opening,
    Notes,
}

#[derive(Debug, Clone, Default)]
pub struct State {
    customers: Vec<Customer>,
    /// The sales documents the balances and the ledger are worked out from.
    docs: Vec<Document>,
    today: Option<NaiveDate>,
    search: String,
    status_filter: StatusFilter,
    selected: HashSet<i64>,
    columns_open: bool,
    column_visible: Vec<bool>,
    page: usize,
    /// `0` means "not chosen yet" -- see [`State::rows_per_page`].
    page_size: usize,
    /// The customer whose drawer is open, and its tab.
    drawer: Option<i64>,
    drawer_tab: usize,
    /// The Add/Edit drawer, and its tab.
    form: Option<Form>,
    form_tab: usize,
    /// The customer whose full-page preview is open, its tab, period and menu.
    preview: Option<i64>,
    preview_tab: usize,
    preview_menu: bool,
    trial_balance: Vec<TrialBalanceLine>,
    /// Customers waiting for a "delete?" answer.
    confirm_delete: Vec<i64>,
    message: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// A row was clicked: open its drawer.
    Open(i64),
    CloseDrawer,
    DrawerTab(usize),
    NextDrawerTab,
    /// The drawer's arrow, or "Preview": the full-page preview.
    OpenPreview(i64),
    ClosePreview,
    PreviewTab(usize),
    TogglePreviewMenu,
    Copy(String),
    /// The Edit button, or Add Customer (`None`).
    OpenForm(Option<i64>),
    CloseForm,
    FormTab(usize),
    NextFormTab,
    FormField(FormField, String),
    /// An edit in a multi-line field (address, notes).
    FormEdit(FormField, iced::widget::text_editor::Action),
    Save,
    /// Archive or restore one customer (the drawer button).
    SetActive(i64, bool),
    AskDelete(Vec<i64>),
    CancelDelete,
    ConfirmDelete,
    RowSelected(i64, bool),
    SelectAllChanged(Vec<i64>, bool),
    BulkArchive,
    BulkRestore,
    BulkExportCsv,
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
    /// Leave for a sales document (the id) or for a new sale invoice (`None`).
    OpenDocument(Option<i64>),
}

impl State {
    fn rows_per_page(&self) -> usize {
        if self.page_size == 0 {
            DEFAULT_PAGE_SIZE
        } else {
            self.page_size
        }
    }

    /// The first customer's id (the screenshot tool opens it).
    pub fn first_id(&self) -> Option<i64> {
        self.customers.first().and_then(|c| c.id)
    }

    fn today(&self) -> NaiveDate {
        self.today.unwrap_or_else(|| Utc::now().date_naive())
    }

    fn customer(&self, id: i64) -> Option<&Customer> {
        self.customers.iter().find(|c| c.id == Some(id))
    }

    fn balance(&self, customer: &Customer) -> Balance {
        ledger_rules::balance(Side::Customer, &Profile::from(customer), &self.docs)
    }

    fn visible(&self) -> Vec<bool> {
        if self.column_visible.len() == COLUMN_LABELS.len() {
            self.column_visible.clone()
        } else {
            default_visible()
        }
    }
}

fn default_visible() -> Vec<bool> {
    (0..COLUMN_LABELS.len()).map(|i| i < DEFAULT_COLUMN_VISIBLE).collect()
}

pub fn load(ctx: &Ctx) -> State {
    let service = PartyService::new(ctx.db.clone());
    let mut state = State { today: Some(Utc::now().date_naive()), ..State::default() };
    match service.list_customers(ctx.company_id) {
        Ok(customers) => state.customers = customers,
        Err(err) => state.error = Some(err.to_string()),
    }
    state.docs = sales_documents(ctx);
    state
}

/// Every document that can touch a customer.
fn sales_documents(ctx: &Ctx) -> Vec<Document> {
    let service = DocumentService::new(ctx.db.clone());
    [
        Kind::SaleInvoice,
        Kind::SaleReturn,
        Kind::CashReceipt,
        Kind::BankReceipt,
        Kind::Quotation,
        Kind::SaleOrder,
        Kind::DeliveryChallan,
    ]
    .into_iter()
    .flat_map(|kind| service.list(ctx.company_id, kind).unwrap_or_default())
    .collect()
}

/// The form of an existing customer, or an empty one.
fn form_of(customer: Option<&Customer>) -> Form {
    match customer {
        Some(c) => Form {
            id: c.id,
            name: c.name.clone(),
            company: c.company_name.clone().unwrap_or_default(),
            contact: c.contact_person.clone().unwrap_or_default(),
            phone: c.phone.clone().unwrap_or_default(),
            email: c.email.clone().unwrap_or_default(),
            address: Editor::new(&c.mailing_address.clone().unwrap_or_default()),
            ntn: c.tax_id.clone().unwrap_or_default(),
            terms: ledger_rules::terms_label(c.payment_terms_days),
            status: if c.is_active { "Active" } else { "Archived" }.into(),
            credit: c.credit_limit.normalize().to_string(),
            opening: c.opening_balance.normalize().to_string(),
            notes: Editor::new(&c.notes.clone().unwrap_or_default()),
            errors: Vec::new(),
        },
        None => Form {
            terms: ledger_rules::terms_label(30),
            status: "Active".into(),
            credit: "0".into(),
            opening: "0".into(),
            ..Form::default()
        },
    }
}

/// The days a terms name stands for (`Net 30` → 30; anything else 0).
fn terms_days(label: &str) -> i32 {
    label.split_whitespace().last().and_then(|n| n.parse().ok()).unwrap_or(0)
}

fn blank_to_none(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// Checks the form and builds the customer it describes, or lists what is
/// wrong (the artifact's `editDlg` rules: a name and a phone are required,
/// the name is unique, the email looks like one, the numbers are not
/// negative).
fn customer_from(form: &Form, existing: &[Customer], company_id: i64) -> Result<Customer, Vec<String>> {
    let mut errors = Vec::new();
    let name = form.name.trim();
    if name.is_empty() {
        errors.push("Name is required.".to_string());
    } else if existing.iter().any(|c| c.id != form.id && c.name.trim().eq_ignore_ascii_case(name)) {
        errors.push("A customer with this name already exists.".to_string());
    }
    if form.phone.trim().is_empty() {
        errors.push("Phone is required.".to_string());
    }
    let email = form.email.trim();
    if !email.is_empty() && !(email.contains('@') && email.rsplit('@').next().is_some_and(|d| d.contains('.'))) {
        errors.push("Enter a valid email address.".to_string());
    }
    let number = |label: &str, value: &str, errors: &mut Vec<String>| -> Decimal {
        match value.trim() {
            "" => Decimal::ZERO,
            v => v.parse::<Decimal>().unwrap_or_else(|_| {
                errors.push(format!("{label} must be a number."));
                Decimal::ZERO
            }),
        }
    };
    let credit = number("Credit Limit", &form.credit, &mut errors);
    let opening = number("Opening Balance", &form.opening, &mut errors);
    if credit < Decimal::ZERO {
        errors.push("Credit limit cannot be negative.".to_string());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut customer = existing
        .iter()
        .find(|c| c.id.is_some() && c.id == form.id)
        .cloned()
        .unwrap_or_else(|| Customer::new(company_id, name));
    customer.name = name.to_string();
    customer.company_name = blank_to_none(&form.company);
    customer.contact_person = blank_to_none(&form.contact);
    customer.phone = blank_to_none(&form.phone);
    customer.email = blank_to_none(&form.email);
    customer.mailing_address = blank_to_none(&form.address.text());
    customer.tax_id = blank_to_none(&form.ntn);
    customer.payment_terms_days = terms_days(&form.terms);
    customer.is_active = form.status != "Archived";
    customer.credit_limit = credit;
    customer.opening_balance = opening;
    customer.notes = blank_to_none(&form.notes.text());
    customer.validate().map_err(|e| vec![e.to_string()])?;
    Ok(customer)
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
        Message::DrawerTab(i) => state.drawer_tab = i.min(DRAWER_TABS.len() - 1),
        Message::NextDrawerTab => state.drawer_tab = (state.drawer_tab + 1) % DRAWER_TABS.len(),
        Message::OpenPreview(id) => {
            state.drawer = None;
            state.form = None;
            state.preview = Some(id);
            state.preview_tab = 0;
            state.preview_menu = false;
            state.docs = sales_documents(ctx);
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
        Message::Copy(_) | Message::OpenDocument(_) => {}
        Message::OpenForm(id) => {
            state.drawer = None;
            state.preview_menu = false;
            state.form = Some(form_of(id.and_then(|id| state.customer(id))));
            state.form_tab = 0;
        }
        Message::CloseForm => state.form = None,
        Message::FormTab(i) => state.form_tab = i.min(FORM_TABS.len() - 1),
        Message::NextFormTab => state.form_tab = (state.form_tab + 1) % FORM_TABS.len(),
        Message::FormField(field, value) => {
            if let Some(form) = &mut state.form {
                match field {
                    FormField::Name => form.name = value,
                    FormField::Company => form.company = value,
                    FormField::Contact => form.contact = value,
                    FormField::Phone => form.phone = value,
                    FormField::Email => form.email = value,
                    FormField::Address | FormField::Notes => {}
                    FormField::Ntn => form.ntn = value,
                    FormField::Terms => form.terms = value,
                    FormField::Status => form.status = value,
                    FormField::Credit => form.credit = value,
                    FormField::Opening => form.opening = value,
                }
            }
        }
        Message::FormEdit(field, action) => {
            if let Some(form) = &mut state.form {
                match field {
                    FormField::Address => form.address.perform(action),
                    FormField::Notes => form.notes.perform(action),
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
        Message::RowSelected(id, checked) => {
            if checked {
                state.selected.insert(id);
            } else {
                state.selected.remove(&id);
            }
        }
        Message::SelectAllChanged(ids, checked) => {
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
        Message::PageSizeChanged(size) => {
            state.page_size = size;
            state.page = 0;
        }
        Message::PrevPage => state.page = state.page.saturating_sub(1),
        Message::GoToPage(index) => state.page = index,
        Message::BulkExportCsv => export_csv(state, ctx),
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
        Message::SelectAllColumns => state.column_visible = vec![true; COLUMN_LABELS.len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; COLUMN_LABELS.len()],
        Message::ResetColumns => state.column_visible = default_visible(),
    }
}

fn save(state: &mut State, ctx: &Ctx) {
    let Some(form) = state.form.clone() else { return };
    let customer = match customer_from(&form, &state.customers, ctx.company_id) {
        Ok(customer) => customer,
        Err(errors) => {
            if let Some(f) = &mut state.form {
                f.errors = errors;
            }
            return;
        }
    };
    let service = PartyService::new(ctx.db.clone());
    let result = match customer.id {
        Some(id) => service.update_customer(&customer).map(|()| {
            if let Some(slot) = state.customers.iter_mut().find(|c| c.id == Some(id)) {
                *slot = customer.clone();
            }
        }),
        None => service.create_customer(&customer).map(|created| state.customers.push(created)),
    };
    match result {
        Ok(()) => {
            state.message = Some(if form.id.is_some() { "Saved changes." } else { "Customer added." }.into());
            state.form = None;
        }
        Err(err) => {
            if let Some(f) = &mut state.form {
                f.errors = vec![err.to_string()];
            }
        }
    }
}

fn delete(state: &mut State, ctx: &Ctx) {
    let service = PartyService::new(ctx.db.clone());
    let ids = std::mem::take(&mut state.confirm_delete);
    let (mut deleted, mut failures) = (0, Vec::new());
    for id in ids {
        let name = state.customer(id).map(|c| c.name.clone()).unwrap_or_default();
        match service.delete_customer(id) {
            Ok(()) => {
                deleted += 1;
                state.customers.retain(|c| c.id != Some(id));
                state.selected.remove(&id);
            }
            Err(_) => failures.push(format!("{name}: it is used in documents")),
        }
    }
    if failures.is_empty() {
        state.message = Some(format!("Deleted {deleted} customer(s)."));
    } else {
        state.error = Some(format!("Deleted {deleted}; {}", failures.join("; ")));
    }
}

/// Archive (`active == false`) or restore (`true`) every selected customer.
fn set_selected_active(state: &mut State, ctx: &Ctx, active: bool) {
    state.message = None;
    state.error = None;
    let service = PartyService::new(ctx.db.clone());
    let mut changed = 0;
    let mut failures = Vec::new();
    for id in state.selected.clone() {
        let Some(slot) = state.customers.iter_mut().find(|r| r.id == Some(id)) else { continue };
        if slot.is_active == active {
            continue;
        }
        let mut updated = slot.clone();
        updated.is_active = active;
        match service.update_customer(&updated) {
            Ok(()) => {
                *slot = updated;
                changed += 1;
            }
            Err(err) => failures.push(format!("customer #{id}: {err}")),
        }
    }
    let verb = if active { "Restored" } else { "Archived" };
    if failures.is_empty() {
        state.message = Some(format!("{verb} {changed} customer(s)."));
    } else {
        state.error = Some(format!("{verb} {changed}; {} failed -- {}", failures.len(), failures.join("; ")));
    }
}

fn export_csv(state: &mut State, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    let chosen: Vec<&Customer> = if state.selected.is_empty() {
        filtered(state)
    } else {
        state.customers.iter().filter(|c| c.id.is_some_and(|id| state.selected.contains(&id))).collect()
    };
    let rows: Vec<Vec<String>> = chosen.iter().map(|c| (0..COLUMN_LABELS.len()).map(|col| cell_text(state, c, col)).collect()).collect();
    let path = ctx.export_path("customers_export.csv");
    match std::fs::write(&path, csv::export_csv(&COLUMN_LABELS, &rows)) {
        Ok(()) => state.message = Some(format!("Exported {} customer(s) to {}", chosen.len(), path.display())),
        Err(err) => state.error = Some(err.to_string()),
    }
}

/// The customers passing the tab and the search (artifact `hay`: every text
/// column).
fn filtered(state: &State) -> Vec<&Customer> {
    let query = state.search.trim().to_lowercase();
    state
        .customers
        .iter()
        .filter(|c| state.status_filter.matches(c.is_active))
        .filter(|c| {
            query.is_empty()
                || (0..COL_DEBIT).any(|col| cell_text(state, c, col).to_lowercase().contains(&query))
        })
        .collect()
}

/// What a column shows for a customer.
fn cell_text(state: &State, c: &Customer, col: usize) -> String {
    let dash = |v: &Option<String>| v.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| "—".to_string());
    let balance = || state.balance(c);
    match col {
        0 => ledger_rules::display_id(c.id.unwrap_or_default()),
        1 => c.name.clone(),
        2 => c.company_name.clone().filter(|s| !s.trim().is_empty()).unwrap_or_else(|| c.name.clone()),
        3 => dash(&c.phone),
        4 => dash(&c.email),
        5 => dash(&c.mailing_address),
        COL_DEBIT => money(&balance().dr.to_string()),
        COL_CREDIT => money(&balance().cr.to_string()),
        COL_NET => money(&balance().net().to_string()),
        COL_STATUS => if c.is_active { "Active" } else { "Archived" }.to_string(),
        10 => dash(&c.contact_person),
        11 => dash(&c.tax_id),
        12 => ledger_rules::terms_label(c.payment_terms_days),
        COL_CREDIT_LIMIT => money(&c.credit_limit.to_string()),
        _ => c.created_on.map(|d| d.to_string()).unwrap_or_else(|| "—".to_string()),
    }
}

/// The page's gutter: the crumb above already leaves the top margin.
fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

const TITLE: &str = "Customers";
const SUBTITLE: &str = "People and companies you sell to.";

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    if let Some(id) = state.preview {
        if let Some(customer) = state.customer(id) {
            return preview_page(state, customer, theme);
        }
    }
    list(state, theme)
}

/// Same as [`view`]; the sidebar names the page, so the section switcher is
/// not shown.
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
    let total = found.len();
    let size = state.rows_per_page();
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<&Customer> = found.iter().skip(page * size).take(size).copied().collect();
    let visible_columns = state.visible();

    let columns: Vec<ColumnDef> = COLUMN_LABELS
        .iter()
        .enumerate()
        .map(|(i, label)| {
            let c = ColumnDef::new(label, Length::FillPortion(COLUMN_PORTIONS[i]));
            if matches!(i, COL_DEBIT | COL_CREDIT | COL_NET | COL_CREDIT_LIMIT) { c.right() } else { c }
        })
        .collect();
    let rows: Vec<Row> = visible
        .iter()
        .map(|c| {
            let balance = state.balance(c);
            let cells = (0..COLUMN_LABELS.len())
                .map(|col| match col {
                    0 => Cell::strong(cell_text(state, c, col)),
                    COL_NET => Cell::money(cell_text(state, c, col), balance.net() < Decimal::ZERO),
                    COL_DEBIT | COL_CREDIT | COL_CREDIT_LIMIT => Cell::money(cell_text(state, c, col), false),
                    COL_STATUS => {
                        if c.is_active {
                            Cell::status("Active", BadgeTone::Positive)
                        } else {
                            Cell::status("Archived", BadgeTone::Neutral)
                        }
                    }
                    _ => Cell::text(cell_text(state, c, col)),
                })
                .collect();
            Row::new(cells).highlighted(state.drawer == c.id)
        })
        .collect();
    let ids: Vec<i64> = visible.iter().map(|c| c.id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let (select_ids, row_ids, open_ids) = (ids.clone(), ids.clone(), ids.clone());
    let table = data_table::view_flat(
        theme,
        columns,
        &visible_columns,
        rows,
        Some(flags),
        move |i, on| Message::RowSelected(row_ids[i], on),
        move |on| Message::SelectAllChanged(select_ids.clone(), on),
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

    let active = state.customers.iter().filter(|c| c.is_active).count();
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.customers.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.customers.len() - active)),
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
        search_placeholder: "Search customers...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ToggleColumns,
        on_export: Message::BulkExportCsv,
        add_label: "Add Customer",
        on_add: Message::OpenForm(None),
        columns_button: true,
        after_search: None,
        leading_tools: Vec::new(),
    });

    let mut content = column![bar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| iced::widget::button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
        content = content.push(
            iced::widget::row![
                text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
                bulk("Archive Selected").style(button_style::neutral(theme)).on_press(Message::BulkArchive),
                bulk("Restore Selected").style(button_style::neutral(theme)).on_press(Message::BulkRestore),
                bulk("Delete Selected")
                    .style(button_style::destructive(theme))
                    .on_press(Message::AskDelete(state.selected.iter().copied().collect())),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center),
        );
    }
    if state.columns_open {
        content = content.push(data_table::columns_panel(
            theme,
            &COLUMN_LABELS,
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
        container(column![list_page::title_block(theme, TITLE, SUBTITLE), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

// -- drawers and dialogs --------------------------------------------------

/// The layer over the page: the delete question, the Add/Edit drawer or the
/// record drawer, whichever is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if !state.confirm_delete.is_empty() {
        let names: Vec<String> = state
            .confirm_delete
            .iter()
            .filter_map(|id| state.customer(*id).map(|c| c.name.clone()))
            .collect();
        let what = if names.len() == 1 { names[0].clone() } else { format!("{} customers", names.len()) };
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
    let customer = state.customer(state.drawer?)?;
    Some(details_drawer(state, customer, theme))
}

fn details_drawer<'a>(state: &'a State, c: &'a Customer, theme: Theme) -> Element<'a, Message> {
    let id = c.id.unwrap_or_default();
    let b = state.balance(c);
    let tab = state.drawer_tab.min(DRAWER_TABS.len() - 1);
    let tile = |label: &str, value: String, negative: bool| Tile {
        icon: record_drawer::tile_icon(label),
        label: label.to_string(),
        value,
        negative,
    };
    let tiles = match tab {
        0 => vec![
            tile("Debit", money(&b.dr.to_string()), false),
            tile("Credit", money(&b.cr.to_string()), false),
            tile("Net balance", money(&b.net().to_string()), false),
            tile("Credit limit", money(&c.credit_limit.to_string()), false),
            tile("Opening balance", money(&c.opening_balance.to_string()), false),
            tile("Available limit", money(&b.available().to_string()), false),
        ],
        1 => vec![
            tile("NTN", c.tax_id.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()), false),
            tile("Payment terms", ledger_rules::terms_label(c.payment_terms_days), false),
            tile("Company", cell_text(state, c, 2), false),
        ],
        _ => vec![tile("Notes", c.notes.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "No notes".into()), false)],
    };
    let created = c.created_on.map(|d| d.to_string()).unwrap_or_else(|| "—".into());
    let address = c.mailing_address.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into());
    let phone = c.phone.clone().unwrap_or_default();
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(id)),
        Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
    ];
    actions.push(if c.is_active {
        Action::new("Archive", ButtonKind::Outline, Message::SetActive(id, false))
    } else {
        Action::new("Restore", ButtonKind::Outline, Message::SetActive(id, true))
    });
    actions.push(Action::new("Delete", ButtonKind::Destructive, Message::AskDelete(vec![id])));
    record_drawer::details(record_drawer::Details {
        theme,
        title: "Customer Details".into(),
        initials: ledger_rules::initials(&c.name),
        name: c.name.clone(),
        subtitle: format!("Customer · {}", ledger_rules::display_id(id)),
        aside: vec![(icons::CALENDAR, created.clone()), (icons::FILE_PLAIN, address.clone())],
        info_title: "Customer Info".into(),
        info: vec![
            ("Account since".into(), created),
            ("Mailing address".into(), address),
            ("Contact person".into(), c.contact_person.clone().unwrap_or_default()),
            ("Call".into(), phone),
        ],
        status: Some(if c.is_active { ("Active".into(), BadgeTone::Positive) } else { ("Archived".into(), BadgeTone::Neutral) }),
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

fn form_drawer<'a>(state: &'a State, form: &'a Form, theme: Theme) -> Element<'a, Message> {
    let field = |label: &str, value: &str, kind: FieldKind<'a, Message>, wide: bool, required: bool, which: FormField| Field {
        label: label.to_string(),
        value: value.to_string(),
        kind,
        wide,
        required,
        on_input: Box::new(move |v| Message::FormField(which, v)),
    };
    let terms = dropdown::options_with(TERMS.iter().copied(), &form.terms);
    let tab = state.form_tab.min(FORM_TABS.len() - 1);
    let tab_fields = match tab {
        0 => vec![
            field("Credit Limit", &form.credit, FieldKind::Text, false, false, FormField::Credit),
            field("Opening Balance", &form.opening, FieldKind::Text, false, false, FormField::Opening),
        ],
        _ => vec![field("Notes", "", FieldKind::Area(&form.notes, Box::new(|a| Message::FormEdit(FormField::Notes, a))), true, false, FormField::Notes)],
    };
    let name = form.name.trim();
    let adding = form.id.is_none();
    record_drawer::form(record_drawer::Form {
        theme,
        title: if adding { "Add Customer" } else { "Edit Customer" }.into(),
        initials: if name.is_empty() { "+".into() } else { ledger_rules::initials(name) },
        name: if name.is_empty() { if adding { "New customer".into() } else { "Edit customer".into() } } else { name.to_string() },
        subtitle: form.id.map(ledger_rules::display_id).unwrap_or_else(|| "New customer".into()),
        section_title: "Account Info".into(),
        fields: vec![
            field("Name", &form.name, FieldKind::Text, true, true, FormField::Name),
            field("Company Name", &form.company, FieldKind::Text, false, false, FormField::Company),
            field("Contact Person", &form.contact, FieldKind::Text, false, false, FormField::Contact),
            field("Phone", &form.phone, FieldKind::Text, false, true, FormField::Phone),
            field("Email", &form.email, FieldKind::Text, true, false, FormField::Email),
            field("Mailing Address", "", FieldKind::Area(&form.address, Box::new(|a| Message::FormEdit(FormField::Address, a))), true, false, FormField::Address),
            field("NTN (tax number)", &form.ntn, FieldKind::Text, false, false, FormField::Ntn),
            field("Payment Terms", &form.terms, FieldKind::Select(terms), false, false, FormField::Terms),
            field("Status", &form.status, FieldKind::Select(vec!["Active".into(), "Archived".into()]), false, false, FormField::Status),
        ],
        tabs: FORM_TABS.iter().map(|t| t.to_string()).collect(),
        active_tab: tab,
        on_tab: Box::new(Message::FormTab),
        on_next: Message::NextFormTab,
        tab_fields,
        errors: form.errors.clone(),
        actions: vec![
            Action::new("Cancel", ButtonKind::Outline, Message::CloseForm),
            Action::new(if adding { "Save Customer" } else { "Save Changes" }, ButtonKind::Primary, Message::Save),
        ],
        on_close: Message::CloseForm,
    })
}

// -- the preview page ------------------------------------------------------

/// `Nil`, or the amount with `Dr` (debit side ahead) or `Cr`.
fn balance_text(net: Decimal) -> String {
    if net.is_zero() {
        "Nil".into()
    } else {
        format!("{} {}", money(&net.abs().to_string()), if net > Decimal::ZERO { "Dr" } else { "Cr" })
    }
}

fn tone_of(status: &str) -> BadgeTone {
    match status {
        "Overdue" | "Attention" => BadgeTone::Negative,
        "Open" | "Info needed" => BadgeTone::Warning,
        _ => BadgeTone::Neutral,
    }
}

fn preview_page<'a>(state: &'a State, c: &'a Customer, theme: Theme) -> Element<'a, Message> {
    let id = c.id.unwrap_or_default();
    let ledger: Ledger = ledger_rules::ledger(Side::Customer, &Profile::from(c), &state.docs, state.today());
    let b = ledger.balance;
    let name = c.name.clone();
    let tabs: Vec<(String, usize)> = [
        ledger.tasks.len(),
        ledger.documents.len(),
        ledger.open_invoices.len(),
        2,
        state.trial_balance.len(),
        ledger.entries.len(),
    ]
    .iter()
    .enumerate()
    .map(|(i, n)| (PREVIEW_TABS[i].to_string(), *n))
    .collect();
    let tab = state.preview_tab.min(PREVIEW_TABS.len() - 1);

    let content: Element<'a, Message> = match tab {
        0 => record_preview::tasks(
            theme,
            ledger
                .tasks
                .iter()
                .map(|t| TaskCard {
                    title: t.title.clone(),
                    date: t.when.clone(),
                    status: t.status.clone(),
                    tone: tone_of(&t.status),
                    action: if t.status == "Info needed" || t.status == "Attention" { "Edit" } else { "Open" }.into(),
                    on_action: if t.status == "Info needed" || t.status == "Attention" {
                        Message::OpenForm(Some(id))
                    } else {
                        Message::OpenDocument(None)
                    },
                })
                .collect(),
            "Nothing is pending.",
        ),
        1 => record_preview::table(
            theme,
            &[("Number", false), ("Description", false), ("Date", false), ("Due Date", false), ("Amount", true)],
            ledger
                .documents
                .iter()
                .map(|d| vec![d.number.clone(), d.description.clone(), d.date.clone(), if d.due.is_empty() { "—".into() } else { d.due.clone() }, d.amount.round_dp(0).to_string()])
                .collect(),
            "No documents in this period.",
        ),
        2 => record_preview::info_cards(
            theme,
            ledger
                .open_invoices
                .iter()
                .map(|i| InfoCard {
                    title: i.number.clone(),
                    key: format!("Sale invoice · {}", i.date),
                    value: format!("{} · {}", if i.overdue { format!("Overdue since {}", i.due) } else { "Open".to_string() }, money(&i.outstanding.to_string())),
                    bad: i.overdue,
                })
                .collect(),
            "Nothing is pending.",
        ),
        3 => record_preview::info_cards(
            theme,
            vec![
                InfoCard {
                    title: "Credit limit".into(),
                    key: "Limit used".into(),
                    value: if c.credit_limit > Decimal::ZERO { format!("{}% of {}", b.used_percent(), money(&c.credit_limit.to_string())) } else { "No limit set".into() },
                    bad: b.used_percent() > 80,
                },
                InfoCard { title: "Payment terms".into(), key: "Terms".into(), value: ledger_rules::terms_label(c.payment_terms_days), bad: false },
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
                ledger
                    .entries
                    .iter()
                    .filter(|e| if debit { e.debit > Decimal::ZERO } else { e.credit > Decimal::ZERO })
                    .map(|e| (e.date.clone(), if e.number.is_empty() { e.detail.clone() } else { e.number.clone() }, (if debit { e.debit } else { e.credit }).round_dp(0).to_string()))
                    .collect()
            };
            record_preview::t_account(
                theme,
                TAccount {
                    title: "Accounts Receivable".into(),
                    left: side(true),
                    right: side(false),
                    total: b.debit_total().round_dp(0).to_string(),
                    balance: balance_text(b.debit_total() - b.credit_total()),
                    bad: b.debit_total() > b.credit_total(),
                },
            )
        }
    };

    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: ledger_rules::initials(&name),
        name: name.clone(),
        line1: cell_text(state, c, 2),
        line2: c.phone.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()),
        line3: c.mailing_address.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "—".into()),
        chips: vec![
            ("Documents".into(), ledger.documents.len()),
            ("Open".into(), ledger.open_invoices.len()),
            ("Tasks".into(), ledger.tasks.len()),
        ],
        key1: ("Customer Since".into(), c.created_on.map(|d| d.to_string()).unwrap_or_else(|| "—".into())),
        key2: ("Payment Terms".into(), ledger_rules::terms_label(c.payment_terms_days)),
        risk: vec![
            ("Credit used".into(), format!("{}%", b.used_percent()), if b.used_percent() > 80 { BadgeTone::Negative } else { BadgeTone::Positive }),
            ("Status".into(), if c.is_active { "Active" } else { "Archived" }.into(), if c.is_active { BadgeTone::Positive } else { BadgeTone::Neutral }),
        ],
        card_title: "Account Balance".into(),
        card_sub: ledger_rules::display_id(id),
        card_values: vec![
            ("Debit".into(), money(&b.debit_total().to_string()), Tone::Bad),
            ("Credit".into(), money(&b.credit_total().to_string()), Tone::Plain),
            (
                "Balance".into(),
                balance_text(b.debit_total() - b.credit_total()),
                if b.debit_total() > b.credit_total() { Tone::Bad } else { Tone::Plain },
            ),
        ],
        on_copy: Message::Copy(c.phone.clone().unwrap_or_default()),
        buttons: vec![
            Action::new("Back to list", ButtonKind::Outline, Message::ClosePreview),
            Action::new("Edit", ButtonKind::Outline, Message::OpenForm(Some(id))),
            Action::new("New Sale", ButtonKind::Primary, Message::OpenDocument(None)),
        ],
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![("Open details".into(), Message::Open(id))],
        tabs,
        active_tab: tab,
        on_tab: Box::new(Message::PreviewTab),
        content,
    });
    let heading = list_page::title_block_owned(theme, "Customer Preview".to_string(), name);
    scrollable(
        container(column![heading, preview].width(Length::Fill)).padding(page_padding()).width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::{self, OrganizationRepository};
    use crate::backend::repositories::party_repository;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx_with_company() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let _ = (organization_repository::MIGRATIONS, party_repository::MIGRATIONS);
        let company_id = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("Acme Trading Co", "USD"))
            .unwrap()
            .id
            .unwrap();
        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: std::env::temp_dir().join(format!("memonbooks_customers_view_test_{:?}", std::thread::current().id())),
            uploads_dir: PathBuf::from("."),
        }
    }

    fn add(state: &mut State, ctx: &Ctx, name: &str, phone: &str) {
        update(state, Message::OpenForm(None), ctx);
        update(state, Message::FormField(FormField::Name, name.into()), ctx);
        update(state, Message::FormField(FormField::Phone, phone.into()), ctx);
        update(state, Message::Save, ctx);
    }

    #[test]
    fn adding_needs_a_name_and_a_phone_and_lists_every_problem() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        update(&mut state, Message::FormField(FormField::Email, "nope".into()), &ctx);
        update(&mut state, Message::FormField(FormField::Credit, "-5".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        let errors = &state.form.as_ref().unwrap().errors;
        assert!(errors.contains(&"Name is required.".to_string()));
        assert!(errors.contains(&"Phone is required.".to_string()));
        assert!(errors.contains(&"Enter a valid email address.".to_string()));
        assert!(errors.contains(&"Credit limit cannot be negative.".to_string()));
        assert!(state.customers.is_empty());
    }

    #[test]
    fn a_saved_customer_keeps_every_field_and_shows_in_the_columns() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        update(&mut state, Message::OpenForm(None), &ctx);
        for (field, value) in [
            (FormField::Name, "Al-Noor Textiles"),
            (FormField::Company, "Al-Noor (Pvt) Ltd"),
            (FormField::Contact, "Ahmed Raza"),
            (FormField::Phone, "0300-5551001"),
            (FormField::Email, "accounts@alnoor.pk"),
                        (FormField::Ntn, "1234567-8"),
            (FormField::Terms, "Net 45"),
            (FormField::Credit, "500000"),
            (FormField::Opening, "1000"),
                    ] {
            update(&mut state, Message::FormField(field, value.into()), &ctx);
        }
        let paste = |text: &str| iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(std::sync::Arc::new(text.to_string())));
        update(&mut state, Message::FormEdit(FormField::Address, paste("Mall Road\nLahore")), &ctx);
        update(&mut state, Message::FormEdit(FormField::Notes, paste("Pays late")), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.form.is_none(), "a good form closes");
        let c = &state.customers[0];
        assert_eq!(c.payment_terms_days, 45);
        assert_eq!(cell_text(&state, c, 0), "CUS-001");
        assert_eq!(cell_text(&state, c, 2), "Al-Noor (Pvt) Ltd");
        assert_eq!(cell_text(&state, c, COL_DEBIT), "Rs 0.00", "the Debit column is the documents only");
        assert_eq!(cell_text(&state, c, COL_NET), "Rs 1,000.00", "the opening balance is owed");
        assert_eq!(cell_text(&state, c, 12), "Net 45");
        let reloaded = load(&ctx);
        assert_eq!(reloaded.customers[0].mailing_address.as_deref(), Some("Mall Road\nLahore"), "the address keeps its line break");
        assert_eq!(reloaded.customers[0].contact_person.as_deref(), Some("Ahmed Raza"));
        assert_eq!(reloaded.customers[0].notes.as_deref(), Some("Pays late"));
    }

    #[test]
    fn a_name_that_is_taken_is_refused_and_editing_the_same_customer_is_fine() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Sunrise Home Store", "0321");
        add(&mut state, &ctx, "sunrise home store", "0322");
        assert_eq!(state.customers.len(), 1);
        assert!(state.form.as_ref().unwrap().errors.iter().any(|e| e.contains("already exists")));
        let id = state.customers[0].id.unwrap();
        update(&mut state, Message::OpenForm(Some(id)), &ctx);
        update(&mut state, Message::FormField(FormField::Phone, "0999".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.customers[0].phone.as_deref(), Some("0999"));
    }

    #[test]
    fn the_drawer_opens_on_a_row_and_leads_to_edit_preview_archive_and_delete() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Comfort Linens", "0333");
        let id = state.customers[0].id.unwrap();
        update(&mut state, Message::Open(id), &ctx);
        assert_eq!(state.drawer, Some(id));
        update(&mut state, Message::NextDrawerTab, &ctx);
        assert_eq!(state.drawer_tab, 1);
        update(&mut state, Message::SetActive(id, false), &ctx);
        assert!(!state.customers[0].is_active);
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert!(filtered(&state).is_empty(), "an archived customer leaves the Active tab");
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::OpenPreview(id), &ctx);
        assert_eq!((state.drawer, state.preview), (None, Some(id)));
        update(&mut state, Message::ClosePreview, &ctx);
        update(&mut state, Message::AskDelete(vec![id]), &ctx);
        assert_eq!(state.confirm_delete, vec![id]);
        update(&mut state, Message::ConfirmDelete, &ctx);
        assert!(state.customers.is_empty());
    }

    #[test]
    fn tabs_search_and_columns_narrow_the_list() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Alpha", "0300");
        add(&mut state, &ctx, "Beta", "0301");
        let id = state.customers[1].id.unwrap();
        update(&mut state, Message::SetActive(id, false), &ctx);
        update(&mut state, Message::StatusFilterChanged(StatusFilter::Active), &ctx);
        assert_eq!(filtered(&state).len(), 1);
        update(&mut state, Message::ResetAll, &ctx);
        update(&mut state, Message::SearchChanged("0301".into()), &ctx);
        assert_eq!(filtered(&state).len(), 1, "the search covers the phone column");
        assert_eq!(state.visible().iter().filter(|v| **v).count(), 10, "five columns start hidden");
        update(&mut state, Message::ColumnToggled(14), &ctx);
        assert!(state.visible()[14]);
        update(&mut state, Message::ResetColumns, &ctx);
        assert!(!state.visible()[14]);
    }

    #[test]
    fn exporting_writes_every_column_of_the_listed_customers() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Alpha", "0300");
        update(&mut state, Message::BulkExportCsv, &ctx);
        let text = std::fs::read_to_string(ctx.export_dir.join("customers_export.csv")).unwrap();
        assert!(text.starts_with("ID,Name,Company,Phone,Email,Mailing Address,Debit,Credit,Net Balance,Status"));
        assert_eq!(text.lines().count(), 2);
    }

    #[test]
    fn every_screen_state_builds_in_both_themes() {
        let ctx = ctx_with_company();
        let mut state = load(&ctx);
        add(&mut state, &ctx, "Alpha", "0300");
        let id = state.customers[0].id.unwrap();
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&State::default(), theme);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::Open(id), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::OpenForm(Some(id)), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::AskDelete(vec![id]), &ctx);
            assert!(overlay(&state, theme).is_some());
            update(&mut state, Message::CancelDelete, &ctx);
            update(&mut state, Message::OpenPreview(id), &ctx);
            for tab in 0..PREVIEW_TABS.len() {
                update(&mut state, Message::PreviewTab(tab), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::TogglePreviewMenu, &ctx);
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::ClosePreview, &ctx);
        }
    }
}
