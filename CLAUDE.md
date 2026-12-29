# Rules for agents working on Hark

Hark is a prototype of computer use by voice for Olo, the desktop at
`~/Projects/olo`. Floris asked for it on 29 December 2026, after a
brainstorm about OpenAI's Skydive. `docs/DESIGN.md` has the design and the
open questions, `docs/MEASURED.md` the timings.

- **Never drive the person's own screen.** Hark acts on an Agent Screen
  (`olo-screen start hark`). Your shell has the person's
  `WAYLAND_DISPLAY`: start nothing graphical from it.
- **Never record the person's microphone** in a test or a check. Use the
  files in `tests/speech` (`tools/make-speech` makes them). `hark listen`
  is for the person.
- **Leave `~/Projects/olo` alone.** Read it; never build, branch or commit
  there (its `target/release` is offered to the person's session as an
  upgrade). Hark builds on its own and reaches Olo through `olo-screen`.
- **Leave Carbon's files alone.** Hark reads the speech models in
  `~/.local/share/carbon/models` and writes nothing there; its own models
  go in `~/.local/share/hark/models`.
- **Build in release only** (`cargo build --release`, `cargo test
  --release`): one build tree on a tight disk, and the numbers that count.
  Check `df -h /` before a build that adds dependencies.
- **Model calls cost money.** Tests use stand-in servers. A real model is
  called only when the person has said yes to it, and keys never go in a
  log, a command line, a test or a commit.
- **Measure what you claim.** Timings go in `docs/MEASURED.md` with how
  they were taken.
- **Write as Olo does**: plain words, no em or en dashes in prose, the
  humanizer skill's rules (`~/Projects/olo/CLAUDE.md`, "Writing in Olo").
- No GitHub repository, push or release until Floris says so.
