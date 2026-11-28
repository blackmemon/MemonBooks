//! Persistence for customers, vendors, and their addresses/contacts.

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::core::validation::Validate;
use crate::backend::parties::addresses::{Address, AddressLabel};
use crate::backend::parties::contacts::Contact;
use crate::backend::parties::customers::Customer;
use crate::backend::parties::vendors::{CustomField, Vendor, VendorAttachment};
use crate::backend::parties::PartyType;
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 900,
    name: "parties_schema",
    sql: "
        CREATE TABLE customers (
            id                  INTEGER PRIMARY KEY AUTOINCREMENT,
            company_id          INTEGER NOT NULL REFERENCES companies(id),
            name                TEXT NOT NULL,
            email               TEXT,
            phone               TEXT,
            tax_id              TEXT,
            credit_limit        TEXT NOT NULL,
            payment_terms_days  INTEGER NOT NULL,
            is_active           INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE vendors (
            id                  INTEGER PRIMARY KEY AUTOINCREMENT,
            company_id          INTEGER NOT NULL REFERENCES companies(id),
            name                TEXT NOT NULL,
            email               TEXT,
            phone               TEXT,
            tax_id              TEXT,
            payment_terms_days  INTEGER NOT NULL,
            is_active           INTEGER NOT NULL DEFAULT 1
        );

        CREATE TABLE addresses (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            party_type  TEXT NOT NULL,
            party_id    INTEGER NOT NULL,
            label       TEXT NOT NULL,
            line1       TEXT NOT NULL,
            line2       TEXT,
            city        TEXT NOT NULL,
            state       TEXT,
            postal_code TEXT,
            country     TEXT NOT NULL
        );

        CREATE TABLE contacts (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            party_type  TEXT NOT NULL,
            party_id    INTEGER NOT NULL,
            name        TEXT NOT NULL,
            email       TEXT,
            phone       TEXT,
            is_primary  INTEGER NOT NULL DEFAULT 0
        );
    ",
}, Migration {
    // 902, not 901: 901 (accounting_repository's receivables/payables
    // schema) already claims the next slot after this file's own 900.
    version: 902,
    name: "customers_and_vendors_reference_code_columns",
    sql: "
        ALTER TABLE customers ADD COLUMN reference_code TEXT;
        ALTER TABLE vendors ADD COLUMN reference_code TEXT;
        -- Plain indexes, not UNIQUE column constraints on the ALTER
        -- TABLE itself -- SQLite's ADD COLUMN doesn't support UNIQUE
        -- constraints on new columns. NULLs (rows from before this
        -- column existed) are never considered equal to each other
        -- under a UNIQUE index, so pre-existing rows with no
        -- reference_code don't collide with one another.
        CREATE UNIQUE INDEX customers_reference_code_unique ON customers (reference_code) WHERE reference_code IS NOT NULL;
        CREATE UNIQUE INDEX vendors_reference_code_unique ON vendors (reference_code) WHERE reference_code IS NOT NULL;
    ",
}, Migration {
    version: 903,
    name: "vendor_type_column",
    sql: "ALTER TABLE vendors ADD COLUMN vendor_type TEXT NOT NULL DEFAULT 'Other';",
}, Migration {
    version: 904,
    name: "vendor_company_name_column",
    sql: "ALTER TABLE vendors ADD COLUMN company_name TEXT;",
}, Migration {
    // Vendor profile fields. The new columns are nullable so existing
    // vendors load unchanged; custom fields and attachments are child
    // tables, like `account_attachments`, rather than packed columns.
    version: 905,
    name: "vendor_profile_fields_custom_fields_and_attachments",
    sql: "
        ALTER TABLE vendors ADD COLUMN website TEXT;
        ALTER TABLE vendors ADD COLUMN mailing_address TEXT;
        ALTER TABLE vendors ADD COLUMN shipping_address TEXT;
        ALTER TABLE vendors ADD COLUMN payment_method TEXT;
        ALTER TABLE vendors ADD COLUMN description TEXT;

        CREATE TABLE vendor_custom_fields (
            id          INTEGER PRIMARY KEY AUTOINCREMENT,
            vendor_id   INTEGER NOT NULL REFERENCES vendors(id),
            name        TEXT NOT NULL,
            value       TEXT NOT NULL
        );

        CREATE TABLE vendor_attachments (
            id            INTEGER PRIMARY KEY AUTOINCREMENT,
            vendor_id     INTEGER NOT NULL REFERENCES vendors(id),
            file_name     TEXT NOT NULL,
            display_name  TEXT NOT NULL,
            size_bytes    INTEGER NOT NULL DEFAULT 0
        );
    ",
}, Migration {
    // The customer profile of the master list: company, contact person,
    // mailing address, notes, opening balance and the day it was added.
    version: 906,
    name: "customer_profile_fields",
    sql: "
        ALTER TABLE customers ADD COLUMN company_name TEXT;
        ALTER TABLE customers ADD COLUMN contact_person TEXT;
        ALTER TABLE customers ADD COLUMN mailing_address TEXT;
        ALTER TABLE customers ADD COLUMN notes TEXT;
        ALTER TABLE customers ADD COLUMN opening_balance TEXT NOT NULL DEFAULT '0';
        ALTER TABLE customers ADD COLUMN created_on TEXT;
        UPDATE customers SET created_on = date('now') WHERE created_on IS NULL;
    ",
}, Migration {
    // The vendor profile of the master list, like customers' (906): contact
    // person, notes, credit limit, opening balance and the day it was added.
    version: 907,
    name: "vendor_master_list_fields",
    sql: "
        ALTER TABLE vendors ADD COLUMN contact_person TEXT;
        ALTER TABLE vendors ADD COLUMN notes TEXT;
        ALTER TABLE vendors ADD COLUMN credit_limit TEXT NOT NULL DEFAULT '0';
        ALTER TABLE vendors ADD COLUMN opening_balance TEXT NOT NULL DEFAULT '0';
        ALTER TABLE vendors ADD COLUMN created_on TEXT;
        UPDATE vendors SET created_on = date('now') WHERE created_on IS NULL;
    ",
}];

/// Every customer column `map_customer` reads, in its order.
const CUSTOMER_COLUMNS: &str = "id, company_id, name, email, phone, tax_id, credit_limit, payment_terms_days, is_active, reference_code, company_name, contact_person, mailing_address, notes, opening_balance, created_on";

/// Every vendor column `map_vendor` reads, in its order.
const VENDOR_COLUMNS: &str = "id, company_id, name, email, phone, tax_id, payment_terms_days, is_active, reference_code, vendor_type, company_name, website, mailing_address, shipping_address, payment_method, description, contact_person, notes, credit_limit, opening_balance, created_on";

#[derive(Clone)]
pub struct PartyRepository {
    db: Database,
}

impl PartyRepository {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    // -- customers --------------------------------------------------------

    pub fn create_customer(&self, customer: &Customer) -> AppResult<Customer> {
        customer.validate()?;
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO customers (company_id, name, email, phone, tax_id, credit_limit, payment_terms_days, is_active, reference_code,
                 company_name, contact_person, mailing_address, notes, opening_balance, created_on)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    customer.company_id,
                    customer.name,
                    customer.email,
                    customer.phone,
                    customer.tax_id,
                    customer.credit_limit.to_string(),
                    customer.payment_terms_days,
                    customer.is_active,
                    customer.reference_code,
                    customer.company_name,
                    customer.contact_person,
                    customer.mailing_address,
                    customer.notes,
                    customer.opening_balance.to_string(),
                    customer.created_on.map(|d| d.to_string()),
                ],
            )?;
            Ok(Customer {
                id: Some(conn.last_insert_rowid()),
                ..customer.clone()
            })
        })
    }

    pub fn get_customer(&self, id: i64) -> AppResult<Customer> {
        self.db.with_connection(|conn| {
            conn.query_row(
                &format!("SELECT {CUSTOMER_COLUMNS} FROM customers WHERE id = ?1"),
                params![id],
                map_customer,
            )
            .optional()?
            .ok_or_else(|| AppError::NotFound(format!("customer {id} not found")))
        })
    }

    pub fn list_customers_for_company(&self, company_id: i64) -> AppResult<Vec<Customer>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {CUSTOMER_COLUMNS} FROM customers WHERE company_id = ?1 ORDER BY id"
            ))?;
            let rows = stmt.query_map(params![company_id], map_customer)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }

    pub fn update_customer(&self, customer: &Customer) -> AppResult<()> {
        customer.validate()?;
        let id = customer
            .id
            .ok_or_else(|| AppError::Validation("cannot update a customer without an id".into()))?;
        self.db.with_connection(|conn| {
            let affected = conn.execute(
                "UPDATE customers SET name = ?1, email = ?2, phone = ?3, tax_id = ?4, credit_limit = ?5,
                 payment_terms_days = ?6, is_active = ?7, company_name = ?9, contact_person = ?10,
                 mailing_address = ?11, notes = ?12, opening_balance = ?13 WHERE id = ?8",
                params![
                    customer.name,
                    customer.email,
                    customer.phone,
                    customer.tax_id,
                    customer.credit_limit.to_string(),
                    customer.payment_terms_days,
                    customer.is_active,
                    id,
                    customer.company_name,
                    customer.contact_person,
                    customer.mailing_address,
                    customer.notes,
                    customer.opening_balance.to_string(),
                ],
            )?;
            if affected == 0 {
                return Err(AppError::NotFound(format!("customer {id} not found")));
            }
            Ok(())
        })
    }

    /// Rejects with a clear message, rather than a raw SQLite one, when
    /// the customer is still referenced elsewhere -- invoices,
    /// quotations, credit notes, and receivables all reference a
    /// customer by id, and every one of those foreign keys is enforced.
    pub fn delete_customer(&self, id: i64) -> AppResult<()> {
        self.db
            .with_connection(|conn| {
                let affected = conn.execute("DELETE FROM customers WHERE id = ?1", params![id])?;
                if affected == 0 {
                    return Err(AppError::NotFound(format!("customer {id} not found")));
                }
                Ok(())
            })
            .map_err(|err| {
                if err.is_constraint_violation() {
                    AppError::Validation(format!("cannot delete customer {id}: it's still referenced by invoices or other records"))
                } else {
                    err
                }
            })
    }

    // -- vendors ------------------------------------------------------

    /// Stores the website trimmed (blank becomes `None`) and returns the
    /// vendor exactly as stored.
    pub fn create_vendor(&self, vendor: &Vendor) -> AppResult<Vendor> {
        vendor.validate()?;
        let vendor = Vendor {
            website: trimmed(&vendor.website),
            ..vendor.clone()
        };
        self.db.with_transaction(|tx| {
            tx.execute(
                "INSERT INTO vendors (company_id, name, company_name, email, phone, tax_id, payment_terms_days, is_active, reference_code, vendor_type,
                 website, mailing_address, shipping_address, payment_method, description,
                 contact_person, notes, credit_limit, opening_balance, created_on)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20)",
                params![
                    vendor.company_id,
                    vendor.name,
                    vendor.company_name,
                    vendor.email,
                    vendor.phone,
                    vendor.tax_id,
                    vendor.payment_terms_days,
                    vendor.is_active,
                    vendor.reference_code,
                    vendor.vendor_type,
                    vendor.website,
                    vendor.mailing_address,
                    vendor.shipping_address,
                    vendor.payment_method,
                    vendor.description,
                    vendor.contact_person,
                    vendor.notes,
                    vendor.credit_limit.to_string(),
                    vendor.opening_balance.to_string(),
                    vendor.created_on.map(|d| d.to_string()),
                ],
            )?;
            let id = tx.last_insert_rowid();
            insert_vendor_children(tx, id, &vendor)?;
            Ok(Vendor {
                id: Some(id),
                ..vendor
            })
        })
    }

    pub fn get_vendor(&self, id: i64) -> AppResult<Vendor> {
        self.db.with_connection(|conn| {
            let mut vendor = conn
                .query_row(
                    &format!("SELECT {VENDOR_COLUMNS} FROM vendors WHERE id = ?1"),
                    params![id],
                    map_vendor,
                )
                .optional()?
                .ok_or_else(|| AppError::NotFound(format!("vendor {id} not found")))?;
            load_vendor_children(conn, &mut vendor)?;
            Ok(vendor)
        })
    }

    pub fn list_vendors_for_company(&self, company_id: i64) -> AppResult<Vec<Vendor>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(&format!(
                "SELECT {VENDOR_COLUMNS} FROM vendors WHERE company_id = ?1 ORDER BY id"
            ))?;
            let rows = stmt.query_map(params![company_id], map_vendor)?;
            let mut vendors = rows
                .collect::<Result<Vec<_>, _>>()
                .map_err(AppError::from)?;
            for vendor in &mut vendors {
                load_vendor_children(conn, vendor)?;
            }
            Ok(vendors)
        })
    }

    /// Replaces the vendor's custom fields and attachment links with the
    /// ones on `vendor`, like `update_account` does for its attachments.
    pub fn update_vendor(&self, vendor: &Vendor) -> AppResult<()> {
        vendor.validate()?;
        let id = vendor
            .id
            .ok_or_else(|| AppError::Validation("cannot update a vendor without an id".into()))?;
        self.db.with_transaction(|tx| {
            let affected = tx.execute(
                "UPDATE vendors SET name = ?1, company_name = ?2, email = ?3, phone = ?4, tax_id = ?5,
                 payment_terms_days = ?6, is_active = ?7, vendor_type = ?8, website = ?9, mailing_address = ?10,
                 shipping_address = ?11, payment_method = ?12, description = ?13, contact_person = ?15, notes = ?16,
                 credit_limit = ?17, opening_balance = ?18 WHERE id = ?14",
                params![
                    vendor.name,
                    vendor.company_name,
                    vendor.email,
                    vendor.phone,
                    vendor.tax_id,
                    vendor.payment_terms_days,
                    vendor.is_active,
                    vendor.vendor_type,
                    trimmed(&vendor.website),
                    vendor.mailing_address,
                    vendor.shipping_address,
                    vendor.payment_method,
                    vendor.description,
                    id,
                    vendor.contact_person,
                    vendor.notes,
                    vendor.credit_limit.to_string(),
                    vendor.opening_balance.to_string(),
                ],
            )?;
            if affected == 0 {
                return Err(AppError::NotFound(format!("vendor {id} not found")));
            }
            delete_vendor_children(tx, id)?;
            insert_vendor_children(tx, id, vendor)?;
            Ok(())
        })
    }

    /// Rejects with a clear message, rather than a raw SQLite one, when
    /// the vendor is still referenced elsewhere -- bills, purchase
    /// orders, debit notes, and payables all reference a vendor by id,
    /// and every one of those foreign keys is enforced.
    /// Removes the vendor's custom fields and attachment links with it;
    /// the attached files' stored copies are kept, as for accounts.
    pub fn delete_vendor(&self, id: i64) -> AppResult<()> {
        self.db
            .with_transaction(|tx| {
                delete_vendor_children(tx, id)?;
                let affected = tx.execute("DELETE FROM vendors WHERE id = ?1", params![id])?;
                if affected == 0 {
                    return Err(AppError::NotFound(format!("vendor {id} not found")));
                }
                Ok(())
            })
            .map_err(|err| {
                if err.is_constraint_violation() {
                    AppError::Validation(format!("cannot delete vendor {id}: it's still referenced by bills or other records"))
                } else {
                    err
                }
            })
    }

    // -- addresses and contacts (shared by customers and vendors) ------

    pub fn create_address(&self, address: &Address) -> AppResult<Address> {
        address.validate()?;
        self.db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO addresses (party_type, party_id, label, line1, line2, city, state, postal_code, country)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                params![
                    address.party_type.as_str(),
                    address.party_id,
                    address.label.as_str(),
                    address.line1,
                    address.line2,
                    address.city,
                    address.state,
                    address.postal_code,
                    address.country,
                ],
            )?;
            Ok(Address {
                id: Some(conn.last_insert_rowid()),
                ..address.clone()
            })
        })
    }

    pub fn list_addresses_for_party(
        &self,
        party_type: PartyType,
        party_id: i64,
    ) -> AppResult<Vec<Address>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, party_type, party_id, label, line1, line2, city, state, postal_code, country
                 FROM addresses WHERE party_type = ?1 AND party_id = ?2 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![party_type.as_str(), party_id], map_address)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }

    pub fn create_contact(&self, contact: &Contact) -> AppResult<Contact> {
        contact.validate()?;
        self.db.with_transaction(|tx| {
            if contact.is_primary {
                tx.execute(
                    "UPDATE contacts SET is_primary = 0 WHERE party_type = ?1 AND party_id = ?2",
                    params![contact.party_type.as_str(), contact.party_id],
                )?;
            }
            tx.execute(
                "INSERT INTO contacts (party_type, party_id, name, email, phone, is_primary)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    contact.party_type.as_str(),
                    contact.party_id,
                    contact.name,
                    contact.email,
                    contact.phone,
                    contact.is_primary,
                ],
            )?;
            Ok(Contact {
                id: Some(tx.last_insert_rowid()),
                ..contact.clone()
            })
        })
    }

    pub fn list_contacts_for_party(
        &self,
        party_type: PartyType,
        party_id: i64,
    ) -> AppResult<Vec<Contact>> {
        self.db.with_connection(|conn| {
            let mut stmt = conn.prepare(
                "SELECT id, party_type, party_id, name, email, phone, is_primary
                 FROM contacts WHERE party_type = ?1 AND party_id = ?2 ORDER BY id",
            )?;
            let rows = stmt.query_map(params![party_type.as_str(), party_id], map_contact)?;
            rows.collect::<Result<Vec<_>, _>>().map_err(AppError::from)
        })
    }
}

fn map_customer(row: &Row) -> rusqlite::Result<Customer> {
    let credit_limit_text: String = row.get(6)?;
    Ok(Customer {
        id: Some(row.get(0)?),
        company_id: row.get(1)?,
        name: row.get(2)?,
        email: row.get(3)?,
        phone: row.get(4)?,
        tax_id: row.get(5)?,
        credit_limit: credit_limit_text
            .parse()
            .unwrap_or(rust_decimal::Decimal::ZERO),
        payment_terms_days: row.get(7)?,
        is_active: row.get(8)?,
        reference_code: row.get(9)?,
        company_name: row.get(10)?,
        contact_person: row.get(11)?,
        mailing_address: row.get(12)?,
        notes: row.get(13)?,
        opening_balance: row
            .get::<_, String>(14)?
            .parse()
            .unwrap_or(rust_decimal::Decimal::ZERO),
        created_on: row
            .get::<_, Option<String>>(15)?
            .and_then(|d| d.parse().ok()),
    })
}

fn map_vendor(row: &Row) -> rusqlite::Result<Vendor> {
    Ok(Vendor {
        id: Some(row.get(0)?),
        company_id: row.get(1)?,
        name: row.get(2)?,
        email: row.get(3)?,
        phone: row.get(4)?,
        tax_id: row.get(5)?,
        payment_terms_days: row.get(6)?,
        is_active: row.get(7)?,
        reference_code: row.get(8)?,
        vendor_type: row.get(9)?,
        company_name: row.get(10)?,
        website: row.get(11)?,
        mailing_address: row.get(12)?,
        shipping_address: row.get(13)?,
        payment_method: row.get(14)?,
        description: row.get(15)?,
        // Loaded separately from their own tables (see
        // `load_vendor_children`) -- never part of this row.
        custom_fields: Vec::new(),
        attachments: Vec::new(),
        contact_person: row.get(16)?,
        notes: row.get(17)?,
        credit_limit: row.get::<_, String>(18)?.parse().unwrap_or(rust_decimal::Decimal::ZERO),
        opening_balance: row.get::<_, String>(19)?.parse().unwrap_or(rust_decimal::Decimal::ZERO),
        created_on: row.get::<_, Option<String>>(20)?.and_then(|d| d.parse().ok()),
    })
}

/// The website as stored: surrounding spaces removed, blank as `None`.
fn trimmed(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(String::from)
}

fn insert_vendor_children(conn: &Connection, vendor_id: i64, vendor: &Vendor) -> AppResult<()> {
    for field in &vendor.custom_fields {
        conn.execute(
            "INSERT INTO vendor_custom_fields (vendor_id, name, value) VALUES (?1, ?2, ?3)",
            params![vendor_id, field.name, field.value],
        )?;
    }
    for attachment in &vendor.attachments {
        conn.execute(
            "INSERT INTO vendor_attachments (vendor_id, file_name, display_name, size_bytes) VALUES (?1, ?2, ?3, ?4)",
            params![
                vendor_id,
                attachment.file_name,
                attachment.display_name,
                attachment.size_bytes as i64
            ],
        )?;
    }
    Ok(())
}

fn delete_vendor_children(conn: &Connection, vendor_id: i64) -> AppResult<()> {
    conn.execute(
        "DELETE FROM vendor_custom_fields WHERE vendor_id = ?1",
        params![vendor_id],
    )?;
    conn.execute(
        "DELETE FROM vendor_attachments WHERE vendor_id = ?1",
        params![vendor_id],
    )?;
    Ok(())
}

fn load_vendor_children(conn: &Connection, vendor: &mut Vendor) -> rusqlite::Result<()> {
    let id = vendor.id.expect("persisted vendor must have an id");
    let mut fields = conn
        .prepare("SELECT name, value FROM vendor_custom_fields WHERE vendor_id = ?1 ORDER BY id")?;
    vendor.custom_fields = fields
        .query_map(params![id], |row| {
            Ok(CustomField {
                name: row.get(0)?,
                value: row.get(1)?,
            })
        })?
        .collect::<Result<_, _>>()?;
    let mut attachments = conn.prepare(
        "SELECT file_name, display_name, size_bytes FROM vendor_attachments WHERE vendor_id = ?1 ORDER BY id",
    )?;
    vendor.attachments = attachments
        .query_map(params![id], |row| {
            Ok(VendorAttachment {
                file_name: row.get(0)?,
                display_name: row.get(1)?,
                size_bytes: row.get::<_, i64>(2)?.max(0) as u64,
            })
        })?
        .collect::<Result<_, _>>()?;
    Ok(())
}

fn map_address(row: &Row) -> rusqlite::Result<Address> {
    let party_type_text: String = row.get(1)?;
    let party_type = PartyType::parse(&party_type_text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            1,
            rusqlite::types::Type::Text,
            "invalid party_type".into(),
        )
    })?;
    let label_text: String = row.get(3)?;
    let label = AddressLabel::parse(&label_text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            3,
            rusqlite::types::Type::Text,
            "invalid address label".into(),
        )
    })?;
    Ok(Address {
        id: Some(row.get(0)?),
        party_type,
        party_id: row.get(2)?,
        label,
        line1: row.get(4)?,
        line2: row.get(5)?,
        city: row.get(6)?,
        state: row.get(7)?,
        postal_code: row.get(8)?,
        country: row.get(9)?,
    })
}

fn map_contact(row: &Row) -> rusqlite::Result<Contact> {
    let party_type_text: String = row.get(1)?;
    let party_type = PartyType::parse(&party_type_text).ok_or_else(|| {
        rusqlite::Error::FromSqlConversionFailure(
            1,
            rusqlite::types::Type::Text,
            "invalid party_type".into(),
        )
    })?;
    Ok(Contact {
        id: Some(row.get(0)?),
        party_type,
        party_id: row.get(2)?,
        name: row.get(3)?,
        email: row.get(4)?,
        phone: row.get(5)?,
        is_primary: row.get(6)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::{self, OrganizationRepository};

    fn repo_with_company() -> (PartyRepository, i64) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(organization_repository::MIGRATIONS)
            .unwrap();
        db.run_migrations(MIGRATIONS).unwrap();

        let org_repo = OrganizationRepository::new(db.clone());
        let company = org_repo
            .create_company(&Company::new("Acme Trading Co", "USD"))
            .unwrap();

        (PartyRepository::new(db), company.id.unwrap())
    }

    #[test]
    fn creates_and_fetches_a_customer() {
        let (repo, company_id) = repo_with_company();
        let created = repo
            .create_customer(&Customer::new(company_id, "Acme Retail"))
            .unwrap();
        let fetched = repo.get_customer(created.id.unwrap()).unwrap();
        assert_eq!(fetched.name, "Acme Retail");
        assert_eq!(fetched.payment_terms_days, 30);
    }

    #[test]
    fn a_customers_profile_fields_round_trip_through_create_update_and_list() {
        use rust_decimal_macros::dec;
        let (repo, company_id) = repo_with_company();
        let mut customer = Customer::new(company_id, "Al-Noor Textiles");
        customer.company_name = Some("Al-Noor Textiles (Pvt) Ltd".into());
        customer.contact_person = Some("Ahmed Raza".into());
        customer.mailing_address = Some("Shahrah-e-Faisal, Karachi".into());
        customer.notes = Some("Pays on the 5th".into());
        customer.opening_balance = dec!(1250.50);
        let created = repo.create_customer(&customer).unwrap();

        let fetched = repo.get_customer(created.id.unwrap()).unwrap();
        assert_eq!(fetched.company_name.as_deref(), Some("Al-Noor Textiles (Pvt) Ltd"));
        assert_eq!(fetched.contact_person.as_deref(), Some("Ahmed Raza"));
        assert_eq!(fetched.mailing_address.as_deref(), Some("Shahrah-e-Faisal, Karachi"));
        assert_eq!(fetched.notes.as_deref(), Some("Pays on the 5th"));
        assert_eq!(fetched.opening_balance, dec!(1250.50));
        assert_eq!(fetched.created_on, customer.created_on, "the day it was added is kept");

        let mut edited = fetched.clone();
        edited.contact_person = Some("Sara Khan".into());
        edited.opening_balance = dec!(0);
        repo.update_customer(&edited).unwrap();
        let listed = repo.list_customers_for_company(company_id).unwrap();
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].contact_person.as_deref(), Some("Sara Khan"));
        assert_eq!(listed[0].opening_balance, dec!(0));
        assert_eq!(listed[0].created_on, customer.created_on, "an edit does not move the day it was added");
    }

    #[test]
    fn delete_customer_removes_an_unreferenced_customer() {
        let (repo, company_id) = repo_with_company();
        let created = repo
            .create_customer(&Customer::new(company_id, "Acme Retail"))
            .unwrap();

        repo.delete_customer(created.id.unwrap()).unwrap();

        assert!(repo.get_customer(created.id.unwrap()).is_err());
    }

    #[test]
    fn delete_customer_is_rejected_with_a_clear_message_when_still_referenced_by_an_invoice() {
        use crate::backend::accounting::accounting_rules::AccountType;
        use crate::backend::accounting::chart_of_accounts::Account;
        use crate::backend::accounting::fiscal_periods::FiscalPeriod;
        use crate::backend::repositories::accounting_repository::{self, AccountingRepository};
        use crate::backend::repositories::sales_repository::{self, SalesRepository};
        use crate::backend::sales::invoices::{Invoice, InvoiceLine};

        let (repo, company_id) = repo_with_company();
        repo.db
            .run_migrations(accounting_repository::MIGRATIONS)
            .unwrap();
        repo.db
            .run_migrations(crate::backend::audit::audit_logs::MIGRATIONS)
            .unwrap();
        repo.db
            .run_migrations(sales_repository::MIGRATIONS)
            .unwrap();

        let customer = repo
            .create_customer(&Customer::new(company_id, "Acme Retail"))
            .unwrap();

        let accounting = AccountingRepository::new(repo.db.clone());
        accounting
            .create_fiscal_period(&FiscalPeriod::new(
                company_id,
                "Open Period",
                date(2026, 1, 1),
                date(2030, 12, 31),
            ))
            .unwrap();
        let ar = accounting
            .create_account(&Account::new(
                company_id,
                "1100",
                "Accounts Receivable",
                AccountType::Asset,
            ))
            .unwrap();
        let revenue = accounting
            .create_account(&Account::new(
                company_id,
                "4000",
                "Sales Revenue",
                AccountType::Revenue,
            ))
            .unwrap();

        let sales = SalesRepository::new(repo.db.clone());
        let mut invoice = Invoice::new(
            company_id,
            customer.id.unwrap(),
            date(2026, 1, 5),
            date(2026, 2, 4),
        );
        invoice.lines.push(InvoiceLine::new(
            revenue.id.unwrap(),
            "Consulting",
            rust_decimal_macros::dec!(1),
            rust_decimal_macros::dec!(500),
        ));
        let created_invoice = sales.create_invoice(&invoice).unwrap();
        sales
            .post_invoice(created_invoice.id.unwrap(), ar.id.unwrap())
            .unwrap();

        let result = repo.delete_customer(customer.id.unwrap());

        assert!(matches!(result, Err(AppError::Validation(_))));
        assert!(result.unwrap_err().to_string().contains("still referenced"));
        assert!(repo.get_customer(customer.id.unwrap()).is_ok());
    }

    fn date(y: i32, m: u32, d: u32) -> chrono::NaiveDate {
        chrono::NaiveDate::from_ymd_opt(y, m, d).unwrap()
    }

    #[test]
    fn creates_and_fetches_a_vendor() {
        let (repo, company_id) = repo_with_company();
        let mut vendor = Vendor::new(company_id, "Acme Supplies Ltd");
        vendor.company_name = Some("Acme Group".into());
        vendor.vendor_type = "Contractor".into();
        let created = repo.create_vendor(&vendor).unwrap();
        let fetched = repo.get_vendor(created.id.unwrap()).unwrap();
        assert_eq!(fetched.name, "Acme Supplies Ltd");
        assert_eq!(fetched.company_name.as_deref(), Some("Acme Group"));
        assert_eq!(fetched.vendor_type, "Contractor");

        let mut updated = fetched;
        updated.company_name = Some("Acme Holdings".into());
        repo.update_vendor(&updated).unwrap();
        assert_eq!(
            repo.list_vendors_for_company(company_id).unwrap()[0]
                .company_name
                .as_deref(),
            Some("Acme Holdings")
        );
    }

    fn vendor_with_every_profile_field(company_id: i64) -> Vendor {
        let mut vendor = Vendor::new(company_id, "Acme Supplies Ltd");
        vendor.website = Some("acme.example".into());
        vendor.mailing_address = Some("1 Mail Road, Karachi".into());
        vendor.shipping_address = Some("Dock 4, Port Qasim".into());
        vendor.payment_method = Some("Cheque".into());
        vendor.description = Some("Office supplies\nand stationery".into());
        vendor.contact_person = Some("Bilal Ahmed".into());
        vendor.notes = Some("Net 30 only".into());
        vendor.credit_limit = rust_decimal_macros::dec!(250000.50);
        vendor.opening_balance = rust_decimal_macros::dec!(1200);
        vendor.custom_fields = vec![
            CustomField::new("NTN", "1234567-8"),
            CustomField::new("Region", "South"),
        ];
        vendor.attachments = vec![
            VendorAttachment {
                file_name: "1-contract.pdf".into(),
                display_name: "Contract".into(),
                size_bytes: 2048,
            },
            VendorAttachment {
                file_name: "2-license.png".into(),
                display_name: "license.png".into(),
                size_bytes: 512,
            },
        ];
        vendor
    }

    #[test]
    fn every_vendor_profile_field_survives_save_and_reload() {
        let (repo, company_id) = repo_with_company();
        let vendor = vendor_with_every_profile_field(company_id);
        let created = repo.create_vendor(&vendor).unwrap();
        let id = created.id.unwrap();

        let expected = Vendor {
            id: Some(id),
            ..vendor
        };
        assert_eq!(created, expected);
        assert_eq!(repo.get_vendor(id).unwrap(), expected);
        assert_eq!(
            repo.list_vendors_for_company(company_id).unwrap(),
            vec![expected]
        );
    }

    #[test]
    fn updating_a_vendor_replaces_every_profile_field() {
        let (repo, company_id) = repo_with_company();
        let created = repo
            .create_vendor(&vendor_with_every_profile_field(company_id))
            .unwrap();

        let mut updated = created.clone();
        updated.website = Some("new.example".into());
        updated.mailing_address = Some("2 New Street".into());
        updated.shipping_address = None;
        updated.payment_method = Some("Online".into());
        updated.description = Some("Changed".into());
        updated.custom_fields = vec![CustomField::new("Region", "North")];
        updated.attachments.remove(0);
        updated.attachments[0].display_name = "Renamed licence".into();
        repo.update_vendor(&updated).unwrap();

        assert_eq!(repo.get_vendor(created.id.unwrap()).unwrap(), updated);
    }

    #[test]
    fn the_website_is_stored_trimmed_and_a_blank_one_as_none() {
        let (repo, company_id) = repo_with_company();
        let mut vendor = Vendor::new(company_id, "Acme Supplies Ltd");
        vendor.website = Some("  acme.example  ".into());
        let created = repo.create_vendor(&vendor).unwrap();
        assert_eq!(created.website.as_deref(), Some("acme.example"));
        assert_eq!(
            repo.get_vendor(created.id.unwrap())
                .unwrap()
                .website
                .as_deref(),
            Some("acme.example")
        );

        let mut blank = created;
        blank.website = Some("   ".into());
        repo.update_vendor(&blank).unwrap();
        assert_eq!(repo.get_vendor(blank.id.unwrap()).unwrap().website, None);
    }

    #[test]
    fn deleting_a_vendor_also_removes_its_custom_fields_and_attachment_links() {
        let (repo, company_id) = repo_with_company();
        let created = repo
            .create_vendor(&vendor_with_every_profile_field(company_id))
            .unwrap();

        repo.delete_vendor(created.id.unwrap()).unwrap();

        let leftover: i64 = repo
            .db
            .with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT (SELECT COUNT(*) FROM vendor_custom_fields) + (SELECT COUNT(*) FROM vendor_attachments)",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(leftover, 0);
    }

    #[test]
    fn a_vendor_saved_before_the_profile_fields_existed_still_loads() {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(organization_repository::MIGRATIONS)
            .unwrap();
        let before: Vec<Migration> = MIGRATIONS
            .iter()
            .filter(|migration| migration.version < 905)
            .copied()
            .collect();
        db.run_migrations(&before).unwrap();
        let company_id = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("Acme Trading Co", "USD"))
            .unwrap()
            .id
            .unwrap();
        db.with_connection(|conn| {
            conn.execute(
                "INSERT INTO vendors (company_id, name, payment_terms_days) VALUES (?1, 'Old Vendor', 30)",
                params![company_id],
            )?;
            Ok(())
        })
        .unwrap();

        db.run_migrations(MIGRATIONS).unwrap();
        let repo = PartyRepository::new(db);
        let vendors = repo.list_vendors_for_company(company_id).unwrap();

        assert_eq!(vendors.len(), 1);
        let old = &vendors[0];
        assert_eq!(old.name, "Old Vendor");
        assert_eq!(old.website, None);
        assert_eq!(old.mailing_address, None);
        assert_eq!(old.shipping_address, None);
        assert_eq!(old.payment_method, None);
        assert_eq!(old.description, None);
        assert!(old.custom_fields.is_empty());
        assert!(old.attachments.is_empty());

        // The migrated vendor takes the new fields like any other, and
        // deleting it removes its custom fields and attachment links.
        let mut updated = old.clone();
        updated.custom_fields = vec![CustomField::new("Region", "South")];
        updated.attachments = vec![VendorAttachment {
            file_name: "1-old.pdf".into(),
            display_name: "old.pdf".into(),
            size_bytes: 3,
        }];
        repo.update_vendor(&updated).unwrap();
        assert_eq!(repo.get_vendor(old.id.unwrap()).unwrap(), updated);

        repo.delete_vendor(old.id.unwrap()).unwrap();
        let leftover: i64 = repo
            .db
            .with_connection(|conn| {
                Ok(conn.query_row(
                    "SELECT (SELECT COUNT(*) FROM vendor_custom_fields) + (SELECT COUNT(*) FROM vendor_attachments)",
                    [],
                    |row| row.get(0),
                )?)
            })
            .unwrap();
        assert_eq!(leftover, 0);
    }

    #[test]
    fn delete_vendor_removes_an_unreferenced_vendor() {
        let (repo, company_id) = repo_with_company();
        let created = repo
            .create_vendor(&Vendor::new(company_id, "Acme Supplies"))
            .unwrap();

        repo.delete_vendor(created.id.unwrap()).unwrap();

        assert!(repo.get_vendor(created.id.unwrap()).is_err());
    }

    #[test]
    fn delete_vendor_is_rejected_with_a_clear_message_when_still_referenced_by_a_bill() {
        use crate::backend::accounting::accounting_rules::AccountType;
        use crate::backend::accounting::chart_of_accounts::Account;
        use crate::backend::accounting::fiscal_periods::FiscalPeriod;
        use crate::backend::purchases::bills::{Bill, BillLine};
        use crate::backend::repositories::accounting_repository::{self, AccountingRepository};
        use crate::backend::repositories::purchase_repository::{self, PurchaseRepository};

        let (repo, company_id) = repo_with_company();
        repo.db
            .run_migrations(accounting_repository::MIGRATIONS)
            .unwrap();
        repo.db
            .run_migrations(crate::backend::audit::audit_logs::MIGRATIONS)
            .unwrap();
        repo.db
            .run_migrations(purchase_repository::MIGRATIONS)
            .unwrap();

        let vendor = repo
            .create_vendor(&Vendor::new(company_id, "Acme Supplies"))
            .unwrap();

        let accounting = AccountingRepository::new(repo.db.clone());
        accounting
            .create_fiscal_period(&FiscalPeriod::new(
                company_id,
                "Open Period",
                date(2026, 1, 1),
                date(2030, 12, 31),
            ))
            .unwrap();
        let ap = accounting
            .create_account(&Account::new(
                company_id,
                "2000",
                "Accounts Payable",
                AccountType::Liability,
            ))
            .unwrap();
        let expense = accounting
            .create_account(&Account::new(
                company_id,
                "6000",
                "Office Supplies",
                AccountType::Expense,
            ))
            .unwrap();

        let purchases = PurchaseRepository::new(repo.db.clone());
        let mut bill = Bill::new(
            company_id,
            vendor.id.unwrap(),
            date(2026, 1, 5),
            date(2026, 2, 4),
        );
        bill.lines.push(BillLine::new(
            expense.id.unwrap(),
            "Office supplies",
            rust_decimal_macros::dec!(1),
            rust_decimal_macros::dec!(300),
        ));
        let created_bill = purchases.create_bill(&bill).unwrap();
        purchases
            .post_bill(created_bill.id.unwrap(), ap.id.unwrap())
            .unwrap();

        let result = repo.delete_vendor(vendor.id.unwrap());

        assert!(matches!(result, Err(AppError::Validation(_))));
        assert!(result.unwrap_err().to_string().contains("still referenced"));
        assert!(repo.get_vendor(vendor.id.unwrap()).is_ok());
    }

    #[test]
    fn addresses_round_trip_for_a_customer() {
        let (repo, company_id) = repo_with_company();
        let customer = repo
            .create_customer(&Customer::new(company_id, "Acme Retail"))
            .unwrap();
        repo.create_address(&Address::new(
            PartyType::Customer,
            customer.id.unwrap(),
            AddressLabel::Billing,
            "123 Main St",
            "Karachi",
            "PK",
        ))
        .unwrap();

        let addresses = repo
            .list_addresses_for_party(PartyType::Customer, customer.id.unwrap())
            .unwrap();
        assert_eq!(addresses.len(), 1);
        assert_eq!(addresses[0].label, AddressLabel::Billing);
    }

    #[test]
    fn creating_a_new_primary_contact_demotes_the_previous_one() {
        let (repo, company_id) = repo_with_company();
        let vendor = repo
            .create_vendor(&Vendor::new(company_id, "Acme Supplies Ltd"))
            .unwrap();

        let mut first = Contact::new(PartyType::Vendor, vendor.id.unwrap(), "Jane Doe");
        first.is_primary = true;
        let first = repo.create_contact(&first).unwrap();

        let mut second = Contact::new(PartyType::Vendor, vendor.id.unwrap(), "John Smith");
        second.is_primary = true;
        repo.create_contact(&second).unwrap();

        let contacts = repo
            .list_contacts_for_party(PartyType::Vendor, vendor.id.unwrap())
            .unwrap();
        let refetched_first = contacts.iter().find(|c| c.id == first.id).unwrap();
        assert!(!refetched_first.is_primary);
        let refetched_second = contacts.iter().find(|c| c.name == "John Smith").unwrap();
        assert!(refetched_second.is_primary);
    }
}
