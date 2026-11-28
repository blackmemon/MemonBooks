//! The information dialog (`.dlg` with a table): a centred `--pop` card on
//! the dimmed scrim -- title, a muted line, a paragraph, an optional
//! three-column table and the footer buttons. The journal-entry dialog of the
//! Dashboard is the first user.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, text, Space};
use iced::{Element, Length};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::topbar::{popover, scrim};
use crate::frontend::components::{button as button_style, checkbox, fonts, labels, record_drawer, spacing, states, typography};

/// `.dlg` is at most 520 px wide; a table reads better a little wider.
const DIALOG_WIDTH: f32 = 560.0;

/// One footer button: its label, message and whether it is the primary one.
pub struct Action<M> {
    pub label: &'static str,
    pub on_press: M,
    pub primary: bool,
}

/// A table row: the account and the debit and credit columns (the last two
/// right-aligned); `bold` marks the total.
pub struct TableRow {
    pub cells: [String; 3],
    pub bold: bool,
}

pub struct Info<'a, M> {
    pub theme: Theme,
    pub title: String,
    pub subtitle: String,
    pub text: String,
    pub headers: [&'a str; 3],
    pub rows: Vec<TableRow>,
    pub actions: Vec<Action<M>>,
    pub on_close: M,
}

fn table_cell<'a, M: 'a>(theme: Theme, value: String, width: Length, right: bool, bold: bool, header: bool) -> Element<'a, M> {
    let mut t = text(value).size(if header { typography::caption() } else { typography::label() });
    t = if header {
        t.color(theme.neutral_front()).font(fonts::MEDIUM)
    } else if bold {
        t.color(theme.text_primary()).font(fonts::SEMIBOLD)
    } else {
        t.color(theme.text_primary())
    };
    container(t)
        .width(width)
        .align_x(if right { Horizontal::Right } else { Horizontal::Left })
        .into()
}

pub fn info<'a, M: Clone + 'a>(config: Info<'a, M>) -> Element<'a, M> {
    let Info { theme, title, subtitle, text: body, headers, rows, actions, on_close } = config;
    let widths = [Length::FillPortion(3), Length::FillPortion(1), Length::FillPortion(1)];
    let mut table = column![row![
        table_cell(theme, headers[0].to_string(), widths[0], false, false, true),
        table_cell(theme, headers[1].to_string(), widths[1], true, false, true),
        table_cell(theme, headers[2].to_string(), widths[2], true, false, true),
    ]
    .spacing(spacing::SPACE_12)]
    .spacing(spacing::SPACE_8);
    for r in rows {
        let [a, b, c] = r.cells;
        table = table.push(
            row![
                table_cell(theme, a, widths[0], false, r.bold, false),
                table_cell(theme, b, widths[1], true, r.bold, false),
                table_cell(theme, c, widths[2], true, r.bold, false),
            ]
            .spacing(spacing::SPACE_12),
        );
    }
    let mut buttons = row![Space::with_width(Length::Fill)].spacing(spacing::SPACE_8);
    for a in actions {
        let b = button(text(a.label).size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16]);
        let b = if a.primary {
            b.style(button_style::primary(theme))
        } else {
            b.style(button_style::outlined(theme, false))
        };
        buttons = buttons.push(b.on_press(a.on_press));
    }
    let card = container(
        column![
            text(title).size(typography::subtitle()).font(fonts::SEMIBOLD),
            labels::muted(theme, subtitle, typography::label()),
            text(body).size(typography::label()),
            table,
            buttons,
        ]
        .spacing(spacing::SPACE_12),
    )
    .padding(spacing::SPACE_20)
    .width(Length::Fixed(DIALOG_WIDTH))
    .style(popover(theme, states::RADIUS_LG, true));
    scrim(theme, card.into(), on_close, Horizontal::Center, Vertical::Center, iced::Padding::from(spacing::MD), true)
}

/// The Add/Edit dialog of a master list (`editDlg`): title, a muted line,
/// the errors, a two-column grid of fields and Cancel / Save.
pub struct Form<'a, M> {
    pub theme: Theme,
    pub title: String,
    pub subtitle: String,
    pub fields: Vec<record_drawer::Field<'a, M>>,
    pub errors: Vec<String>,
    pub cancel: M,
    pub save_label: String,
    pub on_save: M,
}

/// `.dlg` at most 520 px wide.
const FORM_DIALOG_WIDTH: f32 = 520.0;

pub fn form<'a, M: Clone + 'a>(config: Form<'a, M>) -> Element<'a, M> {
    form_with(config, None, None)
}

/// [`form`] with an extra block under the fields (workflow steps) and an
/// optional destructive Delete button at the left of the footer.
pub fn form_with<'a, M: Clone + 'a>(config: Form<'a, M>, extra: Option<Element<'a, M>>, delete: Option<M>) -> Element<'a, M> {
    let Form { theme, title, subtitle, fields, errors, cancel, save_label, on_save } = config;
    let cells: Vec<(Element<'a, M>, bool)> = fields.into_iter().map(|f| record_drawer::field_view(theme, f)).collect();
    let mut body = column![
        text(title).size(typography::subtitle()).font(fonts::SEMIBOLD),
        labels::muted(theme, subtitle, typography::label()),
    ]
    .spacing(spacing::SPACE_4);
    if !errors.is_empty() {
        let mut list = column![].spacing(spacing::SPACE_4);
        for e in errors {
            list = list.push(text(e).size(typography::label()).color(theme.negative_front()));
        }
        body = body.push(list);
    }
    let mut buttons = row![].spacing(spacing::SPACE_8);
    if let Some(message) = delete {
        buttons = buttons.push(
            button(text("Delete").size(typography::label()).font(fonts::MEDIUM))
                .padding([spacing::SPACE_8, spacing::SPACE_16])
                .style(button_style::destructive(theme))
                .on_press(message),
        );
    }
    let buttons = buttons.push(Space::with_width(Length::Fill)).push(
        button(text("Cancel").size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::outlined(theme, false))
            .on_press(cancel.clone()),
    );
    let buttons = buttons.push(
        button(text(save_label).size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::primary(theme))
            .on_press(on_save),
    );
    let mut inner = column![body, record_drawer::grid(cells, spacing::SPACE_12, spacing::SPACE_16)].spacing(spacing::SPACE_16);
    if let Some(extra) = extra {
        inner = inner.push(extra);
    }
    let card = container(inner.push(buttons))
    .padding(spacing::SPACE_20)
    .width(Length::Fixed(FORM_DIALOG_WIDTH))
    .style(popover(theme, states::RADIUS_LG, true));
    scrim(theme, card.into(), cancel, Horizontal::Center, Vertical::Center, iced::Padding::from(spacing::MD), true)
}

/// A dialog with a title, a muted line, paragraphs and footer buttons (the
/// artifact's `.dlg` without fields), e.g. a one-time password.
pub fn notice<'a, M: Clone + 'a>(
    theme: Theme,
    title: String,
    subtitle: String,
    lines: Vec<String>,
    actions: Vec<Action<M>>,
    on_close: M,
) -> Element<'a, M> {
    let mut body = column![
        text(title).size(typography::subtitle()).font(fonts::SEMIBOLD),
        labels::muted(theme, subtitle, typography::label()),
    ]
    .spacing(spacing::SPACE_4);
    for line in lines {
        body = body.push(text(line).size(typography::label()));
    }
    let mut buttons = row![Space::with_width(Length::Fill)].spacing(spacing::SPACE_8);
    for a in actions {
        let b = button(text(a.label).size(typography::label()).font(fonts::MEDIUM)).padding([spacing::SPACE_8, spacing::SPACE_16]);
        let b = if a.primary { b.style(button_style::primary(theme)) } else { b.style(button_style::outlined(theme, false)) };
        buttons = buttons.push(b.on_press(a.on_press));
    }
    let card = container(column![body, buttons].spacing(spacing::SPACE_16))
        .padding(spacing::SPACE_20)
        .width(Length::Fixed(FORM_DIALOG_WIDTH))
        .style(popover(theme, states::RADIUS_LG, true));
    scrim(theme, card.into(), on_close, Horizontal::Center, Vertical::Center, iced::Padding::from(spacing::MD), true)
}

/// A dialog holding a read-only table of any number of columns (the roles
/// and permissions guide): the first column left-aligned, the rest equal.
pub fn grid<'a, M: Clone + 'a>(
    theme: Theme,
    title: String,
    subtitle: String,
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
    close_label: &'a str,
    on_close: M,
) -> Element<'a, M> {
    let widths: Vec<Length> = (0..headers.len()).map(|i| Length::FillPortion(if i == 0 { 3 } else { 2 })).collect();
    let line = |cells: Vec<String>, header: bool| {
        let mut r = row![].spacing(spacing::SPACE_12);
        for (cell, width) in cells.into_iter().zip(&widths) {
            r = r.push(table_cell(theme, cell, *width, false, false, header));
        }
        r
    };
    let mut table = column![line(headers, true)].spacing(spacing::SPACE_8);
    for r in rows {
        table = table.push(line(r, false));
    }
    let buttons = row![
        Space::with_width(Length::Fill),
        button(text(close_label).size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::primary(theme))
            .on_press(on_close.clone()),
    ];
    let card = container(
        column![
            text(title).size(typography::subtitle()).font(fonts::SEMIBOLD),
            labels::muted(theme, subtitle, typography::label()),
            table,
            buttons,
        ]
        .spacing(spacing::SPACE_12),
    )
    .padding(spacing::SPACE_20)
    .width(Length::Fixed(GRID_DIALOG_WIDTH))
    .style(popover(theme, states::RADIUS_LG, true));
    scrim(theme, card.into(), on_close, Horizontal::Center, Vertical::Center, iced::Padding::from(spacing::MD), true)
}

/// `.dlg.wide`: room for five columns.
const GRID_DIALOG_WIDTH: f32 = 760.0;

/// The column chooser (`colsDlg`): a checkbox per column, Select All /
/// Deselect All / Reset to Default, and Done.
pub struct Columns<'a, M> {
    pub theme: Theme,
    pub labels: &'a [&'a str],
    pub visible: &'a [bool],
    pub on_toggle: Box<dyn Fn(usize) -> M + 'a>,
    pub on_select_all: M,
    pub on_deselect_all: M,
    pub on_reset: M,
    pub on_done: M,
}

pub fn columns<'a, M: Clone + 'a>(config: Columns<'a, M>) -> Element<'a, M> {
    let Columns { theme, labels: names, visible, on_toggle, on_select_all, on_deselect_all, on_reset, on_done } = config;
    let mut list = column![].spacing(spacing::SPACE_10);
    for (i, name) in names.iter().enumerate() {
        let on = visible.get(i).copied().unwrap_or(true);
        let state = if on { checkbox::CheckState::Checked } else { checkbox::CheckState::Unchecked };
        list = list.push(
            row![
                checkbox::select_box(theme, state, on_toggle(i)),
                text(name.to_string()).size(typography::label()).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_10)
            .align_y(iced::Alignment::Center),
        );
    }
    let outline = |label: &'static str, msg: M| {
        button(text(label).size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_14])
            .style(button_style::outlined(theme, false))
            .on_press(msg)
    };
    let buttons = row![
        outline("Select All", on_select_all),
        outline("Deselect All", on_deselect_all),
        outline("Reset to Default", on_reset),
        Space::with_width(Length::Fill),
        button(text("Done").size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::primary(theme))
            .on_press(on_done.clone()),
    ]
    .spacing(spacing::SPACE_8);
    let card = container(
        column![
            text("Choose columns").size(typography::subtitle()).font(fonts::SEMIBOLD),
            labels::muted(theme, "Select the columns to show in the table.", typography::label()),
            list,
            buttons,
        ]
        .spacing(spacing::SPACE_16),
    )
    .padding(spacing::SPACE_20)
    .width(Length::Fixed(FORM_DIALOG_WIDTH))
    .style(popover(theme, states::RADIUS_LG, true));
    scrim(theme, card.into(), on_done, Horizontal::Center, Vertical::Center, iced::Padding::from(spacing::MD), true)
}

/// A dialog that offers a short list of choices (Load Template), as the
/// artifact's table: title, a muted line, an optional paragraph, a one-column
/// table whose rows end in a small "Use" button, and Close.
pub struct Choose<'a, M> {
    pub theme: Theme,
    pub title: String,
    pub subtitle: String,
    pub text: String,
    /// Column heading of the choices (`Template`).
    pub heading: &'static str,
    pub options: Vec<(String, M)>,
    pub on_close: M,
    #[allow(dead_code)]
    pub marker: std::marker::PhantomData<&'a ()>,
}

pub fn choose<'a, M: Clone + 'a>(config: Choose<'a, M>) -> Element<'a, M> {
    let Choose { theme, title, subtitle, text: body, heading, options, on_close, .. } = config;
    let mut card = column![
        text(title).size(typography::subtitle()).font(fonts::SEMIBOLD),
        labels::muted(theme, subtitle, typography::label()),
    ]
    .spacing(spacing::SPACE_4);
    if !body.is_empty() {
        card = card.push(text(body).size(typography::label()).color(theme.neutral_front()));
    }
    let mut list = column![].spacing(spacing::SPACE_8);
    if !options.is_empty() {
        list = list.push(row![table_cell(theme, heading.to_string(), Length::Fill, false, false, true)]);
    }
    for (label, on_press) in options {
        list = list.push(
            row![
                table_cell(theme, label, Length::Fill, false, false, false),
                button(text("Use").size(typography::caption()).font(fonts::MEDIUM))
                    .padding([spacing::SPACE_4, spacing::SPACE_10])
                    .style(button_style::outlined(theme, false))
                    .on_press(on_press),
            ]
            .spacing(spacing::SPACE_12)
            .align_y(iced::Alignment::Center),
        );
    }
    let buttons = row![
        Space::with_width(Length::Fill),
        button(text("Close").size(typography::label()).font(fonts::MEDIUM))
            .padding([spacing::SPACE_8, spacing::SPACE_16])
            .style(button_style::primary(theme))
            .on_press(on_close.clone()),
    ];
    let card = container(column![card, list, buttons].spacing(spacing::SPACE_16))
        .padding(spacing::SPACE_20)
        .width(Length::Fixed(FORM_DIALOG_WIDTH))
        .style(popover(theme, states::RADIUS_LG, true));
    scrim(theme, card.into(), on_close, Horizontal::Center, Vertical::Center, iced::Padding::from(spacing::MD), true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn the_info_dialog_builds_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Msg> = info(Info {
                theme,
                title: "Journal entry JE-SI-0001".into(),
                subtitle: "2026-01-01 · Sales · Posted".into(),
                text: "Sale invoice".into(),
                headers: ["Account", "Debit", "Credit"],
                rows: vec![
                    TableRow { cells: ["Cash".into(), "10".into(), String::new()], bold: false },
                    TableRow { cells: ["Total".into(), "10".into(), "10".into()], bold: true },
                ],
                actions: vec![Action { label: "Open document", on_press: Msg, primary: false }, Action { label: "Close", on_press: Msg, primary: true }],
                on_close: Msg,
            });
        }
    }

    #[test]
    fn the_form_and_column_dialogs_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Msg> = form(Form {
                theme,
                title: "Add Tax Rate".into(),
                subtitle: "Fill in the details below.".into(),
                fields: vec![record_drawer::Field {
                    label: "Rate Name".into(),
                    value: String::new(),
                    kind: record_drawer::FieldKind::Text,
                    wide: false,
                    required: true,
                    on_input: Box::new(|_| Msg),
                }],
                errors: vec!["Rate Name is required.".into()],
                cancel: Msg,
                save_label: "Add Tax Rate".into(),
                on_save: Msg,
            });
            let _: Element<'_, Msg> = columns(Columns {
                theme,
                labels: &["Code", "Name"],
                visible: &[true, false],
                on_toggle: Box::new(|_| Msg),
                on_select_all: Msg,
                on_deselect_all: Msg,
                on_reset: Msg,
                on_done: Msg,
            });
        }
    }

    #[test]
    fn the_template_dialog_builds_with_and_without_templates() {
        for theme in [Theme::Light, Theme::Dark] {
            for options in [Vec::new(), vec![("Monthly retainer".to_string(), Msg), ("Weekly".to_string(), Msg)]] {
                let _: Element<'_, Msg> = choose(Choose {
                    theme,
                    title: "Load Template".into(),
                    subtitle: "Start a new sale invoice from a saved template.".into(),
                    text: String::new(),
                    heading: "Template",
                    options,
                    on_close: Msg,
                    marker: std::marker::PhantomData,
                });
            }
        }
    }
}
