//! The paper of the template designer's preview (artifact `tplPreview`): a
//! white sheet at the page's real proportions with the logo, company lines,
//! title, party and meta block, item table, totals, terms, signature lines,
//! footer, watermark, QR code and barcode of one sample document.

use iced::widget::canvas::{self, Canvas};
use iced::widget::{column, container, row, stack, svg, text, Space};
use iced::{Alignment, Background, Color, Element, Length, Padding, Point, Radians, Rectangle, Renderer};

use crate::backend::reports::template_design::Preview;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{borders, fonts, spacing, states};

/// Widest the sheet is drawn.
const MAX_WIDTH: f32 = 560.0;
/// Pixels per millimetre never go above this (small sheets stay small).
const MAX_SCALE: f32 = 2.6;
/// Points to millimetres.
const PT_MM: f32 = 0.3528;

/// How the sheet looks.
pub struct Paper<'a> {
    pub preview: &'a Preview,
    /// `#rrggbb`; a bad value draws the default blue.
    pub accent: &'a str,
    pub font: &'a str,
    /// Left, Center or Right.
    pub align: &'a str,
    pub band: bool,
    pub logo: bool,
    pub logo_text: &'a str,
    /// The logo image (an SVG wrapping it) and its width over height.
    pub logo_image: Option<(&'a svg::Handle, f32)>,
    pub show_title: bool,
    pub page_mm: (f32, f32),
    /// Top, right, bottom, left.
    pub margins_mm: [f32; 4],
    pub font_pt: f32,
    pub thermal: bool,
}

fn accent_color(hex: &str) -> Color {
    let h = hex.trim_start_matches('#');
    if h.len() == 6 {
        if let Ok(n) = u32::from_str_radix(h, 16) {
            return Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8);
        }
    }
    Color::from_rgb8(0x1f, 0x4e, 0x8c)
}

const INK: Color = Color { r: 0.07, g: 0.07, b: 0.07, a: 1.0 };
const GREY: Color = Color { r: 0.4, g: 0.4, b: 0.4, a: 1.0 };
const ZEBRA: Color = Color { r: 0.95, g: 0.95, b: 0.95, a: 1.0 };

fn fill<'a, M: 'a>(width: Length, height: f32, color: Color) -> Element<'a, M> {
    container(Space::new(width, Length::Fixed(height)))
        .width(width)
        .style(move |_: &iced::Theme| container::Style { background: Some(Background::Color(color)), ..Default::default() })
        .into()
}

pub fn view<'a, M: 'a>(theme: Theme, p: Paper<'a>) -> Element<'a, M> {
    let (pw, ph) = p.page_mm;
    let scale = (spacing::grown(MAX_WIDTH) / pw.max(1.0)).min(MAX_SCALE);
    let accent = accent_color(p.accent);
    let [top, right, bottom, left] = p.margins_mm.map(|m| m.max(0.0) * scale);
    let size = (p.font_pt.max(5.0) * PT_MM * scale).max(4.0);
    let font = fonts::DEFAULT;
    let _ = p.font;
    let align = if p.thermal { "Center" } else { p.align };
    let (h_align, x_align) = match align {
        "Center" => (iced::alignment::Horizontal::Center, Alignment::Center),
        "Right" => (iced::alignment::Horizontal::Right, Alignment::End),
        _ => (iced::alignment::Horizontal::Left, Alignment::Start),
    };
    let plain = |s: String, px: f32| text(s).size(px).font(font).color(INK);
    let bold = |s: String, px: f32, c: Color| text(s).size(px).font(fonts::BOLD).color(c);
    let v = p.preview;

    let logo_box: Option<Element<'a, M>> = p.logo.then(|| -> Element<'a, M> {
        let side = 20.0 * scale;
        if let Some((handle, ratio)) = p.logo_image {
            let height = side;
            return svg(handle.clone()).width(Length::Fixed(height * ratio)).height(Length::Fixed(height)).into();
        }
        container(text(p.logo_text.chars().take(3).collect::<String>()).size(side * 0.42).font(fonts::BOLD).color(Color::WHITE))
            .width(Length::Fixed(side))
            .height(Length::Fixed(side))
            .center_x(Length::Fixed(side))
            .center_y(Length::Fixed(side))
            .style(move |_: &iced::Theme| container::Style { background: Some(Background::Color(accent)), ..Default::default() })
            .into()
    });
    let mut names = column![bold(v.company.clone(), size * 1.5, accent)].spacing(size * 0.2).width(Length::Fill).align_x(x_align);
    for line in &v.lines {
        names = names.push(plain(line.clone(), size * 0.9));
    }
    let title: Option<Element<'a, M>> = p.show_title.then(|| bold(v.title.to_uppercase(), size * 1.7, accent).into());
    let head: Element<'a, M> = if align == "Center" {
        let mut stack = column![].spacing(size * 0.3).width(Length::Fill).align_x(Alignment::Center);
        stack = stack.push_maybe(logo_box).push(names);
        stack.push_maybe(title).into()
    } else {
        let mut line = row![].spacing(size).align_y(Alignment::Center).width(Length::Fill);
        let left = align != "Right";
        if left {
            line = line.push_maybe(logo_box).push(names).push_maybe(title);
        } else {
            line = line.push_maybe(title).push(names).push_maybe(logo_box);
        }
        line.into()
    };
    let _ = h_align;
    let mut sheet = column![head].spacing(size * 0.5);
    if p.band {
        sheet = sheet.push(fill(Length::Fill, 2.0, accent));
    }
    let party: Element<'a, M> = match &v.party {
        Some((label, name)) => column![bold(label.to_uppercase(), size * 0.8, GREY), plain(name.clone(), size)].spacing(1.0).width(Length::Fill).into(),
        None => Space::with_width(Length::Fill).into(),
    };
    let mut keys = column![].spacing(1.0).align_x(Alignment::End);
    let mut values = column![].spacing(1.0).align_x(Alignment::End);
    for (k, val) in v.meta.iter().chain(v.custom.iter()) {
        keys = keys.push(text(k.clone()).size(size * 0.8).font(font).color(GREY));
        values = values.push(bold(val.clone(), size * 0.8, INK));
    }
    sheet = sheet.push(row![party, keys, values].spacing(size));

    // The item table: columns share the width by their heading and content.
    let columns = v.head.len();
    if columns > 0 {
        let weight = |i: usize| -> u16 {
            let longest = v.rows.iter().filter_map(|r| r.get(i)).map(|c| c.chars().count()).chain([v.head[i].0.chars().count()]).max().unwrap_or(3);
            (longest.clamp(3, 24)) as u16
        };
        let cell = |i: usize, s: String, color: Color, strong: bool| {
            let t = if strong { bold(s, size * 0.85, color) } else { text(s).size(size * 0.85).font(font).color(color) };
            container(t).width(Length::FillPortion(weight(i))).align_x(if v.head[i].1 { iced::alignment::Horizontal::Right } else { iced::alignment::Horizontal::Left })
        };
        let mut table = column![container(row((0..columns).map(|i| cell(i, v.head[i].0.clone(), Color::WHITE, true).into())).spacing(size * 0.3))
            .padding(size * 0.3)
            .width(Length::Fill)
            .style(move |_: &iced::Theme| container::Style { background: Some(Background::Color(accent)), ..Default::default() })];
        for (n, r) in v.rows.iter().enumerate() {
            let line = container(row((0..columns).map(|i| cell(i, r.get(i).cloned().unwrap_or_default(), INK, false).into())).spacing(size * 0.3))
                .padding(size * 0.3)
                .width(Length::Fill)
                .style(move |_: &iced::Theme| container::Style { background: (n % 2 == 1).then_some(Background::Color(ZEBRA)), ..Default::default() });
            table = table.push(line);
        }
        sheet = sheet.push(table);
    }
    let mut totals = column![].spacing(1.0).align_x(Alignment::End).width(Length::Fill);
    for (k, val, strong) in &v.totals {
        let line = if *strong { bold(format!("{k}: {val}"), size, INK) } else { plain(format!("{k}: {val}"), size) };
        totals = totals.push(line);
    }
    sheet = sheet.push(totals);
    if !v.tax_note.trim().is_empty() {
        sheet = sheet.push(plain(v.tax_note.clone(), size * 0.85));
    }
    if !v.terms.is_empty() {
        let mut terms = column![bold(v.terms_heading.clone(), size * 0.9, accent)].spacing(1.0);
        for line in &v.terms {
            terms = terms.push(plain(line.clone(), size * 0.85));
        }
        sheet = sheet.push(terms);
    }
    if !v.qr.is_empty() || !v.bars.is_empty() {
        let mut codes = row![].spacing(size).align_y(Alignment::End);
        if !v.qr.is_empty() {
            let module = (size * 0.3).max(1.5);
            let mut qr = column![];
            for r in &v.qr {
                qr = qr.push(row(r.iter().map(|on| fill(Length::Fixed(module), module, if *on { INK } else { Color::WHITE }))));
            }
            codes = codes.push(qr);
        }
        if !v.bars.is_empty() {
            let unit = (size * 0.12).max(0.6);
            let mut bars = row![];
            let mut at = 0;
            for (start, w) in &v.bars {
                if *start > at {
                    bars = bars.push(fill(Length::Fixed((*start - at) as f32 * unit), size * 2.0, Color::WHITE));
                }
                bars = bars.push(fill(Length::Fixed(*w as f32 * unit), size * 2.0, INK));
                at = start + w;
            }
            codes = codes.push(column![bars, plain(v.number.clone(), size * 0.8)].spacing(1.0));
        }
        sheet = sheet.push(codes);
    }
    if let Some((left_label, right_label)) = &v.signatures {
        sheet = sheet.push(
            row![
                column![fill(Length::Fixed(size * 8.0), 1.0, INK), plain(left_label.clone(), size * 0.8)].spacing(2.0),
                Space::with_width(Length::Fill),
                column![fill(Length::Fixed(size * 8.0), 1.0, INK), plain(right_label.clone(), size * 0.8)].spacing(2.0).align_x(Alignment::End),
            ]
            .padding(Padding { top: size * 2.0, ..Padding::ZERO }),
        );
    }
    if !v.footer.trim().is_empty() {
        sheet = sheet.push(container(plain(v.footer.clone(), size * 0.85)).width(Length::Fill).align_x(iced::alignment::Horizontal::Center));
    }
    let height = if p.thermal { Length::Shrink } else { Length::Fixed(ph * scale) };
    let mut layers = stack![container(sheet).width(Length::Fill).height(Length::Fill)];
    if !v.watermark.is_empty() {
        let font_px = pw.min(ph) * scale * WATERMARK_SCALE;
        layers = layers.push(Canvas::new(Watermark { word: v.watermark.clone(), size: font_px }).width(Length::Fill).height(Length::Fill));
    }
    let paper = container(layers)
        .padding(Padding { top, right, bottom, left })
        .width(Length::Fixed(pw * scale))
        .height(height)
        .clip(true)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(Color::WHITE)),
            border: borders::card(theme, states::RADIUS_MD),
            ..Default::default()
        });
    // The tray the artifact seats the page in (`--bg` with padding and a border).
    container(container(paper).width(Length::Fill).center_x(Length::Fill))
        .padding(spacing::card_pad())
        .width(Length::Fill)
        .style(move |_: &iced::Theme| container::Style {
            background: Some(Background::Color(theme.page_bg())),
            border: borders::card(theme, states::RADIUS_MD),
            ..Default::default()
        })
        .into()
}

/// The watermark's font size is this part of the page's shorter side (`.dtwm`).
const WATERMARK_SCALE: f32 = 0.22;
/// `rotate(-35deg)`.
const WATERMARK_TILT: f32 = -35.0 * std::f32::consts::PI / 180.0;
/// `.dtwm` opacity.
const WATERMARK_OPACITY: f32 = 0.1;
/// `.dtwm` sits at 46 % of the sheet's height.
const WATERMARK_TOP: f32 = 0.46;

/// The diagonal word across the sheet.
struct Watermark {
    word: String,
    size: f32,
}

impl<M> canvas::Program<M> for Watermark {
    type State = ();

    fn draw(&self, _state: &(), renderer: &Renderer, _theme: &iced::Theme, bounds: Rectangle, _cursor: iced::mouse::Cursor) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        frame.translate(iced::Vector::new(bounds.width / 2.0, bounds.height * WATERMARK_TOP));
        frame.rotate(Radians(WATERMARK_TILT));
        frame.fill_text(canvas::Text {
            content: self.word.clone(),
            position: Point::ORIGIN,
            color: Color { a: WATERMARK_OPACITY, ..Color::BLACK },
            size: self.size.into(),
            font: fonts::BOLD,
            horizontal_alignment: iced::alignment::Horizontal::Center,
            vertical_alignment: iced::alignment::Vertical::Center,
            ..canvas::Text::default()
        });
        vec![frame.into_geometry()]
    }
}
