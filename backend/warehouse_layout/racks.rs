//! Racks that fill by themselves from the stock a warehouse holds (the
//! artifact's `rackInfo`). A warehouse has `levels` levels of `positions`
//! rack spaces; each product takes `ceil(quantity / qty_per)` consecutive
//! spaces, products in code order; a level holds at most `per_level`
//! products. A product that does not fit is an Error, one at or below its
//! reorder level is Pending, otherwise it is fine. Nothing here is stored
//! except the setting itself.

use rust_decimal::Decimal;

/// How a warehouse's racks are laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RackSetting {
    pub levels: u32,
    pub positions: u32,
    pub per_level: u32,
    pub qty_per: u32,
}

impl Default for RackSetting {
    fn default() -> Self {
        Self { levels: 3, positions: 12, per_level: 6, qty_per: 100 }
    }
}

impl RackSetting {
    pub fn total(&self) -> usize {
        (self.levels * self.positions) as usize
    }

    /// How many products the warehouse can take.
    pub fn product_capacity(&self) -> usize {
        (self.levels * self.per_level) as usize
    }

    /// Whole numbers: levels 1–10, positions 1–30, the others above zero
    /// (the artifact's rack-setting check).
    pub fn check(&self) -> Result<(), String> {
        if self.levels < 1 || self.positions < 1 || self.per_level < 1 || self.qty_per < 1 || self.levels > 10 || self.positions > 30 {
            Err("Use whole numbers: levels 1–10, positions 1–30, and others above zero".to_string())
        } else {
            Ok(())
        }
    }
}

/// A product held in a warehouse.
#[derive(Debug, Clone, PartialEq)]
pub struct Held {
    pub product_id: i64,
    pub code: String,
    pub name: String,
    pub quantity: Decimal,
    pub cost: Decimal,
    pub reorder: Decimal,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Empty,
    /// Not full.
    Part,
    Full,
    /// Holds stock that has no rack space of its own.
    Over,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rack {
    pub fill: Fill,
    /// The last three characters of the product code.
    pub label: String,
    pub title: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    Pending,
    Error,
}

impl Status {
    /// What the products table shows.
    pub fn label(self) -> &'static str {
        match self {
            Status::Ok => "In stock",
            Status::Pending => "Pending",
            Status::Error => "Error",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RackInfo {
    pub total: usize,
    pub full: usize,
    pub part: usize,
    pub empty: usize,
    /// Whole percent of the rack space in use.
    pub pct: u32,
    pub products: usize,
    pub quantity: Decimal,
    pub value: Decimal,
    /// Products at or below their reorder level.
    pub low: usize,
    pub errors: usize,
    pub pending: usize,
    /// Level 1 first, each with its racks.
    pub levels: Vec<Vec<Rack>>,
    /// Each product's status and the racks it needs, in code order.
    pub lines: Vec<(Held, Status, usize)>,
    /// Racks in use.
    pub pallets: usize,
    pub capacity: usize,
}

fn tail(code: &str) -> String {
    let chars: Vec<char> = code.chars().collect();
    chars[chars.len().saturating_sub(3)..].iter().collect()
}

pub fn rack_info(setting: RackSetting, held: &[Held]) -> RackInfo {
    let total = setting.total();
    let qty_per = Decimal::from(setting.qty_per.max(1));
    let mut products: Vec<&Held> = held.iter().filter(|h| h.quantity > Decimal::ZERO).collect();
    products.sort_by(|a, b| a.code.cmp(&b.code));
    let mut racks: Vec<Rack> = (0..total).map(|_| Rack { fill: Fill::Empty, label: String::new(), title: "Empty".into() }).collect();
    let (mut index, mut errors, mut low, mut quantity, mut value) = (0usize, 0usize, 0usize, Decimal::ZERO, Decimal::ZERO);
    let mut lines = Vec::new();
    for (pi, p) in products.iter().enumerate() {
        quantity += p.quantity;
        value += p.quantity * p.cost;
        let need = (p.quantity / qty_per).ceil();
        let need_n = usize::try_from(need.mantissa() / 10_i128.pow(need.scale())).unwrap_or(0);
        let mut remaining = p.quantity;
        let mut err = pi >= setting.product_capacity();
        if p.quantity <= p.reorder {
            low += 1;
        }
        for _ in 0..need_n {
            let filled = remaining.min(qty_per);
            remaining -= filled;
            if index >= total {
                err = true;
                continue;
            }
            racks[index] = Rack {
                fill: if err { Fill::Over } else if filled >= qty_per { Fill::Full } else { Fill::Part },
                label: tail(&p.code),
                title: format!("{} – {} of {}", p.name, filled.normalize(), setting.qty_per),
            };
            index += 1;
        }
        let status = if err {
            errors += 1;
            Status::Error
        } else if p.quantity <= p.reorder {
            Status::Pending
        } else {
            Status::Ok
        };
        lines.push(((*p).clone(), status, need_n));
    }
    let full = racks.iter().filter(|r| r.fill == Fill::Full).count();
    let part = racks.iter().filter(|r| matches!(r.fill, Fill::Part | Fill::Over)).count();
    let pending = lines.iter().filter(|l| l.1 == Status::Pending).count();
    let levels = (0..setting.levels as usize)
        .map(|l| racks[l * setting.positions as usize..(l + 1) * setting.positions as usize].to_vec())
        .collect();
    RackInfo {
        total,
        full,
        part,
        empty: total - full - part,
        pct: if total == 0 { 0 } else { (((full + part) * 100) as f64 / total as f64).round() as u32 },
        products: products.len(),
        quantity,
        value,
        low,
        errors,
        pending,
        levels,
        lines,
        pallets: full + part,
        capacity: setting.product_capacity(),
    }
}

/// One product's place for the warehouse list: the level it starts on
/// (`None` when it has no space), the pallet number and its status.
pub struct Pallet {
    pub section: String,
    pub number: String,
    pub name: String,
    pub quantity: Decimal,
    pub status: Status,
}

pub fn pallets(setting: RackSetting, info: &RackInfo) -> Vec<Pallet> {
    let total = setting.total();
    let mut index = 0usize;
    info.lines
        .iter()
        .map(|(p, status, need)| {
            let level = if index < total { Some(index / setting.positions as usize + 1) } else { None };
            index += need;
            let digits: String = p.code.chars().filter(char::is_ascii_digit).collect();
            Pallet {
                section: level.map_or("No space".to_string(), |l| format!("Level {l}")),
                number: format!("PL-{}", if digits.is_empty() { "0000".to_string() } else { digits }),
                name: p.name.clone(),
                quantity: p.quantity,
                status: *status,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal_macros::dec;

    fn held(id: i64, code: &str, qty: Decimal, reorder: Decimal) -> Held {
        Held { product_id: id, code: code.into(), name: format!("Item {code}"), quantity: qty, cost: dec!(2), reorder }
    }

    fn setting() -> RackSetting {
        RackSetting { levels: 2, positions: 4, per_level: 2, qty_per: 100 }
    }

    #[test]
    fn racks_fill_in_code_order_a_part_rack_is_not_full() {
        let info = rack_info(setting(), &[held(2, "B-002", dec!(50), dec!(0)), held(1, "A-001", dec!(250), dec!(0))]);
        assert_eq!(info.total, 8);
        assert_eq!((info.full, info.part, info.empty), (2, 2, 4), "A takes 100,100,50 and B takes 50");
        assert_eq!(info.pct, 50);
        assert_eq!(info.levels.len(), 2);
        assert_eq!(info.levels[0][0].label, "001");
        assert_eq!(info.levels[0][2].fill, Fill::Part);
        assert_eq!(info.levels[0][3].label, "002", "the second product starts on the next space");
        assert_eq!((info.products, info.quantity, info.value), (2, dec!(300), dec!(600)));
    }

    #[test]
    fn low_stock_is_pending_and_no_room_is_an_error() {
        let held = vec![
            held(1, "A-001", dec!(5), dec!(10)),
            held(2, "A-002", dec!(10), dec!(10)),
            held(3, "A-003", dec!(900), dec!(10)),
            held(4, "A-004", dec!(1), dec!(0)),
        ];
        let info = rack_info(RackSetting { levels: 1, positions: 3, per_level: 2, qty_per: 100 }, &held);
        let status = |code: &str| info.lines.iter().find(|l| l.0.code == code).unwrap().1;
        assert_eq!(status("A-001"), Status::Pending);
        assert_eq!(status("A-002"), Status::Pending, "at the reorder level counts as low");
        assert_eq!(status("A-003"), Status::Error, "a third product on a level of two");
        assert_eq!(status("A-004"), Status::Error);
        assert_eq!((info.low, info.errors, info.pending), (2, 2, 2));
        assert_eq!(info.levels[0].iter().filter(|r| r.fill == Fill::Over).count(), 1, "the one rack left holds the overflow");
    }

    #[test]
    fn products_without_stock_take_no_space_and_the_empty_warehouse_is_zero_percent() {
        let info = rack_info(setting(), &[held(1, "A-001", dec!(0), dec!(0))]);
        assert_eq!((info.products, info.full, info.part, info.empty, info.pct), (0, 0, 0, 8, 0));
    }

    #[test]
    fn pallets_name_the_level_each_product_starts_on() {
        let s = RackSetting { levels: 2, positions: 2, per_level: 5, qty_per: 100 };
        let info = rack_info(s, &[held(1, "ITM-007", dec!(300), dec!(0)), held(2, "ITM-008", dec!(100), dec!(0)), held(3, "ITM-009", dec!(100), dec!(0))]);
        let p = pallets(s, &info);
        assert_eq!(p[0].section, "Level 1");
        assert_eq!(p[0].number, "PL-007");
        assert_eq!(p[1].section, "Level 2", "the fourth space is on level 2");
        assert_eq!(p[2].section, "No space");
        assert_eq!(p[2].status, Status::Error);
    }

    #[test]
    fn the_setting_check_matches_the_artifact() {
        assert!(RackSetting::default().check().is_ok());
        assert!(RackSetting { levels: 11, ..RackSetting::default() }.check().is_err());
        assert!(RackSetting { positions: 31, ..RackSetting::default() }.check().is_err());
        assert!(RackSetting { qty_per: 0, ..RackSetting::default() }.check().is_err());
        assert_eq!(RackSetting::default().product_capacity(), 18);
    }
}
