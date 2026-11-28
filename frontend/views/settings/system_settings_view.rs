//! The system side of Settings: the saved settings (business, security and
//! compliance), document and email templates, and the Audit Log and Change
//! Log. Users and the company page are separate screens.

use std::collections::HashMap;

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Element, Length};

use crate::backend::audit::audit_logs::{self, AuditFilter, LogRow};
use crate::backend::audit::security::{self, Disclosure, FailedSignIn};
use crate::backend::reports::document_print::{self, PageSetup, PrintOptions};
use crate::backend::services::auth_service::AuthService;
use crate::database::exports::csv;
use crate::backend::master_lists::settings_store::{SettingsStore, SETTINGS};
use crate::backend::master_lists::ListKind;
use crate::backend::notifications::templates::render;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{calendar, datepicker, dialogs, tabs};
use crate::frontend::components::record_drawer::{Field, FieldKind};
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::{
    button as button_style, card_blocks, dropdown, fonts, inputs, labels, list_page, search, spacing, typography,
};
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
    /// 0 Library, 1 Print & PDF.
    pub tpl_sub: usize,
    pub tpl_draft: Option<TemplateDraft>,
    pub tpl_errors: Vec<String>,
}

/// The Print & PDF designer's unsaved choices for one template record.
#[derive(Debug, Clone, PartialEq)]
pub struct TemplateDraft {
    pub id: i64,
    pub name: String,
    pub size: String,
    pub orientation: String,
    /// Top, right, bottom, left margins in millimetres, as typed.
    pub margins: [String; 4],
    pub font_size: String,
    pub copies: String,
    pub header: String,
    pub footer: String,
}

impl TemplateDraft {
    fn options(&self) -> PrintOptions {
        let number = |v: &str, d: f32| v.trim().parse::<f32>().unwrap_or(d);
        PrintOptions {
            size: self.size.clone(),
            landscape: self.orientation == "Landscape",
            header: self.header.clone(),
            footer: self.footer.clone(),
            margins_mm: [number(&self.margins[0], -1.0), number(&self.margins[1], -1.0), number(&self.margins[2], -1.0), number(&self.margins[3], -1.0)],
            font_size: number(&self.font_size, 0.0),
            copies: self.copies.trim().parse().unwrap_or(0),
            ..PrintOptions::default()
        }
    }
}

/// The page sizes the designer offers.
pub const PAGE_SIZES: [&str; 6] = ["A3", "A4", "A5", "Letter", "Thermal 80mm", "Thermal 58mm"];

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
    TemplateSub(usize),
    TemplatePick(String),
    /// Designer field: 0 size, 1 orientation, 2..=5 margins, 6 font size, 7 copies.
    TemplateField(usize, String),
    SaveTemplate,
    DiscardTemplate,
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
    open_tab(&mut state, ctx);
    state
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
            state.list = master_list_view::load(ctx, ListKind::PrintTemplates);
            state.tpl_draft = None;
            state.tpl_errors.clear();
            if state.tpl_sub == 1 {
                pick_template(state, ctx, None);
            }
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

/// Loads the designer's draft for the template named `name` (the first when
/// none is given or found).
fn pick_template(state: &mut State, ctx: &Ctx, name: Option<&str>) {
    let record = name
        .and_then(|n| state.list.records.iter().find(|r| r.name == n))
        .or_else(|| state.list.records.first());
    state.tpl_errors.clear();
    state.tpl_draft = record.and_then(|r| {
        let id = r.id?;
        let setup = document_print::page_setup(&ctx.db, id);
        let value = |i: usize| r.values.get(i).cloned().unwrap_or_default();
        let mm = |v: f32| format!("{v}");
        Some(TemplateDraft {
            id,
            name: r.name.clone(),
            size: Some(value(6)).filter(|v| PAGE_SIZES.contains(&v.as_str())).unwrap_or_else(|| if value(6) == "Thermal" { "Thermal 80mm".into() } else { "A4".into() }),
            orientation: Some(value(7)).filter(|v| !v.is_empty()).unwrap_or_else(|| "Portrait".into()),
            margins: setup.margins_mm.map(mm),
            font_size: mm(setup.font_size),
            copies: setup.copies.to_string(),
            header: value(1),
            footer: value(2),
        })
    });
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
            for s in SETTINGS[group].1 {
                let value = state.values.get(s.key).cloned().unwrap_or_default();
                if let Err(err) = store.set(ctx.company_id, s.key, &value) {
                    state.error = Some(err.to_string());
                    state.message = None;
                    return;
                }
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
        Message::TemplateSub(sub) => {
            state.tpl_sub = sub.min(1);
            state.error = None;
            if sub == 1 {
                pick_template(state, ctx, None);
            }
        }
        Message::TemplatePick(name) => pick_template(state, ctx, Some(&name)),
        Message::TemplateField(i, value) => {
            if let Some(d) = state.tpl_draft.as_mut() {
                match i {
                    0 => d.size = value,
                    1 => d.orientation = value,
                    2..=5 => d.margins[i - 2] = value,
                    6 => d.font_size = value,
                    _ => d.copies = value,
                }
                state.tpl_errors.clear();
            }
        }
        Message::DiscardTemplate => {
            let name = state.tpl_draft.as_ref().map(|d| d.name.clone());
            pick_template(state, ctx, name.as_deref());
            state.message = Some("Changes discarded".into());
        }
        Message::SaveTemplate => save_template(state, ctx),
        Message::LogPage(page) => state.log_page = page,
        Message::List(inner) => master_list_view::update(&mut state.list, inner, ctx),
        Message::LogQuery(query) => {
            state.log_query = query;
            state.log_page = 0;
            refresh_log(state, ctx);
        }
    }
}

/// Saves the designer's draft: the size and orientation on the template
/// record, the margins, text size and copies in the page setup.
fn save_template(state: &mut State, ctx: &Ctx) {
    let Some(draft) = state.tpl_draft.clone() else { return };
    let options = draft.options();
    let problems = document_print::page_problems(&options);
    if !problems.is_empty() {
        state.tpl_errors = problems;
        return;
    }
    let setup = PageSetup { margins_mm: options.margins_mm, font_size: options.font_size, copies: options.copies };
    let repo = crate::backend::master_lists::MasterListRepository::new(ctx.db.clone());
    let Some(mut record) = state.list.records.iter().find(|r| r.id == Some(draft.id)).cloned() else { return };
    record.values.resize(record.list.fields().len(), String::new());
    record.values[6] = draft.size.clone();
    record.values[7] = draft.orientation.clone();
    let result = repo
        .save(&record)
        .and_then(|_| document_print::save_page_setup(&ctx.db, draft.id, &draft.size, options.landscape, setup));
    match result {
        Ok(()) => {
            crate::backend::audit::audit_logs::record_change(&ctx.db, None, "template_saved", "Template", &record.name, "Page setup");
            state.list = master_list_view::load(ctx, ListKind::PrintTemplates);
            pick_template(state, ctx, Some(&draft.name));
            state.message = Some("Template saved".into());
        }
        Err(err) => state.tpl_errors = err.to_string().lines().map(String::from).collect(),
    }
}

/// The merged text of an email template, with sample values.
pub fn email_preview(subject: &str, body: &str) -> (String, String) {
    let sample: HashMap<String, String> = [
        ("customer", "Al-Noor Textiles"),
        ("number", "SI-1001"),
        ("amount", "Rs 12,500.00"),
        ("due", "2026-12-10"),
    ]
    .iter()
    .map(|(k, v)| (k.to_string(), v.to_string()))
    .collect();
    (render(subject, &sample), render(body, &sample))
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
        let wide = s.key == "notification_emails";
        if s.key == "allowed_ips" {
            let fixed = text_input("", "24 hours after sign-in")
                .style(inputs::text(theme))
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
    let b = button(text(label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_16]);
    if primary {
        b.style(button_style::primary(theme)).on_press(message).into()
    } else {
        b.style(button_style::outlined(theme, false)).on_press(message).into()
    }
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
                        C::Text(state.last_sign_in.get(id).cloned().unwrap_or_else(|| "Never".into())),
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
            ColumnDef::new("Record", Length::FillPortion(2)),
            ColumnDef::new("User", Length::FillPortion(1)),
            ColumnDef::new("Action", Length::FillPortion(2)),
            ColumnDef::new("Detail", Length::FillPortion(3)),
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
                    Cell::text(r.event.clone()),
                    Cell::text(if r.detail.is_empty() { "—".to_string() } else { r.detail.clone() }),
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
            &[true; 5],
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
    if state.tab == 3 && state.tpl_sub == 1 {
        return None;
    }
    if matches!(state.tab, 3..=5) {
        return master_list_view::overlay(&state.list, theme).map(|e| e.map(Message::List));
    }
    None
}

/// The Templates tab: Library (the list) and Print & PDF (the designer).
fn templates_page<'a>(state: &State, theme: Theme, content: Element<'a, Message>) -> Element<'a, Message> {
    let tabs = tabs::segmented(theme, &[("Library".to_string(), None), ("Print & PDF".to_string(), None)], state.tpl_sub, Message::TemplateSub);
    column![
        container(row![tabs, Space::with_width(Length::Fill)]).padding(iced::Padding { bottom: spacing::SPACE_12, ..gutter() }),
        content,
    ]
    .into()
}

/// Print & PDF: pick a template, set its page and see the page at its real
/// proportions.
fn designer(state: &State, theme: Theme) -> Element<'_, Message> {
    let Some(d) = &state.tpl_draft else {
        return container(labels::muted(theme, "There are no templates yet. Open the Library and add one.", typography::label())).padding(gutter()).into();
    };
    let names: Vec<String> = state.list.records.iter().map(|r| r.name.clone()).collect();
    let select = |options: Vec<String>, value: &str, i: usize| -> Element<'_, Message> {
        dropdown::form_select(theme, options, Some(value.to_string()), move |v: String| Message::TemplateField(i, v)).width(Length::Fill).into()
    };
    let number = |value: &str, i: usize| text_box(theme, "", value, move |v| Message::TemplateField(i, v));
    let options = d.options();
    let thermal = d.size.starts_with("Thermal");
    let (pw, ph) = pdf_size_mm(&options);
    let (aw, ah) = document_print::printable_area_mm(&options);
    let read_only = |value: String| -> Element<'_, Message> {
        text_input("", &value).style(inputs::text(theme)).size(typography::form_input()).padding([spacing::SPACE_10, spacing::SPACE_12]).width(Length::Fill).into()
    };
    let record_type = state.list.records.iter().find(|r| r.id == Some(d.id)).and_then(|r| r.values.first().cloned()).unwrap_or_default();
    let template = card_blocks::card(
        theme,
        "Template",
        &record_type,
        card_blocks::grid(
            vec![(
                2,
                card_blocks::field(
                    theme,
                    "Template",
                    dropdown::form_select(theme, names, Some(d.name.clone()), Message::TemplatePick).width(Length::Fill).into(),
                    1,
                ),
            )],
            4,
        ),
    );
    let hint = |value: &str| labels::muted(theme, value.to_string(), typography::caption());
    fn field<'b>(theme: Theme, label: &str, body: Element<'b, Message>) -> (u16, Element<'b, Message>) {
        (1, card_blocks::field(theme, label, body, 1))
    }
    let setup = card_blocks::card(
        theme,
        "Page setup and print settings",
        "Applies to every PDF made from this template.",
        card_blocks::grid(
            vec![
                field(theme, "Page size", column![select(PAGE_SIZES.iter().map(|v| v.to_string()).collect(), &d.size, 0), hint("Thermal receipts grow to fit the content.")].spacing(spacing::SPACE_6).into()),
                field(
                    theme,
                    "Orientation",
                    if thermal { column![read_only("Portrait".into()), hint("Thermal paper is always portrait.")].spacing(spacing::SPACE_6).into() } else { select(vec!["Portrait".into(), "Landscape".into()], &d.orientation, 1) },
                ),
                field(theme, "Top margin (mm)", number(&d.margins[0], 2)),
                field(theme, "Right margin (mm)", number(&d.margins[1], 3)),
                field(theme, "Bottom margin (mm)", number(&d.margins[2], 4)),
                field(theme, "Left margin (mm)", number(&d.margins[3], 5)),
                field(theme, "Font size (pt)", column![number(&d.font_size, 6), hint("From 5 to 30.")].spacing(spacing::SPACE_6).into()),
                field(theme, "Copies per print", column![number(&d.copies, 7), hint("1 to 5. Extra copies are marked Copy 1, Copy 2 and so on.")].spacing(spacing::SPACE_6).into()),
                field(theme, "Paper size", read_only(format!("{pw:.0} x {ph:.0} mm"))),
                field(theme, "Printable area", read_only(format!("{aw} x {ah} mm"))),
            ],
            4,
        ),
    );
    let small = |label: &'static str, message: Message, primary: bool| -> Element<'_, Message> {
        let b = button(text(label).size(typography::caption()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_10]).on_press(message);
        if primary { b.style(button_style::primary(theme)).into() } else { b.style(button_style::outlined(theme, false)).into() }
    };
    let mut page = column![template].spacing(spacing::SPACE_16);
    if !state.tpl_errors.is_empty() {
        page = page.push(error_card(theme, &state.tpl_errors.join("\n")));
    }
    page = page
        .push(
            row![
                Space::with_width(Length::Fill),
                small("Back to library", Message::TemplateSub(0), false),
                small("Discard changes", Message::DiscardTemplate, false),
                small("Save template", Message::SaveTemplate, true),
            ]
            .spacing(spacing::SPACE_8),
        )
        .push(setup);
    page = page.push(page_preview(theme, d, &options));
    scrollable(container(page).padding(iced::Padding { top: 0.0, ..gutter() }).width(Length::Fill)).height(Length::Fill).into()
}

/// The paper's size in millimetres for the options.
fn pdf_size_mm(options: &PrintOptions) -> (f32, f32) {
    crate::backend::reports::pdf::PageSpec::named(&options.size, options.landscape, 40).size_mm()
}

/// The widest the preview page is drawn.
const PREVIEW_WIDTH: f32 = 560.0;

/// A sample page at its real proportions: margins as padding, the header,
/// a few lines and the footer at the chosen text size.
fn page_preview<'a>(theme: Theme, d: &'a TemplateDraft, options: &PrintOptions) -> Element<'a, Message> {
    let (pw, ph) = pdf_size_mm(options);
    let scale = spacing::grown(PREVIEW_WIDTH) / pw.max(1.0);
    let [top, right, bottom, left] = options.margins_mm.map(|m| m.max(0.0) * scale);
    let size = (options.font_size.max(5.0) / crate::backend::reports::pdf::MM * scale).max(spacing::SPACE_8);
    let line = |value: String| text(value).size(size).color(theme.text_primary());
    let mut lines = column![].spacing(size * 0.4);
    if !d.header.trim().is_empty() {
        lines = lines.push(line(d.header.clone()).font(fonts::SEMIBOLD));
    }
    for sample in ["Sale Invoice SI-1001", "Customer: Al-Noor Textiles", "Date: 2026-11-28", "Bedsheet set x 4      12,500.00", "Total Amount: 12,500.00"] {
        lines = lines.push(line(sample.to_string()));
    }
    if !d.footer.trim().is_empty() {
        lines = lines.push(line(d.footer.clone()).font(fonts::MEDIUM));
    }
    let sheet = container(lines)
        .padding(iced::Padding { top, right, bottom, left })
        .width(Length::Fixed(spacing::grown(PREVIEW_WIDTH)))
        .height(Length::Fixed(ph * scale))
        .clip(true)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(iced::Background::Color(theme.surface())),
            border: crate::frontend::components::borders::card(theme, crate::frontend::components::states::RADIUS_MD),
            ..Default::default()
        });
    card_blocks::card(theme, "Preview", "Shows the page at its real proportions.", container(sheet).center_x(Length::Fill).into())
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let body: Element<'_, Message> = match state.tab {
        2 => compliance_view(state, theme),
        t if group_of(t).is_some() => settings_form(state, group_of(t).unwrap_or(0), theme),
        3 if state.tpl_sub == 1 => return templates_page(state, theme, designer(state, theme)),
        3 | 4 => {
            let list = master_list_view::view_embedded(&state.list, theme).map(Message::List);
            if state.tab == 3 {
                return templates_page(state, theme, list);
            }
            if state.tab == 4 {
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
                        column![
                            text(subject).size(typography::label()).font(fonts::MEDIUM),
                            labels::muted(theme, body, typography::label()),
                        ]
                        .spacing(spacing::SPACE_6)
                        .into(),
                    ),
                    None => labels::muted(theme, "Add a template to see its preview.", typography::label()).into(),
                };
                return column![list, container(card).padding(gutter())].spacing(spacing::SPACE_12).into();
            }
            return list;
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
        update(&mut state, Message::List(master_list_view::Message::Add), &ctx);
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
        let (subject, body) = email_preview("Invoice {{number}}", "Dear {{customer}}, please pay {{amount}} by {{due}}.");
        assert_eq!(subject, "Invoice SI-1001");
        assert_eq!(body, "Dear Al-Noor Textiles, please pay Rs 12,500.00 by 2026-12-10.");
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

    #[test]
    fn the_print_designer_saves_page_setup_and_refuses_bad_values() {
        let ctx = ctx();
        let repo = MasterListRepository::new(ctx.db.clone());
        let mut record = crate::backend::master_lists::MasterRecord::new(1, ListKind::PrintTemplates);
        record.name = "Standard invoice".into();
        record.values[0] = "Invoice".into();
        record.values[6] = "A4".into();
        record.values[7] = "Portrait".into();
        let saved = repo.save(&record).unwrap();
        let mut state = load(&ctx, 3);
        update(&mut state, Message::TemplateSub(1), &ctx);
        assert_eq!(state.tpl_draft.as_ref().unwrap().name, "Standard invoice");
        build_all(&state);
        update(&mut state, Message::TemplateField(0, "Letter".into()), &ctx);
        update(&mut state, Message::TemplateField(1, "Landscape".into()), &ctx);
        update(&mut state, Message::TemplateField(2, "99".into()), &ctx);
        update(&mut state, Message::SaveTemplate, &ctx);
        assert!(state.tpl_errors.iter().any(|e| e.contains("Top margin")), "{:?}", state.tpl_errors);
        build_all(&state);
        update(&mut state, Message::TemplateField(2, "10".into()), &ctx);
        update(&mut state, Message::TemplateField(7, "3".into()), &ctx);
        update(&mut state, Message::SaveTemplate, &ctx);
        assert!(state.tpl_errors.is_empty(), "{:?}", state.tpl_errors);
        let after = repo.list(1, ListKind::PrintTemplates).unwrap();
        assert_eq!((after[0].values[6].as_str(), after[0].values[7].as_str()), ("Letter", "Landscape"));
        let setup = document_print::page_setup(&ctx.db, saved.id.unwrap());
        assert_eq!((setup.margins_mm[0], setup.copies), (10.0, 3));
        update(&mut state, Message::TemplateField(6, "50".into()), &ctx);
        update(&mut state, Message::DiscardTemplate, &ctx);
        assert_eq!(state.tpl_draft.as_ref().unwrap().font_size, "9");
        update(&mut state, Message::TemplateSub(0), &ctx);
        build_all(&state);
    }
}
