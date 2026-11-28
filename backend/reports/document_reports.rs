//! Reports computed from the document workflow records (sale and purchase
//! invoices, stock): Sales and Purchase summaries, by party and by item,
//! outstanding invoices and bills, receivable and payable ageing, and the
//! stock summary and valuation. Only posted and paid invoices count; drafts
//! never appear (guide, "Key rules").

use chrono::{Datelike, NaiveDate};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

use crate::backend::transactions::documents::{get, parse_date, Document, Kind};

/// A finished report: column headings, rows of text, optional totals row.
#[derive(Debug, Clone, PartialEq)]
pub struct ReportTable {
    pub title: String,
    pub columns: Vec<&'static str>,
    pub rows: Vec<Vec<String>>,
    pub totals: Option<Vec<String>>,
}

fn dec(value: &str) -> Decimal {
    value.trim().parse().unwrap_or_default()
}

fn counts(d: &Document) -> bool {
    matches!(d.status.as_str(), "Posted" | "Paid")
}

fn party(d: &Document, field: &str) -> String {
    let raw = d.get(field);
    raw.split_once(" · ")
        .map_or(raw.to_string(), |(_, name)| name.to_string())
}

fn money(value: Decimal) -> String {
    format!("{:.2}", value.round_dp(2))
}

fn invoices(docs: &[Document]) -> impl Iterator<Item = &Document> {
    docs.iter().filter(|d| counts(d))
}

fn party_field(kind: Kind) -> &'static str {
    if kind == Kind::SaleInvoice {
        "Customer"
    } else {
        "Vendor"
    }
}

fn paid_field(kind: Kind) -> &'static str {
    if kind == Kind::SaleInvoice {
        "Amount Received"
    } else {
        "Amount Paid"
    }
}

/// A line's amount before tax: quantity times price less the discount percentage.
fn net_of_line(l: &std::collections::BTreeMap<String, String>) -> Decimal {
    let gross = dec(get(l, "Qty")) * dec(get(l, "Unit Price"));
    gross - crate::backend::transactions::documents::line_discount(dec(get(l, "Qty")), dec(get(l, "Unit Price")), dec(get(l, "Discount")))
}

/// An invoice's amount before tax: quantity times price less discount over
/// its lines (the total itself when the lines carry no prices).
fn net_amount(d: &Document) -> Decimal {
    if d.lines.iter().all(|l| get(l, "Unit Price").is_empty()) {
        return dec(d.get("Total Amount"));
    }
    d.lines.iter().map(net_of_line).sum()
}

/// Sales or Purchase Summary: one row per month with the invoice count, the
/// net amount, the tax, the total and what was received (or paid).
pub fn summary(kind: Kind, docs: &[Document]) -> ReportTable {
    let mut months: BTreeMap<String, (usize, Decimal, Decimal, Decimal)> = BTreeMap::new();
    for d in invoices(docs) {
        let month = d.get("Date").get(..7).unwrap_or("").to_string();
        let entry = months.entry(month).or_default();
        entry.0 += 1;
        entry.1 += net_amount(d);
        entry.2 += dec(d.get("Total Amount"));
        entry.3 += dec(d.get(paid_field(kind)));
    }
    let mut totals = (0usize, Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    let rows = months
        .into_iter()
        .map(|(month, (count, net, total, paid))| {
            totals.0 += count;
            totals.1 += net;
            totals.2 += total;
            totals.3 += paid;
            vec![month, count.to_string(), money(net), money(total - net), money(total), money(paid)]
        })
        .collect();
    ReportTable {
        title: if kind == Kind::SaleInvoice { "Sales Summary" } else { "Purchase Summary" }.into(),
        columns: vec!["Month", "Invoices", "Net amount", "Tax", "Total", if kind == Kind::SaleInvoice { "Received" } else { "Paid" }],
        rows,
        totals: Some(vec!["Total".into(), totals.0.to_string(), money(totals.1), money(totals.2 - totals.1), money(totals.2), money(totals.3)]),
    }
}

/// Sales by Customer / Purchase by Vendor.
pub fn by_party(kind: Kind, docs: &[Document]) -> ReportTable {
    let mut parties: BTreeMap<String, (usize, Decimal)> = BTreeMap::new();
    for d in invoices(docs) {
        let entry = parties.entry(party(d, party_field(kind))).or_default();
        entry.0 += 1;
        entry.1 += dec(d.get("Total Amount"));
    }
    let total: Decimal = parties.values().map(|p| p.1).sum();
    let mut rows: Vec<_> = parties.into_iter().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1 .1));
    ReportTable {
        title: if kind == Kind::SaleInvoice { "Sales by Customer" } else { "Purchase by Vendor" }.into(),
        columns: vec![if kind == Kind::SaleInvoice { "Customer" } else { "Vendor" }, "Invoices", "Total"],
        rows: rows
            .into_iter()
            .map(|(name, (count, amount))| vec![name, count.to_string(), money(amount)])
            .collect(),
        totals: Some(vec!["Total".into(), String::new(), money(total)]),
    }
}

/// Sales by Item: quantity and net amount (quantity x price less discount)
/// per item over every counted invoice, biggest first.
pub fn sales_by_item(docs: &[Document]) -> ReportTable {
    let mut items: BTreeMap<String, (Decimal, Decimal)> = BTreeMap::new();
    for d in invoices(docs) {
        for line in &d.lines {
            let raw = get(line, "Item");
            let name = raw.split_once(" · ").map_or(raw.to_string(), |(_, n)| n.to_string());
            let entry = items.entry(name).or_default();
            entry.0 += dec(get(line, "Qty"));
            entry.1 += if get(line, "Unit Price").is_empty() {
                dec(get(line, "Total"))
            } else {
                net_of_line(line)
            };
        }
    }
    let (qty, amount) = items.values().fold((Decimal::ZERO, Decimal::ZERO), |a, b| (a.0 + b.0, a.1 + b.1));
    let mut rows: Vec<_> = items.into_iter().collect();
    rows.sort_by_key(|row| std::cmp::Reverse(row.1 .1));
    ReportTable {
        title: "Sales by Item".into(),
        columns: vec!["Item", "Quantity", "Net amount"],
        rows: rows.into_iter().map(|(name, (q, a))| vec![name, q.normalize().to_string(), money(a)]).collect(),
        totals: Some(vec!["Total".into(), qty.normalize().to_string(), money(amount)]),
    }
}

/// Outstanding Invoices / Outstanding Bills: counted invoices with a balance.
pub fn outstanding(kind: Kind, docs: &[Document]) -> ReportTable {
    let mut total = Decimal::ZERO;
    let rows: Vec<Vec<String>> = invoices(docs)
        .filter_map(|d| {
            let balance = dec(d.get("Total Amount")) - dec(d.get(paid_field(kind)));
            (balance > Decimal::ZERO).then(|| {
                total += balance;
                vec![
                    d.number.clone(),
                    party(d, party_field(kind)),
                    d.get("Date").to_string(),
                    Some(d.get("Due Date")).filter(|v| !v.is_empty()).unwrap_or("—").to_string(),
                    money(dec(d.get("Total Amount"))),
                    money(balance),
                ]
            })
        })
        .collect();
    ReportTable {
        title: if kind == Kind::SaleInvoice { "Outstanding Invoices" } else { "Outstanding Bills" }.into(),
        columns: vec!["Number", if kind == Kind::SaleInvoice { "Customer" } else { "Vendor" }, "Date", "Due", "Total", "Balance due"],
        rows,
        totals: Some(vec![
            "Total".into(),
            String::new(),
            String::new(),
            String::new(),
            String::new(),
            money(total),
        ]),
    }
}

/// Accounts Receivable / Payable Ageing as of `today`: each party's open
/// balance by how far past due it is.
pub fn ageing(kind: Kind, docs: &[Document], today: NaiveDate) -> ReportTable {
    let mut parties: BTreeMap<String, [Decimal; 5]> = BTreeMap::new();
    for d in invoices(docs) {
        let balance = dec(d.get("Total Amount")) - dec(d.get(paid_field(kind)));
        if balance <= Decimal::ZERO {
            continue;
        }
        let due = parse_date(d.get("Due Date")).or_else(|_| parse_date(d.get("Date"))).unwrap_or(today);
        let late = (today - due).num_days();
        let bucket = match late {
            i64::MIN..=0 => 0,
            1..=30 => 1,
            31..=60 => 2,
            61..=90 => 3,
            _ => 4,
        };
        parties.entry(party(d, party_field(kind))).or_default()[bucket] += balance;
    }
    let mut totals = [Decimal::ZERO; 5];
    let rows = parties
        .into_iter()
        .map(|(name, buckets)| {
            let mut row = vec![name];
            for (i, b) in buckets.iter().enumerate() {
                totals[i] += b;
                row.push(money(*b));
            }
            row.push(money(buckets.iter().sum()));
            row
        })
        .collect();
    let mut total_row = vec!["Total".to_string()];
    total_row.extend(totals.iter().map(|t| money(*t)));
    total_row.push(money(totals.iter().sum()));
    ReportTable {
        title: if kind == Kind::SaleInvoice {
            "Accounts Receivable Aging"
        } else {
            "Accounts Payable Aging"
        }
        .into(),
        columns: vec![if kind == Kind::SaleInvoice { "Customer" } else { "Vendor" }, "Current", "1–30", "31–60", "61–90", "90+", "Total"],
        rows,
        totals: Some(total_row),
    }
}

/// One item's stock as the report needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct StockLine {
    pub code: String,
    pub name: String,
    pub category: String,
    pub unit: String,
    pub quantity: Decimal,
    pub cost: Decimal,
}

/// Stock Summary (every item with its category, unit, quantity, cost and
/// value) and Stock Valuation (the value per category at cost).
pub fn stock(lines: &[StockLine], valuation: bool) -> ReportTable {
    let total: Decimal = lines.iter().map(|l| l.quantity * l.cost).sum();
    if valuation {
        let mut categories: BTreeMap<String, Decimal> = BTreeMap::new();
        for l in lines {
            *categories.entry(l.category.clone()).or_default() += l.quantity * l.cost;
        }
        return ReportTable {
            title: "Stock Valuation".into(),
            columns: vec!["Category", "Value"],
            rows: categories.into_iter().map(|(c, v)| vec![c, money(v)]).collect(),
            totals: Some(vec!["Total".into(), money(total)]),
        };
    }
    ReportTable {
        title: "Stock Summary".into(),
        columns: vec!["Code", "Item", "Category", "Unit", "Quantity", "Cost", "Value"],
        rows: lines
            .iter()
            .map(|l| {
                vec![
                    l.code.clone(),
                    l.name.clone(),
                    l.category.clone(),
                    l.unit.clone(),
                    l.quantity.normalize().to_string(),
                    money(l.cost),
                    money(l.quantity * l.cost),
                ]
            })
            .collect(),
        totals: Some(vec![String::new(), String::new(), String::new(), String::new(), String::new(), "Total".into(), money(total)]),
    }
}

/// One Stock Movement row: the movement type and reference as the document,
/// and the quantity under In (positive) or Out (negative, shown positive).
pub fn movement_row(date: &str, kind: &str, reference: &str, item: &str, warehouse: &str, delta: &str) -> Vec<String> {
    let label = match kind {
        "opening_stock" => "Opening stock",
        "purchase" => "Purchase",
        "sale" => "Sale",
        "adjustment" => "Adjustment",
        "transfer_in" | "transfer_out" => "Transfer",
        other => other,
    };
    let delta = dec(delta);
    let qty = |v: Decimal| v.normalize().to_string();
    vec![
        date.to_string(),
        format!("{label} {reference}").trim().to_string(),
        item.to_string(),
        warehouse.to_string(),
        if delta > Decimal::ZERO { qty(delta) } else { String::new() },
        if delta < Decimal::ZERO { qty(-delta) } else { String::new() },
    ]
}

/// Which year-month a date text belongs to; used by callers that group.
pub fn month_of(date: &str) -> Option<(i32, u32)> {
    parse_date(date).ok().map(|d| (d.year(), d.month()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn invoice(kind: Kind, number: &str, party_name: &str, date: &str, due: &str, total: &str, paid: &str, status: &str) -> Document {
        let mut d = Document::new(1, kind);
        d.number = number.into();
        d.status = status.into();
        d.set(party_field(kind), format!("1 · {party_name}"));
        d.set("Date", date);
        d.set("Due Date", due);
        d.set("Total Amount", total);
        d.set(paid_field(kind), paid);
        d.lines = vec![[
            ("Item".to_string(), "1 · Bedsheet".to_string()),
            ("Qty".to_string(), "2".to_string()),
            ("Total".to_string(), total.to_string()),
        ]
        .into_iter()
        .collect()];
        d
    }

    fn sales() -> Vec<Document> {
        vec![
            invoice(Kind::SaleInvoice, "SI-1001", "Al-Noor", "2026-10-03", "2026-11-02", "1000", "400", "Posted"),
            invoice(Kind::SaleInvoice, "SI-1002", "Al-Noor", "2026-10-20", "2026-11-19", "500", "500", "Paid"),
            invoice(Kind::SaleInvoice, "SI-1003", "Comfort", "2026-11-05", "2026-12-05", "300", "0", "Posted"),
            invoice(Kind::SaleInvoice, "SI-1004", "Comfort", "2026-11-06", "2026-12-06", "999", "0", "Draft"),
        ]
    }

    #[test]
    fn drafts_never_appear_in_any_report() {
        let docs = sales();
        let table = summary(Kind::SaleInvoice, &docs);
        assert_eq!(table.totals.unwrap()[1], "3");
        assert!(by_party(Kind::SaleInvoice, &docs).rows.iter().all(|r| r[2] != "999.00"));
    }

    #[test]
    fn the_summary_groups_by_month_with_net_tax_total_and_received() {
        let table = summary(Kind::SaleInvoice, &sales());
        assert_eq!(table.columns, vec!["Month", "Invoices", "Net amount", "Tax", "Total", "Received"]);
        assert_eq!(table.rows[0], vec!["2026-10", "2", "1500.00", "0.00", "1500.00", "900.00"]);
        assert_eq!(table.rows[1], vec!["2026-11", "1", "300.00", "0.00", "300.00", "0.00"]);
        assert_eq!(table.totals.unwrap(), vec!["Total", "3", "1800.00", "0.00", "1800.00", "900.00"]);
        assert_eq!(summary(Kind::PurchaseInvoice, &[]).columns[5], "Paid");
    }

    #[test]
    fn the_summary_splits_tax_from_the_net_amount_when_lines_have_prices() {
        let mut d = invoice(Kind::SaleInvoice, "SI-9", "Al-Noor", "2026-11-01", "2026-12-01", "1180", "0", "Posted");
        d.lines[0].insert("Unit Price".into(), "500".into());
        d.lines[0].insert("Qty".into(), "2".into());
        let table = summary(Kind::SaleInvoice, &[d]);
        assert_eq!(table.rows[0], vec!["2026-11", "1", "1000.00", "180.00", "1180.00", "0.00"]);
    }

    #[test]
    fn by_party_ranks_the_biggest_customer_first() {
        let table = by_party(Kind::SaleInvoice, &sales());
        assert_eq!(table.rows[0], vec!["Al-Noor", "2", "1500.00"]);
        assert_eq!(table.rows[1], vec!["Comfort", "1", "300.00"]);
    }

    #[test]
    fn by_item_adds_quantity_and_amount() {
        let table = sales_by_item(&sales());
        assert_eq!(table.rows, vec![vec!["Bedsheet", "6", "1800.00"]]);
    }

    #[test]
    fn outstanding_lists_only_invoices_with_a_balance() {
        let table = outstanding(Kind::SaleInvoice, &sales());
        let numbers: Vec<_> = table.rows.iter().map(|r| r[0].as_str()).collect();
        assert_eq!(numbers, vec!["SI-1001", "SI-1003"]);
        assert_eq!(table.totals.unwrap()[5], "900.00");
    }

    #[test]
    fn ageing_buckets_by_days_past_due() {
        let today = NaiveDate::from_ymd_opt(2026, 11, 26).unwrap();
        let table = ageing(Kind::SaleInvoice, &sales(), today);
        // SI-1001 is due 2026-11-02: 24 days late -> 1-30. SI-1003 is not yet due -> current.
        let al_noor = table.rows.iter().find(|r| r[0] == "Al-Noor").unwrap();
        assert_eq!(al_noor[2], "600.00");
        let comfort = table.rows.iter().find(|r| r[0] == "Comfort").unwrap();
        assert_eq!(comfort[1], "300.00");
        assert_eq!(table.totals.unwrap()[6], "900.00");
    }

    #[test]
    fn purchase_reports_use_the_vendor_and_amount_paid_fields() {
        let docs = vec![invoice(Kind::PurchaseInvoice, "PI-1001", "Crescent", "2026-10-03", "2026-10-18", "800", "300", "Posted")];
        let table = outstanding(Kind::PurchaseInvoice, &docs);
        assert_eq!(table.rows[0][5], "500.00");
        assert_eq!(table.title, "Outstanding Bills");
        assert_eq!(by_party(Kind::PurchaseInvoice, &docs).columns[0], "Vendor");
    }

    #[test]
    fn a_movement_row_puts_the_quantity_under_in_or_out() {
        let row = movement_row("2026-11-01", "sale", "SI-1", "Pan", "Main", "-3.0");
        assert_eq!(row, vec!["2026-11-01", "Sale SI-1", "Pan", "Main", "", "3"]);
        assert_eq!(movement_row("d", "purchase", "", "i", "w", "5")[4..], ["5".to_string(), String::new()]);
    }

    #[test]
    fn stock_summary_lists_category_unit_cost_and_value_and_valuation_groups_by_category() {
        let line = |code: &str, name: &str, category: &str, quantity: i64, cost: i64| StockLine {
            code: code.into(),
            name: name.into(),
            category: category.into(),
            unit: "each".into(),
            quantity: Decimal::from(quantity),
            cost: Decimal::from(cost),
        };
        let lines = vec![line("ITM-001", "Bedsheet", "Linen", 10, 250), line("ITM-002", "Cover", "Linen", 4, 100), line("ITM-003", "Pan", "Kitchen", 2, 50)];
        let summary = stock(&lines, false);
        assert_eq!(summary.columns, vec!["Code", "Item", "Category", "Unit", "Quantity", "Cost", "Value"]);
        assert_eq!(summary.rows[0][6], "2500.00");
        assert_eq!(summary.totals.unwrap()[6], "3000.00");
        let valuation = stock(&lines, true);
        assert_eq!(valuation.columns, vec!["Category", "Value"]);
        assert_eq!(valuation.rows, vec![vec!["Kitchen".to_string(), "100.00".to_string()], vec!["Linen".to_string(), "2900.00".to_string()]]);
        assert_eq!(valuation.totals.unwrap(), vec!["Total".to_string(), "3000.00".to_string()]);
    }

    #[test]
    fn the_summary_takes_the_discount_as_a_percentage_before_tax() {
        let mut d = invoice(Kind::SaleInvoice, "SI-1", "A", "2026-11-01", "", "0", "0", "Posted");
        d.lines = vec![[("Item", "1 · Big"), ("Qty", "2"), ("Unit Price", "100"), ("Discount", "20"), ("Tax %", "10")]
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()];
        d.recalculate().unwrap();
        // 2 x 100 = 200, less 20 % = 160, plus 10 % tax = 176
        assert_eq!(d.get("Total Amount"), "176.00");
        assert_eq!(d.get("Total Discount"), "40");
        let t = summary(Kind::SaleInvoice, &[d]);
        assert_eq!(t.rows[0][2..5], ["160.00".to_string(), "16.00".to_string(), "176.00".to_string()]);
    }

    #[test]
    fn sales_by_item_is_net_of_discount_and_biggest_first() {
        let mut d = invoice(Kind::SaleInvoice, "SI-1", "A", "2026-11-01", "", "0", "0", "Posted");
        let line = |item: &str, qty: &str, price: &str, disc: &str| -> std::collections::BTreeMap<String, String> {
            [("Item", item), ("Qty", qty), ("Unit Price", price), ("Discount", disc)].into_iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
        };
        d.lines = vec![line("1 · Small", "1", "10", "0"), line("2 · Big", "2", "100", "20")];
        let t = sales_by_item(&[d]);
        assert_eq!(t.columns, vec!["Item", "Quantity", "Net amount"]);
        assert_eq!(t.rows[0], vec!["Big".to_string(), "2".to_string(), "160.00".to_string()]);
        assert_eq!(t.totals.unwrap()[2], "170.00");
    }
}
