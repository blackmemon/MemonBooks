//! The artifact's appearance options: accent colour (`ACC`), density
//! (`dens-c` / `dens-s`) and sidebar layout. Process-global like
//! [`super::font_scale`], so every token getter reads the current choice
//! without a `Ctx`; `main.rs` mirrors the persisted choice here at start-up
//! and whenever Settings changes it.

use std::sync::atomic::{AtomicU8, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    #[default]
    Graphite,
    Blue,
    Violet,
    Rose,
    Orange,
    Slate,
}

pub const ACCENTS: [Accent; 6] = [
    Accent::Graphite,
    Accent::Blue,
    Accent::Violet,
    Accent::Rose,
    Accent::Orange,
    Accent::Slate,
];

impl Accent {
    pub fn label(self) -> &'static str {
        match self {
            Accent::Graphite => "Graphite",
            Accent::Blue => "Blue",
            Accent::Violet => "Violet",
            Accent::Rose => "Rose",
            Accent::Orange => "Orange",
            Accent::Slate => "Slate",
        }
    }

    /// The artifact's OKLCH hue (`ACC`); `None` for graphite, which keeps
    /// the default grey `--pri-default`.
    pub fn hue(self) -> Option<f32> {
        match self {
            Accent::Graphite => None,
            Accent::Blue => Some(250.0),
            Accent::Violet => Some(295.0),
            Accent::Rose => Some(12.0),
            Accent::Orange => Some(55.0),
            Accent::Slate => Some(255.0),
        }
    }

    /// OKLCH chroma: slate is nearly grey, the rest are `0.19`.
    pub fn chroma(self) -> f32 {
        if self == Accent::Slate {
            0.04
        } else {
            0.19
        }
    }

    fn index(self) -> u8 {
        ACCENTS.iter().position(|a| *a == self).unwrap_or(0) as u8
    }

    fn from_index(index: u8) -> Self {
        ACCENTS.get(index as usize).copied().unwrap_or_default()
    }

    pub fn key(self) -> &'static str {
        match self {
            Accent::Graphite => "graphite",
            Accent::Blue => "blue",
            Accent::Violet => "violet",
            Accent::Rose => "rose",
            Accent::Orange => "orange",
            Accent::Slate => "slate",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        ACCENTS.iter().copied().find(|a| a.key() == value)
    }
}

/// `dens-c` / default / `dens-s`: sets `--pad` and `--rowh`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Density {
    Compact,
    #[default]
    Default,
    Spacious,
}

pub const DENSITIES: [Density; 3] = [Density::Compact, Density::Default, Density::Spacious];

impl Density {
    pub fn label(self) -> &'static str {
        match self {
            Density::Compact => "Compact",
            Density::Default => "Default",
            Density::Spacious => "Spacious",
        }
    }

    /// `--pad`: card padding.
    pub fn pad(self) -> f32 {
        match self {
            Density::Compact => 14.0,
            Density::Default => 20.0,
            Density::Spacious => 26.0,
        }
    }

    /// `--rowh`: table row height.
    pub fn row_height(self) -> f32 {
        match self {
            Density::Compact => 50.0,
            Density::Default => 65.0,
            Density::Spacious => 76.0,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Density::Compact => "compact",
            Density::Default => "default",
            Density::Spacious => "spacious",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        DENSITIES.iter().copied().find(|d| d.key() == value)
    }
}

/// The six layouts of the artifact (`lay-*`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Default,
    /// `lay-compact`: an 88 px rail with the label under each icon.
    Compact,
    /// `lay-mini`: a 68 px icon-only rail.
    Mini,
    /// `lay-float`: the full sidebar as a rounded card with a margin and shadow.
    Floating,
    /// `lay-top`: no sidebar; the groups are menus in the top bar.
    TopNav,
    /// `lay-hyb`: a mini rail plus the groups in the top bar.
    Hybrid,
}

pub const LAYOUTS: [Layout; 6] = [
    Layout::Default,
    Layout::Compact,
    Layout::Mini,
    Layout::Floating,
    Layout::TopNav,
    Layout::Hybrid,
];

impl Layout {
    pub fn label(self) -> &'static str {
        match self {
            Layout::Default => "Default",
            Layout::Compact => "Compact",
            Layout::Mini => "Mini",
            Layout::Floating => "Floating",
            Layout::TopNav => "Top Nav",
            Layout::Hybrid => "Hybrid",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Layout::Default => "default",
            Layout::Compact => "compact",
            Layout::Mini => "mini",
            Layout::Floating => "float",
            Layout::TopNav => "top",
            Layout::Hybrid => "hyb",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        LAYOUTS.iter().copied().find(|l| l.key() == value)
    }

    /// Whether the groups are shown as menus in the top bar.
    pub fn has_top_nav(self) -> bool {
        matches!(self, Layout::TopNav | Layout::Hybrid)
    }

    /// Whether there is a sidebar at all.
    pub fn has_sidebar(self) -> bool {
        self != Layout::TopNav
    }
}

/// Everything the Settings page can change about how the app looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Appearance {
    pub accent: Accent,
    pub density: Density,
    pub layout: Layout,
}

static ACCENT: AtomicU8 = AtomicU8::new(0);
static DENSITY: AtomicU8 = AtomicU8::new(1);
static LAYOUT: AtomicU8 = AtomicU8::new(0);

pub fn set(appearance: Appearance) {
    ACCENT.store(appearance.accent.index(), Ordering::Relaxed);
    DENSITY.store(
        DENSITIES
            .iter()
            .position(|d| *d == appearance.density)
            .unwrap_or(1) as u8,
        Ordering::Relaxed,
    );
    LAYOUT.store(
        LAYOUTS
            .iter()
            .position(|l| *l == appearance.layout)
            .unwrap_or(0) as u8,
        Ordering::Relaxed,
    );
}

pub fn accent() -> Accent {
    Accent::from_index(ACCENT.load(Ordering::Relaxed))
}

pub fn density() -> Density {
    DENSITIES
        .get(DENSITY.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or_default()
}

pub fn layout() -> Layout {
    LAYOUTS
        .get(LAYOUT.load(Ordering::Relaxed) as usize)
        .copied()
        .unwrap_or_default()
}

/// The accent as an sRGB colour: OKLCH lightness 0.65 on dark and 0.46 on
/// light (the artifact's `oklch2hex(light ? .46 : .65, c, h)`).
pub fn oklch_to_srgb(lightness: f32, chroma: f32, hue_degrees: f32) -> [f32; 3] {
    let h = hue_degrees.to_radians();
    let (a, b) = (chroma * h.cos(), chroma * h.sin());
    let l_ = lightness + 0.396_337_78 * a + 0.215_803_76 * b;
    let m_ = lightness - 0.105_561_346 * a - 0.063_854_17 * b;
    let s_ = lightness - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (l_ * l_ * l_, m_ * m_ * m_, s_ * s_ * s_);
    let linear = [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ];
    linear.map(|c| {
        let c = c.clamp(0.0, 1.0);
        if c <= 0.003_130_8 {
            12.92 * c
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        }
    })
}

/// `appearance_preference.txt`: `accent,density,layout` on one line.
pub mod preference {
    use super::*;
    use std::path::Path;

    pub fn load(path: &Path) -> Option<Appearance> {
        let text = std::fs::read_to_string(path).ok()?;
        let mut parts = text.trim().split(',');
        Some(Appearance {
            accent: Accent::parse(parts.next()?)?,
            density: Density::parse(parts.next()?)?,
            layout: Layout::parse(parts.next()?)?,
        })
    }

    pub fn save(path: &Path, appearance: Appearance) -> std::io::Result<()> {
        std::fs::write(
            path,
            format!(
                "{},{},{}",
                appearance.accent.key(),
                appearance.density.key(),
                appearance.layout.key()
            ),
        )
    }
}

/// The process-global appearance is shared by every test that reads a
/// colour or a size, so tests that change it hold this lock and restore it.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_graphite_default_density_and_the_full_sidebar() {
        let _guard = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        set(Appearance::default());
        assert_eq!(accent(), Accent::Graphite);
        assert_eq!(density(), Density::Default);
        assert_eq!(layout(), Layout::Default);
    }

    #[test]
    fn density_sets_the_artifact_pad_and_row_height() {
        assert_eq!((Density::Compact.pad(), Density::Compact.row_height()), (14.0, 50.0));
        assert_eq!((Density::Default.pad(), Density::Default.row_height()), (20.0, 65.0));
        assert_eq!((Density::Spacious.pad(), Density::Spacious.row_height()), (26.0, 76.0));
    }

    #[test]
    fn oklch_blue_is_a_saturated_blue() {
        let [r, g, b] = oklch_to_srgb(0.65, 0.19, 250.0);
        assert!(b > r && b > g, "{r} {g} {b}");
        assert!(b > 0.6);
    }

    #[test]
    fn slate_is_nearly_grey_and_rose_is_red() {
        let [r, g, b] = oklch_to_srgb(0.65, 0.04, 255.0);
        assert!((r - g).abs() < 0.12 && (g - b).abs() < 0.12);
        let [r, g, _] = oklch_to_srgb(0.65, 0.19, 12.0);
        assert!(r > g);
    }

    #[test]
    fn the_six_layouts_have_the_artifact_keys_and_round_trip() {
        let keys: Vec<&str> = LAYOUTS.iter().map(|l| l.key()).collect();
        assert_eq!(keys, vec!["default", "compact", "mini", "float", "top", "hyb"]);
        for layout in LAYOUTS {
            assert_eq!(Layout::parse(layout.key()), Some(layout));
        }
        assert!(Layout::TopNav.has_top_nav() && Layout::Hybrid.has_top_nav());
        assert!(!Layout::TopNav.has_sidebar() && Layout::Hybrid.has_sidebar());
        assert!(!Layout::Default.has_top_nav());
    }

    #[test]
    fn the_preference_round_trips_and_rejects_garbage() {
        let path = std::env::temp_dir().join("memonbooks_appearance_test");
        let value = Appearance {
            accent: Accent::Violet,
            density: Density::Spacious,
            layout: Layout::Mini,
        };
        preference::save(&path, value).unwrap();
        assert_eq!(preference::load(&path), Some(value));
        std::fs::write(&path, "nonsense").unwrap();
        assert_eq!(preference::load(&path), None);
        let _ = std::fs::remove_file(&path);
    }
}
