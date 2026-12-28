![Interface design](../images/banner-interface.png)

# Interface and visual design

This document records the look of Sendeschluss as designed in December 2026. It complements the
[game concept](../concept.md). Previews of every screen are [below](#screens); they are reduced in size.
The full-size design lives on a private design canvas and can be exported from there as PNG.

Everything marked *placeholder* was invented for the mock-ups and is not a design decision.

## Principle

The world is pixel art rendered from 3D models. The interface sits on top of it at full resolution:
chrome edges, neon tubes and CRT monitors. Forms on file paper appear outside the battle.

| Layer | Resolution | Filtering |
|---|---|---|
| World | 960 × 540, scaled 2× to 1920 × 1080 | Nearest neighbour |
| Interface | Native 1920 × 1080 | Sharp text and edges |
| Portraits | 96 × 96, shown at 2× in battle and 2× to 5× in menus | Nearest neighbour |

## From model to pixel

1. Low-poly model with few faces. The team colour is a plate on the roof, because the camera looks down.
2. Render at 960 × 540 with a fixed orthographic camera, pitched 50 degrees, north up, 32 pixels per map cell.
   Shadows fall on the ground only.
3. A dark outline around every object, light ordered dithering, then a fixed palette of 112 colours.
   `tools/palette/palette.py` chooses the colours from the scenes at all four times of day.
4. Scale 2× without smoothing.

Only Flimmer, lasers, explosions, lamps, windows and team plates emit light and receive bloom. Infantry dissolves
into TV static with one interference line. There is no blood.

## Colours

| Name | Value | Use |
|---|---|---|
| Screen edge | `#05070A` | Background behind everything |
| Glass | `#080B11` at 93 % opacity | Panels |
| Chrome gradient | `#F6F9FC` → `#AEB9C6` → `#4A5462` → `#8E9AA8` → `#E3E9F0` | Every panel edge, 2 px |
| Text | `#E6ECF3` | Labels |
| Muted text | `#A9B4C0` | Secondary labels |
| Phosphor | `#4DFF9A` | Selection, ready, money |
| Amber | `#FFB627` | Warning, under construction, Kniffka |
| Flimmer | `#FF3DCB` | In battle only for Flimmer |
| Laser | `#5CE8FF` | Laser, panel glow |
| Blue | `#3B8BFF` | Player |
| Red | `#FF5A4D` | Opponent, danger |
| File paper | `#E9E2CF` | Forms |
| Ink | `#1F2328` | Text on paper |

## Type

| Typeface | Use |
|---|---|
| Barlow Condensed 600 and 700 | Labels, buttons, names. Upper case, letter-spaced. Titles italic. |
| VT323 | Everything a monitor says: numbers, messages, unit lines |
| Courier Prime | Forms: briefing and after-action report |

The fonts come from Google Fonts. The [asset list](asset-list.md) records their licences.

## Battle HUD

Variant A is the chosen layout. Variant B (one bar along the bottom) is kept as an alternative and is not built.

| Element | Position at 1920 × 1080 | Content |
|---|---|---|
| Top bar | Left 16, top 12, 1548 × 48 | Map name, time of day, match clock, menu button (F10) |
| Sidebar | Right edge, 340 wide, full height | Team, account, minimap 304 × 304, power, three tabs, build tiles, rally point. The sell button follows after version 1. |
| Announcer | Left 16, bottom 16, 500 wide | Kniffka's portrait (96 × 96 at 2×), his name and his current message |
| Selection | Left 532, bottom 16, 1032 wide | Control group, name, role, health bars, unit line, commands |

Build tiles are 146 wide and show the rendered model (64 × 48 at 2×). Tabs: buildings, infantry, vehicles.

### States

| Area | States |
|---|---|
| Build tile | Ready to place, available, under construction (clock wipe), queued (counter top right), halted (account empty), locked |
| Selection | Single unit, mixed group, building |
| Building site | Valid (cells green), invalid (blocked cells red). All cells on which the player can build are faintly green. |
| Cursor | Pointer, move, attack, harvest, not possible |
| Warnings | Power shortfall (bar beyond the white mark), account empty (readout red), attack marker on the minimap |
| Match end | Banner across the world for victory and for defeat, leading to the after-action report |

Health bars are green above 50 %, amber from 25 to 50 % and red below. Selection brackets and health bars
are drawn in the world's pixel grid.

## Screens

Click a preview to enlarge it.

| Screen | Preview |
|---|---|
| **Battle, variant A**<br>Tabs switch in the prototype | [<img src="screens/01-battle-hud-a.jpg" width="420" alt="Battle, variant A">](screens/01-battle-hud-a.jpg) |
| **Battle, variant B**<br>Alternative, not built | [<img src="screens/02-battle-hud-b-alternative.jpg" width="420" alt="Battle, variant B">](screens/02-battle-hud-b-alternative.jpg) |
| **Battle states**<br>Reference sheet | [<img src="screens/03-battle-states.jpg" width="420" alt="Battle states">](screens/03-battle-states.jpg) |
| **Victory and defeat banner** | [<img src="screens/04-victory-defeat-overlay.jpg" width="420" alt="Victory and defeat banner">](screens/04-victory-defeat-overlay.jpg) |
| **Pause menu**<br>Opened with F10 | [<img src="screens/05-pause-menu.jpg" width="420" alt="Pause menu">](screens/05-pause-menu.jpg) |
| **Settings**<br>Picture, sound, controls, language | [<img src="screens/06-settings.jpg" width="420" alt="Settings">](screens/06-settings.jpg) |
| **Main menu**<br>Night scene behind a chrome title | [<img src="screens/07-main-menu.jpg" width="420" alt="Main menu">](screens/07-main-menu.jpg) |
| **Briefing**<br>Blitz and the exercise order as a form | [<img src="screens/08-briefing.jpg" width="420" alt="Briefing">](screens/08-briefing.jpg) |
| **After-action report**<br>Form with stamp; Kniffka's expression follows the result. Watching a replay follows after version 1. | [<img src="screens/09-after-action-report.jpg" width="420" alt="After-action report">](screens/09-after-action-report.jpg) |
| **Day and night**<br>One section of the scene under four lighting setups | [<img src="screens/10-day-night-cycle.jpg" width="420" alt="Day and night">](screens/10-day-night-cycle.jpg) |
| **Characters**<br>Five busts, four expressions each | [<img src="screens/11-characters.jpg" width="420" alt="Characters">](screens/11-characters.jpg) |
| **Style sheet**<br>Colours, type, components, units, effects | [<img src="screens/12-style-sheet.jpg" width="420" alt="Style sheet">](screens/12-style-sheet.jpg) |
| **Broadcast takeover**<br>After version 1 | [<img src="screens/13-broadcast-takeover.jpg" width="420" alt="Broadcast takeover">](screens/13-broadcast-takeover.jpg) |
| **Programme announcement**<br>After version 1 | [<img src="screens/14-programme-announcement.jpg" width="420" alt="Programme announcement">](screens/14-programme-announcement.jpg) |

## Day and night

The geometry is rendered once. Only the sun, the ambient light and the strength of emissive surfaces change.

| Time | Sun direction (x east, y north, z up) | Sun colour | Ambient | Lamps | Notes |
|---|---|---|---|---|---|
| Morning | 0.85, −0.30, 0.42 | 0.95, 0.80, 0.70 | 0.42, 0.45, 0.56 | 20 % | Long shadows to the west |
| Noon | 0.25, −0.50, 0.90 | 1.00, 0.97, 0.90 | 0.48, 0.50, 0.54 | Off | Best readability |
| Dusk | −0.85, −0.36, 0.36 | 1.00, 0.60, 0.42 | 0.43, 0.42, 0.60 | 75 % | Standard for the battle mock-ups |
| Night | −0.30, −0.50, 0.80 | 0.22, 0.30, 0.50 | 0.17, 0.20, 0.36 | 115 % | Light sources carry the picture |

*Placeholder:* a full day lasts 20 minutes of play and changes only the picture in version 1, not the rules.

## Characters

Each character is one bust model. An expression changes only brows, eyelids and mouth. All of them look at
the player. Every character has a signature light colour; the monitor frame and scanlines are the same for all.

| Character | Light colour | Distinguishing features | Appears |
|---|---|---|---|
| Stabsfeldwebel Kniffka | Amber | Peaked cap, glasses, moustache | Battle, pause menu, after-action report |
| Oberleutnant Ramona Blitz | Magenta | Beret, bob | Briefing |
| General Stahl | Chrome | Gold braid, medals, scar | Signature only in version 1 |
| Der Moderator | Phosphor green | Black and white, always smiling | After version 1 |
| Schwester Stella | Cyan | Chrome veil, neon band, neon collar | After version 1 |

Expressions: neutral, stern, pleased, speaking.

Known weaknesses: Kniffka's expressions barely differ because glasses and moustache hide them. Stella's veil
reads as a helmet.

## Placeholders to decide

- Prices, the DM currency label "Haushaltsmittel" and all power values.
- The map name "Unterflimmern" and the form numbers.
- All texts except the lines quoted in the game concept.
- The evening programme of the Testbild-Orden and its date.
- The rules for an invalid building site.
- The numbers shown in the selection panels.
