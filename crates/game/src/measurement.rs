//! Measures a battle without VSync, prints the times as a table and exits.

use std::fmt::Write;
use std::time::{Duration, Instant};

use bevy::prelude::*;
use bevy::render::renderer::RenderAdapterInfo;
use bevy::window::PrimaryWindow;
use bevy::winit::WinitSettings;

use crate::battle::{Battle, advance_battle};
use crate::main_menu::Screen;

/// Time after the start of the battle that does not count, because models load and shaders compile.
const WARM_UP: Duration = Duration::from_secs(10);
/// Time from the start of the battle to the end of the measurement.
const LENGTH: Duration = Duration::from_secs(90);

pub struct MeasurementPlugin {
    pub map_name: String,
}

impl Plugin for MeasurementPlugin {
    fn build(&self, app: &mut App) {
        // By default, Bevy slows down as soon as the window loses the focus.
        app.insert_resource(WinitSettings::continuous())
            .insert_resource(Measurement::new(self.map_name.clone()))
            // Not earlier, because the battle needs the camera from `Startup`.
            .add_systems(PostStartup, start_battle)
            .add_systems(First, start_frame)
            .add_systems(
                FixedUpdate,
                record_step
                    .after(advance_battle)
                    .run_if(in_state(Screen::Battle)),
            )
            .add_systems(Last, record_frame.run_if(in_state(Screen::Battle)));
    }
}

/// Part of the battle. Each one lasts until the next one begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Section {
    Standing,
    /// Since the first unit has driven off.
    Driving,
    /// Since the first shot.
    Combat,
}

#[derive(Default)]
struct Samples {
    /// From the start of one frame to the start of the next one.
    frames: Vec<Duration>,
    /// Share of the frames in which the systems of the game run. Bevy draws the previous frame at the same time.
    systems: Vec<Duration>,
    steps: Vec<Duration>,
    /// Units at the end of the section.
    units: usize,
}

#[derive(Resource)]
struct Measurement {
    map_name: String,
    /// Time since the start of the battle.
    elapsed: Duration,
    frame_start: Instant,
    section: Section,
    /// In the order of [`Section`].
    samples: [Samples; 3],
}

impl Measurement {
    fn new(map_name: String) -> Self {
        Self {
            map_name,
            elapsed: Duration::ZERO,
            frame_start: Instant::now(),
            section: Section::Standing,
            samples: Default::default(),
        }
    }

    fn table(&self) -> String {
        let mut table = String::from(
            "| Section | Units at the end | Frames per second | Frame, median (ms) | Frame, 99 % within (ms) \
             | Game systems, median (ms) | Step, median (ms) | Step, worst (ms) |\n\
             |---|---|---|---|---|---|---|---|\n",
        );
        for section in [Section::Standing, Section::Driving, Section::Combat] {
            let samples = &self.samples[section as usize];
            if samples.frames.is_empty() {
                continue;
            }
            let total: Duration = samples.frames.iter().sum();
            writeln!(
                table,
                "| {section:?} | {} | {:.0} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} |",
                samples.units,
                samples.frames.len() as f32 / total.as_secs_f32(),
                percentile_ms(&samples.frames, 50),
                percentile_ms(&samples.frames, 99),
                percentile_ms(&samples.systems, 50),
                percentile_ms(&samples.steps, 50),
                percentile_ms(&samples.steps, 100),
            )
            .expect("a string accepts all text");
        }
        table
    }
}

/// The shortest time that at least this share of the durations does not exceed, or 0 without durations.
fn percentile_ms(durations: &[Duration], percent: usize) -> f32 {
    let mut sorted = durations.to_vec();
    sorted.sort_unstable();
    let rank = (sorted.len() * percent).div_ceil(100);
    let duration = sorted.get(rank.saturating_sub(1)).copied();
    duration.unwrap_or_default().as_secs_f32() * 1000.0
}

fn start_battle(mut screen: ResMut<NextState<Screen>>) {
    screen.set(Screen::Battle);
}

fn start_frame(mut measurement: ResMut<Measurement>) {
    measurement.frame_start = Instant::now();
}

fn record_step(battle: Res<Battle>, mut measurement: ResMut<Measurement>) {
    let now = if !battle.shots().is_empty() {
        Section::Combat
    } else if battle.units().iter().any(|unit| unit.is_moving()) {
        Section::Driving
    } else {
        Section::Standing
    };
    measurement.section = measurement.section.max(now);
    if measurement.elapsed >= WARM_UP {
        let section = measurement.section as usize;
        let samples = &mut measurement.samples[section];
        samples.steps.push(battle.step_duration());
        samples.units = battle.units().len();
    }
}

fn record_frame(
    time: Res<Time<Real>>,
    adapter: Res<RenderAdapterInfo>,
    window: Single<&Window, With<PrimaryWindow>>,
    mut measurement: ResMut<Measurement>,
    mut exit: MessageWriter<AppExit>,
) {
    measurement.elapsed += time.delta();
    if measurement.elapsed < WARM_UP {
        return;
    }
    let systems = measurement.frame_start.elapsed();
    let section = measurement.section as usize;
    let samples = &mut measurement.samples[section];
    samples.frames.push(time.delta());
    samples.systems.push(systems);

    if measurement.elapsed >= LENGTH {
        let build = if cfg!(debug_assertions) {
            "development build"
        } else {
            "release build"
        };
        println!(
            "\n{}, {} x {}, {}, {build}\n\n{}",
            measurement.map_name,
            window.physical_width(),
            window.physical_height(),
            adapter.name,
            measurement.table()
        );
        exit.write(AppExit::Success);
    }
}

#[cfg(test)]
mod tests {
    use bevy::state::app::StatesPlugin;
    use sim::map::Map;
    use sim::simulation::STEPS_PER_SECOND;
    use sim::units::UnitRules;

    use super::*;
    use crate::battle::BattlePlugin;

    #[test]
    fn table_lists_the_sections_that_took_place() {
        let mut measurement = Measurement::new("manoever".into());
        measurement.samples[Section::Driving as usize] = Samples {
            // 98 frames of 10 ms, one of 20 ms and one of 100 ms take 1.1 s.
            frames: [vec![10; 98], vec![100, 20]]
                .concat()
                .into_iter()
                .map(Duration::from_millis)
                .collect(),
            systems: [3, 1, 2].map(Duration::from_millis).to_vec(),
            steps: [4, 9, 5].map(Duration::from_millis).to_vec(),
            units: 7,
        };

        let table = measurement.table();
        let rows: Vec<_> = table.lines().skip(2).collect();
        assert_eq!(
            rows,
            ["| Driving | 7 | 91 | 10.00 | 20.00 | 2.00 | 5.00 | 9.00 |"]
        );
    }

    #[test]
    fn performance_test_passes_through_all_sections_with_200_units() {
        let map = Map::from_ron(include_str!("../../../assets/maps/leistungstest.ron")).unwrap();
        let rules = UnitRules::from_ron(include_str!("../../../assets/rules/units.ron")).unwrap();
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin))
            .insert_state(Screen::Battle)
            .add_plugins(BattlePlugin { map, rules })
            .insert_resource(Measurement::new("leistungstest".into()))
            .add_systems(FixedUpdate, record_step.after(advance_battle));

        let mut starts = Vec::new();
        let mut last = None;
        for step in 0..LENGTH.as_secs() as u32 * STEPS_PER_SECOND {
            app.world_mut().run_schedule(FixedUpdate);
            let section = app.world().resource::<Measurement>().section;
            if last != Some(section) {
                last = Some(section);
                starts.push((section, step / STEPS_PER_SECOND));
            }
            if section == Section::Combat {
                break;
            }
        }

        let sections: Vec<_> = starts.iter().map(|(section, _)| *section).collect();
        assert_eq!(
            sections,
            [Section::Standing, Section::Driving, Section::Combat]
        );
        let driving = u64::from(starts[1].1);
        assert!(driving > WARM_UP.as_secs(), "{starts:?}");
        let combat = u64::from(starts[2].1);
        assert!(combat + 20 < LENGTH.as_secs(), "{starts:?}");
        assert_eq!(app.world().resource::<Battle>().units().len(), 200);
    }
}
