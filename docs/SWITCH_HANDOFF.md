# LookingGlassNX maintainer notes for issues #17–21

Checked on 6 December 2026 against LookingGlass `ec46bb2` and the
[public Switch mirror at 91cb0e8](https://github.com/huntergdavis/LookingGlassNX/tree/91cb0e81fdfb8a4990fafc1db45367051a05b000/switch).
The [mirror's publication notes](https://github.com/huntergdavis/LookingGlassNX/blob/91cb0e81fdfb8a4990fafc1db45367051a05b000/PUBLICATION.md)
describe a filtered history. The private commit IDs in the reports cannot
identify the exact public builds. Supply source and configuration identifiers
from the tested port when comparing results.

## [#17 — startup and distribution](https://github.com/looking-glass-project/LookingGlass/issues/17)

Desktop LookingGlass has no Switch build, NRO or NACP. Neither
`boot_title.bin` nor `source/boot_title.h` appears in the desktop checkout or
the local history searched across fetched refs. The desktop menu loads art
from mounted game files. The AppImage builder has an explicit file list and
generates a neutral geometric icon. Desktop source audits check allowed paths
and content, including exact hashes for the permitted README recordings.

The public mirror lists excluded icon sources and internal provenance records.
Their absence does not establish the provenance of an installed NRO. On the
port, trace each boot image and generated header in the unfiltered build,
then replace embedded game art with a runtime lookup and text fallback.
Verify the boot path with and without the user's packs before removing old
inputs. Inspect published binaries and build outputs as well as the Git tree.
Record any history decision separately with the repository owner.

Keep the distributed NRO icon neutral. The [reported local personalization
choice](https://github.com/looking-glass-project/LookingGlass/issues/17#issuecomment-7366930309)
applies only to a user's own copy. Check the actual generated NRO metadata
and verify that the neutral build remains reproducible without local files.

## [#18 — measurement](https://github.com/looking-glass-project/LookingGlass/issues/18)

The reported 31.06-second device load already includes overlapping archive,
actor and texture work. Adding their inclusive durations overstates elapsed
time. Repeat small, median and large map loads on one device with consistent
cache settings, storage, clock mode and build. Record wall time and exclusive
time per stage, call counts and uninstrumented time. Separate CPU submission,
presentation waits and GPU work. Desktop software rendering cannot validate
Switch performance.

## [#19 — local preprocessing](https://github.com/looking-glass-project/LookingGlass/issues/19) and [#20 — per-level data](https://github.com/looking-glass-project/LookingGlass/issues/20)

The Switch-specific work includes the first-run path on SD storage, available
RAM, local icon tooling and the port's offline browser workflow. Check native
and browser output byte for byte on synthetic inputs. Test offline with all
network requests blocked and confirm that no game data leaves the device.
Keep the original packs usable if storage is full, extraction is interrupted
or one cached section fails validation.

For persistent caches, hash effective content after resolving overrides.
The desktop save fingerprint uses ZIP metadata and serves a different purpose.
Check versions, offsets, decompressed sizes, section hashes and total memory
before use. Test changed overrides, truncated files and restoration of a
moving world from a save. Measure texture, material, mesh, immutable collision,
audio and shader costs separately before choosing what to precompute.
Verify driver support before relying on shader binaries. Keep generated
game data out of downloadable packages.

## [#21 — frame pacing](https://github.com/looking-glass-project/LookingGlass/issues/21)

Record actual presentation intervals, refresh rate, swap interval and device
mode. Repeat a fixed route with the same actors and camera, including portals,
translucent effects, dynamic lights and animated materials. Report sample size,
warmup, median, slowest 1% mean and the single longest frame. A 30 FPS target
allows 33.33 ms per frame. Check for missed refreshes at 60 Hz too. Validate
visibility data before enabling any extra culling. Compare static batching,
lighting, material animation and UI atlas changes independently and preserve
draw order where blending depends on it.
