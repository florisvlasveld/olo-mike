# For Olo's authors

Drafts of what the work on Mike (Hark until 30 December 2026) could tell Olo's authors. Nothing here is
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

Filed as six issues and a comment, with Floris, one at a time.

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
6. **The voice service falls back to an empty headset jack** when the
   microphone in use goes away, so programs that listen to it hear nothing:
   https://github.com/benmyles/olo/issues/330

All filed on 29 December 2026, but for #328 and #330 the day after;
[TOOLKITS.md](TOOLKITS.md) has the screens each was met on.

## Not sent yet

**A running Agent Screen's size.** app_server can change it
(`OLO_HEADLESS_RESIZE=1`, then `ConfigureOutput`), and that works well for
showing an Agent Screen on the whole of a display, pixel for pixel. But
`olo-screen start` has no option for it, and `Screen`'s `width`, `height`
and `scale` stay what they were at the start. So `olo-screen` refuses clicks
past the old size (`in_sight`) and `--crop` cuts at the wrong place. Mike
sets the variable itself and writes the new size in the screen's file. A
command of Olo's own would be better, such as `olo-screen size NAME WxH
[--scale N]`.

**No history for an Agent Screen, for who wants none.** Written on 30
December 2026, to be pasted as an issue of its own:

> **Let people turn an Agent Screen's history off**
>
> Olo keeps a history of each Agent Screen: what the agent did, with
> pictures of what was on the screen. Preferences ▸ AI sets how long (30
> days unless changed) and how much (512 MB a screen), but a day is the
> shortest, and there is no way to keep nothing.
>
> An agent often has private things open: mail, a bank's page, a chat. An
> app that an agent is told to stay out of is in the pictures too when it
> is open there. Someone who wants none of that kept can only clear it by
> hand afterwards, with `olo-screen stop NAME` and `olo-screen history NAME
> --clear`.
>
> What would help, the first most of all:
>
> - **Off** as a choice beside the days in Preferences ▸ AI, under Agent
>   Screens. Nothing is recorded from then on, and Olo asks whether to
>   delete what is there.
> - **For one screen:** `olo-screen start NAME --no-history`, so that a
>   program that uses a screen of its own can offer the choice in its own
>   settings. I'd use it in [Mike](https://github.com/florisvlasveld/olo-mike).
>
> The window that shows the screen could say “History is off” where the
> history would be, so that nobody takes it for a fault.
