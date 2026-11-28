//! The security side of Settings: when each user last signed in, the recent
//! failed sign-ins, the user access review and the disclosures register, and
//! the "who accessed a record" search over the audit log.

use std::collections::HashMap;

use rusqlite::params;

use crate::backend::audit::audit_logs::LogRow;
use crate::backend::core::errors::{AppError, AppResult};
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2210,
    name: "security_access_reviews_and_disclosures",
    sql: "CREATE TABLE access_reviews (
            user_id     INTEGER PRIMARY KEY,
            reviewed_on TEXT NOT NULL
        );
        CREATE TABLE disclosures (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            company_id  INTEGER NOT NULL,
            disclosed_on TEXT NOT NULL,
            shared_with TEXT NOT NULL,
            record      TEXT NOT NULL,
            reason      TEXT NOT NULL
        );",
}];

/// Where a failed sign-in came from: the app is a desktop one, so it is
/// always this device.
pub const LOCAL_ADDRESS: &str = "This device";

/// Each user's last successful sign-in (`YYYY-MM-DD HH:MM:SS`), by user id.
pub fn last_sign_ins(db: &Database) -> HashMap<i64, String> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT user_id, MAX(occurred_at) FROM audit_logs WHERE action = 'auth.sign_in' AND user_id IS NOT NULL GROUP BY user_id",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.filter_map(Result::ok).map(|(id, at)| (id, clean_time(&at))).collect())
    })
    .unwrap_or_default()
}

fn clean_time(at: &str) -> String {
    at.replace('T', " ").trim_end_matches('Z').split('.').next().unwrap_or("").to_string()
}

/// One failed sign-in: when, who tried (the name they typed) and from where.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedSignIn {
    pub when: String,
    pub user: String,
    pub address: String,
}

pub fn failed_sign_ins(db: &Database, limit: i64) -> Vec<FailedSignIn> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT occurred_at, COALESCE(entity_id, ''), COALESCE(detail, '') FROM audit_logs
             WHERE action = 'auth.sign_in_failed' ORDER BY occurred_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok(FailedSignIn {
                when: clean_time(&r.get::<_, String>(0)?),
                user: r.get(1)?,
                address: Some(r.get::<_, String>(2)?).filter(|d| !d.is_empty()).unwrap_or_else(|| LOCAL_ADDRESS.to_string()),
            })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    })
    .unwrap_or_default()
}

/// Users reviewed so far, by id, with the review date.
pub fn reviewed(db: &Database) -> HashMap<i64, String> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare("SELECT user_id, reviewed_on FROM access_reviews")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        Ok(rows.filter_map(Result::ok).collect())
    })
    .unwrap_or_default()
}

pub fn mark_reviewed(db: &Database, user_ids: &[i64], on: &str) -> AppResult<()> {
    db.with_connection(|conn| {
        for id in user_ids {
            conn.execute(
                "INSERT INTO access_reviews (user_id, reviewed_on) VALUES (?1, ?2)
                 ON CONFLICT(user_id) DO UPDATE SET reviewed_on = excluded.reviewed_on",
                params![id, on],
            )?;
        }
        Ok(())
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disclosure {
    pub id: i64,
    pub date: String,
    pub shared_with: String,
    pub record: String,
    pub reason: String,
}

pub fn disclosures(db: &Database, company_id: i64) -> Vec<Disclosure> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, disclosed_on, shared_with, record, reason FROM disclosures WHERE company_id = ?1 ORDER BY disclosed_on, id",
        )?;
        let rows = stmt.query_map(params![company_id], |r| {
            Ok(Disclosure { id: r.get(0)?, date: r.get(1)?, shared_with: r.get(2)?, record: r.get(3)?, reason: r.get(4)? })
        })?;
        Ok(rows.filter_map(Result::ok).collect())
    })
    .unwrap_or_default()
}

/// Records a disclosure after the artifact's checks (all four fields given).
pub fn add_disclosure(db: &Database, company_id: i64, date: &str, shared_with: &str, record: &str, reason: &str) -> AppResult<()> {
    let mut problems = Vec::new();
    if chrono::NaiveDate::parse_from_str(date.trim(), "%Y-%m-%d").is_err() {
        problems.push("Choose the date (YYYY-MM-DD).");
    }
    if shared_with.trim().is_empty() {
        problems.push("Enter who it was shared with.");
    }
    if record.trim().is_empty() {
        problems.push("Enter the record.");
    }
    if reason.trim().is_empty() {
        problems.push("Enter the reason.");
    }
    if !problems.is_empty() {
        return Err(AppError::Validation(problems.join("\n")));
    }
    db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO disclosures (company_id, disclosed_on, shared_with, record, reason) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![company_id, date.trim(), shared_with.trim(), record.trim(), reason.trim()],
        )?;
        Ok(())
    })?;
    crate::backend::audit::audit_logs::record_change(db, None, "disclosure_added", "Disclosure", record.trim(), shared_with.trim());
    Ok(())
}

/// The record types the artifact's "Who accessed a record" offers.
pub const RECORD_TYPES: [&str; 7] = ["Sale Invoice", "Customer", "Vendor", "Account", "Item", "Voucher", "Report"];

/// The artifact's record kinds, for matching a record's text to its type.
const KINDS: [&str; 40] = [
    "Sale Invoice", "Sale Order", "Sale Return", "Purchase Invoice", "Purchase Order", "Purchase Return", "Goods Receipt",
    "Delivery Challan", "Quotation", "Cash Receipt", "Bank Receipt", "Cash Payment", "Bank Payment", "Journal Voucher", "Customer",
    "Vendor", "Bank Account", "Account", "Item Category", "Item", "Store", "Unit of Measure", "Employee", "Warehouse", "Company",
    "User", "Tax Rate", "Tax Code", "Asset Category", "Fixed Asset", "Payment Term", "Department", "Cost Center", "Currency",
    "Transfer", "POS sale", "Payroll", "Attendance", "Notification", "Query",
];

/// The kind a record's text starts with, or "Other".
pub fn record_type(record: &str) -> &'static str {
    KINDS.iter().find(|k| record.starts_with(**k)).copied().unwrap_or("Other")
}

/// Audit rows about records of `record_type` whose record or user contains
/// `query`: the access results. Changes (`change.*`) are not accesses; they
/// are in the Change Log.
pub fn who_accessed<'a>(rows: &'a [LogRow], record_type_name: &str, query: &str) -> Vec<&'a LogRow> {
    let q = query.trim().to_lowercase();
    rows.iter()
        .filter(|r| !r.action.starts_with("change."))
        .filter(|r| record_type(&r.entity) == record_type_name || r.entity.contains(record_type_name))
        .filter(|r| q.is_empty() || format!("{} {}", r.entity, r.user).to_lowercase().contains(&q))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::audit::audit_logs::{self, record_event_at};

    fn db() -> Database {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(audit_logs::MIGRATIONS).unwrap();
        db.run_migrations(crate::backend::repositories::user_repository::MIGRATIONS).unwrap();
        db.run_migrations(MIGRATIONS).unwrap();
        db
    }

    #[test]
    fn last_sign_in_and_failed_sign_ins_come_from_the_audit_log() {
        let db = db();
        record_event_at(&db, Some(1), "auth.sign_in", "", "", "", "2026-11-19T08:10:00Z");
        record_event_at(&db, Some(1), "auth.sign_in", "", "", "", "2026-11-25T09:31:00Z");
        record_event_at(&db, Some(2), "auth.sign_in_failed", "", "farhan", "", "2026-11-21T09:13:00Z");
        assert_eq!(last_sign_ins(&db)[&1], "2026-11-25 09:31:00");
        assert!(!last_sign_ins(&db).contains_key(&2));
        let failed = failed_sign_ins(&db, 10);
        assert_eq!(failed.len(), 1);
        assert_eq!((failed[0].user.as_str(), failed[0].address.as_str()), ("farhan", LOCAL_ADDRESS));
    }

    #[test]
    fn access_review_marks_users_and_disclosures_validate() {
        let db = db();
        mark_reviewed(&db, &[1, 2], "2026-11-28").unwrap();
        mark_reviewed(&db, &[2], "2026-11-29").unwrap();
        assert_eq!(reviewed(&db)[&1], "2026-11-28");
        assert_eq!(reviewed(&db)[&2], "2026-11-29");
        let err = add_disclosure(&db, 1, "", " ", "x", "").unwrap_err().to_string();
        assert!(err.contains("date") && err.contains("shared with") && err.contains("reason") && !err.contains("Enter the record"));
        add_disclosure(&db, 1, "2026-11-16", "External auditor", "Trial Balance report", "Annual audit").unwrap();
        assert_eq!(disclosures(&db, 1).len(), 1);
        assert!(disclosures(&db, 2).is_empty());
    }

    #[test]
    fn who_accessed_matches_the_record_type_and_search() {
        let row = |user: &str, entity: &str| LogRow {
            id: 1, time: String::new(), user: user.into(), action: String::new(), event: "Record viewed".into(),
            entity: entity.into(), detail: String::new(), result: "Success".into(),
            field: String::new(), old_value: String::new(), new_value: String::new(),
        };
        let rows = vec![row("Ayesha", "Sale Invoice SI-4003"), row("Omar", "Customers CSV"), row("Zainab", "Customer Al-Noor")];
        assert_eq!(record_type("Sale Invoice SI-4003"), "Sale Invoice");
        assert_eq!(who_accessed(&rows, "Sale Invoice", "").len(), 1);
        assert_eq!(who_accessed(&rows, "Customer", "").len(), 2, "Customers CSV also starts with Customer");
        assert_eq!(who_accessed(&rows, "Customer", "noor").len(), 1);
        assert_eq!(who_accessed(&rows, "Sale Invoice", "si-9").len(), 0);
        let mut edit = row("Omar", "Sale Invoice SI-4004");
        edit.action = "change.document_saved".into();
        assert_eq!(who_accessed(&[edit], "Sale Invoice", "").len(), 0, "a change is not an access");
    }
}
