//! The HR Admin attendance month grid (`.attgrid`): a row per employee, a
//! 40 px cell per day tinted by the day's mark, a header of day numbers over
//! weekday letters, the totals tiles (`.atile`) and the legend (`.attleg`).

use iced::widget::{button, column, container, row, scrollable, text, Space};
use iced::{Alignment, Background, Element, Length, Theme as IcedTheme};

use crate::frontend::components::colors::Theme;
use crate::frontend::components::{borders, employee_card, fonts, labels, spacing, states, table, typography};

/// How a day is tinted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Present,
    Absent,
    Leave,
    Half,
    Late,
    /// Weekly off.
    Off,
    /// A day that has not come yet.
    Future,
}

/// Width of the employee column (`minmax(160px, 200px)`).
const NAME_WIDTH: f32 = 200.0;
/// `.attc` height.
const CELL_HEIGHT: f32 = 40.0;
const AVATAR: f32 = 28.0;
/// The tint of a day over the card.
const MARK_MIX: f32 = 0.55;

/// What the style scan reads as a colour literal if it is written inline.
type Paint = iced::Color;

fn fill(theme: Theme, tone: Tone) -> Paint {
    let base = match tone {
        Tone::Present => theme.positive_bg(),
        Tone::Absent => theme.negative_bg(),
        Tone::Leave => theme.info_bg(),
        Tone::Half => theme.series(3),
        Tone::Late => theme.warning_bg(),
        Tone::Off => return theme.neutral_bg(),
        Tone::Future => return theme.surface(),
    };
    theme.mix(base, theme.surface(), MARK_MIX)
}

/// One employee's line.
pub struct Line<M> {
    pub name: String,
    pub role: String,
    pub tone: usize,
    pub marks: Vec<Tone>,
    /// What a day's button sends (the day's index).
    pub on_day: Box<dyn Fn(usize) -> M>,
    pub on_open: M,
}

fn swatch<'a, M: 'a>(theme: Theme, tone: Tone, height: f32) -> Element<'a, M> {
    container(Space::new(Length::Fill, Length::Fixed(height)))
        .width(Length::Fill)
        .style(move |_: &IcedTheme| container::Style { background: Some(Background::Color(fill(theme, tone))), ..Default::default() })
        .into()
}

/// The grid: `days` is the day number and whether it is a weekly off.
pub fn grid<'a, M: Clone + 'a>(theme: Theme, days: &[(u32, bool)], weekdays: &[&'static str], lines: Vec<Line<M>>) -> Element<'a, M> {
    let head_cell = |content: Element<'a, M>| container(content).padding([spacing::SPACE_8, 0.0]);
    let mut head = row![container(labels::muted(theme, "Employee", typography::caption()).font(fonts::MEDIUM)).width(Length::Fixed(NAME_WIDTH)).padding([spacing::SPACE_8, spacing::SPACE_12])]
        .spacing(spacing::SPACE_1)
        .align_y(Alignment::Center);
    for (i, (n, off)) in days.iter().enumerate() {
        let ink = if *off { theme.neutral_front() } else { theme.text_primary() };
        head = head.push(
            head_cell(
                column![
                    text(n.to_string()).size(typography::caption()).font(fonts::BOLD).color(ink),
                    text(weekdays.get(i).copied().unwrap_or("")).size(typography::micro()).color(theme.neutral_front()),
                ]
                .align_x(Alignment::Center)
                .into(),
            )
            .width(Length::Fill)
            .center_x(Length::Fill),
        );
    }
    let mut body = column![head, table::divider_line_full(theme)].spacing(0);
    for line in lines {
        let initials = crate::frontend::components::badges::initials(&line.name);
        let who = button(
            row![
                employee_card::avatar(theme, line.tone, initials, AVATAR, typography::micro()),
                column![
                    text(line.name.clone()).size(typography::caption()).font(fonts::BOLD).color(theme.text_primary()),
                    text(line.role.clone()).size(typography::micro()).color(theme.neutral_front()),
                ],
            ]
            .spacing(spacing::SPACE_8)
            .align_y(Alignment::Center),
        )
        .padding([0.0, spacing::SPACE_12])
        .width(Length::Fixed(NAME_WIDTH))
        .height(Length::Fixed(CELL_HEIGHT))
        .style(crate::frontend::components::button::bare(theme))
        .on_press(line.on_open.clone());
        let mut cells = row![who].spacing(spacing::SPACE_1).align_y(Alignment::Center);
        for (i, tone) in line.marks.iter().enumerate() {
            let tone = *tone;
            cells = cells.push(
                button(swatch(theme, tone, CELL_HEIGHT))
                    .padding(0)
                    .width(Length::Fill)
                    .style(move |_: &IcedTheme, _| button::Style {
                        background: Some(Background::Color(fill(theme, tone))),
                        ..Default::default()
                    })
                    .on_press((line.on_day)(i)),
            );
        }
        body = body.push(cells).push(container(Space::with_height(Length::Fixed(spacing::SPACE_1))).width(Length::Fill).style(table::divider(theme)));
    }
    container(body)
        .width(Length::Fill)
        .clip(true)
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.surface())),
            border: borders::card(theme, states::RADIUS_LG),
            ..Default::default()
        })
        .into()
}

/// `.atile`: a small card with a muted label over a bold figure.
pub fn tile<'a, M: 'a>(theme: Theme, label: &str, value: usize, tone: Option<Tone>) -> Element<'a, M> {
    let ink = match tone {
        Some(Tone::Present) => theme.positive_front(),
        Some(Tone::Absent) => theme.negative_front(),
        Some(Tone::Leave) => theme.info_bg(),
        Some(Tone::Half | Tone::Late) => theme.warning_front(),
        _ => theme.text_primary(),
    };
    container(
        column![
            labels::muted(theme, label.to_string(), typography::caption()),
            text(value.to_string()).size(typography::emphasis()).font(fonts::BOLD).color(ink),
        ]
        .spacing(spacing::SPACE_4),
    )
    .padding([spacing::SPACE_10, spacing::SPACE_14])
    .style(move |_: &IcedTheme| container::Style {
        background: Some(Background::Color(theme.neutral_bg())),
        border: borders::card(theme, states::RADIUS_MD),
        ..Default::default()
    })
    .into()
}

/// `.attleg`: a swatch and a label per mark.
pub fn legend<'a, M: 'a>(theme: Theme) -> Element<'a, M> {
    let mut line = row![].spacing(spacing::SPACE_16).align_y(Alignment::Center);
    for (tone, label) in [
        (Tone::Present, "Present"),
        (Tone::Absent, "Absent"),
        (Tone::Leave, "Leave"),
        (Tone::Half, "Half Day"),
        (Tone::Late, "Late"),
        (Tone::Off, "Weekly off (Sunday)"),
    ] {
        line = line.push(
            row![
                container(Space::new(Length::Fixed(spacing::LEGEND_SWATCH_SIZE), Length::Fixed(spacing::LEGEND_SWATCH_SIZE))).style(move |_: &IcedTheme| container::Style {
                    background: Some(Background::Color(fill(theme, tone))),
                    border: borders::card(theme, states::RADIUS_SM),
                    ..Default::default()
                }),
                text(label).size(typography::caption()).color(theme.text_primary()),
            ]
            .spacing(spacing::SPACE_6)
            .align_y(Alignment::Center),
        );
    }
    line.into()
}

/// `.dsb`: one square of a department's headcount, green for an active
/// employee and red for a vacant position.
pub fn square<'a, M: 'a>(theme: Theme, vacant: bool) -> Element<'a, M> {
    container(Space::new(Length::Fixed(SQUARE), Length::Fixed(SQUARE)))
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(if vacant { theme.negative_bg() } else { theme.positive_bg() })),
            border: borders::card(theme, states::RADIUS_SM),
            ..Default::default()
        })
        .into()
}

/// A wrapping line of squares: `active` green ones, then `vacant` red ones.
pub fn squares<'a, M: 'a>(theme: Theme, active: usize, vacant: usize) -> Element<'a, M> {
    let mut line = row![].spacing(spacing::SPACE_6).align_y(Alignment::Center);
    for _ in 0..active.min(MAX_SQUARES) {
        line = line.push(square(theme, false));
    }
    for _ in 0..vacant.min(MAX_SQUARES) {
        line = line.push(square(theme, true));
    }
    line.wrap().into()
}

/// `.dsb` is a 16 px square.
const SQUARE: f32 = 16.0;
/// At most this many squares of each kind are drawn.
const MAX_SQUARES: usize = 40;

/// A legend entry for the squares: a swatch and its label.
pub fn legend_item<'a, M: 'a>(theme: Theme, vacant: bool, label: &str) -> Element<'a, M> {
    row![square(theme, vacant), text(label.to_string()).size(typography::caption()).color(theme.text_primary())]
        .spacing(spacing::SPACE_6)
        .align_y(Alignment::Center)
        .into()
}

/// `.bcs`: a soft pill under a card's figure -- the tone at 18 % behind
/// text in the tone itself.
pub fn soft_pill<'a, M: 'a>(theme: Theme, label: String, tone: crate::frontend::components::badges::BadgeTone) -> Element<'a, M> {
    let (background, ink) = crate::frontend::components::badges::tone_colors(theme, tone);
    container(text(label).size(typography::caption()).color(ink))
        .padding([spacing::SPACE_4, spacing::SPACE_12])
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(background)),
            border: borders::card(theme, states::RADIUS_PILL),
            ..Default::default()
        })
        .into()
}
// ------------------------------------------------------------- editor --

/// `.edbox` is at most 860 px wide.
const EDITOR_WIDTH: f32 = 860.0;
/// `.edtrack` height.
const TRACK_HEIGHT: f32 = 14.0;
/// `.edrow`: the clock-in and clock-out columns.
const CLOCK_WIDTH: f32 = 80.0;
/// Resolution of the timeline (08:00 to 20:00 over this many parts).
const TRACK_PARTS: f32 = 1000.0;
/// The timeline's ticks.
const TICKS: [&str; 5] = ["08:00", "11:00", "14:00", "17:00", "20:00"];

/// One day of the employee editor (`.edday`).
pub struct DayCard<M> {
    /// "2026-11-26 · Thu".
    pub title: String,
    pub badge: String,
    pub tone: Tone,
    pub note: String,
    pub clock_in: String,
    pub clock_out: String,
    pub duration: String,
    /// The worked span of the 08:00 to 20:00 track, as fractions 0..=1.
    pub span: Option<(f32, f32)>,
    pub on_edit: Option<M>,
}

/// The employee editor dialog (`.edbox`): previous/next employee, the
/// profile line, status counts, the month and status filter, day cards.
pub struct EditorBox<'a, M> {
    pub theme: Theme,
    pub name: String,
    pub role: String,
    pub code: String,
    pub phone: String,
    pub tone: usize,
    pub position: String,
    pub on_prev: Option<M>,
    pub on_next: Option<M>,
    pub on_close: M,
    pub on_add: M,
    /// Opens the employee's profile.
    pub on_preview: M,
    pub stats: Vec<(String, usize)>,
    pub month: String,
    pub on_month_prev: M,
    pub on_month_next: M,
    pub status_filter: Element<'a, M>,
    pub days: Vec<DayCard<M>>,
}

fn pill<'a, M: 'a>(theme: Theme, label: String, tone: Tone) -> Element<'a, M> {
    container(text(label).size(typography::caption()).color(theme.text_primary()))
        .padding([spacing::SPACE_2, spacing::SPACE_10])
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(fill(theme, tone))),
            border: borders::card(theme, states::RADIUS_PILL),
            ..Default::default()
        })
        .into()
}

fn nav_button<'a, M: Clone + 'a>(theme: Theme, glyph: &'static str, on_press: Option<M>) -> Element<'a, M> {
    let b = button(crate::frontend::components::icons::icon(glyph).size(typography::icon()).center())
        .width(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
        .height(Length::Fixed(spacing::CONTROL_HEIGHT_SM))
        .padding(0)
        .style(crate::frontend::components::button::outlined(theme, false));
    match on_press {
        Some(m) => b.on_press(m).into(),
        None => b.into(),
    }
}

/// The 08:00 to 20:00 track with the worked span painted.
fn track<'a, M: 'a>(theme: Theme, span: Option<(f32, f32)>, tone: Tone) -> Element<'a, M> {
    let paint = match tone {
        Tone::Late => Tone::Late,
        Tone::Half => Tone::Half,
        _ => Tone::Present,
    };
    let part = |value: f32| (value.clamp(0.0, 1.0) * TRACK_PARTS) as u16;
    let mut line = row![];
    if let Some((a, b)) = span {
        let (before, width) = (part(a), part(b - a).max(1));
        let after = (TRACK_PARTS as u16).saturating_sub(before + width);
        if before > 0 {
            line = line.push(Space::new(Length::FillPortion(before), Length::Fill));
        }
        line = line.push(container(Space::new(Length::Fill, Length::Fill)).width(Length::FillPortion(width)).height(Length::Fill).style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(fill(theme, paint))),
            border: borders::card(theme, states::RADIUS_SM),
            ..Default::default()
        }));
        if after > 0 {
            line = line.push(Space::new(Length::FillPortion(after), Length::Fill));
        }
    }
    column![
        row(TICKS.iter().enumerate().flat_map(|(i, t)| {
            let label: Element<'a, M> = text(*t).size(typography::micro()).color(theme.neutral_front()).into();
            if i == 0 { vec![label] } else { vec![Space::with_width(Length::Fill).into(), label] }
        }))
        .width(Length::Fill),
        container(line).width(Length::Fill).height(Length::Fixed(TRACK_HEIGHT)).style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.neutral_bg())),
            border: borders::card(theme, states::RADIUS_SM),
            ..Default::default()
        }),
    ]
    .spacing(spacing::SPACE_4)
    .width(Length::Fill)
    .into()
}

fn day_card<'a, M: Clone + 'a>(theme: Theme, d: DayCard<M>) -> Element<'a, M> {
    let mut head = row![text(d.title).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()), Space::with_width(Length::Fill), pill(theme, d.badge, d.tone)]
        .spacing(spacing::SPACE_8)
        .align_y(Alignment::Center);
    if let Some(on_edit) = d.on_edit {
        head = head.push(crate::frontend::components::list_page::tool_button(theme, "Edit", on_edit));
    }
    let clock = |label: &str, value: String| {
        column![labels::muted(theme, label.to_string(), typography::caption()), text(value).size(typography::label()).font(fonts::BOLD).color(theme.text_primary())]
            .width(Length::Fixed(CLOCK_WIDTH))
    };
    let mut body = column![head].spacing(spacing::SPACE_8);
    if !d.note.is_empty() {
        body = body.push(text(d.note).size(typography::caption()).color(theme.text_primary()));
    }
    body = body.push(
        row![clock("Clock-in", d.clock_in), track(theme, d.span, d.tone), clock("Clock-out", d.clock_out), clock("Duration", d.duration)]
            .spacing(spacing::SPACE_12)
            .align_y(Alignment::Center),
    );
    container(body)
        .padding(spacing::SPACE_12)
        .width(Length::Fill)
        .style(move |_: &IcedTheme| container::Style { border: borders::card(theme, states::RADIUS_LG), ..Default::default() })
        .into()
}

/// The editor on its dimmed scrim, at the top like `.edov`.
pub fn editor<'a, M: Clone + 'a>(c: EditorBox<'a, M>) -> Element<'a, M> {
    let theme = c.theme;
    let top = row![
        nav_button(theme, crate::frontend::components::icons::CHEVRON_LEFT, c.on_prev),
        nav_button(theme, crate::frontend::components::icons::CHEVRON_RIGHT, c.on_next),
        labels::muted(theme, c.position, typography::caption()),
        Space::with_width(Length::Fill),
        crate::frontend::components::list_page::tool_button(theme, "Close", c.on_close.clone()),
    ]
    .spacing(spacing::SPACE_10)
    .align_y(Alignment::Center);
    let meta = |label: &str, value: String| column![labels::muted(theme, label.to_string(), typography::caption()), text(value).size(typography::caption()).color(theme.text_primary())];
    let profile = row![
        employee_card::avatar(theme, c.tone, crate::frontend::components::badges::initials(&c.name), spacing::AVATAR_SIZE, typography::caption()),
        column![
            text(c.name).size(typography::emphasis()).font(fonts::BOLD).color(theme.text_primary()),
            row![meta("Role", c.role), meta("Employee ID", c.code), meta("Phone", c.phone)].spacing(spacing::SPACE_16),
        ]
        .spacing(spacing::SPACE_4),
        Space::with_width(Length::Fill),
        crate::frontend::components::list_page::tool_button(theme, "Preview", c.on_preview),
        crate::frontend::components::list_page::tool_button(theme, "Add Attendance", c.on_add),
    ]
    .spacing(spacing::SPACE_10)
    .align_y(Alignment::Center);
    let stats = row(c.stats.into_iter().map(|(k, v)| {
        container(column![labels::muted(theme, k, typography::caption()), text(v.to_string()).size(typography::emphasis()).font(fonts::BOLD).color(theme.text_primary())])
            .padding([spacing::SPACE_8, spacing::SPACE_12])
            .width(Length::Fill)
            .style(move |_: &IcedTheme| container::Style {
                background: Some(Background::Color(theme.neutral_bg())),
                border: borders::card(theme, states::RADIUS_LG),
                ..Default::default()
            })
            .into()
    }))
    .spacing(spacing::SPACE_10);
    let month = row![
        nav_button(theme, crate::frontend::components::icons::CHEVRON_LEFT, Some(c.on_month_prev)),
        text(c.month).size(typography::label()).font(fonts::BOLD).color(theme.text_primary()),
        nav_button(theme, crate::frontend::components::icons::CHEVRON_RIGHT, Some(c.on_month_next)),
        Space::with_width(Length::Fill),
        container(c.status_filter).width(Length::Fixed(spacing::SEARCH_WIDTH * 0.6)),
    ]
    .spacing(spacing::SPACE_10)
    .align_y(Alignment::Center);
    let mut days = column![].spacing(spacing::SPACE_10);
    if c.days.is_empty() {
        days = days.push(labels::muted(theme, "No records for this month and status.", typography::label()));
    }
    for d in c.days {
        days = days.push(day_card(theme, d));
    }
    let card = container(scrollable(column![top, profile, stats, month, days].spacing(spacing::SPACE_14).padding(spacing::SPACE_20)))
        .width(Length::Fixed(EDITOR_WIDTH))
        .style(move |_: &IcedTheme| container::Style {
            background: Some(Background::Color(theme.surface())),
            border: borders::card(theme, states::RADIUS_XL_CARD),
            shadow: crate::frontend::components::shadows::dialog(theme),
            ..Default::default()
        });
    crate::frontend::components::topbar::scrim(
        theme,
        card.into(),
        c.on_close,
        iced::alignment::Horizontal::Center,
        iced::alignment::Vertical::Top,
        iced::Padding::from(spacing::SPACE_24),
        true,
    )
}

