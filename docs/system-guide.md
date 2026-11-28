# MemonBooks – System Guide

Updated: Nov 26, 2026

This guide explains every part of MemonBooks: what each page is for, what you can do on it, and how it connects to the rest of the system. It does not cover the visual design.

---

## 1. Overview

MemonBooks is an accounting and business management system for a small trading company. All pages read from one shared set of records, so a number you see in one place is the same number everywhere else.

The left menu has these groups:

- **Overview:** Dashboard, General Ledger, Advanced Search.
- **Sales:** Quotations, Sale Orders, Delivery Challans, Sale Invoices, Sale Returns.
- **Purchases:** Purchase Orders, Goods Receipts, Purchase Invoices, Purchase Returns.
- **Money:** Cash Receipts, Bank Receipts, Cash Payments, Bank Payments, Journal Vouchers.
- **Contacts & Banking:** Customers, Vendors, Bank Accounts, Chart of Accounts.
- **Inventory:** Items, Warehouses, Stores, Units, Item Categories.
- **HR & Payroll:** Employees, HR Admin.
- **Business:** Point of Sale, Reports, Business Setup, Settings, Companies.

How it fits together in short: contacts, items, accounts and warehouses are the master records. Documents (quotations, orders, invoices, receipts, payments, journal vouchers) use those master records. Posted documents create accounting entries and stock movements. The Dashboard, Ledger, Reports and the balances on contacts and bank accounts are all calculated from those entries and movements. HR payroll can now post its own journal vouchers too (section 10).

---

## 2. How the system works

**One shared data set.** Pages never keep their own copies. They calculate what they show from the shared lists every time, so balances, stock and reports always agree.

**Master records and documents.** A master record is something that stays around (a customer, an item, an account). A document records one event (an invoice, a payment).

**Document numbers.** Each document type has a prefix: QT, SO, DC, SI, SR, PO, GR, PI, PR, CR, BR, CP, BP, JV. The next number is suggested automatically. You can change the prefix, the number of digits and the starting number in Settings > Templates > Numbering. The system refuses a number already used by another document of the same type.

**Statuses.** Each document type has its own statuses. For example, a quotation moves through Draft, Sent, Accepted and Rejected. An invoice moves through Draft, Posted and Paid. A Draft document never changes the books or stock.

**Posting.** Only these documents create accounting entries when they reach a posted status: sale and purchase invoices, sale and purchase returns, the four receipt and payment types, and journal vouchers. The entry is numbered JE- plus the document number. Challans and goods receipts move stock but create no entry.

**Stock.** Stock is never typed as a total. It is worked out from opening stock plus every stock-moving document, transfer and POS sale. A document that would take any item below zero is refused.

**Archive, restore, delete.** Records can be archived (hidden but kept), restored, or deleted after a confirmation. Records that are still in use cannot be deleted.

**Validation.** Forms check their fields and show every problem in one message.

**Logging.** Every save, edit, archive, delete and post is written to the Change Log and the Audit Log. These are kept for all time.

**Lists.** Every list has search, tabs or filters, sortable columns, a column chooser, paging, bulk selection, Reset All, Export and an Add button. Clicking a row opens a detail view.

---

## 3. Dashboard, General Ledger, Advanced Search

These pages create no data. They only show what other pages created.

- **Dashboard:** Four cards (Cash & bank, Receivables, Payables, Net profit), a table of journal entries with tabs, and a side panel of account balances.
- **General Ledger:** The history of one account for a date range, with the balance brought forward, each posted line, a running balance and the closing balance. Only posted entries count.
- **Advanced Search:** Finds journal entries by words, date range, amount range and chosen accounts.

---

## 4. Contacts: Customers and Vendors

Customers are who you sell to. Vendors are who you buy from.

Each contact has an ID (CUS- or VEN-), name, company, contact person, phone, email, address, NTN, payment terms, credit limit, opening balance and status. Name and phone are required.

The list shows Debit, Credit and Net Balance, all calculated from posted documents. For a customer, the net balance is what they still owe. For a vendor, it is what you still owe them. The preview shows available credit (credit limit minus balance), their documents, and a T-account.

Payment terms (for example Net 30) fill in the due date automatically on invoices.

---

## 5. Banking: Bank Accounts and Chart of Accounts

**Chart of Accounts.** The list of accounts the books are kept in. Each has a code, name, type (Asset, Liability, Equity, Revenue, Expense), normal side (Debit or Credit), opening balance and status. Accounts shown include:

| Code | Account |
|---|---|
| 1010 | Cash in Hand |
| 1020 / 1030 | Bank – Main / Bank – Savings |
| 1100 | Accounts Receivable |
| 1200 | Inventory |
| 1300 | Input Tax |
| **1400** | **Staff Loans and Advances (new)** |
| 1500 | Fixed Assets |
| 2100 | Accounts Payable |
| 2200 | Output Tax |
| 2300 | Withholding Tax Payable |
| **2400** | **Salaries Payable (new)** |
| **2410** | **Payroll Deductions Payable (new)** |
| 3000 | Owner's Equity |
| 4000 | Sales Revenue |
| 5000 | Cost of Goods Sold |
| 5100 / 5200 | Rent / Utilities Expense |
| 5300 | Salaries Expense |
| 5400 | Depreciation Expense |

An account with a balance, an opening balance or any entry cannot be removed.

**Bank Accounts.** Cash and bank accounts used on receipts, payments and invoices. Each is linked to one account in the chart, and its balance is read from that account, so it always matches the ledger.

---

## 6. Inventory

- **Items:** code (ITM-), name, category, unit, cost, sale price, wholesale price, reorder level, status. Stock Qty and Stock Value are calculated.
- **Units and Item Categories:** short lists that items choose from. A unit or category in use cannot be removed.
- **Warehouses:** four tabs (list, layout and racks, summary, stock). A warehouse can be set up with racks, levels and capacity. A Transfer button moves stock between warehouses.
- **Stores:** shops and outlets. The Point of Sale uses them for its city filter.

Stock moves like this: challans and sale invoices reduce it; sale returns add; goods receipts and purchase invoices add; purchase returns reduce; POS sales reduce warehouse WH-03; transfers move it. An invoice made from a challan or goods receipt that already moved stock does not move it twice.

---

## 7. Transactions: every document type

There are 14 document types in three groups. They share one list page and one form. The form has number, date, party, status, type-specific fields, lines, notes and attachments. From the form you can load or save a template, preview the accounting entries, print to PDF, and convert to the next document.

**Sales chain:** Quotation → Sale Order → Delivery Challan → Sale Invoice → Sale Return.

- Quotation, Sale Order: no books, no stock.
- Delivery Challan: moves stock out once Dispatched or Delivered.
- Sale Invoice: debits the receiving account and Receivables, credits Sales Revenue and Output Tax. Reduces stock unless a challan already did.
- Sale Return: reverses revenue and tax, refunds or reduces Receivables, adds stock back.

**Purchase chain:** Purchase Order → Goods Receipt → Purchase Invoice → Purchase Return.

- Purchase Order: no books, no stock.
- Goods Receipt: adds accepted quantity to stock. Received cannot exceed ordered; accepted cannot exceed received.
- Purchase Invoice: debits Inventory and Input Tax, credits the paying account and Payables. Adds stock unless a receipt already did.
- Purchase Return: debits the refund account and Payables, credits Inventory and Input Tax, reduces stock.

**Money documents:**

- Cash/Bank Receipt: debits cash or bank, credits Receivables (customer) or a chosen account.
- Cash/Bank Payment: debits Payables (vendor) or a chosen account, credits cash or bank, and credits Withholding Tax Payable for tax withheld. Bank payments have a payment mode; a cheque needs number and date.
- Journal Voucher: manual entry with at least two lines, debits equal to credits. Statuses: Draft, Pending Approval, Approved, Posted, Cancelled. HR payroll and settlement vouchers appear here as Posted.

---

## 8. Reports

22 reports in five groups: Financial (Balance Sheet, Profit & Loss, Cash Flow, Trial Balance, General Ledger, General Journal), Sales, Purchases, Inventory (with a FIFO view) and Accounts (customer and vendor ledgers, bank book, account statement, receivable and payable aging). Reports only read data. They use posted entries and current stock. Most can be exported to CSV and printed.

---

## 9. Point of Sale

For fast counter sales. The left side has product search and dropdown filters for category, department and store city. The right side is the cart with quantity controls, promo code, tax (the default rate from Settings) and total. The cashier picks a payment method and presses Charge. The sale is refused if stock is short. A completed sale gets its own number and reduces stock in WH-03. The POS layout is larger than before for easier use on a counter screen.

---

## 10. HR & Payroll

### 10.1 Employees

The list shows each employee as a card with a department filter. Each has an ID (EMP-), name, designation, department, phone, email, joining date, basic salary and status. There is no delete: a person who leaves is set to Archived (this now happens automatically through Final Settlement). The profile has seven tabs: Overview, Personal, Job, Salary, Payroll, Payment and Attendance.

### 10.2 HR Admin: how it is organised

HR Admin has two rows of tabs. The first row is the group; the second row is the page.

| Group | Pages |
|---|---|
| Overview | Overview, Reports, Notifications, Meet the team |
| Time | Attendance, Shifts, Holidays, Biometric, Overtime, Lunch booking |
| Leave | Leave requests, Leave types |
| People | Documents, Contracts, Self-service, Separation |
| Payroll | Payroll, Salary structures, Increments, Loans, Advances, Tax & deductions, Payslips |

Every list here has the usual search, tabs, filters, columns, bulk selection, Reset All and Export CSV. Add, edit and delete write to the Change Log and Audit Log.

### 10.3 Attendance

Each day has a status: Present, Late, Half Day, Absent, Leave or Off. Late is decided by the employee's shift start and grace minutes (the roster shift is used when one is set). Sundays are weekly off. Holidays show as Off.

### 10.4 Shifts and roster (Shift Scheduling, Multiple Shifts)

Shifts have a name, start, end, grace minutes and break minutes. Overnight shifts are supported. You can set a default shift per employee, or assign a shift to one person or everyone for a date range. A weekly table shows who works which shift. Attendance, late marking, biometric import and overtime suggestions all use the employee's shift for that day.

### 10.5 Holiday Calendar

A month calendar shows each holiday as a coloured chip (Public, Company, Optional). Click a day to see its holidays in the side panel and add one. The side panel also shows the next five upcoming holidays. A list with filters and export sits below. Holidays are paid days. They show as Off in attendance and are skipped when leave days are counted.

### 10.6 Leave Management and Leave Approval Workflow

Leave types have days per year, paid or unpaid, carry-forward days and an "encashable" flag. A leave request checks that dates are valid, that there are working days in the range, that it does not overlap another leave, and that the paid-leave balance is enough.

Approval has one or two levels (set on the Leave requests page). With two levels the request goes to the line manager, then to HR. Each step is recorded with who, when and a note. Rejecting needs a reason. When the final approval is given:

- Paid leave is marked as Leave in attendance (paid in payroll).
- Unpaid leave is marked as Absent (unpaid in payroll).
- Cancelling an approved leave removes those marks.

Balances are shown per employee and leave type: days per year minus approved and pending leave.

### 10.7 Employee Document Management and Contracts

**Documents** record each employee's papers: type, name, number, issue date, expiry date and file name. Documents that are expired or expire within 30 days are flagged and counted in a banner.

**Contracts** record type (Permanent, Fixed term, Probation, Part-time, Consultant), start and end dates, probation days, notice days and terms. A fixed-term contract needs an end date. Contracts ending soon are flagged. A Renew button ends the old contract as Renewed and creates a new one starting the next day. The notice period on the active contract is used in Final Settlement.

### 10.8 Biometric Attendance Integration

This app cannot reach a physical device by itself. You add your devices (name, type, location, IP), export the punch log from the device software as CSV, and paste it (`code, YYYY-MM-DD HH:MM`). The employee code is the number in the employee ID (EMP-003 is code 3). For each person and day, the first punch is the in-time and the last is the out-time; late is worked out from the shift. Existing leave marks are not overwritten. Unknown codes are listed as "Unknown code" in the punch table. A "Simulate device sync" button creates demo punches for today.

### 10.9 Overtime Approval

Overtime requests have an employee, month, hours and a rate multiplier. The hourly rate is basic salary divided by working days and 8 hours (daily and hourly staff use their own rate). Requests are Pending until approved or rejected, one by one or in bulk. A "Suggest from attendance" button creates pending requests from out-times after the shift end. Only approved overtime is paid.

### 10.10 Salary Structures and Automated Salary Increments

A **salary structure** is a set of extra earnings and deductions (fixed or percent of basic), for example House rent 10% of basic. It is assigned to an employee. Amounts are pro-rated by paid days and are added on top of basic pay and allowances.

**Increment rules** are a percent or an amount, with a minimum number of months since the last increment (or joining date) and an optional department. To run increments, choose a rule and an effective date. The system lists everyone who qualifies, with the old basic, the increase and the new basic. Applying it changes the basic salary, adds an entry to each employee's increment history (reason "Automatic: rule name"), writes the change log and records the run in the history table. A person who just received an increment is no longer eligible until the minimum months pass again.

### 10.11 Loans, Advances

Loans and advances are requested (by HR or from the self-service page), approved, then paid out. Rules: an advance is at most one month of basic salary and at most 3 instalments; a loan is at most 12 months of basic salary. The instalment is the amount divided by the number of months (the last instalment takes any rounding). Paying out posts a journal voucher: debit Staff Loans and Advances (1400), credit the pay account. Each month's instalment is taken in payroll from the first recovery month. When the balance reaches zero the loan is closed when that payroll is posted. Rejecting needs a reason. A repayment schedule is shown for each loan.

### 10.12 Tax and Deduction Management

Income tax uses annual slabs (from, up to, rate on the excess, fixed tax). Monthly tax is the tax on (monthly gross × 12) divided by 12. The slabs supplied are samples only; please confirm current rates with a tax adviser and edit them. Tax deduction is off by default; turn it on here or on the Payroll page. A preview table shows what tax would be for each employee, even while it is off.

**Deduction rules** are fixed amounts or percentages of gross with an optional monthly cap. Active rules are deducted from every employee in payroll. The two supplied examples are inactive.

### 10.13 Payroll, Approval and Automatic Posting

For each month, payroll for each active employee is: basic pay by paid days (working days Monday to Saturday minus absences and half days; leave and holidays are paid) + allowances + approved bonus + approved overtime + salary structure earnings, minus provident fund, approved manual deductions, structure deductions, deduction rules, loan and advance instalments and income tax.

The run moves through these steps:

1. **Submit for approval** (HR). Status: Pending Approval.
2. **Approve** (finance). Status: Approved. If "Post to accounts automatically" is on, posting happens at once.
3. **Post to accounts.** Status: Posted. A Posted journal voucher is created: debit Salaries Expense (5300) for gross pay; credit Staff Loans and Advances (1400) for recoveries, Withholding Tax Payable (2300) for tax, Payroll Deductions Payable (2410) for provident fund and other deductions, and Salaries Payable (2400) for net pay.
4. **Mark as paid.** Status: Paid. A second voucher debits Salaries Payable and credits the chosen pay account.

"Send back" returns a pending or approved run to Draft. After posting, if attendance or other inputs change, a warning shows the difference between the posted and current figures so an adjustment can be posted. The pay account and the automatic posting switch are set on the Payroll page.

### 10.14 Payslip Template Builder

Choose the title, language (English or Roman Urdu), header line, footer text, and which parts appear: company name, attendance summary, loan balance, leave balance, salary structure name and signature lines. The preview shows the payslip for any employee and month. Download one payslip as PDF, or a payslip register as CSV. The PDF uses plain monospaced text.

### 10.15 Employee Self-Service Portal

Choose an employee to see what they would see: net pay for the month, leave balance, loan and advance balance, open requests, profile, attendance counts, leave balance table, their requests (with Cancel for pending leave) and their documents. They can apply for leave, request an advance or loan, open their payslip or submit a resignation. Requests go into the same approval flows as above. Separate employee sign-ins are created in Settings > Users; this page is the view-as portal.

### 10.16 Resignation and Termination Workflow, and Final Settlement

A separation request has an employee, type (Resignation or Termination), request date, last working day and reason. Only one open request per employee is allowed. Steps:

1. **Submitted** → Approve or Reject (reject needs a reason).
2. **Approved** → Start clearance.
3. **Clearance:** four checks (IT, Finance, HR, Assets). All four must be ticked before settlement.
4. **Final settlement** shows the calculation:
   - Salary for the last month up to the last working day (unless that month's payroll is already posted).
   - Approved bonus and overtime for that month.
   - Leave encashment for encashable paid leave (days × daily rate, basic ÷ 30 for monthly staff).
   - Gratuity (basic × years of service) for employees with gratuity switched on, after one year.
   - Deduction for notice shortfall (resignations only) against the contract notice period.
   - Loan and advance balances still owed.
   - Any other payment or deduction you add.
   The net amount to pay (or to recover) is shown. A statement PDF can be downloaded.
5. **Settle and post:** posts a journal voucher (debit Salaries Expense, credit Staff Loans and Advances for balances, credit the pay account for the net), sets the employee to Archived with a leaving date, closes active loans and ends the active contract.

### 10.17 Other HR pages

- **Overview:** department summary with required headcount (plus and minus buttons).
- **Reports:** Employee, Attendance, Late Arrivals, Absence, Leave, Payroll Summary, Salary Register, Overtime and Deduction, with month, date range and department filters and CSV export.
- **Notifications:** saved in the app. Real email or SMS sending needs a mail or SMS service to be connected.
- **Lunch booking:** three tables with four seats each. A booking is rejected if the table is full.
- **Meet the team:** a directory of active and archived employees.

---

## 11. Business Setup, Settings, Companies and Audit

**Business Setup** holds the small lists other pages choose from: Tax Rates and Codes; Asset Categories and Fixed Assets; Payment Terms, Departments, Cost Centers and Currencies. A department cannot be made inactive while active cost centers use it.

**Settings** has these tabs:

- **Users & Roles:** who can sign in, with roles Administrator, Accountant, Cashier and Viewer, and a permissions guide.
- **Config Lists:** payment terms and the fixed values behind accounting rules, plus voucher cancel reasons.
- **Settings:** business name, currency, fiscal year start, date format, default tax rate and notification emails.
- **Security:** MFA policy, failed sign-in limit, minimum password length, allowed IPs and recent failed sign-ins. Sessions end 24 hours after sign-in.
- **Compliance:** user access review, record access lookup, disclosure list and data retention. Backups are daily and kept for 7 days.
- **Change Log** and **Audit Log:** searchable tables of all changes and activity.
- **Templates:** see section 12.
- **Email Templates:** see section 12.

**Companies** shows the company structure as a tree with parent companies, search, expand and collapse. Add and edit a company.

---

## 12. Templates and printing

Settings > Templates controls how documents print and what they look like as PDF.

**Template Library.** Ten starter templates cover Invoice, Quotation, Purchase Order, Delivery Challan, Receipt, Payment Voucher, Credit Note and Debit Note. You can create, edit, duplicate, delete, preview, save and set a default for each document type. At least one template per type must remain.

**Builder.** Edit the header (company name, address, contact, logo), the title, the columns and fields (including custom fields), totals, notes, terms, footer, QR code, barcode and watermark.

**Print & PDF designer.** Page size (A4, A5, thermal receipt, custom), portrait or landscape, margins, copies, and fit-on-one-page. Thermal receipts get their height from the content.

**Extras.**
- **Customer-specific** templates and templates per **company or branch**. The system picks a template automatically: customer first, then company or branch, then the default.
- **Document numbering and prefixes** for each type, with a starting number.
- **QR code** and **Code 39 barcode** printing, and **watermarks** such as Draft, Paid and Overdue.
- **Three languages** for labels: English, Roman Urdu and French.
- **Import and export** of templates as a file.
- **Version history:** every save makes a new version; any old version can be restored.
- **Email Templates** for invoices, quotations and payment reminders, with merge fields and a preview.

Documents print with the chosen template from the document form (Print PDF).

---

## 13. How everything connects

**A sale:** Customer + Items → Quotation → Sale Order → Delivery Challan (stock out) → Sale Invoice (books) → Receipt (books, customer balance). A return reverses it.

**A purchase:** Vendor → Purchase Order → Goods Receipt (stock in) → Purchase Invoice (books) → Payment (books, vendor balance). A return reverses it.

**A counter sale:** POS → stock out of WH-03.

**Staff:** Employee → Attendance (shift, holidays, leave, biometric) → Overtime / bonus / deductions / loans / tax → Payroll run → Approval → Journal voucher → Payment voucher. Leaving staff go through Separation → Final settlement → Archived.

**Money and reports:** every posted entry feeds the Dashboard, Ledger, Reports, contact balances and bank balances.

### Key rules

- Debits must equal credits on every entry.
- A document number cannot repeat inside a type.
- Stock can never go below zero.
- A Paid invoice needs the full amount received or paid.
- Records in use cannot be deleted. Archive them.
- Drafts never appear in the books, ledger or reports.
- Every create, change, archive, delete and post is logged.
- Sessions end 24 hours after sign-in. Backups are daily for 7 days. Records and logs are kept for all time.

### Known limits

- There are no employee photos; initials are shown.
- Biometric devices cannot be connected directly. Use the CSV import.
- Email and SMS are not sent; messages are saved in the app.
- Payslip and settlement PDFs use plain standard fonts (no Urdu script).
- Sale Orders and Goods Receipts have no print template type.
- Sample income tax slabs must be checked before turning tax on.
- Employee self-service is a "view as" page, not a separate employee sign-in.
