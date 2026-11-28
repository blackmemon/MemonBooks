//! End-to-end flows through the document service and the ledger: totals,
//! stock and account balances are asserted at each step, and the trial
//! balance must stay balanced after every posting, unposting or reversal.

use chrono::NaiveDate;
use memonbooks::{
    backend::{
        accounting::{
            accounting_rules::AccountType, chart_of_accounts::Account, fiscal_periods::FiscalPeriod,
        },
        core::{roles::Role, users::User},
        inventory::{products::Product, warehouses::Warehouse},
        master_lists::{ListKind, MasterRecord},
        organization::companies::Company,
        parties::{customers::Customer, vendors::Vendor},
        pos::{
            payments::{PaymentMethod, PosPayment},
            sales::{PosSale, PosSaleLine},
            sessions::PosSession,
            terminals::Terminal,
        },
        repositories::{
            accounting_repository::AccountingRepository, inventory_repository::InventoryRepository,
            organization_repository::OrganizationRepository, party_repository::PartyRepository,
            user_repository::UserRepository,
        },
        services::{
            document_service::DocumentService,
            hr_service::{HrService, APPROVE},
            inventory_service::InventoryService,
            sales_service::SalesService,
        },
        transactions::documents::*,
    },
    database::database::Database,
};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;

const CASH: i64 = 1;
const RECEIVABLE: i64 = 2;
const INVENTORY: i64 = 3;
const PAYABLE: i64 = 4;
const TAX: i64 = 5;
const SALES: i64 = 6;
const SALARIES: i64 = 7;

fn day(s: &str) -> NaiveDate {
    parse_date(s).unwrap()
}

fn setup() -> (Database, DocumentService, i64) {
    let db = Database::open_in_memory().unwrap();
    db.run_migrations(&memonbooks::all_migrations()).unwrap();
    let company = OrganizationRepository::new(db.clone())
        .create_company(&Company::new("Test", "PKR"))
        .unwrap()
        .id
        .unwrap();
    let r = AccountingRepository::new(db.clone());
    r.create_fiscal_period(&FiscalPeriod::new(company, "2026", day("2026-01-01"), day("2026-12-31")))
        .unwrap();
    for (code, name, kind) in [
        ("100", "Cash", AccountType::Asset),
        ("110", "Accounts Receivable (Debtors)", AccountType::Asset),
        ("120", "Inventory", AccountType::Asset),
        ("200", "Accounts Payable (Creditors)", AccountType::Liability),
        ("210", "Taxes Payable", AccountType::Liability),
        ("400", "Sales", AccountType::Revenue),
        ("500", "Salaries", AccountType::Expense),
    ] {
        r.create_account(&Account::new(company, code, name, kind)).unwrap();
    }
    let p = PartyRepository::new(db.clone());
    p.create_customer(&Customer::new(company, "Customer")).unwrap();
    p.create_vendor(&Vendor::new(company, "Vendor")).unwrap();
    let i = InventoryRepository::new(db.clone());
    i.create_product(&Product::new(company, "ITEM", "Widget")).unwrap();
    i.create_warehouse(&Warehouse::new(company, "WH", "Warehouse")).unwrap();
    i.create_warehouse(&Warehouse::new(company, "WH2", "Second Warehouse")).unwrap();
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
    kv.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect()
}

/// Net balance (debit less credit) of an account, from the trial balance;
/// the trial balance itself must be balanced every time it is read.
fn balance(db: &Database, company: i64, account: i64) -> Decimal {
    let tb = AccountingRepository::new(db.clone())
        .trial_balance_as_of(company, day("2026-12-31"))
        .unwrap();
    assert!(tb.is_balanced(), "trial balance out of balance: {} vs {}", tb.total_debits(), tb.total_credits());
    tb.lines
        .iter()
        .find(|l| l.account_id == account)
        .map(|l| l.debit - l.credit)
        .unwrap_or_default()
}

fn total(d: &Document) -> Decimal {
    num(&d.fields, "Total Amount").unwrap()
}

fn stock(db: &Database, company: i64, warehouse: i64) -> Decimal {
    InventoryRepository::new(db.clone()).on_hand_quantity(company, 1, warehouse).unwrap()
}

fn open_receivable(db: &Database, c: i64) -> Decimal {
    AccountingRepository::new(db.clone())
        .list_open_receivables_for_company(c)
        .unwrap()
        .iter()
        .map(|r| r.amount - r.amount_paid)
        .sum()
}

fn open_payable(db: &Database, c: i64) -> Decimal {
    AccountingRepository::new(db.clone())
        .list_open_payables_for_company(c)
        .unwrap()
        .iter()
        .map(|r| r.amount - r.amount_paid)
        .sum()
}

#[test]
fn sales_chain_keeps_totals_stock_and_the_ledger_consistent_through_post_and_unpost() {
    let (db, s, c) = setup();
    let today = day("2026-10-10");

    let mut quote = Document::new(c, Kind::Quotation);
    quote.set("Date", "2026-10-04");
    quote.set("Customer", "1 · Customer");
    quote.lines = vec![line(&[("Item", "1 · Widget"), ("Qty", "10"), ("Unit Price", "100"), ("Tax %", "10")])];
    quote.status = "Accepted".into();
    let quote = s.save(&quote).unwrap();
    assert_eq!(total(&quote), dec!(1100), "1000 plus 10 % tax");
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(0));

    let order = s.save(&quote.convert().unwrap()).unwrap();
    assert_eq!(total(&order), dec!(1100));
    assert_eq!(stock(&db, c, 1), dec!(100));

    let mut challan = order.convert().unwrap();
    challan.set("Location", "1 · Warehouse");
    challan.status = "Dispatched".into();
    let challan = s.save(&challan).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(90));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(0), "a challan makes no entry");

    let mut invoice = challan.convert().unwrap();
    invoice.set("Location", "1 · Warehouse");
    invoice.status = "Posted".into();
    let invoice = s.save(&invoice).unwrap();
    assert_eq!(total(&invoice), dec!(1100));
    assert_eq!(stock(&db, c, 1), dec!(90));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(1100));
    // Like the artifact's posting, the whole total (tax included) is revenue.
    assert_eq!(balance(&db, c, SALES), dec!(-1100));
    assert_eq!(balance(&db, c, TAX), dec!(0));
    assert_eq!(open_receivable(&db, c), dec!(1100));

    let mut ret = invoice.convert().unwrap();
    ret.set("Location", "1 · Warehouse");
    ret.lines[0].insert("Qty".into(), "2".into());
    ret.status = "Posted".into();
    let ret = s.save(&ret).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(92));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(880), "1100 less the 220 credited");
    assert_eq!(balance(&db, c, SALES), dec!(-880));

    let ret = s.unpost(c, ret.id.unwrap(), today).unwrap();
    assert_eq!(ret.status, "Draft");
    assert_eq!(stock(&db, c, 1), dec!(90));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(1100));

    let invoice = s.unpost(c, invoice.id.unwrap(), today).unwrap();
    assert_eq!(invoice.status, "Draft");
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(0));
    assert_eq!(balance(&db, c, SALES), dec!(0));
    assert_eq!(balance(&db, c, TAX), dec!(0));
    assert_eq!(open_receivable(&db, c), dec!(0));
    assert_eq!(stock(&db, c, 1), dec!(90), "the dispatched challan still holds its stock");
}

#[test]
fn a_receipt_settles_an_invoice_in_parts_and_unposting_gives_each_part_back() {
    let (db, s, c) = setup();
    let today = day("2026-10-10");
    let mut invoice = Document::new(c, Kind::SaleInvoice);
    invoice.set("Date", "2026-10-04");
    invoice.set("Customer", "1 · Customer");
    invoice.set("Location", "1 · Warehouse");
    invoice.lines = vec![line(&[("Item", "1 · Widget"), ("Qty", "4"), ("Unit Price", "250")])];
    invoice.status = "Posted".into();
    s.save(&invoice).unwrap();
    assert_eq!(open_receivable(&db, c), dec!(1000));

    let receive = |amount: &str| {
        let mut r = Document::new(c, Kind::CashReceipt);
        r.set("Date", "2026-10-05");
        r.set("Customer", "1 · Customer");
        r.set("Cash Account", "1 · Cash");
        r.lines = vec![line(&[("Customer", "1 · Customer"), ("Amount", amount)])];
        r.status = "Posted".into();
        s.save(&r).unwrap()
    };
    let first = receive("300");
    receive("700");
    assert_eq!(open_receivable(&db, c), dec!(0));
    assert_eq!(balance(&db, c, CASH), dec!(1000));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(0));

    s.unpost(c, first.id.unwrap(), today).unwrap();
    assert_eq!(open_receivable(&db, c), dec!(300));
    assert_eq!(balance(&db, c, CASH), dec!(700));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(300));

    let mut over = Document::new(c, Kind::CashReceipt);
    over.set("Date", "2026-10-06");
    over.set("Customer", "1 · Customer");
    over.set("Cash Account", "1 · Cash");
    over.lines = vec![line(&[("Customer", "1 · Customer"), ("Amount", "301")])];
    over.status = "Posted".into();
    s.save(&over).unwrap();
    assert_eq!(open_receivable(&db, c), dec!(0), "the open 300 is settled");
    assert_eq!(balance(&db, c, CASH), dec!(1001));
    assert_eq!(balance(&db, c, RECEIVABLE), dec!(-1), "the extra 1 stays with the customer as an advance");
}

#[test]
fn purchase_chain_adds_stock_once_posts_the_bill_and_a_payment_settles_it() {
    let (db, s, c) = setup();
    let today = day("2026-10-10");
    let mut po = Document::new(c, Kind::PurchaseOrder);
    po.set("Vendor", "1 · Vendor");
    po.lines = vec![line(&[("Item", "1 · Widget"), ("Qty", "10"), ("Rate", "50")])];
    po.status = "Sent".into();
    let po = s.save(&po).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(100));

    let mut receipt = po.convert().unwrap();
    receipt.set("Location", "1 · Warehouse");
    receipt.status = "Received".into();
    let receipt = s.save(&receipt).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(110));
    assert_eq!(balance(&db, c, PAYABLE), dec!(0), "a receipt makes no entry");

    let mut bill = receipt.convert().unwrap();
    bill.set("Vendor Invoice No", "V-77");
    bill.set("Location", "1 · Warehouse");
    bill.status = "Posted".into();
    let bill = s.save(&bill).unwrap();
    assert_eq!(total(&bill), dec!(500));
    assert_eq!(stock(&db, c, 1), dec!(110));
    assert_eq!(balance(&db, c, PAYABLE), dec!(-500));
    assert_eq!(balance(&db, c, INVENTORY), dec!(500));
    assert_eq!(open_payable(&db, c), dec!(500));

    let mut pay = Document::new(c, Kind::CashPayment);
    pay.set("Date", "2026-10-05");
    pay.set("Vendor", "1 · Vendor");
    pay.set("Cash Account", "1 · Cash");
    pay.lines = vec![line(&[("Vendor", "1 · Vendor"), ("Amount", "200")])];
    pay.status = "Posted".into();
    let pay = s.save(&pay).unwrap();
    assert_eq!(open_payable(&db, c), dec!(300));
    assert_eq!(balance(&db, c, PAYABLE), dec!(-300));
    assert_eq!(balance(&db, c, CASH), dec!(-200));

    s.unpost(c, pay.id.unwrap(), today).unwrap();
    assert_eq!(open_payable(&db, c), dec!(500));
    assert_eq!(balance(&db, c, CASH), dec!(0));

    // Return half of the goods: stock leaves, the bill shrinks.
    let mut ret = bill.convert().unwrap();
    ret.set("Location", "1 · Warehouse");
    ret.lines[0].insert("Qty".into(), "5".into());
    ret.status = "Posted".into();
    s.save(&ret).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(105));
    assert_eq!(balance(&db, c, PAYABLE), dec!(-250));
}

#[test]
fn a_pos_sale_posts_revenue_and_cash_and_the_books_stay_balanced() {
    let (db, _, c) = setup();
    let role = UserRepository::new(db.clone()).create_role(&Role::new("Cashier")).unwrap();
    let cashier = UserRepository::new(db.clone())
        .create_user(&User::new("cashier", "Cashier One", "hash", role.id.unwrap()))
        .unwrap();
    let service = SalesService::new(db.clone());
    let terminal = service.create_terminal(&Terminal::new(c, 1, "Front")).unwrap();
    let session = service
        .open_session(&PosSession::open(terminal.id.unwrap(), cashier.id.unwrap(), dec!(0)))
        .unwrap();
    let mut sale = PosSale::new(c, terminal.id.unwrap(), session.id.unwrap(), day("2026-10-04"));
    sale.lines.push(PosSaleLine::new(1, SALES, "Widget", dec!(3), dec!(50)));
    sale.payments.push(PosPayment::new(PaymentMethod::Cash, dec!(150)));
    let (posted, entry) = service.post_pos_sale(&sale, &[(PaymentMethod::Cash, CASH)]).unwrap();
    assert!(entry.is_balanced());
    assert!(posted.transaction_id.is_some());
    assert_eq!(balance(&db, c, CASH), dec!(150));
    assert_eq!(balance(&db, c, SALES), dec!(-150));
    assert_eq!(stock(&db, c, 1), dec!(97), "the sale takes the stock from the terminal's warehouse");

    // More than is on hand is refused and leaves nothing behind.
    let mut big = PosSale::new(c, terminal.id.unwrap(), session.id.unwrap(), day("2026-10-04"));
    big.lines.push(PosSaleLine::new(1, SALES, "Widget", dec!(500), dec!(1)));
    big.payments.push(PosPayment::new(PaymentMethod::Cash, dec!(500)));
    assert!(service.post_pos_sale(&big, &[(PaymentMethod::Cash, CASH)]).is_err());
    assert_eq!(balance(&db, c, CASH), dec!(150));
    assert_eq!(stock(&db, c, 1), dec!(97));
}

#[test]
fn a_payroll_run_creates_one_record_per_employee_and_payment_posts_the_salary() {
    let (db, s, c) = setup();
    let mut employee = Document::new(c, Kind::Employee);
    employee.set("First Name", "Ada");
    employee.set("Last Name", "Example");
    employee.set("Basic Salary / Hourly Rate", "3100");
    let employee = s.save(&employee).unwrap();
    assert_eq!(s.generate_payroll(c, "2026-10", &[employee.id.unwrap()]).unwrap(), (1, 0));
    assert_eq!(s.generate_payroll(c, "2026-10", &[employee.id.unwrap()]).unwrap(), (0, 1), "no second run for the period");
    assert_eq!(balance(&db, c, SALARIES), dec!(0), "a draft payroll posts nothing");

    let mut payroll = s.list(c, Kind::Payroll).unwrap().remove(0);
    assert_eq!(num(&payroll.fields, "Net Pay").unwrap(), dec!(3100));
    payroll.set("Salary Expense Account", "7 · Salaries");
    payroll.set("Payment Account", "1 · Cash");
    payroll.set("Payment Date", "2026-10-31");
    payroll.status = "Paid".into();
    let paid = s.save(&payroll).unwrap();
    assert!(paid.locked());
    assert_eq!(balance(&db, c, SALARIES), dec!(3100));
    assert_eq!(balance(&db, c, CASH), dec!(-3100));

    let undone = s.unpost(c, paid.id.unwrap(), day("2026-11-01")).unwrap();
    assert_eq!(undone.status, "Draft");
    assert_eq!(balance(&db, c, SALARIES), dec!(0));
    assert_eq!(balance(&db, c, CASH), dec!(0));
}

#[test]
fn a_leave_request_goes_through_both_approval_levels_and_marks_the_days() {
    let (db, s, c) = setup();
    let mut employee = Document::new(c, Kind::Employee);
    employee.set("First Name", "Hira");
    employee.set("Last Name", "Malik");
    employee.set("Basic Salary / Hourly Rate", "50000");
    s.save(&employee).unwrap();
    let hr = HrService::new(db.clone());
    let mut leave_type = MasterRecord::new(c, ListKind::LeaveTypes);
    leave_type.name = "Annual".into();
    leave_type.values = vec!["14".into(), "Yes".into(), "0".into(), "No".into()];
    memonbooks::backend::master_lists::MasterListRepository::new(db.clone()).save(&leave_type).unwrap();

    let mut request = MasterRecord::new(c, ListKind::LeaveRequests);
    request.name = "Hira Malik".into();
    for (k, v) in [("Leave type", "Annual"), ("From", "2026-12-01"), ("To", "2026-12-03")] {
        let i = ListKind::LeaveRequests.fields().iter().position(|f| *f == k).unwrap();
        request.values.resize(i + 1, String::new());
        request.values[i] = v.to_string();
    }
    let field = |r: &MasterRecord, k: &str| {
        let i = r.list.fields().iter().position(|f| *f == k).unwrap();
        r.values.get(i).cloned().unwrap_or_default()
    };
    let saved = hr.save(c, "Hira", day("2026-11-26"), &request).unwrap();
    assert_eq!(field(&saved, "Days"), "3");
    assert_eq!(field(&saved, "Status"), "Pending Manager");

    let first = hr.act(c, "Manager", day("2026-11-27"), &saved, APPROVE, "").unwrap();
    assert_eq!(field(&first, "Status"), "Pending HR");
    assert!(hr.list(c, ListKind::Attendance).unwrap().is_empty(), "nothing is marked before the final approval");
    let second = hr.act(c, "HR", day("2026-11-28"), &first, APPROVE, "").unwrap();
    assert_eq!(field(&second, "Status"), "Approved");
    let marks = hr.list(c, ListKind::Attendance).unwrap();
    assert_eq!(marks.len(), 3);
    assert!(marks.iter().all(|m| field(m, "Status") == "Leave"));
    assert!(hr.act(c, "HR", day("2026-11-29"), &second, APPROVE, "").is_err(), "a finished request cannot be approved again");
}

#[test]
fn a_stock_transfer_moves_quantity_between_warehouses_and_the_total_is_unchanged() {
    let (db, _, c) = setup();
    let service = InventoryService::new(db.clone());
    service.transfer(c, 1, 2, 1, dec!(30), day("2026-10-04")).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(70));
    assert_eq!(stock(&db, c, 2), dec!(30));
    assert_eq!(service.transfers(c).unwrap().len(), 1);
    assert!(service.transfer(c, 1, 1, 1, dec!(1), day("2026-10-04")).is_err(), "same warehouse");
    assert!(service.transfer(c, 2, 1, 1, dec!(31), day("2026-10-04")).is_err(), "more than the source holds");
    assert!(service.transfer(c, 2, 1, 1, dec!(0), day("2026-10-04")).is_err());
    service.transfer(c, 2, 1, 1, dec!(30), day("2026-10-05")).unwrap();
    assert_eq!(stock(&db, c, 1), dec!(100));
    assert_eq!(stock(&db, c, 2), dec!(0));
    assert_eq!(balance(&db, c, INVENTORY), dec!(0), "a transfer makes no ledger entry");
}

#[test]
fn reversing_a_journal_voucher_returns_every_account_to_zero_and_the_books_balance() {
    let (db, s, c) = setup();
    let mut voucher = Document::new(c, Kind::JournalVoucher);
    voucher.status = "Posted".into();
    voucher.set("Date", "2026-10-04");
    voucher.lines = vec![
        line(&[("Account", "1 · Cash"), ("Debit", "125.50")]),
        line(&[("Account", "6 · Sales"), ("Credit", "100.50")]),
        line(&[("Account", "5 · Taxes Payable"), ("Credit", "25")]),
    ];
    let voucher = s.save(&voucher).unwrap();
    assert_eq!(balance(&db, c, CASH), dec!(125.50));
    assert_eq!(balance(&db, c, SALES), dec!(-100.50));
    assert_eq!(balance(&db, c, TAX), dec!(-25));

    s.reverse(c, voucher.id.unwrap(), day("2026-10-10")).unwrap();
    for account in [CASH, SALES, TAX] {
        assert_eq!(balance(&db, c, account), dec!(0));
    }
    // Unbalanced vouchers never reach the ledger.
    let mut bad = Document::new(c, Kind::JournalVoucher);
    bad.status = "Posted".into();
    bad.set("Date", "2026-10-04");
    bad.lines = vec![
        line(&[("Account", "1 · Cash"), ("Debit", "10")]),
        line(&[("Account", "6 · Sales"), ("Credit", "9")]),
    ];
    assert!(s.save(&bad).is_err());
    assert_eq!(balance(&db, c, CASH), dec!(0));
}
