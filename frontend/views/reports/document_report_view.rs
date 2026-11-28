//! The tabular reports built from the document workflow records and stock:
//! Sales, Purchase, Inventory and Ageing reports. One function builds the
//! table for a report name; one renders any table.

use iced::widget::scrollable;
use iced::{Element, Length};
use rust_decimal::Decimal;

use crate::backend::inventory::items::{self, ItemCatalog};
use crate::backend::reports::document_reports::{self, ReportTable, StockLine};
use crate::backend::repositories::inventory_repository::InventoryRepository;
use crate::backend::services::document_service::DocumentService;
use crate::backend::transactions::documents::Kind;
use crate::frontend::components::colors::Theme;
use crate::frontend::components::{panels, spacing, table};
use crate::frontend::views::Ctx;

/// Names of the reports this module can build.
pub const REPORTS: [&str; 12] = [
    "Sales Summary",
    "Sales by Customer",
    "Sales by Item",
    "Outstanding Invoices",
    "Purchase Summary",
    "Purchase by Vendor",
    "Outstanding Bills",
    "Stock Summary",
    "Stock Valuation",
    "Stock Movement",
    "Accounts Receivable Aging",
    "Accounts Payable Aging",
];

pub fn can_build(name: &str) -> bool {
    REPORTS.contains(&name)
}

fn stock_lines(ctx: &Ctx) -> Vec<StockLine> {
    let inventory = InventoryRepository::new(ctx.db.clone());
    let products = inventory
        .list_products_for_company(ctx.company_id)
        .unwrap_or_default();
    let categories = ItemCatalog::new(ctx.db.clone()).category_names(ctx.company_id).unwrap_or_default();
    products
        .into_iter()
        .map(|p| {
            let id = p.id.unwrap_or_default();
            let quantity = inventory
                .list_movements_for_product(ctx.company_id, id)
                .unwrap_or_default()
                .iter()
                .map(|m| m.quantity_delta)
                .sum::<Decimal>();
            StockLine {
                category: items::category_of(&p, &categories).to_string(),
                unit: p.unit_of_measure.clone(),
                code: p.sku,
                name: p.name,
                quantity,
                cost: p.cost_price,
            }
        })
        .collect()
}

/// Stock Movement as the artifact's table: date, document (kind and
/// reference), item, warehouse, and the quantity in or out.
fn movements(ctx: &Ctx) -> ReportTable {
    let rows = ctx
        .db
        .with_connection(|c| {
            let mut q = c.prepare(
                "SELECT m.movement_date, m.movement_type, COALESCE(m.reference,''), p.name, w.name, m.quantity_delta,
                        COALESCE(d.kind || ' ' || d.number, '')
                 FROM stock_movements m
                 LEFT JOIN workflow_documents d ON m.reference = 'workflow:' || d.id
                 JOIN products p ON p.id = m.product_id
                 JOIN warehouses w ON w.id = m.warehouse_id
                 WHERE m.company_id = ?1 ORDER BY m.movement_date DESC, m.id DESC",
            )?;
            let rows = q
                .query_map([ctx.company_id], |r| {
                    let kind: String = r.get(1)?;
                    let reference: String = r.get(2)?;
                    let delta: String = r.get(5)?;
                    let document: String = r.get(6)?;
                    let mut row = document_reports::movement_row(&r.get::<_, String>(0)?, &kind, &reference, &r.get::<_, String>(3)?, &r.get::<_, String>(4)?, &delta);
                    if !document.is_empty() {
                        row[1] = document;
                    }
                    Ok(row)
                })?
                .collect::<Result<Vec<_>, _>>()?;
            Ok(rows)
        })
        .unwrap_or_default();
    ReportTable {
        title: "Stock Movement".into(),
        columns: vec!["Date", "Document", "Item", "Warehouse", "In", "Out"],
        rows,
        totals: None,
    }
}

/// Builds the named report from the company's records.
pub fn build(ctx: &Ctx, name: &str) -> Option<ReportTable> {
    let service = DocumentService::new(ctx.db.clone());
    let sales = || service.list(ctx.company_id, Kind::SaleInvoice).unwrap_or_default();
    let purchases = || {
        service
            .list(ctx.company_id, Kind::PurchaseInvoice)
            .unwrap_or_default()
    };
    let today = chrono::Utc::now().date_naive();
    Some(match name {
        "Sales Summary" => document_reports::summary(Kind::SaleInvoice, &sales()),
        "Sales by Customer" => document_reports::by_party(Kind::SaleInvoice, &sales()),
        "Sales by Item" => document_reports::sales_by_item(&sales()),
        "Outstanding Invoices" => document_reports::outstanding(Kind::SaleInvoice, &sales()),
        "Purchase Summary" => document_reports::summary(Kind::PurchaseInvoice, &purchases()),
        "Purchase by Vendor" => document_reports::by_party(Kind::PurchaseInvoice, &purchases()),
        "Outstanding Bills" => document_reports::outstanding(Kind::PurchaseInvoice, &purchases()),
        "Stock Summary" => document_reports::stock(&stock_lines(ctx), false),
        "Stock Valuation" => document_reports::stock(&stock_lines(ctx), true),
        "Stock Movement" => movements(ctx),
        "Accounts Receivable Aging" => document_reports::ageing(Kind::SaleInvoice, &sales(), today),
        "Accounts Payable Aging" => {
            document_reports::ageing(Kind::PurchaseInvoice, &purchases(), today)
        }
        _ => return None,
    })
}

/// Renders a report in a card: its columns, rows and totals row. Numeric
/// columns (everything but the first and text-like ones) align right.
pub fn view<'a, M: 'a>(theme: Theme, report: &ReportTable) -> Element<'a, M> {
    let widths: Vec<u16> = report.columns.iter().map(|_| 1).collect();
    let right: Vec<usize> = (1..report.columns.len())
        .filter(|&i| {
            report.rows.iter().all(|row| {
                row.get(i)
                    .is_none_or(|v| v.is_empty() || v.parse::<f64>().is_ok())
            })
        })
        .collect();
    let subtitle = format!("{} rows", report.rows.len());
    let body: Element<'a, M> = if report.rows.is_empty() {
        panels::empty_state(
            theme,
            crate::frontend::components::icons::INFO,
            "Nothing to report yet",
            Some("Posted records appear here."),
            None,
        )
    } else {
        table::grid(
            theme,
            &report.columns,
            &widths,
            &right,
            report.rows.clone(),
            report.totals.clone(),
        )
    };
    scrollable(
        iced::widget::container(panels::section_card(theme, report.title.clone(), subtitle, body))
            .padding(spacing::HEADER_PADDING)
            .width(Length::Fill),
    )
    .height(Length::Fill)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::master_lists::MasterListRepository;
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
        let _ = MasterListRepository::new(db.clone());
        Ctx {
            db,
            company_id: 1,
            current_user_id: None,
            export_dir: PathBuf::from("."),
            uploads_dir: PathBuf::from("."),
        }
    }

    #[test]
    fn every_report_builds_empty_and_renders_in_both_themes() {
        let ctx = ctx();
        for name in REPORTS {
            let table = build(&ctx, name).unwrap_or_else(|| panic!("{name} has no builder"));
            assert_eq!(table.title, name);
            for theme in [Theme::Light, Theme::Dark] {
                let _: Element<'_, ()> = view(theme, &table);
            }
        }
    }

    #[test]
    fn an_unknown_report_is_not_built() {
        assert!(build(&ctx(), "Cash Flow Statement").is_none());
        assert!(!can_build("Cash Flow Statement"));
    }
}
