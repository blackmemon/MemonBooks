//! Items / Products as the Items page needs them: the stock level words,
//! margins, the next item code, and the lookups that tie an item to the
//! Units of Measure and Item Categories lists. Quantities on hand are worked
//! out from stock movements, never stored.

use std::collections::HashMap;

use rust_decimal::Decimal;

use crate::backend::core::errors::AppResult;
use crate::backend::inventory::categories::Category;
use crate::backend::inventory::products::Product;
use crate::backend::inventory::stock::total_on_hand_quantity;
use crate::backend::repositories::inventory_repository::InventoryRepository;
use crate::database::database::Database;

/// The artifact's `Stock level`: out of stock at or below zero, low at or
/// below the reorder level, otherwise in stock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StockLevel {
    Out,
    Low,
    In,
}

impl StockLevel {
    pub fn label(self) -> &'static str {
        match self {
            Self::Out => "Out of stock",
            Self::Low => "Low",
            Self::In => "In stock",
        }
    }
}

pub fn stock_level(on_hand: Decimal, reorder: Decimal) -> StockLevel {
    if on_hand <= Decimal::ZERO {
        StockLevel::Out
    } else if on_hand <= reorder {
        StockLevel::Low
    } else {
        StockLevel::In
    }
}

/// Sale price less cost price.
pub fn margin(sale: Decimal, cost: Decimal) -> Decimal {
    sale - cost
}

/// The margin as a percent of the sale price, two decimals at most like the artifact's `q0` (0 when there is no sale price).
pub fn margin_percent(sale: Decimal, cost: Decimal) -> Decimal {
    if sale.is_zero() {
        Decimal::ZERO
    } else {
        (margin(sale, cost) / sale * Decimal::from(100)).round_dp(2).normalize()
    }
}

/// `ITM-001`: one above the highest `ITM-<number>` among the codes.
pub fn next_code<'a>(codes: impl IntoIterator<Item = &'a str>) -> String {
    let highest = codes
        .into_iter()
        .filter_map(|c| c.strip_prefix("ITM-").and_then(|n| n.parse::<u32>().ok()))
        .max()
        .unwrap_or(0);
    format!("ITM-{:03}", highest + 1)
}

/// How many items count `name` as their unit (compared without case).
pub fn using_unit(products: &[Product], name: &str) -> usize {
    products.iter().filter(|p| p.unit_of_measure.eq_ignore_ascii_case(name.trim())).count()
}

/// What the items of one category hold: how many, units in stock, and the
/// stock valued at cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Usage {
    pub items: usize,
    pub stock: Decimal,
    pub value: Decimal,
}

/// The category name of a product (empty when it has none).
pub fn category_of<'a>(product: &Product, names: &'a HashMap<i64, String>) -> &'a str {
    product.category_id.and_then(|id| names.get(&id)).map_or("", String::as_str)
}

/// The items, stock and stock value per category name (lower case).
pub fn category_usage(products: &[Product], names: &HashMap<i64, String>, stock: &HashMap<i64, Decimal>) -> HashMap<String, Usage> {
    let mut out: HashMap<String, Usage> = HashMap::new();
    for p in products {
        let name = category_of(p, names);
        if name.is_empty() {
            continue;
        }
        let on_hand = stock.get(&p.id.unwrap_or_default()).copied().unwrap_or_default();
        let usage = out.entry(name.to_lowercase()).or_default();
        usage.items += 1;
        usage.stock += on_hand;
        usage.value += on_hand * p.cost_price;
    }
    out
}

/// Reads and writes what the Items page needs beyond plain products.
#[derive(Clone)]
pub struct ItemCatalog {
    repo: InventoryRepository,
}

impl ItemCatalog {
    pub fn new(db: Database) -> Self {
        Self { repo: InventoryRepository::new(db) }
    }

    /// Quantity on hand per product, over every warehouse.
    pub fn stock(&self, company_id: i64) -> AppResult<HashMap<i64, Decimal>> {
        let mut out = HashMap::new();
        for p in self.repo.list_products_for_company(company_id)? {
            let id = p.id.unwrap_or_default();
            let movements = self.repo.list_movements_for_product(company_id, id)?;
            out.insert(id, total_on_hand_quantity(&movements, id));
        }
        Ok(out)
    }

    /// Category names by id.
    pub fn category_names(&self, company_id: i64) -> AppResult<HashMap<i64, String>> {
        Ok(self
            .repo
            .list_categories_for_company(company_id)?
            .into_iter()
            .filter_map(|c| c.id.map(|id| (id, c.name)))
            .collect())
    }

    /// The id of the category called `name`, created when it is not there
    /// yet (the Item Categories list is the source of the names).
    pub fn category_id(&self, company_id: i64, name: &str) -> AppResult<Option<i64>> {
        let name = name.trim();
        if name.is_empty() {
            return Ok(None);
        }
        if let Some(found) = self
            .repo
            .list_categories_for_company(company_id)?
            .into_iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
        {
            return Ok(found.id);
        }
        Ok(self.repo.create_category(&Category::new(company_id, name))?.id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::inventory::stock_movements::{MovementType, StockMovement};
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use chrono::NaiveDate;
    use rust_decimal_macros::dec;

    #[test]
    fn stock_level_words_follow_the_reorder_level() {
        assert_eq!(stock_level(dec!(0), dec!(10)), StockLevel::Out);
        assert_eq!(stock_level(dec!(-2), dec!(10)), StockLevel::Out);
        assert_eq!(stock_level(dec!(10), dec!(10)), StockLevel::Low);
        assert_eq!(stock_level(dec!(11), dec!(10)), StockLevel::In);
        assert_eq!(stock_level(dec!(1), dec!(0)), StockLevel::In);
        assert_eq!(StockLevel::Out.label(), "Out of stock");
    }

    #[test]
    fn margin_is_sale_less_cost_and_a_whole_percent_of_sale() {
        assert_eq!(margin(dec!(4200), dec!(2800)), dec!(1400));
        assert_eq!(margin_percent(dec!(4200), dec!(2800)), dec!(33.33));
        assert_eq!(margin_percent(dec!(200), dec!(100)), dec!(50));
        assert_eq!(margin_percent(dec!(0), dec!(10)), dec!(0));
    }

    #[test]
    fn category_usage_counts_items_stock_and_value_by_category() {
        let mut a = Product::new(1, "ITM-001", "A");
        a.id = Some(1);
        a.category_id = Some(10);
        a.cost_price = dec!(100);
        let mut b = Product::new(1, "ITM-002", "B");
        b.id = Some(2);
        b.category_id = Some(10);
        b.cost_price = dec!(10);
        let c = Product::new(1, "ITM-003", "No category");
        let names = HashMap::from([(10, "Fabric".to_string())]);
        let stock = HashMap::from([(1, dec!(3)), (2, dec!(5))]);
        let usage = category_usage(&[a, b, c], &names, &stock);
        assert_eq!(usage["fabric"], Usage { items: 2, stock: dec!(8), value: dec!(350) });
        assert_eq!(usage.len(), 1);
    }

    #[test]
    fn units_are_counted_without_regard_to_case() {
        let mut a = Product::new(1, "ITM-001", "A");
        a.unit_of_measure = "Pcs".into();
        let b = Product::new(1, "ITM-002", "B");
        assert_eq!(using_unit(&[a, b], " pcs "), 1);
    }

    #[test]
    fn the_next_code_follows_the_highest_one() {
        assert_eq!(next_code([]), "ITM-001");
        assert_eq!(next_code(["ITM-001", "ITM-007", "DEMO-SKU-0003"]), "ITM-008");
    }

    fn setup() -> (ItemCatalog, InventoryRepository, i64) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company = OrganizationRepository::new(db.clone()).create_company(&Company::new("A", "PKR")).unwrap().id.unwrap();
        (ItemCatalog::new(db.clone()), InventoryRepository::new(db), company)
    }

    #[test]
    fn stock_is_the_sum_of_movements_over_every_warehouse() {
        let (catalog, repo, company) = setup();
        let product = repo.create_product(&Product::new(company, "ITM-001", "Bedsheet")).unwrap().id.unwrap();
        let w1 = repo.create_warehouse(&crate::backend::inventory::warehouses::Warehouse::new(company, "W1", "WH-01")).unwrap().id.unwrap();
        let day = NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
        repo.record_movement(&StockMovement::new(company, product, w1, day, MovementType::Purchase, dec!(50))).unwrap();
        repo.record_movement(&StockMovement::new(company, product, w1, day, MovementType::Sale, dec!(-8))).unwrap();
        assert_eq!(catalog.stock(company).unwrap()[&product], dec!(42));
    }

    #[test]
    fn a_category_name_finds_or_makes_the_category_row() {
        let (catalog, _repo, company) = setup();
        assert_eq!(catalog.category_id(company, "  ").unwrap(), None);
        let first = catalog.category_id(company, "Fabric").unwrap().unwrap();
        assert_eq!(catalog.category_id(company, "fabric").unwrap(), Some(first), "found again, not duplicated");
        assert_eq!(catalog.category_names(company).unwrap()[&first], "Fabric");
    }
}
