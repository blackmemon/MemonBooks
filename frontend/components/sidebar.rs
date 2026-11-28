//! App shell sidebar (artifact `.sb`): a full-height rail on `--sb` with a
//! 1 px `--sbb` right border, 260 px wide (68 px collapsed). A 64 px header
//! holds the logo mark and name; nav rows are 36 px high with an 18 px
//! icon (`.ni`), the active row on `--sba` in `--pri-ink`; a footer holds
//! the signed-in user, theme toggle and collapse button. Collapsed, only
//! the icons remain, centred.
//!
//! Labels never wrap: a label wider than its row is clipped, so the panel
//! width itself grows with the type scale (`spacing::sidebar_width`).

use iced::widget::button::{Status, Style as ButtonStyle};
use iced::widget::scrollable::{self, Direction, Scrollable, Scrollbar};
use iced::widget::text::Wrapping;
use iced::widget::{button, column, container, row, text, Space};
use iced::{Alignment, Background, Border, Element, Length, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::typography;
use crate::frontend::components::{badges, button as button_style, fonts, icons, logo, shadows, spacing, states};

/// Sidebar widths at the base type scale, outer margin included.
pub const EXPANDED_WIDTH: f32 = spacing::SIDEBAR_WIDTH;
pub const COLLAPSED_WIDTH: f32 = spacing::SIDEBAR_COLLAPSED_WIDTH;

/// The width the sidebar occupies now (type scale applied), margin included.
pub fn width(collapsed: bool) -> f32 {
    spacing::sidebar_width(collapsed)
}

/// Width for the layout in use: the 88 px compact rail, else expanded or
/// icons-only.
pub fn layout_width(collapsed: bool, compact: bool) -> f32 {
    if compact {
        spacing::grown(spacing::SIDEBAR_COMPACT_WIDTH)
    } else {
        width(collapsed)
    }
}

/// Height of a compact-layout row (`.lay-compact .ni`).
const COMPACT_ROW_HEIGHT: f32 = 56.0;

#[derive(Clone, Copy)]
pub struct NavEntry<'a> {
    pub label: &'a str,
    /// A glyph from `icons.rs` (the Lucide font).
    pub icon: &'static str,
    pub active: bool,
}

impl<'a> NavEntry<'a> {
    pub fn new(label: &'a str, icon: &'static str, active: bool) -> Self {
        Self {
            label,
            icon,
            active,
        }
    }
}

/// One labelled group of nav rows (`.gh` heading, then `.ni` rows).
pub struct NavGroup<'a> {
    pub label: &'a str,
    /// Expanded (rows shown). A collapsed group keeps only its heading.
    pub open: bool,
    pub items: Vec<NavEntry<'a>>,
}

/// Everything the sidebar shows and every message it can send.
pub struct Props<'a, Message> {
    pub app_name: &'a str,
    pub collapsed: bool,
    /// `lay-compact`: an 88 px rail with the label under each icon.
    pub compact: bool,
    /// `lay-float`: a rounded, bordered, shadowed panel.
    pub floating: bool,
    pub on_toggle_collapse: Message,
    pub groups: Vec<NavGroup<'a>>,
    /// Maps `(group index, item index)` to the message that opens it.
    pub on_select: Box<dyn Fn(usize, usize) -> Message + 'a>,
    /// Maps a group index to the message that folds or unfolds it.
    pub on_toggle_group: Box<dyn Fn(usize) -> Message + 'a>,
    pub user_name: &'a str,
    pub user_subtitle: &'a str,
    pub on_user_click: Message,
    pub on_toggle_theme: Message,
}

pub fn view<'a, Message: Clone + 'a>(
    theme: Theme,
    props: Props<'a, Message>,
) -> Element<'a, Message> {
    let Props {
        app_name,
        collapsed,
        compact,
        floating,
        on_toggle_collapse,
        groups,
        on_select,
        on_toggle_group,
        user_name,
        user_subtitle,
        on_user_click,
        on_toggle_theme,
    } = props;

    // Compact is a rail too: no group names, no wordmark, stacked footer.
    let rail = collapsed || compact;
    let mut navigation = column![].spacing(spacing::SPACE_4);
    for (index, group) in groups.into_iter().enumerate() {
        navigation = navigation.push(group_heading(
            theme,
            group.label,
            rail,
            group.open,
            on_toggle_group(index),
        ));
        if group.open || rail {
            let select = &on_select;
            navigation = navigation.push(nav_group(theme, group.items, collapsed, compact, |item| {
                select(index, item)
            }));
        }
    }

    let body = column![
        logo_row(theme, app_name, rail),
        divider(theme),
        container(nav_scroll(theme, navigation))
            .padding(iced::Padding {
                top: spacing::SPACE_12,
                right: spacing::SPACE_12,
                bottom: spacing::SPACE_8,
                left: spacing::SPACE_12,
            })
            .height(Length::Fill),
        divider(theme),
        container(bottom(
            theme,
            rail,
            user_name,
            user_subtitle,
            on_user_click,
            on_toggle_theme,
            on_toggle_collapse,
        ))
        .padding(spacing::SPACE_12),
    ]
    .width(Length::Fill)
    .height(Length::Fill);

    let panel = container(body)
        .width(Length::Fill)
        .height(Length::Fill)
        .clip(true)
        .style(panel_style(theme, floating));

    let total = layout_width(collapsed, compact);
    if floating {
        // The border and shadow come from the panel; no separate divider.
        return container(panel)
            .width(Length::Fixed(total))
            .height(Length::Fill)
            .into();
    }
    row![
        container(panel).width(Length::Fixed(total - 1.0)),
        container(Space::with_width(Length::Fixed(spacing::SPACE_1)))
            .height(Length::Fill)
            .style(move |_iced_theme: &IcedTheme| container::Style {
                background: Some(Background::Color(theme.sidebar_divider())),
                ..container::Style::default()
            }),
    ]
    .width(Length::Fixed(total))
    .height(Length::Fill)
    .into()
}

/// `.sbh` / `.logo`: a 32 px `--pri` mark with the book glyph, then the
/// app name; the name is dropped when collapsed. 64 px high.
fn logo_row<'a, Message: 'a>(
    theme: Theme,
    _app_name: &'a str,
    collapsed: bool,
) -> Element<'a, Message> {
    let content: Element<'a, Message> = if collapsed {
        container(logo::mark(theme.sidebar_text()))
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        logo::wordmark(theme.sidebar_text())
    };
    container(content)
        .padding([0.0, spacing::MD])
        .center_y(Length::Fixed(spacing::grown(spacing::TOP_BAR_HEIGHT)))
        .width(Length::Fill)
        .into()
}

/// One group of nav rows; `on_select` maps a row index to its message.
fn nav_group<'a, Message: Clone + 'a>(
    theme: Theme,
    items: Vec<NavEntry<'a>>,
    collapsed: bool,
    compact: bool,
    on_select: impl Fn(usize) -> Message,
) -> Element<'a, Message> {
    let mut group = column![].spacing(spacing::SPACE_2);
    for (index, item) in items.into_iter().enumerate() {
        group = group.push(nav_row(theme, item, collapsed, compact, on_select(index)));
    }
    group.into()
}

/// `.gh`: the group's name in 11 px uppercase muted text with a chevron at
/// the right (down when open, right when folded); collapsed, a hairline.
fn group_heading<'a, Message: Clone + 'a>(
    theme: Theme,
    label: &'a str,
    rail: bool,
    open: bool,
    on_toggle: Message,
) -> Element<'a, Message> {
    if rail {
        return container(divider(theme))
            .padding([spacing::SPACE_8, spacing::SPACE_12])
            .into();
    }
    let chevron = icons::icon(if open { icons::CARET_DOWN } else { icons::CHEVRON_RIGHT })
        .size(typography::label())
        .color(theme.sidebar_muted());
    button(
        row![
            text(label.to_uppercase())
                .size(typography::filter_count())
                .font(fonts::MEDIUM)
                .color(theme.sidebar_muted())
                .wrapping(Wrapping::None),
            Space::with_width(Length::Fill),
            chevron,
        ]
        .align_y(Alignment::Center),
    )
    .padding(iced::Padding {
        top: spacing::SPACE_10,
        right: spacing::SPACE_12,
        bottom: spacing::SPACE_6,
        left: spacing::SPACE_12,
    })
    .width(Length::Fill)
    .style(button_style::bare(theme))
    .on_press(on_toggle)
    .into()
}

/// A single menu row: icon slot, then the label (omitted when collapsed).
fn nav_row<'a, Message: Clone + 'a>(
    theme: Theme,
    item: NavEntry<'a>,
    collapsed: bool,
    compact: bool,
    on_press: Message,
) -> Element<'a, Message> {
    let ink = if item.active {
        theme.primary_ink()
    } else {
        theme.sidebar_icon()
    };
    let glyph = icons::icon(item.icon)
        .size(typography::icon())
        .color(ink)
        .width(Length::Fixed(spacing::sidebar_icon_slot()))
        .align_x(Alignment::Center);
    if compact {
        // Icon over a small centred label, 56 px high.
        let label = text(item.label)
            .size(typography::micro())
            .color(if item.active {
                theme.primary_ink()
            } else {
                theme.sidebar_text()
            })
            .align_x(Alignment::Center)
            .wrapping(Wrapping::None);
        return button(
            container(
                column![glyph, label]
                    .spacing(spacing::SPACE_4)
                    .align_x(Alignment::Center),
            )
            .center_x(Length::Fill)
            .center_y(Length::Fill),
        )
        .padding([0.0, spacing::SPACE_2])
        .width(Length::Fill)
        .height(Length::Fixed(spacing::grown(COMPACT_ROW_HEIGHT)))
        .clip(true)
        .style(row_style(theme, item.active))
        .on_press(on_press)
        .into();
    }
    let content: Element<'a, Message> = if collapsed {
        container(glyph)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        let mut label = text(item.label)
            .size(typography::label())
            .color(if item.active {
                theme.primary_ink()
            } else {
                theme.sidebar_text()
            })
            .wrapping(Wrapping::None);
        if item.active {
            label = label.font(fonts::MEDIUM);
        }
        row![glyph, label]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center)
            .into()
    };
    button(content)
        .padding([spacing::SPACE_8, spacing::SPACE_12])
        .width(Length::Fill)
        .clip(true)
        .style(row_style(theme, item.active))
        .on_press(on_press)
        .into()
}

fn divider<'a, Message: 'a>(theme: Theme) -> Element<'a, Message> {
    container(Space::with_height(Length::Fixed(spacing::SPACE_1)))
        .width(Length::Fill)
        .style(move |_iced_theme: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.sidebar_divider())),
            ..container::Style::default()
        })
        .into()
}

/// Keeps both nav groups in one scroll area so a short window can never
/// overlap them with the bottom block. The thin bar overlays the rows
/// (no gutter), so icons stay on the panel's centre line when collapsed.
fn nav_scroll<'a, Message: 'a>(
    theme: Theme,
    navigation: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Scrollable::with_direction(
        navigation,
        Direction::Vertical(
            Scrollbar::new()
                .width(spacing::XS)
                .scroller_width(spacing::XS),
        ),
    )
    .height(Length::Fill)
    .style(scroll_style(theme))
    .into()
}

/// User block, then the theme toggle and collapse button. Collapsed, all
/// three stack as centred icons.
fn bottom<'a, Message: Clone + 'a>(
    theme: Theme,
    collapsed: bool,
    user_name: &'a str,
    user_subtitle: &'a str,
    on_user_click: Message,
    on_toggle_theme: Message,
    on_toggle_collapse: Message,
) -> Element<'a, Message> {
    let theme_glyph = if theme == Theme::Dark {
        icons::SUN
    } else {
        icons::MOON
    };
    let collapse_glyph = if collapsed {
        icons::CHEVRONS_RIGHT
    } else {
        icons::CHEVRONS_LEFT
    };
    let toggle = icon_button(theme, theme_glyph, on_toggle_theme);
    let collapse = icon_button(theme, collapse_glyph, on_toggle_collapse);
    let user = user_block(theme, collapsed, user_name, user_subtitle, on_user_click);

    if collapsed {
        column![user, toggle, collapse]
            .spacing(spacing::XS)
            .align_x(Alignment::Center)
            .width(Length::Fill)
            .into()
    } else {
        column![
            user,
            row![toggle, Space::with_width(Length::Fill), collapse].align_y(Alignment::Center),
        ]
        .spacing(spacing::XS)
        .width(Length::Fill)
        .into()
    }
}

/// The signed-in user: avatar glyph, name over subtitle, sign-out arrow.
fn user_block<'a, Message: Clone + 'a>(
    theme: Theme,
    collapsed: bool,
    user_name: &'a str,
    user_subtitle: &'a str,
    on_press: Message,
) -> Element<'a, Message> {
    let avatar: Element<'a, Message> = badges::initials_avatar(theme, user_name, spacing::AVATAR_SIZE);
    let content: Element<'a, Message> = if collapsed {
        container(avatar)
            .width(Length::Fill)
            .center_x(Length::Fill)
            .into()
    } else {
        row![
            avatar,
            column![
                text(user_name)
                    .size(typography::profile_name())
                    .color(theme.sidebar_text())
                    .font(fonts::MEDIUM)
                    .wrapping(Wrapping::None),
                text(user_subtitle)
                    .size(typography::caption())
                    .color(theme.sidebar_muted())
                    .wrapping(Wrapping::None),
            ]
            .spacing(spacing::SPACE_2),
            Space::with_width(Length::Fill),
            icons::icon(icons::LOGOUT)
                .size(typography::emphasis())
                .color(theme.sidebar_muted()),
        ]
        .spacing(spacing::SPACE_10)
        .align_y(Alignment::Center)
        .into()
    };
    button(content)
        .padding(spacing::SPACE_6)
        .width(Length::Fill)
        .clip(true)
        .style(button_style::profile_card(theme))
        .on_press(on_press)
        .into()
}

/// A square white-on-black icon button (theme toggle, collapse).
fn icon_button<'a, Message: Clone + 'a>(
    theme: Theme,
    glyph: &'static str,
    on_press: Message,
) -> Element<'a, Message> {
    button(
        icons::icon(glyph)
            .size(typography::icon())
            .color(theme.sidebar_icon())
            .width(Length::Fixed(spacing::sidebar_icon_slot()))
            .align_x(Alignment::Center),
    )
    .padding([spacing::SPACE_8, spacing::SPACE_12])
    .style(row_style(theme, false))
    .on_press(on_press)
    .into()
}

/// `.sb`: the `--sb` rail.
fn panel_style(theme: Theme, floating: bool) -> impl Fn(&IcedTheme) -> container::Style {
    move |_iced_theme: &IcedTheme| container::Style {
        background: Some(Background::Color(theme.sidebar_bg())),
        border: if floating {
            Border {
                color: theme.sidebar_divider(),
                width: 1.0,
                radius: states::RADIUS_FLOAT.into(),
            }
        } else {
            Border::default()
        },
        shadow: if floating {
            shadows::menu(theme)
        } else {
            iced::Shadow::default()
        },
        ..container::Style::default()
    }
}

/// `.ni` / `.ni.on`: see [`button_style::nav_item`].
fn row_style(theme: Theme, active: bool) -> impl Fn(&IcedTheme, Status) -> ButtonStyle {
    button_style::nav_item(theme, active)
}

/// Scroll bar for the black panel: no rail, a muted-grey thumb.
fn scroll_style(theme: Theme) -> impl Fn(&IcedTheme, scrollable::Status) -> scrollable::Style {
    move |iced_theme: &IcedTheme, status: scrollable::Status| {
        let mut style = scrollable::default(iced_theme, status);
        style.container = container::Style::default();
        style.vertical_rail.background = None;
        style.vertical_rail.scroller.color = theme.sidebar_divider();
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frontend::components::font_scale;

    #[derive(Clone, Debug)]
    struct Msg;

    fn entries(count: usize) -> Vec<NavEntry<'static>> {
        (0..count)
            .map(|i| {
                NavEntry::new(
                    if i == 0 {
                        "Ledger Invoices / Bills"
                    } else {
                        "Point of Sale"
                    },
                    icons::NAV_HOME,
                    i == 1,
                )
            })
            .collect()
    }

    fn build(theme: Theme, collapsed: bool, compact: bool, floating: bool) -> Element<'static, Msg> {
        view(
            theme,
            Props {
                app_name: "MemonBooks",
                collapsed,
                compact,
                floating,
                on_toggle_collapse: Msg,
                groups: vec![
                    NavGroup {
                        open: true,
                        label: "Overview",
                        items: entries(30),
                    },
                    NavGroup {
                        open: false,
                        label: "Business",
                        items: entries(4),
                    },
                ],
                on_select: Box::new(|_, _| Msg),
                on_toggle_group: Box::new(|_| Msg),
                user_name: "Administrator",
                user_subtitle: "Signed in",
                on_user_click: Msg,
                on_toggle_theme: Msg,
            },
        )
    }

    #[test]
    fn sidebar_builds_expanded_and_collapsed_at_every_width_in_both_themes() {
        let _guard = font_scale::TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let before = font_scale::window_width();
        for window in [640.0, 900.0, 1366.0, 1920.0] {
            font_scale::set_window_width(window);
            for theme in [Theme::Light, Theme::Dark] {
                for (collapsed, compact, floating) in [
                    (false, false, false),
                    (true, false, false),
                    (false, true, false),
                    (false, false, true),
                ] {
                    let _element = build(theme, collapsed, compact, floating);
                    assert!(layout_width(collapsed, compact) > 0.0);
                }
            }
        }
        font_scale::set_window_width(before);
    }

    #[test]
    fn rows_tint_on_hover_and_stay_lighter_when_active() {
        let theme = Theme::Light;
        let idle = row_style(theme, false)(&IcedTheme::Light, Status::Active);
        let hover = row_style(theme, false)(&IcedTheme::Light, Status::Hovered);
        let active = row_style(theme, true)(&IcedTheme::Light, Status::Hovered);
        assert_eq!(idle.background, None);
        assert_eq!(
            hover.background,
            Some(Background::Color(theme.sidebar_hover()))
        );
        assert_eq!(
            active.background,
            Some(Background::Color(theme.sidebar_active()))
        );
        assert_eq!(active.text_color, theme.primary_ink());
    }

    #[test]
    fn the_compact_rail_sits_between_icons_only_and_full() {
        assert!(width(true) < layout_width(false, true));
        assert!(layout_width(false, true) < width(false));
    }

    #[test]
    fn the_collapsed_sidebar_is_narrower_than_the_expanded_one() {
        assert!(width(true) < width(false));
    }
}
