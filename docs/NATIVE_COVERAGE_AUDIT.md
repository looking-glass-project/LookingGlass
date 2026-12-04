# Native coverage audit (first pass)

Method: tally script commands, state-file clip names and TIKI event commands from the shipped data, then flag names that appear nowhere in `src/`. A flag is a lead, not proof: the port hand-codes many scenes, so each item needs a check against its level or state. Regenerate with the script described in the project doc.

## Alice follow-up (done)
- Pain: `acting.rs` now picks `pain_front/left/right/water1/2` (small) and `pain_knockdown`/`pain_strong_left/right` (damage >= 23) by attacker direction, as alice_torso.st PAIN/SMALL_PAIN/BIG_PAIN.
- Rope: `rope_swing_forward/backward` while swinging with/against the view.
- Ledge: `hang_pain` (ledge_pain.ska) on half of the hits while hanging.
- False positives: `use_crank` (state USECRANK has no entering transition in the state files), `putawayweapon` (wep_switch is handled), `jacks_att_*`/`jbomb_att_2_*` (aliases of dice_att/knife_att files the port already plays), `weapon_not_ready`/`switch_to_knife` (aliases of ready.ska).

## Triage of confirmed gaps (clip exists in game data, no port code mentions it)
- Alice pain variants: `pain_strong_left/right/back/front`, `pain_knockdown` choose by hit direction; the port only has `pain_front`.
- Alice `use_crank` (+ start/middle/end clips), rope swing clips `rope_swing_forward/backward` and `hang_pain`.
- Alice weapon handling: `putawayweapon`, `switch_to_knife`, `weapon_not_ready`, jacks/bomb alternate attacks (`jacks_att_*`, `jbomb_att_2_*`).
- Enemies: fungi pain/death-slap clips, ladybug acorn hit clips, Mad Hatter look-right idles, Magma Man `ready_scream`, Jabberspawn `alert_look/alert_sleep`, centipede `attack_pseudocrush`, boojum head-detach.
- TIKI commands unused by the port: `weapon_anim`, `weapon_scale`, `damageenemy`, `tossplayer`, `letgo`.

## A. Script commands never mentioned in port source (count, maps)
- playsound x263: bishop_puzzle, centipede2_cinematics, fortress1, fortress1_cinematics, fortress2, funhouse
- ai_off x246: centipede1_cinematics, centipede2, centipede2_cinematics, document, fortress1, fortress2
- walkto_pathnode x115: centipede2_cinematics, garden1_cinematics, garden2_cinematics, grounds1, gvillage_rabbit, hatter1_cinematics
- ai_on x114: centipede1_cinematics, fortress2, funhouse, funhouse_cinematics, garden1, garden4
- followspline x78: centipede1, fortress1_cinematics, fortress2, garden1, garden1_cinematics, garden2_cinematics
- rotateYdownto x65: fortress1, fortress1_cinematics, fortress2, funhouse, funhouse_cinematics, gvillage_rabbit
- runto_pathnode x63: bishop_puzzle, centipede1_cinematics, fortress1_cinematics, garden1, garden1_cinematics, garden2_cinematics
- jumptoent x48: bishop_puzzle, knight_puzzle, rchess1, wchess1
- setenemy x45: centipede2_cinematics, fortress1_cinematics, garden1_cinematics, garden2_cinematics, gvillage_rabbit, pandemonium
- movetoent x44: fortress1_cinematics, fortress2, gvillage, pandemonium, wchess1, wchess2
- killthread x43: centipede1_cinematics, fortress2, funhouse_cinematics, grounds1_cine, grounds2, oldqlair
- watchenemy x42: centipede2_cinematics, fortress1_cinematics, garden1_cinematics, garden2_cinematics, gvillage_rabbit, pandemonium
- rotateXdownto x33: fortress1, fortress1_cinematics, fortress2, grounds1_cine, gvillage, hatter1
- rotateXupto x30: fortress1, fortress1_cinematics, grounds1_cine, hatter1, hatter1_cinematics, hatter2
- loopsound x30: centipede2_cinematics, facade_cinematics, fortress1_cinematics, fortress2, funhouse, funhouse_cinematics
- stoploopsound x27: centipede2_cinematics, fortress1_cinematics, fortress2, funhouse, grounds1_cine, hatter2
- takedamage x24: grounds2_cine, rchess1, wchess1, wchess2, wforest_cinematics
- bosslevel x24: bishop_puzzle, centipede2, funhouse_cinematics, grounds1, grounds1_cine, hatter2
- ai_dumb x23: grounds1, grounds2_cine, pandemonium, skool2, skool2_cinematics
- lightRadius x22: fortress1, fortress2, hatter1, skool1, skool2
- setframe x21: garden4, oldqlair, pandemonium, qlair, rchess1, wchess2
- turntoangle x20: bishop_puzzle, knight_puzzle, pandemonium, rchess1, wchess1
- openportal x19: fortress2, funhouse_cinematics, hatter1, hatter1_cinematics, pandemonium, skool1_cinematics
- lookat x18: centipede2_cinematics, fortress1_cinematics, jlair2_cine_pete, jlair2_cinematics, potears1_cinematics, potears2
- rotateZdownto x17: fortress1, fortress1_cinematics, fortress2, hedge3, oldqlair, potears3
- animonce x17: fortress2, oldqlair, qlair, rchess1
- nodamage x16: fortress2, funhouse_cinematics, garden2_cinematics, hatter1, rchess1, skool1
- killdemons x14: centipede2, fortress2, funhouse_cinematics, grounds1, hatter2, jlair2
- watchoffset x14: funhouse_cinematics, garden1_cinematics, garden2_cinematics, gvillage_rabbit, pandemonium, potears1_cinematics
- gethealth x13: centipede2, funhouse_cinematics, grounds1_cine, jlair2_cine_pete, jlair2_cinematics, potears3
- getorigin x10: centipede2, oldqlair, potears2, qlair
- setpostthink x10: oldqlair, qlair
- closeportal x10: funhouse_cinematics, hatter1, pandemonium, skool1_cinematics, wchess1, wforest
- useobject_reset x9: fortress2
- altarattach x8: skool2_cinematics
- lightOff x6: hatter1
- camerafov x6: funhouse_cinematics, jlair1_cinematics
- altardetach x6: skool2_cinematics
- solidmask x6: skool2_cinematics
- playerclip x6: skool2_cinematics
- altarhide x6: jlair2_cine_pete, jlair2_cinematics
- turnspeed x4: wchess2
- allowhangback x4: wchess2
- inanimate x4: oldqlair, qlair
- setidlethread x4: wchess1
- electrocute x4: hatter1
- chesspuzzle x4: bishop_puzzle, knight_puzzle
- walkto_entity x3: potears3, skool1_cinematics
- lightRed x3: hatter1
- lightGreen x3: hatter1
- lightBlue x3: hatter1
- lightOn x3: hatter1
- aaccelX x2: utemple
- stop_motion x2: utemple
- inqueen2 x2: oldqlair, qlair
- icebreathe x2: garden4
- resetslave x2: tower2
- runto_entity x2: garden2_cinematics, potears1
- swimsinwater x1: utemple
- hasmockturtleshell x1: utemple

## B. Clip names in state files not mentioned in port
- alice_legs.st (2): stand01_2_ready, walk_nowep_
- alice_torso.st (15): hang_pain, jacks_att_1, jacks_att_2, jbomb_att_2_alt, jbomb_att_2_prim, mallet_att_1_prim, pain_strong_left, pain_strong_right, putawayweapon, rope_grab, rope_swing_backward, rope_swing_forward, switch_to_knife, use_crank, weapon_not_ready
- c_armyant.st (1/16): attack_2_2idle
- c_armyantcorp.st (2/13): charge_1, death_gib1
- c_boojum.st (2/8): idle_head_detach, idle_to_fly
- c_centipede.st (1/20): attack_pseudocrush
- c_cheshire.st (1/7): walk_2sit
- c_demonking.st (1/15): idle_pose
- c_duchess.st (2/14): walk_normal, walk_stop_scream
- c_fishfootman.st (1/11): sword_out
- c_fungi.st (4/8): death_slap, pain_large, pain_medium, pain_small
- c_insanechild_chase.st (1/7): walk_twitch
- c_jabberspawn.st (2/23): alert_look, alert_sleep
- c_jabberwock.st (1/23): fly_attack_dive_miss
- c_ladybug.st (3/15): death_hit_acorn, pain_left_acorn, pain_right_acorn
- c_madhatter.st (3/22): stand_base_2_look_right, stand_look_right_2_base, stand_looking_right
- c_magmamen.st (1/19): ready_scream
- c_queen1_bigtent.st (1/6): fight_2_weak
- c_spider.st (1/20): attack_pounce_air
- c_whiterabbit.st (1/11): jump_standing
- cardguard_club.st (2/12): run_2walk, walk_2attack
- cardguard_diamond.st (2/15): staffcock, walk_2attack
- grasshoppertea.st (1/5): jump_1

## C. TIKI frame/entry commands not mentioned in port
- weapon_anim x17: alice.tik, c_duchess.tik
- weapon_scale x12: alice.tik
- loopsound x5: alice.tik
- damageenemy x3: c_duchess.tik
- tossplayer x2: c_duchess.tik
- deactivateweapon x2: alice.tik
- cleartarget x2: alice.tik
- malletattack x2: alice.tik
- jacksattack x2: alice.tik
- letgo x1: c_duchess.tik
- damage_once_start x1: c_duchess.tik
- damage_once_stop x1: c_duchess.tik
- setframe x1: c_duchess.tik
- activatenewweapon x1: alice.tik
- icewandattack x1: alice.tik
- eyestaffskyattack x1: alice.tik
- usestuff x1: alice.tik