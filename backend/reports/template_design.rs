//! The print designer's templates (Settings, Templates): each document type
//! has one or more templates -- page, header, columns, tax details, footer,
//! codes and watermark -- that can be made for a customer, company or
//! branch. Every save is a new version that can be restored; templates are
//! chosen automatically when printing, and can be exported and imported as
//! JSON.
//!
//! A template is a master-list record (`ListKind::PrintTemplates`: name, type,
//! header, footer, codes, watermark, page size) plus the page setup of
//! [`document_print`] plus the design kept here, all read and written as one
//! [`Template`].

use std::collections::BTreeMap;

use chrono::Utc;
use rusqlite::params;

use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::master_lists::{ListKind, MasterListRepository, MasterRecord};
use crate::backend::reports::barcode;
use crate::backend::reports::document_print::{self, PageSetup, PrintOptions};
use crate::backend::reports::logo;
use crate::backend::transactions::documents::{Document, Kind};
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2301,
    name: "template_designs",
    sql: "CREATE TABLE template_designs (
            template_id INTEGER PRIMARY KEY,
            version     INTEGER NOT NULL DEFAULT 1,
            is_default  INTEGER NOT NULL DEFAULT 0,
            updated     TEXT NOT NULL DEFAULT '',
            body        TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE template_versions (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            template_id INTEGER NOT NULL,
            version     INTEGER NOT NULL,
            saved_at    TEXT NOT NULL,
            user_name   TEXT NOT NULL,
            note        TEXT NOT NULL,
            snapshot    TEXT NOT NULL
        );
        CREATE TABLE template_options (
            company_id  INTEGER PRIMARY KEY,
            auto_select INTEGER NOT NULL DEFAULT 1
        );",
}];

pub const DOCS: [&str; 8] = ["Invoice", "Quotation", "Purchase Order", "Delivery Challan", "Receipt", "Payment Voucher", "Credit Note", "Debit Note"];
pub const LANGS: [&str; 3] = ["English", "Roman Urdu", "French"];
pub const FONTS: [&str; 3] = ["Helvetica", "Times", "Courier"];
pub const WATERMARKS: [&str; 6] = ["None", "Automatic", "Draft", "Paid", "Overdue", "Custom"];
pub const SIZES: [&str; 7] = ["A3", "A4", "A5", "Letter", "Thermal 80mm", "Thermal 58mm", "Custom"];

/// The document records a template type prints.
pub fn kinds_of(doc: &str) -> &'static [Kind] {
    match doc {
        "Invoice" => &[Kind::SaleInvoice, Kind::PurchaseInvoice],
        "Quotation" => &[Kind::Quotation],
        "Purchase Order" => &[Kind::PurchaseOrder],
        "Delivery Challan" => &[Kind::DeliveryChallan],
        "Receipt" => &[Kind::CashReceipt, Kind::BankReceipt],
        "Payment Voucher" => &[Kind::CashPayment, Kind::BankPayment, Kind::JournalVoucher],
        "Credit Note" => &[Kind::SaleReturn],
        "Debit Note" => &[Kind::PurchaseReturn],
        _ => &[],
    }
}

/// The template type a record kind prints with.
pub fn doc_of(kind: Kind) -> Option<&'static str> {
    DOCS.iter().copied().find(|d| kinds_of(d).contains(&kind))
}

/// Keys the master record and the page setup keep; every other key lives in
/// the design body.
const MASTER_KEYS: [&str; 12] = ["footer", "qr", "barcode", "wm", "page.size", "page.orient", "page.mt", "page.mr", "page.mb", "page.ml", "page.fs", "page.copies"];

/// Keys whose value is a yes/no choice (written as true/false in JSON).
const FLAG_KEYS: &[&str] = &[
    "def", "page.repeat", "page.pageNo", "style.band", "hdr.logo", "hdr.showTitle", "cols.sr", "cols.item", "cols.desc", "cols.qty", "cols.unit", "cols.price", "cols.disc",
    "cols.tax", "cols.amount", "tax.show", "tax.breakup", "meta.due", "meta.status", "meta.ref", "sig.on", "qr", "barcode",
];

/// Keys whose value is a number (written as a number in JSON).
const NUMBER_KEYS: &[&str] = &["page.w", "page.h", "page.mt", "page.mr", "page.mb", "page.ml", "page.fs", "page.copies"];

/// The design a blank template starts from: the artifact's `blankTpl`.
pub fn defaults() -> BTreeMap<String, String> {
    let rows: &[(&str, &str)] = &[
        ("def", "0"),
        ("lang", "English"),
        ("company", ""),
        ("branch", ""),
        ("customer", ""),
        ("page.size", "A4"),
        ("page.orient", "Portrait"),
        ("page.w", "210"),
        ("page.h", "297"),
        ("page.mt", "15"),
        ("page.mr", "15"),
        ("page.mb", "15"),
        ("page.ml", "15"),
        ("page.pages", "Flow to next page"),
        ("page.repeat", "1"),
        ("page.copies", "1"),
        ("page.fs", "10"),
        ("page.pageNo", "1"),
        ("style.font", "Helvetica"),
        ("style.color", "#1f4e8c"),
        ("style.align", "Left"),
        ("style.band", "1"),
        ("hdr.logo", "1"),
        ("hdr.logoText", "MB"),
        ("hdr.company", "Memonbooks Trading Pvt Ltd"),
        ("hdr.lines", "Shop 14, Korangi Industrial Area, Karachi\nPhone 021-35001234 | accounts@memonbooks.com"),
        ("hdr.title", ""),
        ("hdr.showTitle", "1"),
        ("cols.sr", "1"),
        ("cols.item", "1"),
        ("cols.desc", "0"),
        ("cols.qty", "1"),
        ("cols.unit", "0"),
        ("cols.price", "1"),
        ("cols.disc", "1"),
        ("cols.tax", "1"),
        ("cols.amount", "1"),
        ("tax.show", "1"),
        ("tax.ntn", "1234567-8"),
        ("tax.strn", ""),
        ("tax.breakup", "1"),
        ("tax.note", ""),
        ("meta.due", "1"),
        ("meta.status", "0"),
        ("meta.ref", "1"),
        ("sig.on", "1"),
        ("sig.left", "Prepared by"),
        ("sig.right", "Authorised signature"),
        ("terms", ""),
        ("footer", "Thank you for your business."),
        ("wm", "Automatic"),
        ("wmText", ""),
        ("qr", "0"),
        ("barcode", "0"),
        ("cf", ""),
        ("hdr.logoImg", ""),
        ("hdr.logoW", "0"),
        ("hdr.logoH", "0"),
    ];
    rows.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// One template, whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    /// The master record's id; `None` until first saved.
    pub id: Option<i64>,
    /// The record's code (`TPL-001`).
    pub code: String,
    pub name: String,
    pub doc: String,
    pub active: bool,
    pub version: i64,
    pub updated: String,
    pub vals: BTreeMap<String, String>,
}

impl Template {
    /// A blank template of type `doc`.
    pub fn blank(doc: &str, name: &str) -> Self {
        Self { id: None, code: String::new(), name: name.into(), doc: doc.into(), active: true, version: 1, updated: today(), vals: defaults() }
    }

    pub fn get(&self, key: &str) -> &str {
        self.vals.get(key).map_or("", String::as_str)
    }

    pub fn flag(&self, key: &str) -> bool {
        self.get(key) == "1"
    }

    pub fn set(&mut self, key: &str, value: impl Into<String>) {
        self.vals.insert(key.to_string(), value.into());
    }

    pub fn set_flag(&mut self, key: &str, on: bool) {
        self.set(key, if on { "1" } else { "0" });
    }

    pub fn number(&self, key: &str) -> f32 {
        self.get(key).trim().parse().unwrap_or(0.0)
    }

    pub fn is_default(&self) -> bool {
        self.flag("def")
    }

    pub fn thermal(&self) -> bool {
        self.get("page.size").starts_with("Thermal")
    }

    /// Who the template is made for, as the Library's "Used for".
    pub fn scope(&self, customer_name: &dyn Fn(&str) -> String) -> String {
        let customer = if self.get("customer").is_empty() { String::new() } else { customer_name(self.get("customer")) };
        let parts: Vec<String> = [customer, self.get("company").to_string(), self.get("branch").to_string()].into_iter().filter(|p| !p.is_empty()).collect();
        if parts.is_empty() { "Everyone".into() } else { parts.join(" / ") }
    }

    /// The Library's page text: the size, and the orientation unless thermal.
    pub fn page_text(&self) -> String {
        if self.thermal() { self.get("page.size").to_string() } else { format!("{} · {}", self.get("page.size"), self.get("page.orient")) }
    }

    /// The print options of the page, header and extras.
    fn options(&self) -> PrintOptions {
        let number = |k: &str| self.number(k);
        let mut header = self.get("hdr.company").to_string();
        for line in self.get("hdr.lines").lines().map(str::trim).filter(|l| !l.is_empty()) {
            header.push('\n');
            header.push_str(line);
        }
        if self.flag("tax.show") {
            for (label, key) in [("NTN", "tax.ntn"), ("STRN", "tax.strn")] {
                if !self.get(key).trim().is_empty() {
                    header.push_str(&format!("\n{label}: {}", self.get(key).trim()));
                }
            }
        }
        PrintOptions {
            header,
            footer: self.get("footer").to_string(),
            qr: self.flag("qr"),
            barcode: self.flag("barcode"),
            watermark: self.get("wm").to_string(),
            size: self.get("page.size").to_string(),
            landscape: self.get("page.orient") == "Landscape",
            margins_mm: [number("page.mt"), number("page.mr"), number("page.mb"), number("page.ml")],
            font_size: number("page.fs"),
            copies: self.get("page.copies").trim().parse().unwrap_or(0),
            custom_mm: [number("page.w"), number("page.h")],
            watermark_text: self.get("wmText").to_string(),
            terms: self.get("terms").to_string(),
            signatures: self.flag("sig.on").then(|| (self.get("sig.left").to_string(), self.get("sig.right").to_string())),
            extra_lines: Vec::new(),
            logo: None,
        }
    }

    /// The options a document is printed with: the template's page, header
    /// and footer, terms, signature lines and custom fields.
    pub fn print_options(&self, doc: Option<&Document>) -> PrintOptions {
        let mut options = self.options();
        if let Some(doc) = doc {
            options.extra_lines = custom_fields(self, doc).into_iter().map(|(k, v)| format!("{k}: {v}")).collect();
        }
        if self.flag("hdr.logo") {
            options.logo = logo::load(self.get("hdr.logoImg"));
        }
        options
    }

    /// The paper's width and height in millimetres.
    pub fn page_mm(&self) -> (f32, f32) {
        self.options().page_mm()
    }

    /// The checks the Builder and Print & PDF apply before saving, as
    /// messages. `others` are the other templates (for the name check).
    pub fn problems(&self, others: &[Template]) -> Vec<String> {
        let mut out = Vec::new();
        let name = self.name.trim();
        if name.is_empty() {
            out.push("Enter a template name.".to_string());
        } else if others.iter().any(|o| o.id != self.id && o.doc == self.doc && o.name.trim().eq_ignore_ascii_case(name)) {
            out.push(format!("Another {} template already uses the name \"{name}\".", self.doc.to_lowercase()));
        }
        let options = self.options();
        out.extend(document_print::page_problems(&options));
        let color = self.get("style.color");
        if !(color.len() == 7 && color.starts_with('#') && color[1..].chars().all(|c| c.is_ascii_hexdigit())) {
            out.push("Choose a valid accent colour.".to_string());
        }
        if self.get("wm") == "Custom" && self.get("wmText").trim().is_empty() {
            out.push("Enter the custom watermark text.".to_string());
        }
        out
    }

    /// Everything about the template as text, for the version history.
    pub fn snapshot(&self) -> String {
        let mut all = self.vals.clone();
        all.insert("name".into(), self.name.clone());
        all.insert("doc".into(), self.doc.clone());
        all.insert("active".into(), if self.active { "1" } else { "0" }.into());
        encode(&all)
    }

    fn apply_snapshot(&mut self, snapshot: &str) {
        let mut all = decode(snapshot);
        if let Some(n) = all.remove("name") {
            self.name = n;
        }
        if let Some(d) = all.remove("doc") {
            self.doc = d;
        }
        if let Some(a) = all.remove("active") {
            self.active = a == "1";
        }
        for (k, v) in all {
            if self.vals.contains_key(&k) {
                self.vals.insert(k, v);
            }
        }
    }
}

fn today() -> String {
    Utc::now().date_naive().to_string()
}

fn now_text() -> String {
    Utc::now().format("%Y-%m-%d %H:%M").to_string()
}

/// `key=value` lines with `\` and line breaks escaped.
fn encode(map: &BTreeMap<String, String>) -> String {
    map.iter()
        .map(|(k, v)| format!("{k}={}", v.replace('\\', "\\\\").replace('\n', "\\n")))
        .collect::<Vec<_>>()
        .join("\n")
}

fn decode(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.split_once('='))
        .map(|(k, v)| {
            let mut out = String::new();
            let mut chars = v.chars();
            while let Some(c) = chars.next() {
                if c == '\\' {
                    match chars.next() {
                        Some('n') => out.push('\n'),
                        Some(other) => out.push(other),
                        None => {}
                    }
                } else {
                    out.push(c);
                }
            }
            (k.to_string(), out)
        })
        .collect()
}

/// One saved version of a template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub version: i64,
    pub when: String,
    pub who: String,
    pub note: String,
    pub has_snapshot: bool,
}

/// Where templates are read and written.
#[derive(Clone)]
pub struct TemplateStore {
    db: Database,
    lists: MasterListRepository,
}

impl TemplateStore {
    pub fn new(db: Database) -> Self {
        Self { lists: MasterListRepository::new(db.clone()), db }
    }

    fn template_of(&self, r: &MasterRecord) -> Template {
        let id = r.id.unwrap_or_default();
        let value = |i: usize| r.values.get(i).cloned().unwrap_or_default();
        let mut t = Template { id: r.id, code: r.code.clone(), name: r.name.clone(), doc: value(0), active: r.status == "Active", version: 1, updated: String::new(), vals: defaults() };
        let design = self.db.with_connection(|c| {
            Ok(c.query_row("SELECT version, is_default, updated, body FROM template_designs WHERE template_id=?1", [id], |row| {
                Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?, row.get::<_, String>(2)?, row.get::<_, String>(3)?))
            })
            .ok())
        });
        if let Ok(Some((version, is_default, updated, body))) = design {
            t.version = version;
            t.updated = updated;
            t.set_flag("def", is_default == 1);
            for (k, v) in decode(&body) {
                if t.vals.contains_key(&k) {
                    t.vals.insert(k, v);
                }
            }
        }
        t.set("footer", value(2));
        t.set_flag("qr", value(3) != "No");
        t.set_flag("barcode", value(4) == "Yes");
        t.set("wm", if value(5).is_empty() { "None".to_string() } else { value(5) });
        t.set("page.size", if value(6).is_empty() { "A4".to_string() } else if value(6) == "Thermal" { "Thermal 80mm".to_string() } else { value(6) });
        t.set("page.orient", if value(7).is_empty() { "Portrait".to_string() } else { value(7) });
        // A record saved before the designer existed has no design row: its
        // header text is the company line.
        if design_missing(&t, &self.db) {
            t.set("hdr.company", value(1));
        }
        let setup = document_print::page_setup(&self.db, id);
        let mm = |v: f32| format!("{v}");
        let [top, right, bottom, left] = setup.margins_mm;
        for (k, v) in [("page.mt", top), ("page.mr", right), ("page.mb", bottom), ("page.ml", left), ("page.fs", setup.font_size)] {
            t.set(k, mm(v));
        }
        t.set("page.copies", setup.copies.to_string());
        t
    }

    /// Every template of the company, in creation order.
    pub fn list(&self, company: i64) -> AppResult<Vec<Template>> {
        Ok(self.lists.list(company, ListKind::PrintTemplates)?.iter().map(|r| self.template_of(r)).collect())
    }

    pub fn get(&self, company: i64, id: i64) -> Option<Template> {
        self.list(company).ok()?.into_iter().find(|t| t.id == Some(id))
    }

    /// Whether templates are chosen automatically when printing.
    pub fn auto_selection(&self, company: i64) -> bool {
        self.db
            .with_connection(|c| Ok(c.query_row("SELECT auto_select FROM template_options WHERE company_id=?1", [company], |r| r.get::<_, i64>(0)).ok()))
            .ok()
            .flatten()
            .is_none_or(|v| v != 0)
    }

    pub fn set_auto_selection(&self, company: i64, on: bool) -> AppResult<()> {
        let old = self.auto_selection(company);
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO template_options (company_id, auto_select) VALUES (?1, ?2) ON CONFLICT(company_id) DO UPDATE SET auto_select=excluded.auto_select",
                params![company, i64::from(on)],
            )?;
            Ok(())
        })?;
        let word = |b: bool| if b { "On" } else { "Off" };
        crate::backend::audit::audit_logs::record_field_changes(&self.db, None, "template_selection_updated", "Template selection", "", &[("Automatic selection", word(old), word(on))]);
        Ok(())
    }

    fn user_name(&self, user: Option<i64>) -> String {
        user.and_then(|id| {
            self.db
                .with_connection(|c| Ok(c.query_row("SELECT display_name FROM users WHERE id=?1", [id], |r| r.get::<_, String>(0)).ok()))
                .ok()
                .flatten()
        })
        .unwrap_or_else(|| "System".to_string())
    }

    fn add_version(&self, t: &Template, user: Option<i64>, note: &str) -> AppResult<()> {
        let id = t.id.unwrap_or_default();
        let who = self.user_name(user);
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO template_versions (template_id, version, saved_at, user_name, note, snapshot) VALUES (?1,?2,?3,?4,?5,?6)",
                params![id, t.version, now_text(), who, note, t.snapshot()],
            )?;
            Ok(())
        })
    }

    /// Writes the template: the master record, the page setup, the design
    /// and (when `version_note` is given) a version row. Returns it with its
    /// id. Does not fix defaults or check names.
    fn write(&self, company: i64, t: &Template) -> AppResult<Template> {
        let mut record = t.id.and_then(|_| self.lists.list(company, ListKind::PrintTemplates).ok()).and_then(|l| l.into_iter().find(|r| r.id == t.id)).unwrap_or_else(|| MasterRecord::new(company, ListKind::PrintTemplates));
        record.name = t.name.trim().to_string();
        record.status = if t.active { "Active" } else { "Archived" }.to_string();
        record.values.resize(ListKind::PrintTemplates.fields().len(), String::new());
        record.values[0] = t.doc.clone();
        record.values[1] = t.get("hdr.company").to_string();
        record.values[2] = t.get("footer").to_string();
        record.values[3] = if t.flag("qr") { "Yes" } else { "No" }.to_string();
        record.values[4] = if t.flag("barcode") { "Yes" } else { "No" }.to_string();
        record.values[5] = t.get("wm").to_string();
        record.values[6] = t.get("page.size").to_string();
        record.values[7] = t.get("page.orient").to_string();
        let saved = self.lists.save(&record)?;
        let id = saved.id.ok_or_else(|| AppError::Internal("a saved template has no id".into()))?;
        let options = t.options();
        let setup = PageSetup { margins_mm: options.margins_mm, font_size: options.font_size, copies: options.copies };
        document_print::save_page_setup(&self.db, id, &options.size, options.landscape, setup)?;
        let body: BTreeMap<String, String> = t.vals.iter().filter(|(k, _)| !MASTER_KEYS.contains(&k.as_str()) && k.as_str() != "def").map(|(k, v)| (k.clone(), v.clone())).collect();
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO template_designs (template_id, version, is_default, updated, body) VALUES (?1,?2,?3,?4,?5)
                 ON CONFLICT(template_id) DO UPDATE SET version=excluded.version, is_default=excluded.is_default, updated=excluded.updated, body=excluded.body",
                params![id, t.version, i64::from(t.is_default()), t.updated, encode(&body)],
            )?;
            Ok(())
        })?;
        let mut out = t.clone();
        out.id = Some(id);
        Ok(out)
    }

    /// Exactly one active default template per document type that has any.
    fn fix_defaults(&self, company: i64) -> AppResult<()> {
        let all = self.list(company)?;
        for doc in DOCS {
            let of: Vec<&Template> = all.iter().filter(|t| t.doc == doc).collect();
            if of.is_empty() {
                continue;
            }
            let keep = of.iter().find(|t| t.is_default() && t.active).or_else(|| of.iter().find(|t| t.active)).and_then(|t| t.id);
            for t in of {
                let want = t.id == keep;
                if t.is_default() != want {
                    self.db.with_connection(|c| {
                        c.execute("UPDATE template_designs SET is_default=?2 WHERE template_id=?1", params![t.id, i64::from(want)])?;
                        Ok(())
                    })?;
                }
            }
        }
        Ok(())
    }

    /// Creates a template: blank, or a copy of `from`. It starts as version 1
    /// and is never the default.
    pub fn create(&self, company: i64, user: Option<i64>, name: &str, doc: &str, from: Option<i64>) -> AppResult<Template> {
        let name = name.trim();
        let all = self.list(company)?;
        let mut t = match from.and_then(|id| all.iter().find(|t| t.id == Some(id))) {
            Some(source) => Template { doc: doc.to_string(), ..source.clone() },
            None => Template::blank(doc, name),
        };
        t.id = None;
        t.name = name.to_string();
        t.set_flag("def", false);
        t.version = 1;
        t.active = true;
        t.updated = today();
        let problems = t.problems(&all);
        if !problems.is_empty() {
            return Err(AppError::Validation(problems[0].clone()));
        }
        let saved = self.write(company, &t)?;
        self.add_version(&saved, user, "Created")?;
        self.fix_defaults(company)?;
        crate::backend::audit::audit_logs::record_change(&self.db, user, "template_created", "Template", &saved.name, &saved.doc);
        Ok(self.get(company, saved.id.unwrap_or_default()).unwrap_or(saved))
    }

    /// Saves the edited template as a new version (or as a new template).
    /// Returns the saved template.
    pub fn save(&self, company: i64, user: Option<i64>, draft: &Template, note: &str, as_new: bool) -> AppResult<Template> {
        let all = self.list(company)?;
        let problems = draft.problems(&all);
        if !problems.is_empty() {
            return Err(AppError::Validation(problems.join("\n")));
        }
        let note = note.trim();
        let saved = if as_new {
            let mut t = draft.clone();
            t.id = None;
            if all.iter().any(|o| o.doc == t.doc && o.name.eq_ignore_ascii_case(t.name.trim())) {
                t.name = format!("{} (copy)", t.name.trim());
            }
            t.set_flag("def", false);
            t.version = 1;
            t.updated = today();
            let saved = self.write(company, &t)?;
            self.add_version(&saved, user, if note.is_empty() { "Created as a copy" } else { note })?;
            crate::backend::audit::audit_logs::record_change(&self.db, user, "template_created", "Template", &saved.name, &saved.doc);
            saved
        } else {
            let id = draft.id.ok_or_else(|| AppError::Validation("Save the template first".into()))?;
            let old = all.iter().find(|t| t.id == Some(id)).ok_or_else(|| AppError::Validation("That template no longer exists".into()))?;
            if old == draft {
                return Err(AppError::Validation("No changes to save".into()));
            }
            let mut t = draft.clone();
            t.version = old.version + 1;
            t.updated = today();
            // The version before the first edit is kept so it can be restored.
            if self.history(id).is_empty() {
                self.add_version(old, user, "Original version")?;
            }
            let saved = self.write(company, &t)?;
            self.add_version(&saved, user, if note.is_empty() { "Saved changes" } else { note })?;
            let mut changes: Vec<(String, String, String)> = vec![("Version".into(), old.version.to_string(), saved.version.to_string())];
            changes.push(("Name".into(), old.name.clone(), saved.name.clone()));
            for (k, v) in &saved.vals {
                let before = old.vals.get(k).map_or("", String::as_str);
                if k != "def" && !k.starts_with("hdr.logoImg") && before != v {
                    changes.push((k.clone(), before.to_string(), v.clone()));
                }
            }
            let refs: Vec<(&str, &str, &str)> = changes.iter().map(|(f, o, n)| (f.as_str(), o.as_str(), n.as_str())).collect();
            crate::backend::audit::audit_logs::record_field_changes(&self.db, user, "template_updated", "Template", &saved.name, &refs);
            saved
        };
        self.fix_defaults(company)?;
        Ok(self.get(company, saved.id.unwrap_or_default()).unwrap_or(saved))
    }

    /// Copies each template as "name (copy)"; returns the copies.
    pub fn duplicate(&self, company: i64, user: Option<i64>, ids: &[i64]) -> AppResult<Vec<Template>> {
        let mut out = Vec::new();
        for id in ids {
            let all = self.list(company)?;
            let Some(source) = all.iter().find(|t| t.id == Some(*id)) else { continue };
            let mut name = format!("{} (copy)", source.name);
            let mut k = 2;
            while all.iter().any(|o| o.doc == source.doc && o.name == name) {
                name = format!("{} (copy {k})", source.name);
                k += 1;
            }
            let mut copy = source.clone();
            copy.id = None;
            copy.name = name;
            copy.set_flag("def", false);
            copy.version = 1;
            copy.updated = today();
            let saved = self.write(company, &copy)?;
            self.add_version(&saved, user, &format!("Duplicated from {}", source.name))?;
            crate::backend::audit::audit_logs::record_change(&self.db, user, "template_created", "Template", &saved.name, &saved.doc);
            out.push(saved);
        }
        self.fix_defaults(company)?;
        Ok(out)
    }

    /// Makes an active template the default of its document type.
    pub fn make_default(&self, company: i64, user: Option<i64>, id: i64) -> AppResult<()> {
        let all = self.list(company)?;
        let Some(t) = all.iter().find(|t| t.id == Some(id)) else { return Ok(()) };
        if !t.active {
            return Err(AppError::Validation("Make the template Active first".into()));
        }
        let was = all.iter().find(|o| o.doc == t.doc && o.is_default()).map(|o| o.name.clone()).unwrap_or_else(|| "—".into());
        self.db.with_connection(|c| {
            for o in all.iter().filter(|o| o.doc == t.doc) {
                c.execute("UPDATE template_designs SET is_default=?2 WHERE template_id=?1", params![o.id, i64::from(o.id == Some(id))])?;
            }
            Ok(())
        })?;
        crate::backend::audit::audit_logs::record_field_changes(&self.db, user, "template_updated", "Template", &t.name, &[("Default", &was, &t.name)]);
        Ok(())
    }

    /// Deletes templates, keeping at least one per document type.
    pub fn delete(&self, company: i64, user: Option<i64>, ids: &[i64]) -> AppResult<usize> {
        let all = self.list(company)?;
        let doomed: Vec<&Template> = all.iter().filter(|t| t.id.is_some_and(|i| ids.contains(&i))).collect();
        let mut last: Vec<&str> = Vec::new();
        for t in &doomed {
            if !all.iter().any(|o| o.doc == t.doc && !doomed.iter().any(|d| d.id == o.id)) && !last.contains(&t.doc.as_str()) {
                last.push(&t.doc);
            }
        }
        if !last.is_empty() {
            return Err(AppError::Validation(format!("Keep at least one template for: {}", last.join(", "))));
        }
        for t in &doomed {
            let id = t.id.unwrap_or_default();
            self.lists.delete(company, id)?;
            self.db.with_connection(|c| {
                c.execute("DELETE FROM template_designs WHERE template_id=?1", [id])?;
                c.execute("DELETE FROM template_versions WHERE template_id=?1", [id])?;
                c.execute("DELETE FROM template_page_setups WHERE template_id=?1", [id])?;
                Ok(())
            })?;
            crate::backend::audit::audit_logs::record_change(&self.db, user, "template_deleted", "Template", &t.name, &t.doc);
        }
        self.fix_defaults(company)?;
        Ok(doomed.len())
    }

    /// The saved versions, newest first.
    pub fn history(&self, id: i64) -> Vec<Version> {
        self.db
            .with_connection(|c| {
                let mut q = c.prepare("SELECT version, saved_at, user_name, note, snapshot <> '' FROM template_versions WHERE template_id=?1 ORDER BY id DESC")?;
                let rows = q.query_map([id], |r| Ok(Version { version: r.get(0)?, when: r.get(1)?, who: r.get(2)?, note: r.get(3)?, has_snapshot: r.get::<_, i64>(4)? != 0 }))?;
                Ok(rows.filter_map(Result::ok).collect())
            })
            .unwrap_or_default()
    }

    /// The template as it was at `version`, ready to be edited as an unsaved
    /// change: it keeps the current id, version, date and default.
    pub fn restore(&self, company: i64, id: i64, version: i64) -> AppResult<Template> {
        let current = self.get(company, id).ok_or_else(|| AppError::Validation("That template no longer exists".into()))?;
        let snapshot: String = self.db.with_connection(|c| {
            Ok(c.query_row("SELECT snapshot FROM template_versions WHERE template_id=?1 AND version=?2 ORDER BY id DESC", params![id, version], |r| r.get::<_, String>(0)).unwrap_or_default())
        })?;
        if snapshot.is_empty() {
            return Err(AppError::Validation("That version cannot be restored".into()));
        }
        let mut t = current.clone();
        t.apply_snapshot(&snapshot);
        t.set_flag("def", current.is_default());
        Ok(t)
    }

    /// The template a document prints with, and why: the most specific active
    /// template of its type for the document's customer, company and branch.
    pub fn pick(&self, company: i64, doc: &Document) -> Option<(Template, String)> {
        let all = self.list(company).ok()?;
        pick_from(&all, doc_of(doc.kind)?, &strip_code(doc.get("Customer")), doc.get("Company"), doc.get("Branch"), self.auto_selection(company))
    }

    /// The print options for a document: the picked template's, or the
    /// defaults when the type has none.
    pub fn options_for(&self, company: i64, doc: &Document) -> PrintOptions {
        self.pick(company, doc).map(|(t, _)| t.print_options(Some(doc))).unwrap_or_default()
    }

    /// JSON of the templates (all, or `ids`); with `everything` also the email
    /// templates and the numbering.
    pub fn export(&self, company: i64, ids: Option<&[i64]>, everything: bool) -> AppResult<String> {
        let list: Vec<Template> = self.list(company)?.into_iter().filter(|t| ids.is_none_or(|ids| t.id.is_some_and(|i| ids.contains(&i)))).collect();
        let mut root = vec![
            ("app".to_string(), json::Value::Str("MemonBooks".into())),
            ("kind".to_string(), json::Value::Str("templates".into())),
            ("version".to_string(), json::Value::Num(1.0)),
            ("exported".to_string(), json::Value::Str(today())),
            ("dtpls".to_string(), json::Value::Arr(list.iter().map(template_json).collect())),
        ];
        if everything {
            let email = self.lists.list(company, ListKind::EmailTemplates)?;
            root.push((
                "etpls".to_string(),
                json::Value::Arr(
                    email
                        .iter()
                        .map(|r| {
                            json::Value::Obj(vec![
                                ("name".into(), json::Value::Str(r.name.clone())),
                                ("kind".into(), json::Value::Str(r.values.first().cloned().unwrap_or_default())),
                                ("subject".into(), json::Value::Str(r.values.get(1).cloned().unwrap_or_default())),
                                ("body".into(), json::Value::Str(r.values.get(2).cloned().unwrap_or_default())),
                            ])
                        })
                        .collect(),
                ),
            ));
            let numbering = crate::backend::settings::numbering::load(&self.db, company);
            let rules = crate::backend::settings::numbering::KINDS
                .iter()
                .map(|k| {
                    (
                        k.label().to_string(),
                        json::Value::Obj(vec![("prefix".into(), json::Value::Str(numbering.prefix(*k))), ("digits".into(), json::Value::Num(numbering.digits(*k) as f64))]),
                    )
                })
                .collect();
            root.push(("numbering".to_string(), json::Value::Obj(rules)));
        }
        Ok(json::write(&json::Value::Obj(root)))
    }

    /// Adds the templates (and email templates) in `text` as new ones, never
    /// replacing any. Returns how many were added and why items were skipped.
    pub fn import(&self, company: i64, user: Option<i64>, text: &str) -> AppResult<(usize, Vec<String>)> {
        let text = text.trim();
        if text.is_empty() {
            return Err(AppError::Validation("Choose a file or paste the JSON first.".into()));
        }
        let root = json::parse(text).map_err(|_| AppError::Validation("This is not valid JSON.".into()))?;
        let items = match &root {
            json::Value::Arr(a) => Some(a.clone()),
            json::Value::Obj(_) => match root.get("dtpls") {
                Some(json::Value::Arr(a)) => Some(a.clone()),
                _ => None,
            },
            _ => None,
        };
        let items = items.ok_or_else(|| AppError::Validation("No templates were found in this file.".into()))?;
        let mut skipped = Vec::new();
        let mut added = 0;
        for (i, item) in items.iter().enumerate() {
            let json::Value::Obj(_) = item else {
                skipped.push(format!("Item {} is not a template.", i + 1));
                continue;
            };
            let doc = item.get("doc").and_then(json::Value::as_text).unwrap_or_default();
            if !DOCS.contains(&doc.as_str()) {
                skipped.push(format!("Item {}: the document type \"{doc}\" is not supported.", i + 1));
                continue;
            }
            let mut t = Template::blank(&doc, &item.get("name").and_then(json::Value::as_text).filter(|n| !n.trim().is_empty()).unwrap_or_else(|| "Imported template".into()));
            for key in t.vals.clone().keys() {
                if key == "def" {
                    continue;
                }
                let found = match key.split_once('.') {
                    Some((group, rest)) => item.get(group).and_then(|g| g.get(rest)),
                    None => item.get(key),
                };
                if let Some(v) = found.and_then(json::Value::as_text) {
                    t.set(key, v);
                }
            }
            if !LANGS.contains(&t.get("lang")) {
                t.set("lang", "English");
            }
            if !WATERMARKS.contains(&t.get("wm")) {
                t.set("wm", "Automatic");
            }
            let all = self.list(company)?;
            let base = t.name.clone();
            let mut k = 2;
            while all.iter().any(|o| o.doc == t.doc && o.name.eq_ignore_ascii_case(&t.name)) {
                t.name = if k == 2 { format!("{base} (imported)") } else { format!("{base} (imported {k})") };
                k += 1;
            }
            let problems = t.problems(&all);
            if let Some(first) = problems.first() {
                skipped.push(format!("Item {} ({}): {first}", i + 1, t.name));
                continue;
            }
            let saved = self.write(company, &t)?;
            self.add_version(&saved, user, "Imported")?;
            added += 1;
        }
        if let Some(json::Value::Arr(email)) = root.get("etpls") {
            for x in email {
                let (name, kind, subject, body) = (
                    x.get("name").and_then(json::Value::as_text).unwrap_or_default(),
                    x.get("kind").and_then(json::Value::as_text).unwrap_or_default(),
                    x.get("subject").and_then(json::Value::as_text).unwrap_or_default(),
                    x.get("body").and_then(json::Value::as_text).unwrap_or_default(),
                );
                let Some(kind) = ListKind::EmailTemplates.choices("Template type").iter().find(|c| c.eq_ignore_ascii_case(&kind)) else { continue };
                if name.is_empty() || subject.is_empty() || body.is_empty() {
                    continue;
                }
                let mut r = MasterRecord::new(company, ListKind::EmailTemplates);
                let existing = self.lists.list(company, ListKind::EmailTemplates)?;
                let mut unique = name.clone();
                let mut k = 2;
                while existing.iter().any(|e| e.name.eq_ignore_ascii_case(&unique)) {
                    unique = if k == 2 { format!("{name} (imported)") } else { format!("{name} (imported {k})") };
                    k += 1;
                }
                r.name = unique;
                r.values = vec![kind.to_string(), subject, body];
                if self.lists.save(&r).is_ok() {
                    added += 1;
                }
            }
        }
        if added == 0 {
            return Err(AppError::Validation(if skipped.is_empty() { "Nothing was imported.".into() } else { skipped.join("\n") }));
        }
        self.fix_defaults(company)?;
        crate::backend::audit::audit_logs::record_change(&self.db, user, "templates_created", "Templates import", "", &format!("{added} imported"));
        Ok((added, skipped))
    }
}

fn design_missing(t: &Template, db: &Database) -> bool {
    let Some(id) = t.id else { return true };
    db.with_connection(|c| Ok(c.query_row("SELECT COUNT(*) FROM template_designs WHERE template_id=?1", [id], |r| r.get::<_, i64>(0)).unwrap_or(0) == 0)).unwrap_or(true)
}

/// A name without its code (`CUS-1001 · Al-Noor` becomes `Al-Noor`).
fn strip_code(value: &str) -> String {
    value.split_once(" · ").map_or(value, |(_, name)| name).trim().to_string()
}

/// The artifact's `pickTpl`: among the active templates of the type, the one
/// scored highest: customer 8, company 4, branch 2, default 1; a template
/// made for someone else never matches.
pub fn pick_from(all: &[Template], doc: &str, customer: &str, company: &str, branch: &str, auto: bool) -> Option<(Template, String)> {
    let active: Vec<&Template> = all.iter().filter(|t| t.doc == doc && t.active).collect();
    let default = active.iter().find(|t| t.is_default()).or(active.first()).copied()?;
    if !auto {
        return Some((default.clone(), "Automatic selection is off, so the default template is used.".into()));
    }
    let mut best: Option<(&Template, u32)> = None;
    for t in &active {
        let mut score = 0;
        if !t.get("customer").is_empty() {
            if t.get("customer") != customer {
                continue;
            }
            score += 8;
        }
        if !t.get("company").is_empty() {
            if t.get("company") != company {
                continue;
            }
            score += 4;
        }
        if !t.get("branch").is_empty() {
            if t.get("branch") != branch {
                continue;
            }
            score += 2;
        }
        if t.is_default() {
            score += 1;
        }
        if best.is_none_or(|(_, s)| score > s) {
            best = Some((t, score));
        }
    }
    let Some((t, _)) = best else {
        return Some((default.clone(), "No template matches the customer, company or branch, so the default is used.".into()));
    };
    let why = if !t.get("customer").is_empty() {
        "Template made for this customer."
    } else if !t.get("company").is_empty() || !t.get("branch").is_empty() {
        "Template made for this company or branch."
    } else if t.is_default() {
        "Default template for this document."
    } else {
        "First active template for this document."
    };
    Some((t.clone(), why.to_string()))
}

/// The standard templates the artifact starts with (one or two per type).
pub fn seed_standard(store: &TemplateStore, company: i64) -> AppResult<()> {
    let terms = "Goods once sold are not taken back without a return note.\nPayment is due by the date shown above.";
    #[allow(clippy::type_complexity)]
    let rows: [(&str, &str, bool, &[(&str, &str)]); 10] = [
        ("Invoice", "Standard invoice", true, &[("terms", terms), ("qr", "1")]),
        ("Invoice", "Compact invoice (A5)", false, &[("page.size", "A5"), ("page.fs", "9"), ("page.mt", "10"), ("page.mr", "10"), ("page.mb", "10"), ("page.ml", "10"), ("cols.disc", "0"), ("cols.desc", "0")]),
        ("Quotation", "Standard quotation", true, &[("terms", "This quotation is valid until the date shown.\nPrices exclude delivery charges."), ("wm", "None")]),
        ("Purchase Order", "Standard purchase order", true, &[("terms", "Please confirm the delivery date on receipt of this order."), ("wm", "None")]),
        (
            "Delivery Challan",
            "Standard challan",
            true,
            &[("cols.price", "0"), ("cols.disc", "0"), ("cols.tax", "0"), ("cols.amount", "0"), ("cols.unit", "1"), ("tax.show", "0"), ("tax.breakup", "0"), ("sig.left", "Dispatched by"), ("sig.right", "Received by"), ("wm", "None"), ("footer", "Please check the goods at the time of delivery.")],
        ),
        ("Receipt", "Standard receipt", true, &[("sig.left", "Received by"), ("wm", "None")]),
        (
            "Receipt",
            "Thermal receipt (80 mm)",
            false,
            &[("page.size", "Thermal 80mm"), ("page.mt", "4"), ("page.mr", "4"), ("page.mb", "4"), ("page.ml", "4"), ("page.fs", "8"), ("page.pageNo", "0"), ("style.align", "Center"), ("hdr.logo", "0"), ("sig.on", "0"), ("barcode", "1"), ("wm", "None"), ("footer", "Thank you!")],
        ),
        ("Payment Voucher", "Standard payment voucher", true, &[("sig.right", "Approved by"), ("wm", "None")]),
        ("Credit Note", "Standard credit note", true, &[("terms", "This credit note reduces the amount the customer owes.")]),
        ("Debit Note", "Standard debit note", true, &[("terms", "This debit note reduces the amount owed to the vendor.")]),
    ];
    for (doc, name, default, set) in rows {
        let mut t = Template::blank(doc, name);
        for (k, v) in set {
            t.set(k, *v);
        }
        t.set_flag("def", default);
        let saved = store.write(company, &t)?;
        store.add_version(&saved, None, "Original version")?;
    }
    store.fix_defaults(company)
}

// ---- the preview ------------------------------------------------------------

/// The words on a printed document in a template's language.
pub fn label(lang: &str, key: &str) -> String {
    let table: &[(&str, &str)] = match lang {
        "Roman Urdu" => &[
            ("date", "Tarikh"), ("no", "Number"), ("due", "Akhri tarikh"), ("valid", "Qabil-e-amal tak"), ("ref", "Hawala"), ("vinv", "Vendor bill"), ("status", "Haisiyat"),
            ("customer", "Customer"), ("vendor", "Vendor"), ("account", "Khata"), ("sr", "#"), ("item", "Item"), ("desc", "Tafseel"), ("qty", "Miqdar"), ("unit", "Unit"),
            ("price", "Qeemat"), ("disc", "Chhoot %"), ("tax", "Tax %"), ("amount", "Raqam"), ("narr", "Tafseel"), ("wht", "WHT %"), ("debit", "Debit"), ("credit", "Credit"),
            ("discount", "Chhoot"), ("taxTotal", "Tax"), ("total", "Kul raqam"), ("paid", "Wasool"), ("balance", "Baqaya"), ("terms", "Sharait"), ("copy", "Naqal"),
        ],
        "French" => &[
            ("date", "Date"), ("no", "Numero"), ("due", "Echeance"), ("valid", "Valable jusqu au"), ("ref", "Reference"), ("vinv", "Facture fournisseur"), ("status", "Statut"),
            ("customer", "Client"), ("vendor", "Fournisseur"), ("account", "Compte"), ("sr", "#"), ("item", "Article"), ("desc", "Description"), ("qty", "Qte"), ("unit", "Unite"),
            ("price", "Prix"), ("disc", "Remise %"), ("tax", "TVA %"), ("amount", "Montant"), ("narr", "Libelle"), ("wht", "Retenue %"), ("debit", "Debit"), ("credit", "Credit"),
            ("discount", "Remise"), ("taxTotal", "TVA"), ("total", "Total"), ("paid", "Paye"), ("balance", "Solde du"), ("terms", "Conditions generales"), ("copy", "Copie"),
        ],
        _ => &[],
    };
    if let Some((_, v)) = table.iter().find(|(k, _)| *k == key) {
        return v.to_string();
    }
    match key {
        "date" => "Date", "no" => "No.", "due" => "Due date", "valid" => "Valid until", "ref" => "Reference", "vinv" => "Vendor invoice", "status" => "Status",
        "customer" => "Customer", "vendor" => "Vendor", "account" => "Account", "sr" => "#", "item" => "Item", "desc" => "Description", "qty" => "Qty", "unit" => "Unit",
        "price" => "Price", "disc" => "Disc %", "tax" => "Tax %", "amount" => "Amount", "narr" => "Narration", "wht" => "WHT %", "debit" => "Debit", "credit" => "Credit",
        "discount" => "Discount", "taxTotal" => "Tax", "total" => "Total", "paid" => "Paid", "balance" => "Balance due", "terms" => "Terms and conditions", "copy" => "Copy",
        _ => key,
    }
    .to_string()
}

fn doc_title(lang: &str, doc: &str, english: &str) -> String {
    let pairs: &[(&str, &str)] = match lang {
        "Roman Urdu" => &[("Invoice", "Bill / Invoice"), ("Purchase Order", "Kharid Order"), ("Receipt", "Raseed"), ("Payment Voucher", "Adaigi Voucher")],
        "French" => &[
            ("Invoice", "Facture"), ("Quotation", "Devis"), ("Purchase Order", "Bon de commande"), ("Delivery Challan", "Bon de livraison"), ("Receipt", "Recu"),
            ("Payment Voucher", "Bon de paiement"), ("Credit Note", "Avoir"), ("Debit Note", "Note de debit"),
        ],
        _ => &[],
    };
    pairs.iter().find(|(k, _)| *k == doc).map_or(english, |(_, v)| v).to_string()
}

/// The custom field lines of a template, with `{no}`, `{date}`, `{party}`,
/// `{total}` and `{company}` merged.
fn custom_fields(t: &Template, doc: &Document) -> Vec<(String, String)> {
    let party = strip_code(["Customer", "Vendor", "Account"].iter().map(|k| doc.get(k)).find(|v| !v.is_empty()).unwrap_or(""));
    t.get("cf")
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|line| {
            let (k, v) = line.split_once(':').map_or((line, ""), |(k, v)| (k.trim(), v.trim()));
            let merged = v
                .replace("{no}", &doc.number)
                .replace("{date}", doc.get("Date"))
                .replace("{party}", &party)
                .replace("{total}", doc.get("Total Amount"))
                .replace("{company}", t.get("hdr.company"));
            (k.to_string(), merged)
        })
        .collect()
}

/// What the preview paper shows for one document.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preview {
    pub title: String,
    pub company: String,
    /// Address and contact lines, then the tax numbers.
    pub lines: Vec<String>,
    pub party: Option<(String, String)>,
    pub meta: Vec<(String, String)>,
    pub custom: Vec<(String, String)>,
    /// Column headings and whether each is right-aligned.
    pub head: Vec<(String, bool)>,
    pub rows: Vec<Vec<String>>,
    /// Label, value, bold.
    pub totals: Vec<(String, String, bool)>,
    pub tax_note: String,
    pub terms_heading: String,
    pub terms: Vec<String>,
    pub signatures: Option<(String, String)>,
    pub footer: String,
    pub watermark: String,
    pub qr: Vec<Vec<bool>>,
    /// Barcode bars: x in modules, width in modules.
    pub bars: Vec<(u32, u32)>,
    pub bar_modules: u32,
    pub number: String,
    /// The stored logo image, when the logo is shown and has one.
    pub logo_image: String,
}

/// The content of `doc` printed with `t`.
pub fn preview(t: &Template, doc: &Document) -> Preview {
    let lang = t.get("lang");
    let l = |k: &str| label(lang, k);
    let doc_name = doc_of(doc.kind).unwrap_or("Invoice");
    let mut p = Preview {
        title: if !t.get("hdr.title").trim().is_empty() {
            t.get("hdr.title").trim().to_string()
        } else {
            doc_title(lang, doc_name, doc.kind.label())
        },
        company: t.get("hdr.company").to_string(),
        number: doc.number.clone(),
        logo_image: if t.flag("hdr.logo") { t.get("hdr.logoImg").to_string() } else { String::new() },
        ..Preview::default()
    };
    p.lines = t.get("hdr.lines").lines().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect();
    if t.flag("tax.show") {
        for (key, field) in [("NTN", "tax.ntn"), ("STRN", "tax.strn")] {
            if !t.get(field).trim().is_empty() {
                p.lines.push(format!("{key}: {}", t.get(field).trim()));
            }
        }
    }
    let trade = matches!(
        doc.kind,
        Kind::Quotation | Kind::SaleOrder | Kind::DeliveryChallan | Kind::SaleInvoice | Kind::SaleReturn | Kind::PurchaseOrder | Kind::GoodsReceipt | Kind::PurchaseInvoice | Kind::PurchaseReturn
    );
    let sale = matches!(doc.kind, Kind::Quotation | Kind::SaleOrder | Kind::DeliveryChallan | Kind::SaleInvoice | Kind::SaleReturn);
    p.meta = vec![(l("no"), doc.number.clone()), (l("date"), doc.get("Date").to_string())];
    if t.flag("meta.due") && !doc.get("Due Date").is_empty() {
        p.meta.push((l("due"), doc.get("Due Date").to_string()));
    }
    if !doc.get("Valid Until").is_empty() {
        p.meta.push((l("valid"), doc.get("Valid Until").to_string()));
    }
    if t.flag("meta.ref") {
        for field in ["Vendor Invoice", "Reference"] {
            if !doc.get(field).is_empty() {
                p.meta.push((l(if field == "Reference" { "ref" } else { "vinv" }), doc.get(field).to_string()));
                break;
            }
        }
    }
    if t.flag("meta.status") {
        p.meta.push((l("status"), doc.status.clone()));
    }
    let money_name = |doc: &Document| ["Account", "Bank Account", "Cash Account", "Payment Account"].iter().map(|k| doc.get(k)).find(|v| !v.is_empty()).unwrap_or("").to_string();
    if trade {
        let name = strip_code(if sale { doc.get("Customer") } else { doc.get("Vendor") });
        p.party = Some((l(if sale { "customer" } else { "vendor" }), name));
    } else if !matches!(doc.kind, Kind::JournalVoucher) {
        p.party = Some((l("account"), strip_code(&money_name(doc))));
    }
    let cell = |line: &std::collections::BTreeMap<String, String>, k: &str| strip_code(line.get(k).map_or("", String::as_str));
    if trade {
        let pick_col = |names: &[&'static str]| names.iter().find(|n| doc.kind.lines().contains(n)).copied();
        let qty = pick_col(&["Qty", "Delivered", "Received", "Accepted"]);
        let price = pick_col(&["Unit Price", "Rate", "Unit Cost"]);
        let spec: [(&str, &str, bool, Option<&str>); 9] = [
            ("sr", "sr", false, None),
            ("item", "item", false, Some("Item")),
            ("desc", "desc", false, Some("Description")),
            ("qty", "qty", true, qty),
            ("unit", "unit", false, Some("Unit")),
            ("price", "price", true, price),
            ("disc", "disc", true, Some("Discount")),
            ("tax", "tax", true, Some("Tax %")),
            ("amount", "amount", true, Some("Total")),
        ];
        let used: Vec<&(&str, &str, bool, Option<&str>)> = spec.iter().filter(|s| t.flag(&format!("cols.{}", s.0))).collect();
        p.head = used.iter().map(|s| (l(s.1), s.2)).collect();
        for (i, line) in doc.lines.iter().enumerate() {
            p.rows.push(used.iter().map(|s| if s.0 == "sr" { (i + 1).to_string() } else { s.3.map(|c| cell(line, c)).unwrap_or_default() }).collect());
        }
        let tail = |k: &str| doc.get(k).to_string();
        if !tail("Total Discount").trim_start_matches('0').trim_matches('.').is_empty() {
            p.totals.push((l("discount"), tail("Total Discount"), false));
        }
        p.totals.push((l("total"), tail("Total Amount"), true));
        for (field, key) in [("Amount Paid", "paid"), ("Amount Received", "paid")] {
            if !tail(field).is_empty() && tail(field) != "0" && tail(field) != "0.00" {
                p.totals.push((l(key), tail(field), false));
            }
        }
        if !tail("Balance Due").is_empty() && tail("Balance Due") != "0" && tail("Balance Due") != "0.00" {
            p.totals.push((l("balance"), tail("Balance Due"), true));
        }
    } else {
        let lines = doc.kind.lines();
        p.head = lines.iter().map(|c| ((*c).to_string(), matches!(*c, "Amount" | "Debit" | "Credit" | "WHT %" | "WHT Amount" | "Net Amount"))).collect();
        for line in &doc.lines {
            p.rows.push(lines.iter().map(|c| cell(line, c)).collect());
        }
        let total = if doc.kind == Kind::JournalVoucher { doc.get("Total Debit") } else { doc.get("Total Amount") };
        p.totals.push((l("total"), total.to_string(), true));
    }
    p.tax_note = if t.flag("tax.show") { t.get("tax.note").to_string() } else { String::new() };
    p.custom = custom_fields(t, doc);
    p.terms_heading = l("terms");
    p.terms = t.get("terms").lines().map(str::to_string).filter(|s| !s.trim().is_empty()).collect();
    p.signatures = t.flag("sig.on").then(|| (t.get("sig.left").to_string(), t.get("sig.right").to_string()));
    p.footer = t.get("footer").to_string();
    let options = t.print_options(Some(doc));
    p.watermark = document_print::watermark_for(doc, &options, Utc::now().date_naive()).unwrap_or_default();
    if t.flag("qr") {
        p.qr = qr_matrix(&format!("{}|{}|{}|{}", p.company, p.title, doc.number, doc.get("Total Amount")));
    }
    if t.flag("barcode") {
        if let Some((bars, modules)) = barcode::bars(&doc.number) {
            p.bars = bars;
            p.bar_modules = modules;
        }
    }
    p
}

fn qr_matrix(data: &str) -> Vec<Vec<bool>> {
    let Ok(code) = qrcode::QrCode::new(data.as_bytes()) else { return Vec::new() };
    let width = code.width();
    code.to_colors().chunks(width).map(|row| row.iter().map(|c| *c == qrcode::Color::Dark).collect()).collect()
}

/// The documents of the template type's kinds that are not archived, to
/// preview a template with.
pub fn sample_documents(db: &Database, company: i64, doc: &str) -> Vec<Document> {
    use crate::backend::services::document_service::DocumentService;
    let service = DocumentService::new(db.clone());
    kinds_of(doc).iter().flat_map(|k| service.list(company, *k).unwrap_or_default()).filter(|d| !d.archived).collect()
}

// ---- JSON -------------------------------------------------------------------

fn template_json(t: &Template) -> json::Value {
    use json::Value;
    let mut top: Vec<(String, Value)> = vec![
        ("id".into(), Value::Str(t.code.clone())),
        ("name".into(), Value::Str(t.name.clone())),
        ("doc".into(), Value::Str(t.doc.clone())),
        ("status".into(), Value::Str(if t.active { "Active" } else { "Inactive" }.into())),
        ("def".into(), Value::Bool(t.is_default())),
        ("ver".into(), Value::Num(t.version as f64)),
    ];
    let mut groups: Vec<(String, Vec<(String, Value)>)> = Vec::new();
    for (key, val) in &t.vals {
        if key == "def" {
            continue;
        }
        let value = if FLAG_KEYS.contains(&key.as_str()) {
            Value::Bool(val == "1")
        } else if NUMBER_KEYS.contains(&key.as_str()) || matches!(key.as_str(), "hdr.logoW" | "hdr.logoH") {
            val.trim().parse::<f64>().map_or(Value::Str(val.clone()), Value::Num)
        } else {
            Value::Str(val.clone())
        };
        match key.split_once('.') {
            Some((group, rest)) => match groups.iter_mut().find(|(g, _)| g == group) {
                Some((_, items)) => items.push((rest.to_string(), value)),
                None => groups.push((group.to_string(), vec![(rest.to_string(), value)])),
            },
            None => top.push((key.clone(), value)),
        }
    }
    top.extend(groups.into_iter().map(|(g, items)| (g, Value::Obj(items))));
    top.push(("updated".into(), Value::Str(t.updated.clone())));
    Value::Obj(top)
}

/// A small JSON reader and writer: the export and import files.
pub mod json {
    #[derive(Debug, Clone, PartialEq)]
    pub enum Value {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<Value>),
        Obj(Vec<(String, Value)>),
    }

    impl Value {
        pub fn get(&self, key: &str) -> Option<&Value> {
            match self {
                Value::Obj(items) => items.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }

        /// A scalar as text: booleans as `1`/`0`, whole numbers without a point.
        pub fn as_text(&self) -> Option<String> {
            match self {
                Value::Str(s) => Some(s.clone()),
                Value::Bool(b) => Some(if *b { "1" } else { "0" }.to_string()),
                Value::Num(n) => Some(if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{n}") }),
                _ => None,
            }
        }
    }

    pub fn write(v: &Value) -> String {
        let mut out = String::new();
        put(v, 0, &mut out);
        out
    }

    fn put(v: &Value, depth: usize, out: &mut String) {
        let pad = |n: usize| "  ".repeat(n);
        match v {
            Value::Null => out.push_str("null"),
            Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
            Value::Num(n) => out.push_str(&if n.fract() == 0.0 { format!("{}", *n as i64) } else { format!("{n}") }),
            Value::Str(s) => {
                out.push('"');
                for c in s.chars() {
                    match c {
                        '"' => out.push_str("\\\""),
                        '\\' => out.push_str("\\\\"),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        '\t' => out.push_str("\\t"),
                        c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
                        c => out.push(c),
                    }
                }
                out.push('"');
            }
            Value::Arr(items) => {
                if items.is_empty() {
                    out.push_str("[]");
                    return;
                }
                out.push_str("[\n");
                for (i, item) in items.iter().enumerate() {
                    out.push_str(&pad(depth + 1));
                    put(item, depth + 1, out);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(depth));
                out.push(']');
            }
            Value::Obj(items) => {
                if items.is_empty() {
                    out.push_str("{}");
                    return;
                }
                out.push_str("{\n");
                for (i, (k, item)) in items.iter().enumerate() {
                    out.push_str(&pad(depth + 1));
                    put(&Value::Str(k.clone()), 0, out);
                    out.push_str(": ");
                    put(item, depth + 1, out);
                    out.push_str(if i + 1 < items.len() { ",\n" } else { "\n" });
                }
                out.push_str(&pad(depth));
                out.push('}');
            }
        }
    }

    pub fn parse(text: &str) -> Result<Value, String> {
        let chars: Vec<char> = text.chars().collect();
        let mut pos = 0;
        let v = value(&chars, &mut pos)?;
        skip(&chars, &mut pos);
        if pos != chars.len() {
            return Err("extra text after the JSON".into());
        }
        Ok(v)
    }

    fn skip(c: &[char], pos: &mut usize) {
        while *pos < c.len() && c[*pos].is_whitespace() {
            *pos += 1;
        }
    }

    fn value(c: &[char], pos: &mut usize) -> Result<Value, String> {
        skip(c, pos);
        match c.get(*pos) {
            None => Err("unexpected end".into()),
            Some('{') => {
                *pos += 1;
                let mut items = Vec::new();
                loop {
                    skip(c, pos);
                    if c.get(*pos) == Some(&'}') {
                        *pos += 1;
                        return Ok(Value::Obj(items));
                    }
                    if !items.is_empty() {
                        if c.get(*pos) != Some(&',') {
                            return Err("expected a comma".into());
                        }
                        *pos += 1;
                        skip(c, pos);
                    }
                    let Value::Str(key) = value(c, pos)? else { return Err("expected a key".into()) };
                    skip(c, pos);
                    if c.get(*pos) != Some(&':') {
                        return Err("expected a colon".into());
                    }
                    *pos += 1;
                    items.push((key, value(c, pos)?));
                }
            }
            Some('[') => {
                *pos += 1;
                let mut items = Vec::new();
                loop {
                    skip(c, pos);
                    if c.get(*pos) == Some(&']') {
                        *pos += 1;
                        return Ok(Value::Arr(items));
                    }
                    if !items.is_empty() {
                        if c.get(*pos) != Some(&',') {
                            return Err("expected a comma".into());
                        }
                        *pos += 1;
                    }
                    items.push(value(c, pos)?);
                }
            }
            Some('"') => {
                *pos += 1;
                let mut s = String::new();
                loop {
                    match c.get(*pos) {
                        None => return Err("unterminated string".into()),
                        Some('"') => {
                            *pos += 1;
                            return Ok(Value::Str(s));
                        }
                        Some('\\') => {
                            *pos += 1;
                            match c.get(*pos) {
                                Some('n') => s.push('\n'),
                                Some('r') => s.push('\r'),
                                Some('t') => s.push('\t'),
                                Some('b') => s.push('\u{8}'),
                                Some('f') => s.push('\u{c}'),
                                Some('u') => {
                                    let hex: String = c.get(*pos + 1..*pos + 5).ok_or("bad escape")?.iter().collect();
                                    s.push(char::from_u32(u32::from_str_radix(&hex, 16).map_err(|_| "bad escape")?).unwrap_or('?'));
                                    *pos += 4;
                                }
                                Some(other) => s.push(*other),
                                None => return Err("bad escape".into()),
                            }
                            *pos += 1;
                        }
                        Some(other) => {
                            s.push(*other);
                            *pos += 1;
                        }
                    }
                }
            }
            Some(_) => {
                let start = *pos;
                while *pos < c.len() && !matches!(c[*pos], ',' | '}' | ']') && !c[*pos].is_whitespace() {
                    *pos += 1;
                }
                let word: String = c[start..*pos].iter().collect();
                match word.as_str() {
                    "true" => Ok(Value::Bool(true)),
                    "false" => Ok(Value::Bool(false)),
                    "null" => Ok(Value::Null),
                    w => w.parse::<f64>().map(Value::Num).map_err(|_| format!("unexpected {w}")),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> TemplateStore {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        TemplateStore::new(db)
    }

    #[test]
    fn json_round_trips_text_numbers_and_nesting() {
        let v = json::parse(r#"{"a": [1, 2.5, true, null], "b": {"c": "x\ny \"q\" A"}}"#).unwrap();
        assert_eq!(v.get("b").and_then(|b| b.get("c")).and_then(json::Value::as_text).unwrap(), "x\ny \"q\" A");
        assert_eq!(json::parse(&json::write(&v)).unwrap(), v);
        assert!(json::parse("{\"a\": ").is_err());
        assert!(json::parse("not json").is_err());
    }

    #[test]
    fn a_seeded_library_has_one_default_per_type_and_saves_make_versions() {
        let store = store();
        seed_standard(&store, 1).unwrap();
        let all = store.list(1).unwrap();
        assert_eq!(all.len(), 10);
        for doc in DOCS {
            assert_eq!(all.iter().filter(|t| t.doc == doc && t.is_default()).count(), 1, "{doc}");
        }
        let mut t = all.iter().find(|t| t.name == "Standard invoice").unwrap().clone();
        t.set("hdr.company", "Acme Traders");
        t.set("style.color", "#aa0000");
        t.set("terms", "Pay in 7 days");
        t.set("page.mt", "20");
        let saved = store.save(1, None, &t, "New colour", false).unwrap();
        assert_eq!(saved.version, 2);
        assert_eq!((saved.get("hdr.company"), saved.get("style.color"), saved.get("terms"), saved.get("page.mt")), ("Acme Traders", "#aa0000", "Pay in 7 days", "20"));
        let history = store.history(saved.id.unwrap());
        assert_eq!(history.iter().map(|v| (v.version, v.note.as_str())).collect::<Vec<_>>(), vec![(2, "New colour"), (1, "Original version")]);
        let restored = store.restore(1, saved.id.unwrap(), 1).unwrap();
        assert_eq!(restored.get("hdr.company"), "Memonbooks Trading Pvt Ltd");
        assert_eq!(restored.version, 2, "a restore is an unsaved change to the current version");
        assert!(store.save(1, None, &saved, "", false).is_err(), "nothing changed");
        let changes = crate::backend::audit::audit_logs::search(&store.db, "change.", "Acme", 10).unwrap();
        assert!(changes.iter().any(|r| r.field == "hdr.company" && r.old_value == "Memonbooks Trading Pvt Ltd" && r.new_value == "Acme Traders"), "{changes:?}");
    }

    #[test]
    fn problems_name_every_bad_choice() {
        let store = store();
        seed_standard(&store, 1).unwrap();
        let all = store.list(1).unwrap();
        let mut t = all[1].clone();
        t.name = all[0].name.clone();
        t.set("style.color", "red");
        t.set("wm", "Custom");
        t.set("page.mt", "200");
        t.set("page.fs", "2");
        t.set("page.copies", "9");
        let problems = t.problems(&all);
        for needle in ["already uses the name", "accent colour", "custom watermark", "Top margin", "Font size", "Copies"] {
            assert!(problems.iter().any(|p| p.contains(needle)), "{needle}: {problems:?}");
        }
        t.set("page.size", "Custom");
        t.set("page.w", "20");
        assert!(t.problems(&all).iter().any(|p| p.contains("Custom page width")));
    }

    #[test]
    fn create_duplicate_default_and_delete_keep_one_default_and_one_template_per_type() {
        let store = store();
        seed_standard(&store, 1).unwrap();
        let invoice = store.list(1).unwrap().into_iter().find(|t| t.name == "Compact invoice (A5)").unwrap();
        store.make_default(1, None, invoice.id.unwrap()).unwrap();
        let all = store.list(1).unwrap();
        assert!(all.iter().find(|t| t.name == "Compact invoice (A5)").unwrap().is_default());
        assert!(!all.iter().find(|t| t.name == "Standard invoice").unwrap().is_default());
        let copy = store.duplicate(1, None, &[invoice.id.unwrap()]).unwrap();
        assert_eq!(copy[0].name, "Compact invoice (A5) (copy)");
        assert!(!copy[0].is_default());
        let made = store.create(1, None, "Wholesale invoice", "Invoice", invoice.id).unwrap();
        assert_eq!(made.get("page.size"), "A5");
        assert!(store.create(1, None, "wholesale INVOICE", "Invoice", None).is_err());
        let doomed: Vec<i64> = store.list(1).unwrap().iter().filter(|t| t.doc == "Quotation").filter_map(|t| t.id).collect();
        assert!(store.delete(1, None, &doomed).unwrap_err().to_string().contains("Keep at least one template for: Quotation"));
        let n = store.delete(1, None, &[made.id.unwrap(), copy[0].id.unwrap()]).unwrap();
        assert_eq!(n, 2);
        assert_eq!(store.list(1).unwrap().len(), 10);
        let mut inactive = store.get(1, invoice.id.unwrap()).unwrap();
        inactive.active = false;
        let saved = store.save(1, None, &inactive, "", false).unwrap();
        assert!(!saved.is_default());
        assert!(store.list(1).unwrap().iter().any(|t| t.doc == "Invoice" && t.is_default() && t.active), "another template took over");
    }

    #[test]
    fn automatic_selection_prefers_customer_then_company_or_branch_then_default() {
        let store = store();
        seed_standard(&store, 1).unwrap();
        let base = store.list(1).unwrap().into_iter().find(|t| t.name == "Standard invoice").unwrap();
        let mut for_customer = store.create(1, None, "For Al-Noor", "Invoice", base.id).unwrap();
        for_customer.set("customer", "Al-Noor Textiles");
        store.save(1, None, &for_customer, "", false).unwrap();
        let mut for_branch = store.create(1, None, "For Clifton", "Invoice", base.id).unwrap();
        for_branch.set("branch", "Clifton");
        store.save(1, None, &for_branch, "", false).unwrap();
        let all = store.list(1).unwrap();
        let pick = |c: &str, co: &str, b: &str, auto: bool| pick_from(&all, "Invoice", c, co, b, auto).unwrap();
        assert_eq!(pick("Al-Noor Textiles", "", "", true).0.name, "For Al-Noor");
        assert_eq!(pick("Al-Noor Textiles", "", "Clifton", true).0.name, "For Al-Noor");
        assert_eq!(pick("Other", "", "Clifton", true).0.name, "For Clifton");
        let (t, why) = pick("Other", "", "", true);
        assert_eq!((t.name.as_str(), why.as_str()), ("Standard invoice", "Default template for this document."));
        let (t, why) = pick("Al-Noor Textiles", "", "", false);
        assert_eq!(t.name, "Standard invoice");
        assert!(why.contains("off"));
        store.set_auto_selection(1, false).unwrap();
        assert!(!store.auto_selection(1));
        let mut d = Document::new(1, Kind::SaleInvoice);
        d.set("Customer", "CUS-1001 · Al-Noor Textiles");
        assert_eq!(store.pick(1, &d).unwrap().0.name, "Standard invoice", "off: the default");
        store.set_auto_selection(1, true).unwrap();
        assert_eq!(store.pick(1, &d).unwrap().0.name, "For Al-Noor");
        assert!(store.pick(1, &Document::new(1, Kind::SaleOrder)).is_none(), "a sale order has no template type");
    }

    #[test]
    fn export_then_import_adds_new_templates_and_reports_bad_items() {
        let store = store();
        seed_standard(&store, 1).unwrap();
        let text = store.export(1, None, true).unwrap();
        assert!(text.contains("\"dtpls\"") && text.contains("\"numbering\"") && text.contains("\"etpls\""));
        let (added, skipped) = store.import(1, None, &text).unwrap();
        assert_eq!(added, 10);
        assert!(skipped.is_empty(), "{skipped:?}");
        let all = store.list(1).unwrap();
        assert_eq!(all.len(), 20);
        assert!(all.iter().any(|t| t.name == "Standard invoice (imported)" && !t.is_default() && t.get("style.color") == "#1f4e8c"));
        let one = store.export(1, Some(&[all[0].id.unwrap()]), false).unwrap();
        assert!(!one.contains("etpls"));
        let (added, skipped) = store.import(1, None, r#"[{"doc": "Nonsense", "name": "x"}, 5, {"doc": "Receipt", "name": "Till slip", "page": {"size": "A5"}, "qr": true}]"#).unwrap();
        assert_eq!((added, skipped.len()), (1, 2));
        let slip = store.list(1).unwrap().into_iter().find(|t| t.name == "Till slip").unwrap();
        assert_eq!((slip.get("page.size"), slip.get("qr")), ("A5", "1"));
        assert!(store.import(1, None, "").is_err());
        assert!(store.import(1, None, "{").unwrap_err().to_string().contains("not valid JSON"));
        assert!(store.import(1, None, "{\"a\": 1}").unwrap_err().to_string().contains("No templates"));
    }

    #[test]
    fn print_options_follow_the_template_and_the_custom_page() {
        let mut t = Template::blank("Invoice", "T");
        t.set("page.size", "Custom");
        t.set("page.w", "100");
        t.set("page.h", "150");
        t.set("wm", "Custom");
        t.set("wmText", "SAMPLE");
        t.set("terms", "Pay soon");
        t.set("cf", "PO: {no}\nBy: {party}");
        let mut d = Document::new(1, Kind::SaleInvoice);
        d.number = "SI-1001".into();
        d.set("Customer", "CUS-1 · Al-Noor");
        let o = t.print_options(Some(&d));
        assert_eq!(o.page_mm(), (100.0, 150.0));
        assert_eq!(o.extra_lines, vec!["PO: SI-1001".to_string(), "By: Al-Noor".to_string()]);
        assert!(o.header.starts_with("Memonbooks Trading Pvt Ltd\nShop 14") && o.header.contains("NTN: 1234567-8"));
        let lines = document_print::document_lines(&d, &o);
        assert!(lines.iter().any(|l| l == "Pay soon") && lines.iter().any(|l| l.contains("Prepared by")));
        assert_eq!(document_print::watermark_for(&d, &o, chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap()), Some("SAMPLE".to_string()));
        let pdf = document_print::render(&d, &o, chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap());
        assert!(pdf.starts_with(b"%PDF"));
        let p = preview(&t, &d);
        assert_eq!((p.title.as_str(), p.watermark.as_str(), p.custom.len()), ("Sale Invoice", "SAMPLE", 2));
        t.set("lang", "French");
        assert_eq!(preview(&t, &d).title, "Facture");
    }

    #[test]
    fn a_record_saved_before_the_designer_still_loads_and_prints() {
        let store = store();
        let mut r = MasterRecord::new(1, ListKind::PrintTemplates);
        r.name = "Old".into();
        r.values[0] = "Receipt".into();
        r.values[1] = "Old header".into();
        r.values[6] = "A5".into();
        r.values[7] = "Landscape".into();
        store.lists.save(&r).unwrap();
        let t = &store.list(1).unwrap()[0];
        assert_eq!((t.get("hdr.company"), t.get("page.size"), t.get("page.orient"), t.version), ("Old header", "A5", "Landscape", 1));
        assert!(t.page_text().contains("A5 · Landscape"));
    }
}
