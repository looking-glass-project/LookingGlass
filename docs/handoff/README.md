# Handoff: restoring native behaviour

Notes for whoever picks up the work of making this port behave like the native
2011 PC release of American McGee's Alice. State as of 2026-12-05.

| File | What it covers |
| --- | --- |
| [WORKFLOW.md](WORKFLOW.md) | Branches, push and commit rules, building and tests |
| [NATIVE_REFERENCE.md](NATIVE_REFERENCE.md) | Where the native files and tools are, key addresses, reversing tips |
| [STATUS.md](STATUS.md) | Per-area summary of what was ported, and what is verified or not |
| [OPEN_ISSUES.md](OPEN_ISSUES.md) | Open bugs, undecided questions and suggested next steps |

## Ground rules (most important first)

1. **Check native before changing anything.** Every fix should be backed by
   reversing (Ghidra on the shipped DLLs/exe, Cheat Engine on the running game,
   or the shipped `.tik`/`.shader` data). The owner rejects visual or behaviour
   changes that are guesses. If something is a best match rather than a proven
   native value, say so in the commit message and to the owner.
2. **Say what was not run in game.** Almost nothing here has been tested in the
   running port by an agent; the cloud container cannot run the game. Report
   each change as "unverified in game" until the owner confirms it.
3. Push only to `ps5-port` and `pr/master`. No pull requests, no new branches.
4. Commit messages end with only a `Co-Authored-By:` trailer. No session links
   or other assistant references in commit messages or files.

Existing subsystem notes live in `docs/*.md` (for example `MOVEMENT.md`,
`DICE.md`, `MIRRORS.md`, `KNOWN_ISSUES.md`); read the one for the area you touch.
