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

## An idea: no history for an Agent Screen

Posted on 30 December 2026: https://github.com/benmyles/olo/issues/335
It asks for “Don't keep” in Preferences ▸ AI and `olo-screen start NAME
--no-history`. Once Olo has the second, Mike Settings could offer it.

## Kept Core and local models

Posted on 31 December 2026: https://github.com/benmyles/olo/issues/351
Met that day with Ollama 0.40.26.

> With Kept Core on, a model on this computer can run more than twenty times slower
> than it should, and nothing says why. On a MacBook Pro (M1 Pro, ten cores)
> Ollama wrote less than a token a second as it comes, and 26 with seven threads.
>
> What happens: programs may use nine processors here (`CPUAffinity=0-8`).
> llama.cpp, which Ollama runs, counts the computer's cores and not those it may use,
> and starts ten threads. They wait for each other by spinning, so nine of them hold
> their processors while the tenth waits for one.
>
> Olo does nothing wrong, and most computers don't meet it: llama.cpp starts a
> thread for each core, so with two threads to a core it stays under what Kept Core
> leaves. That is from reading its code. It takes a processor with one thread to a
> core, such as Apple's.
>
> The cure belongs in llama.cpp: count the processors it may use
> (https://github.com/ggml-org/llama.cpp/pull/31981 does, for x86 alone), and step
> aside while waiting. Ollama has a change that counts right on any processor
> (https://github.com/ollama/ollama/pull/17962). Neither is in yet.
>
> Until then Olo could tell them, in the file that keeps the system's services
> off the core (`50-olo-kept-core.conf`):
>
> ```
> [Manager]
> CPUAffinity=0-8
> DefaultEnvironment=LLAMA_ARG_THREADS=7
> ```
>
> and the same variable for what app_server starts. llama.cpp's programs read
> it, and Ollama hands its environment on to them. Tried here with Ollama: with the
> variable it started seven threads and wrote 22 tokens a second, and without it
> no answer came within a minute. A number someone chose themself still wins.
> Seven is the fast cores less the kept one. It comes and goes with Kept Core, and
> nobody has to know of it.
>
> If that is too particular, a line in Olo Doctor would help: that a program has more
> busy threads than processors it may use, and which number to give it.
>
> Letting such a program on the kept core as well isn't as good. In a small test ten
> threads on all ten processors mostly did well, but fell to a fifteenth in one run of
> seven, when something else needed a processor.

The figures are in [MEASURED.md](MEASURED.md), “A model on this computer”. The variable
was given to Ollama's service alone, not through `DefaultEnvironment`.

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
