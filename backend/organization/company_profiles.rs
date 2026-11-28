//! Company profiles and the company tree: each company has a code, tax
//! number, city, contact details and an optional parent company, so a
//! business can have branches and sub-companies. The tree is shown with
//! parents above their children; a company can never be its own ancestor.

use rusqlite::{params, OptionalExtension};

use crate::backend::core::errors::{AppError, AppResult};
use crate::database::database::{Database, Migration};

pub const MIGRATIONS: &[Migration] = &[Migration {
    version: 2103,
    name: "company_profiles",
    sql: "CREATE TABLE company_profiles (
        company_id INTEGER PRIMARY KEY REFERENCES companies(id),
        code       TEXT NOT NULL DEFAULT '',
        ntn        TEXT NOT NULL DEFAULT '',
        city       TEXT NOT NULL DEFAULT '',
        phone      TEXT NOT NULL DEFAULT '',
        email      TEXT NOT NULL DEFAULT '',
        address    TEXT NOT NULL DEFAULT '',
        parent_id  INTEGER REFERENCES companies(id),
        status     TEXT NOT NULL DEFAULT 'Active'
    );",
}];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct CompanyProfile {
    pub company_id: i64,
    pub code: String,
    pub ntn: String,
    pub city: String,
    pub phone: String,
    pub email: String,
    pub address: String,
    pub parent_id: Option<i64>,
    pub status: String,
}

impl CompanyProfile {
    pub fn new(company_id: i64) -> Self {
        Self { company_id, status: "Active".into(), ..Self::default() }
    }
}

/// A company with its place in the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct TreeRow {
    pub company_id: i64,
    pub name: String,
    pub profile: CompanyProfile,
    pub depth: usize,
    pub has_children: bool,
}

#[derive(Clone)]
pub struct CompanyProfileRepository {
    db: Database,
}

impl CompanyProfileRepository {
    pub fn new(db: Database) -> Self {
        Self { db }
    }

    pub fn get(&self, company_id: i64) -> AppResult<CompanyProfile> {
        self.db.with_connection(|c| {
            let found = c
                .query_row(
                    "SELECT code, ntn, city, phone, email, address, parent_id, status FROM company_profiles WHERE company_id=?1",
                    [company_id],
                    |r| {
                        Ok(CompanyProfile {
                            company_id,
                            code: r.get(0)?,
                            ntn: r.get(1)?,
                            city: r.get(2)?,
                            phone: r.get(3)?,
                            email: r.get(4)?,
                            address: r.get(5)?,
                            parent_id: r.get(6)?,
                            status: r.get(7)?,
                        })
                    },
                )
                .optional()?;
            Ok(found.unwrap_or_else(|| CompanyProfile::new(company_id)))
        })
    }

    /// Whether `ancestor` is `company` or one of its parents.
    fn is_self_or_ancestor(&self, ancestor: i64, company: i64) -> AppResult<bool> {
        let mut current = Some(company);
        let mut hops = 0;
        while let Some(id) = current {
            if id == ancestor {
                return Ok(true);
            }
            hops += 1;
            if hops > 100 {
                return Ok(true);
            }
            current = self.get(id)?.parent_id;
        }
        Ok(false)
    }

    pub fn save(&self, profile: &CompanyProfile) -> AppResult<()> {
        if let Some(parent) = profile.parent_id {
            if self.is_self_or_ancestor(profile.company_id, parent)? {
                return Err(AppError::Validation(
                    "A company cannot be its own parent or sit under one of its sub-companies.".into(),
                ));
            }
        }
        if !profile.email.is_empty() && !profile.email.contains('@') {
            return Err(AppError::Validation("Enter a valid email address.".into()));
        }
        if !["Active", "Inactive"].contains(&profile.status.as_str()) {
            return Err(AppError::Validation("Status must be Active or Inactive.".into()));
        }
        self.db.with_connection(|c| {
            c.execute(
                "INSERT INTO company_profiles(company_id, code, ntn, city, phone, email, address, parent_id, status)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9)
                 ON CONFLICT(company_id) DO UPDATE SET code=excluded.code, ntn=excluded.ntn, city=excluded.city,
                   phone=excluded.phone, email=excluded.email, address=excluded.address,
                   parent_id=excluded.parent_id, status=excluded.status",
                params![profile.company_id, profile.code, profile.ntn, profile.city, profile.phone, profile.email, profile.address, profile.parent_id, profile.status],
            )?;
            Ok(())
        })
    }

    /// Every company as a tree in display order: roots first, each followed by
    /// its children (in creation order), skipping the children of the ids in
    /// `collapsed`.
    pub fn tree(&self, companies: &[(i64, String)], collapsed: &[i64]) -> AppResult<Vec<TreeRow>> {
        let profiles: Vec<(i64, String, CompanyProfile)> = companies
            .iter()
            .map(|(id, name)| Ok((*id, name.clone(), self.get(*id)?)))
            .collect::<AppResult<_>>()?;
        let known = |id: Option<i64>| id.filter(|p| profiles.iter().any(|(i, _, _)| i == p));
        let mut rows = Vec::new();
        fn walk(
            profiles: &[(i64, String, CompanyProfile)],
            parent: Option<i64>,
            depth: usize,
            collapsed: &[i64],
            known: &dyn Fn(Option<i64>) -> Option<i64>,
            rows: &mut Vec<TreeRow>,
        ) {
            let mut children: Vec<&(i64, String, CompanyProfile)> = profiles
                .iter()
                .filter(|(_, _, p)| known(p.parent_id) == parent)
                .collect();
            children.sort_by_key(|a| a.0); // creation order, as the artifact lists them
            for (id, name, profile) in children {
                let has_children = profiles.iter().any(|(_, _, p)| known(p.parent_id) == Some(*id));
                rows.push(TreeRow { company_id: *id, name: name.clone(), profile: profile.clone(), depth, has_children });
                if !collapsed.contains(id) {
                    walk(profiles, Some(*id), depth + 1, collapsed, known, rows);
                }
            }
        }
        walk(&profiles, None, 0, collapsed, &known, &mut rows);
        Ok(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> CompanyProfileRepository {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        db.with_connection(|c| {
            c.execute(
                "INSERT INTO companies(name, base_currency_code) VALUES ('Memonbooks Trading','PKR'),('Memon Cotton Mills','PKR'),('Memon Retail','PKR'),('Memon Export Unit','PKR')",
                [],
            )?;
            Ok(())
        })
        .unwrap();
        CompanyProfileRepository::new(db)
    }

    fn companies() -> Vec<(i64, String)> {
        vec![
            (1, "Memonbooks Trading".into()),
            (2, "Memon Cotton Mills".into()),
            (3, "Memon Retail".into()),
            (4, "Memon Export Unit".into()),
        ]
    }

    fn under(repo: &CompanyProfileRepository, child: i64, parent: i64) {
        let mut p = repo.get(child).unwrap();
        p.parent_id = Some(parent);
        repo.save(&p).unwrap();
    }

    #[test]
    fn a_profile_defaults_then_saves_and_reads_back() {
        let repo = repo();
        assert_eq!(repo.get(1).unwrap().status, "Active");
        let mut p = CompanyProfile::new(1);
        p.code = "MBT".into();
        p.city = "Karachi".into();
        repo.save(&p).unwrap();
        assert_eq!(repo.get(1).unwrap().code, "MBT");
    }

    #[test]
    fn the_tree_lists_parents_above_children_and_nests_deeper_levels() {
        let repo = repo();
        under(&repo, 2, 1);
        under(&repo, 3, 1);
        under(&repo, 4, 2);
        let rows = repo.tree(&companies(), &[]).unwrap();
        let shape: Vec<(String, usize)> = rows.iter().map(|r| (r.name.clone(), r.depth)).collect();
        assert_eq!(
            shape,
            vec![
                ("Memonbooks Trading".into(), 0),
                ("Memon Cotton Mills".into(), 1),
                ("Memon Export Unit".into(), 2),
                ("Memon Retail".into(), 1),
            ]
        );
        assert!(rows[0].has_children && !rows[3].has_children);
    }

    #[test]
    fn collapsing_a_company_hides_its_sub_companies() {
        let repo = repo();
        under(&repo, 2, 1);
        under(&repo, 4, 2);
        let rows = repo.tree(&companies(), &[2]).unwrap();
        assert!(rows.iter().all(|r| r.company_id != 4));
        let rows = repo.tree(&companies(), &[1]).unwrap();
        assert_eq!(rows.iter().filter(|r| r.depth == 0).count(), 2, "Memon Retail and Trading are roots");
        assert!(rows.iter().all(|r| r.company_id != 2));
    }

    #[test]
    fn a_company_cannot_be_its_own_ancestor() {
        let repo = repo();
        under(&repo, 2, 1);
        under(&repo, 4, 2);
        let mut root = repo.get(1).unwrap();
        root.parent_id = Some(4);
        assert!(repo.save(&root).is_err(), "Trading under its own grandchild");
        let mut me = repo.get(3).unwrap();
        me.parent_id = Some(3);
        assert!(repo.save(&me).is_err(), "under itself");
    }

    #[test]
    fn contact_details_are_checked() {
        let repo = repo();
        let mut p = CompanyProfile::new(1);
        p.email = "nope".into();
        assert!(repo.save(&p).is_err());
        p.email = "info@memonbooks.com".into();
        p.status = "Gone".into();
        assert!(repo.save(&p).is_err());
    }
}
