//! Shows the credits of the player at the top right of the battle.

use bevy::prelude::*;
use bevy::text::LetterSpacing;

use crate::battle::{Battle, PLAYER, advance_battle};
use crate::main_menu::{CHROME, GLASS, MUTED_TEXT, PHOSPHOR, Screen, text};
use crate::selection::CoversMap;
use crate::texts::Texts;

pub struct AccountPlugin;

impl Plugin for AccountPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(OnEnter(Screen::Battle), show_account)
            .add_systems(
                FixedUpdate,
                update_balance
                    .after(advance_battle)
                    .run_if(in_state(Screen::Battle)),
            );
    }
}

/// Text with the credits.
#[derive(Component)]
struct Balance;

fn show_account(
    mut commands: Commands,
    assets: Res<AssetServer>,
    battle: Res<Battle>,
    texts: Res<Texts>,
) {
    let label = assets.load("fonts/BarlowCondensed-SemiBold.ttf");
    let monitor = assets.load("fonts/VT323-Regular.ttf");
    let balance = texts.account.balance(&with_dots(battle.credits(PLAYER)));
    commands.spawn((
        DespawnOnExit(Screen::Battle),
        CoversMap,
        GlobalZIndex(1),
        Node {
            position_type: PositionType::Absolute,
            right: px(16),
            top: px(12),
            // A fixed width keeps the panel still while the number grows.
            width: px(240),
            padding: UiRect::axes(px(14), px(8)),
            border: UiRect::all(px(2)),
            border_radius: BorderRadius::all(px(5)),
            flex_direction: FlexDirection::Column,
            ..default()
        },
        BackgroundColor(GLASS),
        BorderColor::all(CHROME),
        children![
            (
                text(&texts.account.title, &label, 20.0, MUTED_TEXT),
                LetterSpacing::Px(1.0),
            ),
            (Balance, text(&balance, &monitor, 44.0, PHOSPHOR)),
        ],
    ));
}

fn update_balance(
    battle: Res<Battle>,
    texts: Res<Texts>,
    mut balance: Single<&mut Text, With<Balance>>,
) {
    let amount = with_dots(battle.credits(PLAYER));
    balance.set_if_neq(Text(texts.account.balance(&amount)));
}

/// With a dot between the thousands, as usual in German.
fn with_dots(credits: u32) -> String {
    let digits = credits.to_string();
    let mut amount = String::new();
    for (place, digit) in digits.chars().enumerate() {
        if place > 0 && (digits.len() - place).is_multiple_of(3) {
            amount.push('.');
        }
        amount.push(digit);
    }
    amount
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bevy::state::app::StatesPlugin;
    use bevy::time::TimeUpdateStrategy;
    use sim::map::Map;

    use super::*;
    use crate::battle::{BattlePlugin, rules_of_the_game};
    use crate::texts::german_texts;

    #[test]
    fn dots_separate_the_thousands() {
        for (credits, expected) in [
            (0, "0"),
            (999, "999"),
            (3275, "3.275"),
            (100_000, "100.000"),
            (1_234_567, "1.234.567"),
        ] {
            assert_eq!(with_dots(credits), expected);
        }
    }

    #[test]
    fn account_shows_the_harvest_and_only_during_the_battle() {
        let map = include_str!("../../../assets/maps/truppenuebungsplatz.ron");
        let map = Map::from_ron(map).unwrap();
        let rules = rules_of_the_game();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), StatesPlugin))
            .init_asset::<Font>()
            .insert_resource(german_texts())
            // Four steps of the simulation per picture
            .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
                200,
            )))
            .init_state::<Screen>()
            .add_plugins((BattlePlugin { map, rules }, AccountPlugin));
        let shown = |app: &mut App| -> Vec<String> {
            let mut balances = app.world_mut().query_filtered::<&Text, With<Balance>>();
            let balances = balances.iter(app.world());
            balances.map(|text| text.0.clone()).collect()
        };
        app.update();
        assert!(shown(&mut app).is_empty());

        app.insert_resource(NextState::Pending(Screen::Battle));
        app.update();
        assert_eq!(shown(&mut app), ["5.000 DM"]);

        // The Hamsters harvest and unload without an order. This takes less than two minutes.
        let credits = |app: &App| app.world().resource::<Battle>().credits(PLAYER);
        let start = credits(&app);
        for _ in 0..600 {
            if credits(&app) > start {
                break;
            }
            app.update();
        }
        assert!(credits(&app) > start);
        let expected = with_dots(credits(&app)) + " DM";
        assert_eq!(shown(&mut app), [expected]);

        app.insert_resource(NextState::Pending(Screen::MainMenu));
        app.update();
        assert!(shown(&mut app).is_empty());
    }
}
