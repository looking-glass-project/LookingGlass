# Enemy coverage audit (first pass)

Method: for every `ai/*.st` file, list clips used by its states that no port source mentions, then find the state each belongs to and what enters it. Source: shipped state files and tikis. "Unreferenced" means the clip name appears nowhere in `src/`; the port may reach the same behaviour through an alias or its own clip names, so each item still needs a check against the enemy's module (the Duchess, for example, plays `walk` rather than `walk_normal`).

## Likely visible in combat (reachable states)
| Enemy | Missing clip(s) | Native trigger |
|---|---|---|
| Fungi | `pain_small`, `pain_medium`, `pain_large`, `death_slap` | PAIN state by damage size (small has 0.4 chance); slap death |
| Ladybug | `pain_left_acorn`, `pain_right_acorn`, `death_hit_acorn` | pain while approaching/returning to spline; death by acorn |
| Duchess | `walk_normal`, `walk_stop_scream` | APPROACH; WALK_SCREAM after 4 s at 0.4 chance |
| Jabberspawn | `alert_look`, `alert_sleep` | noise heard while awake/asleep, twitch to alert |
| Card guards | `run_2walk`, `walk_2attack`, `staffcock` | end of charge at range 180; attack ready at range 100; READY_STATE on enemy |
| Army ant corporal | `charge_1`, `death_gib1` | charge start beyond range 300; gib death |
| Army ant | `attack_2_2idle` | END_STAB after stab |
| Fish footman | `sword_out` | stage 1 ready/approach |
| Jabberwock | `fly_attack_dive_miss` | after a dive attack |
| Spider | `attack_pounce_air` | web-sling airborne |
| Queen 1 (big tent) | `fight_2_weak` | PAIN_TO_WOUNDED part state |
| Centipede | `attack_pseudocrush` (stages 1-3) | start-state only; verify whether staged states select it |
| Insane child (chase) | `walk_twitch` | 0.75 chance after 1 s in APPROACH_STAGE1 |

## Idle and flavour
Mad Hatter look-right trio (`stand_base_2_look_right`, `stand_looking_right`, `stand_look_right_2_base`, 20 % idle chance), Demon King `idle_pose`, White Rabbit `jump_standing`, grasshopper `jump_1` (long jump), Boojum `idle_head_detach` and `idle_to_fly`, Cheshire `walk_2sit`, Magma Man `ready_scream`.

## Other findings
- Duchess tik commands never used by the port: `damage_once_start/stop`, `damageenemy`, `tossplayer`, `letgo`, `weapon_anim`, `setframe`.
- State-name coverage was not used as evidence: the port does not mirror native state names.


## Follow-up: card guard / ladybug attack effects
- Heart guard `swipeon "swipered" tag_barrel3 tag_barrel 0.4` trails and `powerup_fire1/2` + `powerup_light` emitters now follow the clip events (commit e5eaf8f).
- Club `neck_blood`, ladybug `prj_acorn` and generic `Puppet` emitters were already driven by clip events; no change needed.
- `c_fungi` is not spawned by any shipped map, so its pain/death clip gaps are unreachable.
- Ladybug acorn explosion now spawns the native `fx_acorn_splode.tik` idle-clip effects (fire9 sprites + shockwave) instead of debug lines. Damage/knockback verified against native `FUN_100fb970` (RadiusDamage): linear `dmg * (1 - d/radius)`, line-of-sight trace; matches the port's 25 / 192 / 200 values.
- Card guard transition clips: club `run_2walk` (END_CHARGE) and `walk_2attack` (ATTACK_READY), diamond `walk_2attack` and `staffcock` (READY_STATE after alert) now play as holding states from the `.st` files. Spade/heart have none.
- Club/diamond guard attack data check against the tikis: state files request `pain`/`attack`, tikis define `pain1`/`pain2` and `attack1`/`attack2` (club melee 12 at frame 14 / 10 at frame 12), so a variant is picked at random; the port now does this for the club guard (both) and diamond (pain). `walk_2attack` carries its own server `melee` (club 10 at frame 7, diamond 1 at frame 6), now applied during the ATTACK_READY hold. The variant lookup lives in the engine executable, not `fgamex86.dll`, so it is inferred from the data (as with the snark and wildlife pain variants already in the port).
