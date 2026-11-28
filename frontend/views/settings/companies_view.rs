//! Companies and sub-companies: the company structure as a tree (parents
//! above their sub-companies, expand and collapse, search), an add and edit
//! form with the parent company, and switching which company the rest of the
//! app works in.

use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Element, Length};

use crate::backend::accounting::parties::initials;
use crate::backend::organization::companies::Company;
use crate::backend::organization::company_profiles::{CompanyProfile, CompanyProfileRepository, TreeRow};
use crate::backend::services::organization_service::OrganizationService;
use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::record_drawer::{self, Action, Field, FieldKind, Kind as ButtonKind};
use crate::frontend::components::{
    button as button_style, card_blocks, dialogs, fonts, icons, labels, list_page, search, spacing, table, typography,
};
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, Default)]
pub struct State {
    pub companies: Vec<Company>,
    pub rows: Vec<TreeRow>,
    pub collapsed: Vec<i64>,
    pub search: String,
    pub name_input: String,
    /// The company whose details are open in the drawer.
    pub drawer: Option<i64>,
    /// The company the rest of the app works in.
    pub current: i64,
    /// The company open in the form: `Some(0)` is a new one.
    pub editing: Option<i64>,
    pub draft: CompanyProfile,
    pub draft_name: String,
    pub error: Option<String>,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub enum Message {
    NameChanged(String),
    Create,
    Switch(i64),
    SearchChanged(String),
    Toggle(i64),
    Edit(i64),
    Add,
    Cancel,
    Field(FieldId, String),
    Parent(String),
    ClearParent,
    Save,
    Open(i64),
    CloseDrawer,
    ExpandAll,
    CollapseAll,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldId {
    Name,
    Code,
    Ntn,
    City,
    Phone,
    Email,
    Address,
    Status,
}

impl State {
    /// The last success message, for the toast.
    pub fn message(&self) -> Option<String> {
        self.message.clone()
    }
}

pub enum Event {
    None,
    Switched(i64),
}

fn rebuild(state: &mut State, ctx: &Ctx) {
    let pairs: Vec<(i64, String)> = state
        .companies
        .iter()
        .filter_map(|c| c.id.map(|id| (id, c.name.clone())))
        .collect();
    match CompanyProfileRepository::new(ctx.db.clone()).tree(&pairs, &state.collapsed) {
        Ok(rows) => state.rows = rows,
        Err(err) => state.error = Some(err.to_string()),
    }
}

pub fn load(ctx: &Ctx) -> State {
    let mut state = State { current: ctx.company_id, ..State::default() };
    match OrganizationService::new(ctx.db.clone()).list_companies() {
        Ok(companies) => state.companies = companies,
        Err(err) => state.error = Some(err.to_string()),
    }
    rebuild(&mut state, ctx);
    state
}

fn visible(state: &State) -> Vec<&TreeRow> {
    let query = state.search.trim().to_lowercase();
    state
        .rows
        .iter()
        .filter(|r| {
            query.is_empty()
                || r.name.to_lowercase().contains(&query)
                || r.profile.code.to_lowercase().contains(&query)
                || r.profile.city.to_lowercase().contains(&query)
        })
        .collect()
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) -> Event {
    match message {
        Message::NameChanged(value) => state.name_input = value,
        Message::Create => {
            let service = OrganizationService::new(ctx.db.clone());
            match service.create_company(state.name_input.clone(), "USD") {
                Ok(created) => {
                    state.companies.push(created);
                    state.companies.sort_by(|a, b| a.name.cmp(&b.name));
                    state.name_input.clear();
                    state.error = None;
                    rebuild(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Switch(company_id) => {
            state.current = company_id;
            state.drawer = None;
            return Event::Switched(company_id);
        }
        Message::Open(id) => state.drawer = Some(id),
        Message::CloseDrawer => state.drawer = None,
        Message::ExpandAll => {
            state.collapsed.clear();
            rebuild(state, ctx);
        }
        Message::CollapseAll => {
            state.collapsed = state.rows.iter().filter(|r| r.has_children).map(|r| r.company_id).collect();
            rebuild(state, ctx);
        }
        Message::SearchChanged(value) => state.search = value,
        Message::Toggle(id) => {
            if let Some(i) = state.collapsed.iter().position(|c| *c == id) {
                state.collapsed.remove(i);
            } else {
                state.collapsed.push(id);
            }
            rebuild(state, ctx);
        }
        Message::Edit(id) => {
            state.drawer = None;
            if let Ok(profile) = CompanyProfileRepository::new(ctx.db.clone()).get(id) {
                state.draft = profile;
                state.draft_name = state
                    .companies
                    .iter()
                    .find(|c| c.id == Some(id))
                    .map(|c| c.name.clone())
                    .unwrap_or_default();
                state.editing = Some(id);
                state.error = None;
                state.message = None;
            }
        }
        Message::Add => {
            state.draft = CompanyProfile::new(0);
            state.draft_name.clear();
            state.editing = Some(0);
            state.error = None;
            state.message = None;
        }
        Message::Cancel => state.editing = None,
        Message::Field(field, value) => match field {
            FieldId::Name => state.draft_name = value,
            FieldId::Code => state.draft.code = value,
            FieldId::Ntn => state.draft.ntn = value,
            FieldId::City => state.draft.city = value,
            FieldId::Phone => state.draft.phone = value,
            FieldId::Email => state.draft.email = value,
            FieldId::Address => state.draft.address = value,
            FieldId::Status => state.draft.status = value,
        },
        Message::Parent(label) => {
            state.draft.parent_id = label.split(" · ").next().and_then(|id| id.parse().ok());
        }
        Message::ClearParent => state.draft.parent_id = None,
        Message::Save => {
            let service = OrganizationService::new(ctx.db.clone());
            let repo = CompanyProfileRepository::new(ctx.db.clone());
            let Some(editing) = state.editing else {
                return Event::None;
            };
            let id = if editing == 0 {
                match service.create_company(state.draft_name.clone(), "USD") {
                    Ok(created) => {
                        let id = created.id.unwrap_or_default();
                        state.companies.push(created);
                        id
                    }
                    Err(err) => {
                        state.error = Some(err.to_string());
                        return Event::None;
                    }
                }
            } else {
                if let Some(company) = state.companies.iter_mut().find(|c| c.id == Some(editing)) {
                    company.name = state.draft_name.clone();
                    if let Err(err) = service.update_company(company) {
                        state.error = Some(err.to_string());
                        return Event::None;
                    }
                }
                editing
            };
            state.draft.company_id = id;
            match repo.save(&state.draft) {
                Ok(()) => {
                    state.message = Some(format!("{} saved.", state.draft_name));
                    state.error = None;
                    state.editing = None;
                    state.companies.sort_by(|a, b| a.name.cmp(&b.name));
                    rebuild(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
    }
    Event::None
}

const NONE_LABEL: &str = "None (top level)";

fn name_of(state: &State, id: i64) -> String {
    state.companies.iter().find(|c| c.id == Some(id)).map(|c| c.name.clone()).unwrap_or_default()
}

fn sub_line(state: &State, r: &TreeRow) -> String {
    let kids = state.rows.iter().filter(|x| x.profile.parent_id == Some(r.company_id)).count();
    let place = match r.profile.parent_id {
        Some(p) => format!("Under {}", name_of(state, p)),
        None => "Top level".to_string(),
    };
    let code = if r.profile.code.is_empty() { "—".to_string() } else { r.profile.code.clone() };
    format!("{code} · {place} · {kids} sub-companies")
}

/// One row of the tree (`.tr`): the chevron, the name with its sub line,
/// the status pill and Details.
fn tree_row<'a>(state: &'a State, r: &'a TreeRow, theme: Theme) -> Element<'a, Message> {
    let collapsed = state.collapsed.contains(&r.company_id);
    let toggle: Element<'a, Message> = if r.has_children {
        button_style::icon_tool(
            theme,
            if collapsed { icons::TREE_COLLAPSED } else { icons::TREE_EXPANDED },
            if collapsed { "Expand" } else { "Collapse" },
            Message::Toggle(r.company_id),
            false,
        )
    } else {
        Space::with_width(Length::Fixed(spacing::ICON_BUTTON_SIZE)).into()
    };
    let mut title = row![text(r.name.clone()).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary())]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center);
    if r.company_id == state.current {
        title = title.push(badges::status_pill(theme, "Current", BadgeTone::Neutral));
    }
    let tone = if r.profile.status == "Active" { BadgeTone::Positive } else { BadgeTone::Neutral };
    let line = row![
        Space::with_width(Length::Fixed(r.depth as f32 * (spacing::SPACE_24 + spacing::SPACE_4))),
        toggle,
        column![title, labels::muted(theme, sub_line(state, r), typography::caption())].spacing(spacing::SPACE_2).width(Length::Fill),
        badges::status_pill(theme, r.profile.status.clone(), tone),
        button(text("Details").size(typography::caption()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_10])
            .style(button_style::outlined(theme, false))
            .on_press(Message::Open(r.company_id)),
    ]
    .spacing(spacing::SPACE_12)
    .align_y(Alignment::Center);
    container(line).padding([spacing::SPACE_10, 0.0]).width(Length::Fill).into()
}

pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    let add = button(
        row![
            icons::icon(icons::ADD).size(typography::label()),
            text("Add Sub-company").size(typography::caption()).font(fonts::MEDIUM).wrapping(iced::widget::text::Wrapping::None),
        ]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_12])
    .style(button_style::primary(theme))
    .on_press(Message::Add);
    let bar = row![
        container(search::input(theme, "Search companies...", &state.search, Message::SearchChanged))
            .width(Length::Fixed(spacing::SEARCH_WIDTH * 0.88)),
        Space::with_width(Length::Fill),
        list_page::tool_button(theme, "Expand all", Message::ExpandAll),
        list_page::tool_button(theme, "Collapse all", Message::CollapseAll),
        add,
    ]
    .spacing(spacing::SPACE_8)
    .align_y(Alignment::Center);
    let rows = visible(state);
    let mut tree = column![].spacing(0);
    if rows.is_empty() {
        tree = tree.push(labels::muted(theme, "No companies match.", typography::label()));
    }
    let last = rows.len().saturating_sub(1);
    for (i, r) in rows.into_iter().enumerate() {
        tree = tree.push(tree_row(state, r, theme));
        if i != last {
            tree = tree.push(table::divider_line_full(theme));
        }
    }
    let mut content = column![
        bar,
        card_blocks::card(
            theme,
            "Company tree",
            &format!("Current company: {}", name_of(state, state.current)),
            tree.into()
        ),
    ]
    .spacing(spacing::SPACE_16);
    if let Some(error) = &state.error {
        if state.editing.is_none() {
            content = content.push(text(error.clone()).color(theme.negative_front()));
        }
    }
    scrollable(
        container(column![list_page::title_block(theme, "Companies", "Company records and sub-companies."), content])
            .padding(iced::Padding {
                top: 0.0,
                right: spacing::page_gutter(),
                bottom: spacing::page_gutter(),
                left: spacing::page_gutter(),
            })
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// The details drawer, or the Add/Edit dialog when one is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    if state.editing.is_some() {
        return Some(form_dialog(state, theme));
    }
    let id = state.drawer?;
    let r = state.rows.iter().find(|r| r.company_id == id)?;
    let p = &r.profile;
    let parent = p.parent_id.map(|x| name_of(state, x)).unwrap_or_else(|| NONE_LABEL.to_string());
    let is_current = id == state.current;
    let actions = vec![
        Action::new(if is_current { "Current company" } else { "Set as current" }, ButtonKind::Primary, if is_current { Message::CloseDrawer } else { Message::Switch(id) }),
        Action::new("Edit", ButtonKind::Outline, Message::Edit(id)),
    ];
    let tone = if p.status == "Active" { BadgeTone::Positive } else { BadgeTone::Neutral };
    Some(record_drawer::details(record_drawer::Details {
        theme,
        title: "Company Details".into(),
        initials: initials(&r.name),
        name: r.name.clone(),
        subtitle: format!("Company · {}", if p.code.is_empty() { "—" } else { &p.code }),
        aside: [(icons::CALENDAR, p.city.clone()), (icons::FILE_PLAIN, p.phone.clone())].into_iter().filter(|(_, v)| !v.is_empty()).collect(),
        info_title: "Company Info".into(),
        info: vec![
            ("Code".into(), p.code.clone()),
            ("NTN".into(), p.ntn.clone()),
            ("City".into(), p.city.clone()),
            ("Phone".into(), p.phone.clone()),
            ("Email".into(), p.email.clone()),
            ("Parent".into(), parent),
            ("Address".into(), p.address.clone()),
        ],
        status: Some((p.status.clone(), tone)),
        tabs: Vec::new(),
        active_tab: 0,
        on_tab: Box::new(|_| Message::CloseDrawer),
        on_next: Message::CloseDrawer,
        tiles: Vec::new(),
        actions,
        on_expand: Message::CloseDrawer,
        on_close: Message::CloseDrawer,
    }))
}

fn form_dialog(state: &State, theme: Theme) -> Element<'_, Message> {
    let d = &state.draft;
    let adding = state.editing == Some(0);
    let text_f = |label: &str, value: &str, which: FieldId, wide: bool, required: bool| {
        let f = Field::new(label, value, FieldKind::Text, Box::new(move |v| Message::Field(which, v)));
        let f = if wide { f.wide() } else { f };
        if required { f.required() } else { f }
    };
    let mut parents = vec![NONE_LABEL.to_string()];
    parents.extend(
        state
            .companies
            .iter()
            .filter(|c| c.id.is_some() && c.id != state.editing.filter(|e| *e != 0))
            .map(|c| format!("{} · {}", c.id.unwrap_or_default(), c.name)),
    );
    let parent_value = d
        .parent_id
        .map(|id| format!("{id} · {}", name_of(state, id)))
        .unwrap_or_else(|| NONE_LABEL.to_string());
    let mut fields = vec![
        text_f("Company Name", &state.draft_name, FieldId::Name, false, true),
        text_f("Code", &d.code, FieldId::Code, false, true),
        text_f("NTN", &d.ntn, FieldId::Ntn, false, false),
        text_f("City", &d.city, FieldId::City, false, false),
        text_f("Contact Phone", &d.phone, FieldId::Phone, false, false),
        text_f("Email", &d.email, FieldId::Email, false, false),
        Field::new("Parent Company", &parent_value, FieldKind::Select(parents), Box::new(Message::Parent)),
    ];
    if !adding {
        fields.push(Field::new(
            "Status",
            &d.status,
            FieldKind::Select(vec!["Active".to_string(), "Inactive".to_string()]),
            Box::new(|v| Message::Field(FieldId::Status, v)),
        ));
    }
    fields.push(text_f("Address", &d.address, FieldId::Address, true, false));
    dialogs::form(dialogs::Form {
        theme,
        title: if adding { "Add Company".into() } else { "Edit Company".into() },
        subtitle: "Sub-companies sit under their parent in the tree.".into(),
        fields,
        errors: state.error.iter().cloned().collect(),
        cancel: Message::Cancel,
        save_label: if adding { "Add".into() } else { "Save".into() },
        on_save: Message::Save,
    })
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
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('Memonbooks Trading','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        Ctx { db, company_id: 1, current_user_id: None, export_dir: PathBuf::from("."), uploads_dir: PathBuf::from(".") }
    }

    #[test]
    fn the_page_builds_with_a_tree_and_a_form_in_both_themes() {
        let ctx = ctx();
        let mut state = load(&ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
        update(&mut state, Message::Add, &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Message> = view(&state, theme);
        }
    }

    #[test]
    fn the_drawer_and_the_dialog_build_in_both_themes_and_switching_marks_the_current_company() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Open(1), &ctx);
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some());
        }
        update(&mut state, Message::Edit(1), &ctx);
        assert!(state.drawer.is_none() && state.editing == Some(1));
        for theme in [Theme::Light, Theme::Dark] {
            assert!(overlay(&state, theme).is_some());
        }
        update(&mut state, Message::Cancel, &ctx);
        assert!(overlay(&state, Theme::Dark).is_none());
        update(&mut state, Message::Switch(1), &ctx);
        assert_eq!(state.current, 1);
    }

    #[test]
    fn expand_all_and_collapse_all_show_and_hide_the_sub_companies() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::Field(FieldId::Name, "Memon Retail".into()), &ctx);
        update(&mut state, Message::Parent("1 · Memonbooks Trading".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        update(&mut state, Message::CollapseAll, &ctx);
        assert_eq!(state.rows.len(), 1);
        update(&mut state, Message::ExpandAll, &ctx);
        assert_eq!(state.rows.len(), 2);
    }

    #[test]
    fn a_sub_company_is_added_under_its_parent_and_collapses_with_it() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::Field(FieldId::Name, "Memon Retail".into()), &ctx);
        update(&mut state, Message::Parent("1 · Memonbooks Trading".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        let shape: Vec<(String, usize)> = state.rows.iter().map(|r| (r.name.clone(), r.depth)).collect();
        assert_eq!(shape, vec![("Memonbooks Trading".into(), 0), ("Memon Retail".into(), 1)]);
        update(&mut state, Message::Toggle(1), &ctx);
        assert_eq!(state.rows.len(), 1, "collapsed: the sub-company is hidden");
        update(&mut state, Message::Toggle(1), &ctx);
        assert_eq!(state.rows.len(), 2);
        state.search = "retail".into();
        assert_eq!(visible(&state).len(), 1);
    }

    #[test]
    fn a_company_cannot_be_put_under_its_own_sub_company() {
        let ctx = ctx();
        let mut state = load(&ctx);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::Field(FieldId::Name, "Child".into()), &ctx);
        update(&mut state, Message::Parent("1 · Memonbooks Trading".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        update(&mut state, Message::Edit(1), &ctx);
        let child = state.companies.iter().find(|c| c.name == "Child").and_then(|c| c.id).unwrap();
        update(&mut state, Message::Parent(format!("{child} · Child")), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.as_deref().unwrap().contains("own parent"), "{:?}", state.error);
    }

    #[test]
    fn switching_returns_the_company_to_work_in_and_a_blank_name_is_refused() {
        let ctx = ctx();
        let mut state = load(&ctx);
        assert!(matches!(update(&mut state, Message::Switch(1), &ctx), Event::Switched(1)));
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.is_some());
        let _ = update(&mut state, Message::NameChanged("x".into()), &ctx);
        let _ = update(&mut state, Message::Create, &ctx);
    }
}
