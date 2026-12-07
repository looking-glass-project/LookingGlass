# Combat and movement checks for issue #10

These changes are on main after preview.4. Use matching
builds on both computers. The engine uses existing local files. This update
adds no game data to the installer.

Thanks to the reporters in [issue #10](https://github.com/looking-glass-project/LookingGlass/issues/10)
and to [periodicalpanda's investigation in PR #22](https://github.com/looking-glass-project/LookingGlass/pull/22)
for identifying the door trigger, ground support and lava placement problems.

| Report | Behavior to check |
| --- | --- |
| Castling entrance | Stationary guards leave the doors shut before the Queen scene. Walking or jumping actors and players still activate them. |
| Castling and Majestic Maze | Active guards and chess pieces spread out when crowded. Broad bodies can span multiple stair treads and ramps. Check narrow corners, drops and stacked floors. Scripted walks and leaps retain their paths. |
| Majestic Maze ambush | Triggered guards fall from the emitter under gravity. Save partway down and resume. |
| Caterpillar's Plot | On both triggers, the collision centre should rise clear of the lava. The body should step onto a low bank and cool on land. |
| Ranged hold | At a distance, check for a visible tether, movement restriction and a bounded turn toward its source. Cover or defeating the attacker should break the connection. Only the targeted player should turn. |
| Frozen small enemy | Check for a continuous outer layer that shrinks with the body. The previous fixed displacement could cross through the surface. |
| Defeat rewards | Drops become visible and collectible after the body disappears. The decay clock starts then. Both players retain their own pickups. |
| Damage effects | Look for brief droplets on damage and floor marks after damage or a fresh enemy award. Old saves and repeated network snapshots should not replay hits. |
| Death | Ordinary knockback should use collapse. A hard fall and running out of air select different clips. Landing should not restart a death already in progress. |

## Reproducible checks

Run `cargo test --locked` for the data-independent tests. For runtime checks,
use a separate working directory and pass `--data <base-folder> --no-audio`
to the built executable along with one flag per run. Keep the same working
directory for each write/read pair. These tests create local fixtures under
`private`.

- `--resident-check` checks placements, including both forest encounters across
  the four difficulties. Run `--magma-save-write` followed by `--magma-save-read`
  to test activation and continuation in different processes.
- `--wchess2-check` and `--wchess2-coop-world-check` cover scripted events and
  moving doors. `--hedge1-check`, `--hedge1-coop-check` and
  `--hedge1-coop-cast-check` cover escort, gate and cast behavior.
- `--wchess2-route-check` and `--hedge1-route-check` run the solo route drivers.
  The Maze driver returns to collect rewards after the bodies finish fading.
  It keeps normal difficulty, collision, health costs and escort checks.
- `--wchess2-coop-route-check` covers both leaders with and without scene
  skips. `--hedge1-coop-route-check` checks the paired escort, pressure plate
  and arrival in the next map with both players alive.
- `--keep-coop-check` exercises personal rewards across successive waves.
  Set `LOOKING_GLASS_SAVE_CASE=item-drop-` for `--save-check-write` followed
  by `--save-check-read` to check live, collected and expired items.

## Limits

The turn rate, wading depth, separation and surface effects are engine
approximations. The animation decision uses movement and breath state.
Crowd separation is local and does not guarantee a path around every obstacle.
Automated checks do not establish visual fidelity or cross-country network
performance. Follow-up comments about streaming freezes, audio, general door
interaction, other cutscenes and ice friction need separate reproduction.
