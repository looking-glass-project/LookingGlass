# Alice leg swing, spine/head controllers and walk speeds (native)

Reversed from fgamex86.dll `FUN_100b16b0` (Player controller update), `FUN_100a9ab0` (leg swing) and `FUN_100acec0` (bone controllers: 0 `Bip01 Head`, 1 `Bip01 Spine1`, 2/3 upper arms).

- Strafing plays the forward walk/run clip (alice_legs.st). The side-step look comes from the legs: with speed > 32 on the ground, the legs target `view yaw + clamp(travel yaw - view yaw, +-65)` (backward travel mirrors through 180 deg), swinging at g_legswingspeed 200 deg/s (x3 while travelling; x0.5/1/2 by distance), starting once the lag exceeds g_legtolerance 40 and clamped to g_legclamptolerance 65.
- The Spine1 controller twists the torso back by (view yaw - leg yaw) and bends by 0.75 x view pitch; the head takes the remaining 0.25 x pitch.
- pm.speed is the gait clip's travel per second x 1.25: walk 64.6, walk back 54.3 (43.4/51.7 of forward), strafe walks use the forward clip.

Port: `character.rs` `leg_swing`, `apply_view_controllers`; `movement.rs` `direction_ratio`.
