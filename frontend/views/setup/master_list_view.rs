//! One list-and-form page for every small master list (Units, Item
//! Categories, Stores, Payment Terms, Tax Codes, Asset Categories,
//! Departments, Cost Centers, Currencies); the list's fields come from
//! `ListKind`.

use iced::widget::{button, column, container, row, scrollable, text, text_input};
use iced::{Element, Length};

use crate::backend::master_lists::hr_rules::{expiry_state, Expiry};
use crate::backend::master_lists::{ListKind, MasterRecord};
use crate::backend::services::hr_service::HrService;
use crate::backend::transactions::documents::parse_date;
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::colors::Theme;
use crate::database::exports::csv;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::record_drawer::{Field, FieldKind};
use crate::frontend::components::{
    button as button_style, dialogs, inputs, labels, list_page, spacing, typography,
};
use crate::frontend::views::Ctx;

const PAGE_SIZES: [usize; 4] = [10, 25, 50, 100];

#[derive(Debug, Clone)]
pub struct State {
    pub list: ListKind,
    pub records: Vec<MasterRecord>,
    pub search: String,
    pub editing: Option<MasterRecord>,
    /// The employee on the open form is fixed (opened from a self-service button).
    pub name_locked: bool,
    /// Names of the employees (for lists whose name is an employee).
    pub employees: Vec<String>,
    /// The reason or comment typed for the next workflow step.
    pub note: String,
    /// Show only records whose `field` equals `value`.
    pub filter: Option<(&'static str, &'static str)>,
    pub message: Option<String>,
    pub error: Option<String>,
    add_label: String,
    /// 0 All, 1 Active, 2 Archived.
    pub status_tab: usize,
    pub page: usize,
    pub page_size: usize,
}

impl Default for State {
    fn default() -> Self {
        Self::empty(ListKind::Units)
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    SearchChanged(String),
    Add,
    Edit(usize),
    NameChanged(String),
    FieldChanged(usize, String),
    StatusChanged(String),
    Save,
    Delete,
    Cancel,
    NoteChanged(String),
    Act(&'static str),
    StatusTab(usize),
    ResetAll,
    ExportCsv,
    PageSize(usize),
    GoToPage(usize),
}

impl State {
    fn empty(list: ListKind) -> Self {
        Self {
            list,
            records: Vec::new(),
            search: String::new(),
            editing: None,
            name_locked: false,
            employees: Vec::new(),
            note: String::new(),
            filter: None,
            message: None,
            error: None,
            add_label: format!("Add to {}", list.title()),
            status_tab: 0,
            page: 0,
            page_size: PAGE_SIZES[0],
        }
    }

    fn visible(&self) -> Vec<usize> {
        let query = self.search.trim().to_lowercase();
        self.records
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                self.filter.is_none_or(|(field, wanted)| {
                    self.list
                        .fields()
                        .iter()
                        .position(|f| *f == field)
                        .and_then(|i| r.values.get(i))
                        .is_some_and(|v| v == wanted)
                })
            })
            .filter(|(_, r)| match self.status_tab {
                1 => r.is_active(),
                2 => !r.is_active(),
                _ => true,
            })
            .filter(|(_, r)| {
                query.is_empty()
                    || r.name.to_lowercase().contains(&query)
                    || r.code.to_lowercase().contains(&query)
            })
            .map(|(i, _)| i)
            .collect()
    }
}

pub fn load(ctx: &Ctx, list: ListKind) -> State {
    let mut state = State::empty(list);
    let service = HrService::new(ctx.db.clone());
    match service.list(ctx.company_id, list) {
        Ok(records) => state.records = records,
        Err(err) => state.error = Some(err.to_string()),
    }
    if list.name_is_employee() {
        state.employees = service
            .employees(ctx.company_id)
            .into_iter()
            .map(|(_, name, _)| name)
            .collect();
    }
    state
}

fn reload(state: &mut State, ctx: &Ctx) {
    let fresh = load(ctx, state.list);
    state.records = fresh.records;
    state.employees = fresh.employees;
}

/// The signed-in person's name for approval history lines.
fn actor(ctx: &Ctx) -> String {
    ctx.current_user_id
        .map_or("Administrator".to_string(), |id| format!("User {id}"))
}

pub fn update(state: &mut State, message: Message, ctx: &Ctx) {
    let service = HrService::new(ctx.db.clone());
    let today = chrono::Utc::now().date_naive();
    match message {
        Message::SearchChanged(value) => {
            state.search = value;
            state.page = 0;
        }
        Message::StatusTab(tab) => {
            state.status_tab = tab.min(2);
            state.page = 0;
        }
        Message::ResetAll => {
            state.search.clear();
            state.status_tab = 0;
            state.page = 0;
            state.page_size = PAGE_SIZES[0];
        }
        Message::PageSize(size) => {
            state.page_size = size;
            state.page = 0;
        }
        Message::GoToPage(page) => state.page = page,
        Message::ExportCsv => {
            let mut headers = vec!["Code", state.list.name_label()];
            headers.extend(state.list.fields().iter().copied());
            headers.push("Active");
            let rows: Vec<Vec<String>> = state
                .visible()
                .iter()
                .map(|&i| {
                    let r = &state.records[i];
                    let mut row = vec![r.code.clone(), r.name.clone()];
                    row.extend(r.values.iter().cloned());
                    row.push(r.status.clone());
                    row
                })
                .collect();
            let path = ctx.export_path(&format!("{}.csv", state.list.title().replace(' ', "_")));
            match std::fs::write(&path, csv::export_csv(&headers, &rows)) {
                Ok(()) => state.message = Some(format!("Exported {} record(s) to {}", rows.len(), path.display())),
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Add => {
            state.name_locked = false;
            state.editing = Some(MasterRecord::new(ctx.company_id, state.list));
            state.message = None;
            state.error = None;
        }
        Message::Edit(index) => {
            state.name_locked = false;
            state.editing = state.records.get(index).cloned();
            state.message = None;
            state.error = None;
        }
        Message::NameChanged(name) => {
            if let Some(record) = &mut state.editing {
                record.name = name;
            }
        }
        Message::FieldChanged(index, value) => {
            if let Some(record) = &mut state.editing {
                if let Some(slot) = record.values.get_mut(index) {
                    *slot = value;
                }
            }
        }
        Message::StatusChanged(status) => {
            if let Some(record) = &mut state.editing {
                record.status = status;
            }
        }
        Message::Save => {
            let Some(record) = state.editing.clone() else {
                return;
            };
            match service.save(ctx.company_id, &actor(ctx), today, &record) {
                Ok(saved) => {
                    state.message = Some(format!("{} saved.", saved.name));
                    state.error = None;
                    state.editing = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Delete => {
            let Some(id) = state.editing.as_ref().and_then(|r| r.id) else {
                return;
            };
            match crate::backend::master_lists::MasterListRepository::new(ctx.db.clone())
                .delete(ctx.company_id, id)
            {
                Ok(()) => {
                    state.message = Some("Deleted.".into());
                    state.error = None;
                    state.editing = None;
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
        Message::Cancel => {
            state.editing = None;
            state.error = None;
            state.note.clear();
        }
        Message::NoteChanged(note) => state.note = note,
        Message::Act(action) => {
            let Some(record) = state.editing.clone() else {
                return;
            };
            match service.act(ctx.company_id, &actor(ctx), today, &record, action, &state.note) {
                Ok(done) => {
                    state.message = Some(format!("{} is now: {}.", done.name, action_result(action)));
                    state.error = None;
                    state.editing = None;
                    state.note.clear();
                    reload(state, ctx);
                }
                Err(err) => state.error = Some(err.to_string()),
            }
        }
    }
}

/// A boxed button style for a workflow step.
type StepStyle = Box<dyn Fn(&iced::Theme, button::Status) -> button::Style>;

fn action_result(action: &str) -> &str {
    match action {
        "Approve" => "approved",
        "Reject" => "rejected",
        "Cancel" => "cancelled",
        "Pay out" => "paid out",
        "Close" => "closed",
        "Renew" => "renewed",
        "Start clearance" => "in clearance",
        "Settle" => "settled",
        other => other,
    }
}

/// The list page with its own title (standalone lists).
pub fn view(state: &State, theme: Theme) -> Element<'_, Message> {
    scrollable(
        container(
            column![list_page::title_block(theme, state.list.title(), state.list.subtitle()), content(state, theme)]
                .width(Length::Fill),
        )
        .padding(page_padding())
        .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

/// The list without a title, for pages that own one (HR Admin, Settings).
pub fn view_embedded(state: &State, theme: Theme) -> Element<'_, Message> {
    scrollable(container(content(state, theme)).padding(page_padding()).width(Length::Fill))
        .height(Length::Fill)
        .into()
}

/// The list without its own scroll area, for a page that stacks it with
/// other cards inside one scrolling page (Fill height does not fit there).
pub fn view_inline(state: &State, theme: Theme) -> Element<'_, Message> {
    container(content(state, theme)).padding(page_padding()).width(Length::Fill).into()
}

fn page_padding() -> iced::Padding {
    iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() }
}

fn content(state: &State, theme: Theme) -> Element<'_, Message> {
    let active = state.records.iter().filter(|r| r.is_active()).count();
    let bar = list_page::bar(list_page::Bar {
        theme,
        tabs: vec![
            ("All".into(), Some(state.records.len())),
            ("Active".into(), Some(active)),
            ("Archived".into(), Some(state.records.len() - active)),
        ],
        active_tab: state.status_tab,
        on_tab: Box::new(Message::StatusTab),
        search: &state.search,
        search_placeholder: "Search by code or name...",
        on_search: Box::new(Message::SearchChanged),
        on_reset: Message::ResetAll,
        on_columns: Message::ResetAll,
        on_export: Message::ExportCsv,
        add_label: &state.add_label,
        on_add: Message::Add,
        columns_button: false,
        after_search: None,
        leading_tools: Vec::new(),
    });
    column![bar, table_card(state, theme)].spacing(spacing::SPACE_16).into()
}

fn table_card(state: &State, theme: Theme) -> Element<'_, Message> {
    let found = state.visible();
    let total = found.len();
    let size = state.page_size.max(1);
    let pages = total.div_ceil(size).max(1);
    let page = state.page.min(pages - 1);
    let visible: Vec<usize> = found.iter().skip(page * size).take(size).copied().collect();

    let mut columns = vec![
        ColumnDef::new("Code", Length::FillPortion(1)),
        ColumnDef::new(state.list.name_label(), Length::FillPortion(2)),
    ];
    for field in state.list.fields() {
        columns.push(ColumnDef::new(field, Length::FillPortion(2)));
    }
    columns.push(ColumnDef::new("Active", Length::FillPortion(1)));
    let rows: Vec<Row> = visible
        .iter()
        .map(|&i| {
            let r = &state.records[i];
            let mut cells = vec![Cell::strong(r.code.clone()), Cell::text(r.name.clone())];
            for (field, value) in state.list.fields().iter().zip(&r.values) {
                if *field == "Status" && !value.is_empty() {
                    cells.push(Cell::status(
                        value.clone(),
                        crate::frontend::views::workflows::workflow_view::status_tone(value),
                    ));
                } else if state.list == ListKind::EmployeeDocuments && *field == "Expiry date" {
                    let tone = match expiry_state(parse_date(value).ok(), chrono::Utc::now().date_naive()) {
                        Expiry::Expired => BadgeTone::Negative,
                        Expiry::Soon => BadgeTone::Warning,
                        Expiry::Ok => BadgeTone::Neutral,
                    };
                    cells.push(Cell::status(if value.is_empty() { "—".to_string() } else { value.clone() }, tone));
                } else if state.list == ListKind::LeaveRequests && *field == "History" {
                    cells.push(Cell::text(format!("{} step(s)", value.lines().count())));
                } else {
                    cells.push(Cell::text(if value.is_empty() { "—" } else { value }));
                }
            }
            cells.push(Cell::status(
                r.status.clone(),
                if r.is_active() { BadgeTone::Positive } else { BadgeTone::Neutral },
            ));
            Row::new(cells).with_primary_action("Edit")
        })
        .collect();
    let (open_ids, edit_ids) = (visible.clone(), visible.clone());
    let all_columns = vec![true; state.list.fields().len() + 3];
    let table: Element<'_, Message> = if total == 0 {
        container(labels::muted(theme, format!("No {} yet", state.list.title().to_lowercase()), typography::label()))
            .width(Length::Fill)
            .height(Length::Fixed(spacing::grown(96.0)))
            .center_x(Length::Fill)
            .center_y(Length::Fixed(spacing::grown(96.0)))
            .into()
    } else {
        data_table::view_flat(
            theme,
            columns,
            &all_columns,
            rows,
            None,
            |_, _| Message::Cancel,
            |_| Message::Cancel,
            move |i| Message::Edit(open_ids[i]),
            move |i| Message::Edit(edit_ids[i]),
        )
    };
    let footer = list_page::footer(list_page::Footer {
        theme,
        from: if total == 0 { 0 } else { page * size + 1 },
        to: page * size + visible.len(),
        total,
        page,
        pages,
        page_size: size,
        page_sizes: &PAGE_SIZES,
        on_previous: Message::GoToPage(page.saturating_sub(1)),
        on_next: Message::GoToPage(page + 1),
        on_page_size: Box::new(Message::PageSize),
    });
    list_page::card(theme, table, footer)
}

/// The Add/Edit dialog (artifact `editDlg`), with the workflow steps and
/// Delete the record's kind allows; `None` while no record is open.
pub fn overlay(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    let record = state.editing.as_ref()?;
    let list = state.list;
    let mut fields: Vec<Field<'_, Message>> = Vec::new();
    let name = if list.name_is_employee() && state.name_locked {
        Field::new(list.name_label(), &record.name, FieldKind::Select(vec![record.name.clone()]), Box::new(Message::NameChanged))
    } else if list.name_is_employee() {
        Field::new(list.name_label(), &record.name, FieldKind::Select(state.employees.clone()), Box::new(Message::NameChanged))
    } else {
        Field::new(list.name_label(), &record.name, FieldKind::Text, Box::new(Message::NameChanged))
    };
    fields.push(name.required());
    for (index, field) in list.fields().iter().enumerate() {
        let choices = list.choices(field);
        let kind = if choices.is_empty() {
            FieldKind::Text
        } else {
            FieldKind::Select(choices.iter().map(|c| c.to_string()).collect())
        };
        let value = record.values.get(index).map(String::as_str).unwrap_or("");
        fields.push(Field::new(field, value, kind, Box::new(move |v| Message::FieldChanged(index, v))));
    }
    fields.push(Field::new(
        "Status",
        &record.status,
        FieldKind::Select(vec!["Active".to_string(), "Archived".to_string()]),
        Box::new(Message::StatusChanged),
    ));
    let steps = HrService::actions(record);
    let extra: Option<Element<'_, Message>> = (!steps.is_empty()).then(|| {
        let mut buttons = row![].spacing(spacing::SPACE_8);
        for step in steps {
            let style: StepStyle = match step {
                "Reject" | "Cancel" => Box::new(button_style::destructive(theme)),
                "Approve" | "Pay out" | "Settle" => Box::new(button_style::positive(theme)),
                _ => Box::new(button_style::outlined(theme, false)),
            };
            buttons = buttons.push(
                button(text(step).size(typography::label()))
                    .padding([spacing::SPACE_8, spacing::SPACE_16])
                    .style(move |t, s| style(t, s))
                    .on_press(Message::Act(step)),
            );
        }
        column![
            labels::field_label(theme, "Reason or comment"),
            text_input("Needed to reject", &state.note)
                .on_input(Message::NoteChanged)
                .style(inputs::text(theme))
                .size(typography::form_input())
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill),
            buttons,
        ]
        .spacing(spacing::SPACE_8)
        .into()
    });
    let adding = record.id.is_none();
    Some(dialogs::form_with(
        dialogs::Form {
            theme,
            title: if adding { format!("Add {}", list.title()) } else { format!("Edit {}", record.code) },
            subtitle: list.subtitle().to_string(),
            fields,
            errors: state.error.iter().cloned().collect(),
            cancel: Message::Cancel,
            save_label: if adding { "Add".into() } else { "Save".into() },
            on_save: Message::Save,
        },
        extra,
        (!adding).then_some(Message::Delete),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::master_lists::ALL;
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
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn every_list_builds_empty_and_with_a_form_open_in_both_themes() {
        let ctx = ctx();
        for list in ALL {
            let mut state = load(&ctx, list);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                let _ = view_embedded(&state, theme);
                let _ = overlay(&state, theme);
            }
            update(&mut state, Message::Add, &ctx);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, Message> = view(&state, theme);
                let _ = view_embedded(&state, theme);
                let _ = overlay(&state, theme);
            }
        }
    }

    #[test]
    fn adding_editing_searching_and_deleting_a_record_works_end_to_end() {
        let ctx = ctx();
        let mut state = load(&ctx, ListKind::Stores);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::NameChanged("Clifton Outlet".into()), &ctx);
        update(&mut state, Message::FieldChanged(0, "Karachi".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert_eq!(state.error, None);
        assert_eq!(state.records.len(), 1);
        assert_eq!(state.records[0].code, "ST-01");

        update(&mut state, Message::Edit(0), &ctx);
        update(&mut state, Message::StatusChanged("Archived".into()), &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(!state.records[0].is_active());

        state.search = "nothing".into();
        assert!(state.visible().is_empty());
        state.search = "clif".into();
        assert_eq!(state.visible(), vec![0]);

        update(&mut state, Message::Edit(0), &ctx);
        update(&mut state, Message::Delete, &ctx);
        assert!(state.records.is_empty());
    }

    #[test]
    fn a_blank_name_shows_the_validation_message_and_keeps_the_form_open() {
        let ctx = ctx();
        let mut state = load(&ctx, ListKind::Units);
        update(&mut state, Message::Add, &ctx);
        update(&mut state, Message::Save, &ctx);
        assert!(state.error.as_deref().unwrap().contains("Name"));
        assert!(state.editing.is_some());
    }
}
