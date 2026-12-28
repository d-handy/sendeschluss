![Sendeschluss: real-time strategy, Germany, summer of 1990](docs/images/banner.png)

# Sendeschluss

[![CI](https://github.com/d-handy/sendeschluss/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/d-handy/sendeschluss/actions/workflows/ci.yml)

A retro real-time strategy game in the style of the 1990s classics, written in Rust with Bevy. A Bundeswehr that needs a
form for every shot fights a cult that obeys a television signal. The game is in German.

> „Ihre Basis wird angegriffen. Der Vorgang wird geprüft.“
>
> Stabsfeldwebel Kniffka

## Where it stands

The game is at an early stage. You can select your units, send them across the map and attack the enemy. On the training
ground, Hamsters harvest Flimmer and earn credits.

| Main menu | First map |
|---|---|
| ![Main menu with the title, four buttons and a test card](docs/images/screenshot-menu.png) | ![Map at dusk with a bridge over a canal](docs/images/screenshot-map.png) |

This mock-up shows where version 1 is heading:

![Mock-up of a battle with a base, tanks, glowing crystals and the build bar](docs/design/screens/01-battle-hud-a.jpg)

The [milestones](https://github.com/d-handy/sendeschluss/milestones) show the progress:

1. Window, map, camera
2. Selecting and moving units
3. Combat
4. Harvesting Flimmer
5. Construction and power
6. Computer opponent, victory and defeat
7. Announcer, sound, polish

## Build and run

You need Rust 1.97.1 or newer. On Ubuntu, Bevy also needs the development packages `libasound2-dev`, `libudev-dev`,
`libwayland-dev` and `libxkbcommon-dev`.

```bash
cargo run -p game
```

The first build compiles Bevy with optimisations and takes much longer than later ones. The game starts in fullscreen.

A small training ground has separate areas for driving, obstacles, bridges and combat:

```bash
cargo run -p game -- truppenuebungsplatz
```

In a test skirmish, two equal armies fight each other. The enemy attacks in two waves:

```bash
cargo run -p game -- testgefecht
```

The argument is the name of a file in `assets/maps` without `.ron`.

With `--measure`, the game skips the menu, runs without VSync, prints a table with the frame rate after 90 seconds and
exits. The map `leistungstest` has 200 units:

```bash
cargo run --release -p game -- leistungstest --measure
```

## Controls

| Input | Effect |
|---|---|
| Mouse, or arrow keys and Enter | Choose a menu entry |
| Arrow keys, or mouse at the screen edge | Move the camera over the map |
| Left click on the minimap, or drag | Move the camera to this place |
| Left click, or drag a box | Select units, with Shift in addition to the others |
| Ctrl and 1 to 9, then 1 to 9 | Store a group and select it again |
| Right click | Send the selected units to a place, or attack an enemy unit or building. Hamsters harvest a field or unload at the refinery. |
| A, then left click | Attack move: drive to a place together, as fast as the slowest unit, and fight the enemies on the way. A right click or Esc cancels it. |
| S | Stop the selected units |
| Buttons in the panel at the bottom | Attack move and stop, like the keys A and S |
| Left click on a tile of the build bar | Order a building or unit. If the building is finished, the next left click on the map places it. |
| Right click on a tile of the build bar | Cancel the last order of this type |
| "Sammelpunkt" in the build bar, then left click | Set the rally point for new infantry or vehicles, depending on the open tab. As with placing, a right click on the map or Esc cancels it. |
| F10 | Return from the battle to the menu |
| + and - | Change the volume of the sound effects, or of the music with Ctrl |

Soldiers in woods take half the damage, and vehicles cannot follow them there.

## Documentation

| Document | Content |
|---|---|
| [Game concept](docs/concept.md) | Setting, characters, version 1 and technology |
| [Interface design](docs/design/interface.md) | Colours, type, layout and previews of every screen |
| [Asset list](docs/design/asset-list.md) | Source and licence of every asset |
| [Performance](docs/performance.md) | Frame rate with 200 units and the slowest parts |
| [Changelog](CHANGELOG.md) | What has changed |

## Development

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- `crates/sim`: game rules, without Bevy and without floating-point arithmetic
- `crates/game`: display and input
- `assets`: maps, texts, fonts, music, sounds and placeholder images
- `tools`: scripts that generate the placeholders, the sounds, the banners and the colour palette

## Licence

Code is available under the [MIT licence](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.
The fonts in `assets/fonts` are under the SIL Open Font License 1.1.
