# Sendeschluss: game concept

"Sendeschluss" (German for the end of the broadcast day) is a working title. We have not checked whether the name is
taken.

A retro real-time strategy game in the style of the 1990s classics. A Bundeswehr that needs a form for every shot
fights a cult that obeys a television signal.

## World

In 1987 every television on Earth shows the same picture for eleven seconds. Afterwards glowing crystals start growing
out of the ground. People call them *Flimmer*. They are a source of energy, and they are toxic.

The game is set in Germany in 1999, as someone in 1985 might have imagined it: neon, chrome, CRT monitors, crumbling
motorways, tower blocks and transmitter masts. All towns are fictional.

## Tone

- Everyone plays it straight. No character laughs at the absurdity around them.
- One absurd thing per scene.
- Tanks, lasers and explosions look cool. The bureaucracy jokes belong in the text, the unit lines and, after
  version 1, the game mechanics.
- Real institutions are allowed. Real people and political parties are not.
- No jokes at the expense of minorities.
- No blood. Vehicles explode, infantry dissolves into TV static.

## Factions

| | Bundeswehr | Testbild-Orden (after version 1) |
|---|---|---|
| Idea | Heavily armed and buried in paperwork | A cult that takes the signal for a message |
| Play style | Expensive, armoured, direct | Fast, stealthy, devious |
| Leader | General Stahl | Der Moderator |
| Sidekick | Oberleutnant Ramona Blitz | Schwester Stella |

The Bundeswehr emblem in the game is an eagle clutching a ring binder. The game does not use the federal eagle or the
Iron Cross.

## Characters

The player is a silent, unnamed commander. Characters look at the player and speak to them directly.

- **General Stahl** has never lost a battle because he writes the reports himself. He envies the player. In the
  campaign he sends them on a hopeless mission and is relieved of his post in mid-sentence: a hand reaches into the
  picture and stamps "VERSETZT" (transferred) on his forehead.
- **Oberleutnant Ramona Blitz** gives the briefings. Her look follows the C&C briefing officers: beret, fitted uniform,
  poster pose, eyes on the player. She talks with great passion about service regulations and nothing else.
- **Stabsfeldwebel Kniffka** is the announcer. "Ihre Basis wird angegriffen. Der Vorgang wird geprüft."
- **Der Moderator** appears only on screens and has not aged since 1953. "Bleiben Sie dran."
- **Schwester Stella** is a continuity announcer for the end of the world, dressed in neon and chrome.

Two questions are hinted at and never answered: who is sending the signal, and what the Bundeswehr knew before 1987.

## Version 1

One map, Bundeswehr against Bundeswehr, one computer opponent. The battle is a military exercise in which live
ammunition was issued because of a clerical error. Only one officer can call it off, and he is on holiday. The player
wins by destroying the opponent.

### Units

| Unit | Role | Strong against | Line |
|---|---|---|---|
| Hamster | Armoured Flimmer harvester, unarmed | | "Ist das Gefahrgut? Dann brauche ich den gelben Schein." |
| Wehrpflichtiger | Cheap infantry | Infantry | "Noch 43 Tage." |
| Raketentrupp | Anti-vehicle infantry | Vehicles | "Rakete ist da. Zünder ist bestellt." |
| Spitzmaus | Fast scout car | Infantry | "Aufklärung läuft. Heizung nicht." |
| Vielfraß | Heavy laser tank with a turret | Vehicles, buildings | "Feuerfreigabe in dreifacher Ausfertigung!" |

### Buildings

| Building | Purpose |
|---|---|
| Kommandantur | Headquarters, allows construction |
| Reaktor | Supplies power. Its inspection sticker has expired. |
| Flimmer-Raffinerie | Drop-off point for harvesters |
| Kaserne | Trains infantry |
| Instandsetzungswerk | Builds vehicles |

Production slows down when power runs short. Flimmer slowly grows back, so a match cannot run dry.

### After version 1

Testbild-Orden, fog of war, campaign, defensive buildings, superweapons, multiplayer, English translation.

## Art and sound

- 3D with a fixed, angled camera, low-poly models, shadows, bloom and particles. A pixel filter is an option.
- Characters are painted portraits in the style of VHS covers, with three or four expressions each. There are no
  videos.
- Python scripts generate the first placeholders: models through Blender, simple sound effects, and portraits as
  silhouettes in a monitor frame. Moving parts such as turrets are separate objects.
- Scripts and generated files are both in the repository, so the game runs without Blender. A finished asset replaces
  its placeholder under the same file name.
- CC0 assets and our own voice recordings replace the placeholders later. Until then unit lines appear as text.
- No music in version 1.

## Technology

| Topic | Decision |
|---|---|
| Engine | Rust with Bevy, pinned to 0.20 |
| Structure | Two crates: `sim` holds all game rules and does not depend on Bevy, `game` handles display and input |
| Simulation | Deterministic, fixed-point numbers, 256 facings, stored random seed, 20 steps per second |
| Display | Interpolates between simulation steps |
| Map | 128 × 128 cells of 4 m, flat, rocks and water as obstacles |
| Movement | A* per unit with a limited number of searches per step. A cell holds one vehicle or four infantry. |
| Computer opponent | Build list and attack waves, using the same commands and rules as the player |
| Controls | Left click selects, right click commands, box selection, control groups, build bar on the right, minimap |
| User interface | Bevy UI |
| Game values | RON files |
| Text | Language files, German first |
| Dependencies | `bevy`, `fixed`, `serde`, `ron` |

Every match is stored as a list of commands. Tests replay a match twice and compare checksums of the game state. The
deterministic simulation also keeps lockstep multiplayer possible.

The target is 60 FPS at 1080p with about 200 units on a laptop with an NVIDIA T1200 (4 GB). Linux comes first, Windows
may follow.

## Licence

Code is licensed under `MIT OR Apache-2.0`. Every asset is recorded in a list with its source and licence. We do not
copy code from the C&C sources that EA released under the GPL, and we do not use C&C names, logos or assets.

## Milestones

1. Window, map, camera
2. Selecting and moving units
3. Combat with the static effect
4. Harvesting Flimmer
5. Construction and power
6. Computer opponent, victory and defeat
7. Kniffka's messages, sound, polish

Each milestone can be run on its own. After milestone 3 we check whether the game is fun before building the economy.
