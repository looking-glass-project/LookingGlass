# Measuring desktop startup and frame times

Set `LOOKING_GLASS_FRAME_PROFILE` to an empty output directory and launch
a direct map with `--frames`. For example, from an installed Windows build
with the game folder configured:

```powershell
$env:LOOKING_GLASS_FRAME_PROFILE = "$PWD/private/profile"
.\looking-glass.exe --map facade --frames 331 --no-audio
Remove-Item Env:LOOKING_GLASS_FRAME_PROFILE
```

Use a separate directory per build or repetition. Each map writes one JSON
file, replacing a previous file with the same name. Use the same game packs,
graphics settings, spawn, hardware and audio options. A direct spawn measures
the initial view. To compare movement or combat, repeat the same inputs and
camera route in both builds. Do not use a static view to infer network lag.

## How to read the report

- `initial_load.wall_ms` measures elapsed time from opening the game data
  through preparing the initial playable state. It includes window setup and
  loading screens, and excludes the first gameplay frame.
- `initial_load.stages` counts calls on the loading thread. Each stage records
  total elapsed time (`inclusive_ms`) and time excluding nested measurements
  (`self_ms`). For example, the work of reading compressed shader files
  appears under archive reads and also inside the inclusive material time.
  Only add self times. Their sum plus `unattributed_ms` equals the load time.
- Archive reads include ZIP member lookup, I/O and decompression. Texture decode
  starts after reading bytes. World pipeline creation measures synchronous
  shader setup on the CPU. It cannot observe deferred GPU compilation.
  Audio timings in a run with `--no-audio` only cover the disabled path.
- `frame_interval` spans a completed active iteration including the wait for
  the next frame. `frame_cpu` ends before that wait. Neither is a GPU timestamp
  or proof that the driver enabled vsync. Drawing stages may overlap and may
  run more than once per frame. Compare their distributions individually.
- Each series keeps the first 10,000 observations and discards the first
  30 as warmup. `samples` counts retained observations after warmup.
  `median_ms` and `p95_ms` use sorted zero-based indices floor(n/2) and
  floor(0.95n). `slowest_1pct_mean_ms` averages the longest ceil(n/100) samples.
  `worst_ms` is the longest single sample. For frame intervals, minimum
  instantaneous FPS is 1000 divided by that longest interval in milliseconds.
  Empty series have null timings. The final frame exits before presentation
  and contributes no interval.

## Data lifetime

The engine retains the parsed shader definitions and ZIP metadata in memory
for the current mount. Reopening the data builds a fresh index, including
changes to translated packs and later overrides. There is no persistent
derived asset cache to invalidate. The existing save and co-op identity
algorithm still uses normalized names, sizes and CRCs. It is suitable for
compatibility checks and should not be used to authenticate an external cache.

See [Switch maintainer notes](SWITCH_HANDOFF.md) for device-specific work.

## Desktop measurement, 6 December 2026

One fresh process per cell, using the same 2011 data set with English and
one local override pack. Ubuntu 22.04 under WSL2, Xvfb, software OpenGL,
audio disabled, optimized Linux x86-64 builds with LTO disabled. Maps were
ranked by vertex count across the 36 validated maps. Times are milliseconds.

| Map | Vertices | Baseline load | Shared materials | Shared materials and ZIP index |
| --- | ---: | ---: | ---: | ---: |
| potears3 | 6,790 | 1,551 | 1,198 | 906 |
| facade | 23,973 | 1,664 | 1,523 | 1,215 |
| utemple | 68,230 | 1,574 | 1,412 | 1,128 |

Each level made 624 fewer archive reads. Combined material lookup and parse
time fell from 151–155 ms to 12–14 ms. Indexing fell from three passes to one.
The first baseline load had a slower archive index than the other two. The
filesystem cache was not flushed between processes. Repeat runs on the target
machine before generalizing these observations.

The final build produced these frame intervals at the initial spawn over
141 frames, yielding 110 intervals after warmup per map.

| Map | Median ms | Slowest 1% mean ms | Worst ms | Minimum instantaneous FPS |
| --- | ---: | ---: | ---: | ---: |
| potears3 | 67.4 | 88.4 | 90.0 | 11.1 |
| facade | 156.9 | 191.9 | 195.7 | 5.1 |
| utemple | 135.6 | 154.1 | 154.3 | 6.5 |

Median intervals changed by less than 3 ms on all three maps. These runs
measure software rendering and provide no evidence about hardware vsync,
remote co-op stutter or Switch performance.
