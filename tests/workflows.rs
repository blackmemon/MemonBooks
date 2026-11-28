use memonbooks::{
    backend::{
        accounting::{
            accounting_rules::AccountType, chart_of_accounts::Account, fiscal_periods::FiscalPeriod,
        },
        inventory::{products::Product, warehouses::Warehouse},
        organization::companies::Company,
        parties::{customers::Customer, vendors::Vendor},
        repositories::{
            accounting_repository::AccountingRepository, inventory_repository::InventoryRepository,
            organization_repository::OrganizationRepository, party_repository::PartyRepository,
        },
        services::document_service::DocumentService,
        transactions::documents::*,
    },
    database::database::Database,
};
use rust_decimal_macros::dec;
fn setup() -> (Database, DocumentService, i64) {
    let db = Database::open_in_memory().unwrap();
    db.run_migrations(&memonbooks::all_migrations()).unwrap();
    let company = OrganizationRepository::new(db.clone())
        .create_company(&Company::new("Test", "PKR"))
        .unwrap()
        .id
        .unwrap();
    let r = AccountingRepository::new(db.clone());
    r.create_fiscal_period(&FiscalPeriod::new(
        company,
        "2026",
        parse_date("2026-01-01").unwrap(),
        parse_date("2026-12-31").unwrap(),
    ))
    .unwrap();
    for (code, name, kind) in [
        ("100", "Cash", AccountType::Asset),
        ("110", "Accounts Receivable (Debtors)", AccountType::Asset),
        ("120", "Inventory", AccountType::Asset),
        (
            "200",
            "Accounts Payable (Creditors)",
            AccountType::Liability,
        ),
        ("210", "Taxes Payable", AccountType::Liability),
        ("400", "Sales", AccountType::Revenue),
        ("500", "Salaries", AccountType::Expense),
    ] {
        r.create_account(&Account::new(company, code, name, kind))
            .unwrap();
    }
    let p = PartyRepository::new(db.clone());
    p.create_customer(&Customer::new(company, "Customer"))
        .unwrap();
    p.create_vendor(&Vendor::new(company, "Vendor")).unwrap();
    let i = InventoryRepository::new(db.clone());
    i.create_product(&Product::new(company, "ITEM", "Widget"))
        .unwrap();
    i.create_warehouse(&Warehouse::new(company, "WH", "Warehouse"))
        .unwrap();
    // Opening stock: 100 units of the item in the warehouse.
    db.with_connection(|c| {
        c.execute(
            "INSERT INTO stock_movements(company_id,product_id,warehouse_id,movement_date,movement_type,quantity_delta,reference) VALUES (?,1,1,'2026-01-01','opening_stock','100','opening')",
            [company],
        )?;
        Ok(())
    })
    .unwrap();
    (db.clone(), DocumentService::new(db), company)
}
fn line(kv: &[(&str, &str)]) -> Fields {
    kv.iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}
fn sale(company: i64) -> Document {
    let mut d = Document::new(company, Kind::SaleInvoice);
    d.set("Date", "2026-10-04");
    d.set("Due Date", "2026-10-31");
    d.set("Customer", "1 · Customer");
    d.set("Location", "1 · Warehouse");
    d.lines = vec![line(&[
        ("Item", "1 · Widget"),
        ("Qty", "2"),
        ("Unit Price", "50"),
        ("Tax %", "10"),
    ])];
    d
}
#[test]
fn all_workflow_definitions_have_unique_names_and_roundtrip() {
    let mut names = std::collections::BTreeSet::new();
    for kind in ALL {
        assert!(names.insert(kind.label()));
        assert_eq!(Kind::parse(kind.label()), Some(*kind));
        assert!(!kind.headers().is_empty());
    }
}

#[test]
fn item_defaults_match_the_item_category_options() {
    let item = Document::new(1, Kind::Item);
    assert_eq!(item.get("Category"), "Product");
    assert_eq!(item.get("Sub-Category"), "Raw Material");
}
#[test]
fn decimal_totals_discount_tax_and_payment_are_exact() {
    let mut d = Document::new(1, Kind::PurchaseInvoice);
    d.lines = vec![line(&[
        ("Qty", "3"),
        ("Unit Price", "0.10"),
        ("Discount", "10"),
        ("Tax %", "10"),
    ])];
    d.set("Amount Paid", "0.10");
    d.recalculate().unwrap();
    // 3 x 0.10 = 0.30, less 10 % = 0.27, plus 10 % tax = 0.297 -> 0.30
    assert_eq!(num(&d.fields, "Total Amount").unwrap(), dec!(0.30));
    assert_eq!(num(&d.fields, "Total Discount").unwrap(), dec!(0.03));
    assert_eq!(num(&d.fields, "Balance Due").unwrap(), dec!(0.20));
    d.set("Amount Paid", "1");
    assert!(d.recalculate().is_err());
}
#[test]
fn trip_roundtrip_persists_flight_and_draft_status() {
    let (_, service, c) = setup();
    let mut d = Document::new(c, Kind::Trip);
    d.set("Flight", "One-way");
    d.set("Budget limit", "42.50");
    let saved = service.save(&d).unwrap();
    let actual = service.list(c, Kind::Trip).unwrap();
    assert_eq!(actual[0], saved);
    assert_eq!(actual[0].get("Flight"), "One-way");
    d.set("Budget limit", "bad");
    assert!(service.save(&d).is_err());
    d.set("Budget limit", "-1");
    assert!(service.save(&d).is_err());
}

#[test]
fn saved_documents_survive_database_close_and_reopen() {
    let unique = format!(
        "memonbooks-reopen-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap_or_default()
    );
    let path = std::env::temp_dir().join(unique).join("app.sqlite3");
    let company_id;
    let saved;
    {
        let db = Database::open(&path).unwrap();
        db.run_migrations(&memonbooks::all_migrations()).unwrap();
        company_id = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("Reopen test", "PKR"))
            .unwrap()
            .id
            .unwrap();
        let service = DocumentService::new(db);
        let mut trip = Document::new(company_id, Kind::Trip);
        trip.set("Name", "Persisted trip");
        trip.set("Budget limit", "125.50");
        saved = service.save(&trip).unwrap();
    }
    {
        let db = Database::open(&path).unwrap();
        db.run_migrations(&memonbooks::all_migrations()).unwrap();
        let reopened = DocumentService::new(db)
            .list(company_id, Kind::Trip)
            .unwrap();
        assert_eq!(reopened, vec![saved]);
    }
    std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
}

#[test]
fn posted_invoice_and_stock_are_atomic_and_immutable() {
    let (db, s, c) = setup();
    let mut d = sale(c);
    d.status = "Posted".into();
    let saved = s.save(&d).unwrap();
    assert!(saved.transaction_id.is_some());
    assert_eq!(
        AccountingRepository::new(db.clone())
            .list_open_receivables_for_company(c)
            .unwrap()[0]
            .amount,
        dec!(110)
    );
    assert!(s.save(&saved).is_err());
    assert!(s.delete(c, &[saved.id.unwrap()]).is_err());
    let tb = AccountingRepository::new(db)
        .trial_balance_as_of(c, parse_date("2026-12-31").unwrap())
        .unwrap();
    assert_eq!(tb.total_debits(), tb.total_credits());
}
#[test]
fn failed_stock_validation_rolls_back_document_ledger_and_receivable() {
    let (db, s, c) = setup();
    let mut d = sale(c);
    d.status = "Posted".into();
    d.set("Location", "999 · Missing");
    assert!(s.save(&d).is_err());
    assert!(s.list(c, Kind::SaleInvoice).unwrap().is_empty());
    let a = AccountingRepository::new(db);
    assert!(a.list_transactions_for_company(c).unwrap().is_empty());
    assert!(a.list_open_receivables_for_company(c).unwrap().is_empty());
}
#[test]
fn editing_stock_document_replaces_effect_instead_of_doubling() {
    let (db, s, c) = setup();
    // A draft moves no stock (artifact `stockEffects`); a dispatched challan does.
    let mut d = Document::new(c, Kind::DeliveryChallan);
    d.set("Customer", "1 · Customer");
    d.set("Location", "1 · Main");
    d.status = "Dispatched".into();
    d.lines[0].insert("Item".into(), "1 · Widget".into());
    d.lines[0].insert("Delivered".into(), "1".into());
    let saved = s.save(&d).unwrap();
    d = saved;
    d.lines[0].insert("Delivered".into(), "3".into());
    let saved = s.save(&d).unwrap();
    let qty = db
        .with_connection(|conn| {
            Ok(conn.query_row(
                "SELECT quantity_delta FROM stock_movements WHERE reference=?",
                [format!("workflow:{}", saved.id.unwrap())],
                |r| r.get::<_, String>(0),
            )?)
        })
        .unwrap();
    assert_eq!(qty, "-3");
    assert!(s.save(&d).is_err());
    s.delete(c, &[saved.id.unwrap()]).unwrap();
    let count = db
        .with_connection(|conn| {
            Ok(
                conn.query_row("SELECT count(*) FROM stock_movements", [], |r| {
                    r.get::<_, i64>(0)
                })?,
            )
        })
        .unwrap();
    assert_eq!(count, 1, "only the opening stock row is left");
}

#[test]
fn posted_purchase_and_sale_returns_reverse_stock_in_their_location() {
    let (db, service, company) = setup();
    for (kind, party_key, party, direction) in [
        (Kind::PurchaseReturn, "Vendor", "1 · Vendor", -1),
        (Kind::SaleReturn, "Customer", "1 · Customer", 1),
    ] {
        let mut returned = Document::new(company, kind);
        returned.set("Date", "2026-10-04");
        returned.set(party_key, party);
        returned.set("Location", "1 · Warehouse");
        returned.lines = vec![line(&[
            ("Item", "1 · Widget"),
            ("Qty", "1"),
            ("Unit Price", "50"),
        ])];
        returned.status = "Posted".into();
        let saved = service.save(&returned).unwrap();
        let stock_delta = db
            .with_connection(|connection| {
                Ok(connection.query_row(
                    "SELECT quantity_delta FROM stock_movements WHERE reference=?",
                    [format!("workflow:{}", saved.id.unwrap())],
                    |row| row.get::<_, String>(0),
                )?)
            })
            .unwrap();
        assert_eq!(stock_delta.parse::<i32>().unwrap(), direction);
    }
    assert_eq!(
        InventoryRepository::new(db)
            .on_hand_quantity(company, 1, 1)
            .unwrap(),
        dec!(100) // the opening 100, one out and one back
    );
}

#[test]
fn conversion_is_new_draft_and_carries_source_link() {
    let (_, s, c) = setup();
    let mut d = Document::new(c, Kind::PurchaseOrder);
    d.lines = vec![line(&[
        ("Qty", "2"),
        ("Rate", "12.50"),
        ("Item", "1 · Widget"),
    ])];
    assert!(d.convert().is_err());
    let original = s.save(&d).unwrap();
    let converted = original.convert().unwrap();
    assert_eq!(converted.kind, Kind::GoodsReceipt);
    assert_eq!(converted.id, None);
    assert_eq!(converted.get("Link to PO"), original.number);
    assert_eq!(get(&converted.lines[0], "Accepted"), "2");
    assert_eq!(get(&converted.lines[0], "Unit Cost"), "12.50");
}
#[test]
fn template_has_no_identity_status_or_attachments() {
    let (_, s, c) = setup();
    let mut d = Document::new(c, Kind::Quotation);
    d.set("Notes/Memo", "Reusable");
    s.save_template(&d, "Retail").unwrap();
    let new = s.template(c, Kind::Quotation, "Retail").unwrap();
    assert!(new.id.is_none());
    assert_eq!(new.status, "Draft");
    assert_eq!(new.get("Notes/Memo"), "Reusable");
    assert_eq!(s.templates(c, Kind::Quotation).unwrap(), vec!["Retail"]);
}
#[test]
fn employee_custom_fields_status_leave_date_and_payroll_duplicates() {
    let (_, s, c) = setup();
    let mut e = Document::new(c, Kind::Employee);
    e.set("First Name", "Ada");
    e.set("Last Name", "Example");
    e.set("Basic Salary / Hourly Rate", "3100");
    e.set("Leave Date", "2026-12-31");
    e.set("Custom 1 name", "Badge");
    e.set("Custom 1 value", "R-42");
    let e = s.save(&e).unwrap();
    assert_eq!(
        s.list(c, Kind::Employee).unwrap()[0].get("Leave Date"),
        "2026-12-31"
    );
    assert_eq!(
        s.list(c, Kind::Employee).unwrap()[0].get("Custom 1 value"),
        "R-42"
    );
    assert_eq!(
        s.generate_payroll(c, "2026-10", &[e.id.unwrap()]).unwrap(),
        (1, 0)
    );
    assert_eq!(
        s.generate_payroll(c, "2026-10", &[e.id.unwrap()]).unwrap(),
        (0, 1)
    );
    let p = &s.list(c, Kind::Payroll).unwrap()[0];
    assert_eq!(num(&p.fields, "Net Pay").unwrap(), dec!(3100));
    let mut duplicate = p.clone();
    duplicate.id = None;
    assert!(s.save(&duplicate).is_err());
}
#[test]
fn payroll_uses_calendar_days_and_excludes_employer_pf_from_deductions() {
    let mut d = Document::new(1, Kind::Payroll);
    d.set("Period", "2024-02");
    d.set("Days Worked", "29");
    d.set("Basic Salary", "2900");
    d.set("Employer PF", "300");
    d.set("Employee PF", "100");
    d.recalculate().unwrap();
    assert_eq!(d.get("Days in Month"), "29");
    assert_eq!(num(&d.fields, "Net Pay").unwrap(), dec!(2800));
}
#[test]
fn unbalanced_journal_is_rejected_without_persistence() {
    let (_, s, c) = setup();
    let mut d = Document::new(c, Kind::JournalVoucher);
    d.status = "Posted".into();
    d.set("Date", "2026-10-04");
    d.lines = vec![
        line(&[("Account", "1 · Cash"), ("Debit", "100")]),
        line(&[("Account", "6 · Sales"), ("Credit", "99")]),
    ];
    assert!(s.save(&d).is_err());
    assert!(s.list(c, Kind::JournalVoucher).unwrap().is_empty());
}
#[test]
fn receipt_allocates_oldest_invoice_and_reduces_outstanding() {
    let (db, s, c) = setup();
    let mut first = sale(c);
    first.status = "Posted".into();
    s.save(&first).unwrap();
    s.save(&first).unwrap();
    let mut receipt = Document::new(c, Kind::CashReceipt);
    receipt.status = "Posted".into();
    receipt.set("Date", "2026-10-04");
    receipt.set("Customer", "1 · Customer");
    receipt.set("Cash Account", "1 · Cash");
    receipt.lines = vec![line(&[("Amount", "150"), ("Customer", "1 · Customer")])];
    s.save(&receipt).unwrap();
    let open = AccountingRepository::new(db)
        .list_open_receivables_for_company(c)
        .unwrap();
    assert_eq!(open.len(), 1);
    assert_eq!(open[0].balance(), dec!(70));
}

#[test]
fn maintains_existing_masters_and_synchronizes_extended_fields() {
    let (db, s, c) = setup();
    let vendors = s.list(c, Kind::Vendor).unwrap();
    assert_eq!(vendors.len(), 1);
    assert!(vendors[0].id.unwrap() < 0);
    let mut v = vendors[0].clone();
    v.set("Vendor Name", "Updated Vendor");
    v.set("Company Name", "Company");
    v.set("Phone", "5550100");
    v.set("Mailing Address", "One Example Street");
    let v = s.save(&v).unwrap();
    assert_eq!(s.list(c, Kind::Vendor).unwrap().len(), 1);
    assert_eq!(
        PartyRepository::new(db)
            .list_vendors_for_company(c)
            .unwrap()[0]
            .name,
        "Updated Vendor"
    );
    assert!(s.delete(c, &[v.id.unwrap()]).is_err());
    let mut inactive = v;
    inactive.status = "Inactive".into();
    let inactive = s.save(&inactive).unwrap();
    s.delete(c, &[inactive.id.unwrap()]).unwrap();
    assert!(s.list(c, Kind::Vendor).unwrap().is_empty());
}
#[test]
fn account_parent_cycles_are_rejected_atomically() {
    let (_, s, c) = setup();
    let mut a = Document::new(c, Kind::Account);
    a.set("Account Name", "Parent Account");
    let a = s.save(&a).unwrap();
    let mut b = Document::new(c, Kind::Account);
    b.set("Account Name", "Child Account");
    b.set("Parent Account", a.get("Master ID"));
    let b = s.save(&b).unwrap();
    let mut cycle = a.clone();
    cycle.set("Parent Account", b.get("Master ID"));
    assert!(s.save(&cycle).is_err());
    let saved = s
        .list(c, Kind::Account)
        .unwrap()
        .into_iter()
        .find(|d| d.id == a.id)
        .unwrap();
    assert!(saved.get("Parent Account").is_empty());
}
#[test]
fn stock_master_can_set_quantity_to_zero() {
    let (db, s, c) = setup();
    let mut item = s.list(c, Kind::Item).unwrap()[0].clone();
    item.set("Stock at 1 · Warehouse", "4");
    let mut item = s.save(&item).unwrap();
    item.set("Stock at 1 · Warehouse", "0");
    s.save(&item).unwrap();
    assert_eq!(
        InventoryRepository::new(db)
            .on_hand_quantity(c, 1, 1)
            .unwrap(),
        dec!(0)
    );
}
#[test]
fn payroll_paid_posts_to_ledger_and_locks_record() {
    let (db, s, c) = setup();
    let mut employee = Document::new(c, Kind::Employee);
    employee.set("First Name", "Test");
    employee.set("Last Name", "Employee");
    employee.set("Basic Salary / Hourly Rate", "1000");
    let employee = s.save(&employee).unwrap();
    let mut p = s.payroll_for(&employee, "2026-10").unwrap();
    p.set("Salary Expense Account", "7 · Salaries");
    p.set("Payment Account", "1 · Cash");
    p.set("Payment Date", "2026-10-04");
    p.status = "Paid".into();
    let saved = s.save(&p).unwrap();
    assert!(saved.locked());
    assert_eq!(
        AccountingRepository::new(db)
            .list_transactions_for_company(c)
            .unwrap()[0]
            .total_debits(),
        dec!(1000)
    );
}
#[test]
fn imports_case_insensitive_reordered_headers_and_skips_blank_names() {
    let (_, s, c) = setup();
    let result = s
        .import(
            c,
            Kind::Customer,
            &[
                vec!["EMAIL".into(), "customer name".into()],
                vec!["a@example.test".into(), "Alice".into()],
                vec!["".into(), "".into()],
            ],
        )
        .unwrap();
    assert_eq!(result, (1, 1));
    assert!(s
        .list(c, Kind::Customer)
        .unwrap()
        .iter()
        .any(|d| d.get("Customer Name") == "Alice"));
}

#[test]
fn every_document_type_has_the_artifact_prefix_statuses_and_conversion_chain() {
    use memonbooks::backend::transactions::documents::{MONEY, PURCHASE, SALE};
    let table: [(Kind, &str, &[&str], Option<Kind>); 14] = [
        (Kind::Quotation, "QT", &["Draft", "Sent", "Accepted", "Rejected"], Some(Kind::SaleOrder)),
        (Kind::SaleOrder, "SO", &["Draft", "Confirmed", "Delivered", "Cancelled"], Some(Kind::DeliveryChallan)),
        (Kind::DeliveryChallan, "DC", &["Draft", "Dispatched", "Delivered"], Some(Kind::SaleInvoice)),
        (Kind::SaleInvoice, "SI", &["Draft", "Posted", "Paid"], Some(Kind::SaleReturn)),
        (Kind::SaleReturn, "SR", &["Draft", "Approved", "Posted"], None),
        (Kind::PurchaseOrder, "PO", &["Draft", "Sent", "Received", "Cancelled"], Some(Kind::GoodsReceipt)),
        (Kind::GoodsReceipt, "GR", &["Draft", "Received", "Posted"], Some(Kind::PurchaseInvoice)),
        (Kind::PurchaseInvoice, "PI", &["Draft", "Posted", "Paid"], Some(Kind::PurchaseReturn)),
        (Kind::PurchaseReturn, "PR", &["Draft", "Approved", "Posted"], None),
        (Kind::CashReceipt, "CR", &["Draft", "Posted"], None),
        (Kind::BankReceipt, "BR", &["Draft", "Posted"], None),
        (Kind::CashPayment, "CP", &["Draft", "Posted"], None),
        (Kind::BankPayment, "BP", &["Draft", "Posted"], None),
        (Kind::JournalVoucher, "JV", &["Draft", "Pending Approval", "Approved", "Posted", "Cancelled"], None),
    ];
    for (kind, prefix, statuses, next) in table {
        assert_eq!(kind.prefix(), prefix, "{kind}");
        assert_eq!(kind.statuses(), statuses, "{kind}");
        assert_eq!(kind.next(), next, "{kind}");
        assert!(kind.is_document());
    }
    assert_eq!(SALE.len() + PURCHASE.len() + MONEY.len(), 14);
}

#[test]
fn document_numbers_count_up_from_1001_per_type() {
    let (_, s, c) = setup();
    let first = s.save(&Document::new(c, Kind::Quotation)).unwrap();
    let second = s.save(&Document::new(c, Kind::Quotation)).unwrap();
    let order = s.save(&Document::new(c, Kind::SaleOrder)).unwrap();
    assert_eq!(first.number, "QT-1001");
    assert_eq!(second.number, "QT-1002");
    assert_eq!(order.number, "SO-1001");
}

#[test]
fn stock_moves_only_in_the_statuses_the_artifact_names() {
    use Kind::*;
    assert_eq!(DeliveryChallan.stock_direction("Draft", false), 0);
    assert_eq!(DeliveryChallan.stock_direction("Dispatched", false), -1);
    assert_eq!(SaleInvoice.stock_direction("Posted", false), -1);
    assert_eq!(SaleInvoice.stock_direction("Posted", true), 0);
    assert_eq!(SaleReturn.stock_direction("Posted", false), 1);
    assert_eq!(GoodsReceipt.stock_direction("Received", false), 1);
    assert_eq!(PurchaseInvoice.stock_direction("Paid", false), 1);
    assert_eq!(PurchaseReturn.stock_direction("Approved", false), 0);
    assert_eq!(Quotation.stock_direction("Accepted", false), 0);
}

#[test]
fn payroll_posts_when_approved_only_if_the_auto_post_setting_is_on() {
    use memonbooks::backend::master_lists::settings_store::{SettingsStore, PAYROLL_AUTO_POST};
    let (db, s, c) = setup();
    let mut employee = Document::new(c, Kind::Employee);
    employee.set("First Name", "Test");
    employee.set("Last Name", "Employee");
    employee.set("Basic Salary / Hourly Rate", "1000");
    let employee = s.save(&employee).unwrap();
    let accounting = AccountingRepository::new(db.clone());
    let mut off = s.payroll_for(&employee, "2026-09").unwrap();
    off.set("Salary Expense Account", "7 · Salaries");
    off.set("Payment Account", "1 · Cash");
    off.set("Payment Date", "2026-09-30");
    off.status = "Approved".into();
    let saved = s.save(&off).unwrap();
    assert!(!saved.locked(), "setting off: approval does not post");
    assert!(accounting.list_transactions_for_company(c).unwrap().is_empty());

    SettingsStore::new(db.clone()).set(c, PAYROLL_AUTO_POST, "Yes").unwrap();
    let mut on = s.payroll_for(&employee, "2026-10").unwrap();
    on.set("Salary Expense Account", "7 · Salaries");
    on.set("Payment Account", "1 · Cash");
    on.set("Payment Date", "2026-10-04");
    on.status = "Approved".into();
    let saved = s.save(&on).unwrap();
    assert!(saved.transaction_id.is_some(), "setting on: approval posts at once");
    assert_eq!(accounting.list_transactions_for_company(c).unwrap().len(), 1);
}

fn stock_on_hand(db: &Database, c: i64) -> rust_decimal::Decimal {
    InventoryRepository::new(db.clone()).on_hand_quantity(c, 1, 1).unwrap()
}

fn open_receivable(db: &Database, c: i64) -> rust_decimal::Decimal {
    AccountingRepository::new(db.clone())
        .list_open_receivables_for_company(c)
        .unwrap()
        .iter()
        .map(|r| r.amount - r.amount_paid)
        .sum()
}

#[test]
fn sales_flow_quotation_to_return_moves_stock_posts_and_unposts() {
    let (db, s, c) = setup();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 10).unwrap();

    // Quotation: no books, no stock.
    let mut quote = Document::new(c, Kind::Quotation);
    quote.set("Date", "2026-10-04");
    quote.set("Customer", "1 · Customer");
    quote.lines = vec![line(&[("Item", "1 · Widget"), ("Qty", "10"), ("Unit Price", "100")])];
    quote.status = "Accepted".into();
    let quote = s.save(&quote).unwrap();
    assert_eq!(quote.number, "QT-1001");
    assert_eq!(stock_on_hand(&db, c), dec!(100));
    assert!(AccountingRepository::new(db.clone()).list_transactions_for_company(c).unwrap().is_empty());

    // Sale Order from the quotation.
    let order = s.save(&quote.convert().unwrap()).unwrap();
    assert_eq!(order.kind, Kind::SaleOrder);
    assert_eq!(order.get("Link to Quotation"), "QT-1001");
    assert_eq!(stock_on_hand(&db, c), dec!(100), "an order moves no stock");

    // Delivery Challan: stock leaves once it is Dispatched.
    let mut challan = order.convert().unwrap();
    challan.set("Location", "1 · Warehouse");
    let challan = s.save(&challan).unwrap();
    assert_eq!(stock_on_hand(&db, c), dec!(100), "a draft challan moves no stock");
    let mut dispatched = challan.clone();
    dispatched.status = "Dispatched".into();
    let challan = s.save(&dispatched).unwrap();
    assert_eq!(stock_on_hand(&db, c), dec!(90));

    // Sale Invoice from the challan: stock is not taken twice; posting makes the books.
    let mut invoice = challan.convert().unwrap();
    invoice.set("Location", "1 · Warehouse");
    invoice.set("Amount Received", "400");
    invoice.set("Payment Account", "1 · Cash");
    invoice.status = "Posted".into();
    let invoice = s.save(&invoice).unwrap();
    assert_eq!(invoice.number, "SI-1001");
    assert_eq!(stock_on_hand(&db, c), dec!(90), "the challan already moved the stock");
    assert_eq!(open_receivable(&db, c), dec!(600));
    let entries = AccountingRepository::new(db.clone()).list_transactions_for_company(c).unwrap();
    assert_eq!(entries.len(), 1);
    assert!(entries[0].is_balanced());
    assert!(invoice.locked());

    // Sale Return: Posted adds the stock back.
    let mut ret = invoice.convert().unwrap();
    ret.set("Location", "1 · Warehouse");
    ret.lines[0].insert("Qty".into(), "2".into());
    ret.set("Reason for Return", "Damaged");
    ret.status = "Posted".into();
    let ret = s.save(&ret).unwrap();
    assert_eq!(ret.number, "SR-1001");
    assert_eq!(stock_on_hand(&db, c), dec!(92));

    // Unpost the return: stock goes back out, the entry is reversed, it is a Draft again.
    let ret = s.unpost(c, ret.id.unwrap(), today).unwrap();
    assert_eq!(ret.status, "Draft");
    assert_eq!(stock_on_hand(&db, c), dec!(90));
    assert!(!ret.locked());

    // Unpost the invoice: receivable gone, entry reversed, editable again.
    let invoice = s.unpost(c, invoice.id.unwrap(), today).unwrap();
    assert_eq!(invoice.status, "Draft");
    assert_eq!(open_receivable(&db, c), dec!(0));
    assert!(AccountingRepository::new(db.clone()).list_transactions_for_company(c).unwrap().len() >= 3, "original, reversal of the return, reversal of the invoice");
    // A draft cannot be unposted again.
    assert!(s.unpost(c, invoice.id.unwrap(), today).is_err());
}

#[test]
fn a_sale_that_would_take_stock_below_zero_is_refused() {
    let (db, s, c) = setup();
    let mut challan = Document::new(c, Kind::DeliveryChallan);
    challan.set("Customer", "1 · Customer");
    challan.set("Location", "1 · Warehouse");
    challan.lines = vec![line(&[("Item", "1 · Widget"), ("Delivered", "101"), ("Ordered", "101"), ("Unit Price", "1")])];
    challan.status = "Dispatched".into();
    let err = s.save(&challan).unwrap_err().to_string();
    assert!(err.contains("Not enough stock"), "{err}");
    assert_eq!(stock_on_hand(&db, c), dec!(100));
}

#[test]
fn purchase_flow_order_to_receipt_to_invoice_to_payment_updates_stock_and_payables() {
    let (db, s, c) = setup();
    let mut po = Document::new(c, Kind::PurchaseOrder);
    po.set("Vendor", "1 · Vendor");
    po.lines = vec![line(&[("Item", "1 · Widget"), ("Qty", "10"), ("Rate", "50")])];
    po.status = "Sent".into();
    let po = s.save(&po).unwrap();
    assert_eq!(po.number, "PO-1001");

    let mut receipt = po.convert().unwrap();
    receipt.set("Location", "1 · Warehouse");
    receipt.status = "Received".into();
    let receipt = s.save(&receipt).unwrap();
    assert_eq!(stock_on_hand(&db, c), dec!(110));

    let mut bill = receipt.convert().unwrap();
    bill.set("Vendor Invoice No", "V-77");
    bill.set("Location", "1 · Warehouse");
    bill.set("Amount Paid", "0");
    bill.status = "Posted".into();
    let bill = s.save(&bill).unwrap();
    assert_eq!(stock_on_hand(&db, c), dec!(110), "the receipt already added the stock");
    assert_eq!(bill.get("Total Amount"), "500");
    let payables = AccountingRepository::new(db.clone()).list_open_payables_for_company(c).unwrap();
    assert_eq!(payables.len(), 1);

    // A cash payment allocates to the open bill.
    let mut pay = Document::new(c, Kind::CashPayment);
    pay.set("Date", "2026-10-05");
    pay.set("Vendor", "1 · Vendor");
    pay.set("Cash Account", "1 · Cash");
    pay.lines = vec![line(&[("Vendor", "1 · Vendor"), ("Amount", "200")])];
    pay.status = "Posted".into();
    let pay = s.save(&pay).unwrap();
    assert_eq!(pay.number, "CP-1001");
    let left: rust_decimal::Decimal = AccountingRepository::new(db.clone())
        .list_open_payables_for_company(c)
        .unwrap()
        .iter()
        .map(|p| p.amount - p.amount_paid)
        .sum();
    assert_eq!(left, dec!(300));
}

#[test]
fn a_cash_receipt_pays_an_invoice_and_unposting_gives_the_payment_back() {
    let (db, s, c) = setup();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 10).unwrap();
    let mut invoice = sale(c);
    invoice.status = "Posted".into();
    let invoice = s.save(&invoice).unwrap();
    let total = open_receivable(&db, c);
    assert!(total > dec!(0));
    let mut receipt = Document::new(c, Kind::CashReceipt);
    receipt.set("Date", "2026-10-05");
    receipt.set("Customer", "1 · Customer");
    receipt.set("Cash Account", "1 · Cash");
    receipt.lines = vec![line(&[("Customer", "1 · Customer"), ("Amount", "50")])];
    receipt.status = "Posted".into();
    let receipt = s.save(&receipt).unwrap();
    assert_eq!(open_receivable(&db, c), total - dec!(50));
    s.unpost(c, receipt.id.unwrap(), today).unwrap();
    assert_eq!(open_receivable(&db, c), total, "the payment was given back");
    let _ = invoice;
}

#[test]
fn a_bank_payment_by_cheque_needs_a_cheque_number_and_date() {
    let (_, s, c) = setup();
    let mut p = Document::new(c, Kind::BankPayment);
    p.set("Vendor", "1 · Vendor");
    p.set("Payment Mode", "Cheque");
    p.lines = vec![line(&[("Vendor", "1 · Vendor"), ("Amount", "10")])];
    assert!(s.save(&p).unwrap_err().to_string().contains("cheque number"));
    p.set("Cheque No", "000123");
    p.set("Cheque Date", "");
    assert!(s.save(&p).unwrap_err().to_string().contains("cheque date"));
    p.set("Cheque Date", "2026-10-30");
    assert!(s.save(&p).is_ok());
    let mut transfer = Document::new(c, Kind::BankPayment);
    transfer.set("Vendor", "1 · Vendor");
    transfer.lines = vec![line(&[("Vendor", "1 · Vendor"), ("Amount", "10")])];
    assert_eq!(transfer.get("Payment Mode"), "Online Transfer");
    assert!(s.save(&transfer).is_ok(), "other modes need no cheque");
}

fn posted_voucher(s: &DocumentService, c: i64) -> Document {
    let mut d = Document::new(c, Kind::JournalVoucher);
    d.status = "Posted".into();
    d.set("Date", "2026-10-04");
    d.lines = vec![
        line(&[("Account", "1 · Cash"), ("Debit", "100")]),
        line(&[("Account", "6 · Sales"), ("Credit", "100")]),
    ];
    s.save(&d).unwrap()
}

#[test]
fn reversing_a_posted_journal_voucher_nets_the_books_and_keeps_the_voucher() {
    let (db, s, c) = setup();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 10).unwrap();
    let voucher = posted_voucher(&s, c);
    let entry = voucher.transaction_id.unwrap();
    assert!(s.can_reverse(&voucher));
    assert!(s.reversible_entries(c).unwrap().contains(&entry));
    let reversal = s.reverse(c, voucher.id.unwrap(), today).unwrap();
    assert_eq!(reversal.reverses_transaction_id, Some(entry));
    let accounting = AccountingRepository::new(db.clone());
    let original = accounting.get_transaction(entry).unwrap();
    assert_eq!(
        original.status,
        memonbooks::backend::transactions::transaction_status::TransactionStatus::Reversed
    );
    let cash = accounting.general_ledger_for_account(1, dec!(0), today).unwrap();
    assert_eq!(cash.last().unwrap().running_balance, dec!(0), "debit and reversal cancel");
    let kept = s.get(c, voucher.id.unwrap()).unwrap();
    assert_eq!(kept.status, "Posted", "the voucher stays on file");
    assert!(!s.can_reverse(&kept), "no second reversal");
    assert!(s.reverse(c, voucher.id.unwrap(), today).is_err());
    assert!(!s.reversible_entries(c).unwrap().contains(&reversal.id.unwrap()), "a reversal is not reversed again");
}

#[test]
fn a_reversed_voucher_can_still_be_unposted_and_other_documents_cannot_be_reversed() {
    let (_, s, c) = setup();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 10).unwrap();
    let voucher = posted_voucher(&s, c);
    s.reverse(c, voucher.id.unwrap(), today).unwrap();
    let draft = s.unpost(c, voucher.id.unwrap(), today).unwrap();
    assert_eq!(draft.status, "Draft", "unpost skips the reversal already made");
    let mut invoice = sale(c);
    invoice.status = "Posted".into();
    let invoice = s.save(&invoice).unwrap();
    assert!(s.reverse(c, invoice.id.unwrap(), today).is_err());
    assert!(s.reverse_entry(c, invoice.transaction_id.unwrap(), today).is_err());
    assert!(!s.reversible_entries(c).unwrap().contains(&invoice.transaction_id.unwrap()));
}

#[test]
fn a_manual_journal_entry_without_a_document_can_be_reversed() {
    use memonbooks::backend::transactions::{transaction::Transaction, transaction_lines::TransactionLine, transaction_types::TransactionType};
    let (db, s, c) = setup();
    let today = chrono::NaiveDate::from_ymd_opt(2026, 10, 10).unwrap();
    let t = Transaction::new(c, TransactionType::ManualJournal, today)
        .with_line(TransactionLine::debit(1, dec!(40)))
        .with_line(TransactionLine::credit(6, dec!(40)));
    let t = AccountingRepository::new(db).post_transaction(&t).unwrap();
    let id = t.id.unwrap();
    assert!(s.reversible_entries(c).unwrap().contains(&id));
    assert!(s.reverse_entry(c, id, today).is_ok());
    assert!(s.reverse_entry(c, id, today).is_err(), "already reversed");
}

#[test]
fn archiving_sets_a_record_aside_without_touching_it_and_restoring_brings_it_back() {
    let (_, s, c) = setup();
    let mut invoice = sale(c);
    invoice.status = "Posted".into();
    let invoice = s.save(&invoice).unwrap();
    let draft = s.save(&sale(c)).unwrap();
    assert!(!invoice.archived && !draft.archived);
    let ids = [invoice.id.unwrap(), draft.id.unwrap()];
    assert_eq!(s.set_archived(c, &ids, true).unwrap(), 2, "a posted record can be archived");
    assert_eq!(s.set_archived(c, &ids, true).unwrap(), 0, "already archived");
    let listed = s.list(c, Kind::SaleInvoice).unwrap();
    assert!(listed.iter().all(|d| d.archived));
    let kept = s.get(c, invoice.id.unwrap()).unwrap();
    assert_eq!((kept.status.as_str(), kept.revision), ("Posted", invoice.revision), "only the flag changed");
    // Editing an archived draft keeps it archived.
    let mut edited = s.get(c, draft.id.unwrap()).unwrap();
    edited.set("Notes/Memo", "still archived");
    let edited = s.save(&edited).unwrap();
    assert!(s.get(c, edited.id.unwrap()).unwrap().archived);
    assert_eq!(s.set_archived(c, &ids[..1], false).unwrap(), 1);
    assert!(!s.get(c, ids[0]).unwrap().archived);
    assert!(s.get(c, ids[1]).unwrap().archived);
}
#[test]
fn a_typed_number_is_kept_unique_and_can_be_changed_on_a_draft() {
    let (_db, s, c) = setup();
    assert_eq!(s.next_number(c, Kind::SaleInvoice), "SI-1001");
    let mut first = sale(c);
    first.number = "INV-77".into();
    let first = s.save(&first).unwrap();
    assert_eq!(first.number, "INV-77");
    // An empty number still gets the next automatic one.
    let second = s.save(&sale(c)).unwrap();
    assert_eq!(second.number, "SI-1001");
    // The same number again is refused; trimmed.
    let mut dup = sale(c);
    dup.number = " INV-77 ".into();
    assert!(s.save(&dup).unwrap_err().to_string().contains("already used"));
    // The database keeps numbers unique across the company, so another kind is refused too.
    let mut quote = Document::new(c, Kind::Quotation);
    quote.number = "INV-77".into();
    quote.set("Customer", "1 · Customer");
    quote.lines = vec![line(&[("Item", "1 · Widget"), ("Qty", "1"), ("Unit Price", "5")])];
    assert!(s.save(&quote).unwrap_err().to_string().contains("already used"));
    // Renaming a draft works, to a free number only.
    let mut edit = s.get(c, second.id.unwrap()).unwrap();
    edit.number = "INV-77".into();
    assert!(s.save(&edit).is_err());
    edit.number = "INV-78".into();
    let renamed = s.save(&edit).unwrap();
    assert_eq!(renamed.number, "INV-78");
    assert_eq!(s.get(c, renamed.id.unwrap()).unwrap().number, "INV-78");
    // Saving a record under its own number is not a clash.
    assert!(s.save(&renamed).is_ok());
}
#[test]
fn the_discount_is_a_percentage_of_quantity_times_price() {
    let mut d = sale_with_discount("25");
    d.recalculate().unwrap();
    // 2 x 50 = 100, less 25 % = 75, plus 10 % tax = 82.50
    assert_eq!(num(&d.fields, "Total Discount").unwrap(), dec!(25));
    assert_eq!(num(&d.fields, "Total Amount").unwrap(), dec!(82.50));
    assert!(sale_with_discount("101").recalculate().is_err());
}
fn sale_with_discount(percent: &str) -> Document {
    let mut d = sale(1);
    d.lines[0].insert("Discount".into(), percent.into());
    d
}
