//! The record drawers of the master lists (artifact `.drw.dwr`): a 480 px
//! panel on the right of the dimmed page. [`details`] is the read-only one
//! (profile card, key/value grid, tabbed tiles, Preview/Edit/Archive/Delete);
//! [`form`] is the Add/Edit one (profile card, fields, tabbed fields, Cancel
//! and Save). Both are built from plain data, so Customers, Vendors, Bank
//! Accounts, Chart of Accounts and the other master lists share them.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{button, column, container, row, scrollable, text, text_editor, text_input, Space};
use iced::{Alignment, Background, Element, Length, Padding};

use crate::frontend::components::badges::{self, BadgeTone};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::topbar::{popover, scrim};
use crate::frontend::components::{
    borders, button as button_style, dropdown, fonts, icons, inputs, labels, spacing, states, table, typography,
};

/// `.drw.dwr`: the drawer is 480 px wide.
pub const WIDTH: f32 = 480.0;
/// `.drw.dwr`: rounded on the left only.
const DRAWER_RADIUS: f32 = 16.0;
/// `.dwav`: the avatar of the profile card.
const AVATAR: f32 = 52.0;
/// A three-line `textarea`.
const AREA_HEIGHT: f32 = 84.0;
/// `.dwti`: the square holding a tile's icon.
const TILE_ICON: f32 = 34.0;

/// How a footer button is painted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// `.btn`: solid.
    Primary,
    /// `.btn.out`: outlined.
    Outline,
    /// `.btn.des`: red.
    Destructive,
}

pub struct Action<M> {
    pub label: String,
    pub on_press: M,
    pub kind: Kind,
}

impl<M> Action<M> {
    pub fn new(label: impl Into<String>, kind: Kind, on_press: M) -> Self {
        Self { label: label.into(), on_press, kind }
    }
}

/// One card of the tab's tile grid.
pub struct Tile {
    pub label: String,
    pub value: String,
    pub icon: &'static str,
    /// `.neg`: the value is painted in the destructive colour.
    pub negative: bool,
}

/// The tile icon the artifact picks from a label (`tileIc`).
pub fn tile_icon(label: &str) -> &'static str {
    let l = label.to_lowercase();
    if l.contains("debit") {
        icons::ARROW_DOWN
    } else if l.contains("credit") && !l.contains("limit") {
        icons::ARROW_UP
    } else if ["balance", "amount", "total", "price", "cost", "salary", "limit", "value", "stock", "rate", "tax", "pay"]
        .iter()
        .any(|w| l.contains(w))
    {
        icons::DOLLAR
    } else {
        icons::FILE_PLAIN
    }
}

fn button_for<'a, M: Clone + 'a>(theme: Theme, action: Action<M>) -> Element<'a, M> {
    let label = text(action.label).size(typography::label()).font(fonts::MEDIUM);
    let b = button(label).padding([spacing::SPACE_8, spacing::SPACE_16]);
    match action.kind {
        Kind::Primary => b.style(button_style::primary(theme)),
        Kind::Outline => b.style(button_style::outlined(theme, false)),
        Kind::Destructive => b.style(button_style::destructive(theme)),
    }
    .on_press(action.on_press)
    .into()
}

/// The frame: header, scrolling body, footer, on the scrim.
fn shell<'a, M: Clone + 'a>(
    theme: Theme,
    title: String,
    header_buttons: Vec<Element<'a, M>>,
    body: Element<'a, M>,
    actions: Vec<Action<M>>,
    on_close: M,
) -> Element<'a, M> {
    let mut buttons = row![].spacing(spacing::SPACE_4).align_y(Alignment::Center);
    for b in header_buttons {
        buttons = buttons.push(b);
    }
    let header = container(
        row![
            text(title).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            Space::with_width(Length::Fill),
            buttons,
        ]
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: spacing::SPACE_16, right: spacing::SPACE_20, bottom: spacing::SPACE_8, left: spacing::SPACE_20 });
    let body = scrollable(container(body).padding(Padding {
        top: spacing::SPACE_8,
        right: spacing::SPACE_20,
        bottom: spacing::SPACE_16,
        left: spacing::SPACE_20,
    }))
    .height(Length::Fill);
    let mut footer = row![Space::with_width(Length::Fill)].spacing(spacing::SPACE_8).align_y(Alignment::Center);
    for a in actions {
        footer = footer.push(button_for(theme, a));
    }
    let footer = column![
        table::divider_line_full(theme),
        container(footer).padding([spacing::SPACE_12, spacing::SPACE_20]).width(Length::Fill),
    ];
    let card = container(column![header, body, footer].height(Length::Fill))
        .width(Length::Fixed(WIDTH))
        .height(Length::Fill)
        .style(move |t: &iced::Theme| {
            let mut style = popover(theme, states::RADIUS_LG, true)(t);
            style.border.radius = iced::border::Radius {
                top_left: DRAWER_RADIUS,
                top_right: 0.0,
                bottom_right: 0.0,
                bottom_left: DRAWER_RADIUS,
            };
            style
        });
    scrim(theme, card.into(), on_close, Horizontal::Right, Vertical::Top, Padding::ZERO, true)
}

/// `.dwp`: the avatar, the name and a muted line, and optionally two
/// glyph-and-text lines on the right.
fn profile_card<'a, M: Clone + 'a>(
    theme: Theme,
    initials: String,
    name: String,
    subtitle: String,
    aside: Vec<(&'static str, String)>,
) -> Element<'a, M> {
    let avatar = container(
        text(initials).size(typography::subtitle()).font(fonts::SEMIBOLD).color(theme.accent_front()),
    )
    .center_x(Length::Fixed(AVATAR))
    .center_y(Length::Fixed(AVATAR))
    .style(badges::solid_avatar(theme));
    let mut inner = row![
        avatar,
        column![
            text(name).size(typography::emphasis()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            labels::muted(theme, subtitle, typography::caption()),
        ]
        .spacing(spacing::SPACE_2)
        .width(Length::FillPortion(1)),
    ]
    .spacing(spacing::SPACE_14)
    .align_y(Alignment::Center);
    if !aside.is_empty() {
        let mut lines = column![].spacing(spacing::SPACE_4).width(Length::FillPortion(1));
        for (glyph, line) in aside {
            lines = lines.push(
                row![
                    icons::icon(glyph).size(typography::small()).color(theme.text_primary()),
                    text(line).size(typography::small()).color(theme.text_primary()),
                ]
                .spacing(spacing::SPACE_6)
                .align_y(Alignment::Center),
            );
        }
        inner = inner.push(lines);
    }
    container(inner)
        .padding(spacing::SPACE_14)
        .width(Length::Fill)
        .style(move |_: &iced::Theme| iced::widget::container::Style {
            background: Some(Background::Color(theme.neutral_bg())),
            border: borders::card(theme, states::RADIUS_LG),
            ..Default::default()
        })
        .into()
}

/// `.dwtr`: underlined tab labels and a next-tab button, over a rule.
fn tab_row<'a, M: Clone + 'a>(
    theme: Theme,
    tabs: &[String],
    active: usize,
    on_tab: &dyn Fn(usize) -> M,
    on_next: M,
) -> Element<'a, M> {
    let mut strip = row![].spacing(spacing::SPACE_2).align_y(Alignment::End);
    for (i, label) in tabs.iter().enumerate() {
        let on = i == active;
        let mut t = text(label.clone()).wrapping(iced::widget::text::Wrapping::None).size(typography::small()).color(if on { theme.text_primary() } else { theme.neutral_front() });
        t = t.font(if on { fonts::SEMIBOLD } else { fonts::MEDIUM });
        strip = strip.push(
            column![
                button(t)
                    .padding([spacing::SPACE_8, spacing::SPACE_12])
                    .style(crate::frontend::components::tabs::tab_button(theme))
                    .on_press(on_tab(i)),
                container(Space::with_height(Length::Fixed(2.0)))
                    .width(Length::Fill)
                    .style(crate::frontend::components::tabs::underline(theme, on)),
            ],
        );
    }
    container(
        row![strip, Space::with_width(Length::Fill), button_style::icon_tool(theme, icons::CHEVRON_RIGHT, "Next tab", on_next, false)]
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .into()
}

/// A two-column grid of equally wide cells (`.dwkv`, `.dwfg`, `.dwtiles`).
pub(crate) fn grid<'a, M: 'a>(cells: Vec<(Element<'a, M>, bool)>, gap_y: f32, gap_x: f32) -> Element<'a, M> {
    let mut rows = column![].spacing(gap_y).width(Length::Fill);
    let mut pending: Option<Element<'a, M>> = None;
    for (cell, wide) in cells {
        if wide {
            if let Some(p) = pending.take() {
                rows = rows.push(row![container(p).width(Length::FillPortion(1)), Space::with_width(Length::FillPortion(1))].spacing(gap_x));
            }
            rows = rows.push(cell);
        } else if let Some(p) = pending.take() {
            rows = rows.push(
                row![container(p).width(Length::FillPortion(1)), container(cell).width(Length::FillPortion(1))].spacing(gap_x),
            );
        } else {
            pending = Some(cell);
        }
    }
    if let Some(p) = pending {
        rows = rows.push(row![container(p).width(Length::FillPortion(1)), Space::with_width(Length::FillPortion(1))].spacing(gap_x));
    }
    rows.into()
}

pub struct Details<'a, M> {
    pub theme: Theme,
    /// "Customer Details".
    pub title: String,
    pub initials: String,
    pub name: String,
    /// "Customer · CUS-001".
    pub subtitle: String,
    /// Up to two glyph-and-text lines on the right of the profile card.
    pub aside: Vec<(&'static str, String)>,
    /// "Customer Info".
    pub info_title: String,
    pub info: Vec<(String, String)>,
    pub status: Option<(String, BadgeTone)>,
    pub tabs: Vec<String>,
    pub active_tab: usize,
    pub on_tab: Box<dyn Fn(usize) -> M + 'a>,
    pub on_next: M,
    pub tiles: Vec<Tile>,
    pub actions: Vec<Action<M>>,
    /// The arrow in the header: opens the full-page preview.
    pub on_expand: M,
    pub on_close: M,
}

/// The read-only record drawer.
pub fn details<'a, M: Clone + 'a>(c: Details<'a, M>) -> Element<'a, M> {
    let theme = c.theme;
    let mut cells: Vec<(Element<'a, M>, bool)> = c
        .info
        .into_iter()
        .map(|(k, v)| {
            let cell: Element<'a, M> = column![
                labels::muted(theme, k, typography::caption()),
                text(if v.is_empty() { "—".to_string() } else { v }).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_4)
            .into();
            (cell, false)
        })
        .collect();
    if let Some((label, tone)) = c.status {
        let cell: Element<'a, M> = column![
            labels::muted(theme, "Status", typography::caption()),
            badges::status_pill(theme, label, tone),
        ]
        .spacing(spacing::SPACE_4)
        .into();
        cells.push((cell, false));
    }
    let mut body = column![
        profile_card(theme, c.initials, c.name, c.subtitle, c.aside),
        column![
            text(c.info_title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            grid(cells, spacing::SPACE_14, spacing::SPACE_20),
        ]
        .spacing(spacing::SPACE_10),
    ]
    .spacing(spacing::SPACE_20);
    if !c.tabs.is_empty() {
        let tiles: Vec<(Element<'a, M>, bool)> = c
            .tiles
            .into_iter()
            .map(|t| {
                let value_color = if t.negative { theme.negative_front() } else { theme.text_primary() };
                let tile: Element<'a, M> = container(
                    row![
                        container(icons::icon(t.icon).size(typography::label()).color(theme.text_primary()))
                            .center_x(Length::Fixed(TILE_ICON))
                            .center_y(Length::Fixed(TILE_ICON))
                            .style(move |_: &iced::Theme| iced::widget::container::Style {
                                background: Some(Background::Color(theme.surface())),
                                border: borders::card(theme, states::RADIUS_MD),
                                ..Default::default()
                            }),
                        column![
                            labels::muted(theme, t.label, typography::caption()),
                            text(t.value).size(typography::label()).font(fonts::SEMIBOLD).color(value_color),
                        ]
                        .spacing(spacing::SPACE_2)
                        .width(Length::Fill),
                    ]
                    .spacing(spacing::SPACE_10)
                    .align_y(Alignment::Center),
                )
                .padding(spacing::SPACE_10)
                .width(Length::Fill)
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    border: borders::card(theme, states::RADIUS_LG),
                    ..Default::default()
                })
                .into();
                (tile, false)
            })
            .collect();
        body = body.push(
            column![
                tab_row(theme, &c.tabs, c.active_tab, &*c.on_tab, c.on_next),
                grid(tiles, spacing::SPACE_10, spacing::SPACE_10),
            ]
            .spacing(spacing::SPACE_12),
        );
    }
    shell(
        theme,
        c.title,
        vec![
            button_style::icon_tool(theme, icons::EXPAND, "Open preview", c.on_expand, false),
            button_style::icon_tool(theme, icons::CLOSE, "Close", c.on_close.clone(), false),
        ],
        body.into(),
        c.actions,
        c.on_close,
    )
}

/// The text of a multi-line field (`textarea`): iced's editor content with
/// the traits a screen's state needs.
pub struct Editor(text_editor::Content);

impl Editor {
    pub fn new(text: &str) -> Self {
        Self(text_editor::Content::with_text(text))
    }

    /// The text, without the editor's trailing line break.
    pub fn text(&self) -> String {
        self.0.text().trim_end_matches('\n').to_string()
    }

    pub fn perform(&mut self, action: text_editor::Action) {
        self.0.perform(action);
    }

    pub fn content(&self) -> &text_editor::Content {
        &self.0
    }
}

impl Default for Editor {
    fn default() -> Self {
        Self::new("")
    }
}

impl Clone for Editor {
    fn clone(&self) -> Self {
        Self::new(&self.text())
    }
}

impl PartialEq for Editor {
    fn eq(&self, other: &Self) -> bool {
        self.text() == other.text()
    }
}

impl std::fmt::Debug for Editor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Editor").field(&self.text()).finish()
    }
}

/// What a form field edits.
pub enum FieldKind<'a, M> {
    Text,
    /// A taller box (`textarea`, three lines), edited with iced's editor.
    Area(&'a Editor, Box<dyn Fn(text_editor::Action) -> M + 'a>),
    Select(Vec<String>),
    /// Any other input (a date picker with its calendar), shown as given.
    Custom(Element<'a, M>),
}

pub struct Field<'a, M> {
    pub label: String,
    pub value: String,
    pub kind: FieldKind<'a, M>,
    /// `.wf`: spans both columns.
    pub wide: bool,
    pub required: bool,
    pub on_input: Box<dyn Fn(String) -> M + 'a>,
}

impl<'a, M> Field<'a, M> {
    /// A one-column optional field.
    pub fn new(label: &str, value: &str, kind: FieldKind<'a, M>, on_input: Box<dyn Fn(String) -> M + 'a>) -> Self {
        Self { label: label.to_string(), value: value.to_string(), kind, wide: false, required: false, on_input }
    }

    pub fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn wide(mut self) -> Self {
        self.wide = true;
        self
    }
}

pub(crate) fn field_view<'a, M: Clone + 'a>(theme: Theme, f: Field<'a, M>) -> (Element<'a, M>, bool) {
    let label = if f.required { format!("{} *", f.label) } else { f.label.clone() };
    let input: Element<'a, M> = match f.kind {
        FieldKind::Area(editor, on_action) => text_editor(editor.content())
            .on_action(on_action)
            .style(inputs::text_edit(theme))
            .size(typography::form_input())
            .padding([spacing::SPACE_10, spacing::SPACE_12])
            .height(Length::Fixed(spacing::grown(AREA_HEIGHT)))
            .into(),
        FieldKind::Custom(element) => element,
        FieldKind::Text => {
            let on_input = f.on_input;
            text_input("", &f.value)
                .on_input(on_input)
                .style(inputs::text(theme))
                .size(typography::form_input())
                .padding([spacing::SPACE_10, spacing::SPACE_12])
                .width(Length::Fill)
                .into()
        }
        FieldKind::Select(options) => {
            let on_input = f.on_input;
            let selected = options.iter().find(|o| **o == f.value).cloned();
            dropdown::form_select(theme, options, selected, move |v: String| on_input(v)).into()
        }
    };
    let cell = column![text(label).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()), input]
        .spacing(spacing::SPACE_6)
        .into();
    (cell, f.wide)
}

pub struct Form<'a, M> {
    pub theme: Theme,
    /// "Edit Customer" / "Add Customer".
    pub title: String,
    pub initials: String,
    pub name: String,
    pub subtitle: String,
    /// "Account Info".
    pub section_title: String,
    pub fields: Vec<Field<'a, M>>,
    pub tabs: Vec<String>,
    pub active_tab: usize,
    pub on_tab: Box<dyn Fn(usize) -> M + 'a>,
    pub on_next: M,
    pub tab_fields: Vec<Field<'a, M>>,
    pub errors: Vec<String>,
    pub actions: Vec<Action<M>>,
    pub on_close: M,
}

/// The Add/Edit drawer.
pub fn form<'a, M: Clone + 'a>(c: Form<'a, M>) -> Element<'a, M> {
    let theme = c.theme;
    let mut body = column![profile_card(theme, c.initials, c.name, c.subtitle, Vec::new())].spacing(spacing::SPACE_20);
    if !c.errors.is_empty() {
        let mut list = column![].spacing(spacing::SPACE_4);
        for e in c.errors {
            list = list.push(text(e).size(typography::label()).color(theme.negative_front()));
        }
        body = body.push(
            container(list)
                .padding([spacing::SPACE_12, spacing::SPACE_16])
                .width(Length::Fill)
                .style(move |_: &iced::Theme| iced::widget::container::Style {
                    background: Some(Background::Color(theme.negative_bg().scale_alpha(theme.tint_alpha(0.1)))),
                    border: borders::card(theme, states::RADIUS_LG),
                    ..Default::default()
                }),
        );
    }
    let main: Vec<(Element<'a, M>, bool)> = c.fields.into_iter().map(|f| field_view(theme, f)).collect();
    body = body.push(
        column![
            text(c.section_title).size(typography::label()).font(fonts::SEMIBOLD).color(theme.text_primary()),
            grid(main, spacing::SPACE_12, spacing::SPACE_16),
        ]
        .spacing(spacing::SPACE_10),
    );
    if !c.tabs.is_empty() {
        let tab_fields: Vec<(Element<'a, M>, bool)> = c.tab_fields.into_iter().map(|f| field_view(theme, f)).collect();
        body = body.push(
            column![
                tab_row(theme, &c.tabs, c.active_tab, &*c.on_tab, c.on_next),
                grid(tab_fields, spacing::SPACE_12, spacing::SPACE_16),
            ]
            .spacing(spacing::SPACE_12),
        );
    }
    shell(
        theme,
        c.title,
        vec![button_style::icon_tool(theme, icons::CLOSE, "Close", c.on_close.clone(), false)],
        body.into(),
        c.actions,
        c.on_close,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn the_editor_keeps_its_text_across_clone_and_compare() {
        let mut e = Editor::new("Mall Road\nLahore");
        assert_eq!(e.text(), "Mall Road\nLahore");
        assert_eq!(e.clone(), e);
        e.perform(text_editor::Action::Edit(text_editor::Edit::Insert('!')));
        assert_ne!(e.clone().text(), "Mall Road\nLahore");
        assert_eq!(Editor::default().text(), "");
    }

    #[test]
    fn tiles_pick_their_icon_from_the_label_like_the_artifact() {
        assert_eq!(tile_icon("Debit"), icons::ARROW_DOWN);
        assert_eq!(tile_icon("Credit"), icons::ARROW_UP);
        assert_eq!(tile_icon("Net balance"), icons::DOLLAR);
        assert_eq!(tile_icon("Credit limit"), icons::DOLLAR);
        assert_eq!(tile_icon("NTN"), icons::FILE_PLAIN);
    }

    #[test]
    fn the_details_and_form_drawers_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Msg> = details(Details {
                theme,
                title: "Customer Details".into(),
                initials: "AN".into(),
                name: "Al-Noor Textiles".into(),
                subtitle: "Customer · CUS-001".into(),
                aside: vec![(icons::CALENDAR, "2026-01-29".into()), (icons::FILE_PLAIN, "Karachi".into())],
                info_title: "Customer Info".into(),
                info: vec![("Account since".into(), "2026-01-29".into()), ("Contact person".into(), String::new())],
                status: Some(("Active".into(), BadgeTone::Positive)),
                tabs: vec!["Balances".into(), "Terms".into()],
                active_tab: 0,
                on_tab: Box::new(|_| Msg),
                on_next: Msg,
                tiles: vec![Tile { label: "Debit".into(), value: "Rs 1.00".into(), icon: icons::ARROW_DOWN, negative: true }],
                actions: vec![Action::new("Preview", Kind::Primary, Msg), Action::new("Delete", Kind::Destructive, Msg)],
                on_expand: Msg,
                on_close: Msg,
            });
            let editor = Editor::new("two\nlines");
            let kinds: Vec<FieldKind<'_, Msg>> = vec![FieldKind::Text, FieldKind::Area(&editor, Box::new(|_| Msg)), FieldKind::Select(vec!["Net 30".into()])];
            for kind in kinds {
                let _: Element<'_, Msg> = form(Form {
                    theme,
                    title: "Edit Customer".into(),
                    initials: "AN".into(),
                    name: "Al-Noor".into(),
                    subtitle: "CUS-001".into(),
                    section_title: "Account Info".into(),
                    fields: vec![Field { label: "Name".into(), value: "x".into(), kind, wide: true, required: true, on_input: Box::new(|_| Msg) }],
                    tabs: vec!["Balances".into()],
                    active_tab: 0,
                    on_tab: Box::new(|_| Msg),
                    on_next: Msg,
                    tab_fields: Vec::new(),
                    errors: vec!["Name is required.".into()],
                    actions: vec![Action::new("Cancel", Kind::Outline, Msg)],
                    on_close: Msg,
                });
            }
        }
    }
}
