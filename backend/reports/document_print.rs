//! Printing a document as a PDF with its template: header and footer text, a
//! QR code and a Code 39 barcode of the document number, a watermark (Draft,
//! Paid or Overdue) and the page size. The eight template types are the
//! guide's: Invoice, Quotation, Purchase Order, Delivery Challan, Receipt,
//! Payment Voucher, Credit Note and Debit Note.

use chrono::NaiveDate;
use qrcode::{Color, QrCode};

use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::master_lists::MasterRecord;
use crate::backend::reports::barcode;
use crate::backend::reports::logo::Logo;
use crate::backend::reports::pdf::{self, PageSpec, Rect};
use crate::backend::transactions::documents::{calculated, parse_date, Document, Kind};
use crate::database::database::{Database, Migration};

/// The template type a record kind prints with. Sale Orders, Goods Receipts,
/// Purchase Invoices and Journal Vouchers have none (the guide's known limit).
pub fn template_type(kind: Kind) -> Option<&'static str> {
    Some(match kind {
        Kind::SaleInvoice => "Invoice",
        Kind::Quotation => "Quotation",
        Kind::PurchaseOrder => "Purchase Order",
        Kind::DeliveryChallan => "Delivery Challan",
        Kind::CashReceipt | Kind::BankReceipt => "Receipt",
        Kind::CashPayment | Kind::BankPayment => "Payment Voucher",
        Kind::SaleReturn => "Credit Note",
        Kind::PurchaseReturn => "Debit Note",
        _ => return None,
    })
}

#[derive(Debug, Clone, PartialEq)]
pub struct PrintOptions {
    pub header: String,
    pub footer: String,
    pub qr: bool,
    pub barcode: bool,
    /// "None", "Draft", "Paid" or "Overdue".
    pub watermark: String,
    pub size: String,
    pub landscape: bool,
    /// Top, right, bottom and left margins in millimetres.
    pub margins_mm: [f32; 4],
    /// Text size in points.
    pub font_size: f32,
    /// How many copies are printed (each marked Copy 1, Copy 2 ...).
    pub copies: usize,
    /// Width and height in millimetres of a "Custom" page size.
    pub custom_mm: [f32; 2],
    /// The text of a "Custom" watermark.
    pub watermark_text: String,
    /// Terms and conditions, printed above the footer.
    pub terms: String,
    /// The two signature labels, when signature lines are on.
    pub signatures: Option<(String, String)>,
    /// Extra lines under the header (the template's custom fields, merged).
    pub extra_lines: Vec<String>,
    /// The template's logo image, printed at the top left.
    pub logo: Option<Logo>,
}

impl PrintOptions {
    /// The paper's width and height in millimetres (a "Custom" size from
    /// `custom_mm`, landscape when asked, thermal always portrait).
    pub fn page_mm(&self) -> (f32, f32) {
        if self.size == "Custom" {
            let (w, h) = (self.custom_mm[0].max(40.0), self.custom_mm[1].max(40.0));
            return if self.landscape == (w < h) { (h, w) } else { (w, h) };
        }
        let (w, h) = PageSpec::named(&self.size, self.landscape, 40).size_mm();
        (w.round(), h.round())
    }

    /// The PDF page for `content_lines` lines.
    pub fn page_spec(&self, content_lines: usize) -> PageSpec {
        let mut spec = PageSpec::named(&self.size, self.landscape, content_lines);
        if self.size == "Custom" {
            let (w, h) = self.page_mm();
            spec.width = w * pdf::MM;
            spec.height = h * pdf::MM;
        }
        spec.logo = self.logo.clone();
        spec
    }
}

/// The designer's defaults, in millimetres: the margins the PDF always had.
pub const DEFAULT_MARGINS_MM: [f32; 4] = [15.0, 14.0, 13.0, 14.0];

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            header: String::new(),
            footer: String::new(),
            qr: true,
            barcode: true,
            watermark: "Draft".into(),
            size: "A4".into(),
            landscape: false,
            margins_mm: DEFAULT_MARGINS_MM,
            font_size: pdf::DEFAULT_FONT_SIZE,
            copies: 1,
            custom_mm: [210.0, 297.0],
            watermark_text: String::new(),
            terms: String::new(),
            signatures: None,
            extra_lines: Vec::new(),
            logo: None,
        }
    }
}

/// The page setup the Print & PDF designer keeps for one template: margins
/// in millimetres, text size and copies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    pub margins_mm: [f32; 4],
    pub font_size: f32,
    pub copies: usize,
}

impl Default for PageSetup {
    fn default() -> Self {
        Self { margins_mm: DEFAULT_MARGINS_MM, font_size: pdf::DEFAULT_FONT_SIZE, copies: 1 }
    }
}

impl PrintOptions {
    pub fn with_setup(mut self, setup: PageSetup) -> Self {
        self.margins_mm = setup.margins_mm;
        self.font_size = setup.font_size;
        self.copies = setup.copies;
        self
    }
}

pub const SETUP_MIGRATIONS: &[Migration] = &[Migration {
    version: 2211,
    name: "template_page_setups",
    sql: "CREATE TABLE template_page_setups (
        template_id INTEGER PRIMARY KEY,
        margin_top REAL NOT NULL, margin_right REAL NOT NULL, margin_bottom REAL NOT NULL, margin_left REAL NOT NULL,
        font_size REAL NOT NULL, copies INTEGER NOT NULL
    );",
}];

/// The saved page setup of a template record (the defaults when none).
pub fn page_setup(db: &Database, template_id: i64) -> PageSetup {
    db.with_connection(|c| {
        Ok(c.query_row(
            "SELECT margin_top, margin_right, margin_bottom, margin_left, font_size, copies FROM template_page_setups WHERE template_id = ?1",
            [template_id],
            |r| {
                Ok(PageSetup {
                    margins_mm: [r.get::<_, f64>(0)? as f32, r.get::<_, f64>(1)? as f32, r.get::<_, f64>(2)? as f32, r.get::<_, f64>(3)? as f32],
                    font_size: r.get::<_, f64>(4)? as f32,
                    copies: r.get::<_, i64>(5)?.max(1) as usize,
                })
            },
        )
        .ok())
    })
    .ok()
    .flatten()
    .unwrap_or_default()
}

/// Saves a template's page setup after the designer's checks.
pub fn save_page_setup(db: &Database, template_id: i64, size: &str, landscape: bool, setup: PageSetup) -> AppResult<()> {
    let options = PrintOptions { size: size.to_string(), landscape, ..PrintOptions::default() }.with_setup(setup);
    let problems = page_problems(&options);
    if !problems.is_empty() {
        return Err(AppError::Validation(problems.join("\n")));
    }
    let [top, right, bottom, left] = setup.margins_mm.map(f64::from);
    db.with_connection(|c| {
        c.execute(
            "INSERT INTO template_page_setups (template_id, margin_top, margin_right, margin_bottom, margin_left, font_size, copies)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
             ON CONFLICT(template_id) DO UPDATE SET margin_top=excluded.margin_top, margin_right=excluded.margin_right,
               margin_bottom=excluded.margin_bottom, margin_left=excluded.margin_left, font_size=excluded.font_size, copies=excluded.copies",
            rusqlite::params![template_id, top, right, bottom, left, f64::from(setup.font_size), setup.copies as i64],
        )?;
        Ok(())
    })
}

/// The checks the designer applies to a template's page setup, as messages.
pub fn page_problems(options: &PrintOptions) -> Vec<String> {
    let (w, h) = options.page_mm();
    let [top, right, bottom, left] = options.margins_mm;
    let mut out = Vec::new();
    if options.size == "Custom" {
        if !(40.0..=1000.0).contains(&options.custom_mm[0]) {
            out.push("Custom page width must be between 40 and 1000 mm.".to_string());
        }
        if !(40.0..=1000.0).contains(&options.custom_mm[1]) {
            out.push("Custom page height must be between 40 and 1000 mm.".to_string());
        }
    }
    for (label, v, limit) in [("Top", top, h), ("Bottom", bottom, h), ("Left", left, w), ("Right", right, w)] {
        if !(0.0..limit / 3.0).contains(&v) {
            let side = if label == "Top" || label == "Bottom" { "height" } else { "width" };
            out.push(format!("{label} margin must be from 0 to one third of the page {side}."));
        }
    }
    if !(5.0..=30.0).contains(&options.font_size) {
        out.push("Font size must be between 5 and 30.".to_string());
    }
    if !(1..=5).contains(&options.copies) {
        out.push("Copies must be from 1 to 5.".to_string());
    }
    out
}

/// The printable area `(width, height)` in millimetres after the margins.
pub fn printable_area_mm(options: &PrintOptions) -> (f32, f32) {
    let (w, h) = options.page_mm();
    let [top, right, bottom, left] = options.margins_mm;
    (((w - left - right).max(0.0) * 10.0).round() / 10.0, ((h - top - bottom).max(0.0) * 10.0).round() / 10.0)
}

/// Options from a saved template record (`ListKind::PrintTemplates`).
pub fn options_from(template: &MasterRecord) -> PrintOptions {
    let get = |name: &str| {
        template
            .list
            .fields()
            .iter()
            .position(|f| *f == name)
            .and_then(|i| template.values.get(i))
            .map_or("", String::as_str)
    };
    PrintOptions {
        header: get("Header text").into(),
        footer: get("Footer text").into(),
        qr: get("Show QR code") != "No",
        barcode: get("Show barcode") != "No",
        watermark: if get("Watermark").is_empty() { "None".into() } else { get("Watermark").into() },
        size: if get("Page size").is_empty() { "A4".into() } else { get("Page size").into() },
        landscape: get("Orientation") == "Landscape",
        ..PrintOptions::default()
    }
}

/// The word printed across the page, if the options and the document call for it.
pub fn watermark_for(doc: &Document, options: &PrintOptions, today: NaiveDate) -> Option<String> {
    let overdue = || {
        let balance: rust_decimal::Decimal = doc.get("Balance Due").parse().unwrap_or_default();
        let due = parse_date(doc.get("Due Date")).ok();
        balance > rust_decimal::Decimal::ZERO && due.is_some_and(|d| d < today)
    };
    match options.watermark.as_str() {
        "Draft" if doc.status == "Draft" => Some("DRAFT".into()),
        "Paid" if doc.status == "Paid" => Some("PAID".into()),
        "Overdue" if overdue() => Some("OVERDUE".into()),
        "Automatic" if doc.status == "Draft" => Some("DRAFT".into()),
        "Automatic" if doc.status == "Paid" => Some("PAID".into()),
        "Automatic" if overdue() => Some("OVERDUE".into()),
        "Custom" if !options.watermark_text.trim().is_empty() => Some(options.watermark_text.trim().to_string()),
        _ => None,
    }
}

/// QR modules as rectangles with the top-left corner at `(x, y_top)`.
pub fn qr_rects(data: &str, x: f32, y_top: f32, size: f32) -> Vec<Rect> {
    let Ok(code) = QrCode::new(data.as_bytes()) else {
        return Vec::new();
    };
    let width = code.width();
    let module = size / width as f32;
    code.to_colors()
        .iter()
        .enumerate()
        .filter(|(_, c)| **c == Color::Dark)
        .map(|(i, _)| Rect {
            x: x + (i % width) as f32 * module,
            y: y_top - ((i / width) + 1) as f32 * module,
            w: module,
            h: module,
        })
        .collect()
}

/// Barcode bars as rectangles from `x` at height `y`, scaled to `width`.
pub fn barcode_rects(text: &str, x: f32, y: f32, width: f32, height: f32) -> Vec<Rect> {
    let Some((bars, modules)) = barcode::bars(text) else {
        return Vec::new();
    };
    let unit = width / modules as f32;
    bars.into_iter()
        .map(|(start, w)| Rect { x: x + start as f32 * unit, y, w: w as f32 * unit, h: height })
        .collect()
}

/// The document as text lines: header, identity, fields, lines, totals, footer.
pub fn document_lines(doc: &Document, options: &PrintOptions) -> Vec<String> {
    let mut lines = Vec::new();
    if !options.header.trim().is_empty() {
        lines.extend(options.header.lines().map(str::to_string));
        lines.push(String::new());
    }
    lines.push(format!("{} {}    {}", doc.kind.label(), doc.number, doc.status));
    lines.extend(options.extra_lines.iter().cloned());
    lines.push(String::new());
    for field in doc.kind.headers() {
        let value = doc.get(field);
        if !value.is_empty() {
            let shown = value.split_once(" · ").map_or(value, |(_, name)| name);
            lines.push(format!("{field}: {shown}"));
        }
    }
    if !doc.kind.lines().is_empty() {
        lines.push(String::new());
        let rows: Vec<Vec<String>> = doc
            .lines
            .iter()
            .map(|l| {
                doc.kind
                    .lines()
                    .iter()
                    .map(|c| {
                        let v = l.get(*c).cloned().unwrap_or_default();
                        v.split_once(" · ").map_or(v.clone(), |(_, n)| n.to_string())
                    })
                    .collect()
            })
            .collect();
        lines.extend(pdf::table_lines(doc.kind.lines(), &rows, None));
    }
    lines.push(String::new());
    for field in doc.kind.footers() {
        let value = doc.get(field);
        if !value.is_empty() && (calculated(field) || !field.contains("Terms")) {
            lines.push(format!("{field}: {value}"));
        }
    }
    if !options.terms.trim().is_empty() {
        lines.push(String::new());
        lines.extend(options.terms.lines().map(str::to_string));
    }
    if let Some((left, right)) = &options.signatures {
        lines.push(String::new());
        lines.push(format!("{left}: ____________________    {right}: ____________________"));
    }
    if !options.footer.trim().is_empty() {
        lines.push(String::new());
        lines.push(options.footer.clone());
    }
    lines
}

/// The finished PDF.
pub fn render(doc: &Document, options: &PrintOptions, today: NaiveDate) -> Vec<u8> {
    let once = document_lines(doc, options);
    let lines: Vec<String> = if options.copies > 1 {
        (1..=options.copies)
            .flat_map(|n| std::iter::once(format!("Copy {n}")).chain(once.iter().cloned()).chain([String::new()]))
            .collect()
    } else {
        once
    };
    let mut spec = options.page_spec(lines.len());
    spec.margins = options.margins_mm.map(|m| m * pdf::MM);
    spec.font_size = options.font_size;
    spec.watermark = watermark_for(doc, options, today);
    let mut rects = Vec::new();
    let (m_left, m_bottom) = (spec.margins[3], spec.margins[2]);
    let payload = format!(
        "{}|{}|{}|{}",
        doc.kind.label(),
        doc.number,
        doc.get("Date"),
        doc.get("Total Amount")
    );
    if options.qr {
        rects.extend(qr_rects(&payload, spec.width - 130.0, spec.height - 30.0, 80.0));
    }
    if options.barcode {
        rects.extend(barcode_rects(&doc.number, m_left, m_bottom.max(20.0), (spec.width - 2.0 * m_left).clamp(40.0, 220.0), 30.0));
    }
    pdf::document_pdf(doc.kind.label(), &lines, &rects, &spec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::master_lists::ListKind;

    fn invoice() -> Document {
        let mut d = Document::new(1, Kind::SaleInvoice);
        d.number = "SI-1001".into();
        d.status = "Posted".into();
        d.set("Date", "2026-11-01");
        d.set("Due Date", "2026-11-10");
        d.set("Customer", "1 · Al-Noor");
        d.set("Total Amount", "1000");
        d.set("Balance Due", "600");
        d.lines = vec![[
            ("Item".to_string(), "1 · Bedsheet".to_string()),
            ("Qty".to_string(), "2".to_string()),
            ("Total".to_string(), "1000".to_string()),
        ]
        .into_iter()
        .collect()];
        d
    }

    #[test]
    fn eight_kinds_have_a_template_type_and_the_rest_do_not() {
        let typed: Vec<&str> = [
            Kind::SaleInvoice, Kind::Quotation, Kind::PurchaseOrder, Kind::DeliveryChallan,
            Kind::CashReceipt, Kind::BankPayment, Kind::SaleReturn, Kind::PurchaseReturn,
        ]
        .iter()
        .filter_map(|k| template_type(*k))
        .collect();
        assert_eq!(typed.len(), 8);
        assert_eq!(template_type(Kind::SaleOrder), None);
        assert_eq!(template_type(Kind::GoodsReceipt), None);
        assert_eq!(template_type(Kind::JournalVoucher), None);
    }

    #[test]
    fn the_watermark_follows_the_status_and_the_due_date() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let mut o = PrintOptions { watermark: "Draft".into(), ..Default::default() };
        let mut d = invoice();
        assert_eq!(watermark_for(&d, &o, today), None);
        d.status = "Draft".into();
        assert_eq!(watermark_for(&d, &o, today), Some("DRAFT".to_string()));
        o.watermark = "Overdue".into();
        d.status = "Posted".into();
        assert_eq!(watermark_for(&d, &o, today), Some("OVERDUE".to_string()));
        d.set("Balance Due", "0");
        assert_eq!(watermark_for(&d, &o, today), None);
        o.watermark = "Paid".into();
        d.status = "Paid".into();
        assert_eq!(watermark_for(&d, &o, today), Some("PAID".to_string()));
        o.watermark = "None".into();
        assert_eq!(watermark_for(&d, &o, today), None);
    }

    #[test]
    fn the_qr_code_and_barcode_become_rectangles_inside_the_page() {
        let qr = qr_rects("SI-1001", 400.0, 800.0, 80.0);
        assert!(qr.len() > 100, "a QR code has many dark modules");
        assert!(qr.iter().all(|r| r.x >= 400.0 && r.x + r.w <= 480.01 && r.y + r.h <= 800.01 && r.y >= 719.9));
        let bars = barcode_rects("SI-1001", 40.0, 40.0, 220.0, 30.0);
        assert_eq!(bars.len(), 9 * 5);
        assert!(bars.iter().all(|r| r.x >= 40.0 && r.x + r.w <= 260.01 && r.h == 30.0));
        assert!(barcode_rects("é", 0.0, 0.0, 10.0, 10.0).is_empty());
    }

    #[test]
    fn the_printed_text_has_the_header_fields_lines_totals_and_footer() {
        let options = PrintOptions { header: "Memonbooks Trading".into(), footer: "Thank you".into(), ..Default::default() };
        let lines = document_lines(&invoice(), &options);
        assert_eq!(lines[0], "Memonbooks Trading");
        assert!(lines.iter().any(|l| l.starts_with("Sale Invoice SI-1001")));
        assert!(lines.iter().any(|l| l == "Customer: Al-Noor"), "the id prefix is not printed");
        assert!(lines.iter().any(|l| l.contains("Bedsheet")));
        assert!(lines.iter().any(|l| l == "Total Amount: 1000"));
        assert_eq!(lines.last().unwrap(), "Thank you");
    }

    #[test]
    fn a_rendered_document_is_a_pdf_with_qr_barcode_and_watermark() {
        let mut d = invoice();
        d.status = "Draft".into();
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let pdf = String::from_utf8_lossy(&render(&d, &PrintOptions::default(), today)).into_owned();
        assert!(pdf.starts_with("%PDF"));
        assert!(pdf.contains("(DRAFT) Tj"));
        assert!(pdf.matches(" re f ").count() > 100);
        let plain = String::from_utf8_lossy(&render(&d, &PrintOptions { qr: false, barcode: false, watermark: "None".into(), ..Default::default() }, today)).into_owned();
        assert_eq!(plain.matches(" re f ").count(), 0);
        assert!(!plain.contains("(DRAFT) Tj"));
    }

    #[test]
    fn a_logo_is_written_into_the_pdf_above_the_text() {
        use crate::backend::reports::logo::{Logo, LogoData};
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let logo = Logo { width: 2, height: 1, data: LogoData::Rgb(vec![255, 0, 0, 0, 255, 0]) };
        let o = PrintOptions { logo: Some(logo), ..Default::default() };
        let pdf = String::from_utf8_lossy(&render(&invoice(), &o, today)).into_owned();
        assert!(pdf.contains("/Subtype /Image /Width 2 /Height 1") && pdf.contains("ff0000"));
        assert!(pdf.contains("/Im1 Do") && pdf.contains("/XObject << /Im1 4 0 R >>"));
        let plain = String::from_utf8_lossy(&render(&invoice(), &PrintOptions::default(), today)).into_owned();
        assert!(!plain.contains("/Im1"));
    }

    #[test]
    fn options_come_from_a_saved_template() {
        let mut t = MasterRecord::new(1, ListKind::PrintTemplates);
        t.name = "Thermal receipt".into();
        t.values = vec![
            "Receipt".into(), "Welcome".into(), "Bye".into(), "No".into(), "Yes".into(),
            "None".into(), "Thermal".into(), "Portrait".into(),
        ];
        let o = options_from(&t);
        assert_eq!((o.header.as_str(), o.footer.as_str(), o.qr, o.barcode), ("Welcome", "Bye", false, true));
        assert_eq!((o.size.as_str(), o.watermark.as_str(), o.landscape), ("Thermal", "None", false));
        assert_eq!((o.margins_mm, o.copies), (DEFAULT_MARGINS_MM, 1), "an old template keeps the default page setup");
    }

    #[test]
    fn page_setup_values_are_read_checked_and_used_in_the_pdf() {
        let mut t = MasterRecord::new(1, ListKind::PrintTemplates);
        t.values = ["Invoice", "", "", "No", "No", "None", "A5", "Portrait"].map(String::from).to_vec();
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(SETUP_MIGRATIONS).unwrap();
        assert_eq!(page_setup(&db, 5), PageSetup::default());
        let setup = PageSetup { margins_mm: [10.0, 11.0, 12.0, 13.0], font_size: 11.0, copies: 2 };
        save_page_setup(&db, 5, "A5", false, setup).unwrap();
        assert!(save_page_setup(&db, 5, "A5", false, PageSetup { copies: 9, ..setup }).unwrap_err().to_string().contains("Copies"));
        assert_eq!(page_setup(&db, 5), setup);
        let o = options_from(&t).with_setup(page_setup(&db, 5));
        assert_eq!((o.margins_mm, o.font_size, o.copies), ([10.0, 11.0, 12.0, 13.0], 11.0, 2));
        assert!(page_problems(&o).is_empty());
        assert_eq!(printable_area_mm(&o), (124.0, 188.0));
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let pdf = String::from_utf8_lossy(&render(&invoice(), &o, today)).into_owned();
        assert!(pdf.contains("(Copy 1) Tj") && pdf.contains("(Copy 2) Tj"));
        assert!(pdf.contains("/F1 11.0 Tf"));
        let bad = PrintOptions { margins_mm: [-1.0, 80.0, 0.0, 0.0], font_size: 40.0, copies: 9, ..Default::default() };
        assert_eq!(page_problems(&bad).len(), 4);
        assert_eq!(PageSpec::named("Thermal 58mm", true, 5).width, 164.0);
        assert_eq!(PageSpec::named("Letter", false, 5).height, 792.0);
    }
}
