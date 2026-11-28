//! One list, form and preview for every document type of the workflow
//! engine (`backend::transactions::documents`): the 14 trade, money and
//! journal documents of the artifact. The page is driven entirely by the
//! record kind -- its header fields, line columns, footers, statuses and
//! "convert to next document" chain come from `Kind`, so every type looks
//! and behaves the same way.

use iced::widget::{
    button, column, container, pick_list, row, scrollable, text, text_input, Space,
};
use iced::{Alignment, Element, Length};
use rust_decimal::Decimal;

use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::repositories::inventory_repository::InventoryRepository;
use crate::backend::repositories::party_repository::PartyRepository;
use crate::backend::services::document_service::DocumentService;
use crate::backend::transactions::documents::{
    calculated, date_field, item_price, line_figures, options, Document, Kind,
};
use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::employee_card;
use crate::frontend::components::list_page;
use crate::frontend::components::record_drawer::{self, Action, Editor, FieldKind, Kind as ButtonKind, Tile};
use crate::frontend::components::record_preview::{self, InfoCard, TAccount, Tone};
use crate::frontend::components::{
    button as button_style, dialogs, dropdown, fonts, icons, inputs, labels, panels,
    spacing, tabs, typography,
};
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    List,
    Form,
    Preview,
}

/// The records a link field (customer, vendor, item, location, account)
/// can point at, as `"id · name"` strings -- the form the engine stores.
#[derive(Debug, Clone, Default)]
pub struct Links {
    pub customers: Vec<String>,
    pub vendors: Vec<String>,
    pub items: Vec<String>,
    pub locations: Vec<String>,
    pub accounts: Vec<String>,
    /// Active names from the Units of Measure and Item Categories lists.
    pub units: Vec<String>,
    pub categories: Vec<String>,
    /// Active shift names, for an employee's own shift.
    pub shifts: Vec<String>,
    /// Active names from the Departments list.
    pub departments: Vec<String>,
    /// Company and Branch choices for a document: the companies' names and the
    /// active Stores.
    pub companies: Vec<String>,
    pub branches: Vec<String>,
    /// Each item's cost, retail and wholesale price, by its `"id · name"`.
    pub item_prices: std::collections::BTreeMap<String, (Decimal, Decimal, Decimal)>,
}

#[derive(Debug, Clone)]
pub struct State {
    pub kind: Kind,
    pub docs: Vec<Document>,
    pub mode: Mode,
    pub draft: Option<Document>,
    /// The draft's Notes, edited in a multi-line box (kept equal to the field).
    pub notes: Editor,
    /// The open date box of the form and its month.
    pub date_picker: crate::frontend::components::datepicker::State,
    /// `0` is "All"; `n` is the n-th status of the kind.
    pub tab: usize,
    pub search: String,
    pub links: Links,
    pub templates: Vec<String>,
    pub template_name: String,
    /// The open tab of an employee profile (see [`PROFILE_TABS`]).
    pub profile_tab: usize,
    /// The open employee's payroll records and attendance days.
    pub profile_payrolls: Vec<Document>,
    pub profile_attendance: Vec<crate::backend::master_lists::MasterRecord>,
    /// The open employee's increment history (oldest first) and the Add Increment dialog.
    pub profile_increments: Vec<crate::backend::master_lists::MasterRecord>,
    pub increment_form: Option<IncrementForm>,
    pub message: Option<String>,
    pub error: Option<String>,
    /// The record (index into `docs`) whose drawer is open, and its tab.
    pub drawer: Option<usize>,
    pub drawer_tab: usize,
    /// The preview's tab, its "..." menu, and what its tabs show.
    pub preview_tab: usize,
    pub preview_menu: bool,
    pub preview_data: PreviewData,
    /// The Columns panel, which columns show (empty: the defaults), the page.
    pub columns_open: bool,
    pub column_visible: Vec<bool>,
    pub page: usize,
    /// `0` means "not chosen yet" -- see [`DEFAULT_PAGE_SIZE`].
    pub page_size: usize,
    pub selected: std::collections::HashSet<i64>,
    /// The party the list is narrowed to (empty: all).
    pub party_filter: String,
    /// The Employees page: its department filter and Add Employee dialog.
    pub emp_dept: String,
    pub emp_form: Option<EmpForm>,
    column_labels: Vec<&'static str>,
    /// The Load Template and Save as Template dialogs.
    pub templates_open: bool,
    pub save_template_open: bool,
    /// The Preview Entries dialog: what to say and the entries.
    pub entries: Option<EntriesPreview>,
    title: String,
    description: String,
    new_label: String,
    search_placeholder: String,
}

impl Default for State {
    fn default() -> Self {
        Self::empty(Kind::Quotation)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SearchChanged(String),
    TabSelected(usize),
    New,
    Edit(usize),
    Open(usize),
    Back,
    Field(String, String),
    /// The Number box of the form.
    Number(String),
    /// A date box's calendar icon: open or close its month grid.
    DatePicker(String),
    DatePickerShift(i32),
    /// A day (or Clear) chosen in a date box's grid.
    DatePick(String, Option<chrono::NaiveDate>),
    /// An edit in the Notes box.
    NotesEdit(iced::widget::text_editor::Action),
    Line(usize, String, String),
    AddLine,
    RemoveLine(usize),
    Status(String),
    Save,
    Post,
    Convert,
    Delete(usize),
    TemplateName(String),
    SaveTemplate,
    LoadTemplate(String),
    ProfileTab(usize),
    Unpost,
    /// Reset All: the search and the status tab.
    ResetAll,
    ExportCsv,
    PrintPdf,
    CloseDrawer,
    DrawerTab(usize),
    NextDrawerTab,
    /// The drawer's Preview button or arrow: the full-page preview.
    OpenPreview(usize),
    PreviewTab(usize),
    TogglePreviewMenu,
    /// Pick the account the preview's T-Account shows.
    PreviewAccount(String),
    RowSelected(i64, bool),
    SelectAllChanged(Vec<i64>, bool),
    /// Delete every selected record (asked first by the shell).
    DeleteSelected,
    PageSizeChanged(usize),
    PrevPage,
    GoToPage(usize),
    PartyFilter(String),
    ToggleColumns,
    ColumnToggled(usize),
    SelectAllColumns,
    DeselectAllColumns,
    ResetColumns,
    OpenTemplates,
    CloseTemplates,
    OpenSaveTemplate,
    CloseSaveTemplate,
    Copy(String),
    PreviewEntries,
    CloseEntries,
    EmpDept(String),
    OpenEmpForm,
    CloseEmpForm,
    EmpField(EmpField, String),
    SaveEmp,
    OpenIncrement,
    CloseIncrement,
    IncrementField(IncrementField, String),
    SaveIncrement,
    /// Archive (`false`) or restore (`true`) the selected employees.
    BulkActive(bool),
    /// Archive (`true`) or restore (`false`) the selected documents.
    BulkArchive(bool),
    /// Reverse the open journal voucher's ledger entry (asked first by the shell).
    Reverse,
    /// The Attachments field's Attach button, and the file it picked.
    Attach,
    AttachFile(String),
}

/// What the Preview Entries dialog says, and the entries: account, debit, credit.
pub type EntriesPreview = (String, Vec<(String, Decimal, Decimal)>);

/// The last tab of every document list: records set aside.
const ARCHIVED_TAB: &str = "Archived";
const MAX_ATTACHMENTS: usize = 4;
pub const DEFAULT_PAGE_SIZE: usize = 10;
const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];
const DRAWER_TABS: [&str; 3] = ["Totals", "Lines", "Notes"];
const PREVIEW_TABS: [&str; 7] = ["Lines", "Accounting", "Stock", "Related", "Trial Balance", "T-Account", "Notes"];

/// What the preview's tabs show beyond the document's own lines; loaded when
/// the preview opens.
#[derive(Debug, Clone, Default)]
pub struct PreviewData {
    pub phone: String,
    pub address: String,
    /// The ledger entry the document made: account, debit, credit.
    pub posting: Vec<(i64, String, Decimal, Decimal)>,
    /// `(item, warehouse, signed quantity)` of the stock the document moves.
    pub stock: Vec<(String, String, Decimal)>,
    /// `(number, relation, status and date)` of the documents it came from and led to.
    pub related: Vec<(String, String, String)>,
    pub trial_balance: Vec<crate::backend::accounting::trial_balance::TrialBalanceLine>,
    /// The T-Account's choices and the one shown: `(account id, name)`.
    pub accounts: Vec<(i64, String)>,
    pub account: usize,
    /// The shown account's entries: date, number or detail, debit, credit.
    pub entries: Vec<(String, String, Decimal, Decimal)>,
    /// The journal voucher's entry can be reversed now, or already was.
    pub reversible: bool,
    pub reversed: bool,
}

impl State {
    fn empty(kind: Kind) -> Self {
        Self {
            kind,
            docs: Vec::new(),
            mode: Mode::List,
            draft: None,
            notes: Editor::default(),
            date_picker: Default::default(),
            tab: 0,
            search: String::new(),
            links: Links::default(),
            templates: Vec::new(),
            template_name: String::new(),
            profile_tab: 0,
            profile_payrolls: Vec::new(),
            profile_attendance: Vec::new(),
            profile_increments: Vec::new(),
            increment_form: None,
            message: None,
            error: None,
            drawer: None,
            drawer_tab: 0,
            preview_tab: 0,
            preview_menu: false,
            preview_data: PreviewData::default(),
            columns_open: false,
            column_visible: Vec::new(),
            page: 0,
            page_size: 0,
            selected: Default::default(),
            party_filter: String::new(),
            emp_dept: String::new(),
            emp_form: None,
            column_labels: list_columns(kind).iter().map(|(_, label, _)| *label).collect(),
            templates_open: false,
            save_template_open: false,
            entries: None,
            title: plural(kind),
            description: format!("Create, convert and manage {}.", plural(kind).to_lowercase()),
            new_label: format!("New {}", kind.label()),
            search_placeholder: format!("Search {}...", plural(kind).to_lowercase()),
        }
    }

    fn tabs(&self) -> Vec<(String, Option<usize>)> {
        let live = |d: &&Document| !d.archived;
        let mut items = vec![("All".to_string(), Some(self.docs.iter().filter(live).count()))];
        for status in self.kind.statuses() {
            let count = self.docs.iter().filter(live).filter(|d| d.status == *status).count();
            items.push((status.to_string(), Some(count)));
        }
        items.push((ARCHIVED_TAB.to_string(), Some(self.docs.iter().filter(|d| d.archived).count())));
        items
    }
}

/// The seven tabs of an employee profile and the fields each one holds. The
/// Payroll and Attendance tabs show the employee's records instead of fields.
pub const PROFILE_TABS: [(&str, &[&str]); 7] = [
    ("Overview", &["First Name", "Last Name", "Department", "Designation", "Role", "Reports To", "Team Members", "Hire Date", "Mobile No", "Email Address"]),
    ("Personal", &["National ID", "Date of Birth", "Gender", "Marital Status", "Residential Address", "Emergency Contact Name", "Emergency Contact Phone"]),
    ("Job", &["Employee Type", "Leave Date", "Pay Schedule", "Work Location", "Shift", "Transport Mode", "Experience Type", "Previous Company", "Previous Designation", "Previous Salary", "Previous Leave Date", "Qualification Name", "Qualification Degree", "Qualification Status", "Qualification Complete"]),
    ("Salary", &["Pay Rate Type", "Basic Salary / Hourly Rate", "Overtime Eligibility", "KPI Allowance", "House Allowance", "Mobile Allowance", "Medical Allowance", "Transport Allowance", "Fuel Allowance", "Bonus Eligibility", "Commission / Incentive", "Employee PF", "Employer PF", "Increment Amount", "Gratuity", "Gratuity Amount"]),
    ("Payroll", &[]),
    ("Payment", &["Payment Method", "Bank Name", "Account IBAN"]),
    ("Attendance", &[]),
];

fn employee_name(d: &Document) -> String {
    format!("{} {}", d.get("First Name"), d.get("Last Name")).trim().to_string()
}

/// Loads what the Payroll and Attendance tabs of `draft` show.
/// The print options of the template chosen for `doc` (by customer, company
/// and branch, else the default of its type), or the defaults when none.
fn print_options_for(ctx: &Ctx, doc: &Document) -> crate::backend::reports::document_print::PrintOptions {
    crate::backend::reports::template_design::TemplateStore::new(ctx.db.clone()).options_for(ctx.company_id, doc)
}

fn load_profile_extras(state: &mut State, ctx: &Ctx) {
    state.profile_tab = 0;
    state.profile_payrolls.clear();
    state.profile_attendance.clear();
    state.profile_increments.clear();
    state.increment_form = None;
    let Some(draft) = state.draft.as_ref().filter(|d| d.kind == Kind::Employee && d.id.is_some()) else {
        return;
    };
    let name = employee_name(draft);
    state.profile_payrolls = DocumentService::new(ctx.db.clone())
        .list(ctx.company_id, Kind::Payroll)
        .unwrap_or_default()
        .into_iter()
        .filter(|p| p.get("Employee Name") == name)
        .collect();
    state.profile_attendance = crate::backend::services::hr_service::HrService::new(ctx.db.clone())
        .list(ctx.company_id, crate::backend::master_lists::ListKind::Attendance)
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.name == name)
        .collect();
    state.profile_increments = crate::backend::services::hr_service::HrService::new(ctx.db.clone())
        .list(ctx.company_id, crate::backend::master_lists::ListKind::EmployeeIncrements)
        .unwrap_or_default()
        .into_iter()
        .filter(|a| a.name == name)
        .collect();
}

/// The Add Increment dialog's fields (artifact `incrDlg`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct IncrementForm {
    pub date: String,
    /// "Amount" or "Percent".
    pub kind: String,
    pub value: String,
    pub reason: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IncrementField {
    Date,
    Kind,
    Value,
    Reason,
}

/// Validates the dialog, applies the increment to the open employee and
/// refreshes the profile; errors stay in the dialog.
fn save_increment(state: &mut State, ctx: &Ctx) {
    let (Some(form), Some(id)) = (state.increment_form.clone(), state.draft.as_ref().and_then(|d| d.id)) else {
        return;
    };
    let mut errors = Vec::new();
    let date = crate::backend::transactions::documents::parse_date(form.date.trim()).ok();
    if date.is_none() {
        errors.push("Choose the effective date (YYYY-MM-DD).".to_string());
    }
    let value = form.value.trim().parse::<Decimal>().ok().filter(|v| !v.is_zero());
    if value.is_none() {
        errors.push("Enter an amount or percent other than zero.".to_string());
    }
    if form.reason.trim().is_empty() {
        errors.push("A reason is required.".to_string());
    }
    let (Some(date), Some(value), true) = (date, value, errors.is_empty()) else {
        if let Some(f) = &mut state.increment_form {
            f.errors = errors;
        }
        return;
    };
    let hr = crate::backend::services::hr_service::HrService::new(ctx.db.clone());
    match hr.add_increment(ctx.company_id, id, date, form.kind == "Percent", value, &form.reason) {
        Ok(entry) => {
            let new_basic = entry.values.get(3).cloned().unwrap_or_default();
            if let Some(draft) = &mut state.draft {
                draft.set("Basic Salary / Hourly Rate", new_basic);
            }
            let draft = state.draft.clone();
            reload(state, ctx);
            state.draft = draft;
            state.profile_increments = hr
                .list(ctx.company_id, crate::backend::master_lists::ListKind::EmployeeIncrements)
                .unwrap_or_default()
                .into_iter()
                .filter(|a| a.name == entry.name)
                .collect();
            state.increment_form = None;
            state.message = Some("Increment added.".into());
            state.error = None;
        }
        Err(err) => {
            if let Some(f) = &mut state.increment_form {
                f.errors = vec![err.to_string()];
            }
        }
    }
}

/// "Quotations", "Sale Invoices", "Cash Receipts" -- the artifact's `pl`.
pub fn plural(kind: Kind) -> String {
    match kind {
        Kind::JournalVoucher => "Journal Vouchers".into(),
        other => format!("{}s", other.label()),
    }
}

/// The party a record belongs to, without its `"id · "` prefix.
pub fn party_of(d: &Document) -> String {
    let raw = ["Customer", "Vendor"]
        .iter()
        .map(|k| d.get(k))
        .find(|v| !v.is_empty())
        .or_else(|| {
            d.lines
                .iter()
                .flat_map(|l| ["Customer", "Vendor", "Account"].map(|k| l.get(k)))
                .flatten()
                .map(String::as_str)
                .find(|v| !v.is_empty())
        })
        .unwrap_or("");
    raw.split_once(" · ")
        .map_or(raw.to_string(), |(_, name)| name.to_string())
}

/// `Rs 1,234.50`, the artifact's `mny`.
pub fn money(amount: &str) -> String {
    let value: rust_decimal::Decimal = amount.parse().unwrap_or_default();
    let fixed = format!("{:.2}", value.round_dp(2));
    let (whole, cents) = fixed.split_once('.').unwrap_or((&fixed, "00"));
    let digits: Vec<char> = whole.chars().collect();
    let mut grouped = String::new();
    for (i, c) in digits.iter().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) && *c != '-' && digits[i - 1] != '-' {
            grouped.push(',');
        }
        grouped.push(*c);
    }
    format!("Rs {grouped}.{cents}")
}

pub fn status_tone(status: &str) -> BadgeTone {
    match status {
        "Posted" | "Paid" | "Accepted" | "Delivered" | "Approved" | "Received" | "Confirmed"
        | "Dispatched" => BadgeTone::Positive,
        "Rejected" | "Cancelled" => BadgeTone::Negative,
        "Sent" | "Pending Approval" => BadgeTone::Warning,
        _ => BadgeTone::Neutral,
    }
}

fn choice_list(items: Vec<(Option<i64>, String)>) -> Vec<String> {
    items
        .into_iter()
        .filter_map(|(id, name)| id.map(|id| format!("{id} · {name}")))
        .collect()
}

pub fn load_links(ctx: &Ctx) -> Links {
    let parties = PartyRepository::new(ctx.db.clone());
    let inventory = InventoryRepository::new(ctx.db.clone());
    let accounting = AccountingRepository::new(ctx.db.clone());
    let list_names = |list| {
        crate::backend::master_lists::MasterListRepository::new(ctx.db.clone())
            .list(ctx.company_id, list)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.is_active())
            .map(|r| r.name)
            .collect::<Vec<_>>()
    };
    let products = inventory.list_products_for_company(ctx.company_id).unwrap_or_default();
    let item_prices = products
        .iter()
        .filter_map(|p| Some((format!("{} · {}", p.id?, p.name), (p.cost_price, p.sale_price, p.wholesale_price))))
        .collect();
    Links {
        item_prices,
        units: list_names(crate::backend::master_lists::ListKind::Units),
        categories: list_names(crate::backend::master_lists::ListKind::Categories),
        shifts: list_names(crate::backend::master_lists::ListKind::Shifts),
        departments: list_names(crate::backend::master_lists::ListKind::Departments),
        branches: list_names(crate::backend::master_lists::ListKind::Stores),
        companies: crate::backend::repositories::organization_repository::OrganizationRepository::new(ctx.db.clone())
            .list_companies()
            .unwrap_or_default()
            .into_iter()
            .map(|c| c.name)
            .collect(),
        customers: choice_list(
            parties
                .list_customers_for_company(ctx.company_id)
                .unwrap_or_default()
                .into_iter()
                .map(|c| (c.id, c.name))
                .collect(),
        ),
        vendors: choice_list(
            parties
                .list_vendors_for_company(ctx.company_id)
                .unwrap_or_default()
                .into_iter()
                .map(|v| (v.id, v.name))
                .collect(),
        ),
        items: choice_list(
            inventory
                .list_products_for_company(ctx.company_id)
                .unwrap_or_default()
                .into_iter()
                .map(|p| (p.id, p.name))
                .collect(),
        ),
        locations: choice_list(
            inventory
                .list_warehouses_for_company(ctx.company_id)
                .unwrap_or_default()
                .into_iter()
                .map(|w| (w.id, w.name))
                .collect(),
        ),
        accounts: choice_list(
            accounting
                .list_accounts_for_company(ctx.company_id)
                .unwrap_or_default()
                .into_iter()
                .map(|a| (a.id, format!("{} {}", a.account_code, a.account_name)))
                .collect(),
        ),
    }
}

pub fn load(ctx: &Ctx, kind: Kind) -> State {
    let service = DocumentService::new(ctx.db.clone());
    let mut state = State::empty(kind);
    state.links = load_links(ctx);
    match service.list(ctx.company_id, kind) {
        Ok(docs) => state.docs = docs,
        Err(err) => state.error = Some(err.to_string()),
    }
    // Oldest first, as the artifact lists them (QT-1001, QT-1002 ...).
    state.docs.reverse();
    state.templates = service.templates(ctx.company_id, kind).unwrap_or_default();
    state
}

fn reload(state: &mut State, ctx: &Ctx) {
    let fresh = load(ctx, state.kind);
    state.docs = fresh.docs;
    state.templates = fresh.templates;
    state.links = fresh.links;
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    update_inner(state, message, ctx);
    // The Notes box follows whichever draft is open.
    let field = state.draft.as_ref().map(|d| d.get("Notes/Memo").to_string()).unwrap_or_default();
    if state.notes.text() != field {
        state.notes = Editor::new(&field);
    }
}

fn update_inner(state: &mut State, message: Message, ctx: &Ctx) {
    let service = DocumentService::new(ctx.db.clone());
    match message {
        Message::SearchChanged(value) => {
            state.search = value;
            state.page = 0;
        }
        Message::ResetAll => {
            state.search.clear();
            state.tab = 0;
            state.party_filter.clear();
            state.page = 0;
        }
        Message::ExportCsv => {
            let columns = list_columns(state.kind);
            let rows: Vec<Vec<String>> = state
                .filtered()
                .iter()
                .map(|&i| columns.iter().map(|(col, _, _)| cell_text(&state.docs[i], *col)).collect())
                .collect();
            let labels: Vec<&str> = columns.iter().map(|(_, label, _)| *label).collect();
            let path = ctx.export_path(&format!("{}.csv", state.title.to_lowercase().replace(' ', "_")));
            match std::fs::write(&path, crate::database::exports::csv::export_csv(&labels, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} record(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::TabSelected(tab) => {
            state.tab = tab;
            state.page = 0;
            state.selected.clear();
        }
        Message::New => {
            state.drawer = None;
            state.message = None;
            state.error = None;
            let mut draft = Document::new(ctx.company_id, state.kind);
            if let Some(location) = state.links.locations.first() {
                if state.kind.headers().contains(&"Location") {
                    draft.set("Location", location.clone());
                }
            }
            if state.kind == Kind::Item {
                if let Some(unit) = state.links.units.first() {
                    draft.set("Unit of Measure", unit.clone());
                }
                if let Some(category) = state.links.categories.first() {
                    draft.set("Category", category.clone());
                }
            }
            if let Some(first) = draft.lines.first_mut() {
                *first = blank_line(state.kind);
            }
            if state.kind == Kind::JournalVoucher {
                draft.lines.push(blank_line(state.kind));
            }
            if draft.kind.is_document() {
                draft.number = service.next_number(ctx.company_id, draft.kind);
            }
            state.draft = Some(draft);
            state.mode = Mode::Form;
            state.date_picker.close();
            load_profile_extras(state, ctx);
        }
        Message::Edit(index) => {
            if let Some(doc) = state.docs.get(index) {
                state.drawer = None;
                state.draft = Some(doc.clone());
                state.mode = Mode::Form;
                state.message = None;
                state.error = None;
                load_profile_extras(state, ctx);
            }
        }
        Message::Open(index) => {
            if let Some(doc) = state.docs.get(index) {
                state.draft = Some(doc.clone());
                state.message = None;
                state.error = None;
                if doc.kind == Kind::Employee {
                    state.mode = Mode::Form;
                    load_profile_extras(state, ctx);
                } else {
                    // A row opens the record drawer (the artifact's `drw`).
                    state.drawer = Some(index);
                    state.drawer_tab = 0;
                }
            }
        }
        Message::OpenPreview(index) => {
            if let Some(doc) = state.docs.get(index) {
                state.draft = Some(doc.clone());
                state.drawer = None;
                state.mode = Mode::Preview;
                state.preview_tab = 0;
                state.preview_menu = false;
                state.message = None;
                state.error = None;
                state.preview_data = load_preview(doc, state.kind, ctx);
            }
        }
        Message::CloseDrawer => state.drawer = None,
        Message::DrawerTab(i) => state.drawer_tab = i.min(DRAWER_TABS.len() - 1),
        Message::NextDrawerTab => state.drawer_tab = (state.drawer_tab + 1) % DRAWER_TABS.len(),
        Message::PreviewTab(i) => {
            state.preview_tab = i.min(PREVIEW_TABS.len() - 1);
            state.preview_menu = false;
        }
        Message::TogglePreviewMenu => state.preview_menu = !state.preview_menu,
        Message::PreviewAccount(name) => {
            if let Some(i) = state.preview_data.accounts.iter().position(|(_, n)| *n == name) {
                state.preview_data.account = i;
                state.preview_data.entries = account_entries(state.preview_data.accounts[i].0, ctx);
            }
        }
        Message::Copy(_) => {}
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
        Message::DeleteSelected => {
            let ids: Vec<i64> = state.selected.iter().copied().collect();
            state.drawer = None;
            match service.delete(ctx.company_id, &ids) {
                Ok(count) => {
                    state.message = Some(format!("Deleted {count} {}.", plural(state.kind).to_lowercase()));
                    state.error = None;
                    state.selected.clear();
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::PageSizeChanged(size) => {
            state.page_size = size;
            state.page = 0;
        }
        Message::PrevPage => state.page = state.page.saturating_sub(1),
        Message::GoToPage(i) => state.page = i,
        Message::PartyFilter(party) => {
            state.party_filter = if party.starts_with("All ") { String::new() } else { party };
            state.page = 0;
        }
        Message::ToggleColumns => state.columns_open = !state.columns_open,
        Message::ColumnToggled(i) => {
            let mut visible = state.visible_columns();
            if let Some(v) = visible.get_mut(i) {
                *v = !*v;
            }
            state.column_visible = visible;
        }
        Message::SelectAllColumns => state.column_visible = vec![true; list_columns(state.kind).len()],
        Message::DeselectAllColumns => state.column_visible = vec![false; list_columns(state.kind).len()],
        Message::ResetColumns => state.column_visible = default_visible(state.kind),
        Message::OpenTemplates => state.templates_open = true,
        Message::CloseTemplates => state.templates_open = false,
        Message::OpenSaveTemplate => {
            state.templates_open = false;
            state.save_template_open = true;
        }
        Message::CloseSaveTemplate => state.save_template_open = false,
        Message::CloseEntries => state.entries = None,
        Message::EmpDept(d) => state.emp_dept = if d.starts_with("All ") { String::new() } else { d },
        Message::OpenEmpForm => {
            state.emp_form = Some(EmpForm {
                department: state.links.departments.first().cloned().unwrap_or_default(),
                joined: chrono::Utc::now().date_naive().to_string(),
                salary: "0".into(),
                ..EmpForm::default()
            });
        }
        Message::CloseEmpForm => state.emp_form = None,
        Message::EmpField(field, value) => {
            if let Some(form) = &mut state.emp_form {
                match field {
                    EmpField::Name => form.name = value,
                    EmpField::Designation => form.designation = value,
                    EmpField::Department => form.department = value,
                    EmpField::Phone => form.phone = value,
                    EmpField::Email => form.email = value,
                    EmpField::Joined => form.joined = value,
                    EmpField::Salary => form.salary = value,
                }
            }
        }
        Message::SaveEmp => {
            let Some(form) = state.emp_form.clone() else { return };
            match emp_form_check(&form, &state.docs, ctx.company_id) {
                Err(errors) => {
                    if let Some(f) = &mut state.emp_form {
                        f.errors = errors;
                    }
                }
                Ok(doc) => match service.save(&doc) {
                    Ok(saved) => {
                        state.message = Some(format!("Employee {} added.", employee_name(&saved)));
                        state.emp_form = None;
                        reload(state, ctx);
                    }
                    Err(err) => {
                        if let Some(f) = &mut state.emp_form {
                            f.errors = vec![err.to_string()];
                        }
                    }
                },
            }
        }
        Message::OpenIncrement => {
            state.increment_form = Some(IncrementForm {
                date: chrono::Local::now().date_naive().to_string(),
                kind: "Amount".into(),
                ..IncrementForm::default()
            });
        }
        Message::CloseIncrement => state.increment_form = None,
        Message::IncrementField(field, value) => {
            if let Some(form) = &mut state.increment_form {
                match field {
                    IncrementField::Date => form.date = value,
                    IncrementField::Kind => form.kind = value,
                    IncrementField::Value => form.value = value,
                    IncrementField::Reason => form.reason = value,
                }
            }
        }
        Message::SaveIncrement => save_increment(state, ctx),
        Message::BulkActive(active) => {
            let mut changed = 0;
            for id in state.selected.clone() {
                let Some(mut doc) = state.docs.iter().find(|d| d.id == Some(id)).cloned() else { continue };
                doc.status = if active { "Active" } else { "Inactive" }.into();
                match service.save(&doc) {
                    Ok(_) => changed += 1,
                    Err(err) => state.error = Some(err.to_string()),
                }
            }
            state.message = Some(format!("{} {changed} employee(s).", if active { "Restored" } else { "Archived" }));
            state.selected.clear();
            reload(state, ctx);
        }
        Message::BulkArchive(archive) => {
            let ids: Vec<i64> = state.selected.iter().copied().collect();
            match service.set_archived(ctx.company_id, &ids, archive) {
                Ok(count) => {
                    state.message = Some(format!("{count} {}.", if archive { "archived" } else { "restored" }));
                    state.error = None;
                    state.selected.clear();
                    state.drawer = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Reverse => {
            let Some(doc) = state.draft.clone() else { return };
            let Some(id) = doc.id else { return };
            match service.reverse(ctx.company_id, id, chrono::Utc::now().date_naive()) {
                Ok(reversal) => {
                    state.message = Some(format!("Reversed {} {} (entry {}).", doc.kind.label(), doc.number, reversal.id.unwrap_or_default()));
                    state.error = None;
                    reload(state, ctx);
                    if let Some(fresh) = state.docs.iter().find(|d| d.id == Some(id)).cloned() {
                        state.preview_data = load_preview(&fresh, state.kind, ctx);
                        state.draft = Some(fresh);
                    }
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Attach => {
            if let Some(file) = rfd::FileDialog::new().set_title("Attach a file").pick_file() {
                update(state, Message::AttachFile(file.to_string_lossy().into_owned()), ctx);
            }
        }
        Message::AttachFile(path) => {
            let Some(draft) = &mut state.draft else { return };
            if draft.attachments.len() >= MAX_ATTACHMENTS {
                state.error = Some("Maximum four attachments".into());
                return;
            }
            state.error = None;
            let source = std::path::PathBuf::from(&path);
            let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.clone());
            // Keep a copy in the uploads folder (never overwriting another file);
            // if that fails the record keeps the picked path.
            let mut target = ctx.upload_path(&name);
            let mut n = 1;
            while target.exists() {
                target = ctx.upload_path(&format!("{n}-{name}"));
                n += 1;
            }
            let stored = match std::fs::copy(&source, &target) {
                Ok(_) => target.to_string_lossy().into_owned(),
                Err(_) => path,
            };
            draft.attachments.push(stored);
        }
        Message::PreviewEntries => {
            let Some(draft) = state.draft.clone() else { return };
            match service.preview_entries(&draft) {
                Ok(Some(rows)) => {
                    let said = if draft.status == "Posted" || draft.status == "Paid" {
                        "These entries will be posted when you save."
                    } else {
                        "This is a preview. Entries post only when the status is Posted."
                    };
                    state.entries = Some((said.to_string(), rows));
                    state.error = None;
                }
                Ok(None) => state.entries = Some((format!("{} does not create accounting entries.", draft.kind.label()), Vec::new())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Unpost => {
            let Some(id) = state.draft.as_ref().and_then(|d| d.id) else {
                return;
            };
            let today = chrono::Utc::now().date_naive();
            match service.unpost(ctx.company_id, id, today) {
                Ok(doc) => {
                    state.message = Some(format!("{} {} is a draft again; its ledger entry was reversed.", doc.kind.label(), doc.number));
                    state.error = None;
                    state.mode = Mode::List;
                    state.draft = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::PrintPdf => {
            let Some(doc) = state.draft.clone() else {
                return;
            };
            let options = print_options_for(ctx, &doc);
            let bytes = crate::backend::reports::document_print::render(&doc, &options, chrono::Utc::now().date_naive());
            let path = ctx.export_path(&format!("{}.pdf", doc.number.replace(['/', ' '], "_")));
            match std::fs::write(&path, bytes) {
                Ok(()) => {
                    state.message = Some(format!("Saved {}", path.display()));
                    state.error = None;
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::ProfileTab(tab) => state.profile_tab = tab.min(PROFILE_TABS.len() - 1),
        Message::Back => {
            state.mode = Mode::List;
            state.draft = None;
            state.drawer = None;
            state.date_picker.close();
            state.preview_menu = false;
            state.templates_open = false;
            state.save_template_open = false;
        }
        Message::Field(name, value) => {
            if let Some(draft) = &mut state.draft {
                draft.set(&name, value);
                let _ = draft.recalculate();
            }
        }
        Message::Number(value) => {
            if let Some(draft) = &mut state.draft {
                draft.number = value;
            }
        }
        Message::DatePicker(name) => {
            if let Some(draft) = &state.draft {
                let slot = date_slot(draft.kind, &name);
                let current = draft.get(&name).to_string();
                state.date_picker.toggle(slot, &current);
            }
        }
        Message::DatePickerShift(delta) => state.date_picker.shift(delta),
        Message::DatePick(name, date) => {
            state.date_picker.close();
            if let Some(draft) = &mut state.draft {
                draft.set(&name, crate::frontend::components::datepicker::text_of(date));
                let _ = draft.recalculate();
            }
        }
        Message::NotesEdit(action) => {
            state.notes.perform(action);
            if let Some(draft) = &mut state.draft {
                if !draft.locked() {
                    draft.set("Notes/Memo", state.notes.text());
                }
            }
        }
        Message::Line(row, name, value) => {
            if let Some(draft) = &mut state.draft {
                let refill = matches!(name.as_str(), "Item" | "Price Type");
                if let Some(line) = draft.lines.get_mut(row) {
                    line.insert(name, value);
                }
                if refill {
                    fill_price(draft, row, &state.links);
                }
                let _ = draft.recalculate();
            }
        }
        Message::AddLine => {
            if let Some(draft) = &mut state.draft {
                draft.lines.push(blank_line(draft.kind));
            }
        }
        Message::RemoveLine(row) => {
            if let Some(draft) = &mut state.draft {
                let least = if draft.kind == Kind::JournalVoucher { 2 } else { 1 };
                if draft.lines.len() > least && row < draft.lines.len() {
                    draft.lines.remove(row);
                    let _ = draft.recalculate();
                }
            }
        }
        Message::Status(status) => {
            if let Some(draft) = &mut state.draft {
                draft.status = status;
            }
        }
        Message::Post => {
            if let Some(draft) = &mut state.draft {
                if let Some(posted) = draft
                    .kind
                    .statuses()
                    .iter()
                    .find(|s| **s == "Posted")
                {
                    draft.status = posted.to_string();
                }
            }
            save(state, &service, ctx);
        }
        Message::Save => save(state, &service, ctx),
        Message::Convert => {
            let Some(draft) = state.draft.clone() else {
                return;
            };
            match draft.convert().and_then(|next| service.save(&next)) {
                Ok(created) => {
                    state.message = Some(format!(
                        "Created {} {} from {}.",
                        created.kind.label(),
                        created.number,
                        draft.number
                    ));
                    state.error = None;
                    state.mode = Mode::List;
                    state.draft = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Delete(index) => {
            let Some(id) = state.docs.get(index).and_then(|d| d.id) else {
                return;
            };
            match service.delete(ctx.company_id, &[id]) {
                Ok(_) => {
                    state.message = Some("Deleted.".into());
                    state.error = None;
                    state.mode = Mode::List;
                    state.draft = None;
                    state.drawer = None;
                    state.selected.remove(&id);
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::TemplateName(name) => state.template_name = name,
        Message::SaveTemplate => {
            if let Some(draft) = &state.draft {
                match service.save_template(draft, &state.template_name) {
                    Ok(()) => {
                        state.message = Some("Template saved.".into());
                        state.error = None;
                        state.save_template_open = false;
                        state.template_name.clear();
                        reload(state, ctx);
                    }
                    Err(err) => state.error = Some(err.to_string()),
                }
            }
        }
        Message::LoadTemplate(name) => match service.template(ctx.company_id, state.kind, &name) {
            Ok(template) => {
                let mut draft = Document::new(ctx.company_id, state.kind);
                draft.fields = template.fields;
                draft.lines = template.lines;
                let _ = draft.recalculate();
                if draft.kind.is_document() {
                    draft.number = service.next_number(ctx.company_id, draft.kind);
                }
                state.draft = Some(draft);
                state.mode = Mode::Form;
                state.templates_open = false;
                state.error = None;
            }
            Err(err) => state.error = Some(err.to_string()),
        },
    }
}

/// An empty line: the first choice of every dropdown column (Price Type),
/// quantity 1, and no discount or tax (the artifact's `blankLine`).
fn blank_line(kind: Kind) -> crate::backend::transactions::documents::Fields {
    let mut line = crate::backend::transactions::documents::Fields::new();
    for column in kind.lines() {
        if let Some(first) = options(column).first() {
            line.insert(column.to_string(), first.to_string());
        }
        if is_trade(kind) {
            match *column {
                "Qty" | "Ordered" => {
                    line.insert(column.to_string(), "1".into());
                }
                "Discount" | "Tax %" => {
                    line.insert(column.to_string(), "0".into());
                }
                _ => {}
            }
        }
    }
    line
}

/// The price column of a trade line.
fn price_column(kind: Kind) -> &'static str {
    match kind {
        Kind::PurchaseOrder => "Rate",
        Kind::GoodsReceipt => "Unit Cost",
        _ => "Unit Price",
    }
}

/// Picking an item or a Price Type fills the line's price from the item:
/// its cost on purchases, its retail or wholesale price on sales.
fn fill_price(draft: &mut Document, row: usize, links: &Links) {
    let kind = draft.kind;
    let Some(line) = draft.lines.get_mut(row) else { return };
    let Some((cost, retail, wholesale)) = line.get("Item").and_then(|i| links.item_prices.get(i)).copied() else { return };
    let price_type = line.get("Price Type").cloned().unwrap_or_default();
    let price = item_price(kind, &price_type, cost, retail, wholesale);
    line.insert(price_column(kind).to_string(), price.normalize().to_string());
}

fn save(state: &mut State, service: &DocumentService, ctx: &Ctx) {
    let Some(draft) = state.draft.clone() else {
        return;
    };
    if draft.kind.is_document() && draft.number.trim().is_empty() {
        state.error = Some("Enter a document number.".to_string());
        return;
    }
    state.date_picker.close();
    match service.save(&draft) {
        Ok(saved) => {
            state.message = Some(format!("{} {} saved as {}.", saved.kind.label(), saved.number, saved.status));
            state.error = None;
            state.mode = Mode::List;
            state.draft = None;
            reload(state, ctx);
        }
        Err(err) => state.error = Some(err.to_string()),
    }
}

// ------------------------------------------------------- list columns --

/// What a column of the document list shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Col {
    Number,
    Date,
    Party,
    Narration,
    Account,
    VoucherType,
    Status,
    Total,
    Due,
    Paid,
}

fn is_trade(kind: Kind) -> bool {
    crate::backend::transactions::documents::SALE.contains(&kind) || crate::backend::transactions::documents::PURCHASE.contains(&kind)
}

fn is_money(kind: Kind) -> bool {
    matches!(kind, Kind::CashReceipt | Kind::BankReceipt | Kind::CashPayment | Kind::BankPayment)
}

fn is_sale(kind: Kind) -> bool {
    crate::backend::transactions::documents::SALE.contains(&kind)
}

/// The invoice's "paid" column and total, `T.pays` of the artifact.
fn pays_label(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::SaleInvoice => Some("Amount Received"),
        Kind::PurchaseInvoice => Some("Amount Paid"),
        _ => None,
    }
}

/// The artifact's `docListPage` columns: `(column, label, hidden at first)`.
pub fn list_columns(kind: Kind) -> Vec<(Col, &'static str, bool)> {
    let mut cols = vec![(Col::Number, "Number", false), (Col::Date, "Date", false)];
    if is_trade(kind) {
        cols.push((Col::Party, if is_sale(kind) { "Customer" } else { "Vendor" }, false));
    } else if is_money(kind) {
        cols.push((Col::Narration, "Reference / Narration", false));
        cols.push((Col::Account, "Account", false));
    } else {
        cols.push((Col::Narration, "Narration", false));
        cols.push((Col::VoucherType, "Voucher Type", false));
    }
    cols.push((Col::Status, "Status", false));
    cols.push((Col::Total, "Total", false));
    if let Some(paid) = pays_label(kind) {
        cols.push((Col::Due, "Due Date", true));
        cols.push((Col::Paid, paid, true));
    }
    cols
}

fn default_visible(kind: Kind) -> Vec<bool> {
    list_columns(kind).iter().map(|(_, _, hidden)| !hidden).collect()
}

/// A link value (`"12 · Name"`) without its id.
fn name_of(link: &str) -> String {
    link.split_once(" · ").map_or(link.to_string(), |(_, name)| name.to_string())
}

fn total_of(d: &Document) -> &str {
    if d.kind == Kind::JournalVoucher || d.get("Total Amount").is_empty() {
        d.get("Total Debit")
    } else {
        d.get("Total Amount")
    }
}

fn paid_of(d: &Document) -> &str {
    for key in ["Amount Received", "Amount Paid"] {
        if !d.get(key).is_empty() {
            return d.get(key);
        }
    }
    "0"
}

/// What `col` shows for `d`.
pub fn cell_text(d: &Document, col: Col) -> String {
    let dash = |s: String| if s.trim().is_empty() { "—".to_string() } else { s };
    match col {
        Col::Number => d.number.clone(),
        Col::Date => d.get("Date").to_string(),
        Col::Party => dash(party_of(d)),
        Col::Narration => {
            let (reference, narration) = (d.get("Reference"), d.get("Narration"));
            dash(match (reference.is_empty(), narration.is_empty()) {
                (false, false) => format!("{reference} · {narration}"),
                (false, true) => reference.to_string(),
                _ => narration.to_string(),
            })
        }
        Col::Account => {
            let key = if d.kind.headers().contains(&"Bank Account") { "Bank Account" } else { "Cash Account" };
            dash(name_of(d.get(key)))
        }
        Col::VoucherType => dash(d.get("Voucher Type").to_string()),
        Col::Status if d.archived => ARCHIVED_TAB.to_string(),
        Col::Status => d.status.clone(),
        Col::Total => money(total_of(d)),
        Col::Due => dash(d.get("Due Date").to_string()),
        Col::Paid => money(paid_of(d)),
    }
}

impl State {
    fn visible_columns(&self) -> Vec<bool> {
        if self.column_visible.len() == list_columns(self.kind).len() {
            self.column_visible.clone()
        } else {
            default_visible(self.kind)
        }
    }

    fn rows_per_page(&self) -> usize {
        if self.page_size == 0 {
            DEFAULT_PAGE_SIZE
        } else {
            self.page_size
        }
    }

    /// The names the party filter offers, each once.
    fn parties(&self) -> Vec<String> {
        let mut names: Vec<String> = self.docs.iter().map(party_of).filter(|n| !n.is_empty()).collect();
        names.sort();
        names.dedup();
        names
    }

    /// The records passing the tab, the party filter and the search (the
    /// artifact's `hay`: number, date, party, status, narration, reference).
    pub fn filtered(&self) -> Vec<usize> {
        let query = self.search.trim().to_lowercase();
        let archived_tab = self.tab == self.kind.statuses().len() + 1;
        let status = if self.tab == 0 || archived_tab { None } else { self.kind.statuses().get(self.tab - 1).copied() };
        self.docs
            .iter()
            .enumerate()
            .filter(|(_, d)| d.archived == archived_tab)
            .filter(|(_, d)| status.is_none_or(|s| d.status == s))
            .filter(|(_, d)| self.party_filter.is_empty() || party_of(d) == self.party_filter)
            .filter(|(_, d)| {
                query.is_empty()
                    || [d.number.as_str(), d.get("Date"), &party_of(d), &d.status, d.get("Narration"), d.get("Reference"), d.get("Reason for Return")]
                        .iter()
                        .any(|text| text.to_lowercase().contains(&query))
            })
            .map(|(index, _)| index)
            .collect()
    }
}

// ----------------------------------------------------- preview data --

fn linked(value: &str) -> Option<i64> {
    value.split_once(" · ").and_then(|(id, _)| id.trim().parse().ok())
}

/// The ledger entries of one account, for the T-Account tab.
fn account_entries(account_id: i64, ctx: &Ctx) -> Vec<(String, String, Decimal, Decimal)> {
    AccountingRepository::new(ctx.db.clone())
        .general_ledger_for_account(account_id, Decimal::ZERO, chrono::Utc::now().date_naive())
        .unwrap_or_default()
        .into_iter()
        .map(|e| (e.transaction_date.to_string(), e.description.filter(|s| !s.is_empty()).unwrap_or_else(|| format!("Entry {}", e.transaction_id)), e.debit, e.credit))
        .collect()
}

/// What the preview's tabs show for `doc`.
fn load_preview(doc: &Document, kind: Kind, ctx: &Ctx) -> PreviewData {
    let accounting = AccountingRepository::new(ctx.db.clone());
    let parties = PartyRepository::new(ctx.db.clone());
    let mut data = PreviewData::default();

    // The party's phone and address.
    let party = doc.get("Customer");
    let (party, customer) = if party.is_empty() { (doc.get("Vendor"), false) } else { (party, true) };
    let party = if party.is_empty() {
        doc.lines.iter().find_map(|l| ["Customer", "Vendor"].iter().find_map(|k| l.get(*k).filter(|v| !v.is_empty()).cloned())).unwrap_or_default()
    } else {
        party.to_string()
    };
    if let Some(id) = linked(&party) {
        let customer = customer || doc.lines.iter().any(|l| l.contains_key("Customer"));
        if customer {
            if let Ok(c) = parties.get_customer(id) {
                data.phone = c.phone.unwrap_or_default();
                data.address = c.mailing_address.unwrap_or_default();
            }
        } else if let Ok(v) = parties.get_vendor(id) {
            data.phone = v.phone.unwrap_or_default();
            data.address = v.mailing_address.unwrap_or_default();
        }
    }

    // The accounting tab: the ledger entry the document made.
    let accounts = accounting.list_accounts_for_company(ctx.company_id).unwrap_or_default();
    let account_name = |id: i64| accounts.iter().find(|a| a.id == Some(id)).map(|a| format!("{} {}", a.account_code, a.account_name)).unwrap_or_else(|| format!("Account {id}"));
    if let Some(entry) = doc.transaction_id.and_then(|id| accounting.get_transaction(id).ok()) {
        data.reversed = entry.status == crate::backend::transactions::transaction_status::TransactionStatus::Reversed;
        data.posting = entry.lines.iter().map(|l| (l.account_id, account_name(l.account_id), l.debit, l.credit)).collect();
    }

    data.reversible = DocumentService::new(ctx.db.clone()).can_reverse(doc);

    // The stock tab: what the document moves in or out.
    let direction = kind.stock_direction(&doc.status, !doc.get("Link to Delivery Challan").is_empty());
    if direction != 0 {
        let warehouse = name_of(doc.get("Location"));
        for line in &doc.lines {
            let qty = ["Accepted", "Delivered", "Qty", "Ordered"]
                .iter()
                .find_map(|k| line.get(*k).and_then(|v| v.parse::<Decimal>().ok()).filter(|q| !q.is_zero()))
                .unwrap_or_default();
            if !qty.is_zero() {
                data.stock.push((name_of(line.get("Item").map(String::as_str).unwrap_or("")), warehouse.clone(), qty * Decimal::from(direction)));
            }
        }
    }

    // The related tab: where it came from and what came of it.
    let service = DocumentService::new(ctx.db.clone());
    for field in kind.headers() {
        let Some(from) = field.strip_prefix("Link to ") else { continue };
        let number = doc.get(field);
        if number.is_empty() {
            continue;
        }
        let detail = Kind::parse(from)
            .and_then(|k| service.list(ctx.company_id, k).ok())
            .and_then(|list| list.into_iter().find(|d| d.number == number))
            .map(|d| format!("{} · {}", d.status, d.get("Date")))
            .unwrap_or_default();
        data.related.push((number.to_string(), format!("Created from · {from}"), detail));
    }
    if let Some(next) = kind.next() {
        let key = format!("Link to {}", kind.label());
        for d in service.list(ctx.company_id, next).unwrap_or_default() {
            if d.get(&key) == doc.number {
                data.related.push((d.number.clone(), format!("Converted to · {}", next.label()), format!("{} · {}", d.status, d.get("Date"))));
            }
        }
    }

    // Trial balance and T-Account: the accounts the entry touched.
    data.trial_balance = accounting.trial_balance_as_of(ctx.company_id, chrono::Utc::now().date_naive()).map(|tb| tb.lines).unwrap_or_default();
    let mut touched: Vec<(i64, String)> = Vec::new();
    for (id, name, _, _) in &data.posting {
        if !touched.iter().any(|(i, _)| i == id) {
            touched.push((*id, name.clone()));
        }
    }
    if let Some((id, _)) = touched.first() {
        data.entries = account_entries(*id, ctx);
    }
    data.accounts = touched;
    data
}

// ---------------------------------------------------------------- view --

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    match state.mode {
        Mode::List => list_view(state, theme, false),
        Mode::Form => form_view(state, theme),
        Mode::Preview => preview_view(state, theme),
    }
}

/// The list without its own scroll area, for a page that stacks it under
/// other cards inside one scrolling page (HR Admin, Payroll). Other modes
/// are the normal full-page views.
pub fn view_inline(state: &State, theme: Theme) -> Element<'_, Message> {
    match state.mode {
        Mode::List => list_view(state, theme, true),
        _ => view(state, theme),
    }
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

fn banner<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let mut notes = column![].spacing(spacing::SPACE_8);
    if let Some(error) = &state.error {
        notes = notes.push(text(error.clone()).size(typography::label()).color(theme.negative_front()));
    }
    notes.into()
}

fn list_view(state: &State, theme: Theme, inline: bool) -> Element<'_, Message> {
    if state.kind == Kind::Employee {
        return employees_list(state, theme);
    }
    let found = state.filtered();
    let total = found.len();
    let size = state.rows_per_page();
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let shown: Vec<usize> = found.iter().skip(page * size).take(size).copied().collect();
    let columns_def = list_columns(state.kind);
    let visible = state.visible_columns();

    let columns: Vec<ColumnDef> = columns_def
        .iter()
        .map(|(col, label, _)| {
            let c = ColumnDef::new(label, Length::FillPortion(match col { Col::Number | Col::Date => 2, Col::Status => 3, Col::Party | Col::Narration => 4, _ => 3 }));
            if matches!(col, Col::Total | Col::Paid) { c.right() } else { c }
        })
        .collect();
    let rows: Vec<Row> = shown
        .iter()
        .map(|&i| {
            let d = &state.docs[i];
            let cells = columns_def
                .iter()
                .map(|(col, _, _)| match col {
                    Col::Number => Cell::strong(cell_text(d, *col)),
                    Col::Status if d.archived => Cell::status(ARCHIVED_TAB, BadgeTone::Neutral),
                    Col::Status => Cell::status(d.status.clone(), status_tone(&d.status)),
                    Col::Total | Col::Paid => Cell::money(cell_text(d, *col), false),
                    _ => Cell::text(cell_text(d, *col)),
                })
                .collect();
            Row::new(cells).highlighted(state.drawer == Some(i)).with_primary_action("Edit")
        })
        .collect();
    let ids: Vec<i64> = shown.iter().map(|&i| state.docs[i].id.unwrap_or_default()).collect();
    let flags: Vec<bool> = ids.iter().map(|id| state.selected.contains(id)).collect();
    let (select_ids, row_ids) = (ids.clone(), ids.clone());
    let (open_ids, edit_ids) = (shown.clone(), shown.clone());
    let table = data_table::view_flat(
        theme,
        columns,
        &visible,
        rows,
        Some(flags),
        move |i, on| Message::RowSelected(row_ids[i], on),
        move |on| Message::SelectAllChanged(select_ids.clone(), on),
        move |i| Message::Open(open_ids[i]),
        move |i| Message::Edit(edit_ids[i]),
    );
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * size + 1 },
        to: page * size + shown.len(),
        total,
        page,
        pages,
        page_size: size,
        page_sizes: &PAGE_SIZES,
        on_previous: Message::PrevPage,
        on_next: Message::GoToPage(page + 1),
        on_page_size: Box::new(Message::PageSizeChanged),
    });

    let all_label = if is_sale(state.kind) { "All customers" } else { "All vendors" };
    let after_search: Option<Element<'_, Message>> = is_trade(state.kind).then(|| {
        let options: Vec<String> = std::iter::once(all_label.to_string()).chain(state.parties()).collect();
        let current = if state.party_filter.is_empty() { all_label.to_string() } else { state.party_filter.clone() };
        container(dropdown::form_select(theme, options, Some(current), Message::PartyFilter))
            .width(Length::Fixed(spacing::SEARCH_WIDTH * 0.65))
            .into()
    });
    let after_party = after_search.is_some();
    let bar = list_page::bar_ext(
        list_page::Bar {
            theme,
            tabs: state.tabs(),
            active_tab: state.tab,
            on_tab: Box::new(Message::TabSelected),
            search: &state.search,
            search_placeholder: &state.search_placeholder,
            on_search: Box::new(Message::SearchChanged),
            on_reset: Message::ResetAll,
            on_columns: Message::ToggleColumns,
            on_export: Message::ExportCsv,
            add_label: &state.new_label,
            on_add: Message::New,
            columns_button: true,
            after_search,
            leading_tools: Vec::new(),
        },
        list_page::Extras {
            export_label: "Export",
            second_row: vec![list_page::tool_button(theme, "Load Template", Message::OpenTemplates)],
            add_in_second_row: after_party,
        },
    );

    let mut content = column![bar].spacing(spacing::SPACE_16);
    if !state.selected.is_empty() {
        let bulk = |label: &'static str| iced::widget::button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]);
        content = content.push(
            row![
                text(format!("{} selected", state.selected.len())).size(typography::label()).color(theme.neutral_front()),
                bulk("Archive Selected").style(button_style::outlined(theme, false)).on_press(Message::BulkArchive(true)),
                bulk("Restore Selected").style(button_style::outlined(theme, false)).on_press(Message::BulkArchive(false)),
                bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::DeleteSelected),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center),
        );
    }
    if state.columns_open {
        content = content.push(data_table::columns_panel(
            theme,
            &state.column_labels,
            &visible,
            Message::ColumnToggled,
            Message::SelectAllColumns,
            Message::DeselectAllColumns,
            Message::ResetColumns,
        ));
    }
    let body: Element<'_, Message> = if state.docs.is_empty() {
        panels::empty_state(
            theme,
            icons::NAV_LEDGER_DOCUMENTS,
            format!("No {} yet", state.title.to_lowercase()),
            Some("Use the button above to create one."),
            None,
        )
    } else {
        list_page::card(theme, table, footer)
    };
    if state.error.is_some() {
        content = content.push(banner(state, theme));
    }
    content = content.push(body);
    let page = container(column![list_page::title_block(theme, &state.title, &state.description), content].width(Length::Fill))
        .padding(page_padding())
        .width(Length::Fill);
    if inline {
        page.into()
    } else {
        scrollable(page).height(Length::Fill).into()
    }
}

// -------------------------------------------------- drawer and dialogs --

/// The layer over the page: the Load Template and Save as Template
/// dialogs, or the record drawer, whichever is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if let Some(dialog) = emp_form_dialog(state, theme) {
        return Some(dialog);
    }
    if let Some(dialog) = increment_dialog(state, theme) {
        return Some(dialog);
    }
    if let Some((said, rows)) = &state.entries {
        let mut table: Vec<dialogs::TableRow> = rows.iter().map(|(a, dr, cr)| dialogs::TableRow {
            cells: [a.clone(), if dr.is_zero() { String::new() } else { dr.round_dp(0).normalize().to_string() }, if cr.is_zero() { String::new() } else { cr.round_dp(0).normalize().to_string() }],
            bold: false,
        }).collect();
        if !rows.is_empty() {
            let dr: Decimal = rows.iter().map(|r| r.1).sum();
            let cr: Decimal = rows.iter().map(|r| r.2).sum();
            table.push(dialogs::TableRow { cells: ["Total".into(), dr.round_dp(0).normalize().to_string(), cr.round_dp(0).normalize().to_string()], bold: true });
        }
        return Some(dialogs::info(dialogs::Info {
            theme,
            title: "Accounting entries".into(),
            subtitle: said.clone(),
            text: String::new(),
            headers: ["Account", "Debit", "Credit"],
            rows: table,
            actions: vec![dialogs::Action { label: "Close", on_press: Message::CloseEntries, primary: true }],
            on_close: Message::CloseEntries,
        }));
    }
    if state.templates_open {
        let kind = state.kind.label().to_lowercase();
        return Some(dialogs::choose(dialogs::Choose {
            theme,
            title: "Load Template".into(),
            subtitle: format!("Start a new {kind} from a saved template."),
            text: if state.templates.is_empty() { format!("No templates saved yet. Open a {kind} and choose Save as Template.") } else { String::new() },
            heading: "Template",
            options: state.templates.iter().map(|t| (t.clone(), Message::LoadTemplate(t.clone()))).collect(),
            on_close: Message::CloseTemplates,
            marker: std::marker::PhantomData,
        }));
    }
    if state.save_template_open {
        return Some(dialogs::form(dialogs::Form {
            theme,
            title: "Save as Template".into(),
            subtitle: "Keep this document's details to start new ones from.".into(),
            fields: vec![record_drawer::Field {
                label: "Template name".into(),
                value: state.template_name.clone(),
                kind: FieldKind::Text,
                wide: true,
                required: true,
                on_input: Box::new(Message::TemplateName),
            }],
            errors: Vec::new(),
            cancel: Message::CloseSaveTemplate,
            save_label: "Save Template".into(),
            on_save: Message::SaveTemplate,
        }));
    }
    if state.mode != Mode::List {
        return None;
    }
    let doc = state.docs.get(state.drawer?)?;
    Some(details_drawer(state, doc, theme))
}

/// The record's heading: the party, the first target of a money voucher, the
/// narration of a journal voucher.
fn heading_of(d: &Document) -> String {
    let name = if is_trade(d.kind) || is_money(d.kind) { party_of(d) } else { d.get("Narration").to_string() };
    if name.trim().is_empty() {
        d.number.clone()
    } else {
        name
    }
}

fn initials_of(name: &str) -> String {
    let mut words = name.split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty());
    let first = words.next().and_then(|w| w.chars().next());
    let second = words.next().and_then(|w| w.chars().next());
    [first, second].into_iter().flatten().collect::<String>().to_uppercase()
}

/// The three figures a document is summed up by (the artifact's `pvTotals`).
fn totals_of(d: &Document) -> Vec<(String, Decimal)> {
    let n = |key: &str| d.get(key).parse::<Decimal>().unwrap_or_default();
    if is_trade(d.kind) {
        if let Some(paid) = pays_label(d.kind) {
            let total = n("Total Amount");
            let received = n(if d.kind == Kind::SaleInvoice { "Amount Received" } else { "Amount Paid" });
            return vec![("Total".into(), total), (paid.into(), received), ("Balance due".into(), total - received)];
        }
        let (mut sub, mut tax) = (Decimal::ZERO, Decimal::ZERO);
        for l in &d.lines {
            let (qty, price, percent, rate) = line_figures(d.kind, l);
            let base = qty * price * (Decimal::ONE - percent / Decimal::from(100));
            sub += base;
            tax += base * rate / Decimal::from(100);
        }
        return vec![("Subtotal".into(), sub), ("Tax".into(), tax), ("Total".into(), n("Total Amount"))];
    }
    if is_money(d.kind) {
        let total = n("Total Amount");
        let wht = n("WHT Amount");
        return vec![("Amount".into(), total), ("Withholding tax".into(), wht), ("Net".into(), total - wht)];
    }
    let (dr, cr) = (n("Total Debit"), n("Total Credit"));
    vec![("Debit".into(), dr), ("Credit".into(), cr), ("Difference".into(), dr - cr)]
}

fn plain(value: Decimal) -> String {
    money(&value.to_string())
}

/// One line of a document as a short name and a value (the drawer's Lines tab).
fn line_summary(d: &Document, l: &std::collections::BTreeMap<String, String>) -> (String, String) {
    let get = |k: &str| l.get(k).map(String::as_str).unwrap_or("");
    let num = |k: &str| get(k).parse::<Decimal>().unwrap_or_default();
    if is_trade(d.kind) {
        let name = name_of(get("Item"));
        (if name.is_empty() { "Line".into() } else { name }, money(get("Total")))
    } else if is_money(d.kind) {
        let name = name_of(if get("Customer").is_empty() { get("Vendor") } else { get("Customer") });
        (if name.is_empty() { "Line".into() } else { name }, money(get("Amount")))
    } else {
        let name = name_of(get("Account"));
        (if name.is_empty() { "Line".into() } else { name }, format!("Dr {} / Cr {}", plain(num("Debit")), plain(num("Credit"))))
    }
}

fn notes_of(d: &Document) -> String {
    ["Notes/Memo", "Narration", "Reason for Return"].iter().map(|k| d.get(k)).find(|v| !v.is_empty()).unwrap_or("").to_string()
}

fn details_drawer<'a>(state: &'a State, d: &'a Document, theme: Theme) -> Element<'a, Message> {
    let index = state.drawer.unwrap_or_default();
    let tab = state.drawer_tab.min(DRAWER_TABS.len() - 1);
    let tile = |label: &str, value: String, negative: bool| Tile { icon: record_drawer::tile_icon(label), label: label.to_string(), value, negative };
    let tiles = match tab {
        0 => totals_of(d).into_iter().map(|(label, v)| tile(&label, plain(v), label == "Debit")).collect(),
        1 => {
            if d.lines.is_empty() {
                vec![tile("Lines", "No lines".into(), false)]
            } else {
                d.lines.iter().take(8).map(|l| { let (name, value) = line_summary(d, l); tile(&name, value, false) }).collect()
            }
        }
        _ => {
            let notes = notes_of(d);
            vec![tile("Notes", if notes.is_empty() { "No notes added.".into() } else { notes }, false)]
        }
    };
    let name = heading_of(d);
    let total = money(total_of(d));
    let reference = ["Reference", "Vendor Invoice No", "Cheque No", "Link to Sale Order", "Link to Delivery Challan", "Link to Quotation", "Link to Purchase Order", "Link to Goods Receipt"]
        .iter()
        .map(|k| d.get(k))
        .find(|v| !v.is_empty())
        .unwrap_or("—")
        .to_string();
    let (party_label, party_value) = if d.kind == Kind::JournalVoucher {
        ("Voucher Type", d.get("Voucher Type").to_string())
    } else if is_money(d.kind) {
        ("Paid / Received", party_of(d))
    } else if is_sale(d.kind) {
        ("Customer", party_of(d))
    } else {
        ("Vendor", party_of(d))
    };
    let mut actions = vec![
        Action::new("Preview", ButtonKind::Primary, Message::OpenPreview(index)),
        Action::new("Edit", ButtonKind::Outline, Message::Edit(index)),
    ];
    if let Some(next) = d.kind.next() {
        actions.push(Action::new(format!("Convert to {}", next.label()), ButtonKind::Outline, Message::Convert));
    }
    actions.push(Action::new("Delete", ButtonKind::Destructive, Message::Delete(index)));
    record_drawer::details(record_drawer::Details {
        theme,
        title: format!("{} Details", d.kind.label()),
        initials: initials_of(&name),
        name,
        subtitle: d.number.clone(),
        aside: vec![(icons::CALENDAR, d.get("Date").to_string()), (icons::FILE_PLAIN, format!("Total {total}"))],
        info_title: "Document Info".into(),
        info: vec![
            ("Document No".into(), d.number.clone()),
            ("Date".into(), d.get("Date").to_string()),
            (party_label.into(), party_value),
            ("Reference".into(), reference),
        ],
        status: Some((d.status.clone(), status_tone(&d.status))),
        tabs: DRAWER_TABS.iter().map(|t| t.to_string()).collect(),
        active_tab: tab,
        on_tab: Box::new(Message::DrawerTab),
        on_next: Message::NextDrawerTab,
        tiles,
        actions,
        on_expand: Message::OpenPreview(index),
        on_close: Message::CloseDrawer,
    })
}

// ------------------------------------------------------------ preview --

fn preview_view(state: &State, theme: Theme) -> Element<'_, Message> {
    let Some(d) = &state.draft else {
        return list_view(state, theme, false);
    };
    let data = &state.preview_data;
    let index = state.docs.iter().position(|x| x.id == d.id).unwrap_or_default();
    let name = heading_of(d);
    let posted = d.transaction_id.is_some() && !matches!(d.status.as_str(), "Draft");
    let note = notes_of(d);
    let lines_table = |theme: Theme| -> Element<'_, Message> {
        let rows: Vec<Vec<String>> = d
            .lines
            .iter()
            .map(|l| {
                let get = |k: &str| l.get(k).cloned().unwrap_or_default();
                let q0 = |k: &str| {
                    get(k).parse::<Decimal>().map(|v| crate::frontend::components::card_blocks::group_thousands(&v.round_dp(0).normalize().to_string())).unwrap_or_default()
                };
                if is_trade(d.kind) {
                    let qty = ["Qty", "Accepted", "Delivered", "Ordered"].iter().map(|k| q0(k)).find(|v| !v.is_empty() && v != "0").unwrap_or_else(|| "0".into());
                    let price = ["Unit Price", "Rate", "Unit Cost"].iter().map(|k| q0(k)).find(|v| !v.is_empty() && v != "0").unwrap_or_else(|| "0".into());
                    vec![name_of(&get("Item")), qty, price, q0("Total")]
                } else if is_money(d.kind) {
                    let target = if get("Customer").is_empty() { get("Vendor") } else { get("Customer") };
                    vec![name_of(&target), q0("Amount")]
                } else {
                    vec![name_of(&get("Account")), q0("Debit"), q0("Credit")]
                }
            })
            .collect();
        let columns: &[(&str, bool)] = if is_trade(d.kind) {
            &[("Item", false), ("Qty", true), ("Price", true), ("Amount", true)]
        } else if is_money(d.kind) {
            &[("Target", false), ("Amount", true)]
        } else {
            &[("Account", false), ("Debit", true), ("Credit", true)]
        };
        record_preview::table(theme, columns, rows, "This document has no lines.")
    };
    let q0 = |v: Decimal| v.round_dp(0).normalize().to_string();
    let no_entries = format!("{} does not create accounting entries.", d.kind.label());
    let tab = state.preview_tab.min(PREVIEW_TABS.len() - 1);
    let content: Element<'_, Message> = match tab {
        0 => lines_table(theme),
        1 => {
            let mut rows: Vec<Vec<String>> = data
                .posting
                .iter()
                .map(|(_, name, dr, cr)| vec![name.clone(), if dr.is_zero() { String::new() } else { q0(*dr) }, if cr.is_zero() { String::new() } else { q0(*cr) }])
                .collect();
            if !rows.is_empty() {
                let dr: Decimal = data.posting.iter().map(|p| p.2).sum();
                let cr: Decimal = data.posting.iter().map(|p| p.3).sum();
                rows.push(vec!["Total".into(), q0(dr), q0(cr)]);
            }
            record_preview::table(theme, &[("Account", false), ("Debit", true), ("Credit", true)], rows, no_entries)
        }
        2 => record_preview::info_cards(
            theme,
            data.stock
                .iter()
                .map(|(item, warehouse, qty)| InfoCard {
                    title: item.clone(),
                    key: format!("Warehouse · {warehouse}"),
                    value: format!("{}{}", if *qty > Decimal::ZERO { "+" } else { "" }, q0(*qty)),
                    bad: *qty < Decimal::ZERO,
                })
                .collect(),
            "This document does not change stock.",
        ),
        3 => record_preview::info_cards(
            theme,
            data.related.iter().map(|(number, relation, detail)| InfoCard { title: number.clone(), key: relation.clone(), value: detail.clone(), bad: false }).collect(),
            "No related documents.",
        ),
        4 => record_preview::table(
            theme,
            &[("Code", false), ("Account", false), ("Debit", true), ("Credit", true)],
            data.trial_balance
                .iter()
                .map(|l| vec![l.account_code.clone(), l.account_name.clone(), if l.debit.is_zero() { "–".into() } else { q0(l.debit) }, if l.credit.is_zero() { "–".into() } else { q0(l.credit) }])
                .collect(),
            "No accounts yet.",
        ),
        5 => {
            if data.accounts.is_empty() {
                labels::muted(theme, format!("{} does not post to any account.", d.kind.label()), typography::label()).into()
            } else {
                let names: Vec<String> = data.accounts.iter().map(|(_, n)| n.clone()).collect();
                let current = names.get(data.account).cloned();
                let side = |debit: bool| -> Vec<(String, String, String)> {
                    data.entries.iter().filter(|e| if debit { e.2 > Decimal::ZERO } else { e.3 > Decimal::ZERO }).map(|e| (e.0.clone(), e.1.clone(), q0(if debit { e.2 } else { e.3 }))).collect()
                };
                let dr: Decimal = data.entries.iter().map(|e| e.2).sum();
                let cr: Decimal = data.entries.iter().map(|e| e.3).sum();
                let balance = dr - cr;
                let picker = container(dropdown::form_select(theme, names, current, Message::PreviewAccount)).width(Length::Fixed(spacing::SEARCH_WIDTH));
                column![
                    column![labels::muted(theme, "Account", typography::caption()), picker].spacing(spacing::SPACE_4),
                    record_preview::t_account(
                        theme,
                        TAccount {
                            title: data.accounts.get(data.account).map(|a| a.1.clone()).unwrap_or_default(),
                            left: side(true),
                            right: side(false),
                            total: q0(dr.max(cr)),
                            balance: if balance.is_zero() { "Nil".into() } else { format!("{} {}", q0(balance.abs()), if balance > Decimal::ZERO { "Dr" } else { "Cr" }) },
                            bad: balance > Decimal::ZERO,
                        },
                    ),
                ]
                .spacing(spacing::SPACE_12)
                .into()
            }
        }
        _ => record_preview::info_cards(
            theme,
            if note.is_empty() { Vec::new() } else { vec![InfoCard { title: "Notes".into(), key: String::new(), value: note.clone(), bad: false }] },
            "No notes added.",
        ),
    };
    let counts = [d.lines.len(), data.posting.len(), data.stock.len(), data.related.len(), data.trial_balance.len(), data.entries.len(), usize::from(!note.is_empty())];
    let tabs: Vec<(String, usize)> = PREVIEW_TABS.iter().enumerate().map(|(i, t)| (t.to_string(), counts[i])).collect();
    let totals = totals_of(d);
    let mut buttons = vec![
        Action::new("Back to list", ButtonKind::Outline, Message::Back),
        Action::new("Edit", ButtonKind::Primary, Message::Edit(index)),
    ];
    if let Some(next) = d.kind.next() {
        buttons.push(Action::new(format!("Convert to {}", next.label()), ButtonKind::Outline, Message::Convert));
    }
    if data.reversible {
        buttons.push(Action::new("Reverse", ButtonKind::Outline, Message::Reverse));
    }
    let preview = record_preview::view(record_preview::Preview {
        theme,
        initials: initials_of(&name),
        name: name.clone(),
        line1: format!("{} {}", d.kind.label(), d.number),
        line2: if data.phone.is_empty() { "—".into() } else { data.phone.clone() },
        line3: if !data.address.is_empty() { data.address.clone() } else if d.get("Narration").is_empty() { "—".into() } else { d.get("Narration").to_string() },
        chips: vec![("Lines".into(), d.lines.len()), ("Files".into(), d.attachments.len())],
        key1: ("Date".into(), d.get("Date").to_string()),
        key2: if d.get("Due Date").is_empty() { ("Created".into(), d.get("Date").to_string()) } else { ("Due date".into(), d.get("Due Date").to_string()) },
        risk: vec![
            ("Status".into(), d.status.clone(), status_tone(&d.status)),
            if data.reversed {
                ("Books".into(), "Reversed".into(), BadgeTone::Negative)
            } else {
                ("Books".into(), if posted { "Posted" } else { "Not posted" }.into(), if posted { BadgeTone::Positive } else { BadgeTone::Neutral })
            },
        ],
        card_title: d.kind.label().to_string(),
        card_sub: d.number.clone(),
        card_values: totals
            .iter()
            .map(|(label, v)| (label.clone(), plain(*v), if label == "Debit" || (label == "Balance due" && *v > Decimal::ZERO) { Tone::Bad } else { Tone::Plain }))
            .collect(),
        on_copy: Message::Copy(data.phone.clone()),
        buttons,
        menu_open: state.preview_menu,
        on_menu: Message::TogglePreviewMenu,
        menu_items: vec![("Open details".into(), Message::Open(index)), ("Print".into(), Message::PrintPdf)],
        tabs,
        active_tab: tab,
        on_tab: Box::new(Message::PreviewTab),
        content,
    });
    let heading = list_page::title_block_owned(theme, format!("{} Preview", d.kind.label()), format!("{} · {}", d.number, name));
    scrollable(container(column![heading, banner(state, theme), preview].width(Length::Fill)).padding(page_padding()).width(Length::Fill))
        .height(Length::Fill)
        .into()
}

// --------------------------------------------------------------- form --

/// The fields that take two grid columns (`cls:'w2'`).
fn wide_field(field: &str) -> bool {
    field.contains("Address") || matches!(field, "Narration" | "Notes/Memo")
}

/// Header and footer fields the engine keeps but the artifact's form does
/// not show (links between documents, second addresses, references).
fn hidden_in_form(kind: Kind, field: &str) -> bool {
    field.starts_with("Link to")
        || matches!(field, "Mailing Address" | "Shipping Address" | "Customer Ref" | "Customer PO" | "Reference No" | "PO Reference" | "Terms & Conditions")
        || (field == "Vendor Invoice No" && kind == Kind::GoodsReceipt)
        || (field == "Delivery Address" && kind == Kind::SaleReturn)
}

/// The label the artifact's form gives a field.
fn form_label(kind: Kind, field: &str) -> &str {
    match (kind, field) {
        (Kind::SaleInvoice, "Delivery Address") => "Billing Address",
        (Kind::SaleInvoice | Kind::PurchaseInvoice | Kind::SaleReturn | Kind::PurchaseReturn, "Location") => "Stock Location",
        (_, "Sale Invoice" | "Purchase Invoice") => "Against Invoice",
        (_, "Reason for Return") => "Reason",
        (_, "Vehicle No") => "Vehicle",
        (_, "Driver Name") => "Driver",
        (_, "Shipping Via") => "Shipping Method",
        (Kind::SaleInvoice, "Payment Account") => "Received Into",
        (Kind::PurchaseInvoice, "Payment Account") => "Paid From",
        (Kind::SaleReturn, "Refund Account") => "Refund Paid From",
        (Kind::PurchaseReturn, "Refund Account") => "Refund Received Into",
        (_, other) => other,
    }
}

fn required_field(kind: Kind, field: &str) -> bool {
    matches!(field, "Date" | "Customer" | "Vendor" | "Cash Account" | "Bank Account")
        || (field == "Location" && matches!(kind, Kind::DeliveryChallan | Kind::GoodsReceipt))
        || field == "Reason for Return"
}

/// A grid of `(cell, columns it spans)` four columns across, as the artifact's
/// `.fg` is.
/// What a Company or Branch dropdown shows for no choice.
const NOT_SET: &str = "Not set";

/// The Attachments field (`isFile`): the attached file names, or "No files
/// attached", and an Attach button that picks one more file.
fn attachments_field<'a>(theme: Theme, draft: &Document, locked: bool) -> Element<'a, Message> {
    let names: Vec<String> = draft
        .attachments
        .iter()
        .map(|p| std::path::Path::new(p).file_name().map_or(p.clone(), |n| n.to_string_lossy().into_owned()))
        .collect();
    let shown = if names.is_empty() { "No files attached".to_string() } else { names.join(", ") };
    let mut line = row![container(read_only(theme, &shown)).width(Length::Fill)].spacing(spacing::SPACE_8).align_y(Alignment::Center);
    if !locked && draft.attachments.len() < MAX_ATTACHMENTS {
        line = line.push(list_page::tool_button(theme, "Attach", Message::Attach));
    }
    line.into()
}

fn grid4<'a>(items: Vec<(Element<'a, Message>, u16)>) -> Element<'a, Message> {
    let mut rows = column![].spacing(spacing::SPACE_16);
    let mut line = row![].spacing(spacing::SPACE_16);
    let mut used = 0u16;
    for (cell, span) in items {
        let span = span.min(4);
        if used + span > 4 {
            if used > 0 && used < 4 {
                line = line.push(Space::with_width(Length::FillPortion(4 - used)));
            }
            rows = rows.push(line);
            line = row![].spacing(spacing::SPACE_16);
            used = 0;
        }
        line = line.push(container(cell).width(Length::FillPortion(span)));
        used += span;
    }
    if used > 0 {
        if used < 4 {
            line = line.push(Space::with_width(Length::FillPortion(4 - used)));
        }
        rows = rows.push(line);
    }
    rows.into()
}

fn dec(d: &Document, key: &str) -> Decimal {
    d.get(key).parse().unwrap_or_default()
}

/// The totals under the lines (the artifact's `totals`): label, value,
/// whether it is the strong one, whether it is painted as owed.
fn form_totals(d: &Document) -> Vec<(String, String, bool, bool)> {
    let row = |l: &str, v: String, strong: bool, neg: bool| (l.to_string(), v, strong, neg);
    if is_trade(d.kind) {
        let (mut sub, mut disc, mut tax) = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
        for l in &d.lines {
            let (qty, price, percent, rate) = line_figures(d.kind, l);
            let gross = qty * price;
            let off = gross * percent / Decimal::from(100);
            sub += gross;
            disc += off;
            tax += (gross - off) * rate / Decimal::from(100);
        }
        let total = dec(d, "Total Amount");
        let mut out = vec![
            row("Subtotal", plain(sub), false, false),
            row("Discount", format!("– {}", plain(disc)), false, false),
            row("Tax", plain(tax), false, false),
            row("Total", plain(total), true, false),
        ];
        if let Some(paid) = pays_label(d.kind) {
            let received = dec(d, if d.kind == Kind::SaleInvoice { "Amount Received" } else { "Amount Paid" });
            out.push(row(if d.kind == Kind::SaleInvoice { "Amount Received" } else { "Amount Paid" }, plain(received), false, false));
            let _ = paid;
            out.push(row("Balance Due", plain(total - received), false, total - received > Decimal::ZERO));
        }
        if !d.get("Refund Amount").is_empty() {
            out.push(row("Refund", plain(dec(d, "Refund Amount")), false, false));
        }
        out
    } else if is_money(d.kind) {
        let total = dec(d, "Total Amount");
        let mut out = vec![row("Total Amount", plain(total), false, false)];
        if matches!(d.kind, Kind::CashPayment | Kind::BankPayment) {
            let wht = dec(d, "WHT Amount");
            out.push(row("Withholding Tax", format!("– {}", plain(wht)), false, false));
            out.push(row("Net Paid", plain(total - wht), true, false));
        }
        out
    } else {
        let (dr, cr) = (dec(d, "Total Debit"), dec(d, "Total Credit"));
        vec![
            row("Total Debit", plain(dr), false, false),
            row("Total Credit", plain(cr), false, false),
            row("Difference", plain(dr - cr), true, dr != cr),
        ]
    }
}

/// The number the next record will get: the kind's prefix and one more than
/// the highest number so far (the first is 1001).
pub fn next_number(state: &State) -> String {
    let prefix = format!("{}-", state.kind.prefix());
    let highest = state.docs.iter().filter_map(|d| d.number.strip_prefix(&prefix)?.parse::<u64>().ok()).max();
    format!("{prefix}{}", highest.map_or(1001, |n| n + 1))
}

/// The lines card's heading text.
fn lines_heading(kind: Kind) -> (&'static str, &'static str, &'static str) {
    if is_trade(kind) {
        ("Items", "Pick an item and the price fills in. Totals update as you type.", "Add Item")
    } else if is_money(kind) {
        ("Lines", "One line for each party.", "Add Line")
    } else {
        ("Journal lines", "Total debit must equal total credit.", "Add Line")
    }
}

fn form_cell<'a>(theme: Theme, label: &str, required: bool, input: Element<'a, Message>) -> Element<'a, Message> {
    let label = if required { format!("{label} *") } else { label.to_string() };
    column![labels::field_label(theme, label), input].spacing(spacing::SPACE_6).into()
}

fn form_view<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let Some(draft) = &state.draft else {
        return list_view(state, theme, false);
    };
    if draft.kind == Kind::Employee {
        return employee_form_view(state, theme);
    }
    let locked = draft.locked();
    let adding = draft.id.is_none();
    let title = format!("{} {}", if adding { "New" } else { "Edit" }, draft.kind.label());

    // The row of buttons under the heading.
    let outlined = |label: &'static str, on_press: Message| list_page::tool_button(theme, label, on_press);
    let mut actions = row![Space::with_width(Length::Fill), outlined("Back to list", Message::Back), outlined("Load Template", Message::OpenTemplates)]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center);
    if draft.kind.posts() {
        actions = actions.push(outlined("Preview Entries", Message::PreviewEntries));
    }
    if !adding && draft.kind.is_document() {
        actions = actions.push(outlined("Print PDF", Message::PrintPdf));
    }
    actions = actions.push(outlined("Save as Template", Message::OpenSaveTemplate));
    if DocumentService::can_unpost(draft) {
        actions = actions.push(outlined("Unpost", Message::Unpost));
    }
    if let (Some(next), false) = (draft.kind.next(), adding) {
        actions = actions.push(
            button(text(format!("Convert to {}", next.label())).size(typography::caption()).font(fonts::MEDIUM).wrapping(iced::widget::text::Wrapping::None))
                .padding([spacing::SPACE_8, spacing::SPACE_10])
                .style(button_style::outlined(theme, false))
                .on_press(Message::Convert),
        );
    }
    if !locked {
        actions = actions.push(
            button(
                text(if adding { format!("Save {}", draft.kind.label()) } else { "Save Changes".to_string() })
                    .size(typography::caption())
                    .font(fonts::MEDIUM)
                    .wrapping(iced::widget::text::Wrapping::None),
            )
            .padding([spacing::SPACE_8, spacing::SPACE_12])
            .style(button_style::primary(theme))
            .on_press(Message::Save),
        );
    }

    // The form card: Number, then the kind's headers (Status after the
    // party), then the footers that are typed in.
    let plain_value = |value: String| -> Element<'a, Message> { read_only(theme, &value) };
    let cell = |label: &str, required: bool, input: Element<'a, Message>| form_cell(theme, label, required, input);
    let status_cell = cell(
        "Status",
        false,
        if locked {
            plain_value(draft.status.clone())
        } else {
            pick_list(draft.kind.statuses().iter().map(|s| s.to_string()).collect::<Vec<_>>(), Some(draft.status.clone()), Message::Status)
                .style(dropdown::style(theme))
                .menu_style(dropdown::dropdown_menu(theme))
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .text_size(typography::form_input())
                .width(Length::Fill)
                .into()
        },
    );
    let mut status_cell = Some(status_cell);
    let mut items: Vec<(Element<'a, Message>, u16)> = vec![(
        cell("Number", true, number_input(theme, draft, locked, state)),
        1,
    )];
    // Company and Branch follow Status on a document (the artifact's `F.push`).
    let mut company_cells = draft.kind.is_document().then(|| {
        let choose = |field: &'static str, names: &'a [String]| -> Element<'a, Message> {
            if locked {
                return read_only(theme, draft.get(field));
            }
            let mut list = vec![NOT_SET.to_string()];
            list.extend(names.iter().cloned());
            let current = Some(draft.get(field).to_string()).filter(|v| !v.is_empty()).unwrap_or_else(|| NOT_SET.to_string());
            pick_list(list, Some(current), move |v: String| Message::Field(field.to_string(), if v == NOT_SET { String::new() } else { v }))
                .style(dropdown::style(theme))
                .menu_style(dropdown::dropdown_menu(theme))
                .text_size(typography::form_input())
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill)
                .into()
        };
        [
            cell("Company", false, choose("Company", &state.links.companies)),
            cell("Branch", false, choose("Branch", &state.links.branches)),
        ]
    });
    let mut after_party = |items: &mut Vec<(Element<'a, Message>, u16)>| {
        if let Some(c) = status_cell.take() {
            items.push((c, 1));
            if let Some([company, branch]) = company_cells.take() {
                items.push((company, 1));
                items.push((branch, 1));
            }
        }
    };
    for field in draft.kind.headers() {
        // A money document of the Account type picks one contra account.
        if field == "Contra Account" && !(is_money(draft.kind) && draft.is_account_type()) {
            continue;
        }
        if hidden_in_form(draft.kind, field) {
            continue;
        }
        // Cheque details show for a cheque payment only.
        if matches!(field, "Cheque No" | "Cheque Date" | "Drawee Bank") && draft.get("Payment Mode") != "Cheque" {
            continue;
        }
        let input = input_for(state, theme, field, draft.get(field), locked, move |v| Message::Field(field.to_string(), v));
        items.push((cell(form_label(draft.kind, field), required_field(draft.kind, field), input), if wide_field(field) || picker_open(state, field) { 2 } else { 1 }));
        if matches!(field, "Customer" | "Vendor") || (!is_trade(draft.kind) && field == "Date") {
            after_party(&mut items);
        }
    }
    after_party(&mut items);
    for field in draft.kind.footers() {
        if calculated(field) {
            continue;
        }
        if hidden_in_form(draft.kind, field) {
            continue;
        }
        if field == "Notes/Memo" {
            // The artifact's `fA`: a three-line box over both columns.
            let value = draft.get(field);
            let area = record_drawer::Field::new("Notes", value, FieldKind::Area(&state.notes, Box::new(Message::NotesEdit)), Box::new(|v| Message::Field("Notes/Memo".into(), v)));
            items.push((record_drawer::field_view(theme, area).0, 2));
            continue;
        }
        let input = input_for(state, theme, field, draft.get(field), locked, move |v| Message::Field(field.to_string(), v));
        items.push((cell(form_label(draft.kind, field), false, input), if wide_field(field) || picker_open(state, field) { 2 } else { 1 }));
    }
    if draft.kind.is_document() {
        items.push((cell("Attachments", false, attachments_field(theme, draft, locked)), 1));
    }
    let form_card = panels::section_card(
        theme,
        title.clone(),
        if adding { String::new() } else { format!("Created {}", draft.get("Date")) },
        grid4(items),
    );

    // The lines card.
    let columns = draft.kind.lines();
    let mut cards = column![form_card].spacing(spacing::SPACE_16);
    if !columns.is_empty() {
        let (heading, sub, add_label) = lines_heading(draft.kind);
        let portion = |c: &str| -> u16 {
            match c {
                "Item" | "Account" | "Customer" | "Vendor" => 4,
                "Description" | "Narration" => 3,
                _ => 2,
            }
        };
        let right = |c: &str| crate::backend::transactions::documents::numeric_field(c) || c == "Total";
        let mut head = row![].spacing(spacing::SPACE_8);
        for c in columns {
            let label = match *c {
                "Unit Price" | "Rate" | "Unit Cost" => "Price",
                "Discount" => "Disc %",
                "Total" => "Amount",
                "Net Amount" => "Net to Pay",
                other => other,
            };
            head = head.push(
                container(labels::muted(theme, label, typography::caption()))
                    .width(Length::FillPortion(portion(c)))
                    .align_x(if right(c) { iced::alignment::Horizontal::Right } else { iced::alignment::Horizontal::Left }),
            );
        }
        head = head.push(Space::with_width(Length::Fixed(spacing::ICON_BUTTON_SIZE)));
        let mut grid = column![head].spacing(spacing::SPACE_8);
        for (index, line) in draft.lines.iter().enumerate() {
            let mut line_row = row![].spacing(spacing::SPACE_8).align_y(Alignment::Center);
            for c in columns {
                let value = line.get(*c).map(String::as_str).unwrap_or("");
                let name = c.to_string();
                let element: Element<'a, Message> = if *c == "Total" {
                    container(text(money(value)).size(typography::label()).color(theme.text_primary()))
                        .width(Length::Fill)
                        .align_x(iced::alignment::Horizontal::Right)
                        .into()
                } else {
                    input_for(state, theme, c, value, locked, move |v| Message::Line(index, name.clone(), v))
                };
                line_row = line_row.push(container(element).width(Length::FillPortion(portion(c))));
            }
            line_row = line_row.push(if locked {
                Element::from(Space::with_width(Length::Fixed(spacing::ICON_BUTTON_SIZE)))
            } else {
                button_style::icon_tool_compact(theme, icons::CLOSE, "Remove line", Message::RemoveLine(index))
            });
            grid = grid.push(line_row);
        }
        let mut totals = column![].spacing(spacing::SPACE_6).width(Length::Fixed(spacing::grown(260.0)));
        for (label, value, strong, neg) in form_totals(draft) {
            let tone = if neg { theme.negative_front() } else { theme.text_primary() };
            let (size, font) = if strong { (typography::panel_title(), fonts::SEMIBOLD) } else { (typography::label(), fonts::MEDIUM) };
            totals = totals.push(
                row![
                    text(label).size(size).font(if strong { fonts::SEMIBOLD } else { fonts::DEFAULT }).color(theme.text_primary()),
                    Space::with_width(Length::Fill),
                    text(value).size(size).font(font).color(tone),
                ]
                .align_y(Alignment::Center),
            );
        }
        let body = column![grid, row![Space::with_width(Length::Fill), totals]].spacing(spacing::SPACE_16);
        let add: Element<'a, Message> = if locked {
            Space::with_width(Length::Shrink).into()
        } else {
            button(
                row![icons::icon(icons::ADD).size(typography::label()), text(add_label).size(typography::caption()).font(fonts::MEDIUM)]
                    .spacing(spacing::SPACE_6)
                    .align_y(Alignment::Center),
            )
            .padding([spacing::SPACE_8, spacing::SPACE_12])
            .style(button_style::outlined(theme, false))
            .on_press(Message::AddLine)
            .into()
        };
        cards = cards.push(panels::section_card_with_action(theme, heading, sub, add, body.into()));
    }
    let subtitle = if adding { "Fill in the form and save it.".to_string() } else { draft.number.clone() };
    let mut page = column![list_page::title_block_owned(theme, title, subtitle), actions].spacing(0).width(Length::Fill);
    if let Some(error) = &state.error {
        page = page.push(
            panels::padded(
                theme,
                column![
                    text("Please fix the following before saving:").size(typography::label()).font(fonts::SEMIBOLD).color(theme.negative_front()),
                    text(error.clone()).size(typography::label()).color(theme.negative_front()),
                ]
                .spacing(spacing::SPACE_4),
            ),
        );
    }
    if locked {
        page = page.push(labels::muted(theme, "Posted, paid and cancelled records are locked.", typography::caption()));
    }
    page = page.push(container(cards).padding(iced::Padding { top: spacing::SPACE_16, ..Default::default() }));
    scrollable(container(page).padding(page_padding()).width(Length::Fill)).height(Length::Fill).into()
}

// ---------------------------------------------------------- employees --

/// The Add Employee dialog's fields (artifact `ML.emps.fields`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EmpForm {
    pub name: String,
    pub designation: String,
    pub department: String,
    pub phone: String,
    pub email: String,
    pub joined: String,
    pub salary: String,
    pub errors: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmpField {
    Name,
    Designation,
    Department,
    Phone,
    Email,
    Joined,
    Salary,
}

/// Archived is how the artifact says an employee is not active.
fn emp_status_label(status: &str) -> &str {
    if status == "Inactive" {
        "Archived"
    } else {
        status
    }
}

fn emp_active(d: &Document) -> bool {
    d.status == "Active"
}

/// The departments the filter offers: the Departments list and the ones in use.
fn emp_departments(state: &State) -> Vec<String> {
    let mut names: Vec<String> = state.links.departments.clone();
    names.extend(state.docs.iter().map(|d| d.get("Department").to_string()).filter(|d| !d.is_empty()));
    names.sort();
    names.dedup();
    names
}

/// The employees passing the tab, the department and the search.
pub fn emp_filtered(state: &State) -> Vec<usize> {
    let query = state.search.trim().to_lowercase();
    state
        .docs
        .iter()
        .enumerate()
        .filter(|(_, d)| match state.tab {
            1 => emp_active(d),
            2 => !emp_active(d),
            _ => true,
        })
        .filter(|(_, d)| state.emp_dept.is_empty() || d.get("Department") == state.emp_dept)
        .filter(|(_, d)| {
            query.is_empty()
                || [employee_name(d).as_str(), d.get("Designation"), d.get("Department"), d.get("Mobile No"), d.get("Email Address"), d.number.as_str()]
                    .iter()
                    .any(|t| t.to_lowercase().contains(&query))
        })
        .map(|(i, _)| i)
        .collect()
}

fn emp_form_check(form: &EmpForm, docs: &[Document], company_id: i64) -> Result<Document, Vec<String>> {
    let mut errors = Vec::new();
    let name = form.name.trim();
    if name.is_empty() {
        errors.push("Full name is required.".to_string());
    }
    if form.designation.trim().is_empty() {
        errors.push("Designation is required.".to_string());
    }
    if form.department.trim().is_empty() {
        errors.push("Department is required.".to_string());
    }
    if form.phone.trim().is_empty() {
        errors.push("Phone is required.".to_string());
    }
    let email = form.email.trim();
    if !email.is_empty() && !(email.contains('@') && email.rsplit('@').next().is_some_and(|d| d.contains('.'))) {
        errors.push("Enter a valid email address.".to_string());
    }
    if form.joined.trim().is_empty() {
        errors.push("Joining date is required.".to_string());
    } else if crate::backend::transactions::documents::parse_date(form.joined.trim()).is_err() {
        errors.push("Enter the joining date as YYYY-MM-DD.".to_string());
    }
    let salary = form.salary.trim();
    if !salary.is_empty() && salary.parse::<Decimal>().map_or(true, |v| v < Decimal::ZERO) {
        errors.push("Basic salary must be a number, not negative.".to_string());
    }
    if !name.is_empty() && docs.iter().any(|d| employee_name(d).eq_ignore_ascii_case(name)) {
        errors.push("An employee with this name already exists.".to_string());
    }
    if !errors.is_empty() {
        return Err(errors);
    }
    let (first, last) = name.split_once(' ').map_or((name, ""), |(f, l)| (f, l.trim()));
    let mut d = Document::new(company_id, Kind::Employee);
    d.set("First Name", first);
    d.set("Last Name", last);
    d.set("Designation", form.designation.trim());
    d.set("Department", form.department.trim());
    d.set("Mobile No", form.phone.trim());
    d.set("Email Address", email);
    d.set("Hire Date", form.joined.trim());
    if !salary.is_empty() {
        d.set("Basic Salary / Hourly Rate", salary);
    }
    Ok(d)
}

fn employees_list(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = emp_filtered(state);
    let active = state.docs.iter().filter(|d| emp_active(d)).count();
    let departments = emp_departments(state);
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.docs.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.docs.len() - active)),
        ],
        active_tab: state.tab,
        on_tab: Box::new(Message::TabSelected),
        search: &state.search,
        search_placeholder: "Search employees...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ToggleColumns,
        on_export: Message::ExportCsv,
        add_label: "Add Employee",
        on_add: Message::OpenEmpForm,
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
                bulk("Archive Selected").style(button_style::neutral(theme)).on_press(Message::BulkActive(false)),
                bulk("Restore Selected").style(button_style::neutral(theme)).on_press(Message::BulkActive(true)),
                bulk("Delete Selected").style(button_style::destructive(theme)).on_press(Message::DeleteSelected),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center),
        );
    }
    if state.error.is_some() {
        content = content.push(banner(state, theme));
    }
    let all_label = "All departments".to_string();
    let options: Vec<String> = std::iter::once(all_label.clone()).chain(departments.iter().cloned()).collect();
    let current = if state.emp_dept.is_empty() { all_label } else { state.emp_dept.clone() };
    let chips = row![
        employee_card::tile_chip(theme, active, "Active"),
        employee_card::tile_chip(theme, state.docs.len() - active, "Archived"),
        employee_card::tile_chip(theme, departments.len(), "Departments"),
        employee_card::tile_chip(theme, found.len(), "Showing"),
    ]
    .spacing(spacing::SPACE_8);
    let filter = container(dropdown::form_select(theme, options, Some(current), Message::EmpDept)).width(Length::Fixed(spacing::SEARCH_WIDTH * 0.9));
    let cards: Vec<Element<'_, Message>> = found
        .iter()
        .map(|&i| {
            let d = &state.docs[i];
            let id = d.id.unwrap_or_default();
            employee_card::card(employee_card::Card {
                theme,
                tone: i,
                initials: initials_of(&employee_name(d)),
                name: employee_name(d),
                role: d.get("Designation").to_string(),
                team: d.get("Department").to_string(),
                archived: (!emp_active(d)).then(|| emp_status_label(&d.status).to_string()),
                checked: state.selected.contains(&id),
                on_check: Box::new(move |on| Message::RowSelected(id, on)),
                on_open: Message::Open(i),
            })
        })
        .collect();
    let grid: Element<'_, Message> = if cards.is_empty() {
        labels::muted(theme, "No employees found. Try a different search or filter.", typography::label()).into()
    } else {
        row(cards).spacing(spacing::SPACE_12).width(Length::Fill).wrap().into()
    };
    let card = panels::padded(
        theme,
        column![
            text("Meet the team").size(typography::panel_title()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            row![chips, Space::with_width(Length::Fill), filter].align_y(Alignment::Center),
            grid,
        ]
        .spacing(spacing::SPACE_12),
    );
    content = content.push(card);
    scrollable(
        container(column![list_page::title_block(theme, &state.title, "Employee records, attendance and pay."), content].width(Length::Fill))
            .padding(page_padding())
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// The Add increment dialog (artifact `incrDlg`).
fn increment_dialog(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    let form = state.increment_form.as_ref()?;
    let basic = state.draft.as_ref().map_or(String::new(), |d| money(d.get("Basic Salary / Hourly Rate")));
    fn field<'a>(label: &str, value: &str, kind: FieldKind<'a, Message>, which: IncrementField, wide: bool) -> record_drawer::Field<'a, Message> {
        record_drawer::Field {
            label: label.to_string(),
            value: value.to_string(),
            kind,
            wide,
            required: true,
            on_input: Box::new(move |v| Message::IncrementField(which, v)),
        }
    }
    let value_label = if form.kind == "Percent" { "Percent (negative to cut)" } else { "Amount (negative to cut)" };
    Some(dialogs::form(dialogs::Form {
        theme,
        title: "Add increment".into(),
        subtitle: format!("Current basic {basic}. A reason is required."),
        fields: vec![
            field("Effective date", &form.date, FieldKind::Text, IncrementField::Date, false),
            field("Type", &form.kind, FieldKind::Select(vec!["Amount".into(), "Percent".into()]), IncrementField::Kind, false),
            field(value_label, &form.value, FieldKind::Text, IncrementField::Value, false),
            field("Reason", &form.reason, FieldKind::Text, IncrementField::Reason, true),
        ],
        errors: form.errors.clone(),
        cancel: Message::CloseIncrement,
        save_label: "Add increment".into(),
        on_save: Message::SaveIncrement,
    }))
}

fn emp_form_dialog(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    let form = state.emp_form.as_ref()?;
    fn field<'a>(label: &str, value: &str, kind: FieldKind<'a, Message>, required: bool, which: EmpField) -> record_drawer::Field<'a, Message> {
        record_drawer::Field {
            label: label.to_string(),
            value: value.to_string(),
            kind,
            wide: false,
            required,
            on_input: Box::new(move |v| Message::EmpField(which, v)),
        }
    }
    let departments = emp_departments(state);
    let department = if departments.is_empty() { FieldKind::Text } else { FieldKind::Select(departments) };
    Some(dialogs::form(dialogs::Form {
        theme,
        title: "Add Employee".into(),
        subtitle: "Fill in the details below. Fields marked * are required.".into(),
        fields: vec![
            field("Full Name", &form.name, FieldKind::Text, true, EmpField::Name),
            field("Designation", &form.designation, FieldKind::Text, true, EmpField::Designation),
            field("Department", &form.department, department, true, EmpField::Department),
            field("Phone", &form.phone, FieldKind::Text, true, EmpField::Phone),
            field("Email", &form.email, FieldKind::Text, false, EmpField::Email),
            field("Joining Date", &form.joined, FieldKind::Text, true, EmpField::Joined),
            field("Basic Salary", &form.salary, FieldKind::Text, false, EmpField::Salary),
        ],
        errors: form.errors.clone(),
        cancel: Message::CloseEmpForm,
        save_label: "Add Employee".into(),
        on_save: Message::SaveEmp,
    }))
}

/// The profile's sections: a card each, headed in capitals, over the fields
/// of [`PROFILE_TABS`] (Overview is three cards side by side, as `s4`).
const PROFILE_SECTIONS: [&[(&str, &[&str])]; 7] = [
    &[
        ("PROFILE IMAGE & EMPLOYEE DETAILS", &["First Name", "Last Name", "Email Address", "Mobile No", "Designation"]),
        ("ROLE & TEAM", &["Role", "Department", "Reports To", "Team Members"]),
        ("EMPLOYMENT & MODULE ACCESS", &["Hire Date"]),
    ],
    &[
        ("BASIC / PERSONAL INFORMATION", &["National ID", "Date of Birth", "Gender", "Marital Status"]),
        ("CONTACT INFORMATION", &["Residential Address", "Emergency Contact Name", "Emergency Contact Phone"]),
    ],
    &[
        ("JOB / EMPLOYMENT DETAILS", &["Employee Type", "Leave Date", "Pay Schedule", "Work Location", "Transport Mode"]),
        ("WORK SHIFT", &["Shift"]),
        ("EXPERIENCE", &["Experience Type", "Previous Company", "Previous Designation", "Previous Salary", "Previous Leave Date"]),
        ("QUALIFICATION", &["Qualification Name", "Qualification Degree", "Qualification Status", "Qualification Complete"]),
    ],
    &[
        (
            "SALARY SETUP",
            &["Pay Rate Type", "Basic Salary / Hourly Rate", "Overtime Eligibility", "KPI Allowance", "House Allowance", "Mobile Allowance", "Medical Allowance", "Transport Allowance", "Fuel Allowance", "Bonus Eligibility", "Commission / Incentive", "Employee PF", "Employer PF"],
        ),
        ("INCREMENT TRACKING", &["Increment Amount"]),
        ("BENEFITS", &["Gratuity", "Gratuity Amount"]),
    ],
    &[],
    &[("PAYMENT / BANK INFORMATION", &["Payment Method", "Bank Name", "Account IBAN"])],
    &[],
];

fn employee_form_view<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let Some(draft) = &state.draft else {
        return list_view(state, theme, false);
    };
    let name = employee_name(draft);
    let index = state.docs.iter().position(|d| d.id == draft.id).unwrap_or(usize::MAX);
    let tab = state.profile_tab.min(PROFILE_TABS.len() - 1);
    let sub = format!("{} · {}", draft.get("Designation"), draft.get("Department"));

    let identity = column![
        text(name.clone()).size(typography::emphasis()).font(fonts::BOLD).color(theme.text_primary()),
        labels::muted(theme, format!("{sub} · {}", if draft.number.is_empty() { "New" } else { &draft.number }), typography::caption()),
    ]
    .spacing(spacing::SPACE_2);
    let avatar = employee_card::avatar(theme, index, initials_of(&name), 48.0, typography::label());
    let header = row![
        button(text("‹ Back").size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_14]).style(button_style::outlined(theme, false)).on_press(Message::Back),
        avatar,
        identity,
        badges::status_pill(theme, emp_status_label(&draft.status).to_string(), status_tone(&draft.status)),
        labels::muted(theme, "", typography::caption()),
        Space::with_width(Length::Fill),
        button(text("Save Profile").size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_10, spacing::SPACE_16]).style(button_style::primary(theme)).on_press(Message::Save),
    ]
    .spacing(spacing::SPACE_12)
    .align_y(Alignment::Center);

    let items: Vec<(String, Option<usize>)> = PROFILE_TABS.iter().map(|(t, _)| (t.to_string(), None)).collect();
    let strip = row![tabs::segmented(theme, &items, tab, Message::ProfileTab), Space::with_width(Length::Fill)];

    let field = |f: &'static str| -> Element<'a, Message> {
        let input = if f == "Basic Salary / Hourly Rate" && draft.id.is_some() {
            // Changes only through Add Increment.
            read_only(theme, draft.get(f))
        } else if f == "Hire Date" || !matches!(f, "Status") {
            input_for(state, theme, f, draft.get(f), false, move |v| Message::Field(f.to_string(), v))
        } else {
            read_only(theme, draft.get(f))
        };
        form_cell(theme, f, matches!(f, "First Name" | "Hire Date" | "Designation" | "Mobile No"), input)
    };
    let section = |title: &'static str, fields: &'static [&'static str], columns: u16| -> Element<'a, Message> {
        let mut body: Vec<(Element<'a, Message>, u16)> = fields.iter().map(|f| (field(f), if f.contains("Address") || *f == "Account IBAN" { 2.min(columns) } else { 1 })).collect();
        if title.starts_with("EMPLOYMENT") {
            body.push((
                form_cell(
                    theme,
                    "Status",
                    false,
                    pick_list(vec!["Active".to_string(), "Archived".to_string()], Some(emp_status_label(&draft.status).to_string()), |s: String| Message::Status(if s == "Archived" { "Inactive".into() } else { s }))
                        .style(dropdown::style(theme))
                        .menu_style(dropdown::dropdown_menu(theme))
                        .text_size(typography::form_input())
                        .padding([spacing::SPACE_10, spacing::SPACE_12])
                        .width(Length::Fill)
                        .into(),
                ),
                1,
            ));
        }
        let grid: Element<'a, Message> = if columns == 1 {
            let mut col = column![].spacing(spacing::SPACE_16);
            for (cell, _) in body {
                col = col.push(cell);
            }
            col.into()
        } else {
            grid4(body)
        };
        panels::padded(
            theme,
            column![text(title).size(typography::caption()).font(fonts::SEMIBOLD).color(theme.neutral_front()), grid].spacing(spacing::SPACE_16),
        )
    };

    let mut page = column![
        list_page::title_block_owned(theme, "Employee profile".to_string(), sub),
        header,
        strip,
    ]
    .spacing(spacing::SPACE_16)
    .width(Length::Fill);
    if let Some(error) = &state.error {
        page = page.push(panels::padded(
            theme,
            column![
                text("Please fix the following:").size(typography::label()).font(fonts::SEMIBOLD).color(theme.negative_front()),
                text(error.clone()).size(typography::label()).color(theme.negative_front()),
            ]
            .spacing(spacing::SPACE_4),
        ));
    }
    let sections = PROFILE_SECTIONS[tab];
    if tab == 0 {
        let mut cols = row![].spacing(spacing::SPACE_16).align_y(Alignment::Start);
        for (title, fields) in sections {
            cols = cols.push(container(section(title, fields, 1)).width(Length::FillPortion(1)));
        }
        page = page.push(cols);
    } else {
        for (title, fields) in sections {
            if *title == "INCREMENT TRACKING" {
                page = page.push(increment_section(state, draft, theme));
                continue;
            }
            page = page.push(section(title, fields, 4));
        }
    }
    if matches!(tab, 4 | 6) {
        page = page.push(panels::padded(theme, profile_extra(state, draft, theme)));
    }
    scrollable(container(page).padding(page_padding()).width(Length::Fill)).height(Length::Fill).into()
}

/// The Salary tab's increment cards: last increment (read-only), the
/// "Current basic" row with Add Increment, and the history, newest first.
fn increment_section<'a>(state: &'a State, draft: &'a Document, theme: Theme) -> Element<'a, Message> {
    let last = state.profile_increments.last();
    let signed = |v: &str| {
        let n = v.trim().parse::<Decimal>().unwrap_or_default();
        format!("{}{}", if n >= Decimal::ZERO { "+" } else { "" }, money(&n.to_string()))
    };
    let value = |r: Option<&crate::backend::master_lists::MasterRecord>, i: usize, amount: bool| -> String {
        r.and_then(|r| r.values.get(i)).filter(|v| !v.is_empty()).map_or("—".to_string(), |v| if amount { signed(v) } else { v.clone() })
    };
    let amount = value(last, 2, true);
    let date = value(last, 0, false);
    let tracking = panels::padded(
        theme,
        column![
            text("INCREMENT TRACKING").size(typography::caption()).font(fonts::SEMIBOLD).color(theme.neutral_front()),
            grid4(vec![
                (form_cell(theme, "Last increment amount", false, read_only(theme, &amount)), 1),
                (form_cell(theme, "Last increment date", false, read_only(theme, &date)), 1),
            ]),
        ]
        .spacing(spacing::SPACE_16),
    );
    let actions = panels::padded(
        theme,
        row![
            text(format!("Current basic: {}", money(draft.get("Basic Salary / Hourly Rate"))))
                .size(typography::panel_title())
                .font(fonts::SEMIBOLD)
                .color(theme.text_primary()),
            Space::with_width(Length::Fill),
            button(
                row![icons::icon(icons::ADD).size(typography::label()), text("Add Increment").size(typography::label()).font(fonts::MEDIUM)]
                    .spacing(spacing::SPACE_6)
                    .align_y(Alignment::Center)
            )
            .padding([spacing::SPACE_8, spacing::SPACE_14])
            .style(button_style::outlined(theme, false))
            .on_press(Message::OpenIncrement),
        ]
        .align_y(Alignment::Center),
    );
    let history: Element<'a, Message> = if state.profile_increments.is_empty() {
        labels::muted(theme, "No increments yet.", typography::label()).into()
    } else {
        let rows: Vec<Vec<String>> = state
            .profile_increments
            .iter()
            .rev()
            .map(|r| {
                let at = |i: usize| r.values.get(i).cloned().unwrap_or_default();
                vec![at(0), money(&at(1)), signed(&at(2)), money(&at(3)), at(4)]
            })
            .collect();
        crate::frontend::components::table::grid(
            theme,
            &["Effective date", "Previous basic", "Increment", "New basic", "Reason"],
            &[2, 2, 2, 2, 4],
            &[1, 2, 3],
            rows,
            None,
        )
    };
    let history = panels::section_card(theme, "Increment history", "Newest first. Entries cannot be edited or deleted.", history);
    column![tracking, actions, history].spacing(spacing::SPACE_16).into()
}

fn link_choices<'a>(state: &'a State, field: &str) -> Option<&'a [String]> {
    match field {
        "Customer" => Some(&state.links.customers),
        "Vendor" => Some(&state.links.vendors),
        "Item" => Some(&state.links.items),
        "Location" => Some(&state.links.locations),
        f if f.ends_with("Account") => Some(&state.links.accounts),
        _ => None,
    }
}

/// One editable (or read-only) input for `field` with value `value`.
fn input_for<'a>(
    state: &'a State,
    theme: Theme,
    field: &'static str,
    value: &'a str,
    locked: bool,
    on_change: impl Fn(String) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    if locked || calculated(field) {
        return read_only(theme, value);
    }
    if state.kind == Kind::Employee && field == "Reports To" {
        let own = state.draft.as_ref().and_then(|d| d.id);
        let mut names: Vec<String> = vec!["None".to_string()];
        names.extend(state.docs.iter().filter(|d| d.id != own).map(employee_name));
        let shown = if value.is_empty() { "None".to_string() } else { value.to_string() };
        return pick_list(names, Some(shown), move |v: String| on_change(if v == "None" { String::new() } else { v }))
            .style(dropdown::style(theme))
            .menu_style(dropdown::dropdown_menu(theme))
            .text_size(typography::form_input())
            .padding([spacing::SPACE_10, spacing::SPACE_12])
            .width(Length::Fill)
            .into();
    }
    let master_choices: Option<&[String]> = match (state.kind, field) {
        (Kind::Item, "Unit of Measure") if !state.links.units.is_empty() => Some(&state.links.units),
        (Kind::Item, "Category") if !state.links.categories.is_empty() => Some(&state.links.categories),
        (Kind::Employee, "Shift") if !state.links.shifts.is_empty() => Some(&state.links.shifts),
        _ => None,
    };
    if let Some(choices) = master_choices {
        return pick_list(choices.to_vec(), Some(value.to_string()).filter(|v| !v.is_empty()), on_change)
            .style(dropdown::style(theme))
            .menu_style(dropdown::dropdown_menu(theme))
            .text_size(typography::form_input())
            .padding([spacing::SPACE_10, spacing::SPACE_12])
            .width(Length::Fill)
            .into();
    }
    let static_options = options(field);
    if !static_options.is_empty() {
        let list: Vec<String> = static_options.iter().map(|s| s.to_string()).collect();
        // A blank choice (a line saved before the column existed) shows the first.
        let shown = if value.is_empty() { list[0].clone() } else { value.to_string() };
        return pick_list(list, Some(shown), on_change)
            .style(dropdown::style(theme))
            .menu_style(dropdown::dropdown_menu(theme))
            .text_size(typography::form_input())
            .padding([spacing::SPACE_10, spacing::SPACE_12])
            .width(Length::Fill)
            .into();
    }
    if let Some(choices) = link_choices(state, field) {
        return pick_list(
            choices.to_vec(),
            (!value.is_empty()).then(|| value.to_string()),
            on_change,
        )
        .placeholder(format!("Choose {}", field.to_lowercase()))
        .style(dropdown::style(theme))
        .menu_style(dropdown::dropdown_menu(theme))
        .text_size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .into();
    }
    if date_field(field) {
        let name = field.to_string();
        let slot = date_slot(state.kind, field);
        let open = state.date_picker.open == Some(slot);
        let mut body = column![crate::frontend::components::datepicker::field(theme, value, open, Message::DatePicker(name.clone()))].spacing(spacing::SPACE_6);
        if open {
            body = body.push(crate::frontend::components::datepicker::panel(
                theme,
                state.date_picker,
                crate::frontend::components::calendar::parse(value),
                Message::DatePickerShift,
                move |d| Message::DatePick(name.clone(), d),
            ));
        }
        return body.into();
    }
    text_input("", value)
    .on_input(on_change)
    .style(inputs::text(theme))
    .size(typography::form_input())
    .align_x(if crate::backend::transactions::documents::numeric_field(field) { iced::alignment::Horizontal::Right } else { iced::alignment::Horizontal::Left })
    .padding([spacing::SPACE_10, spacing::SPACE_12])
    .width(Length::Fill)
    .into()
}

/// Whether `field`'s calendar is open (its box then spans two columns so the grid fits).
fn picker_open(state: &State, field: &str) -> bool {
    date_field(field) && state.date_picker.open == Some(date_slot(state.kind, field))
}

/// Which date box of a kind's form a field is (the picker keeps one open at a time).
fn date_slot(kind: Kind, field: &str) -> usize {
    kind.headers().into_iter().chain(kind.footers()).position(|f| f == field).unwrap_or(0)
}

/// The form's Number box: editable while the record is open, unique per kind
/// (checked on save).
fn number_input<'a>(theme: Theme, draft: &'a Document, locked: bool, state: &State) -> Element<'a, Message> {
    if locked {
        return read_only(theme, &draft.number);
    }
    text_input(&next_number(state), &draft.number)
        .on_input(Message::Number)
        .style(inputs::text(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .into()
}

/// A read-only value drawn as a disabled input.
fn read_only<'a>(theme: Theme, value: &str) -> Element<'a, Message> {
    text_input("", value)
        .style(inputs::text(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .into()
}

/// What the Payroll and Attendance tabs of a profile show.
fn profile_extra<'a>(state: &'a State, draft: &'a Document, theme: Theme) -> Element<'a, Message> {
    match state.profile_tab {
        4 => {
            if draft.id.is_none() {
                return labels::muted(theme, "Save the employee to see payroll.", typography::label()).into();
            }
            let rows: Vec<Vec<String>> = state
                .profile_payrolls
                .iter()
                .map(|p| {
                    vec![
                        p.get("Period").to_string(),
                        money(p.get("Gross Salary")),
                        money(p.get("Total Deductions")),
                        money(p.get("Net Pay")),
                        p.status.clone(),
                    ]
                })
                .collect();
            if rows.is_empty() {
                return labels::muted(theme, "No payroll yet.", typography::label()).into();
            }
            crate::frontend::components::table::grid(
                theme,
                &["Period", "Gross", "Deductions", "Net pay", "Status"],
                &[1, 1, 1, 1, 1],
                &[1, 2, 3],
                rows,
                None,
            )
        }
        6 => {
            let mut counts = [0usize; 6];
            for a in &state.profile_attendance {
                let status = a.values.get(1).map(String::as_str).unwrap_or("");
                if let Some(i) = ["Present", "Late", "Half Day", "Absent", "Leave", "Off"].iter().position(|s| *s == status) {
                    counts[i] += 1;
                }
            }
            crate::frontend::components::table::grid(
                theme,
                &["Present", "Late", "Half Day", "Absent", "Leave", "Off"],
                &[1, 1, 1, 1, 1, 1],
                &[0, 1, 2, 3, 4, 5],
                vec![counts.iter().map(usize::to_string).collect()],
                None,
            )
        }
        _ => Space::with_height(Length::Fixed(0.0)).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::accounting::accounting_rules::AccountType;
    use crate::backend::accounting::chart_of_accounts::Account;
    use crate::backend::accounting::fiscal_periods::FiscalPeriod;
    use crate::backend::inventory::products::Product;
    use crate::backend::inventory::warehouses::Warehouse;
    use crate::backend::organization::companies::Company;
    use crate::backend::parties::customers::Customer;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use crate::database::database::Database;
    use crate::backend::transactions::documents::{MONEY, PURCHASE, SALE};
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company_id = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("Acme", "PKR"))
            .unwrap()
            .id
            .unwrap();
        let accounting = AccountingRepository::new(db.clone());
        accounting
            .create_fiscal_period(&FiscalPeriod::new(
                company_id,
                "2026",
                chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
                chrono::NaiveDate::from_ymd_opt(2026, 12, 31).unwrap(),
            ))
            .unwrap();
        for (code, name, kind) in [
            ("1100", "Accounts Receivable", AccountType::Asset),
            ("1200", "Inventory", AccountType::Asset),
            ("2100", "Accounts Payable", AccountType::Liability),
            ("4000", "Sales Revenue", AccountType::Revenue),
        ] {
            accounting
                .create_account(&Account::new(company_id, code, name, kind))
                .unwrap();
        }
        PartyRepository::new(db.clone())
            .create_customer(&Customer::new(company_id, "Al-Noor Textiles"))
            .unwrap();
        let inventory = InventoryRepository::new(db.clone());
        inventory
            .create_product(&Product::new(company_id, "ITM-001", "Cotton Bedsheet"))
            .unwrap();
        inventory
            .create_warehouse(&Warehouse::new(company_id, "Main Warehouse", "WH-01"))
            .unwrap();
        db.with_connection(|c| {
            c.execute(
                "INSERT INTO stock_movements(company_id,product_id,warehouse_id,movement_date,movement_type,quantity_delta,reference) VALUES (?,1,1,'2026-01-01','opening_stock','100','opening')",
                [company_id],
            )?;
            Ok(())
        })
        .unwrap();
        Ctx {
            db,
            company_id,
            current_user_id: None,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn every_document_type_lists_edits_and_previews_in_both_themes() {
        let ctx = ctx();
        for kind in SALE.iter().chain(PURCHASE).chain(MONEY) {
            let mut state = load(&ctx, *kind);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::New, &ctx);
            assert_eq!(state.mode, Mode::Form);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
        }
    }

    #[test]
    fn the_number_is_editable_unique_and_the_date_boxes_open_a_calendar() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::Quotation);
        update(&mut state, Message::New, &ctx);
        assert_eq!(state.draft.as_ref().unwrap().number, "QT-1001");
        let customer = state.links.customers[0].clone();
        let item = state.links.items[0].clone();
        update(&mut state, Message::Field("Customer".into(), customer.clone()), &ctx);
        update(&mut state, Message::Line(0, "Item".into(), item.clone()), &ctx);
        update(&mut state, Message::Line(0, "Qty".into(), "1".into()), &ctx);
        update(&mut state, Message::Line(0, "Unit Price".into(), "10".into()), &ctx);
        update(&mut state, Message::Number("Q-A".into()), &ctx);
        // The date box opens its grid, a day sets the date, Clear blanks it.
        update(&mut state, Message::DatePicker("Date".into()), &ctx);
        assert!(state.date_picker.open.is_some());
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        let day = chrono::NaiveDate::from_ymd_opt(2026, 3, 9);
        update(&mut state, Message::DatePick("Date".into(), day), &ctx);
        assert_eq!(state.date_picker.open, None);
        assert_eq!(state.draft.as_ref().unwrap().get("Date"), "2026-03-09");
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.docs[0].number, "Q-A");
        // The same number is refused; a blank one is refused before saving.
        update(&mut state, Message::New, &ctx);
        update(&mut state, Message::Field("Customer".into(), customer), &ctx);
        update(&mut state, Message::Line(0, "Item".into(), item), &ctx);
        update(&mut state, Message::Number("Q-A".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.as_deref().unwrap_or("").contains("already used"), "{:?}", state.error);
        update(&mut state, Message::Number("  ".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error.as_deref(), Some("Enter a document number."));
    }

    #[test]
    fn a_quotation_saves_converts_down_the_chain_and_previews() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::Quotation);
        update(&mut state, Message::New, &ctx);
        let customer = state.links.customers[0].clone();
        let item = state.links.items[0].clone();
        update(&mut state, Message::Field("Customer".into(), customer), &ctx);
        update(&mut state, Message::Line(0, "Item".into(), item), &ctx);
        update(&mut state, Message::Line(0, "Qty".into(), "2".into()), &ctx);
        update(&mut state, Message::Line(0, "Unit Price".into(), "100".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.docs.len(), 1);
        assert_eq!(state.docs[0].number, "QT-1001");
        assert_eq!(state.docs[0].get("Total Amount"), "200");

        update(&mut state, Message::Open(0), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::Convert, &ctx);
        assert_eq!(state.error, None);
        let orders = load(&ctx, Kind::SaleOrder);
        assert_eq!(orders.docs.len(), 1);
        assert_eq!(orders.docs[0].number, "SO-1001");
        assert_eq!(orders.docs[0].get("Link to Quotation"), "QT-1001");
    }

    #[test]
    fn the_tabs_count_each_status_and_the_search_filters_by_number() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::Quotation);
        for _ in 0..2 {
            update(&mut state, Message::New, &ctx);
            update(&mut state, Message::Save, &ctx);
        }
        // An empty quotation is allowed to be saved as a draft or fails with a
        // message; either way the tab strip has "All" plus one tab per status.
        assert_eq!(state.tabs().len(), 2 + Kind::Quotation.statuses().len(), "All, one per status, Archived");
        state.search = "zzz".into();
        assert!(state.filtered().is_empty());
    }

    #[test]
    fn money_is_grouped_with_the_rupee_prefix() {
        assert_eq!(money("1234.5"), "Rs 1,234.50");
        assert_eq!(money(""), "Rs 0.00");
        assert_eq!(money("1000000"), "Rs 1,000,000.00");
    }

    #[test]
    fn status_tones_follow_the_meaning() {
        assert_eq!(status_tone("Posted"), BadgeTone::Positive);
        assert_eq!(status_tone("Cancelled"), BadgeTone::Negative);
        assert_eq!(status_tone("Draft"), BadgeTone::Neutral);
    }

    #[test]
    fn every_record_kind_of_the_engine_builds_list_and_form() {
        let ctx = ctx();
        for kind in crate::backend::transactions::documents::ALL {
            let mut state = load(&ctx, *kind);
            update(&mut state, Message::New, &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::Back, &ctx);
            assert_eq!(state.mode, Mode::List);
        }
    }

    #[test]
    fn a_posted_invoice_is_locked_and_cannot_be_edited_again() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::SaleInvoice);
        update(&mut state, Message::New, &ctx);
        let customer = state.links.customers[0].clone();
        let item = state.links.items[0].clone();
        update(&mut state, Message::Field("Customer".into(), customer), &ctx);
        update(&mut state, Message::Line(0, "Item".into(), item), &ctx);
        update(&mut state, Message::Line(0, "Qty".into(), "1".into()), &ctx);
        update(&mut state, Message::Line(0, "Unit Price".into(), "500".into()), &ctx);
        update(&mut state, Message::Post, &ctx);
        assert_eq!(state.error, None, "{:?}", state.error);
        assert_eq!(state.docs[0].status, "Posted");
        assert!(state.docs[0].locked());
        // Editing a posted record and saving again is refused.
        update(&mut state, Message::Edit(0), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.is_some());
    }

    #[test]
    fn the_seven_profile_tabs_cover_every_employee_field_once() {
        let mut seen: Vec<&str> = PROFILE_TABS.iter().flat_map(|(_, f)| f.iter().copied()).collect();
        let headers = Kind::Employee.headers();
        for h in &headers {
            assert!(seen.contains(h), "{h} is on no tab");
        }
        seen.sort();
        let before = seen.len();
        seen.dedup();
        assert_eq!(before, seen.len(), "a field is on two tabs");
        let names: Vec<&str> = PROFILE_TABS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names, vec!["Overview", "Personal", "Job", "Salary", "Payroll", "Payment", "Attendance"]);
    }

    #[test]
    fn an_employee_profile_builds_on_every_tab_and_saves() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::Employee);
        update(&mut state, Message::New, &ctx);
        update(&mut state, Message::Field("First Name".into(), "Hira".into()), &ctx);
        update(&mut state, Message::Field("Last Name".into(), "Malik".into()), &ctx);
        for tab in 0..PROFILE_TABS.len() {
            update(&mut state, Message::ProfileTab(tab), &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
        }
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.docs.len(), 1);
        update(&mut state, Message::Edit(0), &ctx);
        for tab in [4, 6] {
            update(&mut state, Message::ProfileTab(tab), &ctx);
            let _: Element<'_, Message> = view(&state, Theme::Dark);
        }
    }

    #[test]
    fn a_posted_invoice_can_be_printed_and_then_unposted_from_the_page() {
        let mut ctx = ctx();
        ctx.export_dir = std::env::temp_dir().join("memonbooks_print_test");
        let mut state = load(&ctx, Kind::SaleInvoice);
        update(&mut state, Message::New, &ctx);
        let customer = state.links.customers[0].clone();
        let item = state.links.items[0].clone();
        update(&mut state, Message::Field("Customer".into(), customer), &ctx);
        update(&mut state, Message::Line(0, "Item".into(), item), &ctx);
        update(&mut state, Message::Line(0, "Qty".into(), "1".into()), &ctx);
        update(&mut state, Message::Line(0, "Unit Price".into(), "500".into()), &ctx);
        update(&mut state, Message::Post, &ctx);
        assert_eq!(state.error, None);
        update(&mut state, Message::Edit(0), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::PrintPdf, &ctx);
        assert_eq!(state.error, None);
        let file = ctx.export_path("SI-1001.pdf");
        assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
        let _ = std::fs::remove_file(file);
        update(&mut state, Message::Unpost, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.docs[0].status, "Draft");
    }

    #[test]
    fn items_take_their_unit_and_category_from_the_lists_once_they_have_records() {
        use crate::backend::master_lists::{ListKind, MasterListRepository, MasterRecord};
        let ctx = ctx();
        let lists = MasterListRepository::new(ctx.db.clone());
        for (list, name) in [(ListKind::Units, "Set"), (ListKind::Categories, "Bedsheets")] {
            let mut r = MasterRecord::new(ctx.company_id, list);
            r.name = name.into();
            lists.save(&r).unwrap();
        }
        let mut state = load(&ctx, Kind::Item);
        update(&mut state, Message::New, &ctx);
        let draft = state.draft.as_ref().unwrap();
        assert_eq!(draft.get("Unit of Measure"), "Set");
        assert_eq!(draft.get("Category"), "Bedsheets");
        update(&mut state, Message::Field("Item Name".into(), "Cotton Sheet".into()), &ctx);
        update(&mut state, Message::Field("Unit of Measure".into(), "Pcs".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.as_deref().unwrap().contains("Units of Measure"));
        update(&mut state, Message::Field("Unit of Measure".into(), "Set".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        for theme in [Theme::Light, Theme::Dark] {
            update(&mut state, Message::New, &ctx);
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    fn saved_quotation(ctx: &Ctx) -> State {
        let mut state = load(ctx, Kind::Quotation);
        update(&mut state, Message::New, ctx);
        let customer = state.links.customers[0].clone();
        let item = state.links.items[0].clone();
        update(&mut state, Message::Field("Customer".into(), customer), ctx);
        update(&mut state, Message::Line(0, "Item".into(), item), ctx);
        update(&mut state, Message::Line(0, "Qty".into(), "2".into()), ctx);
        update(&mut state, Message::Line(0, "Unit Price".into(), "100".into()), ctx);
        update(&mut state, Message::Save, ctx);
        assert_eq!(state.error, None);
        state
    }

    #[test]
    fn a_row_opens_the_drawer_which_leads_to_the_preview_and_every_tab_builds() {
        let ctx = ctx();
        let mut state = saved_quotation(&ctx);
        update(&mut state, Message::Open(0), &ctx);
        assert_eq!((state.drawer, state.mode), (Some(0), Mode::List), "a row opens the drawer, not a page");
        for theme in [Theme::Light, Theme::Dark] {
            for tab in 0..DRAWER_TABS.len() {
                update(&mut state, Message::DrawerTab(tab), &ctx);
                assert!(overlay(&state, theme).is_some());
            }
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::NextDrawerTab, &ctx);
        assert_eq!(state.drawer_tab, 0, "the arrow wraps round");
        update(&mut state, Message::OpenPreview(0), &ctx);
        assert_eq!((state.drawer, state.mode), (None, Mode::Preview));
        for theme in [Theme::Light, Theme::Dark] {
            for tab in 0..PREVIEW_TABS.len() {
                update(&mut state, Message::PreviewTab(tab), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::TogglePreviewMenu, &ctx);
            let _: Element<'_, Message> = view(&state, theme);
        }
        assert!(state.preview_data.posting.is_empty(), "a quotation makes no ledger entry");
        update(&mut state, Message::Back, &ctx);
        assert_eq!(state.mode, Mode::List);
    }

    #[test]
    fn the_list_columns_follow_the_kind_and_the_filters_narrow_the_rows() {
        let ctx = ctx();
        let mut state = saved_quotation(&ctx);
        let labels = |k| list_columns(k).iter().map(|c| c.1).collect::<Vec<_>>();
        assert_eq!(labels(Kind::Quotation), ["Number", "Date", "Customer", "Status", "Total"]);
        assert_eq!(labels(Kind::PurchaseOrder)[2], "Vendor");
        assert_eq!(labels(Kind::CashReceipt), ["Number", "Date", "Reference / Narration", "Account", "Status", "Total"]);
        assert_eq!(labels(Kind::JournalVoucher), ["Number", "Date", "Narration", "Voucher Type", "Status", "Total"]);
        assert_eq!(labels(Kind::SaleInvoice).len(), 7, "invoices add Due Date and Amount Received");
        assert_eq!(default_visible(Kind::SaleInvoice).iter().filter(|v| **v).count(), 5, "the last two start hidden");
        assert_eq!(cell_text(&state.docs[0], Col::Total), "Rs 200.00");
        assert_eq!(cell_text(&state.docs[0], Col::Party), "Al-Noor Textiles");
        update(&mut state, Message::ColumnToggled(0), &ctx);
        assert!(!state.visible_columns()[0]);
        update(&mut state, Message::ResetColumns, &ctx);
        assert!(state.visible_columns()[0]);
        update(&mut state, Message::PartyFilter("Somebody Else".into()), &ctx);
        assert!(state.filtered().is_empty());
        update(&mut state, Message::PartyFilter("All customers".into()), &ctx);
        assert_eq!(state.filtered().len(), 1);
        update(&mut state, Message::SearchChanged("al-noor".into()), &ctx);
        assert_eq!(state.filtered().len(), 1, "the search covers the party");
        update(&mut state, Message::ResetAll, &ctx);
        assert_eq!(next_number(&state), "QT-1002");
        update(&mut state, Message::ToggleColumns, &ctx);
        let _: Element<'_, Message> = view(&state, Theme::Dark);
    }

    #[test]
    fn selected_rows_are_deleted_together_and_templates_and_entries_open_dialogs() {
        let ctx = ctx();
        let mut state = saved_quotation(&ctx);
        let id = state.docs[0].id.unwrap();
        update(&mut state, Message::RowSelected(id, true), &ctx);
        assert!(state.selected.contains(&id));
        update(&mut state, Message::OpenSaveTemplate, &ctx);
        assert!(state.save_template_open && overlay(&state, Theme::Dark).is_some());
        update(&mut state, Message::CloseSaveTemplate, &ctx);
        update(&mut state, Message::OpenTemplates, &ctx);
        assert!(overlay(&state, Theme::Light).is_some());
        update(&mut state, Message::CloseTemplates, &ctx);
        update(&mut state, Message::Edit(0), &ctx);
        update(&mut state, Message::PreviewEntries, &ctx);
        assert!(state.entries.as_ref().is_some_and(|(said, rows)| said.contains("does not create") && rows.is_empty()));
        assert!(overlay(&state, Theme::Dark).is_some());
        update(&mut state, Message::CloseEntries, &ctx);
        update(&mut state, Message::DeleteSelected, &ctx);
        assert!(state.docs.is_empty() && state.selected.is_empty());
    }

    #[test]
    fn a_journal_voucher_starts_with_two_lines_and_keeps_two() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::JournalVoucher);
        update(&mut state, Message::New, &ctx);
        assert_eq!(state.draft.as_ref().unwrap().lines.len(), 2);
        update(&mut state, Message::RemoveLine(0), &ctx);
        assert_eq!(state.draft.as_ref().unwrap().lines.len(), 2, "a voucher needs two lines");
        update(&mut state, Message::AddLine, &ctx);
        update(&mut state, Message::RemoveLine(2), &ctx);
        assert_eq!(state.draft.as_ref().unwrap().lines.len(), 2);
        assert_eq!(next_number(&state), "JV-1001");
        let _: Element<'_, Message> = view(&state, Theme::Light);
    }

    #[test]
    fn a_posted_journal_voucher_offers_reverse_in_its_preview_and_keeps_unpost() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::JournalVoucher);
        update(&mut state, Message::New, &ctx);
        let (a, b) = (state.links.accounts[0].clone(), state.links.accounts[1].clone());
        update(&mut state, Message::Line(0, "Account".into(), a), &ctx);
        update(&mut state, Message::Line(0, "Debit".into(), "100".into()), &ctx);
        update(&mut state, Message::Line(1, "Account".into(), b), &ctx);
        update(&mut state, Message::Line(1, "Credit".into(), "100".into()), &ctx);
        update(&mut state, Message::Post, &ctx);
        assert_eq!(state.error, None);
        update(&mut state, Message::OpenPreview(0), &ctx);
        assert!(state.preview_data.reversible, "a posted voucher can be reversed");
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::Reverse, &ctx);
        assert_eq!(state.error, None);
        assert!(!state.preview_data.reversible, "no second reversal");
        assert!(state.preview_data.reversed);
        assert_eq!(state.docs[0].status, "Posted", "the voucher stays on file");
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::Unpost, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.docs[0].status, "Draft");
    }

    #[test]
    fn the_employees_page_adds_filters_and_archives_the_team() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::Employee);
        let _: Element<'_, Message> = view(&state, Theme::Dark);
        update(&mut state, Message::OpenEmpForm, &ctx);
        assert!(overlay(&state, Theme::Dark).is_some());
        update(&mut state, Message::SaveEmp, &ctx);
        let errors = state.emp_form.as_ref().unwrap().errors.clone();
        assert!(errors.contains(&"Full name is required.".to_string()));
        assert!(errors.contains(&"Phone is required.".to_string()));
        for (field, value) in [
            (EmpField::Name, "Imran Qureshi"),
            (EmpField::Designation, "Warehouse Manager"),
            (EmpField::Department, "Warehouse"),
            (EmpField::Phone, "0300-1112233"),
            (EmpField::Email, "imran@example.test"),
            (EmpField::Salary, "85000"),
        ] {
            update(&mut state, Message::EmpField(field, value.into()), &ctx);
        }
        update(&mut state, Message::SaveEmp, &ctx);
        assert!(state.emp_form.is_none(), "{:?}", state.error);
        assert_eq!(state.docs.len(), 1);
        assert_eq!(employee_name(&state.docs[0]), "Imran Qureshi");
        assert_eq!(state.docs[0].get("Department"), "Warehouse");
        update(&mut state, Message::OpenEmpForm, &ctx);
        update(&mut state, Message::EmpField(EmpField::Name, "imran qureshi".into()), &ctx);
        update(&mut state, Message::SaveEmp, &ctx);
        assert!(state.emp_form.as_ref().unwrap().errors.iter().any(|e| e.contains("already exists")));
        update(&mut state, Message::CloseEmpForm, &ctx);
        update(&mut state, Message::EmpDept("Sales".into()), &ctx);
        assert!(emp_filtered(&state).is_empty());
        update(&mut state, Message::EmpDept("All departments".into()), &ctx);
        assert_eq!(emp_filtered(&state), vec![0]);
        let id = state.docs[0].id.unwrap();
        update(&mut state, Message::RowSelected(id, true), &ctx);
        update(&mut state, Message::BulkActive(false), &ctx);
        assert_eq!(state.docs[0].status, "Inactive");
        update(&mut state, Message::TabSelected(2), &ctx);
        assert_eq!(emp_filtered(&state), vec![0], "the Archived tab lists it");
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
            update(&mut state, Message::Open(0), &ctx);
            for tab in 0..PROFILE_TABS.len() {
                update(&mut state, Message::ProfileTab(tab), &ctx);
                let _: Element<'_, Message> = view(&state, theme);
            }
            update(&mut state, Message::Back, &ctx);
        }
    }
    #[test]
    fn role_reports_to_team_members_and_add_increment_work_end_to_end_in_the_profile() {
        let ctx = ctx();
        let docs = DocumentService::new(ctx.db.clone());
        let mut boss = Document::new(1, Kind::Employee);
        boss.set("First Name", "Imran");
        boss.set("Last Name", "Qureshi");
        boss.set("Basic Salary / Hourly Rate", "50000");
        docs.save(&boss).unwrap();
        let mut state = load(&ctx, Kind::Employee);
        update(&mut state, Message::New, &ctx);
        assert_eq!(state.draft.as_ref().unwrap().get("Role"), "Staff", "the artifact's default role");
        update(&mut state, Message::Field("First Name".into(), "Hira".into()), &ctx);
        update(&mut state, Message::Field("Last Name".into(), "Malik".into()), &ctx);
        update(&mut state, Message::Field("Role".into(), "Manager".into()), &ctx);
        update(&mut state, Message::Field("Reports To".into(), "Imran Qureshi".into()), &ctx);
        update(&mut state, Message::Field("Team Members".into(), "3".into()), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        let hira = state.docs.iter().find(|d| employee_name(d) == "Hira Malik").unwrap().clone();
        assert_eq!(hira.get("Role"), "Manager");
        assert_eq!(hira.get("Reports To"), "Imran Qureshi");
        assert_eq!(hira.get("Team Members"), "3");
        // Add Increment: a percent raises the basic and keeps one history line.
        let index = state.docs.iter().position(|d| employee_name(d) == "Imran Qureshi").unwrap();
        update(&mut state, Message::Edit(index), &ctx);
        update(&mut state, Message::ProfileTab(3), &ctx);
        update(&mut state, Message::OpenIncrement, &ctx);
        update(&mut state, Message::SaveIncrement, &ctx);
        assert!(!state.increment_form.as_ref().unwrap().errors.is_empty(), "an empty dialog is refused");
        update(&mut state, Message::IncrementField(IncrementField::Kind, "Percent".into()), &ctx);
        update(&mut state, Message::IncrementField(IncrementField::Value, "10".into()), &ctx);
        update(&mut state, Message::IncrementField(IncrementField::Reason, "Annual review".into()), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::SaveIncrement, &ctx);
        assert!(state.increment_form.is_none(), "{:?}", state.error);
        assert_eq!(state.profile_increments.len(), 1);
        let saved = docs.list(1, Kind::Employee).unwrap();
        let boss = saved.iter().find(|d| employee_name(d) == "Imran Qureshi").unwrap();
        assert_eq!(boss.get("Basic Salary / Hourly Rate").parse::<Decimal>().unwrap(), Decimal::from(55000));
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn an_item_fills_the_price_by_price_type_and_discount_and_tax_price_the_line() {
        let ctx = ctx();
        let mut state = load(&ctx, Kind::SaleInvoice);
        update(&mut state, Message::New, &ctx);
        let item = state.links.items[0].clone();
        state.links.item_prices.insert(item.clone(), (Decimal::from(60), Decimal::from(100), Decimal::from(80)));
        update(&mut state, Message::Line(0, "Item".into(), item), &ctx);
        let line = |s: &State, k: &str| s.draft.as_ref().unwrap().lines[0].get(k).cloned().unwrap_or_default();
        assert_eq!(line(&state, "Price Type"), "Retail");
        assert_eq!(line(&state, "Unit Price"), "100");
        update(&mut state, Message::Line(0, "Price Type".into(), "Wholesale".into()), &ctx);
        assert_eq!(line(&state, "Unit Price"), "80");
        update(&mut state, Message::Line(0, "Qty".into(), "2".into()), &ctx);
        update(&mut state, Message::Line(0, "Discount".into(), "10".into()), &ctx);
        update(&mut state, Message::Line(0, "Tax %".into(), "20".into()), &ctx);
        // 2 x 80 = 160, less 10 % = 144, plus 20 % = 172.80
        assert_eq!(line(&state, "Total"), "172.80");
        let totals = form_totals(state.draft.as_ref().unwrap());
        assert_eq!(totals[0].1, "Rs 160.00");
        assert_eq!(totals[1].1, format!("{} Rs 16.00", icons::EN_DASH));
        assert_eq!(totals[2].1, "Rs 28.80");
        // A purchase takes the item's cost whatever the type.
        let mut purchase = load(&ctx, Kind::PurchaseInvoice);
        purchase.links.item_prices = state.links.item_prices.clone();
        update(&mut purchase, Message::New, &ctx);
        let item = purchase.links.items[0].clone();
        update(&mut purchase, Message::Line(0, "Item".into(), item), &ctx);
        assert_eq!(purchase.draft.as_ref().unwrap().lines[0].get("Unit Price").unwrap(), "60");
    }

    #[test]
    fn every_trade_form_has_the_artifacts_columns() {
        let cols = |k: Kind| k.lines().to_vec();
        assert_eq!(cols(Kind::SaleInvoice), ["Item", "Price Type", "Qty", "Unit Price", "Discount", "Tax %", "Total"]);
        assert_eq!(cols(Kind::DeliveryChallan), ["Item", "Price Type", "Ordered", "Delivered", "Unit Price", "Discount", "Tax %", "Total"]);
        assert_eq!(cols(Kind::GoodsReceipt), ["Item", "Ordered", "Received", "Accepted", "Rejected", "Unit Cost", "Discount", "Tax %", "Total"]);
        assert_eq!(cols(Kind::PurchaseOrder), ["Item", "Qty", "Rate", "Discount", "Tax %", "Total"]);
        assert_eq!(cols(Kind::PurchaseInvoice), ["Item", "Qty", "Unit Price", "Discount", "Tax %", "Total"]);
    }

    #[test]
    fn notes_are_edited_in_a_multi_line_box_and_follow_the_draft() {
        use iced::widget::text_editor::{Action, Edit};
        let ctx = ctx();
        let mut state = load(&ctx, Kind::SaleInvoice);
        update(&mut state, Message::New, &ctx);
        for c in "one".chars() {
            update(&mut state, Message::NotesEdit(Action::Edit(Edit::Insert(c))), &ctx);
        }
        update(&mut state, Message::NotesEdit(Action::Edit(Edit::Enter)), &ctx);
        update(&mut state, Message::NotesEdit(Action::Edit(Edit::Insert('x'))), &ctx);
        assert_eq!(state.draft.as_ref().unwrap().get("Notes/Memo"), "one\nx");
        let _: Element<'_, Message> = view(&state, Theme::Dark);
        update(&mut state, Message::Back, &ctx);
        update(&mut state, Message::New, &ctx);
        assert_eq!(state.notes.text(), "", "a new draft starts with empty notes");
    }

    #[test]
    fn money_forms_show_the_artifacts_fields_only() {
        assert_eq!(
            Kind::BankPayment.headers(),
            ["Date", "Receipt Type", "Bank Account", "Contra Account", "Reference", "Narration", "Payment Mode", "Cheque No", "Cheque Date", "Drawee Bank"]
        );
        assert_eq!(Kind::CashReceipt.headers(), ["Date", "Receipt Type", "Cash Account", "Contra Account", "Reference", "Narration"]);
        assert!(!Kind::BankReceipt.headers().contains(&"Payment Mode"));
    }
}
