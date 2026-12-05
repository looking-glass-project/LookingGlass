# Native reference: files, tools, addresses

## Where things are

- The owner's PC has the native game at `C:\Alice1`. Extracted game data
  (`.tik`, `.st`, `.ska`, shaders, sounds) is under `C:\Alice1\paks\`. The
  original 2011 binaries are in `C:\Alice1\Alice1\bin\` (`alice.exe`,
  `fgamex86.dll`, `cgamex86.dll`).
- Agents reach that PC through the remote device tools (folder access to
  `C:\Alice1`, Ghidra bridge, Cheat Engine bridge). The owner has to have the
  machine on and connected.
- Ghidra has `fgamex86.dll` open (server game logic). `cgamex86.dll` is the
  client game (effects, marks, view). `alice.exe` is engine/renderer/UI.
- The device VM has no disassembler library. To scan code yourself, stage the
  DLL into the cloud container (which has capstone) and disassemble there.
- Caveat: the owner's native install shows pillarboxed widescreen that the
  stock exe has no code for, so it is probably patched (VorpalFix or similar).
  Values read from the stock exe may differ slightly from what the owner sees.

## Cheat Engine tips

- The game must be unpaused for breakpoints to hit.
- Hardware breakpoints auto-continue and just log hits.
- fgamex86 load base varies per run (seen at 0x13820000); cgamex86 at
  0x30000000. Rebase Ghidra addresses (image base 0x10000000 for fgame).
- Pattern that worked: breakpoint on the fgame store, plus a watchpoint on
  cgame's copy of the field, to follow a value from server to view.

## Key addresses (stock 2011 build)

fgamex86 (base 0x10000000):

| Address | What |
| --- | --- |
| 0x1004a970 | PmoveSingle |
| 0x1004a5e0 | PM_GroundTrace (probe 0.25, walk normal 0.7, slick 0.98) |
| 0x100499d0 | PM_WalkMove |
| 0x10047950 | PM_SlideMove (flattens steep normals while walking, overbounce 1.001) |
| 0x10048090 | PM_StepSlideMove (31 unit step) |
| 0x1004a220 | player box: mins -15,-15,0, maxs 15,15,64 (49 crouched), viewheight 58/45 |
| 0x100b16b0 | Alice head/spine controllers (spine 0.75 x pitch; zeroed for default_angles anims) |
| 0x10044720 | PhantasmAttack Evaluate (mode 3 chain decal at 0x100448d8) |
| 0x1005e790 | Decal entity constructor |
| 0x1006d750 | tiki `earthquake` event |
| 0x100b82e0 | writes playerState damage_angles (earthquake kick) |
| 0x10015440, 0x100fe6e0 | demon melee swept box |
| 0x10011460 | actor idle chatter |
| 0x1002e260 | Idle::Evaluate |
| 0x10022c1d | ANIM_DONE cleared every think |

cgamex86 (base 0x30000000):

| Address | What |
| --- | --- |
| 0x3001bba0 | ET_DECAL draw -> CG_ImpactMark 0x3001e030 |
| 0x3001e540 | CG_AddMarks (marks live 10 s, fade over last 1 s) |
| 0x3002a090 | AnglesToAxis |
| 0x3001f360 | beam attach offset (world axes) |
| 0x30026b40 | view setup that subtracts damage_angles |
| 0x3001857b | clears tikiLoopSound on anim change |

alice.exe:

| Address | What |
| --- | --- |
| 0x434d70 | Anim_Random prefix match for `idle` |
| 0x4c66e0 | UIAlice3D::Draw (options mirror Alice) |
| 0x4c5d30 | UIAlice3D refdef (fov 30x30) |
| 0x4d2f30 | controls menu setup (alice.tik, zoom 0.5, idle_base_01) |
| 0x481c50 | ModelBounds |
| 0x15c820 | playerState netfield table |

## Lessons

- Shipped `.cik` files can differ from `.tik` text (commented lines are absent).
  Check both before deciding something "exists" natively.
- Several earlier fixes were wrong guesses later replaced by reversed values
  (eyestaff 0.666 orbit constant, fixed 10-40 s child chatter timer, screenshot-fit
  mirror Alice). Measure from screenshots only as a last resort.
- When a request is ambiguous ("the idle sound"), ask the owner which moment
  in game they mean before reversing.
