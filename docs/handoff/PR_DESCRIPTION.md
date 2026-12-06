# Native-behaviour fixes: weapons, enemies, Alice, lighting, movement and menus

This branch brings the port closer to the original PC game. Almost every change
takes its values from the shipped game data (`.tik`, `.cik`, `.st`, shaders,
maps) or from reversing the original binaries (`alice.exe`, `fgamex86.dll`,
`cgamex86.dll`) in Ghidra, with some timings measured live with Cheat Engine.
Function addresses and the source of each value are in the commit messages.

PS5-specific code, Vulkan-only options, gyro and vendored backend code are not
part of this branch.

The branch also contains the commits already proposed in #12 to #15. If those
merge first, this diff shrinks to the remainder.

## How to read the "verified" notes

- **Native values**: the numbers or logic were read from the original data or
  binaries and ported as they are.
- **Checked live**: the result was compared against the running native game.
- **Unverified in game**: it builds and has unit tests where noted, but nobody
  has confirmed the result in the running port against native yet.

Unless a section says otherwise, the work is "native values" and the in-game
result was not confirmed against native.

## Eye Staff

- Beam damage 5 per tick, knockback 5, range 2000, will 0.4 per tick primary and
  1 per tick alt, charge events at 2.15 and 2.3 s, alt 5.0 s cap (strict >),
  comet schedule `5 + i*0.333 s` for `i < hold*3`. **Checked against
  fgamex86.**
- Beam strands: pieces i<2 are offset `(sin a*5, 0, cos a*5)` with
  `a = i*3.1 + time*6`, added in world axes (cgamex86 0x3001f360). Primary
  Bone01 scale is trace fraction * 10 * 1.5. Native has 5 fx_beam pieces with
  3-4 `+nodraw`, so 3 visible, as in the port.
- Added the missing native charge splash, the spiral fx_wave (dies at impact)
  and the card_impact_decal scorch (radius 300 from `impactmarkradius`; marks
  live 10 s and fade over the last 1 s, as cgamex86 CG_AddMarks).
- All eyestaff particles use engine sprite sizing; the old resize/attenuate
  workaround, the non-native first-person charge shrink, the extra beam ribbon
  and a 4 Hz pose twitch are removed.
- In-game look: unverified.

## Demon Dice and the demon king

- Thrown dice: native bounce physics, throw velocities (lock lob, 0.2-speed side
  dice), landing smoke, reticle range/slope lock, enemy acquisition and 30 s
  target memory, pentagram size and HUD icon by dice count.
- Rift: native opening delay, fx_rift opening/fullsize, 400-unit white light
  flickering at 20 Hz with `demonportal_lighting`, light ends at 4.9 s, vortex
  close sound at 5.0 s, 10 s rift lifetime (measured), dice removed 3 s after
  opening, the summon steps out 3.0 s after the rift opens.
- Summon: solid to Alice and enemies, projected shadow, tiki emitters and loop
  sounds.
- Demon king: tiki dlight (300 units, colour 0.5 0.1 0.1), the native state
  machine's range tests after melee, charge and ranged attacks, and the native
  swept-box melee hit test (tag or origin start, event reach, autoaim, shortened
  by the world).
- Earthquake: the tiki `earthquake mag dur [radius] [decay]` event, magnitude
  scaled by `1 - max(0, dist-50)/radius`, decay of `mag/(dur*10)` every 0.1 s,
  and the view kick (pitch/yaw `rand(-1,1)*mag*2`, roll `rand(-1,1)*mag*3`
  degrees). **Magnitudes checked live** (walk .15, run .5, run_attack1c 1.5,
  radius 2000). Unverified: the 20 Hz kick rate and that every other tik with
  an earthquake event looks right.

## Phantasmagoria

- Ice chain: a chain trace that ends on the world spawns `boojum_impact_decal`
  (ice_splotch.tga) with radius 24 (fgamex86 PhantasmAttack mode 3); actor hits
  spawn fx_iceball instead. The mark lives 10 s, fades over the last 1 s, uses
  alphaFunc GE128 and the native CG_ImpactMark axes. Unverified in game.
- Hunts for 30 s after losing sight; mana drain and chain without a facing or
  cooldown gate (c_phantasm.st).
- Mana drain uses the original fx_metagas tag emitter at the victim, streaming
  back toward the phantasm (PhantasmAttack mode 1, measured with Cheat Engine).
- Regression test for the death flow against native timing.

## Insane children (skool1)

- IDLE plays Anim_Random over idle and idle01-06 with the native weights;
  idle02-06 carry their cries at .6/128. Idle loops whole cycles until the first
  cycle end after 4 s, then TICK (50%) or SWIPE once, then back to IDLE.
- Chatter: first time random(20); when due, a 10% roll; a miss retries in
  1+random(2) s; a hit plays snd_idle1-3 and waits length+4+random(5). Skipped
  while path following or with an enemy.
- Authored footstep, fidget and swipe sounds, 128-unit sound radius, and the
  final clips of the skipped theatre sequence.
- Unverified in game. Not yet modelled: per-sound min_dist 128 for one-shots in
  every path, and the S1_End skip-path child anims.

## Ice wand

- Sprites sized like the original engine (scalerate adds to scale), idle mist,
  and a small ease from gestures into idle_base_01.
- Sound during the wand_idle1 gesture: the port loops the wand `fire` anim's
  `icewand_fire.wav .6 384` while the wand is attached, and restores the cut
  `icewand_idle.wav` loop (vol .3). **Not native**: the native game has no wand
  idle sound (`loopsound icewand_idle.wav` is commented out in w_icewand.tik
  and absent from the .cik, and cgame clears the loop on anim change). This is
  a deliberate restoration of cut content and a best match, not a fidelity fix.
  Happy to drop it or put it behind an option.

## Alice

- Head and spine: native zeroes the head and spine view controllers while the
  legs anim has the tik flag `default_angles` (all idle, gesture, talk, weep and
  weapon-idle clips). Spine pitch is 0.75 x view pitch, the head gets the rest
  (fgamex86 0x100b16b0). The port previously ignored the flag. Unverified in
  game.
- Native idle camera (frontright), third-person camera (90-unit pivot,
  full-pitch arm, no shoulder offset, 76-192 range), lock-strafe control with
  backward gaits and a `cg_lockstrafe` toggle, and backward gait clips driven
  by their -X travel.
- Walk/run speeds 52/173 from the deltadriven anims, pain clips chosen by hit
  direction and damage (alice_torso.st), death animation chosen like the
  original DEATH state, rope swing and `hang_pain` clips.
- Projected silhouette shadow like the original projectionShadow; enemies and
  model actors cast projected shadows like CG_ModelAnim (every tik without
  `noshadow`).
- Looking-glass pickup plays the original admiring clip with control locked,
  camera close-in, shine layers and the delayed shine/poof.
- Mirrors reflect Alice.

## Movement and collision

Native pmove pieces from fgamex86:

- Ground probe 0.25 units (PM_GroundTrace), native kickoff rule (rising and
  more than 10 u/s off the floor), Quake air acceleration (accel 2.0).
- Walkable normal 0.7, crease test, steep planes act as walls while walking.
- 0.125 box-vs-brush clip epsilon.
- PM_StepSlideMove: 31-unit step up and down, no progress test, steep landing
  rejected.
- PM_SlideMove plane loop while walking (ground plane first, 0.1 threshold,
  crease and triple-plane stop).
- Ground probes report the floor when the box also touches a steeper face.
- Ice: friction, acceleration and top speeds measured from the PC game, only on
  maps with real ice/snow floor textures.
- Lava is not swimmable.

**Still open**: running down some slopes (garden1 near -1389, -1763) still
wedges Alice in a crease where native runs straight down. Two larger
differences remain unported and may explain it: the player box (port 30x30x56,
eye 48; native -15,-15,0 to 15,15,64, viewheight 58) and the pmove step
(native 50 ms max vs the port's 8.3 ms).

## Lighting and rendering

- Native entity lighting (alice.exe FUN_004a5ce0 ambient-cube branch): world
  ambient plus minlight, sun when the ray reaches sky, the lights of up to four
  leaves around the bounds, per-face 255 clamp keeping hue.
- Per-vertex dynamic lights whenever the frame has any dlight, as alice.exe
  FUN_004a5ac0 does; tik `additive` dlights screen-blend.
- Lightgrid model shading with dlights feeding the directed term
  (FUN_004a6180 / FUN_004a6640), removed the 0.18 vertex light floor.
- Skinned normals rotated by bone matrices like alice.exe FUN_0049fc10.
- Lightmaps at 1x (`r_mapOverBrightBits 0`), linear distance fog from 0 to the
  far plane like the original GL fog, camera portal clipping.
- Engine sprite sizing (half texture width x scale) for blood, waterfall spray,
  Mock Turtle bubbles, card guard spurts, weapon altar sprites and others that
  were 4x oversized; additive sprites with zero alpha draw like GL_ONE GL_ONE.

## Blood and hit effects

- Native hit blood for every enemy, spray lasting 0.45-0.5 s, Alice's hurt burst
  from her chest at scale 1.0.
- Decals: native ray trace from the entity origin, radius
  `s * clamp(dmg/30, 0.3, 2) * (1+rand)`, 50% chance, ±20 offset, 9 s opaque
  plus 1 s fade, the native unlit alpha-blend material. The invented death
  puddle is removed.
- Pain sounds only when the pain state is entered.
- Water-entry splash with the splash.tan crown and engine-sized bubbles.

## Enemies and bosses

- Card guards: hunting like the original AI scripts, real walk/run speeds, keep
  hunting after losing sight, no running in place, drops built with the
  authored grow clip and collectable after frame 40 with its effect and sound.
- Chess pieces, card guards: planned detours around obstacles.
- Every enemy is solid to Alice and to each other, separated by its own radius.
- Duchess: route over the level's info_pathnode graph, opaque native
  afterimages, native bite camera and Alice's held struggle, head and arm swell
  controllers, hearth fire and bursts, held shake for the whole grab.
- Magma Man: visibility, skin, alpha stages, lava fire, climbing out of pits,
  sight from head height.
- Evil mushroom: original SuckEnemy pull, 2.25 s Digest swallow and spit to the
  authored target at 350 u/s for 24 damage.
- Boojum scream cones, Centipede, Mad Hatter, Ice and Magma Man AI work from
  their state files, spider poison spit aimed along tag_mouth, jacks/cards/
  mallet emitters orbiting the tracked enemy, creature animation sounds
  precached at level load.

## Levels and scripted scenes

- Garden1 intro: the native fake actor's measured launch arc.
- Clockwork opening: oscillator buttons and whirler animate.
- skool1: elevator arms and braces drawn, bookshelves fall in the scripted
  direction.
- Duchess arena: the original's rotate axes for the secret door, well doors,
  lever and fireplace bars; Checkmate water wheel axis; Dormouse beam wand.
- Centipede's Sanctum slide, Hollow Hideaway waterfall spray, Prop skins that
  draw `$whiteimage` load (fixes a startup failure).
- A general script machine for the level scripts' commands.

## Menus, HUD and options

- Options menu mirror Alice from alice.exe UIAlice3D: fov 30x30, zoom 0.5,
  idle_base_01 then idle_stand_rocktoes, origin from the TIKI bounds, yaw 180,
  two lights (steady plus lightning noise), head follows the pointer, full
  vertex colour (no map, so no actor cube or level dlights). Uncertain: the
  proportions measured from a widescreen native build did not fully match the
  4:3 values.
- Settings-menu lightning flicker and thunder, scrolling candle smoke, wick
  pulse, each button's original hover and click sounds, menu music, Load/Save
  paging and delete, original console title screen.
- Optional VorpalFix-style console HUD position and ornate widescreen side
  border (read from the player's own game data).
- FPS counter (Off/On/Detailed/Debug) with per-section CPU timings and a
  movement debug row.
- Loads the remaster's misspelled character texture folders.

## Performance

- Skip per-frame vertex rewrites for static world batches, cheaper world
  drawing, staggered puff world traces on torch-heavy maps.

## Tests

- Unit tests were added alongside many of these changes. Some ignored tests
  need real game data via `LOOKING_GLASS_TEST_DATA`.
- `cargo test --bin looking-glass`: **37 tests already failed before this work
  started**, including 3 movement tests and
  `weapons::tests::first_person_projectiles_aim_at_eye_ray_without_spawning_beyond_a_wall`.
  This branch was compared against that baseline, not brought to zero.
