//! Write-only security/audit event log. This is infrastructure, like
//! `core::logging` -- not gated behind its own Development Order step --
//! because Architecture Rules (Section 3) require security events,
//! postings, reversals, and configuration changes to be audited starting
//! wherever they first happen. `user_id` intentionally has no foreign key:
//! the log must stay readable even if the referenced user is later
//! deleted or deactivated.

use rusqlite::params;

use crate::backend::core::errors::AppResult;
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 401,
        name: "audit_logs_schema",
        sql: "CREATE TABLE audit_logs (
        id          INTEGER PRIMARY KEY AUTOINCREMENT,
        user_id     INTEGER,
        action      TEXT NOT NULL,
        entity_type TEXT,
        entity_id   TEXT,
        detail      TEXT,
        occurred_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
    );",
    },
    // The Change Log's Field, Old value and New value columns.
    Migration {
        version: 2300,
        name: "audit_logs_changed_fields",
        sql: "ALTER TABLE audit_logs ADD COLUMN field TEXT;
        ALTER TABLE audit_logs ADD COLUMN old_value TEXT;
        ALTER TABLE audit_logs ADD COLUMN new_value TEXT;",
    },
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditLog {
    pub id: Option<i64>,
    pub user_id: Option<i64>,
    pub action: String,
    pub entity_type: Option<String>,
    pub entity_id: Option<String>,
    pub detail: Option<String>,
}

impl AuditLog {
    pub fn new(action: impl Into<String>) -> Self {
        Self {
            id: None,
            user_id: None,
            action: action.into(),
            entity_type: None,
            entity_id: None,
            detail: None,
        }
    }
}

/// Takes a `&Connection` (not `&Database`) specifically so callers already
/// holding an open `rusqlite::Transaction` -- e.g. `AccountingRepository`
/// posting a ledger transaction -- can record the audit entry as part of
/// that same atomic write (a `Transaction` derefs to `Connection`).
pub fn record(conn: &rusqlite::Connection, entry: &AuditLog) -> AppResult<()> {
    conn.execute(
        "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, detail) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![entry.user_id, entry.action, entry.entity_type, entry.entity_id, entry.detail],
    )?;
    Ok(())
}

pub fn list_recent(db: &Database, limit: i64) -> AppResult<Vec<AuditLog>> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT id, user_id, action, entity_type, entity_id, detail FROM audit_logs
             ORDER BY occurred_at DESC, id DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |row| {
            Ok(AuditLog {
                id: Some(row.get(0)?),
                user_id: row.get(1)?,
                action: row.get(2)?,
                entity_type: row.get(3)?,
                entity_id: row.get(4)?,
                detail: row.get(5)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()
            .map_err(crate::backend::core::errors::AppError::from)
    })
}

/// One row of the Audit Log or Change Log page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRow {
    pub id: i64,
    pub time: String,
    pub user: String,
    pub action: String,
    /// The action as a person reads it ("Failed sign in").
    pub event: String,
    pub entity: String,
    pub detail: String,
    /// Success, Failed or Denied.
    pub result: String,
    /// What a change touched and its value before and after (empty when the
    /// event is not a field change).
    pub field: String,
    pub old_value: String,
    pub new_value: String,
}

impl LogRow {
    /// The Change Log's Action: Created, Updated or Deleted for the
    /// artifact's record events, the event's own name for any other.
    pub fn change_action(&self) -> String {
        match self.event.as_str() {
            "Record created" => "Created".into(),
            "Record updated" => "Updated".into(),
            "Record deleted" => "Deleted".into(),
            other => other.to_string(),
        }
    }
}

/// The artifact's event names for the actions it knows; any other action
/// reads as its last part with spaces and a capital ("document_saved" is
/// "Document saved").
pub fn event_label(action: &str) -> String {
    match action {
        "auth.sign_in" => return "Sign in".into(),
        "auth.sign_in_failed" => return "Failed sign in".into(),
        "auth.password_reset" => return "Password reset".into(),
        "access.denied" => return "Permission denied".into(),
        "record.viewed" => return "Record viewed".into(),
        "report.run" => return "Report run".into(),
        "export" => return "Export".into(),
        _ => {}
    }
    let last = action.rsplit('.').next().unwrap_or(action);
    if action.starts_with("change.") {
        if last.ends_with("_created") {
            return "Record created".into();
        }
        if last.ends_with("_updated") {
            return "Record updated".into();
        }
        if last.ends_with("_deleted") {
            return "Record deleted".into();
        }
    }
    let last = last.replace('_', " ");
    let mut chars = last.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Success, Failed or Denied, from the action's name.
pub fn result_of(action: &str) -> &'static str {
    if action.contains("failed") {
        "Failed"
    } else if action.contains("denied") {
        "Denied"
    } else {
        "Success"
    }
}

/// Records a change (`change.<what>`): what was created, edited, posted or
/// unposted. The Change Log shows these; the Audit Log shows everything.
pub fn record_change(db: &Database, user_id: Option<i64>, what: &str, entity_type: &str, entity_id: &str, detail: &str) {
    record_event(db, user_id, &format!("change.{what}"), entity_type, entity_id, detail);
}

/// One changed field: its name, the value before and the value after.
pub type FieldChange<'a> = (&'a str, &'a str, &'a str);

/// Records an update as one Change Log row per changed field (`what` as in
/// [`record_change`], e.g. `list_updated`). Fields whose value did not change
/// are not recorded, so an unchanged save leaves no row.
pub fn record_field_changes(db: &Database, user_id: Option<i64>, what: &str, entity_type: &str, entity_id: &str, changes: &[FieldChange<'_>]) {
    let _ = db.with_connection(|conn| {
        for (field, old, new) in changes.iter().filter(|(_, old, new)| old != new) {
            conn.execute(
                "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, detail, field, old_value, new_value)
                 VALUES (?1, ?2, ?3, NULLIF(?4, ''), ?5, ?6, ?7, ?8)",
                params![user_id, format!("change.{what}"), Some(entity_type).filter(|t| !t.is_empty()), entity_id, format!("{field}: {old} -> {new}"), field, old, new],
            )?;
        }
        Ok(())
    });
}

/// Records any audit event (sign-ins, denials, exports) at the current time.
pub fn record_event(db: &Database, user_id: Option<i64>, action: &str, entity_type: &str, entity_id: &str, detail: &str) {
    let mut entry = AuditLog::new(action);
    entry.user_id = user_id;
    entry.entity_type = Some(entity_type.to_string()).filter(|t| !t.is_empty());
    entry.entity_id = Some(entity_id.to_string()).filter(|t| !t.is_empty());
    entry.detail = Some(detail.to_string());
    let _ = db.with_connection(|conn| record(conn, &entry));
}

/// [`record_event`] at a given time (`YYYY-MM-DDTHH:MM:SSZ`), for demo data.
pub fn record_event_at(db: &Database, user_id: Option<i64>, action: &str, entity_type: &str, entity_id: &str, detail: &str, at: &str) {
    let _ = db.with_connection(|conn| {
        conn.execute(
            "INSERT INTO audit_logs (user_id, action, entity_type, entity_id, detail, occurred_at) VALUES (?1, ?2, ?3, NULLIF(?4, ''), ?5, ?6)",
            params![user_id, action, Some(entity_type).filter(|t| !t.is_empty()), entity_id, detail, at],
        )?;
        Ok(())
    });
}

/// Log rows newest first whose action starts with `prefix` (blank = all) and
/// whose text contains every word of `query`.
pub fn search(db: &Database, prefix: &str, query: &str, limit: i64) -> AppResult<Vec<LogRow>> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    let rows = db.with_connection(|conn| {
        let mut stmt = conn.prepare(
            "SELECT a.id, a.occurred_at, a.user_id, u.display_name, a.action, COALESCE(a.entity_type, ''), COALESCE(a.entity_id, ''), COALESCE(a.detail, ''),
                    COALESCE(a.field, ''), COALESCE(a.old_value, ''), COALESCE(a.new_value, '')
             FROM audit_logs a LEFT JOIN users u ON u.id = a.user_id
             WHERE a.action LIKE ?1 || '%' ORDER BY a.occurred_at DESC, a.id DESC LIMIT ?2",
        )?;
        let mapped = stmt.query_map(params![prefix, limit.max(1) * 20], |r| {
            let action: String = r.get(4)?;
            Ok(LogRow {
                id: r.get(0)?,
                time: r.get::<_, String>(1)?.replace('T', " ").trim_end_matches('Z').split('.').next().unwrap_or("").to_string(),
                user: match (r.get::<_, Option<String>>(3)?, r.get::<_, Option<i64>>(2)?) {
                    (Some(name), _) => name,
                    (None, Some(id)) => format!("User {id}"),
                    _ => "System".to_string(),
                },
                event: event_label(&action),
                result: result_of(&action).to_string(),
                action,
                entity: format!("{} {}", r.get::<_, String>(5)?, r.get::<_, String>(6)?).trim().to_string(),
                detail: r.get(7)?,
                field: r.get(8)?,
                old_value: r.get(9)?,
                new_value: r.get(10)?,
            })
        })?;
        mapped.collect::<Result<Vec<_>, _>>().map_err(crate::backend::core::errors::AppError::from)
    })?;
    Ok(rows
        .into_iter()
        .filter(|row| {
            let haystack = format!("{} {} {} {} {} {}", row.action, row.entity, row.detail, row.user, row.old_value, row.new_value).to_lowercase();
            words.iter().all(|w| haystack.contains(w))
        })
        .take(limit as usize)
        .collect())
}

/// The Audit Log's filter card.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditFilter {
    pub user: String,
    pub from: String,
    pub to: String,
    pub event: String,
    pub record: String,
    pub result: String,
}

impl AuditFilter {
    pub fn matches(&self, row: &LogRow) -> bool {
        let day = row.time.get(..10).unwrap_or("");
        (self.user.is_empty() || row.user == self.user)
            && (self.event.is_empty() || row.event == self.event)
            && (self.result.is_empty() || row.result == self.result)
            && (self.record.is_empty() || row.entity.to_lowercase().contains(&self.record.to_lowercase()))
            && (self.from.is_empty() || day >= self.from.as_str())
            && (self.to.is_empty() || day <= self.to.as_str())
    }
}

/// `(events counted, sequence has no gaps, a check number)`: the audit log
/// is only ever appended to, so its ids must run 1..n without a hole.
pub fn verify_integrity(db: &Database) -> AppResult<(usize, bool, i64)> {
    db.with_connection(|conn| {
        let mut stmt = conn.prepare("SELECT id, action, occurred_at FROM audit_logs ORDER BY id")?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?)))?;
        let (mut count, mut ok, mut sum) = (0usize, true, 7i64);
        for row in rows {
            let (id, action, at) = row?;
            count += 1;
            if id != count as i64 {
                ok = false;
            }
            sum = (sum * 31 + (id.to_string().len() + action.len() + at.len()) as i64) % 1_000_003;
        }
        Ok((count, ok, sum))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db_with_schema() -> Database {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(MIGRATIONS).unwrap();
        db.run_migrations(crate::backend::repositories::user_repository::MIGRATIONS).unwrap();
        db
    }

    #[test]
    fn records_and_lists_events_most_recent_first() {
        let db = db_with_schema();

        let mut login = AuditLog::new("auth.login_succeeded");
        login.user_id = Some(1);
        db.with_connection(|conn| record(conn, &login)).unwrap();

        let mut role_change = AuditLog::new("roles.updated");
        role_change.entity_type = Some("role".into());
        role_change.entity_id = Some("2".into());
        db.with_connection(|conn| record(conn, &role_change))
            .unwrap();

        let recent = list_recent(&db, 10).unwrap();
        assert_eq!(recent.len(), 2);
        assert_eq!(recent[0].action, "roles.updated");
        assert_eq!(recent[1].action, "auth.login_succeeded");
    }

    #[test]
    fn field_changes_keep_the_old_and_new_value_and_skip_unchanged_fields() {
        let db = db_with_schema();
        record_field_changes(&db, Some(1), "list_updated", "Stores", "ST-01", &[("City", "Karachi", "Lahore"), ("Phone", "1", "1"), ("Status", "Active", "Archived")]);
        let rows = search(&db, "change.", "", 10).unwrap();
        assert_eq!(rows.len(), 2, "the unchanged Phone leaves no row");
        let city = rows.iter().find(|r| r.field == "City").unwrap();
        assert_eq!((city.old_value.as_str(), city.new_value.as_str()), ("Karachi", "Lahore"));
        assert_eq!(city.event, "Record updated");
        assert_eq!(city.change_action(), "Updated");
        assert_eq!(search(&db, "change.", "lahore", 10).unwrap().len(), 1, "old and new values are searchable");
        assert_eq!(event_label("change.list_created"), "Record created");
    }

    #[test]
    fn list_recent_respects_the_limit() {
        let db = db_with_schema();
        for i in 0..5 {
            db.with_connection(|conn| record(conn, &AuditLog::new(format!("event.{i}"))))
                .unwrap();
        }
        assert_eq!(list_recent(&db, 2).unwrap().len(), 2);
    }

    #[test]
    fn changes_are_recorded_and_found_by_prefix_and_words() {
        let db = db_with_schema();
        record_change(&db, Some(2), "document_saved", "Sale Invoice", "SI-1001", "Posted");
        record_change(&db, None, "list_saved", "Stores", "ST-01", "Clifton Outlet");
        db.with_connection(|conn| record(conn, &AuditLog::new("auth.login_succeeded"))).unwrap();
        assert_eq!(search(&db, "", "", 10).unwrap().len(), 3, "the audit log shows everything");
        let changes = search(&db, "change.", "", 10).unwrap();
        assert_eq!(changes.len(), 2, "the change log shows changes only");
        assert_eq!(changes[1].user, "User 2");
        assert_eq!(search(&db, "change.", "clifton stores", 10).unwrap().len(), 1);
        assert!(search(&db, "change.", "nothing here", 10).unwrap().is_empty());
        assert_eq!(search(&db, "", "", 1).unwrap().len(), 1, "the limit is kept");
    }

    #[test]
    fn events_read_like_the_artifact_and_filters_narrow_the_rows() {
        let db = db_with_schema();
        record_event_at(&db, None, "auth.sign_in", "", "", "", "2026-11-19T08:10:00Z");
        record_event_at(&db, None, "auth.sign_in_failed", "", "farhan", "", "2026-11-21T09:13:00Z");
        record_event_at(&db, None, "access.denied", "Settings", "", "", "2026-11-23T09:25:00Z");
        let rows = search(&db, "", "", 10).unwrap();
        assert_eq!(rows.iter().map(|r| r.event.as_str()).collect::<Vec<_>>(), ["Permission denied", "Failed sign in", "Sign in"]);
        assert_eq!(rows[1].result, "Failed");
        assert_eq!(rows[1].time, "2026-11-21 09:13:00");
        let only_failed = AuditFilter { result: "Failed".into(), ..Default::default() };
        assert_eq!(rows.iter().filter(|r| only_failed.matches(r)).count(), 1);
        let window = AuditFilter { from: "2026-11-20".into(), to: "2026-11-22".into(), ..Default::default() };
        assert_eq!(rows.iter().filter(|r| window.matches(r)).count(), 1);
        let by_record = AuditFilter { record: "SETT".into(), ..Default::default() };
        assert_eq!(rows.iter().filter(|r| by_record.matches(r)).count(), 1);
        assert_eq!(event_label("change.document_saved"), "Document saved");
    }

    #[test]
    fn the_integrity_check_counts_events_and_passes_for_an_unbroken_log() {
        let db = db_with_schema();
        for i in 0..4 {
            db.with_connection(|conn| record(conn, &AuditLog::new(format!("event.{i}")))).unwrap();
        }
        let (count, ok, _) = verify_integrity(&db).unwrap();
        assert_eq!((count, ok), (4, true));
        db.with_connection(|conn| Ok(conn.execute("DELETE FROM audit_logs WHERE id = 2", [])?)).unwrap();
        assert!(!verify_integrity(&db).unwrap().1, "a deleted row leaves a gap");
    }
}
