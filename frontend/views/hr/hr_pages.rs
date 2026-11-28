//! The pages of HR Admin that are laid out like the artifact's blocks:
//! Overview (month cards and department status), the Attendance month grid
//! with its editor, Reports (filter form and table), Notifications (compose
//! form and saved list) and Meet the team.

use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length};

use crate::backend::master_lists::{hr_reports, MasterRecord};
use crate::backend::services::hr_service::{self, Mark};
use crate::frontend::components::attendance_grid::{self, Line, Tone};
use crate::frontend::components::badges::BadgeTone;
use crate::frontend::components::card_blocks::{self, Cell, Col, Table};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{
    button as button_style, dropdown, fonts, icons, inputs, labels, list_page, panels, spacing, states, tabs, typography,
};
use crate::frontend::views::hr::hr_admin_view::{headcount_field, Message, State};

/// The day letters over the grid's day numbers, Sunday first.
const WEEKDAYS: [&str; 7] = ["S", "M", "T", "W", "T", "F", "S"];

fn scroll<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    scrollable(
        container(content)
            .padding(iced::Padding { top: 0.0, right: spacing::page_gutter(), bottom: spacing::page_gutter(), left: spacing::page_gutter() })
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

fn input<'a>(theme: Theme, placeholder: &str, value: &str, on_input: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    text_input(placeholder, value)
        .on_input(on_input)
        .style(inputs::text(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fill)
        .into()
}

fn select<'a>(theme: Theme, options: Vec<String>, selected: String, on_select: impl Fn(String) -> Message + 'a) -> Element<'a, Message> {
    dropdown::form_select(theme, options, Some(selected), on_select)
        .menu_style(dropdown::dropdown_menu(theme))
        .into()
}

fn primary_button<'a>(theme: Theme, label: &str, plus: bool, on_press: Message) -> Element<'a, Message> {
    let label = text(label.to_string()).size(typography::caption()).font(fonts::MEDIUM);
    button(
        row![]
            .push_maybe(plus.then(|| icons::icon(icons::ADD).size(typography::label())))
            .push(label)
            .spacing(spacing::SPACE_6)
            .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_12])
    .style(button_style::primary(theme))
    .on_press(on_press)
    .into()
}

/// The `-` and `+` of a department's required headcount.
fn step<'a>(theme: Theme, glyph: &'static str, on_press: Message) -> Element<'a, Message> {
    button(text(glyph).size(typography::label()).center())
        .width(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
        .height(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
        .padding(0)
        .style(button_style::outlined(theme, false))
        .on_press(on_press)
        .into()
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

// ------------------------------------------------------------ overview --

/// `.bkc` with a pill note: a bold label, a large figure, a toned note.
fn stat_card<'a>(theme: Theme, label: &str, value: String, note: String, tone: BadgeTone) -> Element<'a, Message> {
    container(
        column![
            text(label.to_string()).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            text(value).size(typography::stat_value()).font(fonts::BOLD).color(theme.text_primary()),
            attendance_grid::soft_pill(theme, note, tone),
        ]
        .spacing(spacing::SPACE_8),
    )
    .padding(spacing::card_pad())
    .width(Length::FillPortion(1))
    .style(panels::card(theme, states::RADIUS_LG))
    .into()
}

/// The month field with its Today button (`isHd`).
fn month_row(theme: Theme, state: &State) -> Element<'_, Message> {
    row![
        container(input(theme, "YYYY-MM", &state.month, Message::Month)).width(Length::Fixed(spacing::SEARCH_WIDTH * 0.7)),
        list_page::tool_button(theme, "Today", Message::MonthToday),
    ]
    .spacing(spacing::SPACE_8)
    .align_y(Alignment::Center)
    .into()
}

pub fn overview(state: &State, theme: Theme) -> Element<'_, Message> {
    let month = state.month.as_str();
    let (present, absent, leave) = hr_service::month_marks(&state.attendance, month);
    let (bonus, commission) = hr_service::payroll_totals(&state.payrolls, month);
    let active = state.team.iter().filter(|e| e.status == "Active").count();
    let archived = state.team.len() - active;
    let holiday = hr_service::sundays_passed(month, today());
    let cards = row![
        stat_card(theme, "Total Employees", active.to_string(), format!("{archived} archived"), BadgeTone::Neutral),
        stat_card(theme, "Present Days", present.to_string(), format!("Holiday: {holiday}"), BadgeTone::Positive),
        stat_card(theme, "Absent Days", absent.to_string(), format!("Leave: {leave}"), BadgeTone::Negative),
        stat_card(theme, "Total Bonus", labels::currency("Rs", bonus), format!("Approved, for {month}"), BadgeTone::Neutral),
        stat_card(theme, "Total Commission", labels::currency("Rs", commission), "From approved payroll".to_string(), BadgeTone::Neutral),
    ]
    .spacing(spacing::SPACE_16);
    let head = container(
        column![
            column![labels::field_label(theme, "Payroll month"), month_row(theme, state)].spacing(spacing::SPACE_6),
            cards,
            labels::muted(
                theme,
                format!("Present and absent are marked days in {month}. Days with no mark count as present on the Attendance tab."),
                typography::caption()
            ),
        ]
        .spacing(spacing::SPACE_16),
    )
    .padding(spacing::SPACE_20)
    .width(Length::Fill)
    .style(panels::card(theme, states::RADIUS_LG));

    let counts: Vec<(usize, i32)> = state
        .departments
        .iter()
        .map(|d| (state.team.iter().filter(|e| e.get("Department") == d.name && e.status == "Active").count(), headcount_field(d)))
        .collect();
    let required: i32 = counts.iter().map(|c| c.1).sum();
    let filled: i32 = counts.iter().map(|c| (c.0 as i32).min(c.1)).sum();
    let mut tiles: Vec<(u16, Element<'_, Message>)> = Vec::new();
    for (index, dept) in state.departments.iter().enumerate() {
        let (have, need) = counts[index];
        let vacant = (need - have as i32).max(0);
        let total = need.max(have as i32).max(1) as f32;
        let line = format!("{have} active of {need} required{}", if vacant > 0 { format!(" · {vacant} vacant") } else { String::new() });
        let body = column![
            text(dept.name.clone()).size(typography::panel_title()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            labels::muted(theme, line, typography::caption()),
            panels::progress_bar(theme, (have as f32).min(total) / total, BadgeTone::Positive),
            attendance_grid::squares(theme, have, vacant as usize),
            row![
                labels::muted(theme, "Required", typography::caption()),
                Space::with_width(Length::Fill),
                step(theme, icons::MINUS_SIGN, Message::Headcount(index, -1)),
                text(need.to_string()).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                step(theme, "+", Message::Headcount(index, 1)),
            ]
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center),
        ]
        .spacing(spacing::SPACE_10);
        tiles.push((
            1,
            container(body).padding(spacing::card_pad()).width(Length::Fill).style(panels::card(theme, states::RADIUS_LG)).into(),
        ));
    }
    let mut dept_body = column![].spacing(spacing::SPACE_16);
    if state.departments.is_empty() {
        dept_body = dept_body.push(labels::muted(theme, "Add departments in Business Setup to see headcount.", typography::label()));
    } else {
        dept_body = dept_body
            .push(row![attendance_grid::legend_item(theme, false, "Active employee"), attendance_grid::legend_item(theme, true, "Vacant position")].spacing(spacing::SPACE_16))
            .push(card_blocks::grid(tiles, 4))
            .push(labels::muted(theme, "Use − and + to set how many people each department should have.", typography::caption()));
    }
    let sub = if required > 0 {
        format!("{filled} of {required} positions are filled · {} vacant", (required - filled).max(0))
    } else {
        String::new()
    };
    scroll(column![head, card_blocks::card(theme, "Department status", &sub, dept_body.into())].spacing(spacing::SPACE_16).into())
}

// ---------------------------------------------------------- attendance --

fn tone_of(mark: Mark) -> Tone {
    match mark {
        Mark::Present => Tone::Present,
        Mark::Late => Tone::Late,
        Mark::Absent => Tone::Absent,
        Mark::Leave => Tone::Leave,
        Mark::Half => Tone::Half,
        Mark::Off => Tone::Off,
        Mark::Upcoming => Tone::Future,
    }
}

/// The weekday letters of the month's days, from the first day's weekday.
fn weekday_letters(month: &str, days: usize) -> Vec<&'static str> {
    use chrono::Datelike;
    let first = chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").map_or(0, |d| d.weekday().num_days_from_sunday() as usize);
    (0..days).map(|i| WEEKDAYS[(first + i) % 7]).collect()
}

/// The statuses of the filter on the Attendance tab; "" is all.
pub const STATUS_FILTER: [&str; 6] = ["All statuses", "Present", "Absent", "Leave", "Half Day", "Late"];

fn status_choice(state: &State) -> String {
    if state.att_status.is_empty() { STATUS_FILTER[0].to_string() } else { state.att_status.clone() }
}

/// `Month Year` for the grid's title.
fn month_title(month: &str) -> String {
    chrono::NaiveDate::parse_from_str(&format!("{month}-01"), "%Y-%m-%d").map_or(month.to_string(), |d| d.format("%B %Y").to_string())
}

pub fn attendance(state: &State, theme: Theme) -> Element<'_, Message> {
    let bar = row![
        container(select(theme, STATUS_FILTER.iter().map(|s| s.to_string()).collect(), status_choice(state), Message::AttStatus)).width(Length::Fixed(spacing::SEARCH_WIDTH * 0.8)),
        Space::with_width(Length::Fill),
        primary_button(theme, "Add Attendance", true, Message::AttAdd(None)),
    ]
    .align_y(Alignment::Center);
    let month_card = card_blocks::card(
        theme,
        "Month",
        "",
        card_blocks::field(theme, "Month", container(input(theme, "YYYY-MM", &state.month, Message::Month)).width(Length::Fixed(spacing::SEARCH_WIDTH)).into(), 1),
    );
    let grid = hr_service::month_grid(&state.list.records, &state.team, &state.month, today(), &state.att_status, &state.att_query);
    let body: Element<'_, Message> = match grid {
        None => labels::muted(theme, "Enter the month as YYYY-MM.", typography::label()).into(),
        Some(grid) => {
            let nav = row![
                column![
                    labels::field_label(theme, "Search"),
                    container(input(theme, "Name, designation or department", &state.att_query, Message::AttQuery)).width(Length::Fixed(spacing::SEARCH_WIDTH)),
                ]
                .spacing(spacing::SPACE_6),
                container(
                    row![
                        button_style::icon_tool(theme, icons::CHEVRON_LEFT, "Previous month", Message::MonthShift(-1), true),
                        text(month_title(&state.month)).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                        button_style::icon_tool(theme, icons::CHEVRON_RIGHT, "Next month", Message::MonthShift(1), true),
                        list_page::tool_button(theme, "This month", Message::MonthToday),
                    ]
                    .spacing(spacing::SPACE_12)
                    .align_y(Alignment::Center),
                )
                .align_y(iced::alignment::Vertical::Bottom),
            ]
            .spacing(spacing::SPACE_16)
            .align_y(Alignment::End);
            let tiles = row![
                attendance_grid::tile(theme, "Employees", grid.rows.len(), None),
                attendance_grid::tile(theme, "Present", grid.present, Some(Tone::Present)),
                attendance_grid::tile(theme, "Absent", grid.absent, Some(Tone::Absent)),
                attendance_grid::tile(theme, "Leave", grid.leave, Some(Tone::Leave)),
                attendance_grid::tile(theme, "Half Day", grid.half, Some(Tone::Half)),
                attendance_grid::tile(theme, "Late", grid.late, Some(Tone::Late)),
            ]
            .spacing(spacing::SPACE_8);
            let letters = weekday_letters(&state.month, grid.days.len());
            let lines: Vec<Line<Message>> = grid
                .rows
                .iter()
                .enumerate()
                .map(|(i, r)| {
                    let name = r.name.clone();
                    let open = name.clone();
                    Line {
                        name: r.name.clone(),
                        role: r.role.clone(),
                        tone: i,
                        marks: r.marks.iter().map(|m| tone_of(*m)).collect(),
                        on_day: Box::new(move |_| Message::AttOpen(name.clone())),
                        on_open: Message::AttOpen(open),
                    }
                })
                .collect();
            let table: Element<'_, Message> = if lines.is_empty() {
                labels::muted(theme, "No employees match.", typography::label()).into()
            } else {
                attendance_grid::grid(theme, &grid.days, &letters, lines)
            };
            column![
                nav,
                tiles,
                table,
                row![
                    attendance_grid::legend(theme),
                    labels::muted(theme, "Days with no mark count as present. Click an employee or a day to open and edit their attendance.", typography::caption()),
                ]
                .spacing(spacing::SPACE_16)
                .align_y(Alignment::Center),
            ]
            .spacing(spacing::SPACE_16)
            .into()
        }
    };
    let grid_card = container(body).padding(spacing::SPACE_20).width(Length::Fill).style(panels::card(theme, states::RADIUS_LG));
    let mut page = column![bar, month_card, grid_card].spacing(spacing::SPACE_16);
    if let Some(editor) = attendance_editor(state, theme) {
        page = page.push(editor);
    }
    scroll(page.into())
}

/// `hrAttEditor`: the chosen employee's marked days of the month, each
/// opening the shared edit dialog.
fn attendance_editor(state: &State, theme: Theme) -> Option<Element<'_, Message>> {
    let who = state.att_employee.as_ref()?;
    let rows: Vec<Vec<Cell<Message>>> = state
        .list
        .records
        .iter()
        .enumerate()
        .filter(|(_, r)| &r.name == who && value(r, "Date").starts_with(state.month.as_str()))
        .map(|(i, r)| {
            let tone = match value(r, "Status") {
                "Absent" => BadgeTone::Negative,
                "Present" => BadgeTone::Positive,
                "Off" => BadgeTone::Neutral,
                _ => BadgeTone::Warning,
            };
            vec![
                Cell::Link(value(r, "Date").to_string(), Message::AttEdit(i)),
                Cell::Tag(value(r, "Status").to_string(), tone),
                Cell::Text(value(r, "In time").to_string()),
                Cell::Text(value(r, "Out time").to_string()),
            ]
        })
        .collect();
    let role = state
        .team
        .iter()
        .find(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim() == who)
        .map(|e| e.get("Designation").to_string())
        .unwrap_or_default();
    Some(card_blocks::table(
        theme,
        Table {
            title: format!("Attendance of {who}"),
            sub: format!("{role} · {}", month_title(&state.month)),
            buttons: vec![("Add Attendance".to_string(), Message::AttAdd(Some(who.clone()))), ("Close".to_string(), Message::AttClose)],
            cols: vec![Col::new("Date", 2, false), Col::new("Status", 2, false), Col::new("In", 1, false), Col::new("Out", 1, false)],
            rows,
            foot: Vec::new(),
            empty: "No marks this month. Days with no mark count as present.".to_string(),
        },
    ))
}

fn value<'a>(record: &'a MasterRecord, field: &str) -> &'a str {
    record.list.fields().iter().position(|f| *f == field).and_then(|i| record.values.get(i)).map_or("", String::as_str)
}

// ------------------------------------------------------------- reports --

pub fn reports(state: &State, theme: Theme) -> Element<'_, Message> {
    let names: Vec<String> = hr_reports::HR_REPORTS.iter().map(|r| r.to_string()).collect();
    let chosen = names[state.report.min(names.len() - 1)].clone();
    let mut depts = vec!["All departments".to_string()];
    depts.extend(state.departments.iter().map(|d| d.name.clone()));
    let dept = if state.rep_dept.is_empty() { depts[0].clone() } else { state.rep_dept.clone() };
    let fields = vec![
        (1, card_blocks::field(theme, "Report", select(theme, names.clone(), chosen, move |n| Message::Report(names.iter().position(|x| *x == n).unwrap_or(0))), 1)),
        (1, card_blocks::field(theme, "Month", input(theme, "YYYY-MM (blank for all)", &state.month, Message::Month), 1)),
        (1, card_blocks::field(theme, "From (optional)", input(theme, "YYYY-MM-DD", &state.rep_from, Message::RepFrom), 1)),
        (1, card_blocks::field(theme, "To (optional)", input(theme, "YYYY-MM-DD", &state.rep_to, Message::RepTo), 1)),
        (
            1,
            card_blocks::field(
                theme,
                "Department",
                select(theme, depts, dept, |d| Message::RepDept(if d == "All departments" { String::new() } else { d })),
                1,
            ),
        ),
    ];
    let form = card_blocks::card(theme, "Report", "", card_blocks::grid(fields, 4));
    let mut page = column![form].spacing(spacing::SPACE_16);
    if let Some(table) = state.report_table.as_ref() {
        page = page.push(
            row![
                text(format!("{} rows", table.rows.len())).size(typography::panel_title()).font(fonts::SEMIBOLD).color(theme.text_primary()),
                Space::with_width(Length::Fill),
                list_page::tool_button(theme, "Export CSV", Message::ExportReport),
            ]
            .align_y(Alignment::Center),
        );
        let right: Vec<bool> = (0..table.columns.len())
            .map(|i| i > 0 && !table.rows.is_empty() && table.rows.iter().all(|r| r.get(i).is_none_or(|v| v.is_empty() || v.parse::<f64>().is_ok())))
            .collect();
        page = page.push(card_blocks::table(
            theme,
            Table {
                title: format!("{} report", table.title),
                sub: String::new(),
                buttons: Vec::new(),
                cols: table.columns.iter().zip(&right).map(|(c, r)| Col::new(c, 1, *r)).collect(),
                rows: table.rows.iter().map(|r| r.iter().map(|v| Cell::Text(v.clone())).collect()).collect(),
                foot: table.totals.iter().cloned().collect(),
                empty: "No data for these filters.".to_string(),
            },
        ));
    }
    scroll(page.into())
}

// ------------------------------------------------------- notifications --

pub const NOTICE_TYPES: [&str; 4] = ["Info", "Reminder", "Warning", "Holiday"];
pub const NOTICE_PRIORITIES: [&str; 3] = ["Low", "Normal", "High"];

pub fn notifications(state: &State, theme: Theme) -> Element<'_, Message> {
    let n = &state.nf;
    let strs = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let mut fields: Vec<(u16, Element<'_, Message>)> = vec![
        (1, card_blocks::field(theme, "Title *", input(theme, "", &n.title, Message::NfTitle), 1)),
        (1, card_blocks::field(theme, "Type", select(theme, strs(&NOTICE_TYPES), n.kind.clone(), Message::NfKind), 1)),
        (1, card_blocks::field(theme, "Priority", select(theme, strs(&NOTICE_PRIORITIES), n.prio.clone(), Message::NfPrio), 1)),
        (1, card_blocks::field(theme, "Send date (optional)", input(theme, "YYYY-MM-DD", &n.date, Message::NfDate), 1)),
        (2, card_blocks::field(theme, "Message *", input(theme, "", &n.msg, Message::NfMessage), 1)),
        (1, card_blocks::check_field(theme, "In-app".into(), n.app, Message::NfChannel(0))),
        (1, card_blocks::check_field(theme, "Email".into(), n.email, Message::NfChannel(1))),
        (1, card_blocks::check_field(theme, "SMS".into(), n.sms, Message::NfChannel(2))),
    ];
    for d in &state.departments {
        fields.push((1, card_blocks::check_field(theme, format!("Department: {}", d.name), n.depts.contains(&d.name), Message::NfDept(d.name.clone()))));
    }
    let mut people = vec!["Select employee...".to_string()];
    people.extend(state.team.iter().filter(|e| e.status == "Active").map(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string()));
    let added = if n.emps.is_empty() { "none added".to_string() } else { n.emps.join(", ") };
    fields.push((
        1,
        column![
            card_blocks::field(
                theme,
                "Add employee",
                select(theme, people.clone(), people[0].clone(), Message::NfEmployee),
                1
            ),
            labels::muted(theme, format!("Employees: {added}"), typography::caption()),
        ]
        .spacing(spacing::SPACE_6)
        .into(),
    ));
    let mut page = column![].spacing(spacing::SPACE_16);
    if let Some(err) = &state.nf_error {
        page = page.push(card_blocks::card(theme, "Please fix the following:", "", text(err.clone()).size(typography::label()).color(theme.negative_front()).into()));
    }
    page = page.push(card_blocks::card(
        theme,
        "New notification",
        "Messages are saved inside the app. Real email or SMS sending needs a mail or SMS service to be connected.",
        card_blocks::grid(fields, 4),
    ));
    page = page.push(row![Space::with_width(Length::Fill), primary_button(theme, "Save as draft", false, Message::NfSave)]);
    let rows: Vec<Vec<Cell<Message>>> = state
        .list
        .records
        .iter()
        .map(|r| {
            let status = value(r, "Status").to_string();
            let tone = if status == "Read" { BadgeTone::Positive } else { BadgeTone::Neutral };
            let date = value(r, "Send date");
            vec![
                Cell::Text(r.name.clone()),
                Cell::Text(value(r, "Type").to_string()),
                Cell::Text(value(r, "Priority").to_string()),
                Cell::Text(value(r, "Recipient").to_string()),
                Cell::Text(value(r, "Channel").to_string()),
                Cell::Text(if date.is_empty() { "—".to_string() } else { date.to_string() }),
                Cell::Tag(status, tone),
            ]
        })
        .collect();
    page = page.push(card_blocks::table(
        theme,
        Table {
            title: "Saved notifications".into(),
            sub: String::new(),
            buttons: Vec::new(),
            cols: ["Title", "Type", "Priority", "Recipients", "Channels", "Send date", "Status"].iter().map(|c| Col::new(c, 1, false)).collect(),
            rows,
            foot: Vec::new(),
            empty: "No notifications saved yet.".into(),
        },
    ));
    scroll(page.into())
}

// ----------------------------------------------------------- the team --

pub fn team(state: &State, theme: Theme) -> Element<'_, Message> {
    let status = if state.team_tab == 0 { "Active" } else { "Archived" };
    let strip = tabs::segmented(theme, &[("Active".to_string(), None), ("Archived".to_string(), None)], state.team_tab, Message::TeamTab);
    let rows: Vec<Vec<Cell<Message>>> = state
        .team
        .iter()
        .filter(|e| (e.status == "Active") == (status == "Active"))
        .map(|e| {
            vec![
                Cell::Link(format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string(), Message::Noop),
                Cell::Text(e.get("Designation").to_string()),
                Cell::Text(e.get("Department").to_string()),
                Cell::Text(e.get("Mobile No").to_string()),
                Cell::Text(e.get("Email Address").to_string()),
            ]
        })
        .collect();
    scroll(
        column![
            row![strip],
            card_blocks::table(
                theme,
                Table {
                    title: "Team directory".into(),
                    sub: String::new(),
                    buttons: Vec::new(),
                    cols: vec![Col::new("Name", 2, false), Col::new("Designation", 2, false), Col::new("Department", 2, false), Col::new("Phone", 2, false), Col::new("Email", 3, false)],
                    rows,
                    foot: Vec::new(),
                    empty: format!("No {} employees.", status.to_lowercase()),
                },
            ),
        ]
        .spacing(spacing::SPACE_16)
        .into(),
    )
}

