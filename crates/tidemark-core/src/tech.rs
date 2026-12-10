//! The research tree: six branches, drawn as a grid of rows and columns.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Infantry,
    Armour,
    Air,
    Drones,
    Economy,
    Industry,
    Science,
    /// A national focus: only one country sees it. Keep it last.
    Focus,
}

pub const CATEGORIES: [Category; 8] = [
    Category::Infantry,
    Category::Armour,
    Category::Air,
    Category::Drones,
    Category::Economy,
    Category::Industry,
    Category::Science,
    Category::Focus,
];

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Category::Infantry => "Пехота",
            Category::Armour => "Танки",
            Category::Air => "Авиация",
            Category::Drones => "Дроны",
            Category::Economy => "Экономика",
            Category::Industry => "Ресурсы",
            Category::Science => "Наука",
            Category::Focus => "Фокус",
        }
    }
}

/// What a finished technology changes. Values are fractions (0.2 = 20%).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    Infantry,
    LessLosses,
    Defence,
    Speed,
    Tank,
    TankSaved,
    TankFuel,
    DroneArmour,
    Battery,
    UnlockElectric,
    Air,
    AirFuel,
    AirShield,
    UnlockDrones,
    Drone,
    Jam,
    JamResist,
    CheapDrones,
    All,
    /// Multiplies the whole income.
    Income,
    /// Money every week on top, in $bn: matters most to small countries.
    Wealth,
    Cheaper,
    /// All sources together never more than double the fuel.
    FuelIncome,
    FuelSave,
    Power,
    Research,
    Slot,
    /// Ukraine's defence against Russia.
    LastStand,
    /// Ukraine's defence against anyone.
    Fortress,
    UnlockNukes,
}

/// Names of every technology. The order is stored in saves as bit numbers:
/// only ever append.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Tech {
    Fpv,
    DroneSwarm,
    BetterTanks,
    ElectricTank,
    ActiveProtection,
    StealthJets,
    AirDefence,
    ElectronicWarfare,
    Nuclear,
    SyntheticFuel,
    FieldMedicine,
    Logistics,
    ArmsIndustry,
    Satellites,
    Fortifications,
    Rifles,
    NightVision,
    Exoskeleton,
    BodyArmour,
    Mechanised,
    Engines,
    Autoloader,
    SolidBattery,
    AiTank,
    JetEngines,
    CloseSupport,
    PrecisionBombs,
    Turbines,
    MissileShield,
    Hypersonic,
    DroneWorkshops,
    ThermalDrones,
    FiberDrones,
    AiDrones,
    WarEconomy,
    Refining,
    Solar,
    Fusion,
    Universities,
    Computers,
    ArtificialIntelligence,
    Institute,
    Academy,
    Cyber,
    Reforms,
    Industrialisation,
    TradeHub,
    EconomicMiracle,
    TaxReform,
    TechParks,
    NewWells,
    ShaleOil,
    ResearchTown,
    ThinkTank,
    Independence,
    Unbreakable,
    NuclearWeapons,
}

pub struct Info {
    pub tech: Tech,
    pub category: Category,
    /// Position in the branch: row 0 is the top.
    pub row: u8,
    pub col: u8,
    /// Must be researched first.
    pub parent: Option<Tech>,
    /// Earliest year it can be started.
    pub year: u32,
    /// Research points.
    pub cost: f32,
    pub name: &'static str,
    pub about: &'static str,
    pub effects: &'static [(Effect, f32)],
}

macro_rules! tech {
    ($t:ident, $c:ident, $row:expr, $col:expr, $parent:expr, $year:expr, $cost:expr,
     $name:expr, $about:expr, [$(($e:ident, $v:expr)),*]) => {
        Info {
            tech: Tech::$t,
            category: Category::$c,
            row: $row,
            col: $col,
            parent: $parent,
            year: $year,
            cost: $cost,
            name: $name,
            about: $about,
            effects: &[$((Effect::$e, $v)),*],
        }
    };
}

/// Every technology, in the order of [`Tech`].
#[rustfmt::skip]
pub const TREE: &[Info] = &[
    tech!(Fpv, Drones, 0, 1, None, 2000, 60.0, "FPV-дроны",
        "Открывает закупку ударных дронов.", [(UnlockDrones, 1.0)]),
    tech!(DroneSwarm, Drones, 1, 0, Some(Tech::Fpv), 2000, 170.0, "Рой дронов",
        "Дроны атакуют стаей: на 50% сильнее.", [(Drone, 0.5)]),
    tech!(BetterTanks, Armour, 0, 1, None, 1916, 90.0, "Новые танки",
        "Лучше броня и пушка: танки на 35% сильнее.", [(Tank, 0.35)]),
    tech!(ElectricTank, Armour, 1, 0, Some(Tech::BetterTanks), 2000, 200.0, "Электротанк",
        "Танк на электричестве: топливо не нужно.", [(UnlockElectric, 1.0)]),
    tech!(ActiveProtection, Armour, 1, 1, Some(Tech::BetterTanks), 1980, 150.0, "Активная защита",
        "Сбивает ракеты и дроны: танки гибнут на 40% реже.", [(TankSaved, 0.4), (DroneArmour, 0.5)]),
    tech!(StealthJets, Air, 1, 0, Some(Tech::JetEngines), 1980, 240.0, "Стелс-истребители",
        "Пятое поколение: авиация на 45% сильнее.", [(Air, 0.45)]),
    tech!(AirDefence, Air, 0, 2, None, 1930, 100.0, "ПВО",
        "Чужое превосходство в воздухе вредит вдвое меньше.", [(AirShield, 0.5)]),
    tech!(ElectronicWarfare, Drones, 1, 1, Some(Tech::Fpv), 2000, 120.0, "РЭБ",
        "Глушит вражеские дроны на 40%.", [(Jam, 0.4)]),
    tech!(Nuclear, Industry, 0, 2, None, 1945, 200.0, "Атомные станции",
        "Электричества на 40% больше.", [(Power, 0.4)]),
    tech!(SyntheticFuel, Industry, 2, 1, Some(Tech::Refining), 1925, 140.0, "Синтетическое топливо",
        "Топливо из угля: ещё +30% топлива.", [(FuelIncome, 0.3)]),
    tech!(FieldMedicine, Infantry, 1, 1, Some(Tech::BodyArmour), 1914, 70.0, "Полевая медицина",
        "Потери солдат меньше на 20%.", [(LessLosses, 0.2)]),
    tech!(Logistics, Industry, 0, 1, None, 1900, 100.0, "Логистика",
        "Наступление на 30% быстрее, топлива уходит на 15% меньше.", [(Speed, 0.3), (FuelSave, 0.15)]),
    tech!(ArmsIndustry, Economy, 1, 0, Some(Tech::WarEconomy), 1900, 130.0, "Военные заводы",
        "Всё вооружение на 25% дешевле.", [(Cheaper, 0.25)]),
    tech!(Satellites, Science, 0, 2, None, 1960, 200.0, "Спутники",
        "Разведка из космоса: вся армия на 10% сильнее.", [(All, 0.1)]),
    tech!(Fortifications, Infantry, 0, 2, None, 1900, 80.0, "Укрепления",
        "Окопы и ДОТы: оборона на 35% крепче.", [(Defence, 0.35)]),
    tech!(Rifles, Infantry, 0, 0, None, 1900, 60.0, "Новое оружие",
        "Пехота на 15% сильнее.", [(Infantry, 0.15)]),
    tech!(NightVision, Infantry, 1, 0, Some(Tech::Rifles), 1965, 110.0, "Тепловизоры",
        "Бой ночью: пехота на 15% сильнее.", [(Infantry, 0.15)]),
    tech!(Exoskeleton, Infantry, 2, 0, Some(Tech::NightVision), 2020, 220.0, "Экзоскелеты",
        "Пехота на 25% сильнее.", [(Infantry, 0.25)]),
    tech!(BodyArmour, Infantry, 0, 1, None, 1914, 60.0, "Бронежилеты",
        "Потери солдат меньше на 15%.", [(LessLosses, 0.15)]),
    tech!(Mechanised, Infantry, 1, 2, Some(Tech::Fortifications), 1930, 100.0, "Мотопехота",
        "Наступление на 25% быстрее.", [(Speed, 0.25)]),
    tech!(Engines, Armour, 0, 0, None, 1920, 80.0, "Экономичные дизели",
        "Танки тратят на 30% меньше топлива.", [(TankFuel, 0.3)]),
    tech!(Autoloader, Armour, 1, 2, Some(Tech::BetterTanks), 1965, 110.0, "Автомат заряжания",
        "Танки на 20% сильнее.", [(Tank, 0.2)]),
    tech!(SolidBattery, Armour, 2, 0, Some(Tech::ElectricTank), 2020, 180.0, "Новые аккумуляторы",
        "Электротанки берут вдвое меньше энергии.", [(Battery, 0.5)]),
    tech!(AiTank, Armour, 2, 1, Some(Tech::ActiveProtection), 2024, 260.0, "Танк с ИИ",
        "Экипаж не нужен: танки на 30% сильнее.", [(Tank, 0.3)]),
    tech!(JetEngines, Air, 0, 0, None, 1944, 120.0, "Реактивная тяга",
        "Авиация на 20% сильнее.", [(Air, 0.2)]),
    tech!(CloseSupport, Air, 0, 1, None, 1915, 80.0, "Штурмовики",
        "Помощь пехоте с воздуха: наступление на 20% быстрее.", [(Speed, 0.2)]),
    tech!(PrecisionBombs, Air, 1, 1, Some(Tech::CloseSupport), 1970, 140.0, "Умные бомбы",
        "Авиация на 25% сильнее.", [(Air, 0.25)]),
    tech!(Turbines, Air, 2, 1, Some(Tech::PrecisionBombs), 1970, 120.0, "Экономичные турбины",
        "Самолёты тратят на 35% меньше топлива.", [(AirFuel, 0.35)]),
    tech!(MissileShield, Air, 1, 2, Some(Tech::AirDefence), 1980, 170.0, "ПРО",
        "Оборона на 20% крепче, небо защищено лучше.", [(Defence, 0.2), (AirShield, 0.25)]),
    tech!(Hypersonic, Air, 2, 0, Some(Tech::StealthJets), 2018, 280.0, "Гиперзвук",
        "Ракеты, которые не сбить: вся армия на 15% сильнее.", [(All, 0.15)]),
    tech!(DroneWorkshops, Drones, 1, 2, Some(Tech::Fpv), 2022, 90.0, "Дроны из гаража",
        "Дроны дешевле на 40%.", [(CheapDrones, 0.4)]),
    tech!(ThermalDrones, Drones, 2, 0, Some(Tech::DroneSwarm), 2022, 140.0, "Ночные дроны",
        "Охота с тепловизором: дроны на 25% сильнее.", [(Drone, 0.25)]),
    tech!(FiberDrones, Drones, 2, 1, Some(Tech::ElectronicWarfare), 2023, 130.0, "Оптоволокно",
        "Дроны на проводе не боятся РЭБ.", [(JamResist, 1.0)]),
    tech!(AiDrones, Drones, 3, 0, Some(Tech::ThermalDrones), 2025, 260.0, "Автономные дроны",
        "Сами ищут цель: дроны на 40% сильнее.", [(Drone, 0.4)]),
    tech!(WarEconomy, Economy, 0, 0, None, 1900, 90.0, "Военная экономика",
        "Доход казны +50%.", [(Income, 0.5), (Wealth, 0.1)]),
    tech!(Refining, Industry, 1, 1, Some(Tech::Logistics), 1920, 90.0, "Переработка нефти",
        "Топлива на 30% больше.", [(FuelIncome, 0.3)]),
    tech!(Solar, Industry, 1, 2, Some(Tech::Nuclear), 2005, 100.0, "Солнечные станции",
        "Электричества на 30% больше.", [(Power, 0.3)]),
    tech!(Fusion, Industry, 2, 2, Some(Tech::Solar), 2030, 320.0, "Термояд",
        "Электричества вдвое больше.", [(Power, 1.0)]),
    tech!(Universities, Science, 0, 0, None, 1900, 80.0, "Университеты",
        "Исследования на 20% быстрее.", [(Research, 0.2)]),
    tech!(Computers, Science, 1, 0, Some(Tech::Universities), 1960, 140.0, "Компьютеры",
        "Исследования ещё на 20% быстрее.", [(Research, 0.2)]),
    tech!(ArtificialIntelligence, Science, 2, 0, Some(Tech::Computers), 2018, 240.0, "Искусственный интеллект",
        "Исследования на 30% быстрее.", [(Research, 0.3)]),
    tech!(Institute, Science, 0, 1, None, 1900, 90.0, "Военный институт",
        "Ещё одна ячейка исследований.", [(Slot, 1.0)]),
    tech!(Academy, Science, 1, 1, Some(Tech::Institute), 1945, 200.0, "Академия наук",
        "Ещё одна ячейка исследований.", [(Slot, 1.0)]),
    tech!(Cyber, Science, 1, 2, Some(Tech::Satellites), 2000, 180.0, "Кибервойска",
        "Взлом связи врага: вся армия на 10% сильнее.", [(All, 0.1)]),
    tech!(Reforms, Economy, 0, 1, None, 1900, 60.0, "Реформы",
        "Доход казны +100% и ещё 200 млн каждую неделю.", [(Income, 1.0), (Wealth, 0.2)]),
    tech!(Industrialisation, Economy, 1, 1, Some(Tech::Reforms), 1900, 100.0, "Индустриализация",
        "Доход +200% и ещё 500 млн в неделю.", [(Income, 2.0), (Wealth, 0.5)]),
    tech!(TradeHub, Economy, 2, 1, Some(Tech::Industrialisation), 1900, 160.0, "Мировая торговля",
        "Доход +300% и ещё 1,5 млрд в неделю.", [(Income, 3.0), (Wealth, 1.5)]),
    tech!(EconomicMiracle, Economy, 3, 1, Some(Tech::TradeHub), 1900, 240.0, "Экономическое чудо",
        "Доход +600% и ещё 5 млрд в неделю.", [(Income, 6.0), (Wealth, 5.0)]),
    tech!(TaxReform, Economy, 0, 2, None, 1900, 70.0, "Налоговая реформа",
        "Доход +80% и ещё 200 млн в неделю.", [(Income, 0.8), (Wealth, 0.2)]),
    tech!(TechParks, Economy, 1, 2, Some(Tech::TaxReform), 1960, 140.0, "Технопарки",
        "Доход +150% и ещё 1 млрд в неделю.", [(Income, 1.5), (Wealth, 1.0)]),
    tech!(NewWells, Industry, 0, 0, None, 1900, 70.0, "Новые скважины",
        "Топлива на 20% больше.", [(FuelIncome, 0.2)]),
    tech!(ShaleOil, Industry, 1, 0, Some(Tech::NewWells), 1990, 130.0, "Сланцевая нефть",
        "Топлива ещё на 20% больше.", [(FuelIncome, 0.2)]),
    tech!(ResearchTown, Science, 2, 1, Some(Tech::Academy), 1950, 280.0, "Наукоград",
        "Ещё одна ячейка исследований.", [(Slot, 1.0)]),
    tech!(ThinkTank, Science, 3, 1, Some(Tech::ResearchTown), 2000, 360.0, "Мозговой центр",
        "Ещё одна ячейка исследований.", [(Slot, 1.0)]),
    tech!(Independence, Focus, 0, 1, None, 1900, 30.0, "Борьба за независимость",
        "Вся страна на защите: оборона против России втрое крепче, а её потери огромны.",
        [(LastStand, 1.0)]),
    tech!(Unbreakable, Focus, 1, 1, None, 1900, 60.0, "Несокрушимая крепость",
        "Опыт войны: оборона против любой страны мира вдвое крепче, а нападающие несут двойные потери.",
        [(Fortress, 1.0)]),
    tech!(NuclearWeapons, Science, 2, 2, None, 1945, 260.0, "Ядерное оружие",
        "Позволяет строить ядерные шахты и наносить удары.", [(UnlockNukes, 1.0)]),
];

impl Tech {
    pub fn info(self) -> &'static Info {
        &TREE[self as usize]
    }

    pub fn all() -> impl Iterator<Item = Tech> {
        TREE.iter().map(|i| i.tech)
    }

    pub fn bit(self) -> u64 {
        1 << self as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn the_table_follows_the_enum() {
        assert!(TREE.len() <= 64);
        for (i, info) in TREE.iter().enumerate() {
            assert_eq!(info.tech as usize, i, "{}", info.name);
        }
    }

    #[test]
    fn research_at_most_doubles_fuel_but_multiplies_money() {
        let total = |e: Effect| -> f32 {
            TREE.iter()
                .flat_map(|i| i.effects)
                .filter(|x| x.0 == e)
                .map(|x| x.1)
                .sum()
        };
        assert!((total(Effect::FuelIncome) - 1.0).abs() < 1e-5);
        assert!(total(Effect::Income) > 10.0);
    }

    #[test]
    fn the_tree_can_be_drawn() {
        let mut places = HashSet::new();
        for i in TREE {
            assert!(i.row < 4 && i.col < 3, "{}", i.name);
            assert!(
                places.insert((i.category as u8, i.row, i.col)),
                "{} overlaps another",
                i.name
            );
            if let Some(p) = i.parent {
                let p = p.info();
                assert_eq!(p.category, i.category, "{}", i.name);
                assert!(p.row < i.row, "{}", i.name);
            }
        }
    }
}
