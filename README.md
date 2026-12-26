# Sendeschluss

A retro real-time strategy game set in Germany in 1999, written in Rust with Bevy. So far it shows the main
menu and the first map. The [game concept](docs/concept.md) describes the setting, version 1 and the milestones.

## Build and run

You need Rust 1.97.1 or newer. On Ubuntu, Bevy also needs the development packages `libasound2-dev`, `libudev-dev`,
`libwayland-dev` and `libxkbcommon-dev`.

```bash
cargo run -p game
```

The first build compiles Bevy with optimisations and takes much longer than later ones.

## Checks

```bash
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

## Layout

- `crates/sim`: game rules, without Bevy and without floating-point arithmetic
- `crates/game`: display and input

## Licence

Code is available under the [MIT licence](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.
The fonts in `assets/fonts` are under the SIL Open Font License 1.1.
