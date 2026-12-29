# Hark: design

Hark is a prototype of computer use by voice for Olo. A person says what
to do and an Olo screen does it. It started from a question on
29 December 2026: could Olo have something like OpenAI's Skydive (computer
use in the ChatGPT desktop app, announced 14 December 2026), and what would
it take? The prototype answers the part that decides whether it feels
fast: how long it takes from the end of a spoken command to the action.

## Why Olo can be faster than Skydive

Skydive sends a live video of the whole desktop to GPT-6.1 Terra, because
macOS and Windows can't tell a model what is on the screen any other way.
Olo can. Its rule that agents can read and drive everything a person can
gives every window a tree of widgets with roles and names, every app's
menu commands by name, and a signal for when the screen has settled. All
of it comes through `olo-screen` in about 2 ms. So Hark sends a model a few
KB of text instead of video, acts on names instead of pixel coordinates,
and for many commands needs no model at all.

## The way from a voice to an action

1. **Sound.** `mic.rs` records from the default PipeWire source while the
   person holds the key (in the prototype, between two presses of Enter).
   When Olo's voice service runs, that source is already echo-cancelled,
   denoised and levelled. The stream is inactive between recordings, so
   a waiting Hark wakes for nothing.
2. **Speech to text, on this computer.** `ear.rs` runs transcribe.cpp
   (the C++ library Carbon uses) with Cohere Transcribe 2 Nano, 528 MB,
   14 languages, loaded once and warmed up. A command of one to two
   seconds is written down in 50 to 90 ms on the M1 Pro's CPU
   ([MEASURED.md](MEASURED.md)). The screen is read while the person
   speaks, so that costs nothing afterwards.
3. **The fast path, no model.** `fast.rs` matches the words against what
   the screen offers: the focused app's menu commands, the focused
   window's widgets, the windows, the apps. "Save", "export to PDF", "click
   Refresh", "open Mail", "press seven", "scroll down" each become one
   action in well under a millisecond. It is built for precision: when it
   isn't sure, the model path takes the command.
4. **The model path.** `brain.rs` gives a model the words and the screen
   as text (the windows, the focused window's widgets without coordinates,
   the enabled menu commands, the app names) and a tool for each kind of
   action. Each tool call is done as soon as it has streamed in, and the
   screen after it goes back to the model until it calls `done`. With an
   Anthropic key it asks Claude (`claude.rs`, Anthropic's SDK); without
   one, it speaks the Responses API through Olo's Token Manager gateway, as
   Olo's own AI features do. Both go through the same tools, guard and
   actions.
5. **Holding back what can't be undone.** `guard.rs` names actions that
   send, delete, pay or sign out (by the menu label, the button's name, or
   the menu entry a key chord triggers). Both paths ask the person before
   doing them. This needs no model either: "Move to Trash" is a name in
   the tree.
6. **Acting.** `screen.rs` turns each action into an `olo-screen` command
   (`invoke`, `click --name`, `set`, `type`, `key`, `run`, `focus`,
   `close`, `scroll`).

Every command goes into `~/.local/state/hark/commands.jsonl`: what was
said, which path took it, what was done and the time of each part. The
misses show how much the fast path covers.

## Choices

- **An Agent Screen, never the person's own screen.** Olo's rules say
  agents work on screens of their own, and `olo-screen` only drives those.
  The person can watch the screen live in Agent Screens and take control.
  Driving the person's own screen is the main open question below.
- **A separate project that drives Olo through its documented interface.**
  Hark doesn't link Olo's crates. Building against them means a shared
  clone of Olo and several GB of build tree (as Carbon does), and the disk
  here has 15 GB free. Going through `olo-screen` also proves that the
  agent interface is enough.
- **Speech to text on this computer.** No sound leaves the machine, it
  works offline, and Nano is faster than any round trip to a server.
  Carbon already keeps these models and measured them on this laptop.
- **Claude with an API key, or the Responses API.** Olo's AI features use
  the Responses API through Token Manager's Codex accounts (`crates/ai`).
  This laptop's pool has no Codex account, so Hark also speaks Claude's
  Messages API with the person's own key. It doesn't use the Claude
  sign-ins in Token Manager: those are for Claude Code, and Olo stopped
  sending its own features through them on 27 October 2026.
- **A small model is enough for one command.** On one-step commands Haiku
  5.5, Sonnet 5.6 and Opus 5.6 chose about as well, each in about a second;
  Haiku costs a 35th of Opus (docs/MEASURED.md).
- **Precision over recall in the fast path.** A wrong action costs more
  than the model path's time.

## What a version in Olo would need

- **A key that works everywhere.** app_server would own a hold-to-talk key
  (the MacBook's F5 dictation key is mapped already, to microphone mute, in
  `crates/app_server/src/apple_keys.rs`). Letting go marks the end of
  speech exactly, so no silence detector adds its wait.
- **Driving the person's own screen,** with their input first: any real
  key or pointer movement cancels, Esc twice stops, as Skydive does.
  Remote Desktop already sends input into a live session
  (`crates/app_server/src/remote.rs`). Longer jobs could run on an Agent
  Screen and hand the finished window over (`olo-screen give`).
- **No 70 ms wait after each action.** `olo-screen`'s quick answer sleeps
  40 ms, then reads the focus every 30 ms until it holds still
  (`apps/screen/src/find.rs`, `after`). The input itself lands in a few
  ms; `invoke` answers in 4 ms. Linked into Olo, Hark would send the input
  and read the focus only when it needs it.
- **A home in the palette.** `olo-palette` already finds the front app's
  menu commands, apps, windows, settings and files from typed words. A
  spoken command is the same search, and the palette's index is a better
  fast path than Hark's own.
- **An overlay** showing that it listens, the words as they are written,
  and what it is about to press.
- **Streaming speech to text,** so the words are ready the moment the key
  is let go. Nano doesn't stream in transcribe.cpp today; at 50 to 90 ms
  it hardly needs to.

## Open questions

- Which model to use by default, and whether requests with several steps
  ("move the report to Invoices and open it") need a bigger one than
  one-step commands. Only first actions were judged so far.
- How to name a widget that has none, such as StyledEdit's text field: every
  model called it by its role, which `olo-screen` can't find.
- How well real Dutch is understood. The synthetic Dutch voice
  (espeak-ng) was misheard, with or without `HARK_LANGUAGE=nl`, but it is
  hard to understand for people too. Recordings of a person are needed.
- How much of what a person says the fast path covers. The journal will
  tell once Hark is used.
