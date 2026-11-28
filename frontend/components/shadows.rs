//! Shadow presets from the artifact design: `--shd` (cards),
//! `--shadow-md` (menus), `--shadow-lg` (dialogs) and `--shadow-drawer`.

use iced::{Color, Shadow, Vector};

use crate::frontend::components::colors::Theme;

fn black(alpha: f32) -> Color {
    Color { a: alpha, ..Color::BLACK }
}

fn alpha(theme: Theme, light: f32, dark: f32) -> f32 {
    match theme {
        Theme::Light => light,
        Theme::Dark => dark,
    }
}

/// `--shd`: a card -- `0 1px 3px` at 10 % (dark) / `0 1px 2px` at 6 % (light).
pub fn card(theme: Theme) -> Shadow {
    Shadow {
        color: black(alpha(theme, 0.06, 0.10)),
        offset: Vector::new(0.0, 1.0),
        blur_radius: match theme {
            Theme::Light => 2.0,
            Theme::Dark => 3.0,
        },
    }
}

/// `--shadow-md`: `0 12px 32px` -- dropdown menus and popovers.
pub fn menu(theme: Theme) -> Shadow {
    Shadow {
        color: black(alpha(theme, 0.16, 0.45)),
        offset: Vector::new(0.0, 12.0),
        blur_radius: 32.0,
    }
}

/// `--shadow-lg`: `0 20px 50px` -- dialogs.
pub fn dialog(theme: Theme) -> Shadow {
    Shadow {
        color: black(alpha(theme, 0.22, 0.50)),
        offset: Vector::new(0.0, 20.0),
        blur_radius: 50.0,
    }
}

/// `--shadow-drawer`: `-10px 0 40px` -- the side drawer.
pub fn drawer(theme: Theme) -> Shadow {
    Shadow {
        color: black(alpha(theme, 0.14, 0.40)),
        offset: Vector::new(-10.0, 0.0),
        blur_radius: 40.0,
    }
}
