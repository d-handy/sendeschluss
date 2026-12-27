//! The values that stay the same during a match.

use crate::buildings::BuildingRules;
use crate::flimmer::FlimmerRules;
use crate::units::UnitRules;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    pub units: UnitRules,
    pub buildings: BuildingRules,
    pub flimmer: FlimmerRules,
}

/// The rules in `assets/rules`.
#[cfg(test)]
pub(crate) fn rules_of_the_game() -> Rules {
    Rules {
        units: UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap(),
        buildings: BuildingRules::from_ron(include_str!("../../../assets/rules/buildings.ron"))
            .unwrap(),
        flimmer: FlimmerRules::from_ron(include_str!("../../../assets/rules/flimmer.ron")).unwrap(),
    }
}
