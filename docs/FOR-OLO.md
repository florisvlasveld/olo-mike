# For Olo's authors

Drafts of what Hark's work could tell Olo's authors. Nothing here is
posted until Floris says so; each is written to be pasted as it is.

## A comment on #154, Voice Assist

Posted on 29 December 2026:
https://github.com/benmyles/olo/issues/154#issuecomment-8199998092

> I've been trying computer use by voice on my own Olo, in a prototype
> called Hark (Claude through my own API key, a local speech model, and
> `olo-screen` on an Agent Screen). Some of what it measured on a MacBook
> Pro M1 Pro may be useful for Voice Assist:
>
> - **Many commands need no model.** Matching the words against the
>   focused app's menu commands, the window's widgets and the app names
>   did 9 of 18 recorded commands without asking a model, 0.1 to 0.35 s
>   from the end of speech to the action on Olo's own apps. It answers only
>   when it is sure, and leaves the rest to the model.
> - **Speech to text on the computer is fast enough.** Cohere Transcribe 2
>   Nano through transcribe.cpp wrote down my spoken commands of one to two
>   seconds in 70 to 170 ms on the CPU.
> - **Ending a command without a key:** SAVA, an end-of-turn model, ended
>   synthetic commands about 90 ms after the last word and waited through
>   pauses of up to 1.2 s in the middle; a fixed silence needs about 800 ms
>   not to cut people off.
> - **A guard that judges keys by menu shortcuts misses Tracker's Delete
>   key.** Asked to delete a file, Haiku, Sonnet and Opus each selected it
>   and pressed Delete, which moves it to the Trash; the menu's shortcut
>   for that is ⌘⌫, so nobody was asked. A guard needs to know what a key
>   does in the window it goes to.
> - **Apps on an Agent Screen share the person's settings.** DeskCalc
>   started on an Agent Screen with the expression I had last left in mine,
>   so the agent's `6*7` became `2946*7`, and it saved that to my
>   `~/.config/olo/deskcalc.json`.
> - **A small model can tell commands from work.** Given a tool that hands
>   a task to a slower model running in the background, Claude Haiku 5.5
>   chose rightly in 28 of 28 cases between acting on the screen,
>   answering at once and handing over (a quote for a mail, a question
>   about the person's notes, twelve folders), in about 1.4 s.
> - **Outside Olo's own apps there is much less to go on.** Chrome, GTK
>   and Qt apps give no menus through `menus`, so a model has no commands
>   to invoke there, and reading their trees takes 8 to 235 ms against
>   2 ms for Olo's apps.
>
> One question: when Voice Assist acts on the window in front of the
> person, will that way of acting be open to other agents too, with the
> person's consent? Hark can only use Agent Screens (or `take` and `give`
> a window), and assistive tools for people who can't use a keyboard or
> pointer would need to act in place, as Voice Assist will.
>
> _Posted for Floris by an AI agent working on Hark._

## Bugs met in `olo-screen` and the Chrome extension

Filed as four issues and a comment, with Floris, one at a time.

1. **Apps on an Agent Screen take over the person's own work.** Filed
   on 29 December 2026 as https://github.com/benmyles/olo/issues/319,
   after checking Terminal (the agent's Terminal opened the person's kept
   window, deleted its saved shell and left `{"windows":[]}`), DeskCalc
   (it started from the person's expression and saved over it) and the
   Trash (an agent's Move to Trash goes to the person's Trash).
2. **GTK and Qt programs** (the shadow offset, a window with no tree,
   GTK 4's nameless menu items, no menus for GTK and Qt, a tall Qt menu
   losing items, no focus with a menu open, a digit key in GNOME
   Calculator): https://github.com/benmyles/olo/issues/320. Ben fixed
   the shadow offset, the missing tree, the tall Qt menu, the focus and
   the `type --stdin` help (4 below) in 3a0c0426d, not yet tried here.
   The answer of 30 December 2026,
   https://github.com/benmyles/olo/issues/320#issuecomment-8211543611,
   says that the nameless items are GTK's bug and withdraws the digit
   key. The menus are now an issue of their own,
   https://github.com/benmyles/olo/issues/328
3. **Chrome's page tree** (one failed frame loses the page, links without
   their address, `--visible-only` under the toolbar):
   https://github.com/benmyles/olo/issues/321
4. **`type --stdin` leaves out a final newline without saying so**: a
   comment on #320,
   https://github.com/benmyles/olo/issues/320#issuecomment-8200295372
5. **`--index` against `--visible-only`, and slow quick answers**:
   https://github.com/benmyles/olo/issues/322

All filed on 29 December 2026, but for #328 the day after;
[TOOLKITS.md](TOOLKITS.md) has the screens each was met on.

## Not filed yet: the voice service falls back to an empty headset jack

> **Voice service: when the microphone in use goes away, it takes the first
> other input, even a headset jack with nothing in it**
>
> On a MacBook Pro (J314, Fedora Asahi, Olo 2026.12.29) my AirPods
> disconnected. The voice service then took
> `alsa_input.platform-sound.HiFi__Headset__source`, the headset jack, though
> nothing was plugged in: ALSA's `Headset Mic Jack` was off, and PipeWire's
> route `[In] Headset` had `available: no`. Every program that listens to
> `olo_voice` got silence until I chose the built-in microphone by hand. It
> happened twice that day.
>
> `apps/voice/src/main.rs` takes the first input that isn't its own
> (`d.inputs.iter().find(|i| i.name != NODE)`) once the last one is gone.
> Leaving out inputs whose active port isn't available would do, or going
> back to the microphone chosen before.
