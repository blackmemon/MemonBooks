//! Company settings as key/value pairs (`app_settings`): payroll auto-posting,
//! the security policy, compliance and retention, default tax rate and
//! notification emails. Each key has a default, so a fresh company works.

use rusqlite::{params, OptionalExtension};

use crate::backend::core::errors::{AppError, AppResult};
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2102,
    name: "app_settings",
    sql: "CREATE TABLE app_settings (
        company_id INTEGER NOT NULL REFERENCES companies(id),
        key        TEXT NOT NULL,
        value      TEXT NOT NULL,
        PRIMARY KEY (company_id, key)
    );",
}];

/// A setting the app knows: its key, label, default, and allowed choices
/// (empty = free text, `number` = a non-negative number).
pub struct Setting {
    pub key: &'static str,
    pub label: &'static str,
    pub default: &'static str,
    pub choices: &'static [&'static str],
    pub number: bool,
}

/// The artifact's currency choices for the Business settings.
pub const CURRENCIES: &[&str] = &["PKR", "USD", "AED", "GBP"];
pub const MONTHS: &[&str] = &[
    "January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December",
];

pub const PAYROLL_AUTO_POST: &str = "payroll_auto_post";

/// Every setting, grouped for the Settings tabs.
pub const SETTINGS: &[(&str, &[Setting])] = &[
    (
        "Business",
        &[
            Setting { key: "business_name", label: "Business name *", default: "", choices: &[], number: false },
            Setting { key: "currency", label: "Currency", default: "", choices: CURRENCIES, number: false },
            Setting { key: "fiscal_year_start", label: "Fiscal year starts in", default: "January", choices: MONTHS, number: false },
            Setting { key: "date_format", label: "Date format", default: "DD/MM/YYYY", choices: &["DD/MM/YYYY", "MM/DD/YYYY", "YYYY-MM-DD"], number: false },
            Setting { key: "default_tax_rate", label: "Default tax rate %", default: "18", choices: &[], number: true },
            Setting { key: "notification_emails", label: "Notification emails", default: "", choices: &[], number: false },
            Setting { key: PAYROLL_AUTO_POST, label: "Post payroll to accounts automatically", default: "No", choices: &["Yes", "No"], number: false },
        ],
    ),
    (
        "Security",
        &[
            Setting { key: "mfa_policy", label: "Multi-factor sign-in", default: "Optional", choices: &["Required for everyone", "Required for administrators", "Optional"], number: false },
            Setting { key: "failed_signin_limit", label: "Lock after failed sign-ins", default: "5", choices: &[], number: true },
            Setting { key: "min_password_length", label: "Minimum password length", default: "8", choices: &[], number: true },
            Setting { key: "allowed_ips", label: "Allowed IP addresses (optional)", default: "", choices: &[], number: false },
        ],
    ),
    (
        "Compliance",
        &[
            Setting { key: "retention_years", label: "Data retention (years)", default: "7", choices: &[], number: true },
            Setting { key: "backup_days", label: "Daily backups kept (days)", default: "7", choices: &[], number: true },
            Setting { key: "access_review", label: "User access review", default: "Quarterly", choices: &["Monthly", "Quarterly", "Yearly"], number: false },
        ],
    ),
];

/// The artifact's checks on a setting's value; `None` when it is fine.
pub fn problem(key: &str, value: &str) -> Option<String> {
    let value = value.trim();
    let number = value.parse::<f64>().ok();
    match key {
        "business_name" if value.is_empty() => Some("Enter the business name.".into()),
        "failed_signin_limit" if !number.is_some_and(|n| (3.0..=20.0).contains(&n)) => {
            Some("Lock after failed sign-ins must be between 3 and 20.".into())
        }
        "min_password_length" if !number.is_some_and(|n| (8.0..=64.0).contains(&n)) => {
            Some("Minimum password length must be between 8 and 64.".into())
        }
        "default_tax_rate" if !number.is_some_and(|n| (0.0..=100.0).contains(&n)) => {
            Some("Default tax rate must be between 0 and 100.".into())
        }
        "allowed_ips" => value
            .split(|c: char| c == ',' || c.is_whitespace())
            .filter(|ip| !ip.is_empty())
            .find(|ip| !is_ip(ip))
            .map(|ip| format!("\"{ip}\" is not a valid IP address.")),
        "notification_emails" => value
            .split(',')
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .find(|m| !is_email(m))
            .map(|m| format!("\"{m}\" is not a valid email address.")),
        _ => None,
    }
}

fn is_ip(text: &str) -> bool {
    let (address, mask) = text.split_once('/').map_or((text, None), |(a, m)| (a, Some(m)));
    let parts: Vec<&str> = address.split('.').collect();
    parts.len() == 4
        && parts.iter().all(|p| !p.is_empty() && p.len() <= 3 && p.parse::<u16>().is_ok_and(|n| n <= 255))
        && mask.is_none_or(|m| m.len() <= 2 && m.parse::<u8>().is_ok_and(|n| n <= 32))
}

fn is_email(text: &str) -> bool {
    match text.split_once('@') {
        Some((name, host)) => !name.is_empty() && host.contains('.') && !host.starts_with('.') && !host.ends_with('.') && !text.contains(' '),
        None => false,
    }
}

pub fn find(key: &str) -> Option<&'static Setting> {
    SETTINGS.iter().flat_map(|(_, s)| s.iter()).find(|s| s.key == key)
}

#[derive(Clone)]
pub struct SettingsStore {
    db: Database,
}

impl SettingsStore {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    /// The saved value, or the setting's default.
    pub fn get(&self, company: i64, key: &str) -> String {
        let saved: Option<String> = self
            .db
            .with_connection(|c| {
                Ok(c.query_row(
                    "SELECT value FROM app_settings WHERE company_id=?1 AND key=?2",
                    params![company, key],
                    |r| r.get(0),
                )
                .optional()?)
            })
            .unwrap_or(None);
        saved.unwrap_or_else(|| find(key).map(|s| s.default.to_string()).unwrap_or_default())
    }

    pub fn set(&self, company: i64, key: &str, value: &str) -> AppResult<()> {
        let setting = find(key).ok_or_else(|| AppError::Validation(format!("Unknown setting {key}")))?;
        let value = value.trim();
        if !setting.choices.is_empty() && !setting.choices.contains(&value) {
            return Err(AppError::Validation(format!("Choose a valid {}", setting.label)));
        }
        if let Some(message) = problem(key, value) {
            return Err(AppError::Validation(message));
        }
        if setting.number && value.parse::<f64>().map_or(true, |n| n < 0.0) {
            return Err(AppError::Validation(format!("{} must be a number that is not negative", setting.label)));
        }
        let old = self.get(company, key);
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO app_settings(company_id, key, value) VALUES (?1,?2,?3)
                 ON CONFLICT(company_id, key) DO UPDATE SET value=excluded.value",
                params![company, key, value],
            )?;
            Ok(())
        })?;
        crate::backend::audit::audit_logs::record_field_changes(&self.db, None, "setting_updated", "Setting", key, &[(setting.label, &old, value)]);
        Ok(())
    }

    pub fn payroll_auto_post(&self, company: i64) -> bool {
        self.get(company, PAYROLL_AUTO_POST) == "Yes"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> SettingsStore {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute("INSERT INTO companies(name, base_currency_code) VALUES ('A','PKR'), ('B','PKR')", [])?;
            Ok(())
        })
        .unwrap();
        SettingsStore::new(db)
    }

    #[test]
    fn a_setting_has_its_default_until_it_is_saved() {
        let s = store();
        assert_eq!(s.get(1, "failed_signin_limit"), "5");
        assert!(!s.payroll_auto_post(1));
        s.set(1, PAYROLL_AUTO_POST, "Yes").unwrap();
        assert!(s.payroll_auto_post(1));
        assert_eq!(s.get(2, PAYROLL_AUTO_POST), "No", "per company");
    }

    #[test]
    fn choices_and_numbers_are_validated() {
        let s = store();
        assert!(s.set(1, "mfa_policy", "Sometimes").is_err());
        assert!(s.set(1, "failed_signin_limit", "-1").is_err());
        assert!(s.set(1, "failed_signin_limit", "abc").is_err());
        assert!(s.set(1, "nope", "x").is_err());
        s.set(1, "failed_signin_limit", "3").unwrap();
        assert_eq!(s.get(1, "failed_signin_limit"), "3");
    }
}
