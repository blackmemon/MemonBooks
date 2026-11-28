//! The Reports page as the artifact draws it (`repPage`): a card listing the
//! reports by group on the left and, on the right, the chosen report in a
//! card with its Export CSV and Download PDF buttons. Every report reaches
//! the page as a [`ReportTable`]; this module turns one into the card,
//! writes the export files and builds the General Journal.

use iced::widget::{column, container, row};
use iced::{Element, Length};

use crate::backend::accounting::advanced_search::status_of;
use crate::backend::reports::document_reports::ReportTable;
use crate::backend::reports::pdf;
use crate::backend::repositories::accounting_repository::AccountingRepository;
use crate::backend::repositories::document_repository::DocumentRepository;
use crate::database::exports::csv;
use crate::frontend::components::card_blocks::{self, amount, Cell, Col, Table};
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{labels, panels, spacing, typography};
use crate::frontend::views::Ctx;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Export {
    Csv,
    Pdf,
}

/// What the card under a report's title says (the artifact's `sub`).
pub fn subtitle(name: &str, today: chrono::NaiveDate) -> String {
    match name {
        "Balance Sheet" | "Trial Balance" => format!("As at {today}"),
        "Profit & Loss" | "Cash Flow Statement" => format!("Period to {today}"),
        "General Journal" => "All posted entries".into(),
        "Sales Summary" | "Purchase Summary" => "Posted invoices by month".into(),
        "Sales by Customer" | "Purchase by Vendor" | "Sales by Item" => "Posted invoices".into(),
        "Outstanding Invoices" | "Outstanding Bills" => "After allocating receipts, payments and returns".into(),
        "Stock Summary" => "All warehouses".into(),
        "Stock Valuation" => "By category at cost".into(),
        "Stock Movement" => "Stock in and out".into(),
        "Accounts Receivable Aging" | "Accounts Payable Aging" => format!("As at {today} by due date"),
        _ => String::new(),
    }
}

/// The left card: `22 reports` over the groups' headings and names, the
/// chosen one marked with `▸`.
pub fn list_card<'a, M: Clone + 'a>(
    theme: Theme,
    groups: &[(&'a str, &'a [&'a str])],
    chosen: (usize, usize),
    on_pick: impl Fn(usize, usize) -> M,
) -> Element<'a, M> {
    let total: usize = groups.iter().map(|(_, r)| r.len()).sum();
    let mut rows = Vec::new();
    for (g, (name, reports)) in groups.iter().enumerate() {
        rows.push(vec![Cell::Text(format!("{} REPORTS", name.to_uppercase()))]);
        for (r, report) in reports.iter().enumerate() {
            let message = on_pick(g, r);
            rows.push(vec![if chosen == (g, r) { Cell::Current(report.to_string(), message) } else { Cell::Link(report.to_string(), message) }]);
        }
    }
    card_blocks::table(
        theme,
        Table {
            title: "Reports".into(),
            sub: String::new(),
            buttons: vec![],
            cols: vec![Col::new(&format!("{total} reports"), 1, false)],
            rows,
            foot: vec![],
            empty: String::new(),
        },
    )
}

/// A section label row: `ASSETS`, `REVENUE` (all capitals, nothing beside it).
fn is_section(cells: &[String]) -> bool {
    cells.len() >= 2 && cells[0].chars().count() > 3 && cells[1].is_empty() && cells[0].chars().all(|c| c.is_ascii_uppercase() || c == ' ' || c == '&')
}

/// How many columns, counted from the right, the artifact aligns right in
/// each report (`nc` in its `repBuild`); one for the rest.
fn right_count(title: &str) -> usize {
    match title {
        "Trial Balance" | "General Journal" | "Sales by Customer" | "Purchase by Vendor" | "Sales by Item" | "Customer Ledger" | "Vendor Ledger" => 2,
        "General Ledger" | "Account Statement" | "Bank Book" => 3,
        "Sales Summary" | "Purchase Summary" | "Outstanding Invoices" | "Outstanding Bills" | "Stock Summary" | "Stock Movement" => 4,
        "Accounts Receivable Aging" | "Accounts Payable Aging" => 5,
        _ => 1,
    }
}

/// Which columns sit on the right: the last [`right_count`] of them.
fn numeric_columns(report: &ReportTable) -> Vec<bool> {
    let n = report.columns.len();
    let right = right_count(&report.title).min(n.saturating_sub(1));
    (0..n).map(|i| i >= n - right).collect()
}

/// Fill portion of a column: its longest text (heading included) plus room
/// for the cell padding, so dates and codes do not wrap while long text takes
/// what is left.
fn portion(report: &ReportTable, column: usize, numeric: bool) -> u16 {
    let longest = report.rows.iter().chain(report.totals.iter()).filter_map(|r| r.get(column)).map(|v| v.chars().count()).max().unwrap_or(0);
    let longest = longest.max(report.columns[column].chars().count()) + usize::from(numeric) * 3;
    (longest + 6).clamp(10, 36) as u16
}

/// Debit and credit columns leave nil amounts blank, as the artifact does.
fn blank_when_nil(label: &str) -> bool {
    matches!(label, "Debit" | "Credit" | "In" | "Out")
}

/// The card for `report`: head with the two export buttons, the table, and
/// the totals row. Numbers get thousands separators and sit on the right.
pub fn panel<'a, M: Clone + 'a>(theme: Theme, report: &ReportTable, sub: &str, on_export: impl Fn(Export) -> M) -> Element<'a, M> {
    let numeric = numeric_columns(report);
    let cols: Vec<Col> = report
        .columns
        .iter()
        .enumerate()
        .map(|(i, c)| Col::new(c, portion(report, i, numeric[i]), numeric[i]))
        .collect();
    let cell = |i: usize, v: &str| -> String {
        if i == 0 && !numeric[i] {
            v.to_string()
        } else if blank_when_nil(report.columns[i]) && v.trim().parse::<f64>().is_ok_and(|n| n == 0.0) {
            String::new()
        } else {
            amount(v)
        }
    };
    let rows = report
        .rows
        .iter()
        .map(|r| {
            let section = is_section(r);
            r.iter().enumerate().map(|(i, v)| if section && i == 0 { Cell::Mono(v.clone()) } else { Cell::Text(cell(i, v)) }).collect()
        })
        .collect();
    let foot = report.totals.iter().map(|t| t.iter().enumerate().map(|(i, v)| cell(i, v)).collect()).collect();
    card_blocks::table(
        theme,
        Table {
            title: report.title.clone(),
            sub: sub.to_string(),
            buttons: vec![("Export CSV".into(), on_export(Export::Csv)), ("Download PDF".into(), on_export(Export::Pdf))],
            cols,
            rows,
            foot,
            empty: "No data for this report yet.".into(),
        },
    )
}

/// The Reports page: the list card at a quarter of the width, the report
/// (`right`) in the rest, under the page's title block.
pub fn page<'a, M: Clone + 'a>(theme: Theme, list: Element<'a, M>, right: Element<'a, M>) -> Element<'a, M> {
    let narrow = crate::frontend::components::font_scale::window_width() < 1180.0;
    let body: Element<'a, M> = if narrow {
        column![list, right].spacing(spacing::SPACE_16).into()
    } else {
        row![container(list).width(Length::FillPortion(3)), container(right).width(Length::FillPortion(9))]
            .spacing(spacing::SPACE_16)
            .align_y(iced::Alignment::Start)
            .into()
    };
    crate::frontend::components::list_page::page(
        column![
            crate::frontend::components::list_page::title_block(theme, "Reports", "Financial, sales, purchase, stock and ledger reports."),
            body
        ]
        .width(Length::Fill),
    )
}

/// A note in the report's place (a report that cannot be built).
pub fn note<'a, M: 'a>(theme: Theme, text: String) -> Element<'a, M> {
    container(labels::muted(theme, text, typography::label())).padding(spacing::SPACE_20).style(panels::card(theme, crate::frontend::components::states::RADIUS_LG)).width(Length::Fill).into()
}

/// File name stem of a report: `Profit & Loss` becomes `Profit_Loss`.
pub fn file_stem(title: &str) -> String {
    title.split(|c: char| !c.is_alphanumeric()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join("_")
}

/// Writes the report as CSV or PDF into the export folder; returns the path.
pub fn export(ctx: &Ctx, report: &ReportTable, sub: &str, format: Export) -> Result<String, String> {
    let stem = file_stem(&report.title);
    let result = match format {
        Export::Csv => {
            let path = ctx.export_path(&format!("{stem}.csv"));
            let mut rows = report.rows.clone();
            rows.extend(report.totals.clone());
            std::fs::write(&path, csv::export_csv(&report.columns, &rows)).map(|_| path)
        }
        Export::Pdf => {
            let path = ctx.export_path(&format!("{stem}.pdf"));
            let lines = pdf::table_lines(&report.columns, &report.rows, report.totals.as_ref());
            let title = if sub.is_empty() { report.title.clone() } else { format!("{} - {sub}", report.title) };
            std::fs::write(&path, pdf::text_pdf(&title, &lines)).map(|_| path)
        }
    };
    result.map(|p| format!("Exported to {}", p.display())).map_err(|e| e.to_string())
}

/// The General Journal: every posted entry's lines by date; the date and
/// entry number show on the first line only.
pub fn general_journal(ctx: &Ctx) -> ReportTable {
    let repo = AccountingRepository::new(ctx.db.clone());
    let names: std::collections::HashMap<i64, String> = repo
        .list_accounts_for_company(ctx.company_id)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|a| a.id.map(|id| (id, a.account_name)))
        .collect();
    let documents: std::collections::HashMap<i64, String> =
        DocumentRepository::new(ctx.db.clone()).posted_numbers(ctx.company_id).unwrap_or_default().into_iter().map(|(t, _, n)| (t, n)).collect();
    let mut entries: Vec<_> = repo.list_transactions_for_company(ctx.company_id).unwrap_or_default().into_iter().filter(|e| status_of(e) == "Posted").collect();
    entries.sort_by_key(|e| (e.transaction_date, e.id));
    let amount = |v: rust_decimal::Decimal| if v.is_zero() { String::new() } else { v.round_dp(2).to_string() };
    let mut rows = Vec::new();
    for e in &entries {
        let id = e.id.unwrap_or_default();
        let number = match documents.get(&id) {
            Some(n) => format!("JE-{n}"),
            None => format!("JE-{id}"),
        };
        for (i, l) in e.lines.iter().enumerate() {
            rows.push(vec![
                if i == 0 { e.transaction_date.to_string() } else { String::new() },
                if i == 0 { number.clone() } else { String::new() },
                names.get(&l.account_id).cloned().unwrap_or_default(),
                amount(l.debit),
                amount(l.credit),
            ]);
        }
    }
    ReportTable { title: "General Journal".into(), columns: vec!["Date", "Entry", "Account", "Debit", "Credit"], rows, totals: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::database::Database;
    use std::path::PathBuf;

    fn ctx() -> Ctx {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        Ctx { db, company_id: 1, current_user_id: None, export_dir: std::env::temp_dir().join("memonbooks_report_page_test"), uploads_dir: PathBuf::from(".") }
    }

    fn table() -> ReportTable {
        ReportTable {
            title: "Profit & Loss".into(),
            columns: vec!["Account", "Amount"],
            rows: vec![vec!["REVENUE".into(), String::new()], vec!["Sales".into(), "1234567.5".into()]],
            totals: Some(vec!["Total".into(), "1234567.5".into()]),
        }
    }

    #[test]
    fn sections_numbers_and_file_names() {
        assert!(is_section(&["ASSETS".to_string(), String::new()]));
        assert!(!is_section(&["Sales".to_string(), String::new()]));
        assert!(!is_section(&["VAT".to_string(), String::new()]), "three letters is not a section label");
        assert_eq!(numeric_columns(&table()), vec![false, true]);
        let ledger = ReportTable { title: "Customer Ledger".into(), columns: vec!["Date", "Document", "Debit", "Credit", "Balance"], rows: vec![], totals: None };
        assert_eq!(numeric_columns(&ledger), vec![false, false, false, true, true], "the artifact right-aligns the last two columns");
        let stock = ReportTable { title: "Stock Summary".into(), columns: vec!["Code", "Item", "Category", "Unit", "Quantity", "Cost", "Value"], rows: vec![], totals: None };
        assert_eq!(numeric_columns(&stock), vec![false, false, false, true, true, true, true]);
        assert_eq!(file_stem("Profit & Loss"), "Profit_Loss");
        let day = chrono::NaiveDate::from_ymd_opt(2026, 1, 2).unwrap();
        assert_eq!(subtitle("Balance Sheet", day), "As at 2026-01-02");
        assert_eq!(subtitle("Stock Movement", day), "Stock in and out");
    }

    #[test]
    fn the_panel_and_page_build_and_export_both_ways() {
        let ctx = ctx();
        for theme in [Theme::Light, Theme::Dark] {
            let _: Element<'_, Export> = panel(theme, &table(), "Period to today", |e| e);
            let empty = ReportTable { title: "X".into(), columns: vec!["A"], rows: vec![], totals: None };
            let _: Element<'_, Export> = panel(theme, &empty, "", |e| e);
            let groups: [(&str, &[&str]); 1] = [("Financial", &["Balance Sheet", "Profit & Loss"])];
            let _: Element<'_, (usize, usize)> = page(theme, list_card(theme, &groups, (0, 1), |g, r| (g, r)), note(theme, "n".into()));
        }
        assert!(export(&ctx, &table(), "Period", Export::Csv).unwrap().ends_with("Profit_Loss.csv"));
        assert!(export(&ctx, &table(), "Period", Export::Pdf).unwrap().ends_with("Profit_Loss.pdf"));
        let csv = std::fs::read_to_string(ctx.export_dir.join("Profit_Loss.csv")).unwrap();
        assert!(csv.contains("Account,Amount") && csv.contains("Total"));
    }

    #[test]
    fn the_general_journal_of_an_empty_company_is_empty() {
        let t = general_journal(&ctx());
        assert_eq!(t.columns, vec!["Date", "Entry", "Account", "Debit", "Credit"]);
        assert!(t.rows.is_empty());
    }
}
