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
milliseconds.

| Map | Section | Units at the end | Frames per second | Frame, median | Frame, 99 % within | Game systems, median | Step, median | Step, worst |
|---|---|---|---|---|---|---|---|---|
| `leistungstest` | Standing | 200 | 14 | 71.99 | 78.22 | 3.49 | 0.88 | 1.14 |
| `leistungstest` | Driving | 200 | 12 | 81.75 | 98.57 | 4.30 | 0.97 | 1.76 |
| `leistungstest` | Combat | 168 | 9 | 106.08 | 124.21 | 4.26 | 0.79 | 1.80 |
| `manoever` | Driving | 10 | 119 | 8.19 | 9.98 | 0.81 | 0.01 | 0.08 |

An earlier run of `leistungstest` had medians between 8 and 11 % higher.

The game reaches the goal with 10 units and misses it with 200.

## Slowest parts

1. **Rendering the units.** With 200 units that stand still, a frame takes 64 ms longer than with 10 units on the same
   terrain, which is about 0.3 ms per unit. Game systems account for less than 3 ms of that.
2. **Combat.** The median frame takes 34 ms longer than while the units stand still, and again hardly any of it is spent
   in game systems. Effects and health bars appear in this section, but they were not measured separately.

The simulation is not a bottleneck. Its slowest step took 1.8 ms of the 50 ms that are available.

`nvidia-smi` showed the graphics card at 35 to 45 % load during `leistungstest`, so it is waiting for the processor. The
probable cause is the number of materials: the models consist of 10 to 22 parts, and every part of every unit gets a
material of its own, about 2,500 in total. The outline material does not support bindless resources, so Bevy cannot
combine parts with different materials into one draw call. No profiler has confirmed this yet.
