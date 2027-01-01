# Changelog

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/).

## [Unreleased]

### Added

- Cargo workspace with the crates `sim` and `game`. `game` opens an empty window (#1).
- GitHub Actions run formatting, Clippy and tests for every pull request and every push to `main` (#3).
- `sim` loads terrain maps from RON text and reports the row and column of invalid cells. The first map is
  `assets/maps/manoever.ron` (#4).
- Interface and visual design with preview screens, placeholder images and the scripts that generate them (#45).
- `game` renders the map at 640 × 360 pixels, scaled up by whole factors, with dusk light, shadows and glowing lamps.
  Rock forms connected massifs, and water runs in concrete canals (#5).
- Maps can contain bridges, written as `=`. `manoever.ron` has two (#5).
- `game` starts in fullscreen with the main menu. F10 leads from the battle back to the menu (#36).
- README and documents have banners in the look of the game, screenshots and an overview page (#55).
- The arrow keys and the screen edge move the camera over the map (#6).
- Objects have dark outlines, and the world uses light dithering and a fixed palette of 112 colours (#52).
- `sim` advances the battle in 20 steps per second and changes it only through commands. Replaying the commands of a
  match gives the same checksum after every step (#7).
- `assets/rules/units.ron` sets the speed of the five unit types. Map files list the units that each side starts with, and
  `manoever.ron` places one of every type per side (#8).
- The main menu plays the march "Alte Kameraden" in a recording from the early 20th century (#63).
- Placeholder models of the five units, built by a Blender script. Turrets, wheels and legs are separate objects (#11).
- `game` shows the units, runs the simulation during the battle and moves the units smoothly between its steps (#12).
- Units drive around rocks and water and use bridges. Vehicles keep one cell away from rocks and water, so only soldiers
  fit through narrow gaps. If units cannot reach their goal, they go to the closest cell that they can reach. At most
  eight paths are searched per step (#9).
- Units no longer pass through each other. A cell holds four soldiers or one vehicle, and the cells around a vehicle stay
  free. Blocked units wait for a second before they search for another path. Fast units slow down behind slower ones and
  overtake them if there is room (#10).
- The player can select units with a click or by dragging a box, add and remove units with Shift, and store groups with
  Ctrl and the keys 1 to 9. A right click sends the selected units to a place, where each one gets a cell of its own
  (#13).
- Two motorways cross the bridges of the first map, and tracks connect them. Stones, bushes, grass and reflector posts
  break up the open ground. Map files describe the roads in the list `roads` (#76).
- The first map has woods, car wrecks, concrete barriers and two transmitter masts. Only soldiers can enter woods, and no
  unit can enter the other obstacles. Map files write wood as `T` and list the obstacles in `props` (#77).
- `sim` knows health, armour and weapons of the units, and a command that lets a unit fire at an enemy in range. Damage
  depends on the weapon and the armour of the target. All values are in `assets/rules/units.ron` (#14).
- A training ground map with separate areas for driving, obstacles, bridges and combat. `game` loads the map whose file
  name is given on the command line (#81).
- Units fire at enemies in range without an order. They prefer armed enemies, then those that they damage most, then the
  closest one. After an attack order, they follow the enemy. The turret of the Vielfrass turns towards its target before
  it fires, also while the tank drives. Destroyed units disappear (#15).
- A right click on an enemy attacks it. After the key A, a left click sends the selected units on an attack move: they
  halt and fire as long as enemies are in range. S stops them. Damaged and selected units show a health bar (#16).
- Every weapon has its own effect: pale tracers for rifles, rows of amber tracers for machine guns, rockets with a trail
  of smoke, and glowing laser beams. Destroyed vehicles explode (#17).
- Defeated infantry dissolves into television static (#18).
- A test skirmish between two equal armies, started with the map name `testgefecht`. Map files can plan attacks for their
  units with the list `attacks` (#19).
- Units that are sent on an attack move together drive as fast as the slowest of them (#19).
- Soldiers in woods take half the damage. Units prefer targets without cover (#87).
- Soldiers walk, and the wheels of vehicles turn as fast as they drive (#88).
- With `--measure`, `game` measures the frame rate and the time per simulation step on a map. The map `leistungstest`
  has 200 units for this. `docs/performance.md` contains the results (#91).
- `sim` knows five building types with their size and health. They block the way of all units. Map files place them with
  the list `buildings`, and the health is in `assets/rules/buildings.ron` (#20).
- Units attack buildings in range if there is no enemy unit, and after an order. The range counts to the closest edge.
  When a building is destroyed, units can drive through its cells (#20).
- `sim` knows Flimmer fields, written as `*` in map files. All units can cross them. Harvested cells slowly grow back,
  but fields do not spread. The values are in `assets/rules/flimmer.ron` (#21).
- Hamsters harvest Flimmer, unload it at the closest refinery of their side and return to the field without orders. They
  start as soon as their side has a refinery. Every unit of Flimmer earns one credit. A right click sends them to a
  field or to the refinery. After any other order, they wait (#22).
- The training ground has a field of Flimmer and a refinery (#22).
- Stabsfeldwebel Kniffka greets the player with his portrait and a message at the start of the battle. Clicks on the
  panel do not reach the units below (#102).
- Placeholder models of the five buildings, built by a Blender script. `game` shows the buildings of the map, and the
  training ground has a small base and two enemy buildings (#23).
- A right click on an enemy building attacks it. Damaged buildings show a health bar, and destroyed ones sink into the
  ground under explosions (#23).
- `game` shows Flimmer fields as glowing crystals. They shrink while Hamsters harvest them and grow back. The cheeks of a
  Hamster glow while it has Flimmer on board (#24).
- The credits of the player are on screen during the battle (#24).
- Shots, explosions, destroyed units, orders and menu buttons have placeholder sounds, computed by a Python script.
  Sounds outside the view are quieter. + and - change their volume (#39).
- Two electronic tracks play in turn during the battle: "Technomania101" by Fupi and "Sassy Sultan" by iamoneabe. Ctrl
  with + and - changes the volume of the music, and the music fades out when the player enters or leaves the battle
  (#63).
- All visible texts come from the language file `assets/texts/de.ron`. If one is missing or unknown, the game names it and
  does not start (#25).
- `sim` constructs buildings by command. A side needs a Kommandantur, constructs one building at a time and pays for it
  bit by bit. Without credits, the work rests. The costs, times and required buildings are in
  `assets/rules/buildings.ron` (#26).
- Sides place finished buildings by command, on free ground close to another own building. At least one
  cell between buildings stays free. Units whose way is blocked by a new building search for another one, and `game`
  shows the building (#26).
- Reaktors supply power, and the Raffinerie, the Kaserne and the Instandsetzungswerk use it. If a side uses more than it
  supplies, it constructs at half speed. The values are in `assets/rules/buildings.ron` (#27).
- Sides order infantry from the Kaserne and vehicles from the Instandsetzungswerk by command. Both have a queue with up to
  nine units of each type, and a side pays for them one after the other. The costs and times are in
  `assets/rules/units.ron` (#28).
- New units appear on a free cell beside their building and drive to its rally point if there is one. If there is no
  room, they wait. A new Raffinerie comes with a Hamster (#28).
- A bar on the right shows the credits and the power of the player, with tabs for buildings, infantry and vehicles. A left
  click on a tile orders, and a right click cancels. The tiles show the price, the progress and why the work rests (#29).
- After a click on the tile of a finished building, a left click on the map places it. The button "Sammelpunkt" sets the
  rally point of the open tab in the same way, and a flag marks it. Escape and a right click on the map end both (#29).
- While the player places a building, colours show all cells on which it can stand and which ones under the cursor are
  blocked. No cell of it can be more than five free cells away from the base. After a click on a blocked site, Kniffka
  rejects it (#30).
- A minimap in the bar shows the terrain, the Flimmer, all buildings and units, and a frame around the visible part of
  the map. A left click moves the camera there, and it follows the mouse as long as the button is held (#31).
- A panel at the bottom shows the name, role and health of the selected units, and the number of their control group.
  Its buttons start an attack move and stop the units, like the keys A and S (#92).
- The mouse cursor shows whether a click moves, attacks or harvests, or is not possible. The main menu uses the normal
  pointer of the game as well (#93).
- Map files can set the credits with which each side starts. The training ground starts with 5,000 (#26).

### Changed

- The game is now set in the summer of 1990 instead of 1999 (#58).
- The world is rendered at 960 × 540 instead of 640 × 360 pixels, with 32 instead of 16 pixels per map cell. Everything
  appears a third larger on a 1080p screen, and the view shows 30 instead of 40 cells across (#65).
- Units take bends in a curve and turn evenly instead of in jerks (#73).
- Lasers do less damage to infantry, so two Raketentrupps beat a Vielfrass (#87).
- Equal parts of the units share their materials. With 200 units, the game reaches more than 170 instead of 9 to 14
  frames per second on an NVIDIA T1200 (#97).

### Fixed

- Bushes, stones and reflector posts no longer stick out of new buildings (#30).
- The mouse cursor stays in the window during the battle. With two monitors, it used to leave the screen edge, and the
  camera stopped (#70).
