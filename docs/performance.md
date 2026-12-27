# Performance

The goal is 60 frames per second with 200 units: 99 % of the frames take at most 16.7 ms.

## How to measure

```bash
cargo run --release -p game -- leistungstest --measure
cargo run --release -p game -- manoever --measure
```

The game runs for 90 seconds without VSync, prints a table and exits. The first 10 seconds do not count. The camera does
not move. On `leistungstest`, 100 red units attack 100 blue ones after 20 seconds. `manoever` has the same terrain but
only 10 units, and no attack is planned.

"Driving" begins when the first unit moves, "Combat" with the first shot. "Game systems" is the time per frame that the
game needs on the processor without rendering. It contains the simulation steps, of which there are 20 per second.

## Results of 27 December 2026

NVIDIA T1200 Laptop GPU (driver 620.73.04), Intel Core i7-11800H, 1920 × 1080, Ubuntu 26.04, Bevy 0.20.1. Times are in
milliseconds. The game reaches the goal on `leistungstest`:

| Section | Units at the end | Frames per second | Frame, median | Frame, 99 % within | Game systems, median | Step, median | Step, worst |
|---|---|---|---|---|---|---|---|
| Standing | 200 | 179 | 5.94 | 6.59 | 0.91 | 0.90 | 0.98 |
| Driving | 200 | 179 | 6.08 | 6.95 | 1.00 | 0.94 | 1.81 |
| Combat | 168 | 173 | 6.38 | 8.98 | 1.04 | 0.77 | 1.29 |

The slowest part is rendering: game systems take about 1 ms of a frame. The slowest simulation step took 1.8 ms of the
50 ms that are available.

## Shared materials

The first measurement on the same day missed the goal:

| Map | Section | Units at the end | Frames per second | Frame, median | Frame, 99 % within | Game systems, median | Step, median | Step, worst |
|---|---|---|---|---|---|---|---|---|
| `leistungstest` | Standing | 200 | 14 | 71.99 | 78.22 | 3.49 | 0.88 | 1.14 |
| `leistungstest` | Driving | 200 | 12 | 81.75 | 98.57 | 4.30 | 0.97 | 1.76 |
| `leistungstest` | Combat | 168 | 9 | 106.08 | 124.21 | 4.26 | 0.79 | 1.80 |
| `manoever` | Driving | 10 | 119 | 8.19 | 9.98 | 0.81 | 0.01 | 0.08 |

The models consist of 10 to 22 parts, and every part of every unit had a material of its own, about 2,500 in total. The
outline material does not support bindless resources, so Bevy cannot combine parts with different materials into one draw
call. The graphics card was only at 35 to 45 % load, because it waited for the processor.

Since #97, equal parts share a material, and at most 45 are left. New models need the same: create a material once and
reuse its handle for every copy.
