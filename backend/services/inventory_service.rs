//! The inventory domain's service layer, for
//! `inventory/products_view.rs` and `inventory/warehouses_view.rs`.

use chrono::NaiveDate;
use rust_decimal::Decimal;

use crate::backend::core::errors::{AppError, AppResult};
use crate::backend::inventory::stock_movements::{MovementType, StockMovement};
use crate::backend::inventory::products::Product;
use crate::backend::inventory::warehouses::Warehouse;
use crate::backend::repositories::inventory_repository::InventoryRepository;
use crate::database::database::Database;

#[derive(Clone)]
pub struct InventoryService {
    repo: InventoryRepository,
    db: Database,
}

/// One item's stock in every warehouse (`quantities` follows the warehouse list).
#[derive(Debug, Clone, PartialEq)]
pub struct StockRow {
    pub product_id: i64,
    pub code: String,
    pub name: String,
    pub quantities: Vec<Decimal>,
}

impl StockRow {
    pub fn total(&self) -> Decimal {
        self.quantities.iter().sum()
    }
}

/// A warehouse with its racks (see [`InventoryService::warehouse_racks`]).
#[derive(Debug, Clone)]
pub struct WarehouseRacks {
    pub warehouse: crate::backend::inventory::warehouses::Warehouse,
    pub setting: crate::backend::warehouse_layout::racks::RackSetting,
    pub info: crate::backend::warehouse_layout::racks::RackInfo,
    /// Every movement in or out, oldest first, with the product's name.
    pub movements: Vec<(crate::backend::inventory::stock_movements::StockMovement, String)>,
    /// What came in and what went out.
    pub stock_in: Decimal,
    pub stock_out: Decimal,
}

/// A stock transfer as shown in the history: both movements share one
/// `transfer:` reference.
#[derive(Debug, Clone, PartialEq)]
pub struct TransferRow {
    pub reference: String,
    pub date: String,
    pub product: String,
    pub from: String,
    pub to: String,
    pub quantity: Decimal,
}

impl InventoryService {
    /// Stock by warehouse: every active item against every active warehouse,
    /// worked out from the stock movements (never typed as a total).
    pub fn stock_by_warehouse(&self, company_id: i64) -> AppResult<(Vec<String>, Vec<StockRow>)> {
        let warehouses: Vec<_> = self
            .repo
            .list_warehouses_for_company(company_id)?
            .into_iter()
            .filter(|w| w.is_active)
            .collect();
        let names = warehouses.iter().map(|w| w.name.clone()).collect();
        let mut rows = Vec::new();
        for p in self.repo.list_products_for_company(company_id)?.into_iter().filter(|p| p.is_active) {
            let id = p.id.unwrap_or_default();
            let quantities = warehouses
                .iter()
                .map(|w| self.repo.on_hand_quantity(company_id, id, w.id.unwrap_or_default()))
                .collect::<AppResult<Vec<_>>>()?;
            rows.push(StockRow { product_id: id, code: p.sku, name: p.name, quantities });
        }
        Ok((names, rows))
    }

    /// Moves `quantity` of a product between warehouses: out of one, into the
    /// other, both under one reference. Refused when the warehouses are the
    /// same, the quantity is not above zero, or the source has too little.
    pub fn transfer(
        &self,
        company_id: i64,
        from_warehouse: i64,
        to_warehouse: i64,
        product_id: i64,
        quantity: Decimal,
        date: NaiveDate,
    ) -> AppResult<String> {
        if from_warehouse == to_warehouse {
            return Err(AppError::Validation("Choose two different warehouses.".into()));
        }
        if quantity <= Decimal::ZERO {
            return Err(AppError::Validation("The quantity must be above zero.".into()));
        }
        let on_hand = self.repo.on_hand_quantity(company_id, product_id, from_warehouse)?;
        if on_hand < quantity {
            return Err(AppError::Validation(format!(
                "Not enough stock to transfer: {on_hand} on hand, {quantity} needed."
            )));
        }
        let reference = format!("transfer:{}:{}", date, chrono::Utc::now().timestamp_micros());
        for (warehouse, kind, signed) in [
            (from_warehouse, MovementType::TransferOut, -quantity),
            (to_warehouse, MovementType::TransferIn, quantity),
        ] {
            let mut movement = StockMovement::new(company_id, product_id, warehouse, date, kind, signed);
            movement.reference = Some(reference.clone());
            self.repo.record_movement(&movement)?;
        }
        Ok(reference)
    }

    /// The transfers made so far, newest first.
    pub fn transfers(&self, company_id: i64) -> AppResult<Vec<TransferRow>> {
        let warehouse_names: std::collections::HashMap<i64, String> = self
            .repo
            .list_warehouses_for_company(company_id)?
            .into_iter()
            .map(|w| (w.id.unwrap_or_default(), w.name))
            .collect();
        let product_names: std::collections::HashMap<i64, String> = self
            .repo
            .list_products_for_company(company_id)?
            .into_iter()
            .map(|p| (p.id.unwrap_or_default(), p.name))
            .collect();
        let mut by_reference: std::collections::BTreeMap<String, TransferRow> = std::collections::BTreeMap::new();
        for p in product_names.keys() {
            for m in self.repo.list_movements_for_product(company_id, *p)? {
                let Some(reference) = m.reference.clone().filter(|r| r.starts_with("transfer:")) else {
                    continue;
                };
                let row = by_reference.entry(reference.clone()).or_insert_with(|| TransferRow {
                    reference,
                    date: m.movement_date.to_string(),
                    product: product_names.get(p).cloned().unwrap_or_default(),
                    from: String::new(),
                    to: String::new(),
                    quantity: m.quantity_delta.abs(),
                });
                let name = warehouse_names.get(&m.warehouse_id).cloned().unwrap_or_default();
                if m.quantity_delta < Decimal::ZERO {
                    row.from = name;
                } else {
                    row.to = name;
                }
            }
        }
        let mut rows: Vec<TransferRow> = by_reference.into_values().collect();
        rows.sort_by(|a, b| b.reference.cmp(&a.reference));
        Ok(rows)
    }

    /// Every warehouse with its rack setting and the racks the stock it
    /// holds fills (never stored), in id order.
    pub fn warehouse_racks(&self, company_id: i64) -> AppResult<Vec<WarehouseRacks>> {
        use crate::backend::warehouse_layout::racks::{rack_info, Held};
        use crate::backend::warehouse_layout::repository::WarehouseLayoutRepository;
        let layouts = WarehouseLayoutRepository::new(self.db.clone());
        let products = self.repo.list_products_for_company(company_id)?;
        let mut out = Vec::new();
        for warehouse in self.repo.list_warehouses_for_company(company_id)? {
            let wid = warehouse.id.unwrap_or_default();
            let setting = layouts.rack_setting(wid)?;
            let mut held = Vec::new();
            for p in products.iter().filter(|p| p.is_active && p.track_inventory) {
                let pid = p.id.unwrap_or_default();
                let quantity = self.repo.on_hand_quantity(company_id, pid, wid)?;
                held.push(Held { product_id: pid, code: p.sku.clone(), name: p.name.clone(), quantity, cost: p.cost_price, reorder: p.reorder_level });
            }
            let info = rack_info(setting, &held);
            let raw = self.repo.list_movements_for_warehouse(company_id, wid)?;
            let (stock_in, stock_out) = crate::backend::inventory::stock_movements::in_and_out(&raw);
            let movements = raw
                .into_iter()
                .map(|m| {
                    let name = products.iter().find(|p| p.id == Some(m.product_id)).map(|p| p.name.clone()).unwrap_or_default();
                    (m, name)
                })
                .collect();
            out.push(WarehouseRacks { warehouse, setting, info, movements, stock_in, stock_out });
        }
        Ok(out)
    }

    pub fn new(db: Database) -> Self {
        Self {
            repo: InventoryRepository::new(db.clone()),
            db,
        }
    }

    pub fn list_products(&self, company_id: i64) -> AppResult<Vec<Product>> {
        self.repo.list_products_for_company(company_id)
    }

    pub fn create_product(&self, product: &Product) -> AppResult<Product> {
        self.repo.create_product(product)
    }

    pub fn update_product(&self, product: &Product) -> AppResult<()> {
        self.repo.update_product(product)
    }

    pub fn delete_product(&self, id: i64) -> AppResult<()> {
        self.repo.delete_product(id)
    }

    pub fn list_warehouses(&self, company_id: i64) -> AppResult<Vec<Warehouse>> {
        self.repo.list_warehouses_for_company(company_id)
    }

    pub fn create_warehouse(&self, warehouse: &Warehouse) -> AppResult<Warehouse> {
        self.repo.create_warehouse(warehouse)
    }

    pub fn update_warehouse(&self, warehouse: &Warehouse) -> AppResult<()> {
        self.repo.update_warehouse(warehouse)
    }

    pub fn delete_warehouse(&self, id: i64) -> AppResult<()> {
        self.repo.delete_warehouse(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::inventory::products::Product;
    use crate::backend::inventory::warehouses::Warehouse;
    use crate::backend::organization::companies::Company;
    use crate::backend::repositories::organization_repository::OrganizationRepository;
    use rust_decimal_macros::dec;

    fn setup() -> (InventoryService, i64, i64, i64, i64) {
        let db = Database::open_in_memory().unwrap();
        db.run_migrations(&crate::all_migrations()).unwrap();
        let company = OrganizationRepository::new(db.clone())
            .create_company(&Company::new("A", "PKR"))
            .unwrap()
            .id
            .unwrap();
        let repo = InventoryRepository::new(db.clone());
        let main = repo.create_warehouse(&Warehouse::new(company, "Main Warehouse", "WH-01")).unwrap().id.unwrap();
        let shop = repo.create_warehouse(&Warehouse::new(company, "Retail Outlet", "WH-03")).unwrap().id.unwrap();
        let item = repo.create_product(&Product::new(company, "ITM-001", "Bedsheet")).unwrap().id.unwrap();
        repo.record_movement(&StockMovement::new(
            company,
            item,
            main,
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
            MovementType::OpeningStock,
            dec!(60),
        ))
        .unwrap();
        (InventoryService::new(db), company, main, shop, item)
    }

    fn date() -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, 11, 26).unwrap()
    }

    #[test]
    fn stock_by_warehouse_shows_every_item_against_every_warehouse() {
        let (s, c, ..) = setup();
        let (names, rows) = s.stock_by_warehouse(c).unwrap();
        assert_eq!(names, vec!["Main Warehouse", "Retail Outlet"]);
        assert_eq!(rows[0].quantities, vec![dec!(60), dec!(0)]);
        assert_eq!(rows[0].total(), dec!(60));
    }

    #[test]
    fn a_transfer_moves_stock_out_of_one_warehouse_and_into_the_other() {
        let (s, c, main, shop, item) = setup();
        s.transfer(c, main, shop, item, dec!(15), date()).unwrap();
        let (_, rows) = s.stock_by_warehouse(c).unwrap();
        assert_eq!(rows[0].quantities, vec![dec!(45), dec!(15)]);
        assert_eq!(rows[0].total(), dec!(60), "stock is moved, never created");
        let history = s.transfers(c).unwrap();
        assert_eq!(history.len(), 1);
        assert_eq!((history[0].from.as_str(), history[0].to.as_str()), ("Main Warehouse", "Retail Outlet"));
        assert_eq!(history[0].quantity, dec!(15));
    }

    #[test]
    fn a_transfer_is_refused_for_the_same_warehouse_zero_or_too_much() {
        let (s, c, main, shop, item) = setup();
        assert!(s.transfer(c, main, main, item, dec!(1), date()).is_err());
        assert!(s.transfer(c, main, shop, item, dec!(0), date()).is_err());
        let err = s.transfer(c, shop, main, item, dec!(1), date()).unwrap_err().to_string();
        assert!(err.contains("Not enough stock"), "{err}");
        assert!(s.transfer(c, main, shop, item, dec!(61), date()).is_err());
        assert!(s.transfers(c).unwrap().is_empty(), "a refused transfer leaves nothing behind");
    }

    #[test]
    fn two_transfers_are_listed_newest_first() {
        let (s, c, main, shop, item) = setup();
        s.transfer(c, main, shop, item, dec!(5), date()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        s.transfer(c, shop, main, item, dec!(2), date()).unwrap();
        let history = s.transfers(c).unwrap();
        assert_eq!(history.len(), 2);
        assert_eq!(history[0].quantity, dec!(2));
    }
}
