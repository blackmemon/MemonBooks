//! The artifact's brand marks: the "memonbooks" wordmark (`.brand .wm`,
//! 22 px high) and the collapsed mark (`.brand .mk`, 28 px high). Both are
//! drawn white and tinted to the surface's text colour.

use iced::widget::svg::{self, Svg};
use iced::{Color, Element, Length, Theme as IcedTheme};

use crate::frontend::components::spacing;

use crate::frontend::components::fonts::{MARK_SVG as MARK, WORDMARK_SVG as WORDMARK};

/// Wordmark aspect ratio: viewBox 694 x 86.
const WORDMARK_RATIO: f32 = 694.0 / 86.0;
/// Mark aspect ratio: viewBox 91 x 63.
const MARK_RATIO: f32 = 91.0 / 63.0;
const WORDMARK_HEIGHT: f32 = 22.0;
const MARK_HEIGHT: f32 = 28.0;

fn tinted<'a, M: 'a>(bytes: &'static [u8], height: f32, ratio: f32, color: Color) -> Element<'a, M> {
    let height = spacing::grown(height);
    Svg::new(svg::Handle::from_memory(bytes))
        .width(Length::Fixed(height * ratio))
        .height(Length::Fixed(height))
        .style(move |_: &IcedTheme, _| svg::Style { color: Some(color) })
        .into()
}

/// The full wordmark in `color`.
pub fn wordmark<'a, M: 'a>(color: Color) -> Element<'a, M> {
    tinted(WORDMARK, WORDMARK_HEIGHT, WORDMARK_RATIO, color)
}

/// The wordmark at a given height (the Top Nav bar's `.tlogo .brand`, which
/// the artifact renders at 58 px wide).
pub fn wordmark_sized<'a, M: 'a>(color: Color, height: f32) -> Element<'a, M> {
    tinted(WORDMARK, height, WORDMARK_RATIO, color)
}

/// The short mark, for a collapsed sidebar.
pub fn mark<'a, M: 'a>(color: Color) -> Element<'a, M> {
    tinted(MARK, MARK_HEIGHT, MARK_RATIO, color)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_marks_build() {
        let _: Element<'_, ()> = wordmark(Color::WHITE);
        let _: Element<'_, ()> = mark(Color::WHITE);
    }
}
