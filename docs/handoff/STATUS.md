# Status by area (2026-12-05)

"Unverified" means the change compiles and has unit tests where noted, but
nobody has confirmed it in the running port against native. Hashes are
`ps5-port` / `pr/master`.

## Eye Staff — mostly verified against native values

- Matches fgamex86: beam damage 5/tick, knockback 5, range 2000, will 0.4/tick
  primary and 1/tick alt, 2.15/2.3 s charge events, alt 5.0 s cap (strict >),
  comet schedule `5 + i*0.333 s` for `i < hold*3`.
- Beam strands (dfd776a / fd925a9): pieces i<2 offset `(sin a*5, 0, cos a*5)`,
  `a = i*3.1 + time*6`, added in world axes (rigid shift in world X/Z, no
  bulge). Primary Bone01 scale = trace fraction*10*1.5. Native has 5 fx_beam
  pieces but 3-4 are `+nodraw`, so 3 visible, same as the port.
- Added native charge splash, spiral fx_wave (dies at impact), card_impact_decal
  scorch (radius 300). All eyestaff particles use `engine_sprite_size()`; the
  old resize/attenuate hack is gone. Removed non-native charge shrink, extra
  ribbon and 4 Hz pose twitch.
- In-game look: unverified by agents.

## Insane children (skool1) — ported, unverified in game

- `src/npc/pupil.rs`, `school/theatre.rs` (`child_sounds`). Commits cace677,
  d3b4e0a / e38d87a.
- IDLE plays Anim_Random over idle, idle01-06 (weighted; idle02-06 carry cries
  at .6/128). Idle loops whole cycles until first cycle end >= 4 s, then TICK
  (50%) or SWIPE once, back to IDLE.
- Chatter: first time random(20); when due, 10% roll; miss retries in
  1+random(2) s; hit plays snd_idle1-3 and holds length+4+random(5). Skipped
  while path following or with an enemy. Only brain/muzzle/spikes/vise tiks
  have snd_idle aliases.
- Sound radius 128 and skipped-theatre final clips added in d3b4e0a.

## Options menu mirror Alice — ported, proportions uncertain

- 22353b0 / 4fd360e. From `alice.exe` UIAlice3D: fov 30x30, zoom 0.5,
  idle_base_01 then idle_stand_rocktoes, origin from TIKI bounds, yaw 180,
  two lights (steady + lightning noise), head follows the pointer.
- Uncertain: the owner's native is likely a patched widescreen build, and
  proportions measured from their clip did not fully match the 4:3 values.
  Settle with Cheat Engine while the native options menu is open.

## Movement and slopes — partly ported, still wrong

- Ported: ground probe 0.25, kickoff rule, Quake air accel 2.0, walk normal
  0.7 and crease test, 0.125 clip epsilon, StepSlideMove (6146806, 31 up/down,
  no progress test), SlideMove plane loop (da02b56).
- Still broken: see OPEN_ISSUES.md (garden1 downhill wedge, player box size).

## Demon Dice / Demon king — ported, partly unverified

- Summon solid to Alice and enemies, shadow, tiki emitters and loop sounds
  (108d765). King dlight 300 units (0.5 0.1 0.1) (31d8b31). King state machine
  range tests (e047324). Melee uses native swept box (3b05c77, `melee_reaches`
  in `src/dice.rs`).
- Earthquake (7d83cf2 / 1ef987b): tiki `earthquake mag dur [radius] [decay]`,
  magnitude scaled by `1 - max(0, dist-50)/radius`, decay takes mag/(dur*10)
  every 0.1 s; view kick x,y = rand(-1,1)*mag*2, z = rand(-1,1)*mag*3 degrees
  (pitch, yaw, roll) subtracted from the view. Live native check: footsteps give
  mag about 0.12 (walk .15, run .5, run_attack1c 1.5, radius 2000).
- Unverified: 20 Hz kick rate (assumed server frame), sign of the kick
  (symmetric, likely irrelevant), and that other tiks' new earthquake events
  behave right.

## Ice wand idle sound — best match, not native

- Native has no wand idle sound: `loopsound icewand_idle.wav` is commented out
  in w_icewand.tik and absent from the .cik, and cgame clears the loop on anim
  change.
- The owner meant the wand_idle1 gesture where the wand streams ice. The port
  loops the wand `fire` anim's `icewand_fire.wav .6 384` while the wand is
  attached (70075ff / ebbf27e). The owner chose this; it is a guess, not
  confirmed against native audio. An earlier always-on icewand_idle restore
  (eea5ba1) also exists.

## Phantasmagoria ice chain decal — ported, unverified in game

- 6af8c31 + dde28da / ede7f1b + 64b4d65. Chain trace ending on the world spawns
  `boojum_impact_decal` (ice_splotch.tga) radius 24 at the endpoint; actor hits
  spawn fx_iceball instead. Mark lives 10 s, fades last 1 s, alphaFunc GE128
  (erodes rather than turns translucent), native CG_ImpactMark axes.

## Alice head/spine during idles — ported, unverified in game

- 863aa9c / 89aa40a, `Acting::default_angles` in `src/acting.rs`, used in
  `src/character.rs`. Native zeroes head and spine view controllers when the
  legs anim has tik flag `default_angles` (all idle, gesture, talk, weep and
  weapon-idle clips). Spine pitch is 0.75 x view pitch, head gets the rest.

## Earlier lighting/render work (before this handoff, see git log)

Native actor ambient cube, per-vertex dlights, skinned normals, per-stage colour
generation, removed 0.18 vertex light floor, camera portal clipping. Covered in
`RENDERING.md` and the commit messages.
