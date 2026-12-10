//! Armies, the economy behind them and research.
//!
//! Starting numbers are rounded public estimates for the mid-2020s (active
//! troops, tanks, military aircraft, oil output, electricity generation).
//! Historical scenarios scale them down to the era. They are game values, not
//! reference data.

use serde::{Deserialize, Serialize};

use crate::pack::{WorldPack, NO_COUNTRY};
use crate::state::MapState;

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
}

pub const TECHS: [Tech; 15] = [
    Tech::Fpv,
    Tech::BetterTanks,
    Tech::AirDefence,
    Tech::Logistics,
    Tech::ArmsIndustry,
    Tech::FieldMedicine,
    Tech::Fortifications,
    Tech::Nuclear,
    Tech::SyntheticFuel,
    Tech::DroneSwarm,
    Tech::ElectronicWarfare,
    Tech::ElectricTank,
    Tech::ActiveProtection,
    Tech::StealthJets,
    Tech::Satellites,
];

impl Tech {
    fn bit(self) -> u32 {
        1 << self as u32
    }

    /// Research points needed.
    pub fn cost(self) -> f32 {
        match self {
            Tech::Fpv => 60.0,
            Tech::DroneSwarm => 180.0,
            Tech::BetterTanks => 90.0,
            Tech::ElectricTank => 200.0,
            Tech::ActiveProtection => 150.0,
            Tech::StealthJets => 260.0,
            Tech::AirDefence => 100.0,
            Tech::ElectronicWarfare => 120.0,
            Tech::Nuclear => 220.0,
            Tech::SyntheticFuel => 140.0,
            Tech::FieldMedicine => 70.0,
            Tech::Logistics => 100.0,
            Tech::ArmsIndustry => 130.0,
            Tech::Satellites => 240.0,
            Tech::Fortifications => 80.0,
        }
    }

    pub fn requires(self) -> Option<Tech> {
        match self {
            Tech::DroneSwarm | Tech::ElectronicWarfare => Some(Tech::Fpv),
            Tech::ElectricTank | Tech::ActiveProtection => Some(Tech::BetterTanks),
            Tech::StealthJets => Some(Tech::AirDefence),
            Tech::Satellites => Some(Tech::Logistics),
            _ => None,
        }
    }

    /// Earliest year the research can be started.
    pub fn year(self) -> u32 {
        match self {
            Tech::Fpv | Tech::DroneSwarm | Tech::ElectronicWarfare => 2000,
            Tech::ElectricTank => 2000,
            Tech::ActiveProtection | Tech::StealthJets => 1980,
            Tech::Satellites | Tech::Nuclear => 1945,
            Tech::AirDefence => 1930,
            _ => 1900,
        }
    }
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
    pub techs: u32,
    pub researching: Option<Tech>,
    pub research_points: f32,
    /// Troops at the start (used to detect collapse).
    pub initial_troops: f32,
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

    /// Electricity: supply against demand.
    fn power_flow(&self) -> (f32, f32) {
        let have = self.power * if self.has(Tech::Nuclear) { 1.4 } else { 1.0 };
        // FPV drones only need their batteries charged
        let need = self.e_tanks * 0.12 + self.drones / 1000.0 * 0.05;
        (have, need)
    }

    pub fn flows(&self, at_war: bool) -> Flows {
        let tempo: f32 = if at_war { 1.0 } else { 0.3 };
        let logistics = if self.has(Tech::Logistics) { 0.8 } else { 1.0 };
        let income = self.gdp * 0.022 / 52.0 * if at_war { 1.5 } else { 1.0 };
        let upkeep = (self.troops / 10_000.0 * 0.0035
            + (self.tanks + self.e_tanks) / 50.0 * 0.002
            + self.aircraft / 10.0 * 0.006)
            * tempo.max(0.6);
        // imports cover what the economy can afford
        let synth = if self.has(Tech::SyntheticFuel) {
            self.gdp * 0.05 + 20.0
        } else {
            0.0
        };
        let fuel_in = self.oil + self.gdp * 0.09 + 3.0 + synth;
        let fuel_out = (self.tanks * 0.05 + self.aircraft * 0.35 + self.troops / 1000.0 * 0.04)
            * tempo
            * logistics;
        let (power_have, power_need) = self.power_flow();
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
        500.0 + (self.oil + self.gdp * 0.09) * 20.0
    }

    /// Share of fuel demand that can be met, 0..1.
    pub fn fuel_factor(&self) -> f32 {
        let f = self.flows(true);
        if self.fuel > f.fuel_out || f.fuel_out <= 0.0 {
            1.0
        } else {
            ((f.fuel_in + self.fuel) / f.fuel_out).clamp(0.1, 1.0)
        }
    }

    /// Share of electricity demand that can be met, 0..1.
    pub fn power_factor(&self) -> f32 {
        let (have, need) = self.power_flow();
        if need <= have {
            1.0
        } else {
            (have / need).clamp(0.1, 1.0)
        }
    }

    /// Research points per week.
    pub fn research_rate(&self) -> f32 {
        1.0 + self.gdp.max(0.0).sqrt() / 9.0
    }

    /// Can `t` be started now?
    pub fn can_research(&self, t: Tech, year: u32) -> bool {
        !self.has(t) && year >= t.year() && t.requires().map(|r| self.has(r)).unwrap_or(true)
    }

    pub fn price(&self, u: Unit) -> f32 {
        u.base_price()
            * if self.has(Tech::ArmsIndustry) {
                0.75
            } else {
                1.0
            }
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

    /// Buy one batch. False if money, people or research are lacking.
    pub fn buy(&mut self, u: Unit) -> bool {
        let price = self.price(u);
        if self.money < price || u.requires().map(|t| !self.has(t)).unwrap_or(false) {
            return false;
        }
        match u {
            Unit::Troops => {
                if self.manpower < u.batch() {
                    return false;
                }
                self.manpower -= u.batch();
                self.troops += u.batch();
            }
            Unit::Tanks => self.tanks += u.batch(),
            Unit::ElectricTanks => self.e_tanks += u.batch(),
            Unit::Aircraft => self.aircraft += u.batch(),
            Unit::Drones => self.drones += u.batch(),
        }
        self.money -= price;
        true
    }

    /// Advance the economy by `weeks`.
    pub fn step(&mut self, weeks: f32, at_war: bool) {
        let f = self.flows(at_war);
        self.money += (f.income - f.upkeep) * weeks;
        if self.money < 0.0 {
            // unpaid soldiers go home
            self.money = 0.0;
            self.troops *= 1.0 - (0.01 * weeks).min(0.5);
        }
        self.money = self.money.min(self.gdp * 0.02 + 3.0);
        self.fuel = (self.fuel + (f.fuel_in - f.fuel_out) * weeks).clamp(0.0, self.max_fuel());
        self.manpower = (self.manpower + self.population * 40.0 * weeks).min(self.population * 3e4);
        if let Some(t) = self.researching {
            self.research_points += self.research_rate() * weeks;
            if self.research_points >= t.cost() {
                self.grant(t);
                self.researching = None;
                self.research_points = 0.0;
            }
        }
    }

    /// Lose a share of the army in combat.
    pub fn bleed(&mut self, share: f32) {
        let share = share.clamp(0.0, 0.5);
        let medicine = if self.has(Tech::FieldMedicine) {
            0.7
        } else {
            1.0
        };
        let aps = if self.has(Tech::ActiveProtection) {
            0.6
        } else {
            1.0
        };
        self.troops *= 1.0 - share * medicine;
        self.tanks *= 1.0 - share * 1.3 * aps;
        self.e_tanks *= 1.0 - share * 1.1 * aps;
        self.aircraft *= 1.0 - share * 0.6;
        // drones are ammunition: they are used up fast
        self.drones *= 1.0 - (share * 3.0).min(0.8);
    }

    /// Strength in a fight against `enemy`.
    pub fn strength(&self, enemy: &Forces) -> Strength {
        let fuel = self.fuel_factor();
        let power = self.power_factor();
        let sat = if self.has(Tech::Satellites) {
            1.15
        } else {
            1.0
        };

        let infantry = self.troops / 1000.0;

        // enemy FPV drones hunt armour
        let jam = if self.has(Tech::ElectronicWarfare) {
            0.5
        } else {
            1.0
        };
        let aps = if self.has(Tech::ActiveProtection) {
            0.5
        } else {
            1.0
        };
        let armour_count = self.tanks + self.e_tanks;
        let hunted = (enemy.drones / (armour_count * 60.0 + 1.0)).min(1.0) * 0.55 * jam * aps;
        let tank_tech = if self.has(Tech::BetterTanks) {
            1.35
        } else {
            1.0
        };
        let armour =
            (self.tanks * 0.12 * fuel + self.e_tanks * 0.13 * power) * tank_tech * (1.0 - hunted);

        let air_tech = if self.has(Tech::StealthJets) {
            1.45
        } else {
            1.0
        };
        let air_power = self.aircraft * air_tech * fuel;
        let air = air_power * 0.3;

        let swarm = if self.has(Tech::DroneSwarm) { 1.5 } else { 1.0 };
        let enemy_jam = if enemy.has(Tech::ElectronicWarfare) {
            0.6
        } else {
            1.0
        };
        let drones = self.drones / 1000.0 * 1.6 * swarm * enemy_jam * power;

        // control of the sky: without aircraft the army fights at half strength
        let theirs = enemy.aircraft
            * if enemy.has(Tech::StealthJets) {
                1.45
            } else {
                1.0
            }
            * enemy.fuel_factor();
        let sky = if air_power + theirs < 1.0 {
            1.0
        } else {
            let share = air_power / (air_power + theirs);
            let mut m = 0.5 + share * 0.9;
            // balanced skies give no bonus either way
            if (share - 0.5).abs() < 0.05 {
                m = 1.0;
            }
            if m < 1.0 && self.has(Tech::AirDefence) {
                m = 1.0 - (1.0 - m) * 0.5;
            }
            m
        };
        let total = ((infantry + armour + drones) * sky + air) * sat;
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

fn row(tag: &str) -> Option<&'static Row> {
    DATA.iter().find(|r| r.0 == tag)
}

/// Values for a country without a table entry, guessed from its area.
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
    for (p, &owner) in pack.provinces.iter().zip(&state.owners) {
        if owner == NO_COUNTRY || p.country == NO_COUNTRY {
            continue;
        }
        let m = p.country as usize;
        let total = modern_area[m].max(1.0);
        let r = row(&pack.countries[m].tag)
            .copied()
            .unwrap_or_else(|| estimate(total));
        let share = p.area_km2 / total;
        // colonies give an empire only a fraction of their strength
        let colony = state.countries[owner as usize].tag != pack.countries[m].tag && year < 1960;
        let k = share * if colony { 0.25 } else { 1.0 };
        let v = [r.1, r.2, r.3, r.4, r.5, r.6, r.7, r.8];
        for (a, x) in acc[owner as usize].iter_mut().zip(v) {
            *a += x * k;
        }
    }
    let e = era(year);
    acc.into_iter()
        .map(|[pop, gdp, troops, tanks, air, drones, oil, power]| {
            let troops = (troops * 1000.0 * e[0]).max(0.0);
            let mut f = Forces {
                troops,
                tanks: (tanks * e[1]).round(),
                aircraft: (air * e[2]).round(),
                drones: (drones * e[3]).round(),
                population: pop,
                gdp: gdp * e[4],
                oil: oil * e[6] * 0.35,
                power: power * e[5] * 0.12,
                manpower: pop * 1.2e4,
                initial_troops: troops,
                ..Forces::default()
            };
            f.money = f.gdp * 0.0025 + 0.3;
            f.fuel = f.max_fuel() * 0.7;
            if year >= 2000 {
                if f.drones > 0.0 {
                    f.grant(Tech::Fpv);
                }
                if f.gdp > 3000.0 {
                    for t in [Tech::BetterTanks, Tech::AirDefence, Tech::Logistics] {
                        f.grant(t);
                    }
                }
            }
            f
        })
        .collect()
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
        assert!(a.sky > 1.3 && b.sky < 0.55, "{a:?} {b:?}");
        assert!(a.total > b.total * 2.5);
    }

    #[test]
    fn tanks_without_fuel_are_weak() {
        let mut dry = army(10_000.0, 1000.0, 0.0);
        let fed = dry.strength(&Forces::default()).armour;
        dry.oil = 0.0;
        dry.gdp = 1.0;
        dry.fuel = 0.0;
        assert!(dry.strength(&Forces::default()).armour < fed * 0.5);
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
        assert_eq!(f.flows(true).power_need, 6.0);
    }

    #[test]
    fn research_completes() {
        let mut f = army(0.0, 0.0, 0.0);
        assert!(!f.can_research(Tech::DroneSwarm, 2026));
        f.researching = Some(Tech::Fpv);
        f.step(100.0, false);
        assert!(f.has(Tech::Fpv));
        assert!(f.can_research(Tech::DroneSwarm, 2026));
    }

    #[test]
    fn table_has_no_duplicates() {
        let mut seen = std::collections::HashSet::new();
        for r in DATA {
            assert!(seen.insert(r.0), "{} twice", r.0);
        }
    }
}
