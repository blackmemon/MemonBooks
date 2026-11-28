//! A small PDF writer for documents and statements: plain monospaced text,
//! A4 pages, standard Courier font (no embedded font, so no Urdu script --
//! payslips and statements use Latin text, as the guide's known limits say).

use crate::backend::reports::logo::{Logo, LogoData};

const LINES_PER_PAGE: usize = 56;
const MAX_COLUMNS: usize = 92;

fn escape(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\\' => "\\\\".to_string(),
            '(' => "\\(".to_string(),
            ')' => "\\)".to_string(),
            c if c.is_ascii() && !c.is_control() => c.to_string(),
            _ => "?".to_string(),
        })
        .collect()
}

/// Splits `lines` into pages, wrapping lines longer than a page is wide.
fn paginate_with(lines: &[String], per_page: usize, columns: usize) -> Vec<Vec<String>> {
    let mut wrapped: Vec<String> = Vec::new();
    for line in lines {
        let chars: Vec<char> = line.chars().collect();
        if chars.is_empty() {
            wrapped.push(String::new());
        }
        for chunk in chars.chunks(columns) {
            wrapped.push(chunk.iter().collect());
        }
    }
    let mut pages: Vec<Vec<String>> = wrapped.chunks(per_page).map(<[String]>::to_vec).collect();
    if pages.is_empty() {
        pages.push(Vec::new());
    }
    pages
}

/// A filled rectangle on the first page, in points from the bottom left
/// (used for QR modules and barcode bars).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// Page size in points and an optional diagonal watermark word.
#[derive(Debug, Clone, PartialEq)]
pub struct PageSpec {
    pub width: f32,
    pub height: f32,
    pub watermark: Option<String>,
    /// Margins in points: top, right, bottom, left.
    pub margins: [f32; 4],
    /// Text size in points.
    pub font_size: f32,
    /// The template's logo, drawn at the top left of the first page.
    pub logo: Option<Logo>,
}

/// Points in a millimetre.
pub const MM: f32 = 72.0 / 25.4;

/// The default margins (40 pt left and right, 42 pt top, 38 pt bottom) and text size.
pub const DEFAULT_MARGINS: [f32; 4] = [42.0, 40.0, 38.0, 40.0];
pub const DEFAULT_FONT_SIZE: f32 = 9.0;

impl PageSpec {
    /// `A3`, `A4`, `A5`, `Letter`, `Thermal` or `Thermal 80mm` (80 mm wide)
    /// and `Thermal 58mm`, whose height follows the content, in portrait or
    /// landscape.
    pub fn named(size: &str, landscape: bool, content_lines: usize) -> Self {
        let tall = (content_lines as f32 * 13.0 + 120.0).max(200.0);
        let (w, h) = match size {
            "A3" => (842.0, 1191.0),
            "A5" => (420.0, 595.0),
            "Letter" => (612.0, 792.0),
            "Thermal" | "Thermal 80mm" => (226.0, tall),
            "Thermal 58mm" => (164.0, tall),
            _ => (595.0, 842.0),
        };
        let (width, height) = if landscape && !size.starts_with("Thermal") { (h, w) } else { (w, h) };
        Self { width, height, watermark: None, margins: DEFAULT_MARGINS, font_size: DEFAULT_FONT_SIZE, logo: None }
    }

    /// The page's width and height in millimetres, as the designer shows them.
    pub fn size_mm(&self) -> (f32, f32) {
        (self.width / MM, self.height / MM)
    }
}

/// Builds a PDF whose first line is `title` (set apart by a blank line).
pub fn text_pdf(title: &str, lines: &[String]) -> Vec<u8> {
    let spec = PageSpec::named("A4", false, 0);
    document_pdf(title, lines, &[], &spec)
}

/// Like [`text_pdf`] with a page size, filled rectangles on the first page
/// and an optional watermark on every page.
pub fn document_pdf(title: &str, lines: &[String], rects: &[Rect], spec: &PageSpec) -> Vec<u8> {
    let mut all = vec![title.to_string(), String::new()];
    all.extend_from_slice(lines);
    let [m_top, m_right, m_bottom, m_left] = spec.margins;
    let leading = (spec.font_size * 13.0 / DEFAULT_FONT_SIZE).max(6.0);
    // The logo sits above the text: its box is at most 36 pt high and a
    // third of the printable width wide.
    let logo_box = spec.logo.as_ref().map(|l| {
        let ratio = l.width.max(1) as f32 / l.height.max(1) as f32;
        let height = 36.0_f32.min((spec.width - m_left - m_right) / 3.0 / ratio);
        (height * ratio, height)
    });
    let m_top_text = m_top + logo_box.map_or(0.0, |(_, h)| h + 8.0);
    let per_page = (((spec.height - m_top_text - m_bottom) / leading).floor() as usize).clamp(3, LINES_PER_PAGE * 4);
    let columns = (((spec.width - m_left - m_right) / (spec.font_size * 0.6)).floor() as usize).clamp(10, MAX_COLUMNS * 3);
    let pages = paginate_with(&all, per_page, columns);

    let mut objects: Vec<String> = Vec::new();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objects.push(String::new()); // pages, filled below
    objects.push("<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>".into());
    if let Some(logo) = &spec.logo {
        // Hex-encoded so the file stays plain text.
        let (colour, filter, bytes): (&str, &str, &[u8]) = match &logo.data {
            LogoData::Jpeg { bytes, components } => (if *components == 1 { "/DeviceGray" } else { "/DeviceRGB" }, "[/ASCIIHexDecode /DCTDecode]", bytes),
            LogoData::Rgb(rgb) => ("/DeviceRGB", "/ASCIIHexDecode", rgb),
        };
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect::<String>() + ">";
        objects.push(format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace {colour} /BitsPerComponent 8 /Filter {filter} /Length {} >>\nstream\n{hex}\nendstream",
            logo.width,
            logo.height,
            hex.len()
        ));
    }
    let xobjects = if spec.logo.is_some() { " /XObject << /Im1 4 0 R >>" } else { "" };
    let mut kids = Vec::new();
    for (page_index, page) in pages.iter().enumerate() {
        let body: String = page
            .iter()
            .map(|l| format!("({}) Tj T*", escape(l)))
            .collect::<Vec<_>>()
            .join(" ");
        let top = spec.height - m_top_text;
        let mut graphics = String::new();
        if let Some(word) = &spec.watermark {
            graphics.push_str(&format!(
                "q 0.88 g BT /F1 64 Tf 0.7071 0.7071 -0.7071 0.7071 {:.1} {:.1} Tm ({}) Tj ET Q ",
                spec.width * 0.18,
                spec.height * 0.32,
                escape(word)
            ));
        }
        if let (0, Some((w, h))) = (page_index, logo_box) {
            graphics.push_str(&format!("q {w:.1} 0 0 {h:.1} {m_left:.1} {:.1} cm /Im1 Do Q ", spec.height - m_top - h));
        }
        if page_index == 0 {
            for r in rects {
                graphics.push_str(&format!("{:.2} {:.2} {:.2} {:.2} re f ", r.x, r.y, r.w, r.h));
            }
        }
        let stream = format!("{graphics}BT /F1 {size:.1} Tf {m_left:.0} {top:.0} Td {leading:.1} TL {body} ET", size = spec.font_size);
        objects.push(format!("<< /Length {} >>\nstream\n{stream}\nendstream", stream.len()));
        let content = objects.len();
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.0} {:.0}] /Resources << /Font << /F1 3 0 R >>{xobjects} >> /Contents {content} 0 R >>",
            spec.width, spec.height
        ));
        kids.push(format!("{} 0 R", objects.len()));
    }
    objects[1] = format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), pages.len());

    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.push_str(&format!("{} 0 obj\n{object}\nendobj\n", i + 1));
    }
    let xref = out.len();
    out.push_str(&format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1));
    for offset in offsets {
        out.push_str(&format!("{offset:010} 00000 n \n"));
    }
    out.push_str(&format!(
        "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF",
        objects.len() + 1
    ));
    out.into_bytes()
}

/// Lays a table out as monospaced lines: columns padded to their widest cell.
pub fn table_lines(columns: &[&str], rows: &[Vec<String>], totals: Option<&Vec<String>>) -> Vec<String> {
    let mut widths: Vec<usize> = columns.iter().map(|c| c.chars().count()).collect();
    for row in rows.iter().chain(totals) {
        for (i, cell) in row.iter().enumerate() {
            if let Some(w) = widths.get_mut(i) {
                *w = (*w).max(cell.chars().count());
            }
        }
    }
    let format_row = |cells: &[String]| {
        cells
            .iter()
            .enumerate()
            .map(|(i, c)| format!("{c:<width$}", width = widths.get(i).copied().unwrap_or(0)))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_string()
    };
    let header: Vec<String> = columns.iter().map(|c| c.to_string()).collect();
    let mut lines = vec![format_row(&header)];
    lines.push("-".repeat(lines[0].chars().count()));
    lines.extend(rows.iter().map(|r| format_row(r)));
    if let Some(totals) = totals {
        lines.push("-".repeat(lines[0].chars().count()));
        lines.push(format_row(totals));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8]) -> String {
        String::from_utf8_lossy(bytes).into_owned()
    }

    #[test]
    fn the_file_is_a_pdf_with_a_title_and_an_end_marker() {
        let pdf = text(&text_pdf("Payslip", &["Net pay 74,000".to_string()]));
        assert!(pdf.starts_with("%PDF-1.4"));
        assert!(pdf.ends_with("%%EOF"));
        assert!(pdf.contains("(Payslip) Tj"));
        assert!(pdf.contains("(Net pay 74,000) Tj"));
    }

    #[test]
    fn parentheses_backslashes_and_non_ascii_are_escaped() {
        let pdf = text(&text_pdf("T", &["a (b) \\ ü".to_string()]));
        assert!(pdf.contains("(a \\(b\\) \\\\ ?) Tj"));
    }

    #[test]
    fn long_documents_continue_on_more_pages_and_long_lines_wrap() {
        let lines: Vec<String> = (0..130).map(|i| format!("line {i}")).collect();
        let pdf = text(&text_pdf("Long", &lines));
        assert!(pdf.contains("/Count 3"));
        let wide = text(&text_pdf("W", &["x".repeat(200)]));
        assert!(wide.contains(&format!("({}) Tj", "x".repeat(95))));
    }

    #[test]
    fn every_cross_reference_offset_points_at_its_object() {
        let pdf = text_pdf("Offsets", &["one".to_string(), "two".to_string()]);
        let s = text(&pdf);
        let table = s.split("xref\n").nth(1).unwrap();
        let entries: Vec<&str> = table.lines().skip(2).take_while(|l| l.ends_with(" n ")).collect();
        assert!(!entries.is_empty());
        for (i, entry) in entries.iter().enumerate() {
            let offset: usize = entry[..10].parse().unwrap();
            assert!(s[offset..].starts_with(&format!("{} 0 obj", i + 1)), "object {}", i + 1);
        }
        let start: usize = s.split("startxref\n").nth(1).unwrap().lines().next().unwrap().parse().unwrap();
        assert!(s[start..].starts_with("xref"));
    }

    #[test]
    fn a_table_is_padded_to_its_widest_cell_with_a_totals_line() {
        let rows = vec![vec!["Hira".to_string(), "10".to_string()], vec!["Imran Qureshi".to_string(), "5".to_string()]];
        let lines = table_lines(&["Name", "Qty"], &rows, Some(&vec!["Total".to_string(), "15".to_string()]));
        assert_eq!(lines[0], "Name           Qty");
        assert!(lines[2].starts_with("Hira           10"));
        assert!(lines.last().unwrap().starts_with("Total          15"));
        assert_eq!(lines[1].len(), lines[0].len());
    }

    #[test]
    fn rectangles_a_page_size_and_a_watermark_are_written() {
        let spec = PageSpec { watermark: Some("DRAFT".into()), ..PageSpec::named("A5", true, 10) };
        assert_eq!((spec.width, spec.height), (595.0, 420.0), "A5 landscape");
        let pdf = text(&document_pdf("T", &["x".to_string()], &[Rect { x: 10.0, y: 20.0, w: 3.0, h: 4.0 }], &spec));
        assert!(pdf.contains("10.00 20.00 3.00 4.00 re f"));
        assert!(pdf.contains("[0 0 595 420]"));
        assert!(pdf.contains("(DRAFT) Tj"));
    }

    #[test]
    fn a_thermal_page_is_narrow_and_as_tall_as_its_content() {
        let short = PageSpec::named("Thermal", false, 5);
        let long = PageSpec::named("Thermal", false, 100);
        assert_eq!(short.width, 226.0);
        assert!(long.height > short.height);
        assert_eq!(PageSpec::named("Thermal", true, 5).width, 226.0, "never landscape");
    }
}
