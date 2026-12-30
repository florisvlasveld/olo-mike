# Rules for agents working on Mike

Mike is a prototype of computer use by voice for Olo, the desktop at
`~/Projects/olo`. Floris asked for it on 29 December 2026, after a
brainstorm about OpenAI's Skydive. It was called Hark until 30 December
2026; the folder of this repository still is. `docs/DESIGN.md` has the design and the
open questions, `docs/MEASURED.md` the timings.

- **Never drive the person's own screen.** Mike acts on an Agent Screen
  (`olo-screen start mike`). Your shell has the person's
  `WAYLAND_DISPLAY`: start nothing graphical from it.
- **Never record the person's microphone** in a test or a check. Use the
  files in `tests/speech` (`tools/make-speech` makes them). `mike listen`
  is for the person.
- **Leave `~/Projects/olo` alone.** Read it; never build, branch or commit
  there (its `target/release` is offered to the person's session as an
  upgrade). Mike builds on its own and reaches Olo through `olo-screen`.
- **Try updates against the stand-in for GitHub only** (`MIKE_UPDATES_FROM`,
  `olo-app-update`'s example `github`), with `XDG_STATE_HOME` in a folder of
  your own: a Mike with a release in it asks the real one otherwise.
- **Leave Carbon's files alone.** Mike reads the speech models in
  `~/.local/share/carbon/models` and writes nothing there; its own models
  go in `~/.local/share/mike/models`.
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
- **The repository is public** (`florisvlasveld/olo-mike`), its history too.
  Push or release only when Floris says so, and look first for what is
  private in it: names, addresses, keys, recordings.
