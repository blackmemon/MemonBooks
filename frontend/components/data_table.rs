use iced::widget::{
    button, checkbox, column, container, progress_bar, row, scrollable, text, Space,
};
use iced::{Alignment, Background, Border, Element, Length, Theme as IcedTheme};

use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::button as button_style;
use crate::frontend::components::checkbox as checkbox_style;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::fonts;
use crate::frontend::components::typography;
use crate::frontend::components::{icons, panels, spacing, states, table as table_style};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    None,
    Ascending,
    Descending,
}

pub struct ColumnDef<'a> {
    pub label: &'a str,
    pub width: Length,
    pub sort: SortDirection,
    /// Right-aligned header and cells (`th.r` / `td.r`), for amounts.
    pub right: bool,
}

impl<'a> ColumnDef<'a> {
    pub fn new(label: &'a str, width: Length) -> Self {
        Self {
            label,
            width,
            sort: SortDirection::None,
            right: false,
        }
    }

    /// Right-aligns the column (amounts).
    pub fn right(mut self) -> Self {
        self.right = true;
        self
    }

    pub fn sorted(mut self, sort: SortDirection) -> Self {
        self.sort = sort;
        self
    }
}

pub enum Cell {
    Text(String),
    /// Semibold text (the ID column of the master lists).
    Strong(String),
    /// An amount: red when negative.
    Money { text: String, negative: bool },
    Date(String),
    Person { name: String, subtitle: String },
    Status { label: String, tone: BadgeTone },
    Progress { fraction: f32, label: String },
}

impl Cell {
    pub fn text(value: impl Into<String>) -> Self {
        Cell::Text(value.into())
    }
    pub fn strong(value: impl Into<String>) -> Self {
        Cell::Strong(value.into())
    }
    pub fn money(value: impl Into<String>, negative: bool) -> Self {
        Cell::Money { text: value.into(), negative }
    }
    pub fn date(value: impl Into<String>) -> Self {
        Cell::Date(value.into())
    }
    pub fn person(name: impl Into<String>, subtitle: impl Into<String>) -> Self {
        Cell::Person {
            name: name.into(),
            subtitle: subtitle.into(),
        }
    }
    pub fn status(label: impl Into<String>, tone: BadgeTone) -> Self {
        Cell::Status {
            label: label.into(),
            tone,
        }
    }
    pub fn progress(fraction: f32, label: impl Into<String>) -> Self {
        Cell::Progress {
            fraction,
            label: label.into(),
        }
    }
}

pub struct Row {
    pub cells: Vec<Cell>,
    pub primary_action_label: Option<String>,
    /// More small buttons after the primary one in a flat table's action
    /// slot (artifact `rowBtns`); they fire `view_flat_actions`' callback.
    pub extra_actions: Vec<String>,
    pub highlighted: bool,
}

impl Row {
    pub fn new(cells: Vec<Cell>) -> Self {
        Self {
            cells,
            primary_action_label: None,
            extra_actions: Vec::new(),
            highlighted: false,
        }
    }

    /// Adds buttons after the primary action (flat tables only).
    pub fn with_extra_actions(mut self, labels: Vec<String>) -> Self {
        self.extra_actions = labels;
        self
    }

    /// Gives this row a visible primary-action button (e.g. "Switch to",
    /// "Depreciate", "Record Payment") -- for the action that *is* the
    /// row's main purpose, as opposed to secondary actions (edit, delete,
    /// view details) which stay behind the kebab menu. Rows within the
    /// same table may mix "has a primary action" and "doesn't" freely;
    /// rows without one just reserve the same width as blank space, so
    /// columns stay aligned.
    pub fn with_primary_action(mut self, label: impl Into<String>) -> Self {
        self.primary_action_label = Some(label.into());
        self
    }

    /// Keeps this row's background persistently highlighted (e.g. the
    /// row the caller is currently editing) rather than only tinting on
    /// hover.
    pub fn highlighted(mut self, highlighted: bool) -> Self {
        self.highlighted = highlighted;
        self
    }
}

/// Under this window width a flat table scrolls sideways.
const NARROW_WIDTH: f32 = 1180.0;
/// Pixels per `FillPortion` unit when a flat table is narrow.
const NARROW_UNIT: f32 = 44.0;
/// The least pixels per portion a narrow table squeezes to before it scrolls.
const FIT_UNIT: f32 = 30.0;
const NARROW_FILL: f32 = 220.0;
/// About how wide the portioned columns together are when narrow.
const NARROW_TOTAL: f32 = 880.0;
const PRIMARY_ACTION_WIDTH: f32 = 132.0;
/// A flat table's trailing button (`rowBtns`: a small outlined "Edit").
const FLAT_ACTION_WIDTH: f32 = 62.0;
const TABLE_MAX_HEIGHT: f32 = 480.0;
/// `.tb.dense td` height.
const DENSE_ROW_HEIGHT: f32 = 40.0;

/// `on_row_action(row_index)` fires from either the row itself or its
/// trailing kebab (⋮) button -- callers decide what that opens; this is
/// for secondary actions (edit, delete, view details). `on_primary_action`
/// fires from a row's visible primary-action button, when
/// `Row::with_primary_action` gave it one -- for the action that is the
/// row's main purpose. Pass `None` for `selected` to omit the leading
/// checkbox column (and the header's "select all" checkbox) entirely;
/// `on_select_all(true)` fires when every row is checked and the header
/// checkbox is unchecked (select all currently-visible rows), and
/// `on_select_all(false)` fires when it's checked (clear the selection).
#[allow(clippy::too_many_arguments)]
pub fn view<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    view_with_frozen_header(
        theme,
        columns,
        &[],
        rows,
        selected,
        on_row_select,
        on_select_all,
        on_row_action,
        on_primary_action,
    )
}

/// Same as [`view`], except `visible_columns[i]` (columns past the end
/// of a shorter slice default to visible) controls whether column `i`'s
/// header cell and every row's cell for it are rendered at all. The
/// header remains fixed while the rows scroll, including when columns
/// are shown or hidden.
#[allow(clippy::too_many_arguments)]
pub fn view_with_column_visibility<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    view_with_frozen_header(
        theme,
        columns,
        visible_columns,
        rows,
        selected,
        on_row_select,
        on_select_all,
        on_row_action,
        on_primary_action,
    )
}

/// [`view_flat`] whose rows may carry `Row::extra_actions`: `on_extra(row,
/// n)` fires for the n-th extra button of a row.
#[allow(clippy::too_many_arguments)]
pub fn view_flat_actions<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
    on_extra: impl Fn(usize, usize) -> Message + 'a,
) -> Element<'a, Message> {
    render_with(
        theme,
        columns,
        visible_columns,
        rows,
        selected,
        on_row_select,
        on_select_all,
        on_row_action,
        on_primary_action,
        true,
        Some(std::rc::Rc::new(on_extra)),
    )
}

/// [`view_with_column_visibility`] drawn flat, for a list page's table card
/// (`list_page::card`): no card of its own, no inner scrolling -- the page
/// scrolls and the table is as tall as its rows.
#[allow(clippy::too_many_arguments)]
pub fn view_flat<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    render(
        theme,
        columns,
        visible_columns,
        rows,
        selected,
        on_row_select,
        on_select_all,
        on_row_action,
        on_primary_action,
        true,
    )
}

/// Renders a table with a fixed header and an independently scrolling
/// body. This is the shared implementation used by [`view`] and
/// [`view_with_column_visibility`].
#[allow(clippy::too_many_arguments)]
pub fn view_with_frozen_header<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
) -> Element<'a, Message> {
    render(
        theme,
        columns,
        visible_columns,
        rows,
        selected,
        on_row_select,
        on_select_all,
        on_row_action,
        on_primary_action,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
fn render<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
    flat: bool,
) -> Element<'a, Message> {
    render_with(theme, columns, visible_columns, rows, selected, on_row_select, on_select_all, on_row_action, on_primary_action, flat, None)
}

type ExtraAction<'a, Message> = std::rc::Rc<dyn Fn(usize, usize) -> Message + 'a>;

/// Width of a flat table's action slot: its widest row of buttons.
fn flat_action_width(rows: &[Row]) -> f32 {
    let button = |label: &str| label.chars().count() as f32 * 7.0 + 2.0 * spacing::SPACE_12;
    rows.iter()
        .map(|r| {
            let labels: Vec<&String> = r.primary_action_label.iter().chain(r.extra_actions.iter()).collect();
            labels.iter().map(|l| button(l)).sum::<f32>() + spacing::SPACE_6 * labels.len().saturating_sub(1) as f32
        })
        .fold(FLAT_ACTION_WIDTH, f32::max)
}

#[allow(clippy::too_many_arguments)]
fn render_with<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: Vec<ColumnDef<'a>>,
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_select_all: impl Fn(bool) -> Message + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
    flat: bool,
    on_extra: Option<ExtraAction<'a, Message>>,
) -> Element<'a, Message> {
    // A flat list table keeps its columns' natural widths and scrolls
    // sideways where the window is narrow (`.tw` is `overflow-x: auto`).
    let has_selection = selected.is_some();
    let flat_slot = flat && rows.iter().any(|r| r.primary_action_label.is_some());
    let slot_width = flat_action_width(&rows);
    // Several row buttons make the table wider than the page: it keeps its natural widths and scrolls.
    let narrow = flat && (crate::frontend::components::font_scale::window_width() < NARROW_WIDTH || slot_width > FLAT_ACTION_WIDTH);
    let portions: f32 = columns
        .iter()
        .enumerate()
        .filter(|(i, _)| visible_columns.get(*i).copied().unwrap_or(true))
        .map(|(_, c)| if let Length::FillPortion(n) = c.width { f32::from(n) } else { 0.0 })
        .sum();
    // Wide enough for the longest values: at least `NARROW_UNIT` pixels a
    // portion, and about `NARROW_TOTAL` pixels for the portioned columns.
    let mut unit = if portions > 0.0 { (NARROW_TOTAL / portions).max(NARROW_UNIT) } else { NARROW_UNIT };
    // On a tablet or phone-sized window a table with few columns squeezes
    // into the page instead of scrolling (the artifact's columns take their
    // natural widths): use the width the page leaves, down to `FIT_UNIT`.
    let window = crate::frontend::components::font_scale::window_width();
    if narrow && portions > 0.0 && window < 1024.0 {
        let visible_count = columns
            .iter()
            .enumerate()
            .filter(|(i, _)| visible_columns.get(*i).copied().unwrap_or(true))
            .count();
        let fixed: f32 = columns
            .iter()
            .enumerate()
            .filter(|(i, _)| visible_columns.get(*i).copied().unwrap_or(true))
            .map(|(_, c)| if let Length::Fixed(w) = c.width { w } else { 0.0 })
            .sum();
        let overhead = 2.0 * spacing::MD
            + spacing::MD * visible_count.saturating_sub(1) as f32
            + if has_selection { 24.0 + spacing::MD } else { 0.0 }
            + if flat_slot { slot_width + spacing::MD } else { 0.0 }
            + fixed;
        let fit = (window - 2.0 * spacing::page_gutter() - 2.0 - overhead) / portions;
        if fit >= FIT_UNIT && fit < unit {
            unit = fit;
        }
    }
    let columns: Vec<ColumnDef<'a>> = if narrow {
        columns
            .into_iter()
            .map(|mut c| {
                c.width = match c.width {
                    Length::FillPortion(n) => Length::Fixed(f32::from(n) * unit),
                    Length::Fill => Length::Fixed(NARROW_FILL),
                    other => other,
                };
                c
            })
            .collect()
    } else {
        columns
    };
    let narrow_width = if narrow {
        let visible: Vec<f32> = columns
            .iter()
            .enumerate()
            .filter(|(i, _)| visible_columns.get(*i).copied().unwrap_or(true))
            .map(|(_, c)| if let Length::Fixed(w) = c.width { w } else { NARROW_FILL })
            .collect();
        2.0 * spacing::MD
            + visible.iter().sum::<f32>()
            + spacing::MD * visible.len().saturating_sub(1) as f32
            + if has_selection { 24.0 + spacing::MD } else { 0.0 }
            + if flat_slot { slot_width + spacing::MD } else { 0.0 }
    } else {
        0.0
    };
    let header_container = build_header(
        theme,
        &columns,
        visible_columns,
        &selected,
        on_select_all,
        !flat,
        flat_slot,
        slot_width,
    );
    let body = build_body(
        theme,
        &columns,
        visible_columns,
        rows,
        selected,
        on_row_select,
        on_row_action,
        on_primary_action,
        !flat,
        flat_slot,
        slot_width,
        on_extra,
        // `.tb.dense td`: a list page's rows are 40 px.
        if flat { spacing::grown(DENSE_ROW_HEIGHT) } else { spacing::table_row_height() },
    );
    let header_divider = container(Space::with_height(Length::Fixed(1.0)))
        .width(Length::Fill)
        .style(move |_iced_theme: &IcedTheme| container::Style {
            background: Some(Background::Color(table_style::grid_line_color(theme))),
            ..container::Style::default()
        });

    if flat && narrow {
        return scrollable(
            column![header_container, header_divider, body].width(Length::Fixed(narrow_width)),
        )
        .direction(scrollable::Direction::Horizontal(scrollable::Scrollbar::new().width(6.0).scroller_width(6.0)))
        .into();
    }
    if flat {
        return column![header_container, header_divider, body]
            .width(Length::Fill)
            .into();
    }
    let card = column![
        header_container,
        header_divider,
        scrollable(body)
            .height(Length::Shrink)
            .direction(scrollable::Direction::Vertical(
                scrollable::Scrollbar::new()
                    .width(10.0)
                    .scroller_width(10.0)
                    .spacing(0.0),
            ))
            .style(move |_iced_theme, status| {
                let mut style = scrollable::default(_iced_theme, status);
                let thumb_color = match status {
                    scrollable::Status::Hovered {
                        is_horizontal_scrollbar_hovered: true,
                        ..
                    }
                    | scrollable::Status::Hovered {
                        is_vertical_scrollbar_hovered: true,
                        ..
                    }
                    | scrollable::Status::Dragged {
                        is_horizontal_scrollbar_dragged: true,
                        ..
                    }
                    | scrollable::Status::Dragged {
                        is_vertical_scrollbar_dragged: true,
                        ..
                    } => table_style::scrollbar_thumb_hover(theme),
                    _ => table_style::scrollbar_thumb(theme),
                };
                for rail in [&mut style.vertical_rail, &mut style.horizontal_rail] {
                    rail.background = Some(Background::Color(table_style::scrollbar_track(theme)));
                    rail.border.radius = states::RADIUS_PILL.into();
                    rail.scroller.color = thumb_color;
                    rail.scroller.border.radius = states::RADIUS_PILL.into();
                }
                style.gap = Some(Background::Color(table_style::scrollbar_track(theme)));
                style
            })
    ]
    .width(Length::Fill);

    container(card)
        .style(table_style::card(theme, states::RADIUS_LG))
        .padding(spacing::SPACE_1)
        .width(Length::Fill)
        .max_height(TABLE_MAX_HEIGHT)
        .into()
}

/// The pixel width a [`view_with_frozen_header`] table renders at when
/// every visible column has a [`Length::Fixed`] width -- lets a caller
/// wrap the table in a container of exactly this width before putting
/// it in a horizontally-scrolling container, so the table keeps this
/// size instead of its columns compressing to fit whatever space
/// happens to be available. Columns with a non-fixed width (e.g.
/// `FillPortion`) don't contribute a measurable amount and are
/// effectively counted as zero-width.
pub fn frozen_header_row_width(
    columns: &[ColumnDef],
    visible_columns: &[bool],
    has_selection: bool,
) -> f32 {
    let is_visible = |index: usize| visible_columns.get(index).copied().unwrap_or(true);
    let mut segments = 0usize;
    let mut total = 2.0 * spacing::MD;
    if has_selection {
        total += 24.0;
        segments += 1;
    }
    for (index, column_def) in columns.iter().enumerate() {
        if !is_visible(index) {
            continue;
        }
        if let Length::Fixed(width) = column_def.width {
            total += width;
        }
        segments += 1;
    }
    total += PRIMARY_ACTION_WIDTH + 32.0;
    segments += 2;
    total + segments.saturating_sub(1) as f32 * spacing::MD
}

// Must match the outer card's own radius (`states::RADIUS_LG`) -- see
// `table_style::header_row`'s doc comment for why a mismatch (or an
// unrounded header) visually flattens the card's top corners.
#[allow(clippy::too_many_arguments)]
fn build_header<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: &[ColumnDef<'a>],
    visible_columns: &[bool],
    selected: &Option<Vec<bool>>,
    on_select_all: impl Fn(bool) -> Message + 'a,
    bordered: bool,
    flat_slot: bool,
    slot_width: f32,
) -> Element<'a, Message> {
    let is_visible = |index: usize| visible_columns.get(index).copied().unwrap_or(true);
    let mut header = row![]
        .spacing(spacing::MD)
        .padding(iced::Padding {
            top: 0.0,
            right: spacing::MD,
            bottom: 0.0,
            left: spacing::MD,
        })
        .align_y(Alignment::Center);
    if let Some(selected) = selected {
        let all_selected = !selected.is_empty() && selected.iter().all(|&value| value);
        header = header.push(checkbox_style::select_box(
            theme,
            if all_selected {
                checkbox_style::CheckState::Checked
            } else {
                checkbox_style::CheckState::Unchecked
            },
            on_select_all(!all_selected),
        ));
    }
    let mut is_first_column = true;
    for (index, column_def) in columns.iter().enumerate() {
        if !is_visible(index) {
            continue;
        }
        if bordered && !is_first_column {
            header = header.push(column_divider(theme));
        }
        is_first_column = false;
        let arrow = match column_def.sort {
            SortDirection::Ascending => Some(icons::SORT_ASCENDING),
            SortDirection::Descending => Some(icons::SORT_DESCENDING),
            SortDirection::None => None,
        };
        let mut label = row![text(column_def.label)
            .size(typography::caption())
            .color(theme.neutral_front())
            .font(fonts::MEDIUM)]
        .spacing(spacing::SPACE_4)
        .align_y(Alignment::Center);
        if let Some(arrow) = arrow {
            label = label.push(
                icons::icon(arrow)
                    .size(typography::body())
                    .color(theme.neutral_front()),
            );
        }
        header = header.push(
            container(label)
                .width(column_def.width)
                .align_x(if column_def.right {
                    iced::alignment::Horizontal::Right
                } else {
                    iced::alignment::Horizontal::Left
                }),
        );
    }
    // A flat list table (artifact `.tb`) has neither column rules nor a
    // trailing action slot: rows open on click.
    if bordered {
        header = header.push(Space::with_width(Length::Fixed(PRIMARY_ACTION_WIDTH)));
        header = header.push(Space::with_width(Length::Fixed(32.0)));
    } else if flat_slot {
        header = header.push(Space::with_width(Length::Fixed(slot_width)));
    }

    // See the matching comment in `build_body`: a pushed `column_divider`
    // reports `Length::Fill` height so the grid line stretches to the
    // row's cross-axis size, which would otherwise make this row (and
    // the `container` wrapping it) report `Fill` too and compete with
    // the scrollable body for vertical space in the enclosing column.
    header = header.height(Length::Shrink);

    column![
        container(header)
            .center_y(Length::Fixed(spacing::grown(spacing::TABLE_HEADER_HEIGHT)))
            .style(table_style::header_row(theme, states::RADIUS_LG - 1.0)),
        table_style::divider_line_full(theme),
    ]
    .into()
}

/// A 1px vertical grid line dropped between two column cells in a
/// `bordered` table -- mirrors the horizontal divider `build_body`
/// draws between rows, so the grid reads as lines between cells rather
/// than a border boxing in each cell individually.
fn column_divider<'a, Message: 'a>(theme: Theme) -> Element<'a, Message> {
    container(Space::with_width(Length::Fixed(1.0)))
        .height(Length::Fill)
        .style(move |_iced_theme: &IcedTheme| container::Style {
            background: Some(Background::Color(table_style::grid_line_color(theme))),
            ..container::Style::default()
        })
        .into()
}

#[allow(clippy::too_many_arguments)]
fn build_body<'a, Message: Clone + 'a>(
    theme: Theme,
    columns: &[ColumnDef<'a>],
    visible_columns: &[bool],
    rows: Vec<Row>,
    selected: Option<Vec<bool>>,
    on_row_select: impl Fn(usize, bool) -> Message + Clone + 'a,
    on_row_action: impl Fn(usize) -> Message + Clone + 'a,
    on_primary_action: impl Fn(usize) -> Message + Clone + 'a,
    bordered: bool,
    flat_slot: bool,
    slot_width: f32,
    on_extra: Option<ExtraAction<'a, Message>>,
    row_height: f32,
) -> Element<'a, Message> {
    let show_checkbox = selected.is_some();
    let is_visible = |index: usize| visible_columns.get(index).copied().unwrap_or(true);
    let mut body = column![];
    let row_count = rows.len();
    for (row_index, table_row) in rows.into_iter().enumerate() {
        let highlighted = table_row.highlighted;
        let mut cells_row = row![]
            .spacing(spacing::MD)
            .padding([0.0, spacing::MD])
            .align_y(Alignment::Center);
        if show_checkbox {
            let is_checked = selected
                .as_ref()
                .and_then(|s| s.get(row_index))
                .copied()
                .unwrap_or(false);
            let select_this_row = on_row_select.clone();
            cells_row = cells_row.push(checkbox_style::select_box(
                theme,
                if is_checked {
                    checkbox_style::CheckState::Checked
                } else {
                    checkbox_style::CheckState::Unchecked
                },
                select_this_row(row_index, !is_checked),
            ));
        }
        let mut is_first_column = true;
        for (index, (cell, column_def)) in
            table_row.cells.into_iter().zip(columns.iter()).enumerate()
        {
            if !is_visible(index) {
                continue;
            }
            if bordered && !is_first_column {
                cells_row = cells_row.push(column_divider(theme));
            }
            is_first_column = false;
            cells_row = cells_row.push(
                container(cell_view::<Message>(theme, cell))
                    .width(column_def.width)
                    .align_x(if column_def.right {
                        iced::alignment::Horizontal::Right
                    } else {
                        iced::alignment::Horizontal::Left
                    }),
            );
        }
        if flat_slot {
            let small = |label: String, press: Message| -> Element<'a, Message> {
                button(text(label).size(typography::caption()).font(fonts::MEDIUM))
                    .style(button_style::outlined(theme, false))
                    .padding([spacing::SPACE_8, spacing::SPACE_12])
                    .on_press(press)
                    .into()
            };
            let mut buttons = row![].spacing(spacing::SPACE_6).align_y(Alignment::Center);
            if let Some(label) = table_row.primary_action_label.clone() {
                buttons = buttons.push(small(label, on_primary_action(row_index)));
            }
            if let Some(on_extra) = &on_extra {
                for (n, label) in table_row.extra_actions.iter().enumerate() {
                    buttons = buttons.push(small(label.clone(), on_extra(row_index, n)));
                }
            }
            let slot: Element<'a, Message> = buttons.into();
            cells_row = cells_row.push(
                container(slot)
                    .width(Length::Fixed(slot_width))
                    .align_x(iced::alignment::Horizontal::Right),
            );
        }
        if bordered {
            let primary_action_slot: Element<'a, Message> = match table_row.primary_action_label {
                Some(label) => button(text(label).size(typography::body()))
                    .style(button_style::outline_primary(theme))
                    .padding([spacing::SPACE_6, spacing::SPACE_14])
                    .on_press(on_primary_action(row_index))
                    .into(),
                None => Space::with_width(Length::Shrink).into(),
            };
            cells_row = cells_row.push(
                container(primary_action_slot)
                    .width(Length::Fixed(PRIMARY_ACTION_WIDTH))
                    .align_x(iced::alignment::Horizontal::Left),
            );
            cells_row = cells_row.push(
                container(
                    button(
                        icons::icon(icons::KEBAB)
                            .size(typography::emphasis())
                            .color(theme.neutral_front()),
                    )
                    .style(button_style::plain(theme))
                    .on_press(on_row_action(row_index)),
                )
                .width(Length::Fixed(32.0)),
            );
        }

        // `column_divider`'s `Length::Fill` height (needed so the grid
        // line stretches to the row's actual cross-axis size during
        // layout) would otherwise propagate through `Row::push`'s
        // enclose logic and make this whole row -- and in turn the
        // `column![]` body feeding `scrollable` -- report a `Fill`
        // height too, which trips `scrollable`'s "must not fill its
        // vertical scrolling axis" assertion. Pin the row back to
        // `Shrink` explicitly now that every child (dividers included)
        // has been pushed.
        cells_row = cells_row.height(Length::Shrink);
        let is_selected = selected
            .as_ref()
            .and_then(|selection| selection.get(row_index))
            .copied()
            .unwrap_or(false);
        let interactive_row = button(
            container(cells_row).center_y(Length::Fixed(row_height)),
        )
        .padding(0)
            .style(table_style::row_with_selection(
                theme,
                highlighted,
                is_selected,
            ))
            .on_press(on_row_action(row_index))
            .width(Length::Fill);

        body = body.push(interactive_row);
        if row_index + 1 < row_count {
            let line_color = if bordered {
                table_style::grid_line_color(theme)
            } else {
                table_style::divider_color(theme)
            };
            body = body.push(
                container(Space::with_height(Length::Fixed(1.0)))
                    .width(Length::Fill)
                    .style(move |_iced_theme: &IcedTheme| container::Style {
                        background: Some(Background::Color(line_color)),
                        ..container::Style::default()
                    }),
            );
        }
    }

    body.into()
}

/// `.pbt`: the progress rail is `--pri` at 14 %.
const PROGRESS_TRACK_ALPHA: f32 = 0.14;

fn cell_view<'a, Message: 'a>(theme: Theme, cell: Cell) -> Element<'a, Message> {
    match cell {
        Cell::Text(value) => text(value)
            .size(typography::label())
            .color(theme.text_primary())
            .into(),
        Cell::Strong(value) => text(value)
            .size(typography::label())
            .font(fonts::SEMIBOLD)
            .color(theme.text_primary())
            .into(),
        Cell::Money { text: value, negative } => text(value)
            .size(typography::label())
            .color(if negative { theme.negative_front() } else { theme.text_primary() })
            .into(),
        Cell::Date(value) => text(value)
            .size(typography::label())
            .color(theme.neutral_front())
            .into(),
        Cell::Person { name, subtitle } => {
            let initial = name
                .chars()
                .next()
                .unwrap_or('?')
                .to_uppercase()
                .to_string();
            let avatar = container(
                text(initial)
                    .size(typography::caption())
                    .color(theme.accent_front())
                    .font(fonts::SEMIBOLD),
            )
            .width(Length::Fixed(spacing::AVATAR_SIZE))
            .height(Length::Fixed(spacing::AVATAR_SIZE))
            .align_x(iced::alignment::Horizontal::Center)
            .align_y(iced::alignment::Vertical::Center)
            .style(move |_iced_theme: &IcedTheme| container::Style {
                background: Some(Background::Color(theme.primary())),
                border: Border {
                    radius: states::RADIUS_PILL.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            });
            row![
                avatar,
                column![
                    text(name)
                        .size(typography::label())
                        .font(fonts::MEDIUM)
                        .color(theme.text_primary()),
                    text(subtitle)
                        .size(typography::caption())
                        .color(theme.neutral_front())
                ]
                .spacing(spacing::SPACE_2)
            ]
            .spacing(spacing::SM)
            .align_y(Alignment::Center)
            .into()
        }
        Cell::Status { label, tone } => badges::status_pill_sm(theme, label, tone),
        Cell::Progress { fraction, label } => column![
            progress_bar(0.0..=1.0, fraction)
                .height(Length::Fixed(spacing::PROGRESS_BAR_HEIGHT))
                .style(
                    move |_iced_theme: &IcedTheme| iced::widget::progress_bar::Style {
                        background: Background::Color(theme.primary_tint(PROGRESS_TRACK_ALPHA)),
                        bar: Background::Color(theme.primary()),
                        border: Border {
                            radius: states::RADIUS_PILL.into(),
                            ..Border::default()
                        },
                    }
                ),
            text(label)
                .size(typography::caption())
                .color(theme.neutral_front()),
        ]
        .spacing(spacing::XS)
        .into(),
    }
}

/// The show/hide checklist content opened by [`columns_button`] --
pub fn columns_button<'a, Message: Clone + 'a>(
    theme: Theme,
    on_toggle: Message,
) -> Element<'a, Message> {
    button(text("Columns").size(typography::label()).font(fonts::MEDIUM))
        .padding([spacing::SM, spacing::SPACE_14])
        .style(button_style::neutral(theme))
        .on_press(on_toggle)
        .into()
}

pub fn columns_panel<'a, Message: Clone + 'a>(
    theme: Theme,
    labels: &'a [&'a str],
    visible: &[bool],
    on_toggle: impl Fn(usize) -> Message + Clone + 'a,
    on_select_all: Message,
    on_deselect_all: Message,
    on_reset: Message,
) -> Element<'a, Message> {
    let select_all = button(text("Select All").size(typography::body()))
        .padding([spacing::SM, spacing::SPACE_14])
        .style(button_style::primary(theme))
        .on_press(on_select_all);
    let deselect_all = button(text("Deselect All").size(typography::body()))
        .padding([spacing::SM, spacing::SPACE_14])
        .style(button_style::secondary(theme))
        .on_press(on_deselect_all);

    let mut list = column![].spacing(spacing::SPACE_10).padding(spacing::SM);
    for (index, label) in labels.iter().enumerate() {
        let is_visible = visible.get(index).copied().unwrap_or(true);
        let toggle_this = on_toggle.clone();
        let option = checkbox(*label, is_visible)
            .style(checkbox_style::style(theme))
            .on_toggle(move |_| toggle_this(index))
            .size(typography::checkbox_size())
            .text_size(typography::label());
        list = list.push(
            container(option)
                .width(Length::Fill)
                .padding([spacing::SM, spacing::MD])
                .style(move |_iced_theme| container::Style {
                    border: Border {
                        width: states::STYLES_BORDER_WIDTH_ALPHA,
                        color: theme.neutral_border(),
                        radius: states::RADIUS_SM.into(),
                    },
                    ..container::Style::default()
                }),
        );
    }

    let reset = button(text("Reset to Default").size(typography::label()))
        .padding([spacing::SPACE_10, spacing::MD])
        .width(Length::Fill)
        .style(button_style::secondary(theme))
        .on_press(on_reset);
    let panel = column![
        text("Select Columns to Display")
            .size(typography::panel_title())
            .color(theme.text_primary()),
        row![select_all, deselect_all].spacing(spacing::SM),
        scrollable(list.width(Length::Fill))
            .height(Length::Fill)
            .style(move |iced_theme, status| {
                let mut style = iced::widget::scrollable::default(iced_theme, status);
                style.container.border = Border {
                    width: states::STYLES_BORDER_WIDTH_ALPHA,
                    color: theme.neutral_border(),
                    radius: states::RADIUS_SM.into(),
                };
                style
            }),
        reset,
    ]
    .spacing(spacing::MD)
    .height(Length::Fill);
    // A fixed box: the panel sits inside pages that scroll, and a
    // `Fill`-high child would trip `Scrollable`'s vertical-axis assertion.
    container(panel)
        .width(Length::Fixed(COLUMNS_PANEL_WIDTH))
        .height(Length::Fixed(spacing::grown(COLUMNS_PANEL_HEIGHT)))
        .padding(spacing::SPACE_16)
        .style(panels::card(theme, states::RADIUS_LG))
        .into()
}

/// The Columns panel's box.
const COLUMNS_PANEL_WIDTH: f32 = 340.0;
const COLUMNS_PANEL_HEIGHT: f32 = 420.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// Building the widget tree exercises every iced widget constructor
    /// this module calls -- including their `debug_assert!`s (e.g.
    /// `Scrollable::validate` panicking on a `Fill`-width child on the
    /// scrolling axis). `update()`-only tests never call `view` at all,
    /// so a bad `Length` combination here can reach a real running app
    /// with every other check green; this catches that class of bug
    /// without needing a window. `()` as the message type: nothing here
    /// inspects what's produced, only that construction doesn't panic.
    #[test]
    fn view_builds_without_panicking() {
        let columns = vec![
            ColumnDef::new("A", Length::FillPortion(1)).sorted(SortDirection::Ascending),
            ColumnDef::new("B", Length::FillPortion(2)),
        ];
        let rows = vec![
            Row::new(vec![
                Cell::text("1"),
                Cell::status("Active", BadgeTone::Positive),
            ])
            .with_primary_action("Go"),
            Row::new(vec![
                Cell::date("2026-01-01"),
                Cell::person("Name", "Subtitle"),
            ]),
        ];

        let _: Element<'_, ()> = view(
            Theme::Light,
            columns,
            rows,
            Some(vec![false, true]),
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn view_with_column_visibility_builds_without_panicking_including_hidden_columns() {
        let columns = vec![
            ColumnDef::new("A", Length::FillPortion(1)),
            ColumnDef::new("B", Length::FillPortion(1)),
            ColumnDef::new("C", Length::FillPortion(1)),
        ];
        let rows = vec![Row::new(vec![
            Cell::text("1"),
            Cell::text("2"),
            Cell::text("3"),
        ])];

        let _: Element<'_, ()> = view_with_column_visibility(
            Theme::Dark,
            columns,
            &[true, false, true],
            rows,
            None,
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn view_with_frozen_header_builds_without_panicking() {
        let columns = vec![
            ColumnDef::new("A", Length::FillPortion(1)).sorted(SortDirection::Ascending),
            ColumnDef::new("B", Length::FillPortion(2)),
        ];
        let rows = vec![
            Row::new(vec![
                Cell::text("1"),
                Cell::status("Active", BadgeTone::Positive),
            ])
            .with_primary_action("Go"),
            Row::new(vec![
                Cell::date("2026-01-01"),
                Cell::person("Name", "Subtitle"),
            ]),
        ];

        let _: Element<'_, ()> = view_with_frozen_header(
            Theme::Light,
            columns,
            &[],
            rows,
            Some(vec![false, true]),
            |_, _| (),
            |_| (),
            |_| (),
            |_| (),
        );
    }

    #[test]
    fn columns_panel_builds_without_panicking() {
        let labels = ["Code", "Name", "Type"];
        let _: Element<'_, ()> = columns_panel(
            Theme::Light,
            &labels,
            &[true, false, true],
            |_| (),
            (),
            (),
            (),
        );
    }
}
