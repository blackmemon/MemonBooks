//! The artifact's list page, shared by every list screen: the title block
//! (`.ph`), the one-row toolbar (segmented tabs, search, Reset All, Columns,
//! Export CSV and the primary Add button) and the table card with its
//! "Showing a–b of n" footer (`.pgn`).

use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, pick_list, row, scrollable, stack, text, text_input, Space};
use iced::{Alignment, Background, Element, Length, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::flow_row::flow_row;
use crate::frontend::components::{
    button as button_style, dropdown, fonts, icons, inputs, panels, spacing, states, tabs, typography,
};

/// `.ph`: a 24 px bold title over a 14 px muted line, 24 px below.
pub fn title_block<'a, M: 'a>(theme: Theme, title: &'a str, subtitle: &'a str) -> Element<'a, M> {
    container(
        column![
            text(title)
                .size(typography::title())
                .font(fonts::BOLD)
                .color(theme.text_primary()),
            text(subtitle).size(typography::label()).color(theme.neutral_front()),
        ]
        .spacing(spacing::SPACE_4),
    )
    .padding(iced::Padding {
        top: 0.0,
        right: 0.0,
        bottom: spacing::SPACE_24,
        left: 0.0,
    })
    .into()
}

/// The toolbar search box: 0.88 of the 288 px search at full width; on a
/// narrow window it shrinks (the artifact's flex item) so the buttons still
/// share its row on a tablet, and stays near 180 px on a phone.
pub fn search_width() -> f32 {
    search_width_for(crate::frontend::components::font_scale::window_width())
}

fn search_width_for(window: f32) -> f32 {
    let full = spacing::SEARCH_WIDTH * 0.88;
    if window >= NARROW_BELOW {
        return full;
    }
    (window - TOOLBAR_OTHERS).clamp(spacing::SEARCH_WIDTH * 0.62, full)
}

/// Under this window width the toolbar wraps (`.abar`).
const NARROW_BELOW: f32 = 1180.0;

/// Page padding, the segmented control, the buttons and the gaps around the
/// search box in the one-row toolbar (a measured allowance, in px).
const TOOLBAR_OTHERS: f32 = 709.0;

/// Whether the window is narrower than the toolbar's one-row layout needs.
fn is_narrow() -> bool {
    crate::frontend::components::font_scale::window_width() < NARROW_BELOW
}

/// [`title_block`] for text built at run time.
pub fn title_block_owned<'a, M: 'a>(theme: Theme, title: String, subtitle: String) -> Element<'a, M> {
    container(
        column![
            text(title).size(typography::title()).font(fonts::BOLD).color(theme.text_primary()),
            text(subtitle).size(typography::label()).color(theme.neutral_front()),
        ]
        .spacing(spacing::SPACE_4),
    )
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: spacing::SPACE_24, left: 0.0 })
    .into()
}

/// What the toolbar row shows and sends.
pub struct Bar<'a, M> {
    pub theme: Theme,
    /// `(label, count)` of each segment and which is current.
    pub tabs: Vec<(String, Option<usize>)>,
    pub active_tab: usize,
    pub on_tab: Box<dyn Fn(usize) -> M + 'a>,
    pub search: &'a str,
    pub search_placeholder: &'a str,
    pub on_search: Box<dyn Fn(String) -> M + 'a>,
    pub on_reset: M,
    pub on_columns: M,
    pub on_export: M,
    /// The primary button's label, and its message.
    pub add_label: &'a str,
    pub on_add: M,
    /// Whether the Columns button is shown (Bank Accounts and the Chart of
    /// Accounts have none).
    pub columns_button: bool,
    /// An element right of the search box (the Chart of Accounts' type filter).
    pub after_search: Option<Element<'a, M>>,
    /// Buttons before Reset All (Expand all, Collapse all).
    pub leading_tools: Vec<Element<'a, M>>,
}

/// Height of the search box and the buttons beside it.
fn toolbar_height() -> f32 {
    spacing::grown(36.0)
}

/// A 32 px outlined button of the toolbar (`.btn.out`, 12 px label).
pub fn tool_button<'a, M: Clone + 'a>(theme: Theme, label: &'a str, on_press: M) -> Element<'a, M> {
    button(
        text(label)
            .size(typography::caption())
            .font(fonts::MEDIUM)
            .wrapping(Wrapping::None),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_10])
    .style(button_style::outlined(theme, false))
    .on_press(on_press)
    .into()
}

/// A step button of a run card (`.btn` or `.btn.out`): primary when
/// `primary`, greyed out and inert when `on_press` is `None`.
pub fn step_button<'a, M: Clone + 'a>(theme: Theme, label: &'a str, primary: bool, on_press: Option<M>) -> Element<'a, M> {
    let b = button(text(label).size(typography::caption()).font(fonts::MEDIUM).wrapping(Wrapping::None)).padding([spacing::SPACE_8, spacing::SPACE_10]);
    let b = if primary { b.style(button_style::primary(theme)) } else { b.style(button_style::outlined(theme, false)) };
    b.on_press_maybe(on_press).into()
}

/// What a list page may add to the toolbar: the Export button's label, and
/// a second line of buttons (the document lists put Load Template and the
/// primary button there, as the artifact's wrapped `.abar` does).
pub struct Extras<'a, M> {
    pub export_label: &'a str,
    pub second_row: Vec<Element<'a, M>>,
    /// Whether the primary button ends the second line instead of the first.
    pub add_in_second_row: bool,
}

/// The one-row toolbar of a list page.
pub fn bar<'a, M: Clone + 'a>(config: Bar<'a, M>) -> Element<'a, M> {
    bar_ext(config, Extras { export_label: "Export CSV", second_row: Vec::new(), add_in_second_row: false })
}

/// [`bar`] with the extras of [`Extras`].
pub fn bar_ext<'a, M: Clone + 'a>(config: Bar<'a, M>, extras: Extras<'a, M>) -> Element<'a, M> {
    let Extras { export_label, second_row, add_in_second_row } = extras;
    let Bar {
        theme,
        tabs: items,
        active_tab,
        on_tab,
        search,
        search_placeholder,
        on_search,
        on_reset,
        on_columns,
        on_export,
        add_label,
        on_add,
        columns_button,
        after_search,
        leading_tools,
    } = config;
    let search_box = stack![
        text_input(search_placeholder, search)
            .style(inputs::text(theme))
            .on_input(on_search)
            .padding(iced::Padding {
                top: spacing::SPACE_8,
                right: spacing::SPACE_12,
                bottom: spacing::SPACE_8,
                left: 34.0,
            })
            .size(typography::small())
            .width(Length::Fill),
        container(
            icons::icon(icons::SEARCH)
                .size(typography::label())
                .color(theme.neutral_front())
        )
        .padding([spacing::SPACE_8, spacing::SPACE_12]),
    ]
    .width(Length::Fixed(search_width()))
    .height(Length::Fixed(toolbar_height()));
    let add = button(
        row![
            icons::icon(icons::ADD).size(typography::label()),
            text(add_label)
                .size(typography::caption())
                .font(fonts::MEDIUM)
                .wrapping(Wrapping::None),
        ]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_12])
    .style(button_style::primary(theme))
    .on_press(on_add);
    let mut tail: Vec<Element<'a, M>> = Vec::new();
    let (add, second_row) = if add_in_second_row {
        let line = row(second_row).push(add).spacing(spacing::SPACE_8).align_y(Alignment::Center);
        (None, Some(line))
    } else {
        // The extra tools sit in the first row, between Export and the add button.
        tail = second_row;
        (Some(add), None)
    };
    let segments = tabs::segmented(theme, &items, active_tab, on_tab);
    let first: Element<'a, M> = if is_narrow() {
        // `.abar` wraps: the segments, the search box and the buttons flow
        // onto as many lines as the window needs.
        let mut items: Vec<Element<'a, M>> = vec![segments, search_box.into()];
        items.extend(after_search);
        let push_from = items.len();
        items.extend(leading_tools);
        items.push(tool_button(theme, "Reset All", on_reset));
        items.extend(columns_button.then(|| tool_button(theme, "Columns", on_columns)));
        items.push(tool_button(theme, export_label, on_export));
        items.extend(tail);
        items.extend(add.map(Element::from));
        flow_row(items, push_from, spacing::SPACE_8)
    } else {
        row![segments, search_box]
            .push_maybe(after_search)
            .push(Space::with_width(Length::Fill))
            .extend(leading_tools)
            .push(tool_button(theme, "Reset All", on_reset))
            .push_maybe(columns_button.then(|| tool_button(theme, "Columns", on_columns)))
            .push(tool_button(theme, export_label, on_export))
            .extend(tail)
            .push_maybe(add)
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Shrink)
            .into()
    };
    match second_row {
        Some(line) => column![first, line].spacing(spacing::SPACE_8).into(),
        None => first,
    }
}

/// The footer's state: which rows are on show and the paging messages.
pub struct Footer<'a, M> {
    pub theme: Theme,
    /// First and last row shown (1-based) and the total; `0, 0` when empty.
    pub from: usize,
    pub to: usize,
    pub total: usize,
    pub page: usize,
    pub pages: usize,
    pub page_size: usize,
    pub page_sizes: &'a [usize],
    pub on_previous: M,
    pub on_next: M,
    pub on_page_size: Box<dyn Fn(usize) -> M + 'a>,
}

/// `Showing 1–6 of 6`.
pub fn range_label(from: usize, to: usize, total: usize) -> String {
    if total == 0 {
        "Showing 0 of 0".to_string()
    } else {
        format!("Showing {from}–{to} of {total}")
    }
}

/// `.pgn`: the range on the left; rows-per-page, Previous and Next on the
/// right, above a hairline.
pub fn footer<'a, M: Clone + 'a>(config: Footer<'a, M>) -> Element<'a, M> {
    let Footer {
        theme,
        from,
        to,
        total,
        page,
        pages,
        page_size,
        page_sizes,
        on_previous,
        on_next,
        on_page_size,
    } = config;
    let nav = |label: &'a str, target: Option<M>| -> Element<'a, M> {
        button(text(label).size(typography::caption()).font(fonts::MEDIUM).wrapping(Wrapping::None))
            .padding([spacing::SPACE_8, spacing::SPACE_12])
            .style(button_style::outlined(theme, false))
            .on_press_maybe(target)
            .into()
    };
    let mut pager = row![].spacing(spacing::SPACE_8).align_y(Alignment::Center);
    // No sizes to choose from: the page size is fixed and the picker is left out.
    if !page_sizes.is_empty() {
        pager = pager
            .push(text("Rows").size(typography::caption()).color(theme.neutral_front()))
            .push(
                pick_list(page_sizes, Some(page_size), on_page_size)
                    .padding([spacing::SPACE_4, spacing::SPACE_8])
                    .text_size(typography::caption())
                    .style(dropdown::style(theme))
                    .menu_style(dropdown::dropdown_menu(theme)),
            );
    }
    pager = pager
        .push(nav("Previous", (page > 0).then_some(on_previous)))
        .push(nav("Next", (page + 1 < pages).then_some(on_next)));
    column![
        container(Space::with_height(Length::Fixed(1.0)))
            .width(Length::Fill)
            .style(move |_: &IcedTheme| container::Style {
                background: Some(Background::Color(theme.neutral_border())),
                ..container::Style::default()
            }),
        container(footer_row(
            text(range_label(from, to, total)).size(typography::caption()).color(theme.neutral_front()).wrapping(Wrapping::None),
            pager,
        ))
        .padding([spacing::SPACE_12, spacing::card_pad()]),
    ]
    .into()
}

/// `.pgn`: one line, or wrapped onto two where the window is narrow
/// (`flex-wrap: wrap`).
fn footer_row<'a, M: 'a>(range: iced::widget::Text<'a>, pager: iced::widget::Row<'a, M>) -> Element<'a, M> {
    if is_narrow() {
        return flow_row(vec![range.into(), pager.into()], 1, spacing::SPACE_12);
    }
    row![range, Space::with_width(Length::Fill), pager].align_y(Alignment::Center).into()
}

/// The table card: the table (it sizes to its rows) over the footer, in a
/// 14 px-radius bordered `--card` surface that clips its corners.
pub fn card<'a, M: Clone + 'a>(
    theme: Theme,
    table: Element<'a, M>,
    footer: Element<'a, M>,
) -> Element<'a, M> {
    container(column![table, footer])
        .width(Length::Fill)
        .clip(true)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

/// A page body that scrolls as a whole, with the artifact's 24 px gutter.
pub fn page<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    scrollable(
        container(content)
            .padding([0.0, spacing::page_gutter()])
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn the_range_reads_showing_from_to_of_total() {
        assert_eq!(range_label(1, 6, 6), "Showing 1–6 of 6");
        assert_eq!(range_label(11, 20, 35), "Showing 11–20 of 35");
        assert_eq!(range_label(0, 0, 0), "Showing 0 of 0");
    }

    #[test]
    fn the_toolbar_footer_and_card_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Msg> = title_block(theme, "Customers", "People you sell to.");
            let _: Element<'_, Msg> = bar(Bar {
                theme,
                tabs: vec![("All".into(), Some(6)), ("Active".into(), Some(6)), ("Archived".into(), Some(0))],
                active_tab: 0,
                on_tab: Box::new(|_| Msg),
                search: "",
                search_placeholder: "Search customers...",
                on_search: Box::new(|_| Msg),
                on_reset: Msg,
                on_columns: Msg,
                on_export: Msg,
                add_label: "Add Customer",
                on_add: Msg,
                columns_button: true,
                after_search: None,
                leading_tools: Vec::new(),
            });
            let footer = footer(Footer {
                theme,
                from: 1,
                to: 6,
                total: 6,
                page: 0,
                pages: 1,
                page_size: 10,
                page_sizes: &[10, 25, 50],
                on_previous: Msg,
                on_next: Msg,
                on_page_size: Box::new(|_| Msg),
            });
            let _: Element<'_, Msg> = card(theme, Space::with_height(10).into(), footer);
        }
    }

    #[test]
    fn the_search_box_shrinks_on_narrow_windows_and_keeps_its_width_on_wide_ones() {
        let full = spacing::SEARCH_WIDTH * 0.88;
        assert_eq!(search_width_for(1440.0), full);
        let tablet = search_width_for(900.0);
        assert!(tablet < full && tablet > 150.0, "{tablet}");
        let phone = search_width_for(390.0);
        assert!(phone >= 170.0 && phone <= tablet, "{phone}");
    }
}
