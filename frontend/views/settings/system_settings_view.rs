//! The system side of Settings: the saved settings (business, security and
//! compliance), document and email templates, and the Audit Log and Change
//! Log. Users and the company page are separate screens.

use std::collections::HashMap;

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Element, Length};

use crate::backend::audit::audit_logs::{self, AuditFilter, LogRow};
use crate::backend::audit::security::{self, Disclosure, FailedSignIn};
use crate::backend::services::auth_service::AuthService;
use crate::database::exports::csv;
use crate::backend::master_lists::settings_store::{self, SettingsStore, SETTINGS};
use crate::backend::organization::companies::Company;
use crate::backend::services::organization_service::OrganizationService;
use crate::backend::master_lists::ListKind;
use crate::backend::notifications::templates::render;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{calendar, datepicker, dialogs};
use crate::frontend::components::record_drawer::{Field, FieldKind};
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::{
    button as button_style, card_blocks, dropdown, fonts, inputs, labels, list_page, search, spacing, typography,
};
use crate::frontend::views::settings::templates_view;
use crate::frontend::views::setup::master_list_view;
use crate::frontend::views::Ctx;

/// The system tabs in the order the artifact shows them, as
/// `(label, index into TABS)`.
pub const SHOWN: [(&str, usize); 8] = [
    ("Config Lists", 5),
    ("Settings", 0),
    ("Templates", 3),
    ("Email Templates", 4),
    ("Security", 1),
    ("Compliance", 2),
    ("Change Log", 7),
    ("Audit Log", 6),
];

const LOG_PAGE: usize = 25;
const LOG_PAGE_SIZES: [usize; 1] = [LOG_PAGE];

/// The tabs this module serves, in the artifact's order after Users.
pub const TABS: [&str; 8] = [
    "Business",
    "Security",
    "Compliance",
    "Document templates",
    "Email templates",
    "Config lists",
    "Audit log",
    "Change log",
];

#[derive(Debug, Clone, Default)]
pub struct State {
    pub tab: usize,
    /// Edited values by setting key.
    pub values: HashMap<String, String>,
    pub list: master_list_view::State,
    pub log_query: String,
    pub log_page: usize,
    pub log: Vec<LogRow>,
    pub message: Option<String>,
    pub error: Option<String>,
    /// The Audit Log's filter card.
    pub audit: AuditFilter,
    pub picker: datepicker::State,
    /// The Change Log's record type ("" is all).
    pub change_type: String,
    pub failed: Vec<FailedSignIn>,
    /// Users for the access review: id, name, role.
    pub people: Vec<(i64, String, String)>,
    pub last_sign_in: HashMap<i64, String>,
    pub reviewed: HashMap<i64, String>,
    pub record_type: String,
    pub record_query: String,
    pub disclosures: Vec<Disclosure>,
    /// The Add disclosure dialog: date, shared with, record, reason.
    pub disclosure: Option<[String; 4]>,
    pub disclosure_errors: Vec<String>,
    /// The Templates tab (print designer).
    pub templates: templates_view::State,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tab(usize),
    Value(String, String),
    SaveGroup(usize),
    DiscardGroup(usize),
    LogPage(usize),
    List(master_list_view::Message),
    LogQuery(String),
    /// Audit Log filter: 0 user, 1 from, 2 to, 3 event, 4 record, 5 result.
    AuditField(usize, String),
    AuditPicker(usize),
    AuditPickerShift(i32),
    AuditPick(usize, Option<chrono::NaiveDate>),
    VerifyIntegrity,
    ExportAudit,
    ChangeType(String),
    ReviewUser(i64),
    ReviewAll,
    RecordType(String),
    RecordQuery(String),
    AddDisclosure,
    DisclosureField(usize, String),
    SaveDisclosure,
    CancelDisclosure,
    Templates(templates_view::Message),
}

/// The settings group a tab shows: Business, Security or Compliance.
fn group_of(tab: usize) -> Option<usize> {
    (tab < SETTINGS.len()).then_some(tab)
}

pub fn load(ctx: &Ctx, tab: usize) -> State {
    let store = SettingsStore::new(ctx.db.clone());
    let mut state = State { tab: tab.min(TABS.len() - 1), ..State::default() };
    for (_, settings) in SETTINGS {
        for s in *settings {
            state.values.insert(s.key.to_string(), store.get(ctx.company_id, s.key));
        }
    }
    fill_business(&mut state, ctx);
    open_tab(&mut state, ctx);
    state
}

/// The Business settings start from the company: its name is the business
/// name and its base currency the currency until they are saved; an old
/// free-text fiscal year start falls back to the first month.
fn fill_business(state: &mut State, ctx: &Ctx) {
    let company = OrganizationService::new(ctx.db.clone()).get_company(ctx.company_id).ok();
    if state.values.get("business_name").is_none_or(|v| v.is_empty()) {
        state.values.insert("business_name".into(), company.as_ref().map(|c| c.name.clone()).unwrap_or_default());
    }
    if state.values.get("currency").is_none_or(|v| v.is_empty()) {
        let base = company.map(|c| c.base_currency_code).unwrap_or_default();
        let currency = if settings_store::CURRENCIES.contains(&base.as_str()) { base } else { settings_store::CURRENCIES[0].to_string() };
        state.values.insert("currency".into(), currency);
    }
    if !state.values.get("fiscal_year_start").is_some_and(|v| settings_store::MONTHS.contains(&v.as_str())) {
        state.values.insert("fiscal_year_start".into(), settings_store::MONTHS[0].to_string());
    }
    if !state.values.get("date_format").is_some_and(|v| ["DD/MM/YYYY", "MM/DD/YYYY", "YYYY-MM-DD"].contains(&v.as_str())) {
        state.values.insert("date_format".into(), "DD/MM/YYYY".to_string());
    }
}

/// Saving the Business settings renames the company to the business name.
fn rename_company(state: &mut State, ctx: &Ctx) {
    let service = OrganizationService::new(ctx.db.clone());
    let name = state.values.get("business_name").cloned().unwrap_or_default();
    if let Ok(company) = service.get_company(ctx.company_id) {
        if company.name != name.trim() {
            let updated = Company { name: name.trim().to_string(), ..company };
            if let Err(err) = service.update_company(&updated) {
                state.error = Some(err.to_string());
            }
        }
    }
}

fn open_tab(state: &mut State, ctx: &Ctx) {
    state.message = None;
    state.error = None;
    match state.tab {
        1 => state.failed = security::failed_sign_ins(&ctx.db, 20),
        2 => {
            load_compliance(state, ctx);
            refresh_log(state, ctx);
        }
        3 => {
            let sub = state.templates.sub;
            state.templates = templates_view::load(ctx, sub);
        }
        4 => state.list = master_list_view::load(ctx, ListKind::EmailTemplates),
        5 => state.list = master_list_view::load(ctx, ListKind::PaymentTerms),
        6 | 7 => refresh_log(state, ctx),
        _ => {}
    }
}

/// The access review, disclosures and last sign-ins for the Compliance tab.
fn load_compliance(state: &mut State, ctx: &Ctx) {
    let service = AuthService::new(ctx.db.clone());
    let roles = service.list_roles().unwrap_or_default();
    state.people = service
        .list_users()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|u| {
            let role = roles.iter().find(|r| r.id == Some(u.role_id)).map(|r| r.name.clone()).unwrap_or_default();
            u.id.map(|id| (id, u.display_name, role))
        })
        .collect();
    state.last_sign_in = security::last_sign_ins(&ctx.db);
    state.reviewed = security::reviewed(&ctx.db);
    state.disclosures = security::disclosures(&ctx.db, ctx.company_id);
    if state.record_type.is_empty() {
        state.record_type = security::RECORD_TYPES[0].to_string();
    }
}

fn refresh_log(state: &mut State, ctx: &Ctx) {
    let prefix = if state.tab == 7 { "change." } else { "" };
    match audit_logs::search(&ctx.db, prefix, &state.log_query, 1000) {
        Ok(rows) => state.log = rows,
        Err(err) => state.error = Some(err.to_string()),
    }
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    match message {
        Message::Tab(tab) => {
            state.tab = tab.min(TABS.len() - 1);
            state.log_query.clear();
            state.log_page = 0;
            open_tab(state, ctx);
        }
        Message::Value(key, value) => {
            state.values.insert(key, value);
        }
        Message::SaveGroup(group) => {
            let store = SettingsStore::new(ctx.db.clone());
            // Every problem at once, as the artifact's "Please fix the following".
            let problems: Vec<String> = SETTINGS[group]
                .1
                .iter()
                .filter_map(|s| settings_store::problem(s.key, state.values.get(s.key).map_or("", String::as_str)))
                .collect();
            if !problems.is_empty() {
                state.error = Some(problems.join("\n"));
                state.message = None;
                return;
            }
            for s in SETTINGS[group].1 {
                let value = state.values.get(s.key).cloned().unwrap_or_default();
                if let Err(err) = store.set(ctx.company_id, s.key, &value) {
                    state.error = Some(err.to_string());
                    state.message = None;
                    return;
                }
            }
            if group == 0 {
                rename_company(state, ctx);
            }
            state.error = None;
            state.message = Some(
                match group {
                    0 => "Settings saved",
                    1 => "Security settings saved",
                    _ => "Compliance settings saved",
                }
                .to_string(),
            );
        }
        Message::DiscardGroup(group) => {
            let store = SettingsStore::new(ctx.db.clone());
            for s in SETTINGS[group].1 {
                state.values.insert(s.key.to_string(), store.get(ctx.company_id, s.key));
            }
            fill_business(state, ctx);
            state.error = None;
            state.message = Some("Changes discarded".into());
        }
        Message::AuditField(which, value) => {
            match which {
                0 => state.audit.user = value,
                1 => state.audit.from = value,
                2 => state.audit.to = value,
                3 => state.audit.event = value,
                4 => state.audit.record = value,
                _ => state.audit.result = value,
            }
            state.log_page = 0;
        }
        Message::AuditPicker(which) => {
            let current = if which == 1 { state.audit.from.clone() } else { state.audit.to.clone() };
            state.picker.toggle(which, &current);
        }
        Message::AuditPickerShift(delta) => state.picker.shift(delta),
        Message::AuditPick(which, date) => {
            let text = datepicker::text_of(date);
            if which == 1 {
                state.audit.from = text;
            } else {
                state.audit.to = text;
            }
            state.picker.close();
            state.log_page = 0;
        }
        Message::VerifyIntegrity => match audit_logs::verify_integrity(&ctx.db) {
            Ok((count, true, check)) => {
                state.message = Some(format!("Integrity verified: {count} events, no gaps (check {check})"));
                state.error = None;
            }
            Ok(_) => state.error = Some("Integrity check failed: the sequence has gaps".into()),
            Err(err) => state.error = Some(err.to_string()),
        },
        Message::ExportAudit => {
            let rows: Vec<Vec<String>> = state
                .log
                .iter()
                .filter(|r| state.audit.matches(r))
                .map(|r| vec![r.time.clone(), r.user.clone(), r.event.clone(), r.entity.clone(), r.result.clone()])
                .collect();
            let path = ctx.export_path("audit_log.csv");
            match std::fs::write(&path, csv::export_csv(&["When", "User", "Event", "Record", "Result"], &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} event(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::ChangeType(kind) => {
            state.change_type = kind;
            state.log_page = 0;
        }
        Message::ReviewUser(id) => {
            let today = chrono::Utc::now().date_naive().to_string();
            match security::mark_reviewed(&ctx.db, &[id], &today) {
                Ok(()) => state.reviewed = security::reviewed(&ctx.db),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::ReviewAll => {
            let today = chrono::Utc::now().date_naive().to_string();
            let ids: Vec<i64> = state.people.iter().map(|p| p.0).collect();
            match security::mark_reviewed(&ctx.db, &ids, &today) {
                Ok(()) => {
                    state.reviewed = security::reviewed(&ctx.db);
                    state.message = Some("All users marked as reviewed".into());
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::RecordType(kind) => state.record_type = kind,
        Message::RecordQuery(query) => state.record_query = query,
        Message::AddDisclosure => {
            state.disclosure = Some([chrono::Utc::now().date_naive().to_string(), String::new(), String::new(), String::new()]);
            state.disclosure_errors.clear();
        }
        Message::DisclosureField(i, value) => {
            if let Some(draft) = state.disclosure.as_mut() {
                draft[i.min(3)] = value;
            }
        }
        Message::CancelDisclosure => state.disclosure = None,
        Message::SaveDisclosure => {
            if let Some([date, who, record, why]) = state.disclosure.clone() {
                match security::add_disclosure(&ctx.db, ctx.company_id, &date, &who, &record, &why) {
                    Ok(()) => {
                        state.disclosure = None;
                        state.disclosures = security::disclosures(&ctx.db, ctx.company_id);
                        state.message = Some("Disclosure saved".into());
                    }
                    Err(err) => state.disclosure_errors = err.to_string().lines().map(String::from).collect(),
                }
            }
        }
        Message::Templates(inner) => {
            templates_view::update(&mut state.templates, inner, ctx);
            state.message = state.templates.message.clone();
            state.error = state.templates.error.clone();
        }
        Message::LogPage(page) => state.log_page = page,
        Message::List(inner) => master_list_view::update(&mut state.list, inner, ctx),
        Message::LogQuery(query) => {
            state.log_query = query;
            state.log_page = 0;
            refresh_log(state, ctx);
        }
    }
}

/// The artifact's placeholders and the sample value each shows in a preview.
const EMAIL_SAMPLE: [(&str, &str); 7] = [
    ("customer", "Al-Noor Textiles"),
    ("document_no", "SI-1001"),
    ("date", "2026-11-19"),
    ("amount", "Rs 12,500.00"),
    ("due_date", "2026-12-10"),
    ("days_overdue", "0"),
    ("company", "Memonbooks Trading Pvt Ltd"),
];

/// Replaces every known `{placeholder}` of `text` with its sample value; an
/// unknown one stays as it is.
pub fn email_merge(text: &str) -> String {
    let sample: HashMap<String, String> = EMAIL_SAMPLE.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    // Older templates used `{{key}}`.
    let mut out = render(text, &sample);
    for (key, value) in EMAIL_SAMPLE {
        out = out.replace(&format!("{{{key}}}"), value);
    }
    out
}

/// The merged subject and message of an email template, with sample values.
pub fn email_preview(subject: &str, body: &str) -> (String, String) {
    (email_merge(subject), email_merge(body))
}

/// `.card` with a grid of `fT`/`fS` fields, then the action row.
fn settings_form(state: &State, group: usize, theme: Theme) -> Element<'_, Message> {
    let mut items: Vec<(u16, Element<'_, Message>)> = Vec::new();
    for s in SETTINGS[group].1 {
        let value = state.values.get(s.key).cloned().unwrap_or_default();
        let input: Element<'_, Message> = if s.choices.is_empty() {
            text_input("", &value)
                .on_input(move |v| Message::Value(s.key.to_string(), v))
                .style(inputs::text(theme))
                .size(typography::form_input())
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill)
                .into()
        } else {
            dropdown::form_select(
                theme,
                s.choices.iter().map(|c| c.to_string()).collect::<Vec<_>>(),
                Some(value),
                move |v: String| Message::Value(s.key.to_string(), v),
            )
            .width(Length::Fill)
            .into()
        };
        let wide = matches!(s.key, "notification_emails" | "business_name");
        if s.key == "allowed_ips" {
            let fixed = text_input("", "24 hours after sign-in")
                .style(move |t, s| iced::widget::text_input::Style { value: theme.text_primary(), ..inputs::text(theme)(t, s) })
                .size(typography::form_input())
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill);
            items.push((1, card_blocks::field(theme, "Session length", fixed.into(), 1)));
        }
        let hint: Element<'_, Message> = match s.key {
            "notification_emails" => labels::muted(theme, "Separate several addresses with commas.", typography::caption()).into(),
            "allowed_ips" => labels::muted(theme, "One per line or separated by commas. Leave empty to allow all.", typography::caption()).into(),
            _ => Space::with_height(Length::Shrink).into(),
        };
        items.push((
            if s.key == "allowed_ips" { 4 } else if wide { 2 } else { 1 },
            card_blocks::field(theme, s.label, column![input, hint].spacing(spacing::SPACE_6).into(), 1),
        ));
    }
    let (title, sub, save, discard) = match group {
        0 => ("Business settings", "", "Save Settings", true),
        1 => ("Sign-in security", "A sign-in session ends 24 hours after sign-in.", "Save Security", false),
        _ => ("Compliance settings", "How long data is kept and how often access is reviewed.", "Save Compliance", false),
    };
    let mut actions = row![Space::with_width(Length::Fill)].spacing(spacing::SPACE_8);
    if discard {
        actions = actions.push(action_button(theme, "Discard Changes", Message::DiscardGroup(group), false));
    }
    actions = actions.push(action_button(theme, save, Message::SaveGroup(group), true));
    let mut page = column![card_blocks::card(theme, title, sub, card_blocks::grid(items, 4))].spacing(spacing::SPACE_16);
    if let Some(error) = &state.error {
        page = column![error_card(theme, error), page].spacing(spacing::SPACE_16);
    }
    page = page.push(actions);
    if group == 1 {
        page = page.push(failed_table(state, theme));
    }
    page.into()
}

fn action_button<'a>(theme: Theme, label: &'a str, message: Message, primary: bool) -> Element<'a, Message> {
    list_page::step_button(theme, label, primary, Some(message))
}

/// `isErr`: "Please fix the following:" over the problem.
fn error_card<'a>(theme: Theme, error: &str) -> Element<'a, Message> {
    card_blocks::card(
        theme,
        "Please fix the following:",
        "",
        text(error.to_string()).size(typography::label()).color(theme.negative_front()).into(),
    )
}

/// The artifact's "Data retention" table, from the saved values.
fn retention_table(state: &State, theme: Theme) -> Element<'_, Message> {
    let value = |key: &str| state.values.get(key).cloned().unwrap_or_default();
    let rows = vec![
        ("Accounting records and documents", format!("{} years", value("retention_years"))),
        ("Audit log and server logs", "All time".to_string()),
        ("Change log", "All time".to_string()),
        ("Backups (daily, full)", format!("Last {} days", value("backup_days"))),
        ("Sign-in sessions", "24 hours after sign-in".to_string()),
    ];
    card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Data retention".into(),
            sub: String::new(),
            buttons: Vec::new(),
            cols: vec![card_blocks::Col::new("Data", 1, false), card_blocks::Col::new("Kept for", 1, false)],
            rows: rows
                .into_iter()
                .map(|(a, b)| vec![card_blocks::Cell::Text(a.to_string()), card_blocks::Cell::Text(b)])
                .collect(),
            foot: Vec::new(),
            empty: String::new(),
        },
    )
}

/// A plain text box in the card grids.
fn text_box<'a>(theme: Theme, placeholder: &str, value: &str, on_input: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_input)
        .style(inputs::text(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .into()
}

/// A select over `options`; `all` is the label standing for the empty value.
fn select_box<'a>(theme: Theme, options: Vec<String>, value: &str, all: &'a str, on: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    let shown = if value.is_empty() { all.to_string() } else { value.to_string() };
    let none = all.to_string();
    dropdown::form_select(theme, options, Some(shown), move |v: String| on(if v == none { String::new() } else { v }))
        .width(Length::Fill)
        .into()
}

fn options_with(all: &str, values: impl IntoIterator<Item = String>) -> Vec<String> {
    let mut seen: Vec<String> = values.into_iter().collect();
    seen.sort();
    seen.dedup();
    std::iter::once(all.to_string()).chain(seen).collect()
}

fn result_tone(result: &str) -> BadgeTone {
    match result {
        "Failed" => BadgeTone::Negative,
        "Denied" => BadgeTone::Warning,
        _ => BadgeTone::Positive,
    }
}

/// The "Recent failed sign-ins" table (Security).
fn failed_table(state: &State, theme: Theme) -> Element<'_, Message> {
    card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Recent failed sign-ins".into(),
            sub: String::new(),
            buttons: Vec::new(),
            cols: vec![card_blocks::Col::new("When", 1, false), card_blocks::Col::new("User", 1, false), card_blocks::Col::new("IP address", 1, false)],
            rows: state
                .failed
                .iter()
                .map(|f| vec![card_blocks::Cell::Text(f.when.clone()), card_blocks::Cell::Text(f.user.clone()), card_blocks::Cell::Text(f.address.clone())])
                .collect(),
            foot: Vec::new(),
            empty: "No failed sign-ins.".into(),
        },
    )
}

/// Compliance: the access review, who accessed a record, disclosures and
/// data retention.
fn compliance_view(state: &State, theme: Theme) -> Element<'_, Message> {
    use card_blocks::{Cell as C, Col};
    let review = card_blocks::table(
        theme,
        card_blocks::Table {
            title: "User access review".into(),
            sub: "Check each person still needs their access.".into(),
            buttons: vec![("Mark all reviewed".into(), Message::ReviewAll)],
            cols: vec![Col::new("User", 3, false), Col::new("Role", 2, false), Col::new("Last sign-in", 3, false), Col::new("Reviewed", 2, false), Col::new("", 2, true)],
            rows: state
                .people
                .iter()
                .map(|(id, name, role)| {
                    let done = state.reviewed.contains_key(id);
                    vec![
                        C::Text(name.clone()),
                        C::Text(role.clone()),
                        C::Text(state.last_sign_in.get(id).map_or_else(|| "Never".to_string(), |t| t.chars().take(10).collect())),
                        C::Tag(if done { "Reviewed" } else { "Open" }.into(), if done { BadgeTone::Positive } else { BadgeTone::Warning }),
                        if done { C::Text(String::new()) } else { C::Button("Mark reviewed".into(), Message::ReviewUser(*id)) },
                    ]
                })
                .collect(),
            foot: Vec::new(),
            empty: String::new(),
        },
    );
    let form = card_blocks::card(
        theme,
        "Who accessed a record",
        "Choose a record type and, if you like, part of its name or number.",
        card_blocks::grid(
            vec![
                (
                    1,
                    card_blocks::field(
                        theme,
                        "Record type",
                        dropdown::form_select(
                            theme,
                            security::RECORD_TYPES.iter().map(|t| t.to_string()).collect::<Vec<_>>(),
                            Some(state.record_type.clone()),
                            Message::RecordType,
                        )
                        .width(Length::Fill)
                        .into(),
                        1,
                    ),
                ),
                (1, card_blocks::field(theme, "Search", text_box(theme, "e.g. SI-4003", &state.record_query, Message::RecordQuery), 1)),
            ],
            4,
        ),
    );
    let hits = security::who_accessed(&state.log, &state.record_type, &state.record_query);
    let results = card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Access results".into(),
            sub: String::new(),
            buttons: Vec::new(),
            cols: vec![Col::new("When", 2, false), Col::new("User", 2, false), Col::new("Event", 2, false), Col::new("Record", 3, false)],
            rows: hits.iter().map(|r| vec![C::Text(r.time.clone()), C::Text(r.user.clone()), C::Text(r.event.clone()), C::Text(r.entity.clone())]).collect(),
            foot: Vec::new(),
            empty: "No access records found.".into(),
        },
    );
    let disclosures = card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Disclosures".into(),
            sub: "Times records were shared outside the business.".into(),
            buttons: vec![("Add disclosure".into(), Message::AddDisclosure)],
            cols: vec![Col::new("Date", 2, false), Col::new("Shared with", 3, false), Col::new("Record", 3, false), Col::new("Reason", 3, false)],
            rows: state
                .disclosures
                .iter()
                .map(|d| vec![C::Text(d.date.clone()), C::Text(d.shared_with.clone()), C::Text(d.record.clone()), C::Text(d.reason.clone())])
                .collect(),
            foot: Vec::new(),
            empty: "No disclosures recorded.".into(),
        },
    );
    column![review, form, results, disclosures, retention_table(state, theme)].spacing(spacing::SPACE_16).into()
}

/// The Audit Log: a filter card, the event count with Verify integrity and
/// Export CSV, then the table (25 rows to a page).
fn audit_view(state: &State, theme: Theme) -> Element<'_, Message> {
    let f = &state.audit;
    let date = |which: usize, value: &str| -> Element<'_, Message> {
        let open = state.picker.open == Some(which);
        let mut body = column![datepicker::field(theme, value, open, Message::AuditPicker(which))].spacing(spacing::SPACE_6);
        if open {
            body = body.push(datepicker::panel(theme, state.picker, calendar::parse(value), Message::AuditPickerShift, move |d| Message::AuditPick(which, d)));
        }
        body.into()
    };
    let users = options_with("All users", state.log.iter().map(|r| r.user.clone()));
    let events = options_with("All events", state.log.iter().map(|r| r.event.clone()));
    let results = vec!["Any result".to_string(), "Success".into(), "Failed".into(), "Denied".into()];
    let filters = card_blocks::card(
        theme,
        "Filters",
        "",
        card_blocks::grid(
            vec![
                (1, card_blocks::field(theme, "User", select_box(theme, users, &f.user, "All users", |v| Message::AuditField(0, v)), 1)),
                (1, card_blocks::field(theme, "From", date(1, &f.from), 1)),
                (1, card_blocks::field(theme, "To", date(2, &f.to), 1)),
                (1, card_blocks::field(theme, "Event", select_box(theme, events, &f.event, "All events", |v| Message::AuditField(3, v)), 1)),
                (1, card_blocks::field(theme, "Record contains", text_box(theme, "", &f.record, |v| Message::AuditField(4, v)), 1)),
                (1, card_blocks::field(theme, "Result", select_box(theme, results, &f.result, "Any result", |v| Message::AuditField(5, v)), 1)),
            ],
            4,
        ),
    );
    let rows: Vec<&LogRow> = state.log.iter().filter(|r| f.matches(r)).collect();
    let small = |label: &'static str, message: Message| -> Element<'_, Message> {
        button(text(label).size(typography::caption()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_10])
            .style(button_style::outlined(theme, false))
            .on_press(message)
            .into()
    };
    let acts = row![
        text(format!("{} events", rows.len())).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()).width(Length::Fill),
        small("Verify integrity", Message::VerifyIntegrity),
        small("Export CSV", Message::ExportAudit),
    ]
    .spacing(spacing::SPACE_8)
    .align_y(iced::Alignment::Center);
    column![filters, acts, log_table(state, theme, &rows)].spacing(spacing::SPACE_16).into()
}

/// The Change Log: a search box and record type over the table.
fn change_view(state: &State, theme: Theme) -> Element<'_, Message> {
    let types = options_with("All record types", state.log.iter().map(|r| security::record_type(&r.entity).to_string()));
    let rows: Vec<&LogRow> =
        state.log.iter().filter(|r| state.change_type.is_empty() || security::record_type(&r.entity) == state.change_type).collect();
    let bar = row![
        container(search::input(theme, "Search the change log...", &state.log_query, Message::LogQuery)).width(Length::Fixed(spacing::SEARCH_WIDTH * 0.88)),
        container(select_box(theme, types, &state.change_type, "All record types", Message::ChangeType)).width(Length::Fixed(spacing::grown(200.0))),
    ]
    .spacing(spacing::SPACE_8)
    .align_y(iced::Alignment::Center);
    column![bar, log_table(state, theme, &rows)].spacing(spacing::SPACE_16).into()
}

/// The flat log table in a card, 25 rows to a page. The Audit Log has an
/// Event and a Result column; the Change Log an Action and a Detail one.
fn log_table<'a>(state: &'a State, theme: Theme, all: &[&'a LogRow]) -> Element<'a, Message> {
    let change = state.tab == 7;
    let total = all.len();
    let pages = total.div_ceil(LOG_PAGE).max(1);
    let page = state.log_page.min(pages - 1);
    let shown: Vec<&LogRow> = all.iter().skip(page * LOG_PAGE).take(LOG_PAGE).copied().collect();
    let columns = if change {
        vec![
            ColumnDef::new("When", Length::FillPortion(2)),
            ColumnDef::new("Record", Length::FillPortion(3)),
            ColumnDef::new("User", Length::FillPortion(1)),
            ColumnDef::new("Action", Length::FillPortion(2)),
            ColumnDef::new("Field", Length::FillPortion(2)),
            ColumnDef::new("Old value", Length::FillPortion(2)),
            ColumnDef::new("New value", Length::FillPortion(2)),
        ]
    } else {
        vec![
            ColumnDef::new("When", Length::FillPortion(2)),
            ColumnDef::new("User", Length::FillPortion(2)),
            ColumnDef::new("Event", Length::FillPortion(2)),
            ColumnDef::new("Record", Length::FillPortion(3)),
            ColumnDef::new("Result", Length::FillPortion(1)),
        ]
    };
    let rows: Vec<Row> = shown
        .iter()
        .map(|r| {
            if change {
                Row::new(vec![
                    Cell::text(r.time.clone()),
                    Cell::text(r.entity.clone()),
                    Cell::text(r.user.clone()),
                    Cell::text(r.change_action()),
                    Cell::text(dash(&r.field)),
                    Cell::text(dash(&r.old_value)),
                    // A change with no field (a new record) shows what it was set to.
                    Cell::text(if r.field.is_empty() { dash(&r.detail) } else { dash(&r.new_value) }),
                ])
            } else {
                Row::new(vec![
                    Cell::text(r.time.clone()),
                    Cell::text(r.user.clone()),
                    Cell::text(r.event.clone()),
                    Cell::text(if r.entity.is_empty() { "—".to_string() } else { r.entity.clone() }),
                    Cell::status(r.result.clone(), result_tone(&r.result)),
                ])
            }
        })
        .collect();
    let table: Element<'_, Message> = if rows.is_empty() {
        container(labels::muted(
            theme,
            if change {
                "No changes recorded yet. Edit a record and it will appear here."
            } else {
                "No events match these filters."
            },
            typography::label(),
        ))
        .width(Length::Fill)
        .height(Length::Fixed(spacing::grown(96.0)))
        .center_x(Length::Fill)
        .center_y(Length::Fixed(spacing::grown(96.0)))
        .into()
    } else {
        data_table::view_flat(
            theme,
            columns,
            &[true; 7],
            rows,
            None,
            |_, _| Message::LogPage(0),
            |_| Message::LogPage(0),
            move |_| Message::LogPage(page),
            move |_| Message::LogPage(page),
        )
    };
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * LOG_PAGE + 1 },
        to: page * LOG_PAGE + shown.len(),
        total,
        page,
        pages,
        page_size: LOG_PAGE,
        page_sizes: &LOG_PAGE_SIZES,
        on_previous: Message::LogPage(page.saturating_sub(1)),
        on_next: Message::LogPage(page + 1),
        on_page_size: Box::new(|_| Message::LogPage(0)),
    });
    let (title, sub) = if change { ("Change log", "Every change to a record.") } else { ("Audit log", "") };
    let head = container(card_blocks::head::<Message>(theme, title, sub, Vec::new()))
        .padding(iced::Padding { top: spacing::SPACE_20, right: spacing::SPACE_20, bottom: spacing::SPACE_8, left: spacing::SPACE_20 });
    list_page::card(theme, column![head, table].into(), footer)
}

/// A value, or a dash when it is empty.
fn dash(value: &str) -> String {
    if value.is_empty() { "—".to_string() } else { value.to_string() }
}

fn gutter() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

/// The Add/Edit dialog of the template and config lists, when one is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if let (2, Some(draft)) = (state.tab, &state.disclosure) {
        let field = |i: usize, label: &str, placeholder: &str| {
            let _ = placeholder;
            Field::new(label, &draft[i], FieldKind::Text, Box::new(move |v| Message::DisclosureField(i, v))).required()
        };
        return Some(dialogs::form(dialogs::Form {
            theme,
            title: "Add disclosure".into(),
            subtitle: "Record when a record was shared outside the business.".into(),
            fields: vec![field(0, "Date", "YYYY-MM-DD"), field(1, "Shared with", ""), field(2, "Record", ""), field(3, "Reason", "")],
            errors: state.disclosure_errors.clone(),
            cancel: Message::CancelDisclosure,
            save_label: "Save".into(),
            on_save: Message::SaveDisclosure,
        }));
    }
    if state.tab == 3 {
        return templates_view::overlay(&state.templates, theme).map(|e| e.map(Message::Templates));
    }
    if matches!(state.tab, 3..=5) {
        return master_list_view::overlay(&state.list, theme).map(|e| e.map(Message::List));
    }
    None
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let body: Element<'_, Message> = match state.tab {
        2 => compliance_view(state, theme),
        t if group_of(t).is_some() => settings_form(state, group_of(t).unwrap_or(0), theme),
        3 => return templates_view::view(&state.templates, theme).map(Message::Templates),
        4 => {
            let list = master_list_view::view_embedded(&state.list, theme).map(Message::List);
            let note = container(
                text("Use these for emails about invoices, quotations and payment reminders. In the subject and message you can use {customer}, {document_no}, {date}, {amount}, {due_date}, {days_overdue} and {company}.")
                    .size(typography::label())
                    .color(theme.text_primary()),
            )
            .padding([spacing::SPACE_12, spacing::SPACE_16])
            .width(Length::Fill)
            .style(crate::frontend::components::panels::card(theme, crate::frontend::components::states::RADIUS_LG));
            let preview = state
                .list
                .records
                .first()
                .map(|r| email_preview(r.values.get(1).map_or("", String::as_str), r.values.get(2).map_or("", String::as_str)));
            let card: Element<'_, Message> = match preview {
                Some((subject, body)) => card_blocks::card(
                    theme,
                    "Preview",
                    "With sample values",
                    column![text(subject).size(typography::label()).font(fonts::MEDIUM), labels::muted(theme, body, typography::label()),]
                        .spacing(spacing::SPACE_6)
                        .into(),
                ),
                None => labels::muted(theme, "Add a template to see its preview.", typography::label()).into(),
            };
            return column![container(note).padding(iced::Padding { bottom: 0.0, ..gutter() }), list, container(card).padding(gutter())].spacing(spacing::SPACE_12).into();
        }
        5 => config_lists(state, theme),
        7 => change_view(state, theme),
        _ => audit_view(state, theme),
    };
    scrollable(container(body).padding(gutter()).width(Length::Fill)).height(Length::Fill).into()
}

/// Config Lists: payment terms and the fixed values behind accounting
/// rules, as the artifact's two read-only cards.
fn config_lists(state: &State, theme: Theme) -> Element<'_, Message> {
    let terms = card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Payment term options".into(),
            sub: "Edit these under Business Setup.".into(),
            buttons: Vec::new(),
            cols: vec![card_blocks::Col::new("Name", 3, false), card_blocks::Col::new("Days", 1, true)],
            rows: state
                .list
                .records
                .iter()
                .map(|r| {
                    vec![
                        card_blocks::Cell::Text(r.name.clone()),
                        card_blocks::Cell::Text(r.values.first().cloned().unwrap_or_default()),
                    ]
                })
                .collect(),
            foot: Vec::new(),
            empty: "No payment terms yet.".into(),
        },
    );
    let fixed = card_blocks::table(
        theme,
        card_blocks::Table {
            title: "Fixed values".into(),
            sub: "Read only. These drive accounting rules.".into(),
            buttons: Vec::new(),
            cols: vec![card_blocks::Col::new("List", 2, false), card_blocks::Col::new("Values", 4, false)],
            rows: FIXED_VALUES
                .iter()
                .map(|(a, b)| vec![card_blocks::Cell::Text(a.to_string()), card_blocks::Cell::Text(b.to_string())])
                .collect(),
            foot: Vec::new(),
            empty: String::new(),
        },
    );
    row![terms, fixed].spacing(spacing::SPACE_16).align_y(iced::Alignment::Start).into()
}

/// The artifact's read-only "Fixed values".
const FIXED_VALUES: [(&str, &str); 6] = [
    ("Account types", "Asset, Liability, Equity, Revenue, Expense"),
    ("Normal balance", "Debit, Credit"),
    ("Journal voucher types", "Adjustment, Opening Balance, Depreciation, Correction"),
    ("Payment modes", "Cash, Cheque, Online Transfer, Card"),
    ("Shipping methods", "Road, Air, Sea, Courier"),
    ("Entry sources", "Sales, Purchase, Receipt, Payment, Manual"),
];

/// Config lists shows payment terms here; the rest of the lists live in
/// Business Setup.
pub fn config_lists_note() -> &'static str {
    "Payment terms and the fixed values behind accounting rules."
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::master_lists::MasterListRepository;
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
        Ctx { db, company_id: 1, current_user_id: None, export_dir: PathBuf::from("."), uploads_dir: PathBuf::from(".") }
    }

    #[test]
    fn every_tab_builds_in_both_themes() {
        let ctx = ctx();
        let mut state = load(&ctx, 0);
        for tab in 0..TABS.len() {
            update(&mut state, Message::Tab(tab), &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                let _ = overlay(&state, theme);
            }
        }
    }

    #[test]
    fn security_settings_save_validate_and_reach_the_change_log() {
        let ctx = ctx();
        let mut state = load(&ctx, 1);
        update(&mut state, Message::Value("failed_signin_limit".into(), "-2".into()), &ctx);
        update(&mut state, Message::SaveGroup(1), &ctx);
        assert!(state.error.is_some());
        update(&mut state, Message::Value("failed_signin_limit".into(), "3".into()), &ctx);
        update(&mut state, Message::Value("mfa_policy".into(), "Required for everyone".into()), &ctx);
        update(&mut state, Message::SaveGroup(1), &ctx);
        assert_eq!(state.error, None);
        let store = SettingsStore::new(ctx.db.clone());
        assert_eq!(store.get(1, "failed_signin_limit"), "3");
        assert_eq!(store.get(1, "mfa_policy"), "Required for everyone");
        update(&mut state, Message::Tab(7), &ctx);
        assert!(state.log.iter().any(|r| r.entity.contains("mfa_policy")), "{:?}", state.log);
        update(&mut state, Message::LogQuery("failed_signin".into()), &ctx);
        assert!(!state.log.is_empty() && state.log.iter().all(|r| r.entity.contains("failed_signin") || r.detail.contains("failed_signin")));
        update(&mut state, Message::Tab(6), &ctx);
        assert!(!state.log.is_empty(), "the audit log shows everything");
    }

    #[test]
    fn a_template_dialog_and_a_long_log_build_and_page() {
        let ctx = ctx();
        let mut state = load(&ctx, 3);
        update(&mut state, Message::Templates(templates_view::Message::NewTemplate), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some());
            let _: Element<'_, Message> = view(&state, theme);
        }
        let mut state = load(&ctx, 6);
        update(&mut state, Message::LogPage(7), &ctx);
        let _: Element<'_, Message> = view(&state, Theme::Dark);
        assert_eq!(SHOWN.len(), TABS.len());
        let mut seen: Vec<usize> = SHOWN.iter().map(|s| s.1).collect();
        seen.sort();
        assert_eq!(seen, (0..TABS.len()).collect::<Vec<_>>(), "every system tab is shown once");
    }

    #[test]
    fn discarding_reloads_the_saved_values() {
        let ctx = ctx();
        let mut state = load(&ctx, 0);
        update(&mut state, Message::Value("default_tax_rate".into(), "99".into()), &ctx);
        update(&mut state, Message::DiscardGroup(0), &ctx);
        assert_eq!(state.values["default_tax_rate"], "18");
    }

    #[test]
    fn an_email_template_merges_its_fields_with_sample_values() {
        let (subject, body) = email_preview("Invoice {document_no}", "Dear {{customer}}, please pay {amount} by {due_date}. {nope}");
        assert_eq!(subject, "Invoice SI-1001");
        assert_eq!(body, "Dear Al-Noor Textiles, please pay Rs 12,500.00 by 2026-12-10. {nope}");
    }

    #[test]
    fn saving_a_template_list_record_is_in_the_change_log() {
        let ctx = ctx();
        let mut state = load(&ctx, 4);
        update(&mut state, Message::List(master_list_view::Message::Add), &ctx);
        update(&mut state, Message::List(master_list_view::Message::NameChanged("Reminder".into())), &ctx);
        update(&mut state, Message::List(master_list_view::Message::Save), &ctx);
        let repo = MasterListRepository::new(ctx.db.clone());
        assert_eq!(repo.list(1, ListKind::EmailTemplates).unwrap().len(), 1);
        update(&mut state, Message::Tab(7), &ctx);
        assert!(state.log.iter().any(|r| r.entity.contains("Email templates")));
    }

    fn build_all(state: &State) {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(state, theme);
            let _ = overlay(state, theme);
        }
    }

    #[test]
    fn security_lists_failed_sign_ins() {
        let ctx = ctx();
        audit_logs::record_event_at(&ctx.db, None, "auth.sign_in_failed", "", "farhan", "This device", "2026-11-21T09:13:00Z");
        let state = load(&ctx, 1);
        assert_eq!(state.failed.len(), 1);
        assert_eq!(state.failed[0].user, "farhan");
        build_all(&state);
    }

    #[test]
    fn the_access_review_disclosures_and_who_accessed_work() {
        let ctx = ctx();
        let admin_id = AuthService::new(ctx.db.clone()).list_users().unwrap().first().and_then(|u| u.id);
        audit_logs::record_event_at(&ctx.db, admin_id, "record.viewed", "Sale Invoice", "SI-4003", "", "2026-11-21T09:13:00Z");
        audit_logs::record_event_at(&ctx.db, admin_id, "record.viewed", "Customer", "Al-Noor", "", "2026-11-21T09:14:00Z");
        let mut state = load(&ctx, 2);
        build_all(&state);
        if let Some(id) = admin_id {
            assert!(!state.reviewed.contains_key(&id));
            update(&mut state, Message::ReviewUser(id), &ctx);
            assert!(state.reviewed.contains_key(&id));
        }
        update(&mut state, Message::ReviewAll, &ctx);
        assert_eq!(state.reviewed.len(), state.people.len());
        assert_eq!(security::who_accessed(&state.log, &state.record_type, "").len(), 1, "Sale Invoice is the first type");
        update(&mut state, Message::RecordType("Customer".into()), &ctx);
        update(&mut state, Message::RecordQuery("noor".into()), &ctx);
        assert_eq!(security::who_accessed(&state.log, &state.record_type, &state.record_query).len(), 1);
        update(&mut state, Message::AddDisclosure, &ctx);
        update(&mut state, Message::DisclosureField(1, "External auditor".into()), &ctx);
        update(&mut state, Message::SaveDisclosure, &ctx);
        assert!(state.disclosure.is_some() && !state.disclosure_errors.is_empty(), "record and reason are missing");
        build_all(&state);
        update(&mut state, Message::DisclosureField(2, "Trial Balance report".into()), &ctx);
        update(&mut state, Message::DisclosureField(3, "Annual audit".into()), &ctx);
        update(&mut state, Message::SaveDisclosure, &ctx);
        assert!(state.disclosure.is_none());
        assert_eq!(state.disclosures.len(), 1);
        build_all(&state);
    }

    #[test]
    fn the_audit_log_filters_verifies_and_exports() {
        let ctx = ctx();
        audit_logs::record_event_at(&ctx.db, None, "auth.sign_in", "", "", "", "2026-11-19T08:10:00Z");
        audit_logs::record_event_at(&ctx.db, None, "auth.sign_in_failed", "", "farhan", "", "2026-11-21T09:13:00Z");
        let mut state = load(&ctx, 6);
        assert_eq!(state.log.len(), 2);
        update(&mut state, Message::AuditField(5, "Failed".into()), &ctx);
        assert_eq!(state.log.iter().filter(|r| state.audit.matches(r)).count(), 1);
        update(&mut state, Message::AuditPicker(1), &ctx);
        build_all(&state);
        update(&mut state, Message::AuditPick(1, chrono::NaiveDate::from_ymd_opt(2026, 11, 22)), &ctx);
        assert_eq!(state.audit.from, "2026-11-22");
        assert_eq!(state.log.iter().filter(|r| state.audit.matches(r)).count(), 0, "the failed one is before the from date");
        build_all(&state);
        update(&mut state, Message::VerifyIntegrity, &ctx);
        assert!(state.message.as_deref().unwrap_or("").starts_with("Integrity verified: 2 events"), "{:?}", state.message);
        let dir = std::env::temp_dir().join(format!("mb-audit-{}", std::process::id()));
        let exporting = Ctx { export_dir: dir.clone(), ..ctx.clone() };
        update(&mut state, Message::AuditField(5, String::new()), &exporting);
        update(&mut state, Message::AuditField(1, String::new()), &exporting);
        update(&mut state, Message::ExportAudit, &exporting);
        let csv = std::fs::read_to_string(dir.join("audit_log.csv")).unwrap();
        assert!(csv.starts_with("When,User,Event,Record,Result") && csv.contains("Failed sign in"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_change_log_narrows_by_record_type() {
        let ctx = ctx();
        audit_logs::record_change(&ctx.db, None, "document_saved", "Sale Invoice", "SI-1", "Posted");
        audit_logs::record_change(&ctx.db, None, "list_saved", "Customer", "Al-Noor", "Edited");
        let mut state = load(&ctx, 7);
        update(&mut state, Message::ChangeType("Customer".into()), &ctx);
        build_all(&state);
        assert_eq!(state.log.iter().filter(|r| security::record_type(&r.entity) == state.change_type).count(), 1);
    }
}
