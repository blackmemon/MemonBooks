//! The HR reports of the guide (section 10.17): Employee, Attendance, Late
//! Arrivals, Absence, Leave, Payroll Summary, Salary Register, Overtime and
//! Deduction. Each takes the records it needs and returns a [`ReportTable`];
//! a month filter (`YYYY-MM`) narrows the dated ones.

use rust_decimal::Decimal;
use std::collections::BTreeMap;

use crate::backend::master_lists::MasterRecord;
use crate::backend::reports::document_reports::ReportTable;
use crate::backend::transactions::documents::Document;

pub const HR_REPORTS: [&str; 9] = [
    "Employee",
    "Attendance",
    "Late Arrivals",
    "Absence",
    "Leave",
    "Payroll Summary",
    "Salary Register",
    "Overtime",
    "Deduction",
];

fn value<'a>(record: &'a MasterRecord, field: &str) -> &'a str {
    record
        .list
        .fields()
        .iter()
        .position(|f| *f == field)
        .and_then(|i| record.values.get(i))
        .map_or("", String::as_str)
}

fn dec(text: &str) -> Decimal {
    text.trim().parse().unwrap_or_default()
}

fn money(d: Decimal) -> String {
    format!("{:.2}", d.round_dp(2))
}

fn in_month(date: &str, month: &str) -> bool {
    month.trim().is_empty() || date.starts_with(month.trim())
}

fn table(title: &str, columns: Vec<&'static str>, rows: Vec<Vec<String>>, totals: Option<Vec<String>>) -> ReportTable {
    ReportTable { title: title.into(), columns, rows, totals }
}

fn name_of(e: &Document) -> String {
    format!("{} {}", e.get("First Name"), e.get("Last Name")).trim().to_string()
}

pub fn employee(employees: &[Document], department: &str) -> ReportTable {
    let rows: Vec<Vec<String>> = employees
        .iter()
        .filter(|e| department.is_empty() || e.get("Department") == department)
        .map(|e| {
            vec![
                e.number.clone(),
                name_of(e),
                e.get("Designation").into(),
                e.get("Department").into(),
                e.get("Mobile No").into(),
                e.status.clone(),
                e.get("Hire Date").into(),
            ]
        })
        .collect();
    table("Employee", vec!["ID", "Name", "Designation", "Department", "Phone", "Status", "Joined"], rows, None)
}

pub fn attendance(rows: &[MasterRecord], month: &str) -> ReportTable {
    let mut per: BTreeMap<String, [u32; 6]> = BTreeMap::new();
    for r in rows.iter().filter(|r| in_month(value(r, "Date"), month)) {
        let slot = ["Present", "Late", "Half Day", "Absent", "Leave", "Off"]
            .iter()
            .position(|s| *s == value(r, "Status"));
        if let Some(i) = slot {
            per.entry(r.name.clone()).or_default()[i] += 1;
        }
    }
    let mut totals = [0u32; 6];
    let body = per
        .into_iter()
        .map(|(name, counts)| {
            let mut row = vec![name];
            for (i, c) in counts.iter().enumerate() {
                totals[i] += c;
                row.push(c.to_string());
            }
            row
        })
        .collect();
    let mut total_row = vec!["Total".to_string()];
    total_row.extend(totals.iter().map(u32::to_string));
    table(
        "Attendance",
        vec!["Employee", "Present", "Late", "Half Day", "Absent", "Leave", "Off"],
        body,
        Some(total_row),
    )
}

fn days_with(rows: &[MasterRecord], month: &str, status: &str, title: &str, with_time: bool) -> ReportTable {
    let mut hits: Vec<&MasterRecord> = rows
        .iter()
        .filter(|r| value(r, "Status") == status && in_month(value(r, "Date"), month))
        .collect();
    hits.sort_by(|a, b| value(a, "Date").cmp(value(b, "Date")).then(a.name.cmp(&b.name)));
    let columns = if with_time { vec!["Employee", "Date", "In time"] } else { vec!["Employee", "Date"] };
    let body: Vec<Vec<String>> = hits
        .iter()
        .map(|r| {
            let mut row = vec![r.name.clone(), value(r, "Date").to_string()];
            if with_time {
                row.push(value(r, "In time").to_string());
            }
            row
        })
        .collect();
    let count = body.len();
    let mut total = vec![format!("{count} day(s)")];
    total.resize(columns.len(), String::new());
    table(title, columns, body, Some(total))
}

pub fn late_arrivals(rows: &[MasterRecord], month: &str) -> ReportTable {
    days_with(rows, month, "Late", "Late Arrivals", true)
}

pub fn absence(rows: &[MasterRecord], month: &str) -> ReportTable {
    days_with(rows, month, "Absent", "Absence", false)
}

pub fn leave(requests: &[MasterRecord], month: &str) -> ReportTable {
    let hits: Vec<&MasterRecord> = requests
        .iter()
        .filter(|r| in_month(value(r, "From"), month))
        .collect();
    let days: Decimal = hits
        .iter()
        .filter(|r| value(r, "Status") == "Approved")
        .map(|r| dec(value(r, "Days")))
        .sum();
    table(
        "Leave",
        vec!["Employee", "Type", "From", "To", "Days", "Status"],
        hits.iter()
            .map(|r| {
                vec![
                    r.name.clone(),
                    value(r, "Leave type").into(),
                    value(r, "From").into(),
                    value(r, "To").into(),
                    value(r, "Days").into(),
                    value(r, "Status").into(),
                ]
            })
            .collect(),
        Some(vec!["Approved days".into(), String::new(), String::new(), String::new(), days.normalize().to_string(), String::new()]),
    )
}

fn payroll_in<'a>(payrolls: &'a [Document], period: &'a str) -> impl Iterator<Item = &'a Document> {
    payrolls
        .iter()
        .filter(move |p| period.trim().is_empty() || p.get("Period") == period.trim())
}

pub fn payroll_summary(payrolls: &[Document], period: &str) -> ReportTable {
    let mut per: BTreeMap<String, (Decimal, Decimal, Decimal)> = BTreeMap::new();
    for p in payroll_in(payrolls, period) {
        let e = per.entry(p.get("Department").to_string()).or_default();
        e.0 += dec(p.get("Gross Salary"));
        e.1 += dec(p.get("Total Deductions"));
        e.2 += dec(p.get("Net Pay"));
    }
    let totals = per.values().fold((Decimal::ZERO, Decimal::ZERO, Decimal::ZERO), |a, b| (a.0 + b.0, a.1 + b.1, a.2 + b.2));
    table(
        "Payroll Summary",
        vec!["Department", "Gross", "Deductions", "Net pay"],
        per.into_iter()
            .map(|(dept, (g, d, n))| vec![if dept.is_empty() { "—".into() } else { dept }, money(g), money(d), money(n)])
            .collect(),
        Some(vec!["Total".into(), money(totals.0), money(totals.1), money(totals.2)]),
    )
}

pub fn salary_register(payrolls: &[Document], period: &str) -> ReportTable {
    let mut net = Decimal::ZERO;
    let rows = payroll_in(payrolls, period)
        .map(|p| {
            net += dec(p.get("Net Pay"));
            vec![
                p.get("Employee Name").into(),
                p.get("Period").into(),
                money(dec(p.get("Basic Salary"))),
                money(dec(p.get("Gross Salary"))),
                money(dec(p.get("Total Deductions"))),
                money(dec(p.get("Net Pay"))),
                p.status.clone(),
            ]
        })
        .collect();
    table(
        "Salary Register",
        vec!["Employee", "Period", "Basic", "Gross", "Deductions", "Net pay", "Status"],
        rows,
        Some(vec!["Total".into(), String::new(), String::new(), String::new(), String::new(), money(net), String::new()]),
    )
}

pub fn overtime(records: &[MasterRecord], month: &str) -> ReportTable {
    let hits: Vec<&MasterRecord> = records.iter().filter(|r| in_month(value(r, "Month"), month)).collect();
    let hours: Decimal = hits
        .iter()
        .filter(|r| value(r, "Status") == "Approved")
        .map(|r| dec(value(r, "Hours")))
        .sum();
    table(
        "Overtime",
        vec!["Employee", "Month", "Hours", "Multiplier", "Status"],
        hits.iter()
            .map(|r| vec![r.name.clone(), value(r, "Month").into(), value(r, "Hours").into(), value(r, "Multiplier").into(), value(r, "Status").into()])
            .collect(),
        Some(vec!["Approved hours".into(), String::new(), hours.normalize().to_string(), String::new(), String::new()]),
    )
}

pub fn deduction(payrolls: &[Document], period: &str) -> ReportTable {
    let (mut pf, mut tax, mut other) = (Decimal::ZERO, Decimal::ZERO, Decimal::ZERO);
    let rows = payroll_in(payrolls, period)
        .map(|p| {
            let (a, b, c) = (dec(p.get("Employee PF")), dec(p.get("Tax Deduction")), dec(p.get("Other Deductions")));
            pf += a;
            tax += b;
            other += c;
            vec![p.get("Employee Name").into(), p.get("Period").into(), money(a), money(b), money(c), money(a + b + c)]
        })
        .collect();
    table(
        "Deduction",
        vec!["Employee", "Period", "Provident fund", "Tax", "Other", "Total"],
        rows,
        Some(vec!["Total".into(), String::new(), money(pf), money(tax), money(other), money(pf + tax + other)]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::master_lists::ListKind;
    use crate::backend::transactions::documents::Kind;

    fn rec(list: ListKind, name: &str, values: &[&str]) -> MasterRecord {
        let mut r = MasterRecord::new(1, list);
        r.name = name.into();
        r.values = values.iter().map(|v| v.to_string()).collect();
        r.values.resize(list.fields().len(), String::new());
        r
    }

    fn att(name: &str, date: &str, status: &str, time: &str) -> MasterRecord {
        rec(ListKind::Attendance, name, &[date, status, time, ""])
    }

    fn payroll(name: &str, dept: &str, period: &str, gross: &str, ded: &str, net: &str) -> Document {
        let mut d = Document::new(1, Kind::Payroll);
        d.set("Employee Name", name);
        d.set("Department", dept);
        d.set("Period", period);
        d.set("Gross Salary", gross);
        d.set("Total Deductions", ded);
        d.set("Net Pay", net);
        d.set("Employee PF", "500");
        d.set("Tax Deduction", "1000");
        d
    }

    fn attendance_rows() -> Vec<MasterRecord> {
        vec![
            att("Hira", "2026-11-23", "Present", "08:55"),
            att("Hira", "2026-11-24", "Late", "09:40"),
            att("Hira", "2026-12-01", "Absent", ""),
            att("Sana", "2026-11-23", "Late", "09:20"),
            att("Sana", "2026-11-24", "Absent", ""),
        ]
    }

    #[test]
    fn there_are_nine_hr_reports() {
        assert_eq!(HR_REPORTS.len(), 9);
    }

    #[test]
    fn attendance_counts_each_status_per_employee_in_the_month() {
        let t = attendance(&attendance_rows(), "2026-11");
        assert_eq!(t.rows[0], vec!["Hira", "1", "1", "0", "0", "0", "0"]);
        assert_eq!(t.rows[1], vec!["Sana", "0", "1", "0", "1", "0", "0"]);
        assert_eq!(t.totals.unwrap(), vec!["Total", "1", "2", "0", "1", "0", "0"]);
        assert_eq!(attendance(&attendance_rows(), "").totals.unwrap()[4], "2", "no month: every day");
    }

    #[test]
    fn late_arrivals_and_absence_list_the_days_in_date_order() {
        let late = late_arrivals(&attendance_rows(), "2026-11");
        assert_eq!(late.rows, vec![vec!["Sana", "2026-11-23", "09:20"], vec!["Hira", "2026-11-24", "09:40"]]);
        assert_eq!(late.totals.unwrap()[0], "2 day(s)");
        let gone = absence(&attendance_rows(), "2026-11");
        assert_eq!(gone.rows, vec![vec!["Sana", "2026-11-24"]]);
    }

    #[test]
    fn the_leave_report_adds_only_approved_days() {
        let a = rec(ListKind::LeaveRequests, "Hira", &["Annual", "2026-12-01", "2026-12-03", "3", "2", "Approved"]);
        let b = rec(ListKind::LeaveRequests, "Sana", &["Annual", "2026-12-05", "2026-12-06", "1", "2", "Rejected"]);
        let t = leave(&[a, b], "2026-12");
        assert_eq!(t.rows.len(), 2);
        assert_eq!(t.totals.unwrap()[4], "3");
    }

    #[test]
    fn payroll_reports_total_gross_deductions_and_net() {
        let docs = vec![
            payroll("Hira", "Sales", "2026-10", "80000", "6000", "74000"),
            payroll("Imran", "Warehouse", "2026-10", "85000", "7000", "78000"),
            payroll("Hira", "Sales", "2026-11", "80000", "6000", "74000"),
        ];
        let summary = payroll_summary(&docs, "2026-10");
        assert_eq!(summary.rows.len(), 2);
        assert_eq!(summary.totals.unwrap(), vec!["Total", "165000.00", "13000.00", "152000.00"]);
        let register = salary_register(&docs, "");
        assert_eq!(register.rows.len(), 3);
        assert_eq!(register.totals.unwrap()[5], "226000.00");
        let ded = deduction(&docs, "2026-10");
        assert_eq!(ded.rows[0][5], "1500.00");
        assert_eq!(ded.totals.unwrap()[2], "1000.00");
    }

    #[test]
    fn the_overtime_report_totals_approved_hours() {
        let a = rec(ListKind::Overtime, "Hira", &["2026-11", "4", "1.5", "Approved"]);
        let b = rec(ListKind::Overtime, "Hira", &["2026-11", "2", "1.5", "Pending"]);
        let t = overtime(&[a, b], "2026-11");
        assert_eq!(t.totals.unwrap()[2], "4");
    }

    #[test]
    fn the_employee_report_filters_by_department() {
        let mut e = Document::new(1, Kind::Employee);
        e.set("First Name", "Hira");
        e.set("Last Name", "Malik");
        e.set("Department", "Sales");
        e.set("Basic Salary / Hourly Rate", "80000");
        let mut f = e.clone();
        f.set("Department", "Warehouse");
        assert_eq!(employee(&[e.clone(), f.clone()], "").rows.len(), 2);
        assert_eq!(employee(&[e, f], "Sales").rows.len(), 1);
    }
}
