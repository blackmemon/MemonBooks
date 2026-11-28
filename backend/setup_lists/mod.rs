//! Business Setup (artifact `ML.taxr`, `taxc`, `acat`, `fa`, `terms`,
//! `depts`, `cc`, `cur`): the eight lists behind its tabs, described as data
//! (fields, columns, rules) and stored where the app already keeps them --
//! tax rates in `tax_rates`, fixed assets in `assets`, the other six in
//! `master_records`. The view only draws what this module returns, so the
//! rules (required, unique, range, "cost centers still use this
//! department") are tested here.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::accounting::accounting_rules::AccountType;
use crate::backend::accounting::chart_of_accounts::Account;
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::fixed_assets::asset_categories::AssetCategory;
use crate::backend::fixed_assets::assets::Asset;
use crate::backend::fixed_assets::depreciation::DepreciationMethod;
use crate::backend::master_lists::{ListKind, MasterListRepository, MasterRecord};
use crate::backend::repositories::fixed_asset_repository::FixedAssetRepository;
use crate::backend::repositories::tax_repository::TaxRepository;
use crate::backend::tax::tax_rates::{TaxDirection, TaxRate};
use crate::database::database::Database;
use rusqlite::{params, OptionalExtension};

/// The tabs of Business Setup, in the artifact's order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetupList {
    TaxRates,
    TaxCodes,
    AssetCategories,
    FixedAssets,
    PaymentTerms,
    Departments,
    CostCenters,
    Currencies,
}

pub const ALL: [SetupList; 8] = [
    SetupList::TaxRates,
    SetupList::TaxCodes,
    SetupList::AssetCategories,
    SetupList::FixedAssets,
    SetupList::PaymentTerms,
    SetupList::Departments,
    SetupList::CostCenters,
    SetupList::Currencies,
];

/// How a form field is entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text,
    Number,
    Date,
    Select,
}

/// Where a select field's choices come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Options {
    None,
    Fixed(&'static [&'static str]),
    /// The names of the active departments.
    Departments,
    /// The names of the active asset categories.
    AssetCategories,
}

/// One field of the Add/Edit form (the artifact's `fields` entry).
#[derive(Debug, Clone, Copy)]
pub struct Field {
    pub label: &'static str,
    pub kind: Kind,
    pub required: bool,
    pub unique: bool,
    pub range: Option<(f64, f64)>,
    pub options: Options,
}

const fn field(label: &'static str, kind: Kind, required: bool, unique: bool) -> Field {
    Field { label, kind, required, unique, range: None, options: Options::None }
}

const fn number(label: &'static str, min: f64, max: f64) -> Field {
    Field { label, kind: Kind::Number, required: true, unique: false, range: Some((min, max)), options: Options::None }
}

const fn select(label: &'static str, options: Options) -> Field {
    Field { label, kind: Kind::Select, required: true, unique: false, range: None, options }
}

const APPLIES: Options = Options::Fixed(&["Sales", "Purchase", "Both"]);

/// Where a column takes its text from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Id,
    Field(usize),
    Status,
}

/// One column of the list (the artifact's `col(...)`).
#[derive(Debug, Clone, Copy)]
pub struct Column {
    pub label: &'static str,
    pub source: Source,
    /// Right-aligned.
    pub numeric: bool,
    /// Shown as an amount.
    pub money: bool,
    /// Appended to the value (`%`).
    pub suffix: &'static str,
}

const fn col(label: &'static str, source: Source) -> Column {
    Column { label, source, numeric: false, money: false, suffix: "" }
}

const fn num_col(label: &'static str, source: Source, suffix: &'static str) -> Column {
    Column { label, source, numeric: true, money: false, suffix }
}

impl SetupList {
    pub fn title(self) -> &'static str {
        match self {
            Self::TaxRates => "Tax Rates",
            Self::TaxCodes => "Tax Codes",
            Self::AssetCategories => "Asset Categories",
            Self::FixedAssets => "Fixed Assets",
            Self::PaymentTerms => "Payment Terms",
            Self::Departments => "Departments",
            Self::CostCenters => "Cost Centers",
            Self::Currencies => "Currencies",
        }
    }

    /// `sing`: "Tax Rate".
    pub fn singular(self) -> &'static str {
        match self {
            Self::TaxRates => "Tax Rate",
            Self::TaxCodes => "Tax Code",
            Self::AssetCategories => "Asset Category",
            Self::FixedAssets => "Fixed Asset",
            Self::PaymentTerms => "Payment Term",
            Self::Departments => "Department",
            Self::CostCenters => "Cost Center",
            Self::Currencies => "Currency",
        }
    }

    /// The status words: `(active, inactive)`.
    pub fn statuses(self) -> (&'static str, &'static str) {
        match self {
            Self::FixedAssets => ("In use", "Disposed"),
            _ => ("Active", "Inactive"),
        }
    }

    pub fn fields(self) -> &'static [Field] {
        const TAX_RATES: [Field; 3] = [field("Rate Name", Kind::Text, true, true), number("Percentage", 0.0, 100.0), select("Applies To", APPLIES)];
        const TAX_CODES: [Field; 5] = [
            field("Code", Kind::Text, true, true),
            field("Description", Kind::Text, true, false),
            number("Rate %", 0.0, 100.0),
            select("Applies To", APPLIES),
            select("Tax Account", Options::Fixed(&["Output Tax", "Input Tax"])),
        ];
        const ASSET_CATEGORIES: [Field; 3] = [
            field("Category", Kind::Text, true, true),
            select("Depreciation Method", Options::Fixed(&["Straight line", "Reducing balance", "None"])),
            number("Rate per Year %", 0.0, 100.0),
        ];
        const FIXED_ASSETS: [Field; 4] = [
            field("Asset Name", Kind::Text, true, true),
            select("Category", Options::AssetCategories),
            Field { label: "Purchase Date", kind: Kind::Date, required: true, unique: false, range: None, options: Options::None },
            number("Cost", 0.0, 1e12),
        ];
        const PAYMENT_TERMS: [Field; 2] = [field("Name", Kind::Text, true, true), number("Days Until Due", 0.0, 365.0)];
        const DEPARTMENTS: [Field; 2] = [field("Code", Kind::Text, true, true), field("Name", Kind::Text, true, true)];
        const COST_CENTERS: [Field; 3] = [
            field("Code", Kind::Text, true, true),
            field("Name", Kind::Text, true, true),
            select("Department", Options::Departments),
        ];
        const CURRENCIES: [Field; 4] = [
            field("Code", Kind::Text, true, true),
            field("Name", Kind::Text, true, true),
            field("Symbol", Kind::Text, true, false),
            number("Rate to PKR", 0.0001, 1e9),
        ];
        match self {
            Self::TaxRates => &TAX_RATES,
            Self::TaxCodes => &TAX_CODES,
            Self::AssetCategories => &ASSET_CATEGORIES,
            Self::FixedAssets => &FIXED_ASSETS,
            Self::PaymentTerms => &PAYMENT_TERMS,
            Self::Departments => &DEPARTMENTS,
            Self::CostCenters => &COST_CENTERS,
            Self::Currencies => &CURRENCIES,
        }
    }

    pub fn columns(self) -> &'static [Column] {
        const TAX_RATES: [Column; 4] = [
            col("Rate Name", Source::Field(0)),
            num_col("Percentage", Source::Field(1), "%"),
            col("Applies To", Source::Field(2)),
            col("Status", Source::Status),
        ];
        const TAX_CODES: [Column; 6] = [
            col("Code", Source::Field(0)),
            col("Description", Source::Field(1)),
            num_col("Rate", Source::Field(2), "%"),
            col("Applies To", Source::Field(3)),
            col("Tax Account", Source::Field(4)),
            col("Status", Source::Status),
        ];
        const ASSET_CATEGORIES: [Column; 4] = [
            col("Category", Source::Field(0)),
            col("Depreciation Method", Source::Field(1)),
            num_col("Rate / Year", Source::Field(2), "%"),
            col("Status", Source::Status),
        ];
        const FIXED_ASSETS: [Column; 6] = [
            col("Asset No.", Source::Id),
            col("Name", Source::Field(0)),
            col("Category", Source::Field(1)),
            col("Purchase Date", Source::Field(2)),
            Column { label: "Cost", source: Source::Field(3), numeric: true, money: true, suffix: "" },
            col("Status", Source::Status),
        ];
        const PAYMENT_TERMS: [Column; 3] = [
            col("Name", Source::Field(0)),
            num_col("Days Until Due", Source::Field(1), ""),
            col("Status", Source::Status),
        ];
        const DEPARTMENTS: [Column; 3] = [col("Code", Source::Field(0)), col("Name", Source::Field(1)), col("Status", Source::Status)];
        const COST_CENTERS: [Column; 4] = [
            col("Code", Source::Field(0)),
            col("Name", Source::Field(1)),
            col("Department", Source::Field(2)),
            col("Status", Source::Status),
        ];
        const CURRENCIES: [Column; 5] = [
            col("Code", Source::Field(0)),
            col("Name", Source::Field(1)),
            col("Symbol", Source::Field(2)),
            num_col("Rate to PKR", Source::Field(3), ""),
            col("Status", Source::Status),
        ];
        match self {
            Self::TaxRates => &TAX_RATES,
            Self::TaxCodes => &TAX_CODES,
            Self::AssetCategories => &ASSET_CATEGORIES,
            Self::FixedAssets => &FIXED_ASSETS,
            Self::PaymentTerms => &PAYMENT_TERMS,
            Self::Departments => &DEPARTMENTS,
            Self::CostCenters => &COST_CENTERS,
            Self::Currencies => &CURRENCIES,
        }
    }

    /// Which field names the record (the artifact's `r.name||r.code`).
    fn name_field(self) -> usize {
        match self {
            Self::Departments | Self::CostCenters | Self::Currencies => 1,
            _ => 0,
        }
    }

    /// What names a record in the drawer and the preview.
    pub fn name_of(self, record: &SetupRecord) -> String {
        record.values.get(self.name_field()).cloned().unwrap_or_default()
    }

    fn master(self) -> Option<ListKind> {
        match self {
            Self::TaxCodes => Some(ListKind::TaxCodes),
            Self::AssetCategories => Some(ListKind::AssetCategories),
            Self::PaymentTerms => Some(ListKind::PaymentTerms),
            Self::Departments => Some(ListKind::Departments),
            Self::CostCenters => Some(ListKind::CostCenters),
            Self::Currencies => Some(ListKind::Currencies),
            Self::TaxRates | Self::FixedAssets => None,
        }
    }

}

/// One row of a list, whatever table it is kept in.
#[derive(Debug, Clone, PartialEq)]
pub struct SetupRecord {
    pub id: Option<i64>,
    /// `TR-01`, `FA-001`, `PT-01`, `USD`.
    pub display_id: String,
    /// One value per [`SetupList::fields`] entry.
    pub values: Vec<String>,
    pub active: bool,
}

impl SetupRecord {
    pub fn is_active(&self) -> bool {
        self.active
    }
}

/// What a column shows for a record.
pub fn cell(list: SetupList, record: &SetupRecord, column: &Column) -> String {
    match column.source {
        Source::Id => record.display_id.clone(),
        Source::Status => {
            let (on, off) = list.statuses();
            if record.active { on } else { off }.to_string()
        }
        Source::Field(i) => {
            let value = record.values.get(i).cloned().unwrap_or_default();
            if value.is_empty() {
                value
            } else {
                format!("{value}{}", column.suffix)
            }
        }
    }
}

/// The drawer's and the preview's key/value lines: every field, then
/// `Created` (the artifact's default `mlInfo`).
pub fn info(list: SetupList, record: &SetupRecord) -> Vec<(String, String)> {
    let mut lines: Vec<(String, String)> = list
        .fields()
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let v = record.values.get(i).cloned().unwrap_or_default();
            (f.label.to_string(), if v.is_empty() { "—".to_string() } else { v })
        })
        .collect();
    lines.push(("Created".to_string(), "—".to_string()));
    lines
}

/// A number as typed (commas and spaces allowed), or `None`.
pub fn parse_number(text: &str) -> Option<Decimal> {
    let cleaned: String = text.chars().filter(|c| !c.is_whitespace() && *c != ',').collect();
    cleaned.parse::<Decimal>().ok()
}

fn plain(value: Decimal) -> String {
    value.normalize().to_string()
}

/// What changing the status of a selection did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StatusOutcome {
    pub changed: usize,
    /// Why a record was kept as it is, one line each.
    pub kept: Vec<String>,
}

pub struct SetupLists {
    db: Database,
    company_id: i64,
}

type Errors = Vec<String>;

fn err_text(e: AppError) -> Errors {
    vec![e.to_string()]
}

impl SetupLists {
    pub fn new(db: Database, company_id: i64) -> Self {
        Self { db, company_id }
    }

    fn masters(&self) -> MasterListRepository {
        MasterListRepository::new(self.db.clone())
    }

    pub fn load(&self, list: SetupList) -> AppResult<Vec<SetupRecord>> {
        match list {
            SetupList::TaxRates => Ok(TaxRepository::new(self.db.clone())
                .list_tax_rates_for_company(self.company_id)?
                .into_iter()
                .enumerate()
                .map(|(i, r)| SetupRecord {
                    id: r.id,
                    display_id: format!("TR-{:02}", i + 1),
                    values: vec![r.name.clone(), plain(r.rate_percent), r.applies_label().to_string()],
                    active: r.is_active,
                })
                .collect()),
            SetupList::FixedAssets => self.load_assets(),
            other => {
                let kind = other.master().expect("a master list");
                Ok(self.masters().list(self.company_id, kind)?.into_iter().map(|m| from_master(other, &m)).collect())
            }
        }
    }

    fn load_assets(&self) -> AppResult<Vec<SetupRecord>> {
        self.db.with_connection(|c| {
            let mut q = c.prepare(
                "SELECT a.id, a.name, c.name, a.acquisition_date, a.acquisition_cost, a.is_disposed
                 FROM assets a JOIN asset_categories c ON c.id = a.category_id
                 WHERE a.company_id = ?1 ORDER BY a.id",
            )?;
            let rows = q
                .query_map(params![self.company_id], |r| {
                    let id: i64 = r.get(0)?;
                    let cost: String = r.get(4)?;
                    let disposed: bool = r.get(5)?;
                    Ok(SetupRecord {
                        id: Some(id),
                        display_id: format!("FA-{id:03}"),
                        values: vec![
                            r.get(1)?,
                            r.get(2)?,
                            r.get::<_, String>(3)?,
                            plain(cost.parse().unwrap_or_default()),
                        ],
                        active: !disposed,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
    }

    /// The choices of a select field.
    pub fn options(&self, options: Options) -> Vec<String> {
        match options {
            Options::None => Vec::new(),
            Options::Fixed(list) => list.iter().map(|s| s.to_string()).collect(),
            Options::Departments => self.active_names(SetupList::Departments),
            Options::AssetCategories => self.active_names(SetupList::AssetCategories),
        }
    }

    fn active_names(&self, list: SetupList) -> Vec<String> {
        self.load(list)
            .unwrap_or_default()
            .into_iter()
            .filter(|r| r.active)
            .map(|r| list.name_of(&r))
            .collect()
    }

    /// The values a new record starts with: 0 for numbers, today for dates,
    /// the first choice for selects (the artifact's `mlEdit`).
    pub fn defaults(&self, list: SetupList, today: NaiveDate) -> Vec<String> {
        list.fields()
            .iter()
            .map(|f| match f.kind {
                Kind::Number => "0".to_string(),
                Kind::Date => today.to_string(),
                Kind::Select => self.options(f.options).into_iter().next().unwrap_or_default(),
                Kind::Text => String::new(),
            })
            .collect()
    }

    /// The artifact's `mlSave` checks: the messages, or the cleaned values.
    pub fn check(&self, list: SetupList, id: Option<i64>, values: &[String], active: bool) -> Result<Vec<String>, Errors> {
        let mut errors = Vec::new();
        let mut cleaned = Vec::new();
        let existing = self.load(list).unwrap_or_default();
        for (i, f) in list.fields().iter().enumerate() {
            let raw = values.get(i).map(|v| v.trim().to_string()).unwrap_or_default();
            match f.kind {
                Kind::Number => match parse_number(&raw) {
                    None => {
                        if f.required {
                            errors.push(format!("{} is required.", f.label));
                        }
                        cleaned.push("0".to_string());
                    }
                    Some(n) => {
                        if n < Decimal::ZERO {
                            errors.push(format!("{} cannot be negative.", f.label));
                        }
                        if let Some((lo, hi)) = f.range {
                            let (n_f, lo_f) = (n.to_string().parse::<f64>().unwrap_or(0.0), lo);
                            if n_f < lo_f || n_f > hi {
                                errors.push(format!("{} must be between {} and {}.", f.label, range_text(lo), range_text(hi)));
                            }
                        }
                        cleaned.push(plain(n));
                    }
                },
                Kind::Date => {
                    if raw.is_empty() {
                        if f.required {
                            errors.push(format!("{} is required.", f.label));
                        }
                    } else if NaiveDate::parse_from_str(&raw, "%Y-%m-%d").is_err() {
                        errors.push(format!("{} must be a date (YYYY-MM-DD).", f.label));
                    }
                    cleaned.push(raw);
                }
                Kind::Text | Kind::Select => {
                    if raw.is_empty() && f.required {
                        errors.push(format!("{} is required.", f.label));
                    }
                    if f.unique
                        && !raw.is_empty()
                        && existing.iter().any(|r| r.id != id && r.values.get(i).is_some_and(|v| v.eq_ignore_ascii_case(&raw)))
                    {
                        errors.push(format!("{} \"{}\" is already used.", f.label, raw));
                    }
                    cleaned.push(raw);
                }
            }
        }
        if list == SetupList::Departments && id.is_some() && !active {
            let name = existing.iter().find(|r| r.id == id).map(|r| list.name_of(r)).unwrap_or_default();
            if self.cost_centers_use(&name) {
                errors.push("Cost centers still use this department. Move them first.".to_string());
            }
        }
        if errors.is_empty() {
            Ok(cleaned)
        } else {
            Err(errors)
        }
    }

    fn cost_centers_use(&self, department: &str) -> bool {
        self.load(SetupList::CostCenters)
            .unwrap_or_default()
            .iter()
            .any(|c| c.active && c.values.get(2).is_some_and(|d| d == department))
    }

    /// Adds (`id` is `None`) or changes a record.
    pub fn save(&self, list: SetupList, id: Option<i64>, values: &[String], active: bool, today: NaiveDate) -> Result<SetupRecord, Errors> {
        let values = self.check(list, id, values, active)?;
        match list {
            SetupList::TaxRates => self.save_tax_rate(id, &values, active),
            SetupList::FixedAssets => self.save_asset(id, &values, active, today),
            other => self.save_master(other, id, &values, active),
        }
    }

    fn save_master(&self, list: SetupList, id: Option<i64>, values: &[String], active: bool) -> Result<SetupRecord, Errors> {
        let kind = list.master().expect("a master list");
        let repo = self.masters();
        let mut record = match id {
            Some(id) => repo
                .list(self.company_id, kind)
                .map_err(err_text)?
                .into_iter()
                .find(|r| r.id == Some(id))
                .ok_or_else(|| vec!["That record no longer exists.".to_string()])?,
            None => MasterRecord::new(self.company_id, kind),
        };
        to_master(list, values, &mut record);
        record.status = if active { "Active" } else { "Archived" }.to_string();
        let saved = repo.save(&record).map_err(err_text)?;
        Ok(from_master(list, &saved))
    }

    fn save_tax_rate(&self, id: Option<i64>, values: &[String], active: bool) -> Result<SetupRecord, Errors> {
        let repo = TaxRepository::new(self.db.clone());
        let percent = parse_number(&values[1]).unwrap_or_default();
        let applies = values[2].clone();
        let direction = if applies == "Purchase" { TaxDirection::Input } else { TaxDirection::Output };
        let stored_applies = if applies == "Both" { "Both".to_string() } else { String::new() };
        let saved = match id {
            Some(id) => {
                let mut rate = repo.get_tax_rate(id).map_err(err_text)?;
                if rate.direction != direction {
                    rate.gl_account_id = self.tax_account(direction).map_err(err_text)?;
                }
                rate.name = values[0].clone();
                rate.rate_percent = percent;
                rate.direction = direction;
                rate.applies_to = stored_applies;
                rate.is_active = active;
                repo.update_tax_rate(&rate).map_err(err_text)?;
                rate
            }
            None => {
                let account = self.tax_account(direction).map_err(err_text)?;
                let mut rate = TaxRate::new(self.company_id, values[0].clone(), percent, direction, account);
                rate.applies_to = stored_applies;
                rate.is_active = active;
                repo.create_tax_rate(&rate).map_err(err_text)?
            }
        };
        // Numbered by position, like the other lists.
        let all = self.load(SetupList::TaxRates).map_err(err_text)?;
        all.into_iter().find(|r| r.id == saved.id).ok_or_else(|| vec!["The tax rate was not saved.".to_string()])
    }

    /// The GL account a new tax rate posts to: the one other rates of the
    /// same direction use, else a "tax" account of the chart.
    fn tax_account(&self, direction: TaxDirection) -> AppResult<i64> {
        let repo = TaxRepository::new(self.db.clone());
        if let Some(rate) = repo.list_tax_rates_for_company(self.company_id)?.into_iter().find(|r| r.direction == direction) {
            return Ok(rate.gl_account_id);
        }
        let wanted = match direction {
            TaxDirection::Output => ["%payable%", "%output%"],
            TaxDirection::Input => ["%recoverable%", "%input%"],
        };
        let found = self.account_like(&["%tax%"], Some(&wanted))?.or(self.account_like(&["%tax%"], None)?);
        found.ok_or_else(|| AppError::Validation("Add a tax account to the chart of accounts first.".into()))
    }

    /// The first active account whose name matches every `all` pattern and
    /// one of `any`.
    fn account_like(&self, all: &[&str], any: Option<&[&str]>) -> AppResult<Option<i64>> {
        self.db.with_connection(|c| {
            let mut sql = String::from("SELECT id FROM accounts WHERE company_id = ?1 AND status = 'Active'");
            let mut args: Vec<String> = Vec::new();
            for pattern in all {
                args.push(pattern.to_string());
                sql.push_str(&format!(" AND lower(account_name) LIKE ?{}", args.len() + 1));
            }
            if let Some(any) = any {
                let parts: Vec<String> = any
                    .iter()
                    .map(|p| {
                        args.push(p.to_string());
                        format!("lower(account_name) LIKE ?{}", args.len() + 1)
                    })
                    .collect();
                sql.push_str(&format!(" AND ({})", parts.join(" OR ")));
            }
            sql.push_str(" ORDER BY account_code LIMIT 1");
            let mut bound: Vec<&dyn rusqlite::ToSql> = vec![&self.company_id];
            for a in &args {
                bound.push(a);
            }
            Ok(c.query_row(&sql, bound.as_slice(), |r| r.get(0)).optional()?)
        })
    }

    fn save_asset(&self, id: Option<i64>, values: &[String], active: bool, today: NaiveDate) -> Result<SetupRecord, Errors> {
        let _ = today;
        let date = NaiveDate::parse_from_str(&values[2], "%Y-%m-%d").map_err(|_| vec!["Purchase Date must be a date (YYYY-MM-DD).".to_string()])?;
        let cost = parse_number(&values[3]).unwrap_or_default();
        let category_id = self.ensure_category(&values[1]).map_err(err_text)?;
        let repo = FixedAssetRepository::new(self.db.clone());
        let saved_id = match id {
            Some(id) => {
                let asset = repo.get_asset(id).map_err(err_text)?;
                if asset.is_disposed && active {
                    return Err(vec!["A disposed asset cannot be put back in use.".to_string()]);
                }
                if asset.acquisition_cost != cost || asset.acquisition_date != date {
                    return Err(vec!["Cost and purchase date are fixed once the purchase is posted. Correct them with a journal entry.".into()]);
                }
                self.db
                    .with_connection(|c| {
                        c.execute("UPDATE assets SET name = ?1, category_id = ?2 WHERE id = ?3", params![values[0], category_id, id])?;
                        Ok(())
                    })
                    .map_err(err_text)?;
                if !asset.is_disposed && !active {
                    self.dispose_asset(id).map_err(err_text)?;
                }
                id
            }
            None => {
                let category = repo.get_category(category_id).map_err(err_text)?;
                let mut asset = Asset::new(self.company_id, category_id, values[0].clone(), date, cost, Decimal::ZERO, category.default_useful_life_years);
                asset.method = category.default_method;
                let payment = self
                    .account_like(&["cash"], None)
                    .map_err(err_text)?
                    .ok_or_else(|| vec!["Add a Cash account to the chart of accounts first; the purchase is paid from it.".to_string()])?;
                let (saved, _) = repo.acquire_asset(&asset, payment).map_err(err_text)?;
                saved.id.unwrap_or_default()
            }
        };
        self.load_assets()
            .map_err(err_text)?
            .into_iter()
            .find(|r| r.id == Some(saved_id))
            .ok_or_else(|| vec!["The asset was not saved.".to_string()])
    }

    /// Sets an asset Disposed: writes it off today (no proceeds) against the
    /// chart's "Gain/Loss on Disposal" account, made on first use.
    fn dispose_asset(&self, id: i64) -> AppResult<()> {
        let cash = self
            .account_like(&["cash"], None)?
            .ok_or_else(|| AppError::Validation("Add a Cash account to the chart of accounts first.".into()))?;
        let gain_loss = match self.account_like(&["%disposal%"], None)? {
            Some(found) => found,
            None => {
                let repo = AccountingRepository::new(self.db.clone());
                let account = Account::new(self.company_id, "7900", "Gain/Loss on Disposal", AccountType::Expense);
                repo.create_account(&account)?.id.unwrap_or_default()
            }
        };
        let today = chrono::Local::now().date_naive();
        FixedAssetRepository::new(self.db.clone()).dispose_asset(id, today, Decimal::ZERO, cash, gain_loss)?;
        Ok(())
    }

    /// The accounting category behind an asset category of the list: made
    /// on first use from the list's method and rate, posting to the chart's
    /// fixed-asset, accumulated-depreciation and depreciation accounts.
    fn ensure_category(&self, name: &str) -> AppResult<i64> {
        let found: Option<i64> = self.db.with_connection(|c| {
            Ok(c.query_row(
                "SELECT id FROM asset_categories WHERE company_id = ?1 AND lower(name) = lower(?2)",
                params![self.company_id, name],
                |r| r.get(0),
            )
            .optional()?)
        })?;
        if let Some(id) = found {
            return Ok(id);
        }
        let master = self
            .masters()
            .list(self.company_id, ListKind::AssetCategories)?
            .into_iter()
            .find(|r| r.name.eq_ignore_ascii_case(name));
        let (method_text, rate) = master
            .map(|m| (m.values.first().cloned().unwrap_or_default(), m.values.get(1).and_then(|v| parse_number(v)).unwrap_or_default()))
            .unwrap_or_default();
        let hundred = Decimal::from(100);
        let life = if rate > Decimal::ZERO { (hundred / rate).round().to_string().parse::<u32>().unwrap_or(5).clamp(1, 100) } else { 5 };
        let method = if method_text == "Reducing balance" && rate > Decimal::ZERO {
            DepreciationMethod::DecliningBalance { rate: rate / hundred }
        } else {
            DepreciationMethod::StraightLine
        };
        let needle = format!("%{}%", name.to_lowercase());
        let asset_account = self
            .db
            .with_connection(|c| {
                Ok(c.query_row(
                    "SELECT id FROM accounts WHERE company_id = ?1 AND status = 'Active' AND lower(account_name) NOT LIKE 'accumulated%'
                     AND (lower(account_name) LIKE ?2 OR account_code LIKE '13%') ORDER BY (lower(account_name) LIKE ?2) DESC, account_code LIMIT 1",
                    params![self.company_id, needle],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?)
            })?
            .ok_or_else(|| AppError::Validation("The chart of accounts has no fixed-asset account yet.".into()))?;
        let accumulated = self
            .db
            .with_connection(|c| {
                Ok(c.query_row(
                    "SELECT id FROM accounts WHERE company_id = ?1 AND status = 'Active' AND lower(account_name) LIKE 'accumulated depreciation%'
                     ORDER BY (lower(account_name) LIKE ?2) DESC, account_code LIMIT 1",
                    params![self.company_id, needle],
                    |r| r.get::<_, i64>(0),
                )
                .optional()?)
            })?
            .ok_or_else(|| AppError::Validation("The chart of accounts has no Accumulated Depreciation account yet.".into()))?;
        let expense = self
            .account_like(&["depreciation%"], None)?
            .or(self.account_like(&["%depreciation%expense%"], None)?)
            .ok_or_else(|| AppError::Validation("The chart of accounts has no Depreciation Expense account yet.".into()))?;
        let mut category = AssetCategory::new(self.company_id, name, asset_account, accumulated, expense, life);
        category.default_method = method;
        Ok(FixedAssetRepository::new(self.db.clone()).create_category(&category)?.id.unwrap_or_default())
    }

    /// Set the selected records active (`true`) or inactive (`false`), keeping
    /// those that must not change (the artifact's `mlBulk`).
    pub fn set_active(&self, list: SetupList, ids: &[i64], active: bool) -> StatusOutcome {
        let mut out = StatusOutcome::default();
        let records = self.load(list).unwrap_or_default();
        for id in ids {
            let Some(record) = records.iter().find(|r| r.id == Some(*id)) else { continue };
            if record.active == active {
                continue;
            }
            let name = list.name_of(record);
            let result = match list {
                SetupList::FixedAssets => self.write_status(list, record, active).map_err(|e| vec![format!("{name}: {}", e.join(" "))]),
                SetupList::Departments if !active && self.cost_centers_use(&name) => {
                    Err(vec![format!("{name}: Cost centers still use this department. Move them first")])
                }
                _ => self
                    .write_status(list, record, active)
                    .map_err(|e| vec![format!("{name}: {}", e.join(" "))]),
            };
            match result {
                Ok(()) => out.changed += 1,
                Err(mut why) => out.kept.append(&mut why),
            }
        }
        out
    }

    fn write_status(&self, list: SetupList, record: &SetupRecord, active: bool) -> Result<(), Errors> {
        let id = record.id.ok_or_else(|| vec!["unsaved".to_string()])?;
        match list {
            SetupList::TaxRates => {
                let repo = TaxRepository::new(self.db.clone());
                let mut rate = repo.get_tax_rate(id).map_err(err_text)?;
                rate.is_active = active;
                repo.update_tax_rate(&rate).map_err(err_text)
            }
            SetupList::FixedAssets => {
                if active {
                    Err(vec!["A disposed asset cannot be put back in use.".to_string()])
                } else {
                    self.dispose_asset(id).map_err(err_text)
                }
            }
            other => {
                let kind = other.master().expect("a master list");
                let repo = self.masters();
                let mut m = repo
                    .list(self.company_id, kind)
                    .map_err(err_text)?
                    .into_iter()
                    .find(|r| r.id == Some(id))
                    .ok_or_else(|| vec!["That record no longer exists.".to_string()])?;
                m.status = if active { "Active" } else { "Archived" }.to_string();
                repo.save(&m).map(|_| ()).map_err(err_text)
            }
        }
    }
}

fn range_text(n: f64) -> String {
    if n >= 1e12 {
        "1000000000000".to_string()
    } else if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

/// A master record as the list shows it.
fn from_master(list: SetupList, m: &MasterRecord) -> SetupRecord {
    let v = |i: usize| m.values.get(i).cloned().unwrap_or_default();
    let values = match list {
        SetupList::TaxCodes => vec![m.code.clone(), v(0), v(1), v(2), v(3)],
        SetupList::AssetCategories => vec![m.name.clone(), v(0), v(1)],
        SetupList::PaymentTerms => vec![m.name.clone(), v(0)],
        SetupList::Departments => vec![m.code.clone(), m.name.clone()],
        SetupList::CostCenters => vec![m.code.clone(), m.name.clone(), v(0)],
        SetupList::Currencies => vec![m.code.clone(), m.name.clone(), v(0), v(1)],
        SetupList::TaxRates | SetupList::FixedAssets => Vec::new(),
    };
    SetupRecord {
        id: m.id,
        display_id: m.code.clone(),
        values,
        active: m.is_active(),
    }
}

/// The form's values written onto a master record (other values, such as a
/// department's headcount, stay as they were).
fn to_master(list: SetupList, values: &[String], m: &mut MasterRecord) {
    let set = |m: &mut MasterRecord, i: usize, v: &str| {
        if m.values.len() <= i {
            m.values.resize(i + 1, String::new());
        }
        m.values[i] = v.to_string();
    };
    match list {
        SetupList::TaxCodes => {
            m.code = values[0].clone();
            m.name = values[0].clone();
            for (i, v) in values[1..].iter().enumerate() {
                set(m, i, v);
            }
        }
        SetupList::AssetCategories => {
            m.name = values[0].clone();
            set(m, 0, &values[1]);
            set(m, 1, &values[2]);
        }
        SetupList::PaymentTerms => {
            m.name = values[0].clone();
            set(m, 0, &values[1]);
        }
        SetupList::Departments => {
            m.code = values[0].clone();
            m.name = values[1].clone();
        }
        SetupList::CostCenters => {
            m.code = values[0].clone();
            m.name = values[1].clone();
            set(m, 0, &values[2]);
        }
        SetupList::Currencies => {
            m.code = values[0].clone();
            m.name = values[1].clone();
            set(m, 0, &values[2]);
            set(m, 1, &values[3]);
        }
        SetupList::TaxRates | SetupList::FixedAssets => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lists() -> SetupLists {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR')", [])?;
            for (code, name) in [
                ("1000", "Cash"),
                ("1320", "Plant & Machinery"),
                ("1390", "Accumulated Depreciation - Equipment"),
                ("2200", "Sales Tax Payable"),
                ("1150", "Sales Tax Recoverable (Input)"),
                ("6080", "Depreciation Expense"),
            ] {
                c.execute("INSERT INTO accounts(company_id, account_code, account_name, account_type) VALUES (1, ?1, ?2, 'asset')", params![code, name])?;
            }
            c.execute(
                "INSERT INTO fiscal_periods (company_id, name, start_date, end_date, status) VALUES (1, 'All', '2000-01-01', '2099-12-31', 'open')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        SetupLists::new(db, 1)
    }

    fn day() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 1, 5).unwrap()
    }

    fn v(values: &[&str]) -> Vec<String> {
        values.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn every_list_has_matching_fields_and_columns() {
        for list in ALL {
            assert!(!list.fields().is_empty());
            for c in list.columns() {
                if let Source::Field(i) = c.source {
                    assert!(i < list.fields().len(), "{} column {}", list.title(), c.label);
                }
            }
            assert_eq!(list.columns().last().unwrap().source, Source::Status);
        }
    }

    #[test]
    fn a_tax_rate_for_both_sales_and_purchase_is_kept_and_listed_as_both() {
        let s = lists();
        let saved = s.save(SetupList::TaxRates, None, &v(&["GST 18%", "18", "Both"]), true, day()).unwrap();
        assert_eq!(saved.values, v(&["GST 18%", "18", "Both"]));
        assert_eq!(saved.display_id, "TR-01");
        let purchase = s.save(SetupList::TaxRates, None, &v(&["Reduced 5%", "5", "Purchase"]), true, day()).unwrap();
        assert_eq!(purchase.values[2], "Purchase");
        let all = s.load(SetupList::TaxRates).unwrap();
        assert_eq!(all.len(), 2);
        // An existing rate can change what it applies to.
        let changed = s.save(SetupList::TaxRates, saved.id, &v(&["GST 18%", "17.5", "Sales"]), true, day()).unwrap();
        assert_eq!(changed.values, v(&["GST 18%", "17.5", "Sales"]));
    }

    #[test]
    fn the_form_checks_required_unique_and_range_like_the_artifact() {
        let s = lists();
        s.save(SetupList::TaxRates, None, &v(&["GST", "18", "Sales"]), true, day()).unwrap();
        let errors = s.check(SetupList::TaxRates, None, &v(&["gst", "101", "Sales"]), true).unwrap_err();
        assert!(errors.contains(&"Rate Name \"gst\" is already used.".to_string()));
        assert!(errors.contains(&"Percentage must be between 0 and 100.".to_string()));
        let errors = s.check(SetupList::TaxRates, None, &v(&["", "-1", ""]), true).unwrap_err();
        assert!(errors.contains(&"Rate Name is required.".to_string()));
        assert!(errors.contains(&"Percentage cannot be negative.".to_string()));
        assert!(errors.contains(&"Applies To is required.".to_string()));
        // The record being edited does not clash with itself.
        let id = s.load(SetupList::TaxRates).unwrap()[0].id;
        assert!(s.check(SetupList::TaxRates, id, &v(&["GST", "18", "Sales"]), true).is_ok());
    }

    #[test]
    fn departments_and_cost_centers_use_the_typed_code_and_guard_each_other() {
        let s = lists();
        let dept = s.save(SetupList::Departments, None, &v(&["SAL", "Sales"]), true, day()).unwrap();
        assert_eq!(dept.display_id, "SAL");
        assert_eq!(dept.values, v(&["SAL", "Sales"]));
        assert_eq!(s.options(Options::Departments), v(&["Sales"]));
        let cc = s.save(SetupList::CostCenters, None, &v(&["CC1", "Front desk", "Sales"]), true, day()).unwrap();
        assert_eq!(cc.values, v(&["CC1", "Front desk", "Sales"]));
        // The department cannot go inactive while an active cost center uses it.
        let errors = s.save(SetupList::Departments, dept.id, &v(&["SAL", "Sales"]), false, day()).unwrap_err();
        assert_eq!(errors, v(&["Cost centers still use this department. Move them first."]));
        let out = s.set_active(SetupList::Departments, &[dept.id.unwrap()], false);
        assert_eq!(out.changed, 0);
        assert_eq!(out.kept.len(), 1);
        // Once the cost center is inactive it may.
        assert_eq!(s.set_active(SetupList::CostCenters, &[cc.id.unwrap()], false).changed, 1);
        assert_eq!(s.set_active(SetupList::Departments, &[dept.id.unwrap()], false).changed, 1);
        assert!(!s.load(SetupList::Departments).unwrap()[0].active);
        assert!(s.options(Options::Departments).is_empty());
    }

    #[test]
    fn editing_a_department_keeps_what_the_form_does_not_show() {
        let s = lists();
        let repo = MasterListRepository::new(s.db.clone());
        let mut m = MasterRecord::new(1, ListKind::Departments);
        m.name = "Sales".into();
        m.values = vec!["4".into()];
        let saved = repo.save(&m).unwrap();
        let shown = s.load(SetupList::Departments).unwrap();
        assert_eq!(shown[0].values, vec![saved.code.clone(), "Sales".to_string()]);
        s.save(SetupList::Departments, saved.id, &[saved.code.clone(), "Sales & Marketing".into()], true, day()).unwrap();
        let again = repo.list(1, ListKind::Departments).unwrap();
        assert_eq!(again[0].name, "Sales & Marketing");
        assert_eq!(again[0].values[0], "4");
    }

    #[test]
    fn tax_codes_payment_terms_asset_categories_and_currencies_round_trip() {
        let s = lists();
        let code = s.save(SetupList::TaxCodes, None, &v(&["GST18", "General sales tax", "18", "Both", "Output Tax"]), true, day()).unwrap();
        assert_eq!(code.values, v(&["GST18", "General sales tax", "18", "Both", "Output Tax"]));
        let term = s.save(SetupList::PaymentTerms, None, &v(&["Net 30", "30"]), true, day()).unwrap();
        assert_eq!(term.display_id, "PT-01");
        assert_eq!(term.values, v(&["Net 30", "30"]));
        let cat = s.save(SetupList::AssetCategories, None, &v(&["Machinery", "Straight line", "10"]), true, day()).unwrap();
        assert_eq!(cat.values, v(&["Machinery", "Straight line", "10"]));
        let cur = s.save(SetupList::Currencies, None, &v(&["USD", "US Dollar", "$", "280.5"]), true, day()).unwrap();
        assert_eq!(cur.display_id, "USD");
        assert_eq!(cur.values, v(&["USD", "US Dollar", "$", "280.5"]));
        // The code can change; the record stays the same one.
        let renamed = s.save(SetupList::Currencies, cur.id, &v(&["USX", "US Dollar", "$", "281"]), true, day()).unwrap();
        assert_eq!(renamed.id, cur.id);
        assert_eq!(renamed.display_id, "USX");
        assert_eq!(s.load(SetupList::Currencies).unwrap().len(), 1);
    }

    #[test]
    fn a_fixed_asset_is_bought_in_the_ledger_and_only_its_name_and_category_change_after() {
        let s = lists();
        s.save(SetupList::AssetCategories, None, &v(&["Machinery", "Straight line", "10"]), true, day()).unwrap();
        s.save(SetupList::AssetCategories, None, &v(&["Vehicles", "Reducing balance", "20"]), true, day()).unwrap();
        assert_eq!(s.options(Options::AssetCategories), v(&["Machinery", "Vehicles"]));
        let asset = s.save(SetupList::FixedAssets, None, &v(&["Cutting Machine", "Machinery", "2024-02-10", "350000"]), true, day()).unwrap();
        assert_eq!(asset.display_id, format!("FA-{:03}", asset.id.unwrap()));
        assert_eq!(asset.values, v(&["Cutting Machine", "Machinery", "2024-02-10", "350000"]));
        assert!(asset.active);
        let renamed = s.save(SetupList::FixedAssets, asset.id, &v(&["Cutter", "Vehicles", "2024-02-10", "350000"]), true, day()).unwrap();
        assert_eq!(renamed.values[0], "Cutter");
        assert_eq!(renamed.values[1], "Vehicles");
        let errors = s.save(SetupList::FixedAssets, asset.id, &v(&["Cutter", "Vehicles", "2024-02-10", "1"]), true, day()).unwrap_err();
        assert!(errors[0].contains("fixed once the purchase is posted"));
        // The purchase posted: cash credited, the asset account debited.
        let (debit, credit): (String, String) = s
            .db
            .with_connection(|c| {
                Ok(c.query_row("SELECT SUM(CAST(debit AS REAL)), SUM(CAST(credit AS REAL)) FROM transaction_lines", [], |r| {
                    Ok((r.get::<_, f64>(0)?.to_string(), r.get::<_, f64>(1)?.to_string()))
                })?)
            })
            .unwrap();
        assert_eq!(debit, credit);
        // Setting it Disposed writes it off; it cannot come back into use.
        let out = s.set_active(SetupList::FixedAssets, &[asset.id.unwrap()], false);
        assert_eq!(out.changed, 1, "{:?}", out.kept);
        assert!(!s.load(SetupList::FixedAssets).unwrap()[0].active);
        let again = s.set_active(SetupList::FixedAssets, &[asset.id.unwrap()], true);
        assert_eq!(again.changed, 0);
        let errors = s.save(SetupList::FixedAssets, asset.id, &v(&["Cutter", "Vehicles", "2024-02-10", "350000"]), true, day()).unwrap_err();
        assert!(errors[0].contains("cannot be put back"));
        let (debit, credit): (f64, f64) = s
            .db
            .with_connection(|c| Ok(c.query_row("SELECT SUM(CAST(debit AS REAL)), SUM(CAST(credit AS REAL)) FROM transaction_lines", [], |r| Ok((r.get(0)?, r.get(1)?)))?))
            .unwrap();
        assert_eq!(debit, credit);
    }

    #[test]
    fn a_fixed_asset_with_a_bad_date_or_no_category_says_why() {
        let s = lists();
        let errors = s.check(SetupList::FixedAssets, None, &v(&["Van", "", "10/02/2024", "5"]), true).unwrap_err();
        assert!(errors.contains(&"Category is required.".to_string()));
        assert!(errors.contains(&"Purchase Date must be a date (YYYY-MM-DD).".to_string()));
    }

    #[test]
    fn defaults_start_numbers_at_zero_dates_today_and_selects_at_the_first_choice() {
        let s = lists();
        assert_eq!(s.defaults(SetupList::TaxRates, day()), v(&["", "0", "Sales"]));
        assert_eq!(s.defaults(SetupList::FixedAssets, day()), v(&["", "", "2026-01-05", "0"]));
        assert_eq!(s.defaults(SetupList::TaxCodes, day()), v(&["", "", "0", "Sales", "Output Tax"]));
    }

    #[test]
    fn cells_and_info_follow_the_artifacts_columns() {
        let rec = SetupRecord { id: Some(1), display_id: "TR-01".into(), values: v(&["GST 18%", "18", "Both"]), active: true };
        let cells: Vec<String> = SetupList::TaxRates.columns().iter().map(|c| cell(SetupList::TaxRates, &rec, c)).collect();
        assert_eq!(cells, v(&["GST 18%", "18%", "Both", "Active"]));
        let info = info(SetupList::TaxRates, &rec);
        assert_eq!(info.len(), 4);
        assert_eq!(info[3], ("Created".to_string(), "—".to_string()));
        let asset = SetupRecord { id: Some(4), display_id: "FA-004".into(), values: v(&["Old Unit", "Machinery", "2019-01-05", "80000"]), active: false };
        assert_eq!(cell(SetupList::FixedAssets, &asset, &SetupList::FixedAssets.columns()[5]), "Disposed");
    }

    #[test]
    fn numbers_may_carry_commas_and_the_old_tax_rate_rows_keep_working() {
        assert_eq!(parse_number("1,250.50"), Some("1250.50".parse().unwrap()));
        assert_eq!(parse_number("abc"), None);
        let s = lists();
        let repo = TaxRepository::new(s.db.clone());
        let account = s.tax_account(TaxDirection::Output).unwrap();
        repo.create_tax_rate(&TaxRate::new(1, "Old rate", "15".parse().unwrap(), TaxDirection::Input, account)).unwrap();
        let rows = s.load(SetupList::TaxRates).unwrap();
        assert_eq!(rows[0].values, v(&["Old rate", "15", "Purchase"]));
    }
}
