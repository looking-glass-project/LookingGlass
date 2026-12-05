# Workflow

## Repository and branches

- `periodicalpanda/LookingGlass-PS5` is the owner's personal fork of
  `looking-glass-project/LookingGlass` (upstream is out of scope).
- `ps5-port`: the active branch. All port work lands here.
- `pr/master`: a platform-neutral copy (no PS5/vendor code). Each fix on
  `ps5-port` is cherry-picked onto it as a separate commit with the same
  subject. Its hashes differ from `ps5-port`.
- `main` is untouched since 2026-11-08. `pr/1-*` to `pr/5-*` are an older
  stacked set prepared for upstream. `mods` holds "Hobby horse" commits that
  are on hold. Leave all of these alone.

## Rules from the owner (2026-12-05)

- Push only to `ps5-port` and `pr/master`. Never create or push any other
  branch, including a working branch your session environment asks you to use.
  (A stray branch like that already exists; the owner deletes such branches by
  hand, since the cloud proxy refuses branch deletes.)
- No pull requests. Commit and push directly.
- Fetch and rebase (or fast-forward) onto the remote branch before pushing;
  other agents push to the same branches in parallel. Do not rewrite history
  unless the owner approves it.
- Commit message: a plain subject and body describing the native evidence
  (function addresses, tik values), ending with only
  `Co-Authored-By: <model> <noreply@anthropic.com>`. No session links, project
  links or other assistant mentions, in messages or in files.
- History of both branches was rewritten once on 2026-12-05 to strip session
  links, so commit hashes quoted in older notes may be stale. Search by subject.

## Typical delivery

```
git fetch origin ps5-port pr/master
git checkout -B ps5-port origin/ps5-port
# edit, test, commit
git push origin ps5-port
git checkout -B pr-master origin/pr/master
git cherry-pick <ps5-port commit>
git push origin HEAD:pr/master
```

## Building and tests (Linux cloud container)

- Needs `apt-get install libasound2-dev libudev-dev pkg-config`.
- Tests: `cargo test --bin looking-glass` (add a test name filter while iterating).
- Baseline as of 2026-12-05: **37 tests fail on `ps5-port` before any of the
  recent work**, including 3 movement tests and
  `weapons::tests::first_person_projectiles_aim_at_eye_ray_without_spawning_beyond_a_wall`.
  Compare against that baseline instead of trying to fix them all.
- Some ignored tests read real game data: point `LOOKING_GLASS_TEST_DATA` at a
  pk3 containing the needed tiks/ska/wavs (used for the insane children work).
- `tools/check_source.py` has pre-existing failures: `ps5/sce_sys` pic0.dds,
  pic1.dds, snd0.at9 not allowlisted, icon0.png hash mismatch. Committed build
  output is guarded against, so do not commit miniquad/target output.
- The GitHub Actions API is blocked through the cloud proxy, so CI results are
  not visible from there.
