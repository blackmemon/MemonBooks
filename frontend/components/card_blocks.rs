//! The artifact's page blocks used by General Ledger, Advanced Search and
//! Reports: a titled card (`.card` + `.ch`), a form field, a checkbox field,
//! a read-only table inside a card (`isTable`, `.tb.dense`), the key/value
//! card (`isKV`) and the list-of-items card (`isItems`).

use iced::alignment::Horizontal;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Element, Length};

use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::checkbox::{inline_box, CheckState};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{button as button_style, fonts, icons, labels, panels, spacing, states, table, typography};

/// `.card` with its `.ch` head: a 16 px semibold title over a 12 px muted
/// line, then `body`, all on 20 px padding.
pub fn card<'a, M: 'a>(theme: Theme, title: &str, sub: &str, body: Element<'a, M>) -> Element<'a, M> {
    container(column![titles(theme, title, sub), body].spacing(spacing::SPACE_16))
        .padding(spacing::SPACE_20)
        .width(Length::Fill)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

fn titles<'a, M: 'a>(theme: Theme, title: &str, sub: &str) -> Element<'a, M> {
    let mut titles = column![text(title.to_string()).size(typography::panel_title()).font(fonts::SEMIBOLD).color(theme.text_primary())]
        .spacing(spacing::SPACE_4)
        .width(Length::Fill);
    if !sub.is_empty() {
        titles = titles.push(labels::muted(theme, sub.to_string(), typography::caption()));
    }
    titles.into()
}

/// The `.ch` head: title, optional sub line, and small outlined buttons at
/// the right.
pub fn head<'a, M: Clone + 'a>(theme: Theme, title: &str, sub: &str, buttons: Vec<(String, M)>) -> Element<'a, M> {
    let mut line = row![titles(theme, title, sub)].spacing(spacing::SPACE_12).align_y(Alignment::Start);
    if !buttons.is_empty() {
        let mut group = row![].spacing(spacing::SPACE_8);
        for (label, message) in buttons {
            group = group.push(
                button(text(label).size(typography::caption()).font(fonts::MEDIUM).wrapping(iced::widget::text::Wrapping::None))
                    .padding([spacing::SPACE_8, spacing::SPACE_10])
                    .style(button_style::outlined(theme, false))
                    .on_press(message),
            );
        }
        line = line.push(group);
    }
    line.into()
}

/// `.fld`: a 14 px medium label over the control.
pub fn field<'a, M: 'a>(theme: Theme, label: &str, body: Element<'a, M>, portion: u16) -> Element<'a, M> {
    column![text(label.to_string()).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()), body]
        .spacing(spacing::SPACE_6)
        .width(Length::FillPortion(portion))
        .into()
}

/// The artifact's checkbox field (`fC`): an empty label line over a 36 px
/// row holding the box and its text.
pub fn check_field<'a, M: Clone + 'a>(theme: Theme, label: String, on: bool, message: M) -> Element<'a, M> {
    column![
        Space::with_height(Length::Fixed(typography::label() * 1.3)),
        container(
            row![
                inline_box(theme, if on { CheckState::Checked } else { CheckState::Unchecked }, message),
                text(label).size(typography::label()).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center),
        )
        .height(Length::Fixed(spacing::grown(spacing::CONTROL_HEIGHT)))
        .align_y(iced::alignment::Vertical::Center),
    ]
    .spacing(spacing::SPACE_6)
    .width(Length::FillPortion(1))
    .into()
}

/// Lays `items` (each with a column span out of `per`) into rows of `per`
/// equal columns, like the artifact's auto-fill grid.
pub fn grid<'a, M: 'a>(items: Vec<(u16, Element<'a, M>)>, per: u16) -> Element<'a, M> {
    let mut out = column![].spacing(spacing::SPACE_16);
    let mut line = row![].spacing(spacing::SPACE_16).align_y(Alignment::Start);
    let mut used = 0u16;
    for (span, element) in items {
        let span = span.min(per);
        if used + span > per {
            if used < per {
                line = line.push(Space::with_width(Length::FillPortion(per - used)));
            }
            out = out.push(line);
            line = row![].spacing(spacing::SPACE_16).align_y(Alignment::Start);
            used = 0;
        }
        line = line.push(container(element).width(Length::FillPortion(span)));
        used += span;
    }
    if used > 0 {
        if used < per {
            line = line.push(Space::with_width(Length::FillPortion(per - used)));
        }
        out = out.push(line);
    }
    out.into()
}

/// `.afoot td`: `--mut` at 40 %.
const FOOT_ALPHA: f32 = 0.4;

/// One table cell.
pub enum Cell<M> {
    Text(String),
    /// `.mono`: 13 px monospace (entry numbers, section labels).
    Mono(String),
    /// A link-styled button.
    Link(String, M),
    /// A link marked as the current one (the artifact's leading `▸`).
    Current(String, M),
    Tag(String, BadgeTone),
    /// A small outlined button (`CB`), like the head's buttons.
    Button(String, M),
}

pub struct Col {
    pub label: String,
    pub portion: u16,
    pub right: bool,
}

impl Col {
    pub fn new(label: &str, portion: u16, right: bool) -> Self {
        Self { label: label.to_string(), portion, right }
    }
}

pub struct Table<M> {
    pub title: String,
    pub sub: String,
    pub buttons: Vec<(String, M)>,
    pub cols: Vec<Col>,
    pub rows: Vec<Vec<Cell<M>>>,
    /// Bold rows under a rule (`tfoot .afoot`).
    pub foot: Vec<Vec<String>>,
    pub empty: String,
}

fn aligned<'a, M: 'a>(content: Element<'a, M>, col: &Col) -> Element<'a, M> {
    container(content)
        .width(Length::FillPortion(col.portion))
        .align_x(if col.right { Horizontal::Right } else { Horizontal::Left })
        .into()
}

fn body_text<'a, M: 'a>(theme: Theme, value: String, bold: bool) -> Element<'a, M> {
    let t = text(value).size(typography::label()).color(theme.text_primary());
    if bold { t.font(fonts::SEMIBOLD).into() } else { t.into() }
}

/// `isTable`: a card with its head, a header row, 40 px rows divided by
/// hairlines, optional bold footer rows, and a centred empty line.
pub fn table<'a, M: Clone + 'a>(theme: Theme, t: Table<M>) -> Element<'a, M> {
    let Table { title, sub, buttons, cols, rows, foot, empty } = t;
    let pad = |e: Element<'a, M>| -> Element<'a, M> { container(e).padding([spacing::SPACE_10, spacing::SPACE_20]).width(Length::Fill).into() };
    let mut header = row![].spacing(spacing::SPACE_16).align_y(Alignment::Center);
    for c in &cols {
        header = header.push(aligned(labels::muted(theme, c.label.clone(), typography::caption()).font(fonts::MEDIUM).into(), c));
    }
    let mut body = column![
        container(head(theme, &title, &sub, buttons)).padding(iced::Padding { top: spacing::SPACE_20, right: spacing::SPACE_20, bottom: 0.0, left: spacing::SPACE_20 }),
        Space::with_height(Length::Fixed(spacing::SPACE_8)),
        pad(header.into()),
        table::divider_line_full(theme),
    ];
    if rows.is_empty() {
        body = body.push(
            container(labels::muted(theme, empty, typography::label()))
                .width(Length::Fill)
                .height(Length::Fixed(96.0))
                .align_x(Horizontal::Center)
                .align_y(iced::alignment::Vertical::Center),
        );
    }
    for cells in rows {
        let mut line = row![].spacing(spacing::SPACE_16).align_y(Alignment::Center);
        for (cell, c) in cells.into_iter().zip(&cols) {
            let element: Element<'a, M> = match cell {
                Cell::Text(v) => body_text(theme, v, false),
                Cell::Mono(v) => text(v).size(typography::small()).font(fonts::MONO).color(theme.text_primary()).into(),
                Cell::Link(v, m) => button(text(v).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()))
                    .padding(0)
                    .style(button_style::bare(theme))
                    .on_press(m)
                    .into(),
                Cell::Current(v, m) => button(
                    row![
                        icons::icon(icons::CHEVRON_RIGHT).size(typography::caption()).color(theme.text_primary()),
                        text(v).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
                    ]
                    .spacing(spacing::SPACE_4)
                    .align_y(Alignment::Center),
                )
                .padding(0)
                .style(button_style::bare(theme))
                .on_press(m)
                .into(),
                Cell::Tag(v, tone) => badges::status_pill_sm(theme, v, tone),
                Cell::Button(v, m) => button(text(v).size(typography::caption()).font(fonts::MEDIUM).wrapping(iced::widget::text::Wrapping::None))
                    .padding([spacing::SPACE_6, spacing::SPACE_10])
                    .style(button_style::outlined(theme, false))
                    .on_press(m)
                    .into(),
            };
            line = line.push(aligned(element, c));
        }
        body = body.push(pad(line.into())).push(container(Space::with_height(Length::Fixed(1.0))).width(Length::Fill).style(table::divider(theme)));
    }
    for (i, cells) in foot.into_iter().enumerate() {
        let mut line = row![].spacing(spacing::SPACE_16).align_y(Alignment::Center);
        for (v, c) in cells.into_iter().zip(&cols) {
            line = line.push(aligned(body_text(theme, v, true), c));
        }
        if i == 0 {
            body = body.push(table::divider_line_full(theme));
        }
        let tint = iced::Color { a: FOOT_ALPHA, ..theme.neutral_bg() };
        body = body.push(
            container(pad(line.into()))
                .width(Length::Fill)
                .style(move |_: &iced::Theme| container::Style { background: Some(iced::Background::Color(tint)), ..container::Style::default() }),
        );
    }
    container(body).width(Length::Fill).clip(true).style(panels::card(theme, states::RADIUS_LG)).into()
}

/// `isKV`: a card of muted keys over medium values.
pub fn kv_card<'a, M: 'a>(theme: Theme, title: &str, items: Vec<(&str, String)>) -> Element<'a, M> {
    let mut list = column![].spacing(spacing::SPACE_14);
    for (k, v) in items {
        list = list.push(
            column![
                labels::muted(theme, k.to_string(), typography::caption()),
                text(v).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_2),
        );
    }
    card(theme, title, "", list.into())
}

/// `isKV` with a sub line, laid out in two columns (`.s6` cards).
pub fn kv_grid_card<'a, M: 'a>(theme: Theme, title: &str, sub: &str, items: Vec<(&str, String)>) -> Element<'a, M> {
    let cells = items
        .into_iter()
        .map(|(k, v)| {
            let cell: Element<'a, M> = column![
                labels::muted(theme, k.to_string(), typography::caption()),
                text(v).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_2)
            .width(Length::Fill)
            .into();
            (1, cell)
        })
        .collect();
    card(theme, title, sub, grid(cells, 2))
}

/// `isItems`: rows of a title and sub line with a value at the right, or
/// `none` when there are no rows.
pub fn items_card<'a, M: 'a>(theme: Theme, title: &str, rows: Vec<(String, String, String)>, none: &str) -> Element<'a, M> {
    let mut list = column![].spacing(spacing::SPACE_12);
    if rows.is_empty() {
        list = list.push(labels::muted(theme, none.to_string(), typography::caption()));
    }
    for (t, s, v) in rows {
        list = list.push(
            row![
                column![
                    text(t).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
                    labels::muted(theme, s, typography::caption()),
                ]
                .spacing(spacing::SPACE_2)
                .width(Length::Fill),
                text(v).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center),
        );
    }
    card(theme, title, "", list.into())
}

/// An amount as the artifact prints it: at most two decimals, none when
/// whole, thousands grouped (`50000.00` is `50,000`). Text stays as it is.
pub fn amount(value: &str) -> String {
    match value.trim().parse::<rust_decimal::Decimal>() {
        Ok(d) => group_thousands(&d.round_dp(2).normalize().to_string()),
        Err(_) => value.to_string(),
    }
}

/// `1234567.5` as `1,234,567.5`; anything that is not a plain number is
/// returned as it is.
pub fn group_thousands(value: &str) -> String {
    let v = value.trim();
    let (sign, digits) = v.strip_prefix('-').map_or(("", v), |d| ("-", d));
    let (int, frac) = digits.split_once('.').map_or((digits, None), |(i, f)| (i, Some(f)));
    if int.is_empty() || !int.chars().all(|c| c.is_ascii_digit()) || frac.is_some_and(|f| !f.chars().all(|c| c.is_ascii_digit())) {
        return value.to_string();
    }
    let mut out = String::new();
    for (i, c) in int.chars().enumerate() {
        if i > 0 && (int.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    match frac {
        Some(f) => format!("{sign}{out}.{f}"),
        None => format!("{sign}{out}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thousands_are_grouped_and_text_is_left_alone() {
        assert_eq!(group_thousands("1234567.50"), "1,234,567.50");
        assert_eq!(group_thousands("-9876"), "-9,876");
        assert_eq!(group_thousands("999"), "999");
        assert_eq!(group_thousands("2025-11"), "2025-11");
        assert_eq!(group_thousands(""), "");
        assert_eq!(group_thousands("JE-1001"), "JE-1001");
        assert_eq!(amount("50000.00"), "50,000");
        assert_eq!(amount("157209.60"), "157,209.6");
        assert_eq!(amount("0.00"), "0");
        assert_eq!(amount("2025-11"), "2025-11");
    }

    #[test]
    fn every_block_builds_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let t = Table::<u8> {
                title: "T".into(),
                sub: "s".into(),
                buttons: vec![("Export CSV".into(), 1)],
                cols: vec![Col::new("A", 2, false), Col::new("B", 1, true)],
                rows: vec![vec![Cell::Mono("x".into()), Cell::Link("1".into(), 2)], vec![Cell::Text("y".into()), Cell::Tag("Posted".into(), BadgeTone::Positive)]],
                foot: vec![vec!["Total".into(), "3".into()]],
                empty: String::new(),
            };
            let _: Element<'_, u8> = table(theme, t);
            let _: Element<'_, u8> = table(theme, Table { title: "E".into(), sub: String::new(), buttons: vec![], cols: vec![Col::new("A", 1, false)], rows: vec![], foot: vec![], empty: "No data".into() });
            let _: Element<'_, u8> = kv_card(theme, "K", vec![("a", "b".into())]);
            let _: Element<'_, u8> = items_card(theme, "I", vec![], "none");
            let _: Element<'_, u8> = items_card(theme, "I", vec![("a".into(), "b".into(), "c".into())], "none");
            let _: Element<'_, u8> = grid(vec![(2, Space::new(1, 1).into()), (1, Space::new(1, 1).into()), (2, Space::new(1, 1).into())], 3);
            let _: Element<'_, u8> = check_field(theme, "x".into(), true, 1u8);
        }
    }
}
