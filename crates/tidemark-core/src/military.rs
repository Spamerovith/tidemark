//! Armies, the economy behind them and research.
//!
//! Starting numbers are rounded public estimates for the mid-2020s (active
//! troops, tanks, military aircraft, oil output, electricity generation).
//! Historical scenarios scale them down to the era. They are game values, not
//! reference data.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use crate::pack::{WorldPack, NO_COUNTRY};
use crate::state::MapState;
pub use crate::tech::{Effect, Tech, TREE};

/// How well conquered people, factories and wells work for the conqueror.
const OCCUPIED: f32 = 0.7;
/// Of every share of land lost, this much of the army is lost with it.
const ARMY_PER_LAND: f32 = 0.85;
/// Part of a conquered population that ends up in the army.
const RECRUITED: f32 = 0.012;

/// `(tag, population M, GDP $bn, troops k, tanks, aircraft, FPV drones,
/// oil kbarrel/day, electricity TWh/year)`
type Row = (&'static str, f32, f32, f32, f32, f32, f32, f32, f32);

#[rustfmt::skip]
const DATA: &[Row] = &[
    ("USA", 335.0, 29000.0, 1330.0, 4600.0, 13000.0, 60000.0, 13200.0, 4400.0),
    ("CHN", 1410.0, 18500.0, 2035.0, 6800.0, 3300.0, 150000.0, 4200.0, 9400.0),
    ("RUS", 144.0, 2100.0, 1320.0, 5700.0, 4200.0, 400000.0, 10000.0, 1170.0),
    ("IND", 1430.0, 3900.0, 1455.0, 4200.0, 2200.0, 15000.0, 750.0, 1950.0),
    ("UKR", 37.0, 190.0, 900.0, 1900.0, 320.0, 450000.0, 50.0, 110.0),
    ("PRK", 26.0, 30.0, 1280.0, 4300.0, 950.0, 3000.0, 0.0, 28.0),
    ("KOR", 51.7, 1700.0, 500.0, 2200.0, 1600.0, 10000.0, 0.0, 620.0),
    ("PAK", 240.0, 370.0, 650.0, 2600.0, 1400.0, 3000.0, 80.0, 165.0),
    ("IRN", 89.0, 440.0, 610.0, 2000.0, 550.0, 30000.0, 3300.0, 380.0),
    ("TUR", 85.0, 1300.0, 480.0, 2200.0, 1070.0, 20000.0, 90.0, 330.0),
    ("EGY", 112.0, 380.0, 440.0, 3600.0, 1090.0, 2000.0, 560.0, 215.0),
    ("VNM", 99.0, 470.0, 480.0, 1400.0, 260.0, 2000.0, 190.0, 280.0),
    ("JPN", 124.0, 4100.0, 247.0, 520.0, 1440.0, 3000.0, 0.0, 1000.0),
    ("ISR", 9.8, 540.0, 170.0, 1370.0, 610.0, 15000.0, 15.0, 77.0),
    ("FRA", 68.0, 3100.0, 205.0, 220.0, 970.0, 4000.0, 15.0, 520.0),
    ("GBR", 68.0, 3500.0, 150.0, 220.0, 630.0, 10000.0, 700.0, 290.0),
    ("DEU", 84.0, 4600.0, 182.0, 300.0, 620.0, 8000.0, 35.0, 500.0),
    ("ITA", 59.0, 2300.0, 165.0, 200.0, 730.0, 2000.0, 90.0, 260.0),
    ("POL", 37.0, 880.0, 200.0, 900.0, 460.0, 12000.0, 20.0, 170.0),
    ("ESP", 48.0, 1700.0, 125.0, 320.0, 460.0, 1000.0, 0.0, 280.0),
    ("GRC", 10.4, 250.0, 130.0, 1300.0, 620.0, 1000.0, 3.0, 50.0),
    ("SAU", 33.0, 1100.0, 255.0, 1060.0, 900.0, 1000.0, 9500.0, 430.0),
    ("IDN", 277.0, 1400.0, 400.0, 330.0, 460.0, 1000.0, 600.0, 330.0),
    ("BRA", 216.0, 2200.0, 360.0, 440.0, 660.0, 1000.0, 3500.0, 700.0),
    ("TWN", 23.4, 780.0, 170.0, 900.0, 750.0, 8000.0, 0.0, 280.0),
    ("THA", 70.0, 540.0, 360.0, 600.0, 490.0, 500.0, 180.0, 220.0),
    ("DZA", 45.0, 260.0, 130.0, 1500.0, 600.0, 500.0, 970.0, 90.0),
    ("MMR", 54.0, 65.0, 350.0, 580.0, 290.0, 3000.0, 10.0, 22.0),
    ("CAN", 40.0, 2200.0, 68.0, 80.0, 380.0, 1000.0, 5800.0, 630.0),
    ("AUS", 26.0, 1800.0, 60.0, 60.0, 420.0, 1000.0, 400.0, 270.0),
    ("MEX", 129.0, 1850.0, 290.0, 0.0, 460.0, 200.0, 1900.0, 340.0),
    ("COL", 52.0, 360.0, 290.0, 0.0, 450.0, 300.0, 780.0, 85.0),
    ("ARG", 46.0, 630.0, 80.0, 230.0, 230.0, 100.0, 850.0, 145.0),
    ("CHL", 19.6, 340.0, 77.0, 270.0, 270.0, 100.0, 10.0, 85.0),
    ("PER", 34.0, 270.0, 120.0, 240.0, 250.0, 100.0, 120.0, 60.0),
    ("VEN", 28.0, 100.0, 120.0, 190.0, 230.0, 500.0, 900.0, 80.0),
    ("CUB", 11.0, 100.0, 50.0, 400.0, 70.0, 50.0, 35.0, 20.0),
    ("ZAF", 60.0, 400.0, 70.0, 200.0, 210.0, 100.0, 0.0, 230.0),
    ("NGA", 224.0, 360.0, 135.0, 180.0, 150.0, 300.0, 1400.0, 35.0),
    ("ETH", 126.0, 160.0, 160.0, 400.0, 90.0, 500.0, 0.0, 16.0),
    ("SDN", 48.0, 40.0, 105.0, 400.0, 180.0, 1000.0, 70.0, 17.0),
    ("SDS", 11.0, 6.0, 40.0, 80.0, 10.0, 0.0, 150.0, 0.6),
    ("AGO", 36.0, 93.0, 107.0, 300.0, 290.0, 50.0, 1100.0, 17.0),
    ("COD", 102.0, 66.0, 135.0, 170.0, 80.0, 100.0, 22.0, 14.0),
    ("KEN", 55.0, 110.0, 24.0, 80.0, 150.0, 50.0, 0.0, 13.0),
    ("TZA", 67.0, 80.0, 27.0, 50.0, 40.0, 0.0, 0.0, 10.0),
    ("UGA", 48.0, 50.0, 45.0, 240.0, 50.0, 50.0, 0.0, 5.0),
    ("TCD", 18.0, 18.0, 33.0, 60.0, 30.0, 0.0, 140.0, 0.3),
    ("MAR", 37.0, 145.0, 195.0, 900.0, 250.0, 500.0, 0.0, 43.0),
    ("TUN", 12.0, 50.0, 36.0, 80.0, 150.0, 0.0, 35.0, 22.0),
    ("LBY", 7.0, 45.0, 40.0, 200.0, 100.0, 2000.0, 1200.0, 33.0),
    ("IRQ", 45.0, 260.0, 190.0, 700.0, 370.0, 1000.0, 4300.0, 150.0),
    ("SYR", 23.0, 20.0, 100.0, 600.0, 150.0, 1000.0, 80.0, 17.0),
    ("JOR", 11.0, 53.0, 100.0, 1000.0, 260.0, 200.0, 0.0, 23.0),
    ("LBN", 5.5, 25.0, 60.0, 200.0, 80.0, 200.0, 0.0, 12.0),
    ("YEM", 34.0, 17.0, 120.0, 250.0, 60.0, 5000.0, 15.0, 4.0),
    ("OMN", 4.6, 110.0, 43.0, 150.0, 130.0, 100.0, 1000.0, 42.0),
    ("ARE", 9.5, 540.0, 65.0, 350.0, 560.0, 500.0, 3200.0, 160.0),
    ("QAT", 2.7, 220.0, 16.0, 90.0, 200.0, 100.0, 1300.0, 55.0),
    ("KWT", 4.3, 160.0, 17.0, 360.0, 90.0, 100.0, 2700.0, 80.0),
    ("AFG", 41.0, 17.0, 170.0, 100.0, 20.0, 200.0, 0.0, 1.0),
    ("BGD", 172.0, 450.0, 163.0, 320.0, 220.0, 100.0, 4.0, 105.0),
    ("LKA", 22.0, 80.0, 200.0, 60.0, 70.0, 50.0, 0.0, 16.0),
    ("NPL", 30.0, 41.0, 95.0, 0.0, 15.0, 0.0, 0.0, 11.0),
    ("MYS", 34.0, 430.0, 113.0, 50.0, 150.0, 100.0, 500.0, 190.0),
    ("SGP", 5.9, 530.0, 51.0, 170.0, 250.0, 200.0, 0.0, 58.0),
    ("PHL", 117.0, 470.0, 150.0, 20.0, 200.0, 100.0, 10.0, 118.0),
    ("KHM", 17.0, 46.0, 120.0, 600.0, 25.0, 100.0, 0.0, 9.0),
    ("LAO", 7.6, 15.0, 29.0, 40.0, 30.0, 0.0, 0.0, 40.0),
    ("MNG", 3.4, 22.0, 18.0, 420.0, 12.0, 0.0, 10.0, 8.0),
    ("KAZ", 20.0, 290.0, 70.0, 350.0, 250.0, 500.0, 1900.0, 112.0),
    ("UZB", 36.0, 115.0, 70.0, 350.0, 190.0, 200.0, 60.0, 78.0),
    ("TKM", 6.5, 80.0, 40.0, 650.0, 100.0, 100.0, 250.0, 30.0),
    ("KGZ", 7.0, 15.0, 20.0, 150.0, 12.0, 100.0, 0.0, 14.0),
    ("TJK", 10.0, 13.0, 17.0, 30.0, 25.0, 50.0, 0.0, 21.0),
    ("AZE", 10.2, 75.0, 126.0, 570.0, 150.0, 5000.0, 620.0, 29.0),
    ("ARM", 3.0, 26.0, 45.0, 400.0, 65.0, 2000.0, 0.0, 9.0),
    ("GEO", 3.7, 33.0, 37.0, 150.0, 30.0, 500.0, 0.0, 14.0),
    ("BLR", 9.2, 72.0, 63.0, 500.0, 190.0, 3000.0, 35.0, 40.0),
    ("MDA", 2.5, 18.0, 6.0, 0.0, 10.0, 50.0, 0.0, 6.0),
    ("LTU", 2.9, 85.0, 23.0, 0.0, 15.0, 1000.0, 2.0, 6.0),
    ("LVA", 1.9, 46.0, 17.0, 3.0, 10.0, 1000.0, 0.0, 6.0),
    ("EST", 1.4, 43.0, 7.0, 0.0, 10.0, 1000.0, 20.0, 6.0),
    ("FIN", 5.6, 300.0, 31.0, 200.0, 190.0, 1000.0, 0.0, 80.0),
    ("SWE", 10.5, 610.0, 25.0, 120.0, 200.0, 1000.0, 0.0, 170.0),
    ("NOR", 5.5, 500.0, 25.0, 50.0, 130.0, 500.0, 2000.0, 155.0),
    ("DNK", 5.9, 430.0, 20.0, 44.0, 110.0, 500.0, 70.0, 35.0),
    ("NLD", 17.9, 1200.0, 41.0, 18.0, 160.0, 1000.0, 20.0, 120.0),
    ("BEL", 11.8, 660.0, 25.0, 0.0, 110.0, 500.0, 0.0, 80.0),
    ("LUX", 0.67, 90.0, 1.0, 0.0, 1.0, 20.0, 0.0, 2.0),
    ("CHE", 8.8, 940.0, 24.0, 130.0, 160.0, 200.0, 0.0, 70.0),
    ("AUT", 9.1, 520.0, 22.0, 55.0, 70.0, 100.0, 12.0, 70.0),
    ("CZE", 10.9, 340.0, 28.0, 150.0, 90.0, 500.0, 2.0, 77.0),
    ("SVK", 5.4, 140.0, 19.0, 30.0, 40.0, 200.0, 0.0, 28.0),
    ("HUN", 9.6, 225.0, 37.0, 90.0, 60.0, 200.0, 20.0, 35.0),
    ("ROU", 19.0, 380.0, 70.0, 380.0, 140.0, 500.0, 65.0, 55.0),
    ("BGR", 6.4, 110.0, 37.0, 90.0, 60.0, 200.0, 1.0, 38.0),
    ("SRB", 6.6, 80.0, 28.0, 250.0, 100.0, 500.0, 15.0, 37.0),
    ("HRV", 3.9, 85.0, 17.0, 75.0, 40.0, 100.0, 12.0, 15.0),
    ("SVN", 2.1, 72.0, 7.0, 14.0, 15.0, 50.0, 0.0, 14.0),
    ("BIH", 3.2, 28.0, 10.0, 45.0, 20.0, 20.0, 0.0, 16.0),
    ("ALB", 2.7, 26.0, 8.0, 0.0, 20.0, 50.0, 12.0, 8.0),
    ("MKD", 1.8, 16.0, 8.0, 30.0, 10.0, 20.0, 0.0, 6.0),
    ("MNE", 0.62, 8.0, 2.0, 0.0, 8.0, 0.0, 0.0, 3.5),
    ("KOS", 1.8, 11.0, 5.0, 0.0, 0.0, 100.0, 0.0, 6.0),
    ("PRT", 10.4, 300.0, 24.0, 34.0, 100.0, 300.0, 0.0, 48.0),
    ("IRL", 5.3, 560.0, 8.0, 0.0, 20.0, 0.0, 0.0, 33.0),
    ("ISL", 0.39, 33.0, 0.2, 0.0, 3.0, 0.0, 0.0, 20.0),
    ("CYP", 1.2, 33.0, 12.0, 130.0, 20.0, 100.0, 0.0, 5.0),
    ("NZL", 5.2, 255.0, 9.0, 0.0, 50.0, 0.0, 15.0, 44.0),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Unit {
    Troops,
    Tanks,
    ElectricTanks,
    Aircraft,
    Drones,
}

pub const UNITS: [Unit; 5] = [
    Unit::Troops,
    Unit::Tanks,
    Unit::Aircraft,
    Unit::Drones,
    Unit::ElectricTanks,
];

impl Unit {
    /// How many are bought at once.
    pub fn batch(self) -> f32 {
        match self {
            Unit::Troops => 10_000.0,
            Unit::Tanks | Unit::ElectricTanks => 50.0,
            Unit::Aircraft => 10.0,
            Unit::Drones => 2_000.0,
        }
    }

    /// Price of one batch, $bn.
    fn base_price(self) -> f32 {
        match self {
            Unit::Troops => 1.2,
            Unit::Tanks => 0.7,
            Unit::ElectricTanks => 0.9,
            Unit::Aircraft => 1.4,
            Unit::Drones => 0.02,
        }
    }

    /// The research needed before it can be bought.
    pub fn requires(self) -> Option<Tech> {
        match self {
            Unit::Drones => Some(Tech::Fpv),
            Unit::ElectricTanks => Some(Tech::ElectricTank),
            _ => None,
        }
    }
}

/// Things a country can build to earn or produce more.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Building {
    Factory,
    Refinery,
    PowerPlant,
}

pub const BUILDINGS: [Building; 3] = [Building::Factory, Building::Refinery, Building::PowerPlant];
/// The most of one kind a country can build.
pub const MAX_BUILDINGS: f32 = 10.0;

/// Orders for the whole army.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stance {
    /// Push forward along every front.
    #[default]
    Attack,
    /// Stay put, dig in: much harder to break and fewer losses.
    Defend,
}

/// A technology being researched.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub tech: Tech,
    pub points: f32,
}

/// One country's armed forces and economy.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Forces {
    pub troops: f32,
    pub tanks: f32,
    pub e_tanks: f32,
    pub aircraft: f32,
    pub drones: f32,
    /// Treasury, $bn.
    pub money: f32,
    /// Stored fuel.
    pub fuel: f32,
    /// People who can still be recruited.
    pub manpower: f32,
    pub population: f32,
    /// GDP, $bn per year.
    pub gdp: f32,
    /// Fuel from own wells per week.
    pub oil: f32,
    /// Electricity the army can use.
    pub power: f32,
    /// Bit set of finished research.
    pub techs: u64,
    /// Research in progress, one per slot.
    pub projects: Vec<Project>,
    /// Single research of older saves.
    pub researching: Option<Tech>,
    pub research_points: f32,
    /// Factories, refineries and power plants built during the game.
    pub factories: f32,
    pub refineries: f32,
    pub plants: f32,
    /// Stored electricity.
    pub energy: f32,
    /// Standing budget and fuel supply that keep the starting army running.
    pub base_income: f32,
    pub base_fuel: f32,
    pub balanced: bool,
    /// Troops at the start (used to detect collapse).
    pub initial_troops: f32,
    /// People of conquered land who are on their way into the army.
    pub recruits: f32,
    /// What the army was ordered to do.
    pub stance: Stance,
    /// The war has reached the point where the national focus can be taken.
    pub focus_open: bool,
    /// The war with Russia is over: the second focus can be taken.
    pub second_open: bool,
    /// Has nuclear weapons from the start: may build silos without research.
    pub nuclear_power: bool,
}

/// Weekly flows, for display and simulation.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Flows {
    pub income: f32,
    pub upkeep: f32,
    pub fuel_in: f32,
    pub fuel_out: f32,
    pub power_have: f32,
    pub power_need: f32,
}

/// Combat strength, split by branch.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Strength {
    pub infantry: f32,
    pub armour: f32,
    pub air: f32,
    pub drones: f32,
    /// Multiplier from control of the sky, 0.5..1.4.
    pub sky: f32,
    pub total: f32,
}

impl Forces {
    pub fn has(&self, t: Tech) -> bool {
        self.techs & t.bit() != 0
    }

    pub fn grant(&mut self, t: Tech) {
        self.techs |= t.bit();
    }

    /// Sum of one effect over all finished research.
    pub fn bonus(&self, e: Effect) -> f32 {
        TREE.iter()
            .filter(|i| self.has(i.tech))
            .flat_map(|i| i.effects)
            .filter(|(k, _)| *k == e)
            .map(|(_, v)| v)
            .sum()
    }

    /// `1 - bonus`, never below zero.
    fn reduced(&self, e: Effect) -> f32 {
        (1.0 - self.bonus(e)).max(0.0)
    }

    /// Electricity: supply against demand.
    fn power_flow(&self) -> (f32, f32) {
        let have = self.power * (1.0 + self.bonus(Effect::Power))
            + self.plants * self.output(Building::PowerPlant);
        // FPV drones only need their batteries charged
        let need =
            self.e_tanks * 0.12 * self.reduced(Effect::Battery) + self.drones / 1000.0 * 0.05;
        (have, need)
    }

    /// What one building of a kind adds per week.
    pub fn output(&self, b: Building) -> f32 {
        match b {
            Building::Factory => self.gdp * 0.022 / 52.0 * 0.15 + 0.05,
            Building::Refinery => self.gdp * 0.006 + self.oil * 0.04 + 8.0,
            Building::PowerPlant => self.power * 0.1 + 3.0,
        }
    }

    pub fn built(&self, b: Building) -> f32 {
        match b {
            Building::Factory => self.factories,
            Building::Refinery => self.refineries,
            Building::PowerPlant => self.plants,
        }
    }

    /// Price of the next building, $bn.
    pub fn building_price(&self, b: Building) -> f32 {
        let base = self.gdp * 0.0014 + 0.15;
        let kind = match b {
            Building::Factory => 1.0,
            Building::Refinery | Building::PowerPlant => 0.6,
        };
        base * kind * (1.0 + self.built(b) * 0.15)
    }

    pub fn build(&mut self, b: Building) -> bool {
        let price = self.building_price(b);
        if self.money < price || self.built(b) >= MAX_BUILDINGS {
            return false;
        }
        self.money -= price;
        match b {
            Building::Factory => self.factories += 1.0,
            Building::Refinery => self.refineries += 1.0,
            Building::PowerPlant => self.plants += 1.0,
        }
        true
    }

    /// What the army would cost with unlimited supply.
    fn upkeep_demand(&self, at_war: bool) -> f32 {
        (self.troops / 10_000.0 * 0.0035
            + (self.tanks + self.e_tanks) / 50.0 * 0.002
            + self.aircraft / 10.0 * 0.006)
            * if at_war { 1.0 } else { 0.6 }
    }

    /// Fuel the army wants in wartime.
    fn fuel_demand(&self) -> f32 {
        (self.tanks * 0.05 * self.reduced(Effect::TankFuel)
            + self.aircraft * 0.35 * self.reduced(Effect::AirFuel)
            + self.troops / 1000.0 * 0.04)
            * self.reduced(Effect::FuelSave)
    }

    fn income(&self, at_war: bool) -> f32 {
        (self.gdp * 0.022 / 52.0 * if at_war { 1.5 } else { 1.0 }
            + self.base_income
            + self.factories * self.output(Building::Factory))
            * (1.0 + self.bonus(Effect::Income))
            + self.bonus(Effect::Wealth)
    }

    fn fuel_supply(&self) -> f32 {
        // research can at most double it
        (self.oil + self.gdp * 0.09 + 3.0 + self.base_fuel)
            * (1.0 + self.bonus(Effect::FuelIncome).min(1.0))
            + self.refineries * self.output(Building::Refinery)
    }

    /// Weekly flows. Spending never exceeds income: a bigger army only makes
    /// the stores grow more slowly. Fuel and electricity are used in war only.
    pub fn flows(&self, at_war: bool) -> Flows {
        let income = self.income(at_war);
        let upkeep = share_of(income, self.upkeep_demand(at_war));
        let fuel_in = self.fuel_supply();
        let (power_have, power_demand) = self.power_flow();
        let (fuel_out, power_need) = if at_war {
            (
                share_of(fuel_in, self.fuel_demand()),
                share_of(power_have, power_demand),
            )
        } else {
            (0.0, 0.0)
        };
        Flows {
            income,
            upkeep,
            fuel_in,
            fuel_out,
            power_have,
            power_need,
        }
    }

    pub fn max_fuel(&self) -> f32 {
        1000.0 + self.fuel_supply() * 120.0
    }

    pub fn max_energy(&self) -> f32 {
        100.0 + self.power_flow().0 * 120.0
    }

    /// Give a country a budget and supplies that comfortably cover the army it
    /// starts with, even at war.
    pub fn balance(&mut self) {
        if self.balanced {
            return;
        }
        self.balanced = true;
        let upkeep = self.upkeep_demand(true);
        self.base_income += (upkeep * 1.5 + 0.01 - self.income(false)).max(0.0);
        self.base_fuel += (self.fuel_demand() * 1.5 + 5.0 - self.fuel_supply()).max(0.0);
        let (have, need) = self.power_flow();
        if have < need * 1.6 + 2.0 {
            self.power += need * 1.6 + 2.0 - have;
        }
        self.fuel = self.fuel.max(self.max_fuel() * 0.3);
        self.energy = self.energy.max(self.max_energy() * 0.3);
        // enough for a first purchase
        self.money = self.money.max(self.income(false) * 6.0);
    }

    /// How well vehicles are fuelled, 0.6..1: an army far bigger than the
    /// supply fights a little worse.
    pub fn fuel_factor(&self) -> f32 {
        coverage(self.fuel_supply(), self.fuel_demand())
    }

    /// The same for electricity.
    pub fn power_factor(&self) -> f32 {
        let (have, need) = self.power_flow();
        coverage(have, need)
    }

    /// Research points per week in each slot.
    pub fn research_rate(&self) -> f32 {
        (4.0 + self.gdp.max(0.0).sqrt() / 12.0) * (1.0 + self.bonus(Effect::Research))
    }

    pub fn slots(&self) -> usize {
        2 + self.bonus(Effect::Slot) as usize
    }

    /// Points already put into `t`, if it is being researched.
    pub fn progress(&self, t: Tech) -> Option<f32> {
        self.projects.iter().find(|p| p.tech == t).map(|p| p.points)
    }

    /// Is `t` open for research (regardless of free slots)?
    pub fn can_research(&self, t: Tech, year: u32) -> bool {
        let i = t.info();
        !self.has(t)
            && year >= i.year
            && i.parent.map(|p| self.has(p)).unwrap_or(true)
            && match t {
                Tech::Independence => self.focus_open,
                Tech::Unbreakable => self.second_open,
                _ => true,
            }
    }

    /// Put `t` into a free slot.
    pub fn start_research(&mut self, t: Tech, year: u32) -> bool {
        if !self.can_research(t, year)
            || self.progress(t).is_some()
            || self.projects.len() >= self.slots()
        {
            return false;
        }
        self.projects.push(Project {
            tech: t,
            points: 0.0,
        });
        true
    }

    pub fn cancel_research(&mut self, t: Tech) {
        self.projects.retain(|p| p.tech != t);
    }

    pub fn price(&self, u: Unit) -> f32 {
        let drones = if u == Unit::Drones {
            self.reduced(Effect::CheapDrones)
        } else {
            1.0
        };
        u.base_price() * self.reduced(Effect::Cheaper) * drones
    }

    pub fn count(&self, u: Unit) -> f32 {
        match u {
            Unit::Troops => self.troops,
            Unit::Tanks => self.tanks,
            Unit::ElectricTanks => self.e_tanks,
            Unit::Aircraft => self.aircraft,
            Unit::Drones => self.drones,
        }
    }

    /// The most of a unit this country's people can field and maintain.
    pub fn limit(&self, u: Unit) -> f32 {
        // at most 8% of the population under arms
        let soldiers = (self.population * 80_000.0).max(self.initial_troops * 1.3 + 5_000.0);
        let round = |x: f32, to: f32| (x / to).ceil() * to;
        match u {
            Unit::Troops => round(soldiers, 1000.0),
            // tanks of both kinds share one limit
            Unit::Tanks | Unit::ElectricTanks => round(soldiers / 100.0, 50.0),
            Unit::Aircraft => round(soldiers / 400.0, 10.0),
            Unit::Drones => round(soldiers * 1.5, 1000.0),
        }
    }

    /// Room left under the limit.
    pub fn room(&self, u: Unit) -> f32 {
        let have = match u {
            Unit::Tanks | Unit::ElectricTanks => self.tanks + self.e_tanks,
            _ => self.count(u),
        };
        (self.limit(u) - have).max(0.0)
    }

    /// Buy one batch (or what still fits under the limit). False if money,
    /// people or research are lacking.
    pub fn buy(&mut self, u: Unit) -> bool {
        let price = self.price(u);
        if self.money < price
            || u.requires().map(|t| !self.has(t)).unwrap_or(false)
            || self.room(u) < 1.0
        {
            return false;
        }
        let amount = u.batch().min(self.room(u)).floor();
        match u {
            Unit::Troops => {
                if self.manpower < amount {
                    return false;
                }
                self.manpower -= amount;
                self.troops += amount;
            }
            Unit::Tanks => self.tanks += amount,
            Unit::ElectricTanks => self.e_tanks += amount,
            Unit::Aircraft => self.aircraft += amount,
            Unit::Drones => self.drones += amount,
        }
        self.money -= price;
        true
    }

    /// Buy up to `batches` at once, as far as money, people and the limit
    /// allow. Returns how many batches were bought.
    pub fn buy_many(&mut self, u: Unit, batches: u32) -> u32 {
        let mut n = 0;
        while n < batches && self.buy(u) {
            n += 1;
        }
        n
    }

    /// What [`Forces::buy_many`] would get right now: `(units, price)`.
    pub fn order(&self, u: Unit, batches: u32) -> (f32, f32) {
        let mut after = self.clone();
        after.buy_many(u, batches);
        (after.count(u) - self.count(u), self.money - after.money)
    }

    /// Advance the economy by `weeks`. Returns the research just finished.
    pub fn step(&mut self, weeks: f32, at_war: bool) -> Vec<Tech> {
        if let Some(t) = self.researching.take() {
            self.projects.push(Project {
                tech: t,
                points: self.research_points,
            });
        }
        let f = self.flows(at_war);
        // the stores never shrink: spending is always below income
        let grow = |now: f32, add: f32, cap: f32| (now + add).min(cap.max(now));
        self.money = grow(
            self.money,
            (f.income - f.upkeep) * weeks,
            f.income * 300.0 + 10.0,
        );
        self.fuel = grow(self.fuel, (f.fuel_in - f.fuel_out) * weeks, self.max_fuel());
        self.energy = grow(
            self.energy,
            (f.power_have - f.power_need) * weeks,
            self.max_energy(),
        );
        self.manpower =
            (self.manpower + self.population * 200.0 * weeks).min(self.population * 5e4);
        // recruits of conquered land arrive over some months
        if self.recruits >= 1.0 {
            let arrive = ((self.recruits * 0.06 + 1500.0) * weeks)
                .min(self.recruits)
                .min(self.room(Unit::Troops));
            self.troops += arrive;
            self.recruits -= arrive;
        }
        let rate = self.research_rate() * weeks;
        let mut done = Vec::new();
        for p in &mut self.projects {
            p.points += rate;
            if p.points >= p.tech.info().cost {
                done.push(p.tech);
            }
        }
        for &t in &done {
            self.grant(t);
            self.cancel_research(t);
        }
        done
    }

    /// Lose a share of the army in combat.
    pub fn bleed(&mut self, share: f32) {
        let share = share.clamp(0.0, 0.5);
        let people = self.reduced(Effect::LessLosses);
        let armour = self.reduced(Effect::TankSaved);
        self.troops *= 1.0 - share * people;
        self.tanks *= 1.0 - share * 1.3 * armour;
        self.e_tanks *= 1.0 - share * 1.1 * armour;
        self.aircraft *= 1.0 - share * 0.6;
        // drones are ammunition: they are used up fast
        self.drones *= 1.0 - (share * 1.3).min(0.5);
    }

    /// Hand over the regions that make up `part` of this country (each field
    /// is a share, 0..1). Their people, economy and resources leave whole,
    /// and most of the matching part of the army is lost with them.
    pub fn cede(&mut self, part: Worth) -> Spoils {
        let take = |v: &mut f32, share: f32| {
            let t = *v * share.clamp(0.0, 1.0);
            *v -= t;
            t
        };
        let spoils = Spoils {
            people: take(&mut self.population, part.people),
            gdp: take(&mut self.gdp, part.wealth),
            income: take(&mut self.base_income, part.wealth),
            factories: take(&mut self.factories, part.wealth),
            oil: take(&mut self.oil, part.oil),
            fuel: take(&mut self.base_fuel, part.oil),
            refineries: take(&mut self.refineries, part.oil),
            power: take(&mut self.power, part.power),
            plants: take(&mut self.plants, part.power),
        };
        // the stores lie in the regions too
        take(&mut self.money, part.wealth);
        take(&mut self.fuel, part.oil);
        take(&mut self.energy, part.power);
        take(&mut self.manpower, part.people);
        take(&mut self.recruits, part.people);
        let army = (part.people + part.wealth) * 0.5 * ARMY_PER_LAND;
        for v in [
            &mut self.troops,
            &mut self.tanks,
            &mut self.e_tanks,
            &mut self.aircraft,
            &mut self.drones,
        ] {
            take(v, army);
        }
        spoils
    }

    /// Take over conquered regions. Occupied land works at 70% and some of
    /// its people join the army; land that is `home` comes back whole.
    pub fn seize(&mut self, s: &Spoils, home: bool) {
        let k = if home { 1.0 } else { OCCUPIED };
        self.population += s.people * k;
        self.gdp += s.gdp * k;
        self.base_income += s.income * k;
        self.oil += s.oil * k;
        self.base_fuel += s.fuel * k;
        self.power += s.power * k;
        // buildings suffer in the fighting
        let whole = if home { 1.0 } else { 0.5 };
        self.factories += s.factories * whole;
        self.refineries += s.refineries * whole;
        self.plants += s.plants * whole;
        self.recruits += s.people * 1e6 * RECRUITED;
        self.manpower += s.people * 1e4;
    }

    /// In a country that is not invaded, volunteers join as long as less
    /// than 2% of the people serve.
    pub fn volunteers(&mut self, weeks: f32) {
        let room = (self.population * 20_000.0 - self.troops).max(0.0);
        self.troops += (self.population * 8.0 * weeks).min(room);
    }

    /// Strength in a fight against `enemy`.
    pub fn strength(&self, enemy: &Forces) -> Strength {
        let fuel = self.fuel_factor();
        let power = self.power_factor();
        let all = 1.0 + self.bonus(Effect::All);

        let infantry = self.troops / 1000.0 * (1.0 + self.bonus(Effect::Infantry));

        // enemy FPV drones hunt armour
        let jam = self.reduced(Effect::Jam);
        let armour_count = self.tanks + self.e_tanks;
        let hunted = (enemy.drones / (armour_count * 40.0 + 1.0)).min(1.0)
            * 0.55
            * jam
            * self.reduced(Effect::DroneArmour);
        let armour = (self.tanks * 0.1 * fuel + self.e_tanks * 0.11 * power)
            * (1.0 + self.bonus(Effect::Tank))
            * (1.0 - hunted);

        let air_power = self.aircraft * (1.0 + self.bonus(Effect::Air)) * fuel;
        let air = air_power * 0.12;

        let jammed = enemy.bonus(Effect::Jam).min(0.9) * self.reduced(Effect::JamResist);
        // each soldier can fly only so many: beyond that extra drones add little
        let crewed = self.drones.min(self.troops * 0.6);
        let usable = crewed + (self.drones - crewed) * 0.2;
        let drones =
            usable / 1000.0 * 3.0 * (1.0 + self.bonus(Effect::Drone)) * (1.0 - jammed) * power;

        // control of the sky: without aircraft the army fights much worse
        let theirs = enemy.aircraft * (1.0 + enemy.bonus(Effect::Air)) * enemy.fuel_factor();
        let sky = if air_power + theirs < 1.0 {
            1.0
        } else {
            let share = air_power / (air_power + theirs);
            let mut m = 0.7 + share * 0.6;
            // balanced skies give no bonus either way
            if (share - 0.5).abs() < 0.05 {
                m = 1.0;
            }
            if m < 1.0 {
                m = 1.0 - (1.0 - m) * self.reduced(Effect::AirShield);
            }
            m
        };
        let total = ((infantry + armour + drones) * sky + air) * all;
        Strength {
            infantry,
            armour,
            air,
            drones,
            sky,
            total,
        }
    }
}

/// Part of `supply` used by a demand: grows with the demand but never
/// reaches the whole supply.
fn share_of(supply: f32, demand: f32) -> f32 {
    if demand <= 0.0 || supply <= 0.0 {
        return 0.0;
    }
    let load = demand / supply;
    supply * load / (1.0 + load)
}

fn coverage(supply: f32, demand: f32) -> f32 {
    if demand <= supply {
        1.0
    } else {
        (supply / demand).clamp(0.6, 1.0)
    }
}

fn row(tag: &str) -> Option<&'static Row> {
    DATA.iter().find(|r| r.0 == tag)
}

/// Values for a country without a table entry, guessed from its area.
/// Real population, millions, of the countries without a full row in [`DATA`].
#[rustfmt::skip]
const PEOPLE: &[(&str, f32)] = &[
    ("AND", 0.08), ("ATG", 0.09), ("BDI", 13.2), ("BEN", 13.7), ("BFA", 23.3),
    ("BHR", 1.5), ("BHS", 0.41), ("BLZ", 0.41), ("BOL", 12.4), ("BRB", 0.28),
    ("BRN", 0.45), ("BTN", 0.79), ("BWA", 2.7), ("CAF", 5.7), ("CIV", 28.9),
    ("CMR", 28.6), ("COG", 6.1), ("COM", 0.85), ("CPV", 0.6), ("CRI", 5.2),
    ("DJI", 1.1), ("DMA", 0.07), ("DOM", 11.3), ("ECU", 18.2), ("ERI", 3.7),
    ("FJI", 0.93), ("FSM", 0.12), ("GAB", 2.4), ("GHA", 34.1), ("GIN", 14.2),
    ("GMB", 2.8), ("GNB", 2.2), ("GNQ", 1.7), ("GRD", 0.13), ("GTM", 17.6),
    ("GUY", 0.81), ("HND", 10.6), ("HTI", 11.7), ("JAM", 2.8), ("KIR", 0.13),
    ("KNA", 0.05), ("LBR", 5.4), ("LCA", 0.18), ("LIE", 0.04), ("LSO", 2.3),
    ("MCO", 0.04), ("MDG", 30.3), ("MDV", 0.52), ("MHL", 0.04), ("MLI", 23.3),
    ("MLT", 0.55), ("MOZ", 33.9), ("MRT", 4.9), ("MUS", 1.26), ("MWI", 20.9),
    ("NAM", 2.6), ("NER", 27.2), ("NIC", 7.0), ("NRU", 0.013), ("PAN", 4.5),
    ("PLW", 0.018), ("PNG", 10.3), ("PRY", 6.9), ("PSX", 5.4), ("RWA", 14.1),
    ("SAH", 0.6), ("SEN", 17.8), ("SLB", 0.74), ("SLE", 8.8), ("SLV", 6.3),
    ("SMR", 0.034), ("SOM", 18.1), ("STP", 0.23), ("SUR", 0.62), ("SWZ", 1.2),
    ("SYC", 0.12), ("TGO", 9.1), ("TLS", 1.36), ("TON", 0.11), ("TTO", 1.5),
    ("TUV", 0.011), ("URY", 3.4), ("VAT", 0.001), ("VCT", 0.1), ("VUT", 0.33),
    ("WSM", 0.22), ("ZMB", 20.6), ("ZWE", 16.3),
];

/// The row of a modern country: the real figures, or an estimate from its
/// size with the real population.
fn modern(tag: &str, area_km2: f32) -> Row {
    if let Some(r) = row(tag) {
        return *r;
    }
    let mut r = estimate(area_km2);
    if let Some(&(_, people)) = PEOPLE.iter().find(|p| p.0 == tag) {
        r.1 = people;
    }
    r
}

/// Of a country's people, this share is spread evenly over its regions and
/// the rest by area. Regions are small where people live close together, so
/// this puts most of them where they really are.
const EVENLY: f32 = 0.9;

/// What a region holds: its share of its country's people, economy and
/// resources. A country is the sum of its regions.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Worth {
    /// Millions.
    pub people: f32,
    /// GDP, $bn per year.
    pub wealth: f32,
    /// Oil, thousand barrels per day.
    pub oil: f32,
    /// Electricity, TWh per year.
    pub power: f32,
}

impl Worth {
    pub fn add(&mut self, w: Worth) {
        self.people += w.people;
        self.wealth += w.wealth;
        self.oil += w.oil;
        self.power += w.power;
    }

    /// Take `w` out of `self` and say which share of each it was.
    pub fn split_off(&mut self, w: Worth) -> Worth {
        let share = |all: &mut f32, part: f32| {
            let s = if *all > 0.0 {
                (part / *all).min(1.0)
            } else {
                0.0
            };
            *all = (*all - part).max(0.0);
            s
        };
        Worth {
            people: share(&mut self.people, w.people),
            wealth: share(&mut self.wealth, w.wealth),
            oil: share(&mut self.oil, w.oil),
            power: share(&mut self.power, w.power),
        }
    }
}

/// What actually changes hands when regions do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spoils {
    pub people: f32,
    pub gdp: f32,
    pub income: f32,
    pub factories: f32,
    pub oil: f32,
    pub fuel: f32,
    pub refineries: f32,
    pub power: f32,
    pub plants: f32,
}

/// The worth of every province.
pub fn province_worth(pack: &WorldPack) -> Vec<Worth> {
    // pieces cut from a region ("key~n") share what the region had
    let base = |key: &'_ str| key.split('~').next().unwrap_or(key).to_string();
    let mut regions: HashMap<String, f32> = HashMap::new();
    let mut count = vec![0u32; pack.countries.len()];
    let mut area = vec![0.0f32; pack.countries.len()];
    for p in &pack.provinces {
        if p.country == NO_COUNTRY {
            continue;
        }
        let c = p.country as usize;
        area[c] += p.area_km2;
        let r = regions.entry(base(&p.key)).or_insert_with(|| {
            count[c] += 1;
            0.0
        });
        *r += p.area_km2;
    }
    pack.provinces
        .iter()
        .map(|p| {
            if p.country == NO_COUNTRY {
                return Worth::default();
            }
            let c = p.country as usize;
            let region = regions[&base(&p.key)].max(0.001);
            let total = area[c].max(1.0);
            let share = (EVENLY / count[c].max(1) as f32 + (1.0 - EVENLY) * region / total)
                * (p.area_km2 / region);
            let r = modern(&pack.countries[c].tag, total);
            Worth {
                people: r.1 * share,
                wealth: r.2 * share,
                // wells lie in the empty lands, power stations near people
                oil: r.7 * p.area_km2 / total,
                power: r.8 * share,
            }
        })
        .collect()
}

fn estimate(area_km2: f32) -> Row {
    let pop = (area_km2 / 40_000.0).clamp(0.05, 30.0);
    let gdp = pop * 5.0;
    (
        "",
        pop,
        gdp,
        pop * 2.5 + 0.5,
        pop * 4.0,
        pop * 2.0,
        0.0,
        0.0,
        pop * 1.2,
    )
}

/// `(tag, population M, troops k, tanks, aircraft)` of the countries as they
/// were. Today's figures of the same land say nothing about the past: the
/// Netherlands with Indonesia would out-man Germany.
type Past = (&'static str, f32, f32, f32, f32);

#[rustfmt::skip]
const IN_1914: &[Past] = &[
    ("RUS", 170.0, 1400.0, 0.0, 250.0), ("DEU", 67.0, 850.0, 0.0, 230.0),
    ("FRA", 40.0, 800.0, 0.0, 160.0), ("GBR", 46.0, 400.0, 0.0, 110.0),
    ("AUH", 52.0, 450.0, 0.0, 80.0), ("ITA", 36.0, 300.0, 0.0, 60.0),
    ("TUR", 21.0, 250.0, 0.0, 10.0), ("JPN", 52.0, 300.0, 0.0, 20.0),
    ("USA", 99.0, 165.0, 0.0, 20.0), ("CHN", 430.0, 500.0, 0.0, 5.0),
    ("SRB", 4.5, 90.0, 0.0, 5.0), ("BEL", 7.6, 48.0, 0.0, 12.0),
    ("NLD", 6.2, 35.0, 0.0, 5.0), ("PRT", 6.0, 30.0, 0.0, 0.0),
    ("ESP", 20.0, 140.0, 0.0, 10.0), ("ROU", 7.5, 100.0, 0.0, 5.0),
    ("BGR", 4.8, 65.0, 0.0, 5.0), ("GRC", 4.8, 60.0, 0.0, 5.0),
    ("SWE", 5.7, 40.0, 0.0, 5.0), ("NOR", 2.4, 12.0, 0.0, 0.0),
    ("DNK", 2.9, 14.0, 0.0, 0.0), ("CHE", 3.9, 40.0, 0.0, 0.0),
    ("BRA", 25.0, 30.0, 0.0, 0.0), ("ARG", 7.9, 25.0, 0.0, 0.0),
    ("MEX", 15.0, 60.0, 0.0, 0.0), ("IRN", 11.0, 25.0, 0.0, 0.0),
];

#[rustfmt::skip]
const IN_1936: &[Past] = &[
    ("RUS", 168.0, 1500.0, 12000.0, 5000.0), ("DEU", 67.0, 800.0, 2000.0, 2600.0),
    ("FRA", 42.0, 600.0, 2500.0, 1500.0), ("GBR", 47.0, 380.0, 600.0, 1400.0),
    ("ITA", 43.0, 450.0, 900.0, 1500.0), ("JPN", 70.0, 600.0, 900.0, 1600.0),
    ("USA", 128.0, 330.0, 400.0, 1200.0), ("CHN", 480.0, 1500.0, 50.0, 200.0),
    ("POL", 34.0, 280.0, 600.0, 400.0), ("CZE", 15.0, 180.0, 350.0, 450.0),
    ("YUG", 15.0, 130.0, 100.0, 300.0), ("ROU", 19.0, 160.0, 100.0, 250.0),
    ("ESP", 25.0, 150.0, 60.0, 200.0), ("TUR", 17.0, 170.0, 80.0, 150.0),
    ("NLD", 8.5, 40.0, 40.0, 130.0), ("BEL", 8.3, 90.0, 150.0, 180.0),
    ("CHE", 4.2, 50.0, 20.0, 100.0), ("AUT", 6.7, 40.0, 40.0, 60.0),
    ("HUN", 9.0, 55.0, 60.0, 80.0), ("BGR", 6.2, 50.0, 20.0, 60.0),
    ("GRC", 7.0, 70.0, 30.0, 100.0), ("SWE", 6.3, 40.0, 50.0, 150.0),
    ("FIN", 3.6, 35.0, 40.0, 100.0), ("NOR", 2.9, 15.0, 0.0, 50.0),
    ("DNK", 3.7, 15.0, 10.0, 40.0), ("PRT", 7.5, 40.0, 10.0, 60.0),
    ("LTU", 2.5, 22.0, 30.0, 60.0), ("LVA", 2.0, 20.0, 20.0, 50.0),
    ("EST", 1.1, 15.0, 15.0, 40.0), ("IRL", 3.0, 7.0, 0.0, 10.0),
    ("BRA", 40.0, 80.0, 30.0, 100.0), ("ARG", 13.0, 50.0, 30.0, 100.0),
    ("MEX", 19.0, 60.0, 0.0, 40.0), ("IRN", 14.0, 100.0, 50.0, 100.0),
];

#[rustfmt::skip]
const IN_1989: &[Past] = &[
    ("RUS", 287.0, 4200.0, 53000.0, 11000.0), ("USA", 247.0, 2100.0, 15500.0, 13000.0),
    ("CHN", 1120.0, 3000.0, 9000.0, 5000.0), ("IND", 840.0, 1260.0, 3200.0, 1300.0),
    ("DEU", 79.0, 670.0, 7000.0, 1500.0), ("FRA", 56.0, 460.0, 1300.0, 1200.0),
    ("GBR", 57.0, 310.0, 1300.0, 1100.0), ("ITA", 57.0, 390.0, 1700.0, 700.0),
    ("TUR", 55.0, 650.0, 3700.0, 700.0), ("PRK", 20.0, 1000.0, 3500.0, 750.0),
    ("KOR", 42.0, 650.0, 1500.0, 700.0), ("VNM", 65.0, 1000.0, 1600.0, 300.0),
    ("IRQ", 17.0, 900.0, 5500.0, 600.0), ("IRN", 54.0, 600.0, 800.0, 200.0),
    ("PAK", 108.0, 520.0, 1700.0, 500.0), ("JPN", 123.0, 247.0, 1200.0, 900.0),
    ("ISR", 4.5, 175.0, 3800.0, 700.0), ("EGY", 55.0, 450.0, 2400.0, 500.0),
    ("SYR", 12.0, 400.0, 4000.0, 600.0), ("POL", 38.0, 350.0, 3000.0, 500.0),
    ("CZE", 15.6, 200.0, 3200.0, 400.0), ("YUG", 23.7, 180.0, 1600.0, 450.0),
    ("ROU", 23.0, 170.0, 1500.0, 350.0), ("ESP", 39.0, 270.0, 800.0, 400.0),
    ("GRC", 10.0, 200.0, 1900.0, 500.0), ("NLD", 14.8, 100.0, 900.0, 200.0),
    ("BEL", 9.9, 90.0, 330.0, 180.0),
];

/// The era's table, and how many people a country outside it had for every
/// one living there today.
fn past(year: u32) -> Option<(&'static [Past], f32)> {
    match year {
        0..=1925 => Some((IN_1914, 0.15)),
        1926..=1950 => Some((IN_1936, 0.2)),
        1951..=2005 => Some((IN_1989, 0.6)),
        _ => None,
    }
}

/// What the era allows: `(troops, tanks, aircraft, drones, gdp, power, oil)`.
fn era(year: u32) -> [f32; 7] {
    match year {
        0..=1925 => [2.6, 0.01, 0.02, 0.0, 0.10, 0.02, 0.15],
        1926..=1950 => [3.0, 0.8, 0.9, 0.0, 0.18, 0.08, 0.35],
        1951..=2005 => [1.8, 2.4, 1.6, 0.0, 0.45, 0.55, 0.9],
        _ => [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0],
    }
}

/// Starting forces of every country on the map. A country gets the resources
/// of the modern land it holds, so empires and editor countries work too.
pub fn starting_forces(pack: &WorldPack, state: &MapState, year: u32) -> Vec<Forces> {
    let n = state.countries.len();
    // share of each modern country's area held by each current owner
    let mut modern_area = vec![0.0f32; pack.countries.len()];
    for p in &pack.provinces {
        if p.country != NO_COUNTRY {
            modern_area[p.country as usize] += p.area_km2;
        }
    }
    let mut acc = vec![[0.0f32; 8]; n];
    let worth = province_worth(pack);
    for ((p, &owner), w) in pack.provinces.iter().zip(&state.owners).zip(&worth) {
        if owner == NO_COUNTRY || p.country == NO_COUNTRY {
            continue;
        }
        let m = p.country as usize;
        let total = modern_area[m].max(1.0);
        let r = modern(&pack.countries[m].tag, total);
        let share = p.area_km2 / total;
        // colonies give an empire only a fraction of their strength
        let colony = state.countries[owner as usize].tag != pack.countries[m].tag && year < 1960;
        let k = share * if colony { 0.25 } else { 1.0 };
        // people, money and resources are the region's own; the army is
        // spread over the country by area
        let colonial = if colony { 0.25 } else { 1.0 };
        let a = &mut acc[owner as usize];
        a[0] += w.people * colonial;
        a[1] += w.wealth * colonial;
        for (a, x) in a[2..6].iter_mut().zip([r.3, r.4, r.5, r.6]) {
            *a += x * k;
        }
        a[6] += w.oil * colonial;
        a[7] += w.power * colonial;
    }
    let e = era(year);
    acc.into_iter()
        .enumerate()
        .map(|(i, [pop, gdp, troops, tanks, air, drones, oil, power])| {
            let mut pop = pop;
            let mut troops = (troops * 1000.0 * e[0]).max(0.0);
            let mut tanks = tanks * e[1];
            let mut air = air * e[2];
            // a country wiped off this map gets nothing from the table
            if let Some((table, people)) = past(year).filter(|_| pop > 0.0) {
                let tag = state.countries[i].tag.as_str();
                if let Some(&(_, p, t, armour, planes)) = table.iter().find(|r| r.0 == tag) {
                    (pop, troops, tanks, air) = (p, t * 1000.0, armour, planes);
                } else {
                    pop *= people;
                    // at most 0.6% of the people in a peacetime army
                    let most = pop * 6_000.0 + 500.0;
                    let k = (most / troops.max(1.0)).min(1.0);
                    (troops, tanks, air) = (troops * k, tanks * k, air * k);
                }
            }
            let mut f = Forces {
                troops,
                tanks: tanks.round(),
                aircraft: air.round(),
                drones: (drones * e[3]).round(),
                population: pop,
                gdp: gdp * e[4],
                oil: oil * e[6] * 0.35,
                power: power * e[5] * 0.12,
                manpower: pop * 3e4,
                initial_troops: troops,
                ..Forces::default()
            };
            f.money = f.gdp * 0.0025 + 0.3;
            starting_research(&mut f, year);
            f.balance();
            f
        })
        .collect()
}

/// What a country already knows when the game starts.
fn starting_research(f: &mut Forces, year: u32) {
    let rich = f.gdp > 3000.0;
    let developed = f.gdp > 400.0;
    let mut known: Vec<Tech> = Vec::new();
    if developed || year < 1950 && f.gdp > 60.0 {
        known.extend([Tech::Rifles, Tech::Universities]);
    }
    if year >= 2000 {
        if f.drones > 0.0 {
            known.push(Tech::Fpv);
        }
        if developed {
            known.extend([Tech::BodyArmour, Tech::JetEngines, Tech::Logistics]);
        }
        if rich {
            known.extend([
                Tech::BetterTanks,
                Tech::AirDefence,
                Tech::FieldMedicine,
                Tech::CloseSupport,
                Tech::ArmsIndustry,
            ]);
        }
    }
    for t in known {
        if year >= t.info().year {
            f.grant(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn army(troops: f32, tanks: f32, aircraft: f32) -> Forces {
        Forces {
            troops,
            tanks,
            aircraft,
            gdp: 1000.0,
            oil: 5000.0,
            power: 100.0,
            fuel: 1e6,
            population: 50.0,
            ..Forces::default()
        }
    }

    #[test]
    fn no_air_force_is_a_heavy_penalty() {
        let with = army(100_000.0, 500.0, 300.0);
        let without = army(100_000.0, 500.0, 0.0);
        let a = with.strength(&without);
        let b = without.strength(&with);
        assert!(a.sky > 1.25 && b.sky < 0.75, "{a:?} {b:?}");
        assert!(a.total > b.total * 1.8);
    }

    #[test]
    fn too_many_tanks_for_the_fuel_fight_worse_but_still_fight() {
        let mut f = army(10_000.0, 1000.0, 0.0);
        let fed = f.strength(&Forces::default()).armour;
        f.oil = 0.0;
        f.gdp = 1.0;
        f.fuel = 0.0;
        let starved = f.strength(&Forces::default()).armour;
        assert!(starved < fed && starved >= fed * 0.59);
    }

    #[test]
    fn stores_only_grow_and_a_bigger_army_slows_them() {
        let mut small = army(50_000.0, 100.0, 20.0);
        let mut big = army(2_000_000.0, 20_000.0, 5_000.0);
        for war in [false, true] {
            let (a, b) = (small.flows(war), big.flows(war));
            assert!(a.income > a.upkeep && b.income > b.upkeep);
            assert!(a.fuel_in > a.fuel_out && b.fuel_in > b.fuel_out);
            assert!(a.income - a.upkeep > b.income - b.upkeep);
        }
        assert_eq!(big.flows(false).fuel_out, 0.0, "no fuel is burnt in peace");
        assert!(big.flows(true).fuel_out > 0.0);
        for f in [&mut small, &mut big] {
            let before = (f.money, f.fuel, f.energy, f.troops);
            f.step(50.0, true);
            assert!(f.money >= before.0 && f.fuel >= before.1 && f.energy >= before.2);
            assert_eq!(f.troops, before.3);
        }
    }

    #[test]
    fn drones_matter() {
        let without = army(800_000.0, 1000.0, 200.0);
        let mut with = without.clone();
        with.drones = 400_000.0;
        let enemy = army(1_200_000.0, 5000.0, 2000.0);
        let a = without.strength(&enemy).total;
        let b = with.strength(&enemy).total;
        assert!(b > a * 1.7, "{a} {b}");
        // and they hurt the enemy's tanks
        assert!(enemy.strength(&with).armour < enemy.strength(&without).armour * 0.7);
    }

    #[test]
    fn the_population_limits_the_army() {
        let mut ukraine = army(900_000.0, 1900.0, 320.0);
        ukraine.population = 37.0;
        ukraine.initial_troops = ukraine.troops;
        ukraine.manpower = 1e9;
        ukraine.money = 1e9;
        while ukraine.buy(Unit::Troops) {}
        assert!(ukraine.troops <= 2_960_000.0, "{}", ukraine.troops);
        while ukraine.buy(Unit::Tanks) {}
        assert!(ukraine.tanks <= 30_000.0);
    }

    #[test]
    fn a_tiny_economy_cannot_field_a_huge_army() {
        let mut lux = Forces {
            gdp: 90.0,
            population: 0.67,
            money: 0.7,
            manpower: 20_000.0,
            ..Forces::default()
        };
        while lux.buy(Unit::Tanks) {}
        assert!(lux.tanks <= 100.0);
        while lux.buy(Unit::Troops) {}
        assert!(lux.troops <= 20_000.0);
    }

    #[test]
    fn electric_tanks_need_research_and_no_fuel() {
        let mut f = army(0.0, 0.0, 0.0);
        f.money = 100.0;
        assert!(!f.buy(Unit::ElectricTanks));
        f.grant(Tech::ElectricTank);
        assert!(f.buy(Unit::ElectricTanks));
        f.fuel = 0.0;
        f.oil = 0.0;
        assert!(f.strength(&Forces::default()).armour > 0.0);
        assert!(f.flows(true).power_need > 0.0);
    }

    #[test]
    fn research_completes() {
        let mut f = army(0.0, 0.0, 0.0);
        assert!(!f.can_research(Tech::DroneSwarm, 2026));
        assert!(f.start_research(Tech::Fpv, 2026));
        assert!(f.start_research(Tech::Rifles, 2026));
        assert!(!f.start_research(Tech::Logistics, 2026), "only two slots");
        assert_eq!(f.step(100.0, false), vec![Tech::Fpv, Tech::Rifles]);
        assert!(f.has(Tech::Fpv));
        assert!(f.can_research(Tech::DroneSwarm, 2026));
    }

    #[test]
    fn a_starting_army_is_always_affordable() {
        let mut poor = army(1_200_000.0, 4000.0, 900.0);
        poor.gdp = 20.0;
        poor.oil = 0.0;
        poor.power = 1.0;
        poor.drones = 50_000.0;
        poor.balance();
        for war in [false, true] {
            let x = poor.flows(war);
            assert!(x.income >= x.upkeep, "{x:?}");
            assert!(x.fuel_in >= x.fuel_out, "{x:?}");
            assert!(x.power_have >= x.power_need, "{x:?}");
        }
    }

    #[test]
    fn buildings_raise_production() {
        let mut f = army(0.0, 0.0, 0.0);
        f.money = 100.0;
        let before = f.flows(false);
        for b in BUILDINGS {
            assert!(f.build(b));
        }
        let after = f.flows(false);
        assert!(after.income > before.income);
        assert!(after.fuel_in > before.fuel_in);
        assert!(after.power_have > before.power_have);
    }

    #[test]
    fn table_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for r in DATA {
            assert!(seen.insert(r.0), "{} twice", r.0);
        }
    }
}
