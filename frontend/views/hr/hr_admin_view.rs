//! HR Admin: the artifact's two rows of tabs -- a group, then a page in it.
//! Most pages are a list with a form (`master_list_view`) and a workflow of
//! their own (leave approval, overtime, loans, separation); Payroll is the
//! document engine's Payroll record; Overview, Reports, Meet the team,
//! Biometric, Payslips and Self-service are built here.

use iced::widget::{column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};
use rust_decimal::Decimal;

use crate::backend::master_lists::hr_reports;
use crate::backend::master_lists::hr_rules::{PayslipLabels, PayslipLanguage};
use crate::backend::master_lists::settings_store::{SettingsStore, PAYROLL_AUTO_POST};
use crate::backend::master_lists::{ListKind, MasterListRepository, MasterRecord};
use crate::backend::reports::document_reports::ReportTable;
use crate::backend::reports::pdf;
use crate::backend::services::document_service::DocumentService;
use crate::backend::services::hr_admin_store::{HrAdminStore, PayrollRun, PayslipTemplate, Punch, RunAction};
use crate::backend::services::hr_service::{EligibleIncrement, HrService, Portal};
use crate::backend::transactions::documents::{Document, Kind};
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{
    card_blocks, datepicker, states, dropdown, fonts, inputs, labels, list_page, panels, record_drawer::Editor, spacing, tabs, typography,
};
use crate::frontend::views::hr::{hr_pages, portal_view};
use crate::frontend::views::setup::master_list_view;
use crate::frontend::views::workflows::workflow_view;
use crate::frontend::views::Ctx;

/// What a page of HR Admin shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Overview,
    Reports,
    Notifications,
    Team,
    List(ListKind),
    /// The loans list narrowed to advances.
    Advances,
    Biometric,
    Increments,
    SelfService,
    Payroll,
    TaxAndDeductions,
    Payslips,
}

/// The groups and pages, exactly as the artifact lists them.
pub const GROUPS: [(&str, &[(&str, Page)]); 5] = [
    (
        "Overview",
        &[
            ("Overview", Page::Overview),
            ("Reports", Page::Reports),
            ("Notifications", Page::Notifications),
            ("Meet the team", Page::Team),
        ],
    ),
    (
        "Time",
        &[
            ("Attendance", Page::List(ListKind::Attendance)),
            ("Shifts", Page::List(ListKind::Shifts)),
            ("Holidays", Page::List(ListKind::Holidays)),
            ("Biometric", Page::Biometric),
            ("Overtime", Page::List(ListKind::Overtime)),
            ("Lunch booking", Page::List(ListKind::LunchBookings)),
        ],
    ),
    (
        "Leave",
        &[
            ("Leave requests", Page::List(ListKind::LeaveRequests)),
            ("Leave types", Page::List(ListKind::LeaveTypes)),
        ],
    ),
    (
        "People",
        &[
            ("Documents", Page::List(ListKind::EmployeeDocuments)),
            ("Contracts", Page::List(ListKind::Contracts)),
            ("Self-service", Page::SelfService),
            ("Separation", Page::List(ListKind::Separations)),
        ],
    ),
    (
        "Payroll",
        &[
            ("Payroll", Page::Payroll),
            ("Salary structures", Page::List(ListKind::SalaryStructures)),
            ("Increments", Page::Increments),
            ("Loans", Page::List(ListKind::Loans)),
            ("Advances", Page::Advances),
            ("Tax & deductions", Page::TaxAndDeductions),
            ("Payslips", Page::Payslips),
        ],
    ),
];

/// What the self-service buttons do for the employee on show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelfAction {
    ApplyForLeave,
    RequestAdvance,
    RequestLoan,
    ViewPayslip,
    SubmitResignation,
}

impl SelfAction {
    /// The group and page of HR Admin the action opens.
    fn target(self) -> (usize, usize) {
        match self {
            Self::ApplyForLeave => (2, 0),
            Self::RequestAdvance => (4, 4),
            Self::RequestLoan => (4, 3),
            Self::ViewPayslip => (4, 6),
            Self::SubmitResignation => (3, 3),
        }
    }

    /// The field the form starts with, besides the employee.
    fn preset(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::RequestAdvance => Some(("Kind", "Advance")),
            Self::RequestLoan => Some(("Kind", "Loan")),
            Self::SubmitResignation => Some(("Type", "Resignation")),
            _ => None,
        }
    }
}

/// The Notifications compose form (artifact `nf`).
#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
    pub title: String,
    pub msg: Editor,
    pub kind: String,
    pub prio: String,
    pub date: String,
    pub app: bool,
    pub email: bool,
    pub sms: bool,
    pub depts: Vec<String>,
    pub emps: Vec<String>,
}

impl Default for Notice {
    fn default() -> Self {
        Self {
            title: String::new(),
            msg: Editor::default(),
            kind: "Info".into(),
            prio: "Normal".into(),
            date: String::new(),
            app: true,
            email: false,
            sms: false,
            depts: Vec::new(),
            emps: Vec::new(),
        }
    }
}

impl Notice {
    /// The draft record to save, or what is wrong with the form (the
    /// artifact's four checks, in its order, then the date).
    pub fn to_record(&self, company_id: i64) -> Result<MasterRecord, &'static str> {
        let targets = self.depts.len() + self.emps.len();
        if self.title.trim().is_empty() {
            return Err("Enter a title.");
        }
        if self.msg.text().trim().is_empty() {
            return Err("Write a message.");
        }
        if targets == 0 {
            return Err("Choose at least one department or employee.");
        }
        if !(self.app || self.email || self.sms) {
            return Err("Choose at least one channel.");
        }
        if !self.date.trim().is_empty() && chrono::NaiveDate::parse_from_str(self.date.trim(), "%Y-%m-%d").is_err() {
            return Err("Enter the send date as YYYY-MM-DD.");
        }
        let channels: Vec<&str> = [(self.app, "In-app"), (self.email, "Email"), (self.sms, "SMS")]
            .into_iter()
            .filter_map(|(on, name)| on.then_some(name))
            .collect();
        let mut record = MasterRecord::new(company_id, ListKind::Notifications);
        record.name = self.title.trim().to_string();
        record.values = vec![
            format!("{targets} target(s)"),
            channels.join("/"),
            self.msg.text().trim().to_string(),
            "Draft".into(),
            self.kind.clone(),
            self.prio.clone(),
            self.date.trim().to_string(),
        ];
        Ok(record)
    }
}

/// The Mark attendance dialog (artifact `attDlg`).
#[derive(Debug, Clone, PartialEq)]
pub struct AttDialog {
    pub employee: String,
    /// Whether the employee can be chosen (Add Attendance from the page).
    pub pick_employee: bool,
    pub from: String,
    pub to: String,
    pub status: String,
    pub in_time: String,
    pub out_time: String,
    pub note: String,
    pub errors: Vec<String>,
}

/// The ids of the date fields of the page on show (one calendar open at a
/// time): Reports From and To, the Notifications send date, the Increments
/// date, the attendance dialog's From and To.
pub const DATE_REPORT_FROM: usize = 0;
pub const DATE_REPORT_TO: usize = 1;
pub const DATE_NOTICE: usize = 2;
pub const DATE_INCREMENT: usize = 3;
pub const DATE_ATT_FROM: usize = 4;
pub const DATE_ATT_TO: usize = 5;
pub const DATE_MONTH: usize = 6;

/// The Reports filter: a month (blank for all), a date range that replaces
/// it, and a department.
#[derive(Debug, Clone, Default)]
pub struct ReportFilter {
    pub month: String,
    pub from: String,
    pub to: String,
    pub department: String,
}

/// The payslip lines that depend on the employee and month: shown when the
/// template's matching switch is on.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SlipInfo {
    pub company: String,
    pub attendance: String,
    pub loan: String,
    pub leave: String,
    pub structure: String,
}

/// The six check boxes of the payslip template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TplFlag {
    Company,
    Attendance,
    Loan,
    Leave,
    Structure,
    Signature,
}

#[derive(Debug, Clone)]
pub struct State {
    pub group: usize,
    pub page: usize,
    pub list: master_list_view::State,
    pub workflow: workflow_view::State,
    /// The second list on "Tax & deductions": 0 slabs, 1 deduction rules.
    pub sub: usize,
    pub report: usize,
    pub month: String,
    /// The HR report on show, rebuilt whenever its choice changes.
    pub report_table: Option<ReportTable>,
    pub punch_text: Editor,
    /// The device the punch log comes from (a name from the Biometric list).
    pub punch_device: String,
    pub departments: Vec<MasterRecord>,
    /// The attendance records the Overview counts the month's marks from.
    pub attendance: Vec<MasterRecord>,
    /// Attendance tab: the status filter (blank is all), the search, and the
    /// employee whose days are open in the editor.
    pub att_status: String,
    pub att_query: String,
    pub att_employee: Option<String>,
    /// The editor's status filter ("All" or a status) and the Mark attendance dialog.
    pub att_filter: String,
    pub att_dlg: Option<AttDialog>,
    /// The calendar open on the page, if any.
    pub picker: datepicker::State,
    /// Reports filter: from and to dates, and the department (blank is all).
    pub rep_from: String,
    pub rep_to: String,
    pub rep_dept: String,
    /// Notifications: the form, what is wrong with it, and 0 Active / 1 Archived of the team.
    pub nf: Notice,
    pub nf_error: Option<String>,
    pub team_tab: usize,
    pub team: Vec<Document>,
    pub payrolls: Vec<Document>,
    pub payslip: Option<usize>,
    /// The payslip template (Payslips page, saved on every change) and the
    /// employee-specific lines it can show for the payslip on view.
    pub template: PayslipTemplate,
    pub slip_info: SlipInfo,
    /// Biometric: the newest stored punches. Payroll: the month's run.
    pub punches: Vec<Punch>,
    pub run: PayrollRun,
    /// Set by Preview in the attendance editor: the employee number whose
    /// profile the app should open (the shell takes it).
    pub open_profile: Option<String>,
    pub employee: Option<String>,
    /// Self-service: the chosen employee's own data and the month shown.
    pub portal: Option<Portal>,
    pub ss_month: String,
    /// Increments: active rules, the chosen one, the date, who qualifies,
    /// why it cannot be applied, the awaiting-confirmation flag, the history.
    pub inc_rules: Vec<MasterRecord>,
    pub inc_rule: Option<usize>,
    pub inc_date: String,
    pub eligible: Vec<EligibleIncrement>,
    pub inc_block: Option<&'static str>,
    pub inc_confirm: bool,
    pub inc_runs: Vec<MasterRecord>,
    pub auto_post: bool,
    pub message: Option<String>,
    pub error: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            group: 0,
            page: 0,
            list: master_list_view::State::default(),
            workflow: workflow_view::State::default(),
            sub: 0,
            report: 0,
            month: chrono::Local::now().format("%Y-%m").to_string(),
            report_table: None,
            punch_text: Editor::default(),
            punch_device: String::new(),
            departments: Vec::new(),
            attendance: Vec::new(),
            att_status: String::new(),
            att_query: String::new(),
            att_employee: None,
            att_filter: "All".into(),
            att_dlg: None,
            picker: datepicker::State::default(),
            rep_from: String::new(),
            rep_to: String::new(),
            rep_dept: String::new(),
            nf: Notice::default(),
            nf_error: None,
            team_tab: 0,
            team: Vec::new(),
            payrolls: Vec::new(),
            payslip: None,
            template: PayslipTemplate::default(),
            slip_info: SlipInfo::default(),
            punches: Vec::new(),
            run: PayrollRun::new(""),
            open_profile: None,
            employee: None,
            portal: None,
            ss_month: chrono::Local::now().format("%Y-%m").to_string(),
            inc_rules: Vec::new(),
            inc_rule: None,
            inc_date: chrono::Local::now().format("%Y-%m-%d").to_string(),
            eligible: Vec::new(),
            inc_block: None,
            inc_confirm: false,
            inc_runs: Vec::new(),
            auto_post: false,
            message: None,
            error: None,
        }
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Group(usize),
    Page(usize),
    Sub(usize),
    List(master_list_view::Message),
    Workflow(workflow_view::Message),
    Report(usize),
    Month(String),
    MonthShift(i32),
    MonthToday,
    AttStatus(String),
    AttQuery(String),
    AttOpen(String),
    AttClose,
    /// The editor's previous (-1) or next (1) employee.
    AttEmployee(i32),
    AttFilter(String),
    DlgEmployee(String),
    DlgStatus(String),
    DlgIn(String),
    DlgOut(String),
    DlgNote(String),
    DlgSave,
    DlgCancel,
    /// Opens or closes the calendar of a date field (see the `DATE_` ids).
    Picker(usize),
    PickerShift(i32),
    Pick(usize, Option<chrono::NaiveDate>),
    /// Add Attendance, for the employee when one is given.
    AttAdd(Option<String>),
    /// Edit one day (its date) of the employee in the editor.
    AttEdit(String),
    RepFrom(String),
    RepTo(String),
    RepDept(String),
    ExportReport,
    NfTitle(String),
    NfMessage(iced::widget::text_editor::Action),
    NfKind(String),
    NfPrio(String),
    NfDate(String),
    /// 0 In-app, 1 Email, 2 SMS.
    NfChannel(usize),
    NfDept(String),
    NfEmployee(String),
    NfSave,
    TeamTab(usize),
    PunchText(iced::widget::text_editor::Action),
    PunchDevice(String),
    ImportPunches,
    Headcount(usize, i32),
    GeneratePayroll,
    ToggleAutoPost,
    Payslip(usize),
    TplTitle(String),
    TplLanguage(PayslipLanguage),
    TplHeader(String),
    TplFooter(String),
    TplFlag(TplFlag),
    SimulateSync,
    RunStep(RunAction),
    PreviewProfile(String),
    DownloadPayslip,
    Employee(String),
    SsMonth(String),
    CancelLeave(MasterRecord),
    /// A self-service button: opens the matching form for the viewed employee.
    SelfService(SelfAction),
    IncRule(usize),
    IncDate(String),
    IncAsk,
    IncCancel,
    IncApply,
    Noop,
}

pub fn current_page(state: &State) -> Page {
    let group = GROUPS[state.group.min(GROUPS.len() - 1)].1;
    group[state.page.min(group.len() - 1)].1
}

pub fn load(ctx: &Ctx) -> State {
    let mut state = State::default();
    open_page(&mut state, ctx);
    state
}

/// Loads whatever the current page needs.
fn open_page(state: &mut State, ctx: &Ctx) {
    state.picker.close();
    state.att_dlg = None;
    state.message = None;
    state.error = None;
    let service = HrService::new(ctx.db.clone());
    let docs = DocumentService::new(ctx.db.clone());
    state.auto_post = SettingsStore::new(ctx.db.clone()).payroll_auto_post(ctx.company_id);
    match current_page(state) {
        Page::List(list) => {
            state.list = master_list_view::load(ctx, list);
            if list == ListKind::Attendance {
                state.team = docs.list(ctx.company_id, Kind::Employee).unwrap_or_default();
            }
        }
        Page::Notifications => {
            state.list = master_list_view::load(ctx, ListKind::Notifications);
            state.departments = service.list(ctx.company_id, ListKind::Departments).unwrap_or_default();
            state.team = docs.list(ctx.company_id, Kind::Employee).unwrap_or_default();
        }
        Page::Advances => {
            state.list = master_list_view::load(ctx, ListKind::Loans);
            state.list.filter = Some(("Kind", "Advance"));
        }
        Page::Biometric => {
            state.list = master_list_view::load(ctx, ListKind::BiometricDevices);
            state.punches = HrAdminStore::new(ctx.db.clone()).recent_punches(ctx.company_id, PUNCHES_SHOWN);
        }
        Page::Increments => {
            state.list = master_list_view::load(ctx, ListKind::IncrementRules);
            state.inc_rules = service
                .list(ctx.company_id, ListKind::IncrementRules)
                .unwrap_or_default()
                .into_iter()
                .filter(|r| r.status != "Inactive")
                .collect();
            if state.inc_rule.is_none_or(|i| i >= state.inc_rules.len()) {
                state.inc_rule = (!state.inc_rules.is_empty()).then_some(0);
            }
            state.inc_runs = service.list(ctx.company_id, ListKind::IncrementRuns).unwrap_or_default();
            state.inc_confirm = false;
            refresh_eligible(state, ctx);
        }
        Page::TaxAndDeductions => {
            let list = if state.sub == 0 { ListKind::TaxSlabs } else { ListKind::DeductionRules };
            state.list = master_list_view::load(ctx, list);
        }
        Page::Overview => {
            state.departments = service.list(ctx.company_id, ListKind::Departments).unwrap_or_default();
            state.team = docs.list(ctx.company_id, Kind::Employee).unwrap_or_default();
            state.attendance = service.list(ctx.company_id, ListKind::Attendance).unwrap_or_default();
            state.payrolls = docs.list(ctx.company_id, Kind::Payroll).unwrap_or_default();
        }
        Page::Team => {
            state.team = docs.list(ctx.company_id, Kind::Employee).unwrap_or_default();
        }
        Page::SelfService => {
            state.team = docs.list(ctx.company_id, Kind::Employee).unwrap_or_default();
            if state.employee.is_none() {
                state.employee = state
                    .team
                    .iter()
                    .find(|e| e.status == "Active")
                    .map(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string());
            }
            refresh_portal(state, ctx);
        }
        Page::Payroll => {
            state.workflow = workflow_view::load(ctx, Kind::Payroll);
            refresh_run(state, ctx);
        }
        Page::Payslips => {
            state.payrolls = docs.list(ctx.company_id, Kind::Payroll).unwrap_or_default();
            state.payslip = (!state.payrolls.is_empty()).then_some(0);
            state.template = HrAdminStore::new(ctx.db.clone()).template(ctx.company_id);
            refresh_slip(state, ctx);
        }
        Page::Reports => {
            state.departments = service.list(ctx.company_id, ListKind::Departments).unwrap_or_default();
            rebuild_report(state, ctx);
        }
    }
}

/// Rebuilds who qualifies for the chosen rule on the chosen date.
fn refresh_eligible(state: &mut State, ctx: &Ctx) {
    let rule = state.inc_rule.and_then(|i| state.inc_rules.get(i));
    let date = chrono::NaiveDate::parse_from_str(&state.inc_date, "%Y-%m-%d").ok();
    let service = HrService::new(ctx.db.clone());
    state.eligible = match (rule, date) {
        (Some(rule), Some(date)) => service.eligible_increments(ctx.company_id, rule, date).unwrap_or_default(),
        _ => Vec::new(),
    };
    let today = chrono::Local::now().date_naive();
    state.inc_block = match date {
        None => Some("Enter the effective date as YYYY-MM-DD."),
        Some(date) => HrService::increment_block(rule, state.eligible.len(), date, today),
    };
}

/// Rebuilds the self-service data of the chosen employee and month.
fn refresh_portal(state: &mut State, ctx: &Ctx) {
    let employee = state.employee.as_ref().and_then(|name| {
        state
            .team
            .iter()
            .find(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim() == name)
    });
    state.portal = employee.and_then(|e| {
        HrService::new(ctx.db.clone()).portal(ctx.company_id, e, &state.ss_month).ok()
    });
}

/// Opens the page of a self-service button with the form ready: a new record
/// for the employee on show (and the kind the button names), or, for the
/// payslip, that employee's payslip for the month.
fn open_self_service_form(state: &mut State, action: SelfAction, ctx: &Ctx) {
    let Some(who) = state.employee.clone() else {
        return;
    };
    let (group, page) = action.target();
    state.group = group;
    state.page = page;
    open_page(state, ctx);
    if action == SelfAction::ViewPayslip {
        let mine = |p: &Document| p.get("Employee Name") == who;
        state.payslip = state
            .payrolls
            .iter()
            .position(|p| mine(p) && p.get("Period") == state.ss_month)
            .or_else(|| state.payrolls.iter().rposition(mine))
            .or(state.payslip);
        return;
    }
    let mut record = MasterRecord::new(ctx.company_id, state.list.list);
    record.name = who;
    if let Some((field, value)) = action.preset() {
        if let Some(i) = record.list.fields().iter().position(|f| *f == field) {
            if record.values.len() <= i {
                record.values.resize(i + 1, String::new());
            }
            record.values[i] = value.to_string();
        }
    }
    state.list.editing = Some(record);
    state.list.name_locked = true;
}

fn rebuild_report(state: &mut State, ctx: &Ctx) {
    let filter = ReportFilter {
        month: state.month.clone(),
        from: state.rep_from.clone(),
        to: state.rep_to.clone(),
        department: state.rep_dept.clone(),
    };
    state.report_table = Some(build_report(ctx, state.report, &filter));
}

pub fn headcount_field(record: &MasterRecord) -> i32 {
    record.values.first().and_then(|v| v.parse().ok()).unwrap_or(0)
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Group(group) => {
            state.group = group.min(GROUPS.len() - 1);
            state.page = 0;
            open_page(state, ctx);
        }
        Message::Page(page) => {
            state.page = page;
            open_page(state, ctx);
        }
        Message::Sub(sub) => {
            state.sub = sub;
            open_page(state, ctx);
        }
        Message::List(inner) => master_list_view::update(&mut state.list, inner, ctx),
        Message::Workflow(inner) => workflow_view::update(&mut state.workflow, inner, ctx),
        Message::Report(report) => {
            state.report = report;
            rebuild_report(state, ctx);
        }
        Message::Month(month) => {
            state.month = month;
            rebuild_report(state, ctx);
            refresh_run(state, ctx);
        }
        Message::MonthShift(delta) => {
            let first = chrono::NaiveDate::parse_from_str(&format!("{}-01", state.month), "%Y-%m-%d")
                .unwrap_or_else(|_| chrono::Local::now().date_naive());
            let shifted = if delta >= 0 {
                first.checked_add_months(chrono::Months::new(delta as u32))
            } else {
                first.checked_sub_months(chrono::Months::new(delta.unsigned_abs()))
            };
            state.month = shifted.unwrap_or(first).format("%Y-%m").to_string();
            rebuild_report(state, ctx);
        }
        Message::MonthToday => {
            state.month = chrono::Local::now().format("%Y-%m").to_string();
            rebuild_report(state, ctx);
            refresh_run(state, ctx);
        }
        Message::AttStatus(status) => state.att_status = if status == "All statuses" { String::new() } else { status },
        Message::AttQuery(query) => state.att_query = query,
        Message::AttOpen(name) => {
            state.att_employee = Some(name);
            state.att_filter = "All".into();
            state.picker.close();
        }
        Message::AttClose => {
            state.att_employee = None;
            state.att_dlg = None;
        }
        Message::AttEmployee(delta) => {
            let names = active_names(&state.team);
            let at = state.att_employee.as_ref().and_then(|n| names.iter().position(|x| x == n));
            if let Some(next) = at.and_then(|i| i.checked_add_signed(delta as isize)).and_then(|i| names.get(i)) {
                state.att_employee = Some(next.clone());
            }
        }
        Message::AttFilter(status) => state.att_filter = status,
        Message::AttAdd(who) => {
            let today = chrono::Local::now().format("%Y-%m-%d").to_string();
            state.picker.close();
            state.att_dlg = Some(AttDialog {
                pick_employee: who.is_none(),
                employee: who.or_else(|| active_names(&state.team).into_iter().next()).unwrap_or_default(),
                from: today.clone(),
                to: today,
                status: "Present".into(),
                in_time: "09:00".into(),
                out_time: "18:00".into(),
                note: String::new(),
                errors: Vec::new(),
            });
        }
        Message::AttEdit(date) => {
            let who = state.att_employee.clone().unwrap_or_default();
            let record = state.list.records.iter().find(|r| r.name == who && hr_pages::value(r, "Date") == date);
            let (status, in_time, out_time, note) = record.map_or(("Present", "", "", ""), |r| {
                (hr_pages::value(r, "Status"), hr_pages::value(r, "In time"), hr_pages::value(r, "Out time"), hr_pages::value(r, "Note"))
            });
            // The dialog offers four statuses: a late day is a present one.
            let status = if matches!(status, "Present" | "Absent" | "Leave" | "Half Day") { status } else { "Present" };
            let dialog = AttDialog {
                employee: who,
                pick_employee: false,
                from: date.clone(),
                to: date,
                status: status.into(),
                in_time: in_time.into(),
                out_time: out_time.into(),
                note: note.into(),
                errors: Vec::new(),
            };
            state.picker.close();
            state.att_dlg = Some(dialog);
        }
        Message::DlgEmployee(name) => {
            if let Some(d) = state.att_dlg.as_mut() {
                d.employee = name;
            }
        }
        Message::DlgStatus(status) => {
            if let Some(d) = state.att_dlg.as_mut() {
                d.status = status;
            }
        }
        Message::DlgIn(v) => {
            if let Some(d) = state.att_dlg.as_mut() {
                d.in_time = v;
            }
        }
        Message::DlgOut(v) => {
            if let Some(d) = state.att_dlg.as_mut() {
                d.out_time = v;
            }
        }
        Message::DlgNote(v) => {
            if let Some(d) = state.att_dlg.as_mut() {
                d.note = v;
            }
        }
        Message::DlgCancel => {
            state.att_dlg = None;
            state.picker.close();
        }
        Message::DlgSave => {
            let Some(d) = state.att_dlg.clone() else {
                return;
            };
            let today = chrono::Local::now().date_naive();
            match HrService::new(ctx.db.clone()).mark_attendance_range(ctx.company_id, &d.employee, &d.from, &d.to, today, &d.status, &d.in_time, &d.out_time, &d.note) {
                Ok(days) => {
                    state.att_dlg = None;
                    state.picker.close();
                    open_page(state, ctx);
                    state.message = Some(if days == 0 {
                        "Only Sundays were selected. They were skipped.".to_string()
                    } else {
                        format!("Attendance saved for {days} day(s).")
                    });
                }
                Err(err) => {
                    let why = match err {
                        crate::backend::core::errors::AppError::Validation(why) => why,
                        other => other.to_string(),
                    };
                    if let Some(dialog) = state.att_dlg.as_mut() {
                        dialog.errors = vec![why];
                    }
                }
            }
        }
        Message::Picker(which) => {
            let current = date_text(state, which);
            state.picker.toggle(which, &current);
        }
        Message::PickerShift(delta) => state.picker.shift(delta),
        Message::Pick(which, date) => {
            let value = datepicker::text_of(date);
            state.picker.close();
            match which {
                DATE_REPORT_FROM => {
                    state.rep_from = value;
                    rebuild_report(state, ctx);
                }
                DATE_REPORT_TO => {
                    state.rep_to = value;
                    rebuild_report(state, ctx);
                }
                DATE_MONTH => {
                    state.month = date.map(|d| d.format("%Y-%m").to_string()).unwrap_or_default();
                    rebuild_report(state, ctx);
                    refresh_run(state, ctx);
                }
                DATE_NOTICE => state.nf.date = value,
                DATE_INCREMENT => {
                    state.inc_date = value;
                    state.inc_confirm = false;
                    refresh_eligible(state, ctx);
                }
                DATE_ATT_FROM | DATE_ATT_TO => {
                    if let Some(d) = state.att_dlg.as_mut() {
                        if which == DATE_ATT_FROM {
                            d.from = value;
                        } else {
                            d.to = value;
                        }
                    }
                }
                _ => {}
            }
        }
        Message::RepFrom(text) => {
            state.rep_from = text;
            rebuild_report(state, ctx);
        }
        Message::RepTo(text) => {
            state.rep_to = text;
            rebuild_report(state, ctx);
        }
        Message::RepDept(text) => {
            state.rep_dept = text;
            rebuild_report(state, ctx);
        }
        Message::ExportReport => {
            let Some(table) = state.report_table.as_ref() else {
                return;
            };
            let headers: Vec<&str> = table.columns.clone();
            let mut rows = table.rows.clone();
            rows.extend(table.totals.clone());
            let path = ctx.export_path(&format!("{}.csv", table.title.replace(' ', "_")));
            match std::fs::write(&path, crate::database::exports::csv::export_csv(&headers, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} row(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::NfTitle(text) => state.nf.title = text,
        Message::NfMessage(action) => state.nf.msg.perform(action),
        Message::NfKind(text) => state.nf.kind = text,
        Message::NfPrio(text) => state.nf.prio = text,
        Message::NfDate(text) => state.nf.date = text,
        Message::NfChannel(which) => match which {
            0 => state.nf.app = !state.nf.app,
            1 => state.nf.email = !state.nf.email,
            _ => state.nf.sms = !state.nf.sms,
        },
        Message::NfDept(name) => match state.nf.depts.iter().position(|d| *d == name) {
            Some(i) => {
                state.nf.depts.remove(i);
            }
            None => state.nf.depts.push(name),
        },
        Message::NfEmployee(name) => {
            if name != "Select employee..." && !state.nf.emps.contains(&name) {
                state.nf.emps.push(name);
            }
        }
        Message::NfSave => match state.nf.to_record(ctx.company_id) {
            Err(why) => state.nf_error = Some(why.to_string()),
            Ok(record) => match MasterListRepository::new(ctx.db.clone()).save(&record) {
                Ok(_) => {
                    state.nf = Notice::default();
                    state.nf_error = None;
                    state.list = master_list_view::load(ctx, ListKind::Notifications);
                    state.message = Some("Saved as draft.".into());
                }
                Err(err) => state.nf_error = Some(err.to_string()),
            },
        },
        Message::TeamTab(tab) => state.team_tab = tab,
        Message::PunchText(action) => state.punch_text.perform(action),
        Message::PunchDevice(name) => state.punch_device = name,
        Message::ImportPunches => {
            let device = chosen_device(state);
            let result = HrService::new(ctx.db.clone()).sync_punches(ctx.company_id, &device, &state.punch_text.text());
            if result.is_ok() {
                state.punch_text = Editor::default();
            }
            report_sync(state, ctx, result);
        }
        Message::SimulateSync => {
            let device = chosen_device(state);
            let result = HrService::new(ctx.db.clone()).simulate_sync(ctx.company_id, &device, chrono::Local::now().date_naive());
            report_sync(state, ctx, result);
        }
        Message::RunStep(action) => {
            let month_ok = chrono::NaiveDate::parse_from_str(&format!("{}-01", state.month), "%Y-%m-%d").is_ok();
            if !month_ok {
                state.error = Some("Enter the month as YYYY-MM.".into());
                return;
            }
            let who = "Admin";
            match HrAdminStore::new(ctx.db.clone()).step(ctx.company_id, &state.month, action, who, chrono::Local::now().date_naive()) {
                Ok(run) => {
                    state.message = Some(format!("Payroll for {} is now {}.", run.month, run.status));
                    state.error = None;
                    state.run = run;
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::PreviewProfile(name) => {
            state.open_profile = state
                .team
                .iter()
                .find(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim() == name)
                .map(|e| e.number.clone());
            state.att_employee = None;
            state.att_dlg = None;
        }
        Message::Headcount(index, delta) => {
            let Some(record) = state.departments.get(index).cloned() else {
                return;
            };
            let mut next = record.clone();
            let value = (headcount_field(&record) + delta).max(0);
            next.values = vec![value.to_string()];
            match MasterListRepository::new(ctx.db.clone()).save(&next) {
                Ok(_) => open_page(state, ctx),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::GeneratePayroll => {
            let docs = DocumentService::new(ctx.db.clone());
            let period = chrono::Utc::now().format("%Y-%m").to_string();
            let ids: Vec<i64> = docs
                .list(ctx.company_id, Kind::Employee)
                .unwrap_or_default()
                .iter()
                .filter_map(|e| e.id)
                .collect();
            match docs.generate_payroll(ctx.company_id, &period, &ids) {
                Ok((created, skipped)) => {
                    state.message = Some(format!(
                        "Payroll for {period}: {created} created, {skipped} already existed."
                    ));
                    state.error = None;
                    state.workflow = workflow_view::load(ctx, Kind::Payroll);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::ToggleAutoPost => {
            let next = if state.auto_post { "No" } else { "Yes" };
            match SettingsStore::new(ctx.db.clone()).set(ctx.company_id, PAYROLL_AUTO_POST, next) {
                Ok(()) => state.auto_post = !state.auto_post,
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Payslip(index) => {
            state.payslip = Some(index);
            refresh_slip(state, ctx);
        }
        Message::TplTitle(v) => edit_template(state, ctx, |t| t.title = v),
        Message::TplLanguage(l) => edit_template(state, ctx, |t| t.language = if l == PayslipLanguage::RomanUrdu { "ur".into() } else { "en".into() }),
        Message::TplHeader(v) => edit_template(state, ctx, |t| t.header = v),
        Message::TplFooter(v) => edit_template(state, ctx, |t| t.footer = v),
        Message::TplFlag(flag) => edit_template(state, ctx, |t| {
            let f = match flag {
                TplFlag::Company => &mut t.company,
                TplFlag::Attendance => &mut t.attendance,
                TplFlag::Loan => &mut t.loan,
                TplFlag::Leave => &mut t.leave,
                TplFlag::Structure => &mut t.structure,
                TplFlag::Signature => &mut t.signature,
            };
            *f = !*f;
        }),
        Message::DownloadPayslip => {
            let Some(payroll) = state.payslip.and_then(|i| state.payrolls.get(i)) else {
                return;
            };
            let (title, lines) = payslip_lines_with(payroll, &state.template, &state.slip_info);
            let file = format!(
                "payslip-{}-{}.pdf",
                payroll.get("Employee Name").replace(' ', "_"),
                payroll.get("Period")
            );
            let path = ctx.export_path(&file);
            match std::fs::write(&path, pdf::text_pdf(&title, &lines)) {
                Ok(()) => state.message = Some(format!("Saved {}", path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Employee(name) => {
            state.employee = Some(name);
            refresh_portal(state, ctx);
        }
        Message::SsMonth(month) => {
            state.ss_month = month;
            refresh_portal(state, ctx);
        }
        Message::CancelLeave(record) => {
            let who = state.employee.clone().unwrap_or_default();
            let today = chrono::Local::now().date_naive();
            match HrService::new(ctx.db.clone()).act(ctx.company_id, &who, today, &record, crate::backend::services::hr_service::CANCEL, "") {
                Ok(_) => {
                    state.message = Some("Leave request cancelled.".into());
                    state.error = None;
                }
                Err(err) => state.error = Some(err.to_string()),
            }
            refresh_portal(state, ctx);
        }
        Message::SelfService(action) => open_self_service_form(state, action, ctx),
        Message::IncRule(index) => {
            state.inc_rule = Some(index);
            state.inc_confirm = false;
            refresh_eligible(state, ctx);
        }
        Message::IncDate(date) => {
            state.inc_date = date;
            state.inc_confirm = false;
            refresh_eligible(state, ctx);
        }
        Message::IncAsk => state.inc_confirm = state.inc_block.is_none(),
        Message::IncCancel => state.inc_confirm = false,
        Message::IncApply => {
            state.inc_confirm = false;
            let rule = state.inc_rule.and_then(|i| state.inc_rules.get(i)).cloned();
            let date = chrono::NaiveDate::parse_from_str(&state.inc_date, "%Y-%m-%d");
            if let (Some(rule), Ok(date)) = (rule, date) {
                let today = chrono::Local::now().date_naive();
                match HrService::new(ctx.db.clone()).apply_increments(ctx.company_id, today, &rule, date) {
                    Ok(run) => {
                        state.message = Some(format!(
                            "Increment applied to {} employee(s).",
                            run.values.get(2).map_or("0", String::as_str)
                        ));
                        state.error = None;
                    }
                    Err(err) => state.error = Some(err.to_string()),
                }
                let (message, error) = (state.message.take(), state.error.take());
                open_page(state, ctx);
                state.message = message;
                state.error = error;
            }
        }
        Message::Noop => {}
    }
}

/// The names of the active employees, in the team's order.
fn active_names(team: &[Document]) -> Vec<String> {
    team.iter().filter(|e| e.status == "Active").map(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string()).collect()
}

/// The text of the date field `which`.
fn date_text(state: &State, which: usize) -> String {
    match which {
        DATE_REPORT_FROM => state.rep_from.clone(),
        DATE_REPORT_TO => state.rep_to.clone(),
        DATE_NOTICE => state.nf.date.clone(),
        DATE_INCREMENT => state.inc_date.clone(),
        DATE_ATT_FROM => state.att_dlg.as_ref().map(|d| d.from.clone()).unwrap_or_default(),
        DATE_ATT_TO => state.att_dlg.as_ref().map(|d| d.to.clone()).unwrap_or_default(),
        DATE_MONTH => format!("{}-01", state.month),
        _ => String::new(),
    }
}

fn money(text: &str) -> String {
    format!("{:.2}", text.trim().parse::<Decimal>().unwrap_or_default().round_dp(2))
}

/// How many punches Recent punches lists (the artifact shows 200).
const PUNCHES_SHOWN: usize = 200;

/// The device the Import punches card is set to: the picked one, else the first.
fn chosen_device(state: &State) -> String {
    if state.punch_device.is_empty() {
        state.list.records.first().map(|r| r.name.clone()).unwrap_or_default()
    } else {
        state.punch_device.clone()
    }
}

/// Shows what an import or simulated sync did and reloads the punch table.
fn report_sync(state: &mut State, ctx: &Ctx, result: crate::backend::core::errors::AppResult<(usize, usize, usize, Vec<String>)>) {
    match result {
        Ok((_, created, skipped, problems)) => {
            state.message = Some(format!("{created} attendance day(s) updated; {skipped} already had attendance."));
            state.error = (!problems.is_empty()).then(|| format!("{} punch(es) have an unknown code.", problems.len()));
        }
        Err(err) => state.error = Some(err.to_string()),
    }
    state.punches = HrAdminStore::new(ctx.db.clone()).recent_punches(ctx.company_id, PUNCHES_SHOWN);
}

/// Loads the payroll run of the month on show.
fn refresh_run(state: &mut State, ctx: &Ctx) {
    state.run = HrAdminStore::new(ctx.db.clone()).run(ctx.company_id, &state.month);
}

/// Changes the payslip template and saves it.
fn edit_template(state: &mut State, ctx: &Ctx, change: impl FnOnce(&mut PayslipTemplate)) {
    change(&mut state.template);
    if let Err(err) = HrAdminStore::new(ctx.db.clone()).save_template(ctx.company_id, &state.template) {
        state.error = Some(err.to_string());
    }
}

/// Fills the employee-specific payslip lines for the payslip on view.
fn refresh_slip(state: &mut State, ctx: &Ctx) {
    state.slip_info = SlipInfo::default();
    let Some(payroll) = state.payslip.and_then(|i| state.payrolls.get(i)) else {
        return;
    };
    state.slip_info.company = ctx
        .db
        .with_connection(|c| Ok(c.query_row("SELECT name FROM companies WHERE id=?1", [ctx.company_id], |r| r.get::<_, String>(0)).unwrap_or_default()))
        .unwrap_or_default();
    let (name, period) = (payroll.get("Employee Name").to_string(), payroll.get("Period").to_string());
    let employees = DocumentService::new(ctx.db.clone()).list(ctx.company_id, Kind::Employee).unwrap_or_default();
    let Some(employee) = employees.iter().find(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim() == name) else {
        return;
    };
    if let Ok(portal) = HrService::new(ctx.db.clone()).portal(ctx.company_id, employee, &period) {
        let days: Vec<String> = portal.attendance.iter().filter(|(_, n)| *n > 0).map(|(s, n)| format!("{s} {n}")).collect();
        state.slip_info.attendance = if days.is_empty() { "—".into() } else { days.join(", ") };
        state.slip_info.loan = money(&portal.loan_balance.to_string());
        state.slip_info.leave = portal.leave.first().map(|b| format!("Leave balance ({}): {} day(s)", b.leave_type, b.balance.normalize())).unwrap_or_default();
    }
}

/// The payslip as a title and text lines in the chosen label set.
pub fn payslip_lines(payroll: &Document, language: PayslipLanguage) -> (String, Vec<String>) {
    let template = PayslipTemplate {
        title: String::new(),
        language: if language == PayslipLanguage::RomanUrdu { "ur".into() } else { "en".into() },
        header: String::new(),
        footer: String::new(),
        company: false,
        attendance: false,
        loan: false,
        leave: false,
        structure: false,
        signature: true,
    };
    payslip_lines_with(payroll, &template, &SlipInfo::default())
}

/// The payslip as the template shapes it: title, company name and header
/// line on top, the optional summary lines, footer and signature lines.
pub fn payslip_lines_with(payroll: &Document, t: &PayslipTemplate, info: &SlipInfo) -> (String, Vec<String>) {
    let language = if t.language == "ur" { PayslipLanguage::RomanUrdu } else { PayslipLanguage::English };
    let l: PayslipLabels = language.labels();
    let allowances: Decimal = [
        "House Allowance",
        "Transport Allowance",
        "Mobile Allowance",
        "Medical Allowance",
        "Fuel Allowance",
        "KPI Allowance",
    ]
    .iter()
    .map(|f| payroll.get(f).parse::<Decimal>().unwrap_or_default())
    .sum();
    let mut lines: Vec<String> = Vec::new();
    if t.company && !info.company.is_empty() {
        lines.push(info.company.clone());
    }
    if !t.header.trim().is_empty() {
        lines.push(t.header.trim().to_string());
    }
    lines.extend([
        format!("{}: {}", l.employee, payroll.get("Employee Name")),
        format!("{}: {}", l.month, payroll.get("Period")),
    ]);
    if t.attendance && !info.attendance.is_empty() {
        lines.push(format!("Attendance: {}", info.attendance));
    }
    if t.loan && !info.loan.is_empty() {
        lines.push(format!("Loan balance: {}", info.loan));
    }
    if t.leave && !info.leave.is_empty() {
        lines.push(info.leave.clone());
    }
    if t.structure && !info.structure.is_empty() {
        lines.push(format!("Salary structure: {}", info.structure));
    }
    lines.extend([
        String::new(),
        l.earnings.to_string(),
        format!("  {:<22}{:>12}", l.basic, money(payroll.get("Basic Salary"))),
        format!("  {:<22}{:>12}", l.allowances, money(&allowances.to_string())),
        format!("  {:<22}{:>12}", l.overtime, money(payroll.get("Overtime Pay"))),
        format!("  {:<22}{:>12}", l.gross, money(payroll.get("Gross Salary"))),
        String::new(),
        l.deductions.to_string(),
        format!("  {:<22}{:>12}", l.tax, money(payroll.get("Tax Deduction"))),
        format!("  {:<22}{:>12}", l.deductions, money(payroll.get("Total Deductions"))),
        String::new(),
        format!("{:<24}{:>12}", l.net, money(payroll.get("Net Pay"))),
    ]);
    if t.signature {
        lines.push(String::new());
        lines.push(format!("{}: ______________________", l.signature));
    }
    if !t.footer.trim().is_empty() {
        lines.push(String::new());
        lines.push(t.footer.trim().to_string());
    }
    let title = if t.title.trim().is_empty() { l.title.to_string() } else { t.title.trim().to_string() };
    (title, lines)
}

/// Whether a record's date (`YYYY-MM-DD` or a `YYYY-MM` month) falls in the
/// filter's range; the range ends are cut to the date's length first.
fn in_range(date: &str, from: &str, to: &str) -> bool {
    let cut = |bound: &'static str, text: &str| text.get(..date.len().min(text.len())).map(str::to_string).unwrap_or_default() + bound;
    (from.is_empty() || date >= cut("", from).as_str()) && (to.is_empty() || date <= cut("", to).as_str())
}

/// The HR report for the current selection. A from/to range replaces the
/// month; the department keeps only that department's people.
pub fn build_report(ctx: &Ctx, index: usize, filter: &ReportFilter) -> ReportTable {
    let service = HrService::new(ctx.db.clone());
    let docs = DocumentService::new(ctx.db.clone());
    let team = docs.list(ctx.company_id, Kind::Employee).unwrap_or_default();
    let department_of = |name: &str| {
        team.iter()
            .find(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim() == name)
            .map(|e| e.get("Department").to_string())
            .unwrap_or_default()
    };
    let (from, to) = (filter.from.trim(), filter.to.trim());
    let ranged = !from.is_empty() || !to.is_empty();
    let month = if ranged { "" } else { filter.month.trim() };
    let wanted = |name: &str| filter.department.is_empty() || department_of(name) == filter.department;
    let records = |list: ListKind| -> Vec<MasterRecord> {
        service
            .list(ctx.company_id, list)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| wanted(&r.name))
            .filter(|r| {
                let date = ["Date", "From", "Month"]
                    .iter()
                    .filter_map(|f| list.fields().iter().position(|x| x == f).and_then(|i| r.values.get(i)))
                    .find(|v| !v.is_empty());
                !ranged || date.is_some_and(|d| in_range(d, from, to))
            })
            .collect()
    };
    let payrolls = || -> Vec<Document> {
        docs.list(ctx.company_id, Kind::Payroll)
            .unwrap_or_default()
            .into_iter()
            .filter(|p| wanted(p.get("Employee Name")))
            .filter(|p| !ranged || in_range(p.get("Period"), from, to))
            .collect()
    };
    match hr_reports::HR_REPORTS[index.min(hr_reports::HR_REPORTS.len() - 1)] {
        "Employee" => hr_reports::employee(&team, &filter.department),
        "Attendance" => hr_reports::attendance(&records(ListKind::Attendance), month),
        "Late Arrivals" => hr_reports::late_arrivals(&records(ListKind::Attendance), month),
        "Absence" => hr_reports::absence(&records(ListKind::Attendance), month),
        "Leave" => hr_reports::leave(&records(ListKind::LeaveRequests), month),
        "Payroll Summary" => hr_reports::payroll_summary(&payrolls(), month),
        "Salary Register" => hr_reports::salary_register(&payrolls(), month),
        "Overtime" => hr_reports::overtime(&records(ListKind::Overtime), month),
        _ => hr_reports::deduction(&payrolls(), month),
    }
}

// ---------------------------------------------------------------- view --

/// The title and the two segmented controls (artifact `hrNav`): the group
/// over the pages of the group.
fn rows_of_tabs<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let groups: Vec<(String, Option<usize>)> =
        GROUPS.iter().map(|(g, _)| (g.to_string(), None)).collect();
    let group = state.group.min(GROUPS.len() - 1);
    let pages: Vec<(String, Option<usize>)> = GROUPS[group]
        .1
        .iter()
        .map(|(p, _)| (p.to_string(), None))
        .collect();
    container(
        column![
            list_page::title_block(
                theme,
                "HR Admin",
                "Attendance, payroll runs, reports, notifications and lunch booking."
            ),
            column![
                tabs::segmented(theme, &groups, group, Message::Group),
                tabs::segmented(theme, &pages, state.page, Message::Page),
            ]
            .spacing(spacing::SPACE_16)
            .align_x(Alignment::Start),
        ]
        .spacing(0)
        .align_x(Alignment::Start),
    )
    .padding(iced::Padding {
        top: 0.0,
        right: spacing::page_gutter(),
        bottom: spacing::SPACE_16,
        left: spacing::page_gutter(),
    })
    .into()
}

fn banner<'a>(state: &'a State, theme: Theme) -> Element<'a, Message> {
    let mut notes = column![].spacing(spacing::SPACE_6);
    if let Some(message) = &state.message {
        notes = notes.push(text(message.clone()).color(theme.positive_front()));
    }
    if let Some(error) = &state.error {
        notes = notes.push(text(error.clone()).color(theme.negative_front()));
    }
    container(notes)
        .padding([0.0, spacing::LG])
        .width(Length::Fill)
        .into()
}

/// The Add/Edit dialog of the list pages, when one is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    match current_page(state) {
        Page::Overview | Page::Reports | Page::Team | Page::Notifications | Page::Payroll | Page::Payslips => None,
        Page::List(ListKind::Attendance) => hr_pages::attendance_overlay(state, theme),
        _ => master_list_view::overlay(&state.list, theme).map(|e| e.map(Message::List)),
    }
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let body: Element<'_, Message> = match current_page(state) {
        Page::Overview => hr_pages::overview(state, theme),
        Page::Reports => hr_pages::reports(state, theme),
        Page::Notifications => hr_pages::notifications(state, theme),
        Page::Team => hr_pages::team(state, theme),
        Page::List(ListKind::Attendance) => hr_pages::attendance(state, theme),
        Page::List(_) | Page::Advances => {
            master_list_view::view_embedded(&state.list, theme).map(Message::List)
        }
        Page::Biometric => biometric(state, theme),
        Page::SelfService => portal_view::self_service(state, theme),
        Page::Increments => portal_view::increments(state, theme),
        Page::Payroll => payroll(state, theme),
        Page::TaxAndDeductions => {
            let strip = tabs::text_strip(
                theme,
                &[("Tax slabs".to_string(), None), ("Deduction rules".to_string(), None)],
                state.sub,
                Message::Sub,
            );
            column![
                container(strip).padding([0.0, spacing::LG]),
                master_list_view::view_embedded(&state.list, theme).map(Message::List)
            ]
            .into()
        }
        Page::Payslips => payslips(state, theme),
    };
    column![rows_of_tabs(state, theme), banner(state, theme), body].into()
}

fn biometric(state: &State, theme: Theme) -> Element<'_, Message> {
    let devices: Vec<String> = state.list.records.iter().map(|r| r.name.clone()).collect();
    let device = if state.punch_device.is_empty() { devices.first().cloned().unwrap_or_default() } else { state.punch_device.clone() };
    let punch_log = iced::widget::text_editor(state.punch_text.content())
        .on_action(Message::PunchText)
        .style(inputs::text_edit(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .height(Length::Fixed(spacing::grown(spacing::TEXT_AREA_HEIGHT)));
    let importer = card_blocks::grid(
        vec![
            (1, card_blocks::field(theme, "Device", dropdown::form_select(theme, devices, Some(device), Message::PunchDevice).into(), 1)),
            (2, card_blocks::field(theme, "Punch log", punch_log.into(), 1)),
        ],
        3,
    );
    let note = container(
        text("This app cannot reach a physical device by itself. Export the punch log from your device software as CSV (employee code, date and time) and paste it below. Each employee code is the number in the employee ID (EMP-003 is code 3) unless set otherwise. The first punch of a day is the in-time and the last punch is the out-time.")
            .size(typography::label())
            .color(theme.text_primary()),
    )
    .padding(spacing::SPACE_16)
    .width(Length::Fill)
    .style(panels::card(theme, states::RADIUS_LG));
    let gutter = iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: 0.0, left: spacing::page_gutter() };
    scrollable(column![
        container(note).padding(gutter),
        master_list_view::view_inline(&state.list, theme).map(Message::List),
        container(card_blocks::card(theme, "Import punches", "One punch per line: code, YYYY-MM-DD HH:MM. Example: 3, 2026-11-25 08:57", importer)).padding(gutter),
        container(row![Space::with_width(Length::Fill), list_page::step_button(theme, "Import and update attendance", true, Some(Message::ImportPunches)), list_page::step_button(theme, "Simulate device sync (demo)", false, Some(Message::SimulateSync))].spacing(spacing::SPACE_8)).padding(gutter),
        container(punch_table(state, theme)).padding(gutter),
    ]
    .spacing(spacing::SPACE_16))
    .height(Length::Fill)
    .into()
}

/// `Recent punches`: the newest stored punches, with the result as a pill.
fn punch_table(state: &State, theme: Theme) -> Element<'_, Message> {
    use card_blocks::{Cell, Col};
    let cols = ["Time", "Device", "Code", "Employee", "Result"].iter().map(|label| Col::new(label, 1, false)).collect();
    let rows = state
        .punches
        .iter()
        .map(|p| {
            vec![
                Cell::Text(p.at.clone()),
                Cell::Text(p.device.clone()),
                Cell::Text(p.code.clone()),
                Cell::Text(if p.employee.is_empty() { "—".to_string() } else { p.employee.clone() }),
                Cell::Tag(p.result.clone(), if p.result == "Matched" { BadgeTone::Positive } else { BadgeTone::Warning }),
            ]
        })
        .collect();
    card_blocks::table(
        theme,
        card_blocks::Table { title: "Recent punches".into(), sub: String::new(), buttons: Vec::new(), cols, rows, foot: Vec::new(), empty: "No punches imported yet.".into() },
    )
}

fn payroll(state: &State, theme: Theme) -> Element<'_, Message> {
    let gutter = iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: 0.0, left: spacing::page_gutter() };
    let run = &state.run;
    let month = hr_pages::month_input(theme, state);
    let status = container(text(run.status.clone()).size(typography::form_input()).color(theme.text_primary()))
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .style(panels::card(theme, states::RADIUS_MD));
    let controls = card_blocks::grid(
        vec![
            (1, card_blocks::field(theme, "Month", month, 1)),
            (1, card_blocks::field(theme, "Run status", status.into(), 1)),
            (1, container(list_page::tool_button(theme, "Generate this month's payroll", Message::GeneratePayroll)).into()),
            (1, card_blocks::check_field(theme, "Post to accounts automatically when approved".into(), state.auto_post, Message::ToggleAutoPost)),
        ],
        4,
    );
    let card = card_blocks::card(
        theme,
        "Payroll run",
        "Paid days are working days (Monday to Saturday) minus absent days and half days. Leave is paid. Only approved bonus, overtime and deductions are included. Loan and advance instalments, tax and deduction rules are added automatically.",
        controls,
    );
    let (mut people, mut gross, mut net) = (0usize, Decimal::ZERO, Decimal::ZERO);
    for d in state.workflow.docs.iter().filter(|d| d.get("Period") == state.month) {
        people += 1;
        gross += d.get("Gross Salary").parse::<Decimal>().unwrap_or_default();
        net += d.get("Net Pay").parse::<Decimal>().unwrap_or_default();
    }
    let steps = row(RunAction::ALL.iter().map(|a| {
        let primary = matches!(a, RunAction::Submit | RunAction::Approve | RunAction::Pay);
        list_page::step_button(theme, a.label(), primary, run.can(*a).then_some(Message::RunStep(*a)))
    }))
    .spacing(spacing::SPACE_8);
    let acts = row![
        text(format!("{people} employees · Gross {} · Net {}", labels::currency("Rs", gross), labels::currency("Rs", net)))
            .size(typography::emphasis())
            .font(fonts::SEMIBOLD)
            .color(theme.text_primary()),
        Space::with_width(Length::Fill),
        steps,
    ]
    .align_y(Alignment::Center);
    let step_lines = vec![
        ("Step 1", "Submit for approval (HR)".to_string()),
        ("Step 2", format!("Approve (finance){}", if state.auto_post { " – posts automatically" } else { "" })),
        ("Step 3", if state.auto_post { "Posted to accounts" } else { "Post to accounts" }.to_string()),
        ("Step 4", "Mark as paid".to_string()),
    ];
    let history = run.history();
    let history_sub = if history.is_empty() { "Nothing has been posted yet." } else { "Each step is dated here." };
    let history_items: Vec<(&str, String)> = if history.is_empty() { vec![("Status", run.status.clone())] } else { history };
    let cards = row![
        container(card_blocks::kv_grid_card(theme, "Approval steps", &format!("Current status: {}", run.status), step_lines)).width(Length::FillPortion(1)),
        container(card_blocks::kv_grid_card(theme, "Run history", history_sub, history_items)).width(Length::FillPortion(1)),
    ]
    .spacing(spacing::SPACE_16)
    .align_y(Alignment::Start);
    if state.workflow.mode != workflow_view::Mode::List {
        return workflow_view::view(&state.workflow, theme).map(Message::Workflow);
    }
    scrollable(
        column![
            container(card).padding(gutter),
            container(acts).padding(gutter),
            container(cards).padding(gutter),
            workflow_view::view_inline(&state.workflow, theme).map(Message::Workflow),
        ]
        .spacing(spacing::SPACE_16),
    )
    .height(Length::Fill)
    .into()
}

fn payslips(state: &State, theme: Theme) -> Element<'_, Message> {
    if state.payrolls.is_empty() {
        return panels::page(
            theme,
            "Payslips",
            "Choose a payroll record to see its payslip.",
            panels::empty_state(theme, crate::frontend::components::icons::NAV_PAYROLL, "No payroll records yet", Some("Generate payroll first."), None),
        );
    }
    let options: Vec<String> = state.payrolls.iter().map(|p| format!("{} · {}", p.get("Employee Name"), p.get("Period"))).collect();
    let selected = state.payslip.and_then(|i| options.get(i).cloned());
    let for_pick = options.clone();
    let picker = dropdown::form_select(theme, options, selected, move |choice| Message::Payslip(for_pick.iter().position(|o| *o == choice).unwrap_or(0)));
    let t = &state.template;
    let languages: Vec<String> = [PayslipLanguage::English, PayslipLanguage::RomanUrdu].iter().map(|l| l.label().to_string()).collect();
    let language = dropdown::form_select(theme, languages, Some(if t.language == "ur" { PayslipLanguage::RomanUrdu } else { PayslipLanguage::English }.label().to_string()), |label| {
        Message::TplLanguage(if label == PayslipLanguage::RomanUrdu.label() { PayslipLanguage::RomanUrdu } else { PayslipLanguage::English })
    });
    let flag = |label: &str, on: bool, f: TplFlag| (1, card_blocks::check_field(theme, label.to_string(), on, Message::TplFlag(f)));
    let template = card_blocks::card(
        theme,
        "Payslip template",
        "Choose what appears on every payslip. The preview below updates at once.",
        card_blocks::grid(
            vec![
                (1, card_blocks::field(theme, "Title", hr_pages::input(theme, "", &t.title, Message::TplTitle), 1)),
                (1, card_blocks::field(theme, "Language", language.into(), 1)),
                (4, card_blocks::field(theme, "Header line (optional)", hr_pages::input(theme, "", &t.header, Message::TplHeader), 1)),
                (4, card_blocks::field(theme, "Footer text", hr_pages::input(theme, "", &t.footer, Message::TplFooter), 1)),
                flag("Show company name", t.company, TplFlag::Company),
                flag("Show attendance summary", t.attendance, TplFlag::Attendance),
                flag("Show loan balance", t.loan, TplFlag::Loan),
                flag("Show leave balance", t.leave, TplFlag::Leave),
                flag("Show salary structure name", t.structure, TplFlag::Structure),
                flag("Show signature lines", t.signature, TplFlag::Signature),
            ],
            4,
        ),
    );
    let preview = card_blocks::card(theme, "Preview", "", card_blocks::grid(vec![(1, card_blocks::field(theme, "Employee and month", picker.into(), 1))], 4));
    let mut page = column![template, preview].spacing(spacing::SPACE_16);
    if let Some(payroll) = state.payslip.and_then(|i| state.payrolls.get(i)) {
        let (title, lines) = payslip_lines_with(payroll, &state.template, &state.slip_info);
        page = page.push(
            row![
                text(format!("{} · {}", payroll.get("Employee Name"), payroll.get("Period"))).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                Space::with_width(Length::Fill),
                list_page::tool_button(theme, "Download PDF", Message::DownloadPayslip),
            ]
            .align_y(Alignment::Center),
        );
        let mut body = column![].spacing(spacing::SPACE_4);
        for line in lines {
            body = body.push(text(line).size(typography::label()).font(fonts::MONO));
        }
        page = page.push(card_blocks::card(theme, &title, payroll.get("Period"), body.into()));
    }
    scrollable(container(page).padding(iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() })).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;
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
            export_dir: std::env::temp_dir().join("memonbooks_hr_test"),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn every_group_and_page_builds_in_both_themes() {
        let ctx = ctx();
        let mut state = load(&ctx);
        for (g, (_, pages)) in GROUPS.iter().enumerate() {
            for p in 0..pages.len() {
                update(&mut state, Message::Group(g), &ctx);
                update(&mut state, Message::Page(p), &ctx);
                for theme in [Theme::Light, Theme::Dark] {
                    let _: Element<'_, Message> = view(&state, theme);
                }
            }
        }
    }

    #[test]
    fn the_overview_with_departments_and_a_list_dialog_build() {
        let ctx = ctx();
        let mut dept = MasterRecord::new(1, ListKind::Departments);
        dept.name = "Sales".into();
        dept.values = vec!["3".into()];
        crate::backend::master_lists::MasterListRepository::new(ctx.db.clone()).save(&dept).unwrap();
        let mut state = load(&ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
            assert!(overlay(&state, theme).is_none(), "the overview has no dialog");
        }
        update(&mut state, Message::Group(1), &ctx);
        update(&mut state, Message::AttAdd(None), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some());
        }
    }

    #[test]
    fn the_artifact_groups_and_page_counts_are_all_there() {
        let counts: Vec<usize> = GROUPS.iter().map(|(_, p)| p.len()).collect();
        assert_eq!(counts, vec![4, 6, 2, 4, 7]);
        let all: Vec<&str> = GROUPS.iter().flat_map(|(_, p)| p.iter().map(|(n, _)| *n)).collect();
        for name in ["Attendance", "Shifts", "Holidays", "Biometric", "Overtime", "Lunch booking", "Leave requests", "Leave types", "Documents", "Contracts", "Separation", "Payroll", "Salary structures", "Loans", "Tax & deductions", "Payslips", "Notifications", "Reports"] {
            assert!(all.contains(&name), "{name}");
        }
    }

    #[test]
    fn a_report_builds_for_each_of_the_nine_hr_reports() {
        let ctx = ctx();
        for i in 0..hr_reports::HR_REPORTS.len() {
            let table = build_report(&ctx, i, &ReportFilter { month: "2026-11".into(), ..ReportFilter::default() });
            assert_eq!(table.title, hr_reports::HR_REPORTS[i]);
        }
    }

    #[test]
    fn a_payslip_uses_the_chosen_label_set_and_downloads_as_a_pdf() {
        let ctx = ctx();
        let mut payroll = Document::new(1, Kind::Payroll);
        payroll.set("Employee Name", "Hira Malik");
        payroll.set("Period", "2026-11");
        payroll.set("Basic Salary", "80000");
        payroll.set("Gross Salary", "80000");
        payroll.set("Net Pay", "74000");
        let (title, lines) = payslip_lines(&payroll, PayslipLanguage::English);
        assert_eq!(title, "Payslip");
        assert!(lines.iter().any(|l| l.contains("Net pay") && l.contains("74000.00")));
        let (title, lines) = payslip_lines(&payroll, PayslipLanguage::RomanUrdu);
        assert_eq!(title, "Tankhwah Parchi");
        assert!(lines.iter().any(|l| l.contains("Khalis tankhwah")));

        let mut state = load(&ctx);
        state.payrolls = vec![payroll];
        state.payslip = Some(0);
        update(&mut state, Message::DownloadPayslip, &ctx);
        assert_eq!(state.error, None);
        let file = ctx.export_path("payslip-Hira_Malik-2026-11.pdf");
        assert!(std::fs::read(&file).unwrap().starts_with(b"%PDF"));
        let _ = std::fs::remove_file(file);
    }

    fn page_of(state: &mut State, ctx: &Ctx, group: usize, page: usize) {
        update(state, Message::Group(group), ctx);
        update(state, Message::Page(page), ctx);
    }

    /// The first employee a company gets is EMP-1001 (code 1001).
    fn add_employee(ctx: &Ctx, first: &str) {
        let mut emp = Document::new(1, Kind::Employee);
        emp.set("First Name", first);
        emp.set("Last Name", "Malik");
        emp.set("Hire Date", "2020-01-01");
        emp.set("Basic Salary / Hourly Rate", "40000");
        DocumentService::new(ctx.db.clone()).save(&emp).unwrap();
    }

    #[test]
    fn simulate_sync_and_import_fill_the_recent_punches_table_and_it_builds() {
        let ctx = ctx();
        add_employee(&ctx, "Hira");
        let mut device = MasterRecord::new(1, ListKind::BiometricDevices);
        device.name = "Main gate".into();
        MasterListRepository::new(ctx.db.clone()).save(&device).unwrap();
        let mut state = load(&ctx);
        page_of(&mut state, &ctx, 1, 3);
        assert_eq!(current_page(&state), Page::Biometric);
        assert!(state.punches.is_empty());
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::PunchText(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste(std::sync::Arc::new("1001, 2026-11-25 08:57\n9, 2026-11-25 09:00".to_string())))), &ctx);
        update(&mut state, Message::ImportPunches, &ctx);
        assert_eq!(state.punches.len(), 2);
        assert_eq!(state.punches[0].result, "Unknown code");
        assert_eq!(state.punches[1].employee, "Hira Malik");
        assert!(state.punch_text.text().trim().is_empty(), "the log is cleared after an import");
        update(&mut state, Message::SimulateSync, &ctx);
        let sunday = chrono::Datelike::weekday(&chrono::Local::now().date_naive()) == chrono::Weekday::Sun;
        assert_eq!(state.punches.len(), if sunday { 2 } else { 4 });
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn the_payroll_run_steps_show_in_order_and_the_page_builds_for_each_status() {
        let ctx = ctx();
        let mut state = load(&ctx);
        page_of(&mut state, &ctx, 4, 0);
        assert_eq!(current_page(&state), Page::Payroll);
        update(&mut state, Message::Month("2026-11".into()), &ctx);
        assert_eq!(state.run.status, "Draft");
        update(&mut state, Message::RunStep(RunAction::Approve), &ctx);
        assert!(state.error.is_some(), "approve needs a submitted run");
        for (action, status) in [
            (RunAction::Submit, "Pending Approval"),
            (RunAction::Approve, "Approved"),
            (RunAction::Post, "Posted"),
            (RunAction::Pay, "Paid"),
        ] {
            update(&mut state, Message::RunStep(action), &ctx);
            assert_eq!(state.run.status, status);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
        }
        update(&mut state, Message::Month("2026-12".into()), &ctx);
        assert_eq!(state.run.status, "Draft", "each month has its own run");
        update(&mut state, Message::Month("2026-11".into()), &ctx);
        assert_eq!(state.run.status, "Paid", "and it is saved");
        update(&mut state, Message::Month("nonsense".into()), &ctx);
        update(&mut state, Message::RunStep(RunAction::Submit), &ctx);
        assert_eq!(state.error.as_deref(), Some("Enter the month as YYYY-MM."));
    }

    #[test]
    fn payslip_template_changes_are_saved_and_shape_the_payslip() {
        let ctx = ctx();
        let mut payroll = Document::new(1, Kind::Payroll);
        payroll.set("Employee Name", "Hira Malik");
        payroll.set("Period", "2026-11");
        payroll.set("Net Pay", "74000");
        let mut state = load(&ctx);
        state.payrolls = vec![payroll.clone()];
        update(&mut state, Message::TplTitle("Salary slip".into()), &ctx);
        update(&mut state, Message::TplHeader("Head office".into()), &ctx);
        update(&mut state, Message::TplFooter("Thank you".into()), &ctx);
        update(&mut state, Message::TplFlag(TplFlag::Signature), &ctx);
        update(&mut state, Message::TplLanguage(PayslipLanguage::RomanUrdu), &ctx);
        let saved = HrAdminStore::new(ctx.db.clone()).template(1);
        assert_eq!(saved, state.template);
        assert!(!saved.signature && saved.language == "ur");
        let info = SlipInfo { company: "Acme".into(), attendance: "Present 20".into(), loan: "0.00".into(), leave: "Leave balance: 4".into(), structure: "Sales".into() };
        let (title, lines) = payslip_lines_with(&payroll, &saved, &info);
        assert_eq!(title, "Salary slip");
        assert_eq!(lines[0], "Acme");
        assert_eq!(lines[1], "Head office");
        assert!(lines.iter().any(|l| l == "Attendance: Present 20"));
        assert!(!lines.iter().any(|l| l.starts_with("Salary structure")), "off by default");
        assert!(!lines.iter().any(|l| l.contains("Dastakhat")), "signature lines are off");
        assert_eq!(lines.last().unwrap(), "Thank you");
        update(&mut state, Message::TplFlag(TplFlag::Company), &ctx);
        update(&mut state, Message::TplFlag(TplFlag::Structure), &ctx);
        let (_, lines) = payslip_lines_with(&payroll, &state.template, &info);
        assert_eq!(lines[0], "Head office", "company name off");
        assert!(lines.iter().any(|l| l == "Salary structure: Sales"));
        // The page keeps the saved template when it is opened again and builds.
        page_of(&mut state, &ctx, 4, 6);
        assert_eq!(state.template, HrAdminStore::new(ctx.db.clone()).template(1));
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn preview_in_the_attendance_editor_asks_the_shell_to_open_the_profile() {
        let ctx = ctx();
        add_employee(&ctx, "Hira");
        let mut state = load(&ctx);
        page_of(&mut state, &ctx, 1, 0);
        update(&mut state, Message::AttOpen("Hira Malik".into()), &ctx);
        assert!(state.att_employee.is_some());
        update(&mut state, Message::PreviewProfile("Hira Malik".into()), &ctx);
        assert_eq!(state.open_profile.as_deref(), Some("EMP-1001"));
        assert!(state.att_employee.is_none(), "the editor closes");
    }

    #[test]
    fn the_auto_post_switch_and_headcount_buttons_save() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::ToggleAutoPost, &ctx);
        assert!(state.auto_post);
        assert!(SettingsStore::new(ctx.db.clone()).payroll_auto_post(1));
        let mut dept = MasterRecord::new(1, ListKind::Departments);
        dept.name = "Sales".into();
        dept.values = vec!["3".into()];
        MasterListRepository::new(ctx.db.clone()).save(&dept).unwrap();
        update(&mut state, Message::Group(0), &ctx);
        state.page = 0;
        open_page(&mut state, &ctx);
        update(&mut state, Message::Headcount(0, 1), &ctx);
        assert_eq!(state.departments[0].values[0], "4");
        update(&mut state, Message::Headcount(0, -9), &ctx);
        assert_eq!(state.departments[0].values[0], "0", "never below zero");
    }

    #[test]
    fn the_increments_run_applies_after_confirmation_and_self_service_shows_the_employee() {
        use crate::backend::transactions::documents::Document;
        let ctx = ctx();
        let docs = DocumentService::new(ctx.db.clone());
        let mut emp = Document::new(1, Kind::Employee);
        emp.set("First Name", "Hira");
        emp.set("Last Name", "Malik");
        emp.set("Hire Date", "2020-01-01");
        emp.set("Basic Salary / Hourly Rate", "40000");
        docs.save(&emp).unwrap();
        let mut rule = MasterRecord::new(1, ListKind::IncrementRules);
        rule.name = "Annual".into();
        rule.values = vec!["Percent".into(), "10".into(), "12".into(), String::new()];
        rule.status = "Active".into();
        MasterListRepository::new(ctx.db.clone()).save(&rule).unwrap();

        let mut state = load(&ctx);
        update(&mut state, Message::Group(4), &ctx);
        update(&mut state, Message::Page(2), &ctx);
        assert_eq!(current_page(&state), Page::Increments);
        assert_eq!(state.eligible.len(), 1);
        assert!(state.inc_block.is_none());
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::IncApply, &ctx);
        assert_eq!(state.inc_runs.len(), 1, "the run is recorded");
        assert!(state.eligible.is_empty(), "nobody qualifies right after");
        let after = docs.list(1, Kind::Employee).unwrap().remove(0);
        assert_eq!(after.get("Basic Salary / Hourly Rate"), "44000");

        update(&mut state, Message::Group(3), &ctx);
        update(&mut state, Message::Page(2), &ctx);
        assert_eq!(current_page(&state), Page::SelfService);
        let portal = state.portal.as_ref().expect("the first active employee is shown");
        assert_eq!(portal.name, "Hira Malik");
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn each_self_service_button_opens_its_form_for_the_employee_on_show() {
        use crate::backend::transactions::documents::Document;
        let ctx = ctx();
        let docs = DocumentService::new(ctx.db.clone());
        let mut emp = Document::new(1, Kind::Employee);
        emp.set("First Name", "Hira");
        emp.set("Last Name", "Malik");
        docs.save(&emp).unwrap();
        let mut payroll = Document::new(1, Kind::Payroll);
        payroll.set("Employee Name", "Hira Malik");
        payroll.set("Period", "2026-11");
        payroll.set("Employee", &docs.list(1, Kind::Employee).unwrap()[0].number);
        docs.save(&payroll).unwrap();

        let mut state = load(&ctx);
        update(&mut state, Message::Group(3), &ctx);
        update(&mut state, Message::Page(2), &ctx);
        assert_eq!(state.employee.as_deref(), Some("Hira Malik"));
        let kinds = [
            (SelfAction::ApplyForLeave, ListKind::LeaveRequests, None),
            (SelfAction::RequestAdvance, ListKind::Loans, Some(("Kind", "Advance"))),
            (SelfAction::RequestLoan, ListKind::Loans, Some(("Kind", "Loan"))),
            (SelfAction::SubmitResignation, ListKind::Separations, Some(("Type", "Resignation"))),
        ];
        for (action, list, preset) in kinds {
            update(&mut state, Message::SelfService(action), &ctx);
            let record = state.list.editing.clone().expect("the form is open");
            assert_eq!(record.list, list);
            assert_eq!(record.name, "Hira Malik");
            assert!(state.list.name_locked, "the employee is fixed on the form");
            if let Some((field, value)) = preset {
                let i = list.fields().iter().position(|f| *f == field).unwrap();
                assert_eq!(record.values[i], value);
            }
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
            // Back to the employee's portal for the next button.
            update(&mut state, Message::Group(3), &ctx);
            update(&mut state, Message::Page(2), &ctx);
        }
        update(&mut state, Message::SelfService(SelfAction::ViewPayslip), &ctx);
        assert_eq!(current_page(&state), Page::Payslips);
        assert_eq!(state.payslip, Some(0));
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }
    #[test]
    fn the_hr_block_pages_build_with_data_in_both_themes() {
        let ctx = ctx();
        let docs = DocumentService::new(ctx.db.clone());
        let mut e = Document::new(1, Kind::Employee);
        e.set("First Name", "Hira");
        e.set("Last Name", "Malik");
        e.set("Department", "Sales");
        docs.save(&e).unwrap();
        let repo = MasterListRepository::new(ctx.db.clone());
        let mut dept = MasterRecord::new(1, ListKind::Departments);
        dept.name = "Sales".into();
        dept.values = vec!["2".into()];
        repo.save(&dept).unwrap();
        let mut mark = MasterRecord::new(1, ListKind::Attendance);
        mark.name = "Hira Malik".into();
        mark.values = vec![chrono::Local::now().format("%Y-%m-01").to_string(), "Absent".into()];
        repo.save(&mark).unwrap();
        let mut state = load(&ctx);
        for (group, page) in [(0, 0), (1, 0), (0, 1), (0, 2), (0, 3)] {
            update(&mut state, Message::Group(group), &ctx);
            update(&mut state, Message::Page(page), &ctx);
            if (group, page) == (1, 0) {
                update(&mut state, Message::AttOpen("Hira Malik".into()), &ctx);
                update(&mut state, Message::AttQuery("hira".into()), &ctx);
                update(&mut state, Message::AttStatus("Absent".into()), &ctx);
            }
            if (group, page) == (0, 3) {
                update(&mut state, Message::TeamTab(1), &ctx);
            }
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
            }
        }
        update(&mut state, Message::Group(1), &ctx);
        update(&mut state, Message::AttAdd(Some("Hira Malik".into())), &ctx);
        let dialog = state.att_dlg.clone().unwrap();
        assert_eq!((dialog.employee.as_str(), dialog.status.as_str(), dialog.in_time.as_str()), ("Hira Malik", "Present", "09:00"));
        assert!(overlay(&state, Theme::Dark).is_some());
    }

    #[test]
    fn a_day_opens_the_editor_whose_edit_and_add_open_the_mark_attendance_dialog() {
        let ctx = ctx();
        let docs = DocumentService::new(ctx.db.clone());
        for first in ["Hira", "Omar"] {
            let mut e = Document::new(1, Kind::Employee);
            e.set("First Name", first);
            e.set("Last Name", "X");
            e.status = "Active".into();
            docs.save(&e).unwrap();
        }
        let mut state = load(&ctx);
        update(&mut state, Message::Group(1), &ctx);
        update(&mut state, Message::Page(0), &ctx);
        let names = active_names(&state.team);
        assert_eq!(names.len(), 2);
        update(&mut state, Message::AttOpen(names[0].clone()), &ctx);
        update(&mut state, Message::AttEmployee(-1), &ctx);
        assert_eq!(state.att_employee.as_ref(), Some(&names[0]), "the first employee has no previous");
        update(&mut state, Message::AttEmployee(1), &ctx);
        assert_eq!(state.att_employee.as_ref(), Some(&names[1]));
        update(&mut state, Message::AttEmployee(1), &ctx);
        assert_eq!(state.att_employee.as_ref(), Some(&names[1]), "the last employee has no next");
        let (stats, days) = hr_pages::editor_days(&state, &names[1], chrono::NaiveDate::from_ymd_opt(2026, 11, 26).unwrap());
        state.month = "2026-11".into();
        let (stats2, days2) = hr_pages::editor_days(&state, &names[1], chrono::NaiveDate::from_ymd_opt(2026, 11, 26).unwrap());
        let _ = (stats, days);
        assert_eq!(days2.len(), 26, "a card per day up to today");
        assert_eq!(stats2.iter().find(|(k, _)| k == "Holiday").unwrap().1, 4, "Sundays 1, 8, 15 and 22");
        update(&mut state, Message::AttAdd(None), &ctx);
        assert!(state.att_dlg.as_ref().unwrap().pick_employee);
        update(&mut state, Message::Picker(DATE_ATT_FROM), &ctx);
        assert_eq!(state.picker.open, Some(DATE_ATT_FROM));
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some());
        }
        update(&mut state, Message::Pick(DATE_ATT_FROM, chrono::NaiveDate::from_ymd_opt(2026, 11, 2)), &ctx);
        update(&mut state, Message::Pick(DATE_ATT_TO, chrono::NaiveDate::from_ymd_opt(2026, 11, 3)), &ctx);
        update(&mut state, Message::DlgEmployee(names[1].clone()), &ctx);
        update(&mut state, Message::DlgStatus("Absent".into()), &ctx);
        update(&mut state, Message::DlgIn(String::new()), &ctx);
        update(&mut state, Message::DlgOut(String::new()), &ctx);
        update(&mut state, Message::DlgSave, &ctx);
        assert!(state.att_dlg.is_none(), "{:?}", state.att_dlg);
        assert_eq!(state.list.records.len(), 2);
        update(&mut state, Message::AttEdit("2026-11-03".into()), &ctx);
        let dialog = state.att_dlg.as_ref().unwrap();
        assert_eq!((dialog.from.as_str(), dialog.status.as_str(), dialog.pick_employee), ("2026-11-03", "Absent", false));
        update(&mut state, Message::DlgIn("10:00".into()), &ctx);
        update(&mut state, Message::DlgOut("09:00".into()), &ctx);
        update(&mut state, Message::DlgSave, &ctx);
        assert_eq!(state.att_dlg.as_ref().unwrap().errors, vec!["Out-time must be after in-time.".to_string()]);
        update(&mut state, Message::DlgCancel, &ctx);
        update(&mut state, Message::AttClose, &ctx);
        assert!(overlay(&state, Theme::Dark).is_none());
    }

    #[test]
    fn the_report_notification_and_increment_dates_come_from_pickers() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Page(1), &ctx);
        update(&mut state, Message::Picker(DATE_REPORT_FROM), &ctx);
        let _: Element<'_, Message> = view(&state, Theme::Dark);
        update(&mut state, Message::Pick(DATE_REPORT_FROM, chrono::NaiveDate::from_ymd_opt(2026, 11, 1)), &ctx);
        assert_eq!(state.rep_from, "2026-11-01");
        assert_eq!(state.picker.open, None);
        update(&mut state, Message::Page(2), &ctx);
        update(&mut state, Message::Picker(DATE_NOTICE), &ctx);
        let _: Element<'_, Message> = view(&state, Theme::Light);
        update(&mut state, Message::Pick(DATE_NOTICE, chrono::NaiveDate::from_ymd_opt(2026, 12, 1)), &ctx);
        assert_eq!(state.nf.date, "2026-12-01");
        update(&mut state, Message::Pick(DATE_NOTICE, None), &ctx);
        assert_eq!(state.nf.date, "");
        update(&mut state, Message::Group(2), &ctx);
        for page in 0..GROUPS[2].1.len() {
            update(&mut state, Message::Page(page), &ctx);
            update(&mut state, Message::Picker(DATE_INCREMENT), &ctx);
            let _: Element<'_, Message> = view(&state, Theme::Dark);
        }
    }

    #[test]
    fn the_month_moves_and_a_bad_month_shows_a_hint_instead_of_a_grid() {
        let ctx = ctx();
        let mut state = load(&ctx);
        state.month = "2026-12".into();
        update(&mut state, Message::MonthShift(1), &ctx);
        assert_eq!(state.month, "2027-01");
        update(&mut state, Message::MonthShift(-2), &ctx);
        assert_eq!(state.month, "2026-11");
        update(&mut state, Message::Month("nonsense".into()), &ctx);
        update(&mut state, Message::Group(1), &ctx);
        let _: Element<'_, Message> = view(&state, Theme::Dark);
        update(&mut state, Message::MonthToday, &ctx);
        assert_eq!(state.month, chrono::Local::now().format("%Y-%m").to_string());
    }

    #[test]
    fn a_notification_needs_a_title_message_recipient_channel_and_a_valid_date() {
        let mut n = Notice::default();
        assert_eq!(n.to_record(1), Err("Enter a title."));
        n.title = " Eid ".into();
        assert_eq!(n.to_record(1), Err("Write a message."));
        n.msg = Editor::new("Office closed");
        assert_eq!(n.to_record(1), Err("Choose at least one department or employee."));
        n.depts.push("Sales".into());
        n.app = false;
        assert_eq!(n.to_record(1), Err("Choose at least one channel."));
        n.email = true;
        n.date = "tomorrow".into();
        assert_eq!(n.to_record(1), Err("Enter the send date as YYYY-MM-DD."));
        n.date = "2026-12-01".into();
        n.emps.push("Hira Malik".into());
        let record = n.to_record(1).unwrap();
        assert_eq!(record.name, "Eid");
        assert_eq!(record.values, vec!["2 target(s)", "Email", "Office closed", "Draft", "Info", "Normal", "2026-12-01"]);
    }

    #[test]
    fn saving_a_notification_lists_it_and_clears_the_form_but_a_bad_form_keeps_its_error() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Page(2), &ctx);
        update(&mut state, Message::NfSave, &ctx);
        assert_eq!(state.nf_error.as_deref(), Some("Enter a title."));
        update(&mut state, Message::NfTitle("Eid".into()), &ctx);
        update(&mut state, Message::NfMessage(iced::widget::text_editor::Action::Edit(iced::widget::text_editor::Edit::Paste("Closed".to_string().into()))), &ctx);
        update(&mut state, Message::NfDept("Sales".into()), &ctx);
        update(&mut state, Message::NfDept("Sales".into()), &ctx);
        assert!(state.nf.depts.is_empty(), "a second press unticks");
        update(&mut state, Message::NfEmployee("Hira Malik".into()), &ctx);
        update(&mut state, Message::NfSave, &ctx);
        assert!(state.nf_error.is_none(), "{:?}", state.nf_error);
        assert_eq!(state.nf, Notice::default());
        assert_eq!(state.list.records.len(), 1);
        assert_eq!(state.list.records[0].values[3], "Draft");
        let _: Element<'_, Message> = view(&state, Theme::Light);
    }

    #[test]
    fn the_report_filter_narrows_by_department_and_date_range() {
        let ctx = ctx();
        let docs = DocumentService::new(ctx.db.clone());
        for (first, dept) in [("Hira", "Sales"), ("Omar", "Accounts")] {
            let mut e = Document::new(1, Kind::Employee);
            e.set("First Name", first);
            e.set("Last Name", "X");
            e.set("Department", dept);
            docs.save(&e).unwrap();
        }
        let repo = MasterListRepository::new(ctx.db.clone());
        for (name, date) in [("Hira X", "2026-11-03"), ("Hira X", "2026-11-20"), ("Omar X", "2026-11-03")] {
            let mut r = MasterRecord::new(1, ListKind::Attendance);
            r.name = name.into();
            r.values = vec![date.into(), "Absent".into()];
            repo.save(&r).unwrap();
        }
        let absences = |f: ReportFilter| build_report(&ctx, 3, &f).rows.len();
        let all = ReportFilter { month: "2026-11".into(), ..ReportFilter::default() };
        assert_eq!(absences(all.clone()), 3, "one row per absent day");
        assert_eq!(absences(ReportFilter { department: "Sales".into(), ..all.clone() }), 2);
        assert_eq!(absences(ReportFilter { department: "Accounts".into(), ..all.clone() }), 1);
        let ranged = ReportFilter { month: "2026-10".into(), from: "2026-11-10".into(), to: "2026-11-30".into(), department: String::new() };
        assert_eq!(absences(ranged), 1, "the range replaces the month");
        assert!(in_range("2026-11", "2026-11-15", ""));
        assert!(!in_range("2026-10-31", "2026-11-01", ""));
    }
}
