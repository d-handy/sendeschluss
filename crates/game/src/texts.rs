//! All texts that the player sees. They come from a language file in `assets/texts`.

use bevy::prelude::*;
use ron::error::SpannedError;
use serde::Deserialize;

#[derive(Resource, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texts {
    pub window_title: String,
    pub menu: MenuTexts,
    pub announcer: AnnouncerTexts,
    pub account: AccountTexts,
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
            (texts.volume.effects(70), "70"),
            (texts.volume.music(50), "50"),
        ] {
            assert!(text.contains(value), "{text}");
            assert!(!text.contains(['{', '}']), "{text}");
        }
    }
}
