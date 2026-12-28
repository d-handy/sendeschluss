//! Unit types, their weapons and the RON format of their values.

use std::num::NonZeroU16;

use fixed::types::I32F32;
use ron::error::SpannedError;
use serde::Deserialize;

use crate::buildings::BuildingKind;
use crate::price::Price;
use crate::simulation::STEPS_PER_SECOND;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum UnitKind {
    Hamster,
    Wehrpflichtiger,
    Raketentrupp,
    Spitzmaus,
    Vielfrass,
}

impl UnitKind {
    pub fn is_vehicle(self) -> bool {
        match self {
            Self::Hamster | Self::Spitzmaus | Self::Vielfrass => true,
            Self::Wehrpflichtiger | Self::Raketentrupp => false,
        }
    }

    /// The building that a side needs to get this unit.
    pub fn trained_in(self) -> BuildingKind {
        if self.is_vehicle() {
            BuildingKind::Instandsetzungswerk
        } else {
            BuildingKind::Kaserne
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
pub enum Side {
    Blue,
    Red,
}

/// Decides how much damage each kind of weapon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum Armour {
    Infantry,
    Light,
    Heavy,
    Building,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
pub enum WeaponKind {
    Rifle,
    MachineGun,
    Rocket,
    Laser,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weapon {
    pub kind: WeaponKind,
    /// Damage of one shot before the armour reduces it.
    damage: NonZeroU16,
    pub(crate) reload_steps: NonZeroU16,
    pub(crate) range_metres: NonZeroU16,
    /// `None` if the weapon has no turret.
    turret_degrees_per_second: Option<NonZeroU16>,
}

impl Weapon {
    /// Largest turn of the turret in one step, in the unit of [`Angle`](crate::angle::Angle).
    pub(crate) fn turret_turn_per_step(&self) -> Option<i32> {
        let degrees = i64::from(self.turret_degrees_per_second?.get());
        // At most 596,000, so it fits.
        Some((degrees * 0x1_0000 / (360 * i64::from(STEPS_PER_SECOND))) as i32)
    }
}

/// Share of the damage that gets through each type of armour.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct DamagePercent {
    infantry: u16,
    light: u16,
    heavy: u16,
    building: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct DamageTable {
    rifle: DamagePercent,
    machine_gun: DamagePercent,
    rocket: DamagePercent,
    laser: DamagePercent,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitValues {
    price: Price,
    speed_cells_per_minute: NonZeroU16,
    health: NonZeroU16,
    armour: Armour,
    weapon: Option<Weapon>,
}

impl UnitValues {
    pub fn price(&self) -> Price {
        self.price
    }

    pub fn speed_cells_per_step(&self) -> I32F32 {
        I32F32::from(self.speed_cells_per_minute.get()) / I32F32::from_num(60 * STEPS_PER_SECOND)
    }

    /// Health of an undamaged unit.
    pub fn health(&self) -> u32 {
        self.health.get().into()
    }

    pub fn armour(&self) -> Armour {
        self.armour
    }

    pub fn weapon(&self) -> Option<&Weapon> {
        self.weapon.as_ref()
    }
}

/// The values of every unit type and the damage table. One field per type, so a file that lacks a type does not load.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRules {
    hamster: UnitValues,
    wehrpflichtiger: UnitValues,
    raketentrupp: UnitValues,
    spitzmaus: UnitValues,
    vielfrass: UnitValues,
    damage_percent: DamageTable,
    /// Share of the damage that gets through to units in woods.
    cover_percent: u16,
}

impl UnitRules {
    /// Parses the text of a unit file.
    ///
    /// # Errors
    ///
    /// Returns the position of the mistake if the text is not valid RON, a type is missing or unknown, or a value is 0
    /// that must not be.
    pub fn from_ron(text: &str) -> Result<Self, SpannedError> {
        ron::from_str(text)
    }

    pub fn values(&self, kind: UnitKind) -> &UnitValues {
        match kind {
            UnitKind::Hamster => &self.hamster,
            UnitKind::Wehrpflichtiger => &self.wehrpflichtiger,
            UnitKind::Raketentrupp => &self.raketentrupp,
            UnitKind::Spitzmaus => &self.spitzmaus,
            UnitKind::Vielfrass => &self.vielfrass,
        }
    }

    /// Damage of one shot against this armour, in the open or in the cover of woods. Fractions are lost.
    pub fn damage(&self, weapon: &Weapon, armour: Armour, is_covered: bool) -> u32 {
        let percent = match weapon.kind {
            WeaponKind::Rifle => &self.damage_percent.rifle,
            WeaponKind::MachineGun => &self.damage_percent.machine_gun,
            WeaponKind::Rocket => &self.damage_percent.rocket,
            WeaponKind::Laser => &self.damage_percent.laser,
        };
        let percent = match armour {
            Armour::Infantry => percent.infantry,
            Armour::Light => percent.light,
            Armour::Heavy => percent.heavy,
            Armour::Building => percent.building,
        };
        let damage = u32::from(weapon.damage.get()) * u32::from(percent) / 100;
        if is_covered {
            damage * u32::from(self.cover_percent) / 100
        } else {
            damage
        }
    }
}

/// Rules with these speeds in cells per minute, in the order of [`UnitKind`]. The other values are the same for all.
#[cfg(test)]
pub(crate) fn rules_text(speeds: [u16; 5]) -> String {
    let [hamster, wehrpflichtiger, raketentrupp, spitzmaus, vielfrass] = speeds.map(|speed| {
        format!(
            "(price: (cost: 1, seconds: 1), speed_cells_per_minute: {speed}, health: 100, armour: Light, weapon: None)"
        )
    });
    format!(
        "(
    hamster: {hamster},
    wehrpflichtiger: {wehrpflichtiger},
    raketentrupp: {raketentrupp},
    spitzmaus: {spitzmaus},
    vielfrass: {vielfrass},
    damage_percent: (
        rifle: (infantry: 1, light: 2, heavy: 3, building: 4),
        machine_gun: (infantry: 5, light: 6, heavy: 7, building: 8),
        rocket: (infantry: 9, light: 10, heavy: 11, building: 12),
        laser: (infantry: 13, light: 14, heavy: 15, building: 116),
    ),
    cover_percent: 40,
)"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_the_speed_of_every_type() {
        let rules = UnitRules::from_ron(&rules_text([1, 2, 3, 180, 5])).unwrap();

        for (kind, cells_per_minute) in [
            (UnitKind::Hamster, 1),
            (UnitKind::Wehrpflichtiger, 2),
            (UnitKind::Raketentrupp, 3),
            (UnitKind::Spitzmaus, 180),
            (UnitKind::Vielfrass, 5),
        ] {
            let per_minute = rules.values(kind).speed_cells_per_step() * I32F32::from_num(1200);
            let error = (per_minute - I32F32::from_num(cells_per_minute)).abs();
            assert!(error < I32F32::lit("0.00001"), "{kind:?}: {per_minute}");
        }
    }

    #[test]
    fn reads_every_entry_of_the_damage_table() {
        use Armour::{Building, Heavy, Infantry, Light};

        let rules = UnitRules::from_ron(&rules_text([1; 5])).unwrap();
        let damage_with = |kind, damage, is_covered| {
            let weapon = Weapon {
                kind,
                damage: NonZeroU16::new(damage).unwrap(),
                reload_steps: NonZeroU16::MIN,
                range_metres: NonZeroU16::MIN,
                turret_degrees_per_second: None,
            };
            [Infantry, Light, Heavy, Building]
                .map(|armour| rules.damage(&weapon, armour, is_covered))
        };
        let damage = |kind, damage| damage_with(kind, damage, false);

        assert_eq!(damage(WeaponKind::Rifle, 100), [1, 2, 3, 4]);
        assert_eq!(damage(WeaponKind::MachineGun, 100), [5, 6, 7, 8]);
        assert_eq!(damage(WeaponKind::Rocket, 100), [9, 10, 11, 12]);
        assert_eq!(damage(WeaponKind::Laser, 100), [13, 14, 15, 116]);
        // 1.95, 2.1, 2.25 and 17.4 are rounded down.
        assert_eq!(damage(WeaponKind::Laser, 15), [1, 2, 2, 17]);
        // 40 % of the values above: 5.2, 5.6, 6 and 46.4
        assert_eq!(damage_with(WeaponKind::Laser, 100, true), [5, 5, 6, 46]);
    }

    #[test]
    fn rejects_missing_types_unknown_types_and_zeros() {
        let text = rules_text([1, 1, 1, 180, 1]);
        let spitzmaus = text
            .lines()
            .find(|line| line.contains("spitzmaus"))
            .unwrap();

        for (replacement, expected) in [
            (String::new(), "spitzmaus"),
            (spitzmaus.replace("180", "0"), "zero"),
            (spitzmaus.replace("cost: 1", "cost: 0"), "zero"),
            (spitzmaus.replace("health: 100", "health: 0"), "zero"),
            (
                format!(
                    "{spitzmaus}\n{}",
                    spitzmaus.replace("spitzmaus", "maulwurf")
                ),
                "maulwurf",
            ),
        ] {
            let error = UnitRules::from_ron(&text.replace(spitzmaus, &replacement)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }
}
