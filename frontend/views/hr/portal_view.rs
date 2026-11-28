//! HR Admin pages built from the artifact's `hrIncTab` and `hrSelfTab`:
//! the increments run (rules, run form, eligible employees, history) and
//! employee self-service (one employee's own pay, leave, loans, attendance
//! and requests).

use iced::widget::{button, column, container, pick_list, row, scrollable, text, text_input};
use iced::{Alignment, Element, Length};

use crate::backend::services::hr_service::{EligibleIncrement, Portal};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::data_table::{self, Cell, ColumnDef, Row};
use crate::frontend::components::{
    badges::{self, BadgeTone}, button as button_style, dropdown, inputs, labels, panels, spacing, typography,
};
use crate::frontend::views::hr::hr_admin_view::{Message, SelfAction, State};
use crate::frontend::views::setup::master_list_view;
use crate::frontend::views::workflows::workflow_view;

/// Height given to the rules list so the run sections stay in reach.
const RULES_HEIGHT: f32 = 380.0;

/// A read-only table: no selection, rows do nothing when pressed.
fn read_only<'a>(theme: Theme, headers: &[&'a str], rows: Vec<Vec<Cell>>) -> Element<'a, Message> {
    let columns = headers
        .iter()
        .map(|h| ColumnDef::new(h, Length::FillPortion(1)))
        .collect();
    data_table::view(
        theme,
        columns,
        rows.into_iter().map(Row::new).collect(),
        None,
        |_, _| Message::Noop,
        |_| Message::Noop,
        |_| Message::Noop,
        |_| Message::Noop,
    )
}

fn card<'a>(
    theme: Theme,
    title: &str,
    sub: impl Into<String>,
    body: Element<'a, Message>,
) -> Element<'a, Message> {
    panels::section_card(theme, title, sub, body)
}

fn action(theme: Theme, label: &str, primary: bool, msg: Option<Message>) -> Element<'static, Message> {
    let b = button(text(label.to_string()).size(typography::label()))
        .padding([spacing::SPACE_8, spacing::SPACE_16])
        .style(button_style::mode(theme, primary));
    match msg {
        Some(m) => b.on_press(m).into(),
        None => b.into(),
    }
}

fn eligible_rows(list: &[EligibleIncrement]) -> Vec<Vec<Cell>> {
    list.iter()
        .map(|e| {
            vec![
                Cell::text(e.name.clone()),
                Cell::text(e.department.clone()),
                Cell::text(e.since.clone()),
                Cell::text(e.months.to_string()),
                Cell::text(labels::money(e.basic)),
                Cell::text(labels::money(e.increase)),
                Cell::text(labels::money(e.new_basic)),
            ]
        })
        .collect()
}

/// Increments: the rules list, then the run.
pub fn increments(state: &State, theme: Theme) -> Element<'_, Message> {
    let rules = container(master_list_view::view_embedded(&state.list, theme).map(Message::List))
        .height(Length::Fixed(RULES_HEIGHT));

    let names: Vec<String> = state.inc_rules.iter().map(|r| r.name.clone()).collect();
    let picked = state.inc_rule.and_then(|i| names.get(i).cloned());
    let by_name = names.clone();
    let rule_pick = pick_list(names, picked, move |n| {
        Message::IncRule(by_name.iter().position(|x| *x == n).unwrap_or(0))
    })
    .placeholder("Choose a rule")
    .style(dropdown::style(theme))
    .menu_style(dropdown::dropdown_menu(theme))
    .padding([spacing::SPACE_10, spacing::SPACE_12])
    .width(Length::Fixed(spacing::SEARCH_WIDTH));
    let date = text_input("YYYY-MM-DD", &state.inc_date)
        .on_input(Message::IncDate)
        .style(inputs::text(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fixed(spacing::SEARCH_WIDTH));
    let form = card(
        theme,
        "Run increments",
        "Employees qualify when the months since their last increment (or joining date) reach the minimum in the rule. Review the list, then apply.",
        row![
            column![labels::field_label(theme, "Rule"), rule_pick].spacing(spacing::SPACE_6),
            column![labels::field_label(theme, "Effective date"), date].spacing(spacing::SPACE_6),
        ]
        .spacing(spacing::LG)
        .into(),
    );

    let extra: rust_decimal::Decimal = state.eligible.iter().map(|e| e.increase).sum();
    let mut run = column![row![
        text(format!(
            "{} eligible · Extra {} per month",
            state.eligible.len(),
            labels::money(extra)
        ))
        .size(typography::panel_title())
        .width(Length::Fill),
        action(
            theme,
            "Apply increments",
            true,
            (state.inc_block.is_none()).then_some(Message::IncAsk)
        ),
    ]
    .align_y(Alignment::Center)]
    .spacing(spacing::SPACE_8);
    if let Some(why) = state.inc_block {
        run = run.push(labels::muted(theme, why, typography::label()));
    }
    if state.inc_confirm {
        let rule = state.inc_rule.and_then(|i| state.inc_rules.get(i)).map_or("", |r| r.name.as_str());
        run = run.push(
            row![
                text(format!(
                    "Apply \"{rule}\" to {} employee(s) from {}? Basic salaries will change and each increment is added to the employee record.",
                    state.eligible.len(),
                    state.inc_date
                ))
                .size(typography::label())
                .width(Length::Fill),
                action(theme, "Cancel", false, Some(Message::IncCancel)),
                action(theme, "Apply", true, Some(Message::IncApply)),
            ]
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center),
        );
    }

    let eligible = card(
        theme,
        "Eligible employees",
        "",
        if state.eligible.is_empty() {
            labels::muted(theme, "Nobody qualifies yet.", typography::label()).into()
        } else {
            read_only(
                theme,
                &["Employee", "Department", "Last increment or joining", "Months", "Current basic", "Increase", "New basic"],
                eligible_rows(&state.eligible),
            )
        },
    );
    let history_rows = state
        .inc_runs
        .iter()
        .rev()
        .map(|r| {
            let v = |i: usize| r.values.get(i).cloned().unwrap_or_default();
            vec![Cell::text(r.name.clone()), Cell::text(v(0)), Cell::text(v(1)), Cell::text(v(2)), Cell::text(v(3))]
        })
        .collect::<Vec<_>>();
    let history = card(
        theme,
        "Increment history",
        "",
        if history_rows.is_empty() {
            labels::muted(theme, "No automatic increments have been run.", typography::label()).into()
        } else {
            read_only(theme, &["Run", "Date", "Rule", "Employees", "Extra per month"], history_rows)
        },
    );
    scrollable(
        column![rules, form, plain_card(theme, run.into()), eligible, history]
            .spacing(spacing::SPACE_16)
            .padding(spacing::LG),
    )
    .height(Length::Fill)
    .into()
}

/// Wraps content in a plain card with no heading.
fn plain_card<'a>(theme: Theme, body: Element<'a, Message>) -> Element<'a, Message> {
    container(body)
        .padding(spacing::card_pad())
        .width(Length::Fill)
        .style(panels::card(theme, crate::frontend::components::states::RADIUS_LG))
        .into()
}

fn stat<'a>(theme: Theme, label: &str, value: String, sub: &str) -> Element<'a, Message> {
    container(
        column![
            labels::muted(theme, label.to_string(), typography::caption()),
            labels::strong(theme, value, typography::emphasis()),
            labels::muted(theme, sub.to_string(), typography::caption()),
        ]
        .spacing(spacing::SPACE_4),
    )
    .padding(spacing::card_pad())
    .width(Length::FillPortion(1))
    .style(panels::card(theme, crate::frontend::components::states::RADIUS_LG))
    .into()
}

/// Self-service: what one employee sees about themselves.
pub fn self_service(state: &State, theme: Theme) -> Element<'_, Message> {
    let names: Vec<String> = state
        .team
        .iter()
        .filter(|e| e.status == "Active")
        .map(|e| format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string())
        .collect();
    let picker = pick_list(names, state.employee.clone(), Message::Employee)
        .placeholder("View as employee")
        .style(dropdown::style(theme))
        .menu_style(dropdown::dropdown_menu(theme))
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fixed(spacing::SEARCH_WIDTH));
    let month = text_input("YYYY-MM", &state.ss_month)
        .on_input(Message::SsMonth)
        .style(inputs::text(theme))
        .size(typography::form_input())
        .padding([spacing::SPACE_10, spacing::SPACE_12])
        .width(Length::Fixed(spacing::SEARCH_WIDTH / 2.0));
    let chooser = card(
        theme,
        "Employee self-service",
        "This shows what an employee sees and can do for themselves. Choose an employee to view their portal.",
        row![
            column![labels::field_label(theme, "View as"), picker].spacing(spacing::SPACE_6),
            column![labels::field_label(theme, "Month"), month].spacing(spacing::SPACE_6),
        ]
        .spacing(spacing::LG)
        .into(),
    );
    let mut page = column![chooser].spacing(spacing::SPACE_16).padding(spacing::LG);
    let Some(portal) = &state.portal else {
        page = page.push(labels::muted(theme, "Choose an employee to see what they would see.", typography::label()));
        return scrollable(page).height(Length::Fill).into();
    };
    page = page.push(portal_body(portal, state, theme));
    scrollable(page).height(Length::Fill).into()
}

fn portal_body<'a>(portal: &'a Portal, state: &'a State, theme: Theme) -> Element<'a, Message> {
    let first = portal.leave.first();
    let stats = row![
        stat(
            theme,
            &format!("Net pay for {}", state.ss_month),
            labels::money(portal.net_pay),
            &format!("Gross {}", labels::money(portal.gross_pay)),
        ),
        stat(
            theme,
            &format!("{} balance", first.map_or("Leave", |l| l.leave_type.as_str())),
            format!("{} days", first.map_or(0.to_string(), |l| l.balance.normalize().to_string())),
            &format!("Of {} this year", first.map_or(0.to_string(), |l| l.entitled.normalize().to_string())),
        ),
        stat(
            theme,
            "Loan and advance balance",
            labels::money(portal.loan_balance),
            &format!("{} active", portal.active_loans),
        ),
        stat(theme, "Open requests", portal.open_requests.to_string(), "Leave, loans and separation"),
    ]
    .spacing(spacing::SPACE_16);

    let actions = card(
        theme,
        &portal.name,
        "",
        row![
            action(theme, "Apply for leave", true, Some(Message::SelfService(SelfAction::ApplyForLeave))),
            action(theme, "Request advance", false, Some(Message::SelfService(SelfAction::RequestAdvance))),
            action(theme, "Request loan", false, Some(Message::SelfService(SelfAction::RequestLoan))),
            action(theme, "View payslip", false, Some(Message::SelfService(SelfAction::ViewPayslip))),
            action(theme, "Submit resignation", false, Some(Message::SelfService(SelfAction::SubmitResignation))),
        ]
        .spacing(spacing::SPACE_8)
        .into(),
    );

    let mut profile = column![].spacing(spacing::SPACE_8);
    for (k, v) in &portal.profile {
        profile = profile.push(labels::pair(theme, *k, if v.is_empty() { "—".to_string() } else { v.clone() }));
    }
    let mut attendance = column![].spacing(spacing::SPACE_8);
    for (status, days) in &portal.attendance {
        attendance = attendance.push(labels::pair(theme, *status, format!("{days} day(s)")));
    }
    let two = row![
        container(card(theme, "My profile", "", profile.into())).width(Length::FillPortion(1)),
        container(card(theme, &format!("My attendance in {}", state.ss_month), "", attendance.into()))
            .width(Length::FillPortion(1)),
    ]
    .spacing(spacing::SPACE_16);

    let leave = card(
        theme,
        "My leave balance",
        "",
        read_only(
            theme,
            &["Leave type", "Entitled", "Used", "Pending", "Balance"],
            portal
                .leave
                .iter()
                .map(|l| {
                    vec![
                        Cell::text(l.leave_type.clone()),
                        Cell::text(l.entitled.normalize().to_string()),
                        Cell::text(l.used.normalize().to_string()),
                        Cell::text(l.pending.normalize().to_string()),
                        Cell::text(l.balance.normalize().to_string()),
                    ]
                })
                .collect(),
        ),
    );

    let mut requests = column![].spacing(spacing::SPACE_8);
    if portal.requests.is_empty() {
        requests = requests.push(labels::muted(theme, "No requests yet.", typography::label()));
    }
    for r in &portal.requests {
        let mut line = row![
            text(r.kind.clone()).size(typography::label()).width(Length::FillPortion(2)),
            text(r.details.clone()).size(typography::label()).width(Length::FillPortion(3)),
            container(badges::status_pill(theme, r.status.clone(), tone_of(&r.status)))
                .width(Length::FillPortion(1)),
        ]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center);
        if let Some(record) = &r.cancel {
            line = line.push(action(theme, "Cancel", false, Some(Message::CancelLeave(record.clone()))));
        }
        requests = requests.push(line);
    }
    column![stats, actions, two, leave, card(theme, "My requests", "", requests.into())]
        .spacing(spacing::SPACE_16)
        .into()
}

fn tone_of(status: &str) -> BadgeTone {
    workflow_view::status_tone(status)
}
