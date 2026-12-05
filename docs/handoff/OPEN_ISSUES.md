# Open issues and next steps

Ordered roughly by how much the owner has pushed on them.

## 1. Downhill slopes / wedging (open, owner reported)

- Owner: running down slopes is still bad. Repro clip: garden1 near
  (-1389, -1763). Alice wedges in a crease between a 0.98 floor and a 0.52 face
  (zero movement at speed ~200), and the ground probe flickers to air.
- Cause: a solid mound brush (trans1_1, 22 sides, bounds -2480..-1256 x,
  -2632..-1408 y, z -448..-192) has a 0.52 flank. Native runs straight down.
- Native step and slide logic is already ported, so another difference remains.
  Native's flatten in the steep nudge test (uses the previous tick's walking
  flag) is not ported; a quick try did not obviously help.
- **Undecided, ask the owner:** the port's player box is 30x30x56 with eye 48;
  native is mins -15,-15,0 maxs 15,15,64 (49 crouched), viewheight 58/45. Also
  native pmove max step is 50 ms vs the port's 8.3 ms. Both are big gameplay
  and camera changes and may explain the wedge.
- Next step: compare live with Cheat Engine on native at the same spot
  (origin, velocity, groundplane each frame) instead of more static guesses.

## 2. Alice's odd smile (open, cause unknown)

- Owner noticed a weird smile on Alice's face recently; not native. Not found.
  It may be related to head/spine tilt, or a facial/morph change in recent
  commits. Bisect recent `ps5-port` commits touching acting, facial or
  character code, and check `FACIAL.md`.

## 3. Earthquake shake consumers (partly open)

- Kick math is ported and checked live. Unconfirmed: kick rate, and whether all
  tiks with earthquake events (now parsed generally) look right in game.

## 4. Options mirror Alice proportions

- Live-check UIAlice3D values with Cheat Engine on the owner's (likely patched)
  native build; adjust only to measured values.

## 5. Insane children leftovers

- Not modelled: per-sound min_dist 128 for one-shots in every path, S1_End
  skip-path child anims.

## 6. Ice wand idle sound

- Current sound is the owner's chosen best match. If native audio capture ever
  shows otherwise, revisit.

## Parked

- Hobby horse (`mods` branch): on hold.
- Movement documentation or new movement tests only if native behaviour cannot
  be fixed by reversing.

## For every new bug

1. Find the native code or data first (Ghidra, `.tik`/`.cik`, shaders, live
   Cheat Engine). Note addresses in the commit message.
2. Port the exact values. Add a unit test where practical.
3. Run the affected tests and compare with the 37-failure baseline.
4. Push to `ps5-port`, cherry-pick to `pr/master`.
5. Tell the owner what changed and that it is unverified in game.
