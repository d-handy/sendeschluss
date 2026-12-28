//! All texts that the player sees. They come from a language file in `assets/texts`.

use bevy::prelude::*;
use ron::error::SpannedError;
use serde::Deserialize;
use sim::buildings::BuildingKind;
use sim::units::UnitKind;

use crate::battle::Product;

#[derive(Resource, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texts {
    pub window_title: String,
    pub menu: MenuTexts,
    pub announcer: AnnouncerTexts,
    pub account: AccountTexts,
    pub power: PowerTexts,
    pub sidebar: SidebarTexts,
    pub products: ProductNames,
    pub roles: UnitRoles,
    pub selection: SelectionTexts,
    pub volume: VolumeTexts,
}

impl Texts {
    /// Parses the text of a language file.
    ///
    /// # Errors
    ///
    /// Returns the position of the mistake if the file is not valid RON or a text is missing or unknown.
    pub fn from_ron(file: &str) -> Result<Self, SpannedError> {
        ron::from_str(file)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MenuTexts {
    pub genre: String,
    pub title_top: String,
    pub title_bottom: String,
    pub motto: String,
    pub start_battle: String,
    pub settings: String,
    pub credits: String,
    pub quit: String,
    pub test_card_title: String,
    pub test_card_time: String,
    pub test_card_channel: String,
    pub hint: String,
    version: String,
    pub disclaimer: String,
}

impl MenuTexts {
    pub fn version(&self, version: &str) -> String {
        self.version.replace("{version}", version)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnnouncerTexts {
    pub name: String,
    pub greeting: String,
    pub invalid_site: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AccountTexts {
    pub title: String,
    balance: String,
}

impl AccountTexts {
    pub fn balance(&self, amount: &str) -> String {
        self.balance.replace("{amount}", amount)
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerTexts {
    pub title: String,
    balance: String,
    shortage: String,
}

impl PowerTexts {
    pub fn balance(&self, demand: u32, supply: u32) -> String {
        self.balance
            .replace("{demand}", &demand.to_string())
            .replace("{supply}", &supply.to_string())
    }

    pub fn shortage(&self, speed_percent: u16) -> String {
        self.shortage
            .replace("{percent}", &speed_percent.to_string())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SidebarTexts {
    pub team: String,
    pub buildings: String,
    pub infantry: String,
    pub vehicles: String,
    pub locked: String,
    pub queued: String,
    in_work: String,
    pub out_of_credits: String,
    pub no_room: String,
    pub ready: String,
    pub rally_point: String,
}

impl SidebarTexts {
    pub fn in_work(&self, percent: u32) -> String {
        self.in_work.replace("{percent}", &percent.to_string())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductNames {
    kommandantur: String,
    reaktor: String,
    raffinerie: String,
    kaserne: String,
    instandsetzungswerk: String,
    hamster: String,
    wehrpflichtiger: String,
    raketentrupp: String,
    spitzmaus: String,
    vielfrass: String,
}

impl ProductNames {
    pub fn name(&self, product: Product) -> &str {
        match product {
            Product::Building(BuildingKind::Kommandantur) => &self.kommandantur,
            Product::Building(BuildingKind::Reaktor) => &self.reaktor,
            Product::Building(BuildingKind::Raffinerie) => &self.raffinerie,
            Product::Building(BuildingKind::Kaserne) => &self.kaserne,
            Product::Building(BuildingKind::Instandsetzungswerk) => &self.instandsetzungswerk,
            Product::Unit(UnitKind::Hamster) => &self.hamster,
            Product::Unit(UnitKind::Wehrpflichtiger) => &self.wehrpflichtiger,
            Product::Unit(UnitKind::Raketentrupp) => &self.raketentrupp,
            Product::Unit(UnitKind::Spitzmaus) => &self.spitzmaus,
            Product::Unit(UnitKind::Vielfrass) => &self.vielfrass,
        }
    }
}

/// What the units are good for.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitRoles {
    hamster: String,
    wehrpflichtiger: String,
    raketentrupp: String,
    spitzmaus: String,
    vielfrass: String,
}

impl UnitRoles {
    pub fn role(&self, kind: UnitKind) -> &str {
        match kind {
            UnitKind::Hamster => &self.hamster,
            UnitKind::Wehrpflichtiger => &self.wehrpflichtiger,
            UnitKind::Raketentrupp => &self.raketentrupp,
            UnitKind::Spitzmaus => &self.spitzmaus,
            UnitKind::Vielfrass => &self.vielfrass,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionTexts {
    numbered: String,
    mixed: String,
    health: String,
    pub attack_move: String,
    pub stop: String,
}

impl SelectionTexts {
    /// Several units of one type.
    pub fn numbered(&self, count: usize, name: &str) -> String {
        self.numbered
            .replace("{count}", &count.to_string())
            .replace("{name}", name)
    }

    /// Units of different types.
    pub fn mixed(&self, count: usize) -> String {
        self.mixed.replace("{count}", &count.to_string())
    }

    pub fn health(&self, percent: u32) -> String {
        self.health.replace("{percent}", &percent.to_string())
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolumeTexts {
    effects: String,
    music: String,
}

impl VolumeTexts {
    pub fn effects(&self, percent: u8) -> String {
        self.effects.replace("{percent}", &percent.to_string())
    }

    pub fn music(&self, percent: u8) -> String {
        self.music.replace("{percent}", &percent.to_string())
    }
}

#[cfg(test)]
const GERMAN: &str = include_str!("../../../assets/texts/de.ron");

#[cfg(test)]
pub fn german_texts() -> Texts {
    Texts::from_ron(GERMAN).unwrap_or_else(|error| panic!("assets/texts/de.ron: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_missing_and_unknown_texts_by_name() {
        let title = "title: \"HAUSHALTSMITTEL\",";
        assert!(GERMAN.contains(title));
        for (replacement, expected) in [
            ("", "title"),
            ("title: \"HAUSHALTSMITTEL\", subtitle: \"\",", "subtitle"),
        ] {
            let error = Texts::from_ron(&GERMAN.replace(title, replacement)).unwrap_err();
            assert!(error.to_string().contains(expected), "{error}");
        }
    }

    #[test]
    fn texts_contain_their_values() {
        let texts = german_texts();
        for (text, value) in [
            (texts.menu.version("1.2.3"), "1.2.3"),
            (texts.account.balance("3.275"), "3.275"),
            (texts.power.balance(110, 90), "110"),
            (texts.power.balance(110, 90), "90"),
            (texts.power.shortage(50), "50"),
            (texts.sidebar.in_work(62), "62"),
            (texts.selection.numbered(3, "HAMSTER"), "3"),
            (texts.selection.numbered(3, "HAMSTER"), "HAMSTER"),
            (texts.selection.mixed(7), "7"),
            (texts.selection.health(62), "62"),
            (texts.volume.effects(70), "70"),
            (texts.volume.music(50), "50"),
        ] {
            assert!(text.contains(value), "{text}");
            assert!(!text.contains(['{', '}']), "{text}");
        }
    }
}
