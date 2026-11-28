//! The app's top bar (`.hd`) and the overlays it opens: the command palette
//! (`.dlg.cmd`), the notifications dropdown (`.dd`) and the user menu
//! (`.dd.um`). All sizes and colours are the artifact's: a 64 px bar with a
//! bottom border, a 288 px search button, ghost icon buttons.

use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, column, container, mouse_area, row, scrollable, stack, text, text_input, Space,
};
use iced::{Alignment, Background, Border, Element, Length, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::{
    badges, button as button_style, fonts, icons, inputs, labels, logo, shadows, spacing, states,
    typography,
};

pub struct Props<M> {
    pub user_name: String,
    /// The hamburger shown when the sidebar is hidden (a narrow window).
    pub on_menu: Option<M>,
    pub on_search: M,
    pub on_notifications: M,
    pub unread: usize,
    pub on_user: M,
    /// `.btn.sm.nm`: the primary "New Invoice" button.
    pub on_new_invoice: M,
    pub on_toggle_theme: M,
    /// The palette button: opens the appearance settings.
    pub on_customize: M,
    /// `.tlogo`: the brand mark and name, shown when there is no sidebar
    /// (Top Nav layout).
    pub show_logo: bool,
    /// `.tnav`: one button per navigation group (Top Nav and Hybrid):
    /// `(label, is current group, message)`.
    pub top_nav: Vec<(String, bool, M)>,
    /// How wide the group buttons may be (the bar's room for them).
    pub nav_width: f32,
    /// The window's width, for the narrow-bar rules.
    pub window_width: f32,
}

/// Height of the wordmark in the Top Nav bar: the artifact shrinks it to
/// about 58 px wide (`.tlogo .brand .wm` with `max-width: 100%`).
const TOP_NAV_WORDMARK_HEIGHT: f32 = 7.0;

/// The search box on a phone: the artifact's `.srch` is 200 px beside the
/// menu, "+" and icon buttons, and its text ends in an ellipsis.
const PHONE_SEARCH_WIDTH: f32 = 200.0;

/// Width of one 14 px character, on average (a little generous, so a label
/// never breaks inside a word).
const CHAR_WIDTH: f32 = 7.4;
/// A group button's gap and caret; its padding comes on top.
const NAV_BUTTON_INNER: f32 = 6.0 + 20.0;

/// The group buttons' widths and their side padding: each button is as wide
/// as its label; when they do not all fit, the widest labels of several words
/// wrap at a space (as the artifact's flex items do: `Contacts & / Banking`),
/// and then the padding shrinks from 12 px (never below 4 px).
pub fn nav_button_widths<'a>(labels: impl Iterator<Item = &'a str>, available: f32) -> (Vec<f32>, f32) {
    let labels: Vec<&str> = labels.collect();
    let n = labels.len();
    let text_width = |text: &str| text.chars().count() as f32 * CHAR_WIDTH;
    let mut texts: Vec<f32> = labels.iter().map(|l| text_width(l)).collect();
    let gaps = spacing::SPACE_4 * n.saturating_sub(1) as f32;
    let total = |texts: &[f32], pad: f32| texts.iter().sum::<f32>() + n as f32 * (NAV_BUTTON_INNER + 2.0 * pad) + gaps;
    let mut order: Vec<usize> = (0..n).filter(|i| labels[*i].contains(' ')).collect();
    order.sort_by(|a, b| texts[*b].total_cmp(&texts[*a]));
    for i in order {
        if total(&texts, 12.0) <= available {
            break;
        }
        texts[i] = labels[i].split(' ').map(text_width).fold(0.0, f32::max);
    }
    let spare = available - total(&texts, 0.0);
    let pad = if n == 0 { 12.0 } else { (spare / (2.0 * n as f32)).clamp(4.0, 12.0) };
    (texts.iter().map(|t| t + NAV_BUTTON_INNER + 2.0 * pad).collect(), pad)
}

/// The 64 px bar: optional menu button, the search button, then bell and
/// user button on the right.
pub fn view<'a, M: Clone + 'a>(theme: Theme, props: Props<M>) -> Element<'a, M> {
    // `.lay-top .srch` is narrower to leave room for the section buttons.
    let search_width = if props.top_nav.is_empty() { spacing::SEARCH_WIDTH } else { spacing::SEARCH_WIDTH * 0.7 };
    // Under 1024 px `.srch` is `width: auto; flex: 1; max-width: 288px`; under
    // 540 px the New Invoice label and the rule beside it go.
    let narrow = props.window_width < 1024.0;
    let tiny = props.window_width < 540.0;
    let mut bar = row![].spacing(if tiny { spacing::SPACE_6 } else { spacing::SPACE_12 }).align_y(Alignment::Center);
    if let Some(on_menu) = props.on_menu {
        bar = bar.push(button_style::icon_tool(theme, icons::MENU, "Menu", on_menu, false));
    }
    if props.show_logo {
        bar = bar.push(logo::wordmark_sized(theme.text_primary(), TOP_NAV_WORDMARK_HEIGHT));
    }
    let search_button = button(
            row![
                icons::icon(icons::SEARCH)
                    .size(typography::label())
                    .color(theme.neutral_front()),
                container(
                    text("Search anything…")
                        .size(typography::label())
                        .color(theme.neutral_front())
                        .wrapping(iced::widget::text::Wrapping::None),
                )
                .width(Length::Fill)
                .clip(true),
                container(
                    text("⌘K")
                        .size(typography::micro())
                        .wrapping(iced::widget::text::Wrapping::None)
                        .color(theme.neutral_front()),
                )
                .padding([spacing::SPACE_1, spacing::SPACE_6])
                .style(kbd(theme)),
            ]
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center),
        )
        .padding([spacing::SPACE_8, spacing::SPACE_12])
        .width(if tiny { Length::Fixed(PHONE_SEARCH_WIDTH) } else if narrow { Length::Fixed(spacing::SEARCH_WIDTH * 0.9) } else { Length::Fixed(search_width) })
        .style(button_style::outlined(theme, false))
        .on_press(props.on_search);
    bar = bar.push(search_button);
    if !props.top_nav.is_empty() {
        // `.tnav` shares the bar's width with the right-hand buttons: its
        // buttons shrink in proportion to their labels and wrap, as in the
        // artifact (flex items with `min-width: auto` text).
        let mut nav = row![].spacing(spacing::SPACE_4).align_y(Alignment::Center);
        let (widths, pad) = nav_button_widths(props.top_nav.iter().map(|(l, _, _)| l.as_str()), props.nav_width);
        for ((label, on, msg), width) in props.top_nav.into_iter().zip(widths) {
            nav = nav.push(
                button(
                    row![
                        container(text(label).size(typography::label())).width(Length::Fill),
                        icons::icon(icons::CARET_DOWN).size(typography::small()),
                    ]
                    .spacing(spacing::SPACE_6)
                    .align_y(Alignment::Center),
                )
                .padding([spacing::SPACE_8, pad])
                .width(Length::Fixed(width))
                .style(button_style::top_nav(theme, on))
                .on_press(msg),
            );
        }
        let nav = container(nav).width(Length::Fixed(props.nav_width));
        bar = bar.push(nav);
    }
    if !tiny {
        bar = bar.push(Space::with_width(Length::Fill));
    }

    // `.btn.sm.nm`, `.vr`, then theme, customize, bell (red dot) and avatar.
    let mut new_invoice = row![icons::icon(icons::ADD).size(typography::label())]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center);
    if !tiny {
        new_invoice = new_invoice.push(text("New Invoice").size(typography::caption()).font(fonts::MEDIUM));
    }
    bar = bar.push(
        button(new_invoice)
        .padding([spacing::SPACE_6, spacing::SPACE_12])
        .style(button_style::primary(theme))
        .on_press(props.on_new_invoice),
    );
    if !tiny {
        bar = bar.push(
        container(Space::with_width(Length::Fixed(1.0)))
            .height(Length::Fixed(24.0))
            .style(move |_: &IcedTheme| container::Style {
                background: Some(Background::Color(theme.neutral_border())),
                ..container::Style::default()
            }),
    );
    }
    let theme_glyph = if theme == Theme::Dark { icons::SUN } else { icons::MOON };
    bar = bar.push(button_style::icon_tool(theme, theme_glyph, "Toggle theme", props.on_toggle_theme, false));
    if !tiny {
        bar = bar.push(button_style::icon_tool(theme, icons::PALETTE, "Customize", props.on_customize, false));
    }
    let bell: Element<'a, M> = if props.unread > 0 {
        stack![
            icons::icon(icons::BELL).size(typography::emphasis()),
            container(
                container(Space::with_width(Length::Fixed(6.0)))
                    .height(Length::Fixed(6.0))
                    .style(move |_: &IcedTheme| container::Style {
                        background: Some(Background::Color(theme.negative_bg())),
                        border: Border { radius: states::RADIUS_PILL.into(), ..Border::default() },
                        ..container::Style::default()
                    })
            )
            .align_x(Horizontal::Right)
            .width(Length::Fill),
        ]
        .width(Length::Shrink)
        .into()
    } else {
        icons::icon(icons::BELL).size(typography::emphasis()).into()
    };
    bar = bar.push(
        button(bell)
            .padding([spacing::SPACE_8, spacing::SPACE_10])
            .style(button_style::plain(theme))
            .on_press(props.on_notifications),
    );
    bar = bar.push(
        button(badges::initials_avatar(theme, &props.user_name, spacing::AVATAR_SIZE))
            .padding(spacing::SPACE_2)
            .style(button_style::plain(theme))
            .on_press(props.on_user),
    );

    container(bar.width(Length::Fill))
        .padding([0.0, spacing::page_gutter()])
        .center_y(Length::Fixed(spacing::grown(spacing::TOP_BAR_HEIGHT)))
        .width(Length::Fill)
        .style(move |_: &IcedTheme| container::Style {
            border: Border {
                color: theme.neutral_border(),
                width: 0.0,
                ..Border::default()
            },
            background: Some(Background::Color(theme.page_bg())),
            ..container::Style::default()
        })
        .into()
}

/// A 1 px rule under the bar.
pub fn rule<'a, M: 'a>(theme: Theme) -> Element<'a, M> {
    container(Space::with_height(Length::Fixed(spacing::SPACE_1)))
        .width(Length::Fill)
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.neutral_border())),
            ..container::Style::default()
        })
        .into()
}

fn kbd(theme: Theme) -> impl Fn(&IcedTheme) -> container::Style {
    move |_: &IcedTheme| container::Style {
        background: Some(Background::Color(theme.neutral_bg())),
        border: Border {
            color: theme.neutral_border(),
            width: 1.0,
            radius: states::RADIUS_BOX.into(),
        },
        ..container::Style::default()
    }
}

/// `--pop` panel with a border and the menu shadow: dropdowns and dialogs.
pub(crate) fn popover(theme: Theme, radius: f32, dialog: bool) -> impl Fn(&IcedTheme) -> container::Style {
    move |_: &IcedTheme| container::Style {
        background: Some(Background::Color(theme.popover())),
        border: Border {
            color: theme.neutral_border(),
            width: 1.0,
            radius: radius.into(),
        },
        shadow: if dialog {
            shadows::dialog(theme)
        } else {
            shadows::menu(theme)
        },
        ..container::Style::default()
    }
}

/// The dimmed `--scrim` over the page; a press on it sends `on_close`.
pub(crate) fn scrim<'a, M: Clone + 'a>(
    theme: Theme,
    content: Element<'a, M>,
    on_close: M,
    align_x: Horizontal,
    align_y: Vertical,
    padding: iced::Padding,
    dim: bool,
) -> Element<'a, M> {
    let backdrop = mouse_area(
        container(Space::new(Length::Fill, Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &IcedTheme| container::Style {
                background: dim.then(|| Background::Color(theme.scrim())),
                ..container::Style::default()
            }),
    )
    .on_press(on_close);
    stack![
        backdrop,
        container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(align_x)
            .align_y(align_y)
            .padding(padding)
    ]
    .into()
}

/// One row of the palette or a dropdown: icon-less label with a muted group.
fn entry<'a, M: Clone + 'a>(
    theme: Theme,
    label: String,
    group: String,
    on_press: M,
) -> Element<'a, M> {
    button(
        row![
            text(label).size(typography::label()),
            Space::with_width(Length::Fill),
            text(group)
                .size(typography::caption())
                .color(theme.neutral_front()),
        ]
        .align_y(Alignment::Center),
    )
    .padding([spacing::SPACE_10, spacing::SPACE_12])
    .width(Length::Fill)
    .style(button_style::plain(theme))
    .on_press(on_press)
    .into()
}

/// `.cmg`: a group heading in the palette -- 11 px, uppercase, muted.
fn group_head<'a, M: 'a>(theme: Theme, group: &str) -> Element<'a, M> {
    container(labels::muted(theme, group.to_uppercase(), typography::micro()))
        .padding(iced::Padding {
            top: spacing::SPACE_8,
            right: spacing::SPACE_12,
            bottom: spacing::SPACE_4,
            left: spacing::SPACE_12,
        })
        .into()
}

/// `.cmi`: a 38 px palette row -- a muted icon and the label.
fn command_row<'a, M: Clone + 'a>(theme: Theme, icon: &'static str, label: String, on_press: M) -> Element<'a, M> {
    button(
        row![
            icons::icon(icon).size(typography::label()).color(theme.neutral_front()),
            text(label).size(typography::label()).color(theme.text_primary()),
        ]
        .spacing(spacing::SPACE_10)
        .align_y(Alignment::Center),
    )
    .padding([0.0, spacing::SPACE_12])
    .height(Length::Fixed(spacing::grown(PALETTE_ROW)))
    .width(Length::Fill)
    .style(button_style::plain(theme))
    .on_press(on_press)
    .into()
}

/// `.dlg.cmd`: the command palette -- a search row and the pages that
/// match, under their group headings. `results` are `(icon, label, group)`;
/// `on_pick(i)` opens the i-th result.
pub fn palette<'a, M: Clone + 'a>(
    theme: Theme,
    query: &'a str,
    results: Vec<(&'static str, String, String)>,
    on_query: impl Fn(String) -> M + 'a,
    on_pick: impl Fn(usize) -> M,
    on_close: M,
) -> Element<'a, M> {
    let mut list = column![].spacing(spacing::SPACE_2);
    if results.is_empty() {
        list = list.push(
            container(labels::muted(theme, "No results found.", typography::label()))
                .padding(spacing::SPACE_24)
                .width(Length::Fill)
                .center_x(Length::Fill),
        );
    }
    let mut last = String::new();
    for (index, (icon, label, group)) in results.into_iter().enumerate() {
        if group != last {
            list = list.push(group_head(theme, &group));
            last = group;
        }
        list = list.push(command_row(theme, icon, label, on_pick(index)));
    }
    let bare = move |t: &IcedTheme, status: text_input::Status| {
        let mut style = inputs::text(theme)(t, status);
        style.background = Background::Color(iced::Color::TRANSPARENT);
        style.border.width = 0.0;
        style
    };
    let search_row = container(
        row![
            icons::icon(icons::SEARCH).size(typography::label()).color(theme.neutral_front()),
            text_input("Type a command or search...", query)
                .on_input(on_query)
                .style(bare)
                .size(typography::form_input())
                .padding([spacing::SPACE_8, spacing::SPACE_10])
                .width(Length::Fill),
        ]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center),
    )
    .padding(spacing::SPACE_12);
    let panel = container(
        column![
            search_row,
            rule(theme),
            container(scrollable(list).height(Length::Fixed(PALETTE_LIST_HEIGHT))).padding(spacing::SPACE_6),
        ],
    )
    .width(Length::Fixed(PALETTE_WIDTH))
    .clip(true)
    .style(popover(theme, states::RADIUS_LG, true));
    scrim(
        theme,
        panel.into(),
        on_close,
        Horizontal::Center,
        Vertical::Top,
        iced::Padding {
            top: PALETTE_TOP,
            ..iced::Padding::ZERO
        },
        true,
    )
}

/// One notification: whether it is unread, its title, sub line and time.
pub struct Notice<M> {
    pub unread: bool,
    pub title: String,
    pub sub: String,
    pub time: String,
    pub on_press: M,
}

/// `.dd` with `.ddh`: the notifications dropdown -- "Notifications" and
/// "Mark all as read" over rows with an unread dot, a title, a sub line and
/// the time.
pub fn notifications<'a, M: Clone + 'a>(
    theme: Theme,
    rows: Vec<Notice<M>>,
    mark_all: M,
    empty: &'a str,
    on_close: M,
) -> Element<'a, M> {
    let mut list = column![];
    if rows.is_empty() {
        list = list.push(container(labels::muted(theme, empty, typography::label())).padding([spacing::SPACE_10, spacing::SPACE_14]));
    }
    for n in rows {
        let dot: Element<'a, M> = if n.unread {
            container(Space::new(Length::Fixed(spacing::SPACE_8), Length::Fixed(spacing::SPACE_8)))
                .style(move |_: &IcedTheme| container::Style {
                    background: Some(Background::Color(theme.primary())),
                    border: Border { radius: states::RADIUS_PILL.into(), ..Border::default() },
                    ..container::Style::default()
                })
                .into()
        } else {
            Space::with_width(Length::Fixed(spacing::SPACE_8)).into()
        };
        list = list.push(
            button(
                row![
                    container(dot).padding(iced::Padding { top: spacing::SPACE_6, ..iced::Padding::ZERO }),
                    column![
                        text(n.title).size(typography::small()).font(fonts::MEDIUM).color(theme.text_primary()),
                        labels::muted(theme, n.sub, typography::caption()),
                        labels::muted(theme, n.time, typography::micro()),
                    ]
                    .spacing(spacing::SPACE_2),
                ]
                .spacing(spacing::SPACE_10)
                .align_y(Alignment::Start),
            )
            .padding([spacing::SPACE_10, spacing::SPACE_14])
            .width(Length::Fill)
            .style(button_style::plain(theme))
            .on_press(n.on_press),
        );
    }
    let head = row![
        text("Notifications").size(typography::label()).font(fonts::SEMIBOLD),
        Space::with_width(Length::Fill),
        button(text("Mark all as read").size(typography::caption()).font(fonts::MEDIUM).color(theme.primary_ink()))
            .padding([spacing::SPACE_2, 0.0])
            .style(button_style::bare(theme))
            .on_press(mark_all),
    ]
    .align_y(Alignment::Center);
    let panel = container(column![
        container(head).padding([spacing::SPACE_12, spacing::SPACE_14]),
        rule(theme),
        list,
    ])
    .width(Length::Fixed(DROPDOWN_WIDTH))
    .clip(true)
    .style(popover(theme, states::RADIUS_LG, false));
    scrim(
        theme,
        panel.into(),
        on_close,
        Horizontal::Right,
        Vertical::Top,
        iced::Padding { top: spacing::TOP_BAR_HEIGHT - spacing::SPACE_8, right: spacing::LG, ..iced::Padding::ZERO },
        false,
    )
}

/// `.dd.um`: the user menu -- the name over the address, a rule, 34 px rows
/// with an icon, a rule and Log out.
pub fn user_menu<'a, M: Clone + 'a>(
    theme: Theme,
    name: String,
    sub: String,
    rows: Vec<(&'static str, String, M)>,
    logout: (&'static str, String, M),
    on_close: M,
) -> Element<'a, M> {
    let item = |icon: &'static str, label: String, message: M| -> Element<'a, M> {
        button(
            row![
                icons::icon(icon).size(typography::label()).color(theme.neutral_front()),
                text(label).size(typography::label()).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_10)
            .align_y(Alignment::Center),
        )
        .padding([0.0, spacing::SPACE_10])
        .height(Length::Fixed(spacing::grown(USER_ROW)))
        .width(Length::Fill)
        .style(button_style::plain(theme))
        .on_press(message)
        .into()
    };
    let mut list = column![
        container(
            column![
                text(name).size(typography::label()).font(fonts::MEDIUM).color(theme.text_primary()),
                labels::muted(theme, sub, typography::caption()),
            ]
            .spacing(spacing::SPACE_2),
        )
        .padding(spacing::SPACE_10),
        container(rule(theme)).padding([spacing::SPACE_4, 0.0]),
    ];
    for (icon, label, message) in rows {
        list = list.push(item(icon, label, message));
    }
    list = list.push(container(rule(theme)).padding([spacing::SPACE_4, 0.0]));
    list = list.push(item(logout.0, logout.1, logout.2));
    let panel = container(list)
        .padding(spacing::SPACE_6)
        .width(Length::Fixed(USER_MENU_WIDTH))
        .style(popover(theme, states::RADIUS_LG, false));
    scrim(
        theme,
        panel.into(),
        on_close,
        Horizontal::Right,
        Vertical::Top,
        iced::Padding { top: spacing::TOP_BAR_HEIGHT - spacing::SPACE_8, right: spacing::LG, ..iced::Padding::ZERO },
        false,
    )
}

/// `.cmi` height.
const PALETTE_ROW: f32 = 38.0;
/// `.udi` height.
const USER_ROW: f32 = 34.0;
/// `.dd.um` width.
const USER_MENU_WIDTH: f32 = 230.0;

/// `.dd`: a dropdown panel under the top bar's right edge, `title` over its
/// `rows` (`(label, detail, message)`); a press outside closes it.
pub fn dropdown<'a, M: Clone + 'a>(
    theme: Theme,
    title: &'a str,
    rows: Vec<(String, String, M)>,
    empty: &'a str,
    on_close: M,
) -> Element<'a, M> {
    let mut list = column![].spacing(spacing::SPACE_2);
    if rows.is_empty() {
        list = list.push(
            container(labels::muted(theme, empty, typography::label()))
                .padding([spacing::SPACE_10, spacing::SPACE_12]),
        );
    }
    for (label, detail, message) in rows {
        list = list.push(entry(theme, label, detail, message));
    }
    let panel = container(
        column![
            container(
                text(title)
                    .size(typography::label())
                    .font(fonts::SEMIBOLD)
            )
            .padding([spacing::SPACE_12, spacing::SPACE_14]),
            rule(theme),
            list,
        ],
    )
    .width(Length::Fixed(DROPDOWN_WIDTH))
    .style(popover(theme, states::RADIUS_LG, false));
    scrim(
        theme,
        panel.into(),
        on_close,
        Horizontal::Right,
        Vertical::Top,
        iced::Padding {
            top: spacing::TOP_BAR_HEIGHT - spacing::SPACE_8,
            right: spacing::LG,
            ..iced::Padding::ZERO
        },
        false,
    )
}

/// Width of the command palette (`.dlg.cmd`, 560).
const PALETTE_WIDTH: f32 = 560.0;
/// Space above the palette (`12vh` of the artifact).
const PALETTE_TOP: f32 = 96.0;
const PALETTE_LIST_HEIGHT: f32 = 340.0;
/// Width of a top-bar dropdown (`.dd`, 340).
const DROPDOWN_WIDTH: f32 = 340.0;

#[cfg(test)]
mod tests {
    #[test]
    fn nav_buttons_wrap_multi_word_labels_only_when_short_of_room() {
        let labels = ["Overview", "Contacts & Banking", "HR & Payroll"];
        let (roomy, roomy_pad) = super::nav_button_widths(labels.iter().copied(), 2000.0);
        let (tight, tight_pad) = super::nav_button_widths(labels.iter().copied(), 300.0);
        assert!(tight[1] < roomy[1] && tight[2] < roomy[2]);
        assert!(tight_pad < roomy_pad, "the padding gives way when the room is short");
    }

    use super::*;

    #[derive(Clone, Debug)]
    struct Msg;

    #[test]
    fn the_bar_builds_at_phone_tablet_and_desktop_widths() {
        for theme in [Theme::Light, Theme::Dark] {
            for width in [390.0, 900.0, 1440.0] {
                let _: Element<'_, Msg> = view(
                    theme,
                    Props {
                        user_name: "Administrator".into(),
                        on_menu: Some(Msg),
                        on_search: Msg,
                        on_notifications: Msg,
                        unread: 1,
                        on_user: Msg,
                        on_new_invoice: Msg,
                        on_toggle_theme: Msg,
                        on_customize: Msg,
                        show_logo: false,
                        top_nav: vec![],
                        nav_width: 0.0,
                        window_width: width,
                    },
                );
            }
        }
    }

    #[test]
    fn the_bar_and_every_overlay_build_in_both_themes() {
        for theme in [Theme::Light, Theme::Dark] {
            for menu in [None, Some(Msg)] {
                let no_menu = menu.is_none();
                let _: Element<'_, Msg> = view(
                    theme,
                    Props {
                        user_name: "Administrator".into(),
                        on_menu: menu,
                        on_search: Msg,
                        on_notifications: Msg,
                        unread: 3,
                        on_user: Msg,
                        on_new_invoice: Msg,
                        on_toggle_theme: Msg,
                        on_customize: Msg,
                        show_logo: no_menu,
                        top_nav: vec![("Overview".into(), true, Msg)],
                        nav_width: 600.0,
                        window_width: 1440.0,
                    },
                );
            }
            let _: Element<'_, Msg> = palette(
                theme,
                "led",
                vec![(icons::NAV_SETTINGS, "General Ledger".into(), "Overview".into())],
                |_| Msg,
                |_| Msg,
                Msg,
            );
            let _: Element<'_, Msg> = palette(theme, "", vec![], |_| Msg, |_| Msg, Msg);
            let _: Element<'_, Msg> = dropdown(theme, "Notifications", vec![], "Nothing new.", Msg);
            let _: Element<'_, Msg> = notifications(theme, vec![], Msg, "Nothing new.", Msg);
            let _: Element<'_, Msg> = notifications(
                theme,
                vec![Notice { unread: true, title: "A".into(), sub: "b".into(), time: "Today".into(), on_press: Msg }],
                Msg,
                "",
                Msg,
            );
            let _: Element<'_, Msg> = user_menu(
                theme,
                "Name".into(),
                "name@x.com".into(),
                vec![(icons::USER, "My account".into(), Msg)],
                (icons::LOGOUT, "Log out".into(), Msg),
                Msg,
            );
            let _: Element<'_, Msg> = crate::frontend::components::dialogs::grid(
                theme,
                "Roles".into(),
                "What each role can do.".into(),
                vec!["Area".into(), "Admin".into()],
                vec![vec!["Sales".into(), "Full".into()]],
                "Close",
                Msg,
            );
            let _: Element<'_, Msg> = crate::frontend::components::dialogs::notice(
                theme,
                "Title".into(),
                "Sub".into(),
                vec!["Line".into()],
                vec![],
                Msg,
            );
            let _: Element<'_, Msg> = dropdown(
                theme,
                "Account",
                vec![("Log out".into(), String::new(), Msg)],
                "",
                Msg,
            );
        }
    }
}
