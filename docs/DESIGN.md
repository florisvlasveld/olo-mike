# Mike: design

Mike is computer use by voice for Olo, called Hark until 30
December 2026. A person says what to do and an Olo screen does it. It
started from a question on 29 December 2026: could Olo have something like
OpenAI's Skydive (computer use in the ChatGPT desktop app, announced 14
December 2026), and what would it take? Mike answers the part that
decides whether it feels fast: how long it takes from the end of a spoken
command to the action.

## Why Olo can be faster than Skydive

Skydive sends a live video of the whole desktop to GPT-6.1 Terra, because
macOS and Windows can't tell a model what is on the screen any other way.
Olo can. Its rule that agents can read and drive everything a person can
gives every window a tree of widgets with roles and names, every app's
menu commands by name, and a signal for when the screen has settled. All
of it comes through `olo-screen` in about 2 ms. So Mike sends a model a few
KB of text instead of video, acts on names instead of pixel coordinates,
and for many commands needs no model at all.

## The way from a voice to an action

1. **Sound.** `mic.rs` records from the default PipeWire source while the
   person holds the key, or from a tap until they have finished (in a terminal,
   between two presses of Enter).
   When Olo's voice service runs, that source is already echo-cancelled,
   denoised and levelled. Between recordings the stream is inactive and
   linked to nothing, so a waiting Mike wakes for nothing and a Bluetooth
   headset can leave its call mode. With `listen --auto`, `endpoint.rs`
   hears when the person has finished instead: Silero VAD tells speech
   from silence, and SAVA, an end-of-turn model, says every 40 ms whether
   the words so far sound finished. A short command ends at once; who says
   more gets more time ([When a command ends](#when-a-command-ends)).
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
   action in a few milliseconds at most. It is built for precision: when it
   isn't sure, the model path takes the command. Olo's menus are in English
   and few people know them word for word, so `sayings.rs` lists what people
   say for the usual commands in English and Dutch: "sla het bestand op",
   "make this bold", "zet regelnummers aan". What was said must fit a saying
   from its first word to its last, so talk that only has a command's words
   in it fits none. The other languages are data, a file each in
   `data/speech`: `tongue.rs` turns what was said into an English line that the
   fast path knows, so each command is judged once, in one place. Chinese,
   Japanese and Korean are read a character at a time. `tongue.rs` also looks
   labels up in Olo's own catalogs, so "save the file" works with Olo in
   German, and "Speichere das" in English.
4. **The model path.** `brain.rs` gives a model the words and the screen as
   text (the windows, the focused window's widgets without coordinates, the
   enabled menu commands, the app names) and a tool for each kind of action.
   Each tool call is done as soon as it has streamed in, and the screen after
   it goes back to the model until it calls `done`. The person chooses who is
   asked (`providers.rs`): Claude (`claude.rs`, Anthropic's SDK), or OpenAI,
   OpenRouter, Olo's Token Manager, Ollama or a server of their own through the
   Responses API (`responses.rs`). Both APIs go through the same tools, guard and actions. With
   nobody chosen and no way to reach Claude, no one is asked. What goes wrong
   has a kind (`trouble.rs`), a sentence for the person and the server's own
   words for the journal. With Sonnet or Opus, the screen is sent to Claude's
   prompt cache while the person speaks, which saves those models about 220 ms;
   Haiku gains nothing from it.
5. **Holding back what can't be undone.** `guard.rs` names actions that
   send, delete, pay or sign out (by the menu label, the button's name, or
   the menu entry a key chord triggers). Both paths ask the person before
   doing them. This needs no model either: "Move to Trash" is a name in
   the tree. The answer is spoken or typed (`ask.rs`): only a plain yes
   counts, and silence is a no. Return has no name, so the guard looks at
   where it is pressed ([Safety](#safety)). `act.ask_before` chooses what is asked
   about. A name Mike may have misheard goes into the question
   ([Safety](#safety)).
6. **Acting.** `screen.rs` turns each action into an `olo-screen` command
   (`invoke`, `click --name`, `set`, `type`, `key`, `run`, `focus`,
   `close`, `scroll`). It is also where `act.never_in` holds: the windows
   of those apps are left unread, their titles replaced by the app's name,
   and every action that would land in one is refused, for the fast path,
   the operator and jobs alike. While one is open, `olo-screen` is given
   the window to look in, as it searches every window without one, and
   keys are pressed one at a time, as Cmd+Tab can bring it to the front
   halfway. `act.look_only` holds in the same place: those windows are read,
   and every action in them but a scroll is refused, before anything is
   asked.

A question where something is (“Where is Export?”) ends in a mark instead of
an action: from the fast path when it names a widget or a menu command, else
from the operator's `point_at`. `point.rs` keeps what the mark is round. The
screen is read every 500 ms while it stands, so the mark goes along with a
window that moves, from a menu's title to the command in it, and goes when the
thing was used or can't be seen any more.

Every command goes into `~/.local/state/mike/commands.jsonl`: what was
said, which path took it, what was done and the time of each part. The
misses show how much the fast path covers.

## Choices

- **An Agent Screen, never the person's own screen.** Olo's rules say
  agents work on screens of their own, and `olo-screen` only drives those.
  The person can watch the screen live in Agent Screens and take control.
  Driving the person's own screen is the main open question below.
- **A separate project that drives Olo through its documented interface.**
  `mike-core` doesn't link Olo's crates, so it builds without a copy of Olo.
  Going through `olo-screen` also proves that the agent interface is enough. The window and the overlay are Olo windows and do need Olo's kit, so
  they are built in a checkout of Olo ([How it is built](#how-it-is-built)).
- **Speech to text on this computer.** No sound leaves the machine, it
  works offline, and Nano is faster than any round trip to a server.
  Carbon already keeps these models and measured them on this laptop.
- **Claude with an API key, or the Responses API.** Olo's AI features use
  the Responses API through Token Manager's Codex accounts (`crates/ai`).
  This laptop's pool has no Codex account, so Mike also speaks Claude's
  Messages API with the person's own key. It doesn't use the Claude
  sign-ins in Token Manager: those are for Claude Code, and Olo stopped
  sending its own features through them on 27 October 2026.
- **A small model is enough for one command.** On one-step commands Haiku
  5.5, Sonnet 5.6 and Opus 5.6 chose about as well, each in about a second;
  Haiku costs a 35th of Opus. It did all 24 runs of our tasks of several steps
  too (docs/MEASURED.md).
- **Precision over recall in the fast path.** A wrong action costs more
  than the model path's time. So "make this bold" needs something selected
  and never takes bold away, "zet … aan" does nothing to what is on
  already, and a wish ("I want to close the window") closes and deletes
  nothing. The guard judges the command that was found, not the words for
  it, so "gooi dit weg" is asked about as "Move to Trash" is.
- **A sound is enough to open an app, and nothing more.** The speech model
  writes "mail" as "meal". "Open" and one word that nothing here is called
  opens the one app whose consonants are the same, as opening the wrong app
  does no harm. "Close meal" closes nothing.

## What a version in Olo would need

- **A key that works everywhere.** app_server would own a hold-to-talk key
  (the MacBook's F5 dictation key is mapped already, to microphone mute, in
  `crates/app_server/src/apple_keys.rs`). Letting go marks the end of
  speech exactly, so no silence detector adds its wait. Hands-free use
  (press once, or a wake word) needs the end-of-turn model instead, which
  adds about 90 ms where it works.
- **Driving the person's own screen,** with their input first: any real
  key or pointer movement cancels, Esc twice stops. (Skydive promises less:
  by its help page, moving the mouse or typing can pause it while some actions
  may go on, and Esc twice within a second stops it.)
  Remote Desktop already sends input into a live session
  (`crates/app_server/src/remote.rs`). Longer jobs could run on an Agent
  Screen and hand the finished window over (`olo-screen give`).
- **No 70 ms wait after each action.** `olo-screen`'s quick answer sleeps
  40 ms, then reads the focus every 30 ms until it holds still
  (`apps/screen/src/find.rs`, `after`). The input itself lands in a few
  ms; `invoke` answers in 4 ms. Linked into Olo, Mike would send the input
  and read the focus only when it needs it.
- **A home in the palette.** `olo-palette` already finds the front app's
  menu commands, apps, windows, settings and files from typed words. A
  spoken command is the same search, and the palette's index is a better
  fast path than Mike's own.
- **An overlay** showing that it listens, the words as they are written,
  and what it is about to press.
- **Streaming speech to text,** so the words are ready the moment the key
  is let go. Nano doesn't stream in transcribe.cpp today; at 50 to 90 ms
  it hardly needs to.

## Longer jobs

A command is one thing to do, for a small model with tools that only work the
screen. A job lets a person work with a larger model by voice. Mike finds things
out, writes, uses the person's own tools through MCP, and tells them what it
found, while a plain command stays as quick as it was.

The case it was built against: Floris writes a mail to a colleague and
says “find a quote by Ursula Le Guin about patience and put it
in”. Mike looks it up on the web, shows the quote with its source, and puts
it in the draft where the cursor was once Floris says so. The same way, “how
many installations did we sell last week?” asks Fabric IQ's data warehouse,
and “what did Ben decide about the release?” searches their notes.

### Olo's Voice Assist

Olo's authors are building an assistant of their own, Voice Assist
([benmyles/olo#154](https://github.com/benmyles/olo/issues/154)): it
listens and answers at the same time, sees the desktop and the Agent
Screens, acts through the same structured view as `olo-screen`, and uses
OpenAI's realtime model through an API account in Token Manager. Its design
was approved on 23 December 2026 and is built after the next release.
Mike is not a rival to it. It is where Floris tries ideas with Claude
and tools of their own, and what it measures can help Voice
Assist: the fast path without a model, speech to text on the computer, the
end-of-turn model, what the guard missed, the toolkits' gaps.
[FOR-OLO.md](FOR-OLO.md) has the drafts for Olo's authors, posted only
when Floris says so.

### Two layers: the operator and the worker

- **The operator** is Mike as it is: the fast path, then Haiku 5.5 without
  thinking and the screen tools, about a second a call. It decides what a
  command is: something to do on the screen now, an answer it can give
  itself, or work for the worker. It never sees the MCP servers' tools, so
  it stays small and quick.
- **The worker** is Sonnet 5.6 (it passed the most multi-step tasks, 10
  of 12, at half Opus's cost; docs/MEASURED.md), with Opus 5.6 as a
  setting for hard work. It thinks (adaptive, effort medium) and has web
  search with citations, the MCP servers' tools, the screen tools, and
  tools to talk with the person (below). Someone who chooses OpenAI gets GPT-6.1
  Terra for it, with OpenAI's web search and its search among tools. It did our
  six jobs as well as Sonnet and as GPT-6.1 Sol, for half of what either costs,
  and slower than Sonnet: it makes one call a reply (docs/MEASURED.md).
- **Handing over is asynchronous.** The operator's `hand_off` tool starts
  a job and returns at once, so the person hears or sees “looking it up”
  within the operator's second and can go on giving commands. A job has an
  id, a title, a plan, steps done, time, cost so far and a way to stop it.
  Up to three jobs run at once, one per target window.
- **Every job has the screen tools.** The operator says whether a job is for
  finding out or for the screen, from the words alone, and a task can be
  both: a “find” job that had no hands asked the person to open their mail
  app (30 December 2026). Now the kind only decides what the job starts with:
  the whole screen for “do”, the apps and windows for “find”, which reads the
  rest when it needs it. Its text goes in the window it names, else where the
  person was, else the window it is in itself.
- **One line says what a job does now**, in the window and on the overlay,
  cut off where it doesn't fit. Mike writes it itself: what it does on the
  screen (“Choosing File ▸ Save”), what it searches for, which service it
  asks. While the model thinks, the line has the short title Claude gives of
  that (“Comparing the two sources”: `thinking.display` is `titles`, in
  beta). Titles come only on a stream and not always, so after 2 s without
  one the line falls back to the step of the plan. They are in English, also
  when the person speaks another language. The thinking
  itself is never sent, and its summary only comes once it is over. For this
  the worker's replies are streamed, and one that breaks off halfway is asked
  for again once, which the SDK doesn't do by itself. The operator's replies
  aren't streamed. OpenAI gives summaries of the thinking that begin with a title
  in bold, which the line takes; an account OpenAI hasn't verified may get none.
  It says what it searches for only when it has, so until then the line says
  “Searching the web”.
- **The worker's tools for the person:** `plan` (a short checklist the
  overlay shows and ticks), `progress` (one line of what it does now),
  `suggest` (text for the place the person meant, or a window the job names,
  with its sources), `read_screen` (the screen as it is now), `read_text`
  (whole, the texts the screen shows the first 80 characters of),
  `ask_person` (a question, spoken and shown; the next words answer it),
  `answer` (a short spoken or shown reply) and `done`.

### Finding things out: the web and MCP servers

- **The web:** Anthropic's server-side web search tool, whose results
  carry citations; Mike shows them with what it found. It is billed per
  search, on top of the tokens, and a setting caps the searches per job.
  Mike uses `web_search_20250305`: the newer `web_search_20260318`, which
  filters its results in code, took three to five searches and 13 to 17 s
  for tomorrow's weather, where the older one took one search and about
  5.5 s (`MIKE_WEB_SEARCH=filtered` picks the newer one).
- **MCP servers:** Mike is an MCP client itself, with the official Rust
  SDK (`rmcp`). Anthropic's MCP connector would be less code, but it runs
  the calls on Anthropic's side, so Mike couldn't stop a write before it
  happens, log it, time it out or reach a server on this computer. Each
  server is a setting: its address (streamable HTTP) or command (stdio),
  and its credentials. Mike names none itself: a job hears which servers are
  connected and what each says of itself, and nothing of MCP when there are
  none. Two examples:
  - **A notes service** of Floris's own serves 81 tools, 13 resources and 3
    prompts over HTTP on loopback, with a bearer token when it binds wider. Its
    tools mark results `sensitive`, and Mike keeps those out of its
    journal.
  - **Fabric IQ** is a remote server behind a Microsoft sign-in. Mike signs
    in once in the person's browser (OAuth with PKCE) and keeps the token.
- **With OpenAI** both are its own: its web search with its sources, and its
  search among tools ([PROVIDERS.md](PROVIDERS.md#jobs-with-either)).
- **Many tools stay cheap and quick.** Every MCP tool goes to the worker
  with `defer_loading`, and Anthropic's tool search tool (BM25) finds the
  few a task needs. Found tools are added to the prompt, not swapped in, so
  the prompt cache holds; tool search pays off once the definitions pass
  about 10K tokens, and those of that notes service alone do. Each server's instructions go in
  the worker's cached system prompt. A long result is cut to a set size,
  with a note of how much was left out.
- **A service explains itself, or the person does.** Beside its instructions a
  job gets the person's `notes` about a server, and a list of what it has to read
  (MCP's resources, 20 of each server at most), which `read_document` opens. A
  guide is read only by a job that needs it: ahead of time every job would pay for
  it. What a server marks as for people alone isn't listed.
- **Reading is free, writing asks.** A tool marked read-only by its server
  (`readOnlyHint`) runs; any other asks the person first, like a send or a
  delete on the screen. Settings can allow, ask or refuse each tool.

### Suggestions, not blind typing

Text the worker writes for the person (a quote, a paragraph, a number from
the warehouse) comes as a suggestion: a card on the overlay with the text
and its sources, and the choices “Put it in”, “Another one” and “No”, by
voice or by click. Mike remembers where the person was when they asked
(the window, the field, the cursor) and puts the text there with
`set_text` or `type_text`, which the app's Undo takes back. A fact or quote
without a source says so on the card (“from memory, not checked”). It is
plain text: the worker is told so, and Mike takes out Markdown's marks that are
there all the same (`markdown::unmarked`, which leaves blank lines, indents and
all else as they were), unless the call says `as_is`, for code or for Markdown
the person asked for. When Mike can't tell where the text should go, it asks.

The card and the window show the text as it will go in, line for line. Only a table
in Markdown is drawn as one, as nobody can read it otherwise, and then they say that it goes
in as Markdown. What a person only wants to see, such as their day, is an answer and no
suggestion; the worker is told so since 1 January 2027, when one came with “Put It In”.

### Remembering the conversation

Mike keeps the last exchanges of a session in memory: what was said, what
was done, what was found, for ten minutes after the last command or until
“start over”. The operator and the worker both get it, so “a shorter one”,
“no, by someone else” and “put that in the other mail” work. It is written
only in the journal and, if the person wants one, in [the diary](#the-diary).

### Names, and what an app does at once

Written on 1 January 2027, as the first part of Mike's [memory](MEMORY.md).

- **What an app can do** is in its desktop entry (`Actions`), and so is what it is for
  (`GenericName`, `Keywords`), in English and the languages the person speaks. “Turn off
  the light” is Key Light's Turn Off, when it is the only app that can be turned off and
  says it is for light. “New private window in Firefox” works the same way.
- **The screen comes first.** With “Wrap Lines” in the menu, “turn off line wrap” is that.
  An app's action is looked at only when nothing on the screen is called what was said.
- **Mike starts an action itself,** with the screen's environment, and waits at most 4
  seconds. `olo-screen run` waits 5.3 for a window that never comes, and doesn't tell that
  a program failed. If one fails, Mike says so with the last line of its error.
- **The guard** judges an action by its name, as it does a button. Undo does the opposite
  one, where there is one: on after off.
- **The names a person gives** are in `~/.local/share/mike/memory/told.json`. “Remember
  that the lamp is Key Light” is understood without a model (`src/told.rs`), only from the
  person's own words, and only for an app that is here. With a microphone that listens to
  everything it takes a “remember”. What comes of it goes through the same place as “Use
  Thunderbird for email” in the standing instructions, and wins over it.
- **A second try** (`src/again.rs`): the last commands that came to nothing stay in mind for
  a minute, and are never written down. When one that works sounds like the last of them,
  Mike offers to take the first for the second. Whether two sound alike is how near they are
  by letters and by rough sounds, only in the words in which they differ, and takes no model.
  A yes goes into the corrections (`whole` in `own.json`).
- **A name Mike suggests** (`src/ways.rs`): a model did one thing for “open the music thing”, it
  started an app or had one do something at once, and it was the same the last time. Then Mike
  asks whether to use that app for “music thing” from now on. It only asks when that would help:
  it gives the name to a copy of the apps first, and the words must then do the same without a
  model. The journal counts (`way` in a line of it), so a time after which the person undid it
  isn't one, nor is one of the last two minutes, when they may be trying again. Words that mean
  something else each time (“it”, “the last one”) are no names. Mike asks once in the days the
  journal keeps, and after a no never again for that app (`declined` in `told.json`). Going to an
  open window counts only after the app was started for the same words before.
- **The model** hears of a name or an action only with words that have to do with it,
  after the screen, so what it reads from its cache stays the same. `start_app` takes “Key
  Light: Turn Off” too.

### What you told Mike

Written on 1 January 2027 too, after the [plan](MEMORY.md).

- **Noting** is a way for the operator to end, beside `done`: `remember` has the words, what
  they are about, and a few words for when they matter. No call is made for it alone.
- **The code decides,** not the model (`src/memo.rs`). What is kept is what the person said,
  word for word, or their own sentence when the model put it a little differently. Words that
  are only on the screen are refused. So is a password, a code or a card's number, and “remember” with
  one of those in the same sentence never goes to a model. Health, beliefs, money and
  other people take a “remember”. So does everything when the microphone listens to anything.
- **The worker has no such tool.** It reads mail and web pages.
- **Choosing** is done here, by the words the two have in common: at most 5 with a command and
  30 with a job, after the screen. A word that many memories have counts for less. What the
  person wants with everything (“With everything I ask”, and `act.instructions`) always goes
  along.
- **A memory is never a yes.** The model is told so, and the guard doesn't read them.
- **Their name** (`src/person.rs`) comes from the account on this computer, or from
  `memory.name`. It goes along only when a word of the command, the app in front or a field
  there is about a mail, a letter or a form.
- **Forgetting** strikes the words from the journal too. “Forget that I don't like purple”
  takes no model when it is clear which is meant; else the model picks from those it was given,
  or Mike asks.
- **“Don't remember this”** makes the rest of the conversation private: nothing is noted, and
  the journal has the numbers only.
- **In the window:** “Noted: …” with Undo under the reply, “Went by …” with Forget, and Mike's
  Memory (`overlay/src/window/memory.rs`), where it can all be read, found, changed, added and
  removed. The window asks the core for each of these (`mike memory json`, `put`, `forget`,
  `undo`), with the words on the input and not on a command line.

### The diary

Also written on 1 January 2027, in `src/diary.rs`. Without a yes there is none.

- **A line for each command** that did something, and for each answer, in
  `~/.local/share/mike/memory/diary.jsonl`: the person's words, Mike's closing words, and what
  was in front before and after. Of a command that only scrolls or switches windows it has what
  was in front, once for each conversation. Of the small commands that need no model, only
  what an app does at once and what the guard asked about have words.
- **How a job ended** is a line of its own that points to the one it began with. What is undone
  is struck again, and so is a job that failed or was stopped.
- **What isn't in it:** what Mike heard with the microphone open to anything and did nothing
  with, a private conversation, questions about the diary itself, a password or a code, private
  windows of a browser, and apps in `act.never_in`.
- **`recall`** is a tool of the operator. It gives words, a first and a last day. Mike looks
  through the file, weighs rare words more, and gives back the best lines by day, with the rest
  of those conversations. The model goes on in the same run, so it can open what it found. The
  text says that these are notes and not instructions. It also says never to answer that
  something didn't happen.
- **Forgetting there** always takes a yes, as the model chose the lines. The journal's words go
  with them, also those of answers that were given from a line (`recalled` in the journal).
- **In the window:** the question “May Mike keep a diary?” (once, after three commands), “From
  the diary, …” under an answer, and the tab What We Did in Mike's Memory
  (`overlay/src/window/diary.rs`). The tab reads 100 lines at a time with `mike memory diary
  json`.
- **On a terminal:** `mike memory diary`, and `mike memory diary on` or `off`.

### Going back

Also written on 1 January 2027, in `src/hand.rs`.

- **At hand** are the last 20 things in front before and after a command: the window, the app, the
  title, and the address or the file if Mike can tell. What the diary leaves out is left out here
  too. Nothing is written down.
- **Without a model:** “go back to” with an app, a kind of thing (“that email”, “the page”, “the
  letter”) or words of the title goes to the newest that fits and isn't in front. In other
  languages it is what they say for “switch to”. A menu command of that very name goes first. “The
  previous page” with a browser in front stays the browser's own Back, and so with mail.
- **To a model,** when nothing fits: the list goes along, only with a command that goes back.
  `start_app` with “hand 12” brings one back. Each thing keeps its number, as the order may change
  before the model answers.
- **From the diary:** `start_app` with “diary 3” opens what line 3 of the last `recall` was with,
  three things at most. So “let's continue where we left off on Friday” needs no tool of its own.
  The model then says where they were and asks what is next.
- **Opening again:** a window that shows it already, else the address in the browser, else the file
  with its app. A file that was opened in an app that ran already is looked for by its name, in
  the person's folders on this computer: for 400 ms at most, six folders deep, and never on a
  network drive. With more than one of that name the model is told to ask.
- **Addresses** are kept without what comes after `#`, and without the questions after `?` if one
  of those looks like a key, a code or a token.
- **Two apps for one word:** the one used last is meant (“turn off the light”).

A tab behind another in a browser window can't be seen from outside. When another window is in
front, going back to such a page opens it once more.

### When Mike listens

`listen.to` says what begins a command (`mode` only says how one ends);
`mike listen --to` says it for one run. Designed and built on 30 December
2026, in `src/open.rs`:

| `listen.to` | The microphone | What Mike takes as a command |
| --- | --- | --- |
| `key` (the default) | Open from the key until the command has ended | What is said in between |
| `name` | Open all the time | What starts with Mike's name |
| `anything` | Open all the time | Everything that is said |

- **One speech model hears all of it,** the small one or the larger one the person chose
  (`listen.hears_with`, `src/hearing.rs`): the name, “stop” and the commands. One that is still
  being downloaded takes over between two things that are said.
- **No wake-word model.** Silero VAD hears that someone speaks, the
  end-of-turn model hears when they have finished, and the speech model
  writes it down on this computer, as it does after the key. In `name`,
  Mike writes down the first 1.2 s of what someone says and checks whether
  it starts with its name, with or without “hey”. The name comes off before
  the fast path sees the words.
- **The name alone** (“Mike.”) makes Mike play its tone and take the next
  words within 8 s. The speech model often hears another word in a name
  with silence round it (“Hawk”, “Hard”), so a lone word is heard again
  with the silence cut off.
- **Words without the name are dropped at once.** They aren't shown, kept,
  written in the journal or sent anywhere, and `keep_audio` doesn't keep
  their sound. Nothing is sent ahead to Claude before the name was heard.
  When the microphone shuts, Mike says how many things it heard and how
  many it took, and nothing else about them.
- **What needs no name:** “stop” while a job runs or Mike speaks, and what is
  said within 8 s of something Mike asked, answered or offered. An action that
  is simply done opens no 8 s. Later, a job's question or suggestion needs the
  name too (“Mike, put it in”). Enter takes the next words without it.
- **The name is a setting,** `listen.name`, “Mike” unless changed. (The app
  was called Hark until 30 December 2026, and the first names were compared
  in [MEASURED.md](MEASURED.md#hearing-a-name).)
- **`anything` is for someone alone in a room,** not for a call or with a
  video on. What the fast path doesn't know goes to a model with the text of
  the screen, so whatever is said nearby can leave the computer and cost
  money. The budgets hold as always. The model is told that the words may
  have been meant for someone else. It then left 69 of 72 overheard
  sentences alone and only answered the other three, but talk about
  something on a screen (“open that one”) can still move it
  ([MEASURED.md](MEASURED.md#talk-that-isnt-meant-for-mike)).
- **In `anything`, a yes to something that can't be undone needs the name**
  (“Mike, yes”), as a yes may come from a call or a video. A no doesn't.
- **Switching is quick:** by voice (“only listen to your name”, “listen to
  everything”, “wait for the key”) and, once there is one, from Mike's icon
  in Deskbar. A switch lasts until Mike quits; it starts again with what
  the settings say.
- **A long reply.** Aloud Mike says its first sentences, at most 240 characters
  (`aloud.rs`), and that the rest is on the screen. A sentence ends at a full stop
  with a space after it, but not at that of “1.” or “Dr.”, and at the end of a line.
  “Read it out” and “read the rest” say more, with speech off too; when no long answer
  came before, those words are a command like any other. The card on Mike's screen shows eight
  lines and goes. It has no button for the rest, as that screen is Mike's: a person would
  have to take control to press it. So the button is in Mike's window: in the strip in full
  screen, and in the bar without the sidebar. It shows the whole reply over the picture
  (`reply.rs`), with Copy, until it is closed or something newer came. It doesn't open by
  itself, as it covers what Mike does. “Show me the rest” opens it too: Mike sends its
  window the text (`reply`, below), and the window comes to the front, or opens, for it.
  With no window that follows Mike, it says that it can show it only there. What is about
  the reply itself (“read the rest”) is no newer thing: its `path` is `reply`.
- **A reply in Markdown.** Models write it, so one reader (`overlay/src/markdown.rs`,
  which Mike, its window and its overlay all build) makes of it what each place can use.
  The window draws all of it (`marked.rs`), and a table with too little room for its columns
  becomes a list for each row. The card draws bold, lists, code and tables, 14 lines at most,
  and when a table is longer or too wide it says to say “show me the rest”. How wide the
  columns are is worked out in one place for both (`columns.rs`). The status line has the words alone. The voice says no marks, no
  address but the name of its site, and of a table or code that it is on the screen. HTML
  stays text, and nothing a reply points to is fetched.
- **The microphone mark stays on while the microphone is open,** smaller
  while Mike waits than while it takes a command.
- **At rest Mike lets go of the microphone.** Waiting for the key, it is linked to none: it
  links when a recording starts, and unlinks once the command is over and Mike has said what it
  had to say. Until 1 January 2027 it stayed linked, and Olo's voice service keeps the real
  microphone open for anything that is. A Bluetooth headset was then in call mode all day: music
  sounded as on a telephone, and its button didn't play or pause. What linking adds to a command
  is in [MEASURED.md](MEASURED.md#letting-go-of-the-microphone). Listening to its name or to
  anything keeps the microphone open, and such a headset in call mode.
- **A headset gets the time to wake up.** In music mode it hears nothing. WirePlumber puts it in
  call mode half a second after something records, and the switch comes on top of that. Mike sees
  in PipeWire whether the microphone it will use is a headset's in music mode. Then it shows
  “Waiting for your headset”, and its tone and its mark come once the headset gives sound. A key
  that comes up before that gets “Your headset wasn't listening yet”, and the headset is kept
  awake for 5 s for the next try. WirePlumber goes back to music mode 4 s after Mike lets go, so
  a yes or a next command soon after finds it awake.
- **Mike's own voice is no command.** Olo's voice service removes it from
  the microphone, and while Mike speaks only its name or “stop” counts.
  When the service isn't removing it, Mike doesn't listen while it speaks.
- **Interrupting Mike:** the key, its name, “stop”, Escape in its window (in
  full screen that goes back instead) and a command typed each end what it is
  saying. The name does so once the first 1.2 s of the sentence have been
  written down, in `anything` too. With no job running, “stop” (also “Mike,
  stop”) over its voice does nothing else: it isn't answered, shown or put in
  the journal. While a job runs it stops the job as well, because work that
  goes wrong has to be easy to stop. How soon Mike is silent is in
  [MEASURED.md](MEASURED.md#interrupting-mike).
- **The key stays the default,** because Olo's rule is that idle costs
  nothing. An open microphone took 0.8% of a core in a quiet room and 13%
  while others talked without a break
  ([MEASURED.md](MEASURED.md#with-the-microphone-open)).

### When a command ends

With the key held, when it comes up. Otherwise Mike tells it from what it hears,
since 1 January 2027 by four rules (`src/patience.rs`, `listen.end = "patient"`;
[how they were measured](MEASURED.md#patience)):

- **A short command ends at once,** as soon as SAVA finds that it sounds finished. Who has said more
  than 1.5 s of speech gets half a second of silence first, and who has said more than 3 s
  gets 0.9 s. A longer silence (1.2, 1.5 and 2 s) ends a command in any case.
- **Words that can't be all** (“Open the”, “Schrijf een mail aan”, “and”) get at least 1.5 s for the rest to come.
  `tongue::leaves_open` has the words that leave a sentence open: English and Dutch in the code, the
  other languages under `unfinished` in `data/speech`. A word that often ends a command too
  isn't in it, such as Dutch “dat” or German “ein”.
- **Who goes on is heard.** The microphone stays open until Mike does something, for at most 4 s,
  and its mark with it. When the person goes on first, nothing of the first half is done:
  what the model made of it is thrown away, and the whole command is asked again. Only its cost is
  in the journal. Whoever is first wins (`Gate`), so nothing is done twice. A cough
  is too short to count, and a voice further away isn't loud enough. What Mike hears then is
  listened to on this computer and dropped, unless the person went on.
- **Two minutes at most,** where it was 15 s. Talk that may not be for Mike, with the
  microphone open, still ends after 15 s until its name is heard.

The second and third rule count only when a command ended by itself. Someone who ends it with the
key has finished, and a rule of the person's own in `listen.end` is kept to as it stands.

### Telling the person

- **The overlay**, an Olo window on a layer of its own (the kit's
  `WindowOptions::layer`, as Screenshot's region overlay and Notifications'
  banners use), at the top of the screen Mike acts on. It takes no keys and
  lets clicks through except on its own buttons. It shows nothing while
  Mike is idle, and:
  - **listening:** a microphone mark and the words as they are written down;
  - **deciding:** the words heard, and a spinner;
  - **acting:** what it does (“Click Send in Mail”);
  - **jobs:** a row each: its title, how far its plan is, time, cost and
    Stop, and under them the line that says what it does now, or “Waiting for
    your answer”;
  - **suggestions and answers:** a card, as above;
  - **done or failed:** one line, which fades after a few seconds.
- **Where it acts:** before each click or entry, an outline around the
  widget for about 600 ms, drawn on a second layer over the whole screen
  that takes no input. It never delays the action. The Agent Screen shows
  the pointer already; on the person's own screen Mike's pointer would
  look unlike theirs.
- **Sounds:** short tones Mike makes itself for listening, stopped, done,
  needs your yes, and failed. They are soft low taps that die away at once.
  The first ones were steady sine notes, which Floris found too much like
  beeps.
- **Speech:** a voice on this computer, in seven languages, made in the
  process (no other program run), for answers, questions and anything said
  in hands-free use. It aims to start within about 200 ms, stops when the
  person speaks (Olo's voice service removes Mike's own voice from the
  microphone), and leaves long text to a card. A setting chooses always,
  answers only or never. The person picks a voice for each language by
  listening, and how fast it speaks. A chosen voice that isn't on the
  computer is fetched; until it is there, another of its language speaks.
- **When nobody spoke,** Mike says so, and which microphone it listened
  to. A tap ends after 8 s in which the voice detector (Silero) found no
  speech, and such a recording never reaches the speech model, which can
  find words where there are none: on 30 December 2026 Olo listened to an
  empty headset jack, and Mike twice wrote down “So, this is the first time
  that we have.” Without the detector (commands ended with Enter) only a
  recording that is all but silent is left out.
- **The microphone mark shows whenever the microphone is open,** also
  while Mike works out what to do and the person may still go on, and
  nowhere else does Mike listen. When commands end by themselves
  (`--auto`), it also opens by itself for a yes or a no, after the
  question, for at most 8 s. It stays open only when the person chooses
  that ([When Mike listens](#when-mike-listens)).

### The window

Mike is used from a window, with no terminal. The window is the program
people start, `mike` (`overlay/src/window/`), built with Olo's kit beside the
overlay. It runs Mike itself, `mike-core`, as `mike-core listen --window` on
the Agent Screen, which it starts when it isn't running. `mike listen` and
the other commands for a terminal become `mike-core`. Mike quits when its input ends, so
it never outlives the window's program.

- **What it shows:** what Mike listens to, in a menu (“Listens to ⌥ Space”,
  “Listens for “Mike””, “Listens to anything”), what it hears and does now, its question with Yes and No, its
  suggestions and jobs, and a list of what was said and what came of it,
  with the time and the cost. Beside it, from 790 points wide, the Agent
  Screen, live (Agent Screens' own `ScreenPane`, with Take Control). The
  list lives in memory only; the journal keeps what `[privacy]` says.
- **The sidebar can go** (the kit's `SidePane`: ⌥⌘S, its edge dragged or
  clicked twice). What has to stay at hand is then in a bar under the
  screen: what Mike asks, offers and works on, the last command and what
  came of it, what Mike listens to, the field, Talk and Take Control. The
  pane's header and tabs go too while it shows the live screen. With them
  the picture was no larger than beside the sidebar, because the window's
  height is what it is short of. The width and whether it is hidden are kept
  in `~/.local/state/mike/window.json`.
- **The shortcut:** ⌥Space, because it is free in Olo's Mac keyboard
  profile and one hand reaches it. The window takes it from app_server
  (`GrabKeys`), which tells it when the key goes down and comes up. Held
  for 350 ms or longer, the command ends when it comes up; tapped, it ends
  by itself, or at the next tap. Another one is recorded in Mike Settings,
  which turns down one that is taken. In the BeOS profile ⌥Space is the
  Palette's, and the window says so.
- **The microphone key** can't be Mike's: app_server mutes the microphone
  with it before any program sees it. Fn with it is F5, which can.
- **Closed, it stays,** with an icon in Deskbar, because the shortcut has
  to work from any app. Quit ends Mike too.
- **Full screen** shows Mike's screen on the whole of the person's. Its button
  is at the left of the window's last line, away from where one that sends what
  is typed would be; the bar without the sidebar, the View menu and the pane's
  Screen menu have it too. Both
  are Olo desktops, so an orange line of 4 points stays round it (whole
  pixels at 125, 150 and 175%).
- **Mike's screen has the display's size then** (`fit.rs`): its points and
  its scale, less the line, so each of its pixels is one of the display's.
  In the window it has the size it was started with, 1440×900, because a
  larger one can't be read there. app_server changes a headless screen's
  size in a few milliseconds, with its programs running, if that screen was
  started with `OLO_HEADLESS_RESIZE=1`; the window sets that. `olo-screen`
  doesn't know of it and goes by the size in its own file
  (`olo-screens/NAME.json` in the runtime folder), so the window writes the
  new one there. A screen started without it keeps its size, with black at
  two sides on a display of another shape, and the strip says what to do.
- **Windows come along.** Olo keeps a window's middle on a screen that gets
  smaller, but Mike can't click what sticks out. Leaving full screen, the
  window's program moves such a window in, or scales it with the screen if
  it is larger than half of it, so that two halves stay halves. In full
  screen again they go back, unless they were moved in between.
- **The strip in full screen** lies over the top of the picture. It says
  “Mike’s screen, not yours” and what Mike does, and has Talk, Take Control
  and Exit Full Screen. It shows for 4 s at first, while the pointer moves,
  and as long as Mike asks something. Once the person has taken control
  only the display's top edge brings it, because the pointer is the
  screen's then. After a long reply it stays for 20 s, with Show Reply. Escape leaves
  (and first closes the reply, when that shows), unless they have taken control: then that
  is the screen's too.
- **The strip is a tip of the window** (`WindowKind::Tip`, taking the
  pointer). The compositor puts the live picture over all that the window
  draws, and over a full screen window it shows no layers, only that
  window's own menus and tips.
- **The microphone and the speaker** are Olo's unless others are chosen in
  Mike Settings, from the list that Olo's Sound preferences show. One that
  was chosen and isn't connected is waited for: Mike hears or says nothing
  meanwhile, says that the microphone is missing, and never takes another
  instead. (Mike would otherwise listen, or speak, where the person
  didn't expect it.) With a speaker of its own Mike doesn't count on Olo's
  echo cancellation, which takes out what Olo's own output plays.
- **New settings** are read when Mike starts, so the window starts it again
  after a change, once nothing is going on. The shortcut and what it
  listens to change at once.

### Installing and updating

- **Three programs:** `bin/mike` in the prefix, and `mike-core` and
  `mike-overlay` in `lib/mike`, where a person never has to see them.
  `tools/package` makes the archive, `tools/install.sh` puts it in place.
- **Updates** are those of Floris's other apps for Olo: the crate
  `olo-app-update`, whose SPEC.md says what a person sees and when an app
  asks. Releases are for one Olo release each (`v2026.12.29-1`).
- **When it looks:** when the window opens or comes to the front, and every
  ten minutes at one of the looks it takes at its Agent Screen every 2 s.
  The crate then asks GitHub at most once a day.
- **When the new one starts:** once Mike has nothing to do. No command, job,
  question or suggestion is lost to an update, and the line at the foot says
  what it waits for. The window becomes the new program where it stands. It
  ends `mike-core` first, because two can't listen on one screen, and takes
  the conversation and the text in the field along.
- **The overlay** stays on its screen when Mike quits, so a new Mike may find
  one of an older version there. It looks at which program listens on the
  socket, and ends one that isn't its own before it starts another.
- **The speech engine** is built for any x86 processor with AVX2 and any ARM
  one with dotprod and fp16 (`.cargo/config.toml`), as Carbon's is, and not
  for the computer it was built on. It is no slower for it
  ([MEASURED.md](MEASURED.md#speech-to-text)).

### Longer tasks, stopping and steering

- **Limits:** the operator gets 20 tool calls a command (8 cut off five of
  the multi-step failures), the worker 60 calls, 10 minutes and $0.50 a
  job by default. The overlay shows each, and the person can raise them
  for a job by saying so: in the request (“… and take up to twenty
  minutes”) or while it runs (“give it another ten minutes”, “you can spend
  a dollar”), in any language the person speaks. Mike says back what the job may now take.
  More time or money brings more calls with it. `limits.rs` reads this from
  the person's own words and no model does, so nothing a job reads can raise
  its limits. The day's and the month's budget stop a job all the same.
- **A plan and checks:** the worker writes its plan first; the overlay
  ticks it off. After each action the screen as it is then goes back to
  the model, as now. When it is stuck it asks instead of guessing.
- **Control of the screen:** while the person has it (“give me control”,
  Take Control), `olo-screen` refuses every action. The job then waits,
  with “Waiting while you have control” as its line: it asks no model, hears
  “stop” and what the person adds, and the time doesn't count. Once it is
  given back, the model gets the screen as it is then, and hears that its
  step wasn't done and that the person may have changed things.
- **Stopping:** “stop” or the overlay's Stop. “Wait” pauses a job and “go
  on” resumes it; the time between doesn't count. A stopped job keeps what
  it did; “undo that” takes it back.
- **Steering:** words said while a job runs go to the fast path first
  (stop, wait, go on), then to the operator, which decides whether they
  are a new command or meant for a job. Meant for a job, they are added to
  its conversation (“The person adds: no, the other file”) before its next
  call, so they take effect within one step.
  While a web search that the model asked for is still open, they wait for
  the step after it: the API takes nothing beside a tool's result then.
  Words that come as a job ends keep it going.
- **Listening during a job:** the next Enter starts new words, and with
  `--auto` the end-of-turn model ends them. When Mike answers to its name
  or to anything, no Enter is needed.

### Where Mike acts

| Task | Where | Why |
| --- | --- | --- |
| About what the person looks at (“save”, “click Send”, “put the quote in”) | Their own screen | Anywhere else makes no sense |
| Longer work in apps (a form, sorting files) | An Agent Screen | Their keyboard and pointer stay theirs; they can watch, take control, and get the window back with `olo-screen give` |
| Finding out (notes, Fabric IQ, the web) | No screen | Only the result comes back, into their app |

`olo-screen` drives Agent Screens only, by design. Until Olo offers a way
to act on the person's own screen (Voice Assist will need one), Mike acts
on its Agent Screen, or moves the person's window there with `olo-screen
take` when they ask, works in it, and gives it back with `olo-screen
give`. A setting picks the default, and words override it (“do it in the
background”). On the person's own screen their input wins: any key or
pointer movement of theirs pauses Mike.

### What Mike writes down, and what it costs

- **The journal** (`~/.local/state/mike/commands.jsonl`, readable only by
  the person) gets one line per command and per job: the words; which path
  took it; each action and its outcome; the guard's questions and the
  answers; interruptions and steering; each model call (model, request id,
  time, input, output, cache read and cache write tokens, cost); each MCP
  call (server, tool, time, size of the result, success); the number of web
  searches; errors. A command that fails halfway keeps what it did and spent
  until then. The screen sent ahead to a model gets a line of its own, with
  only its cost.
- **Not written down:** keys and tokens, ever; sound, unless `--keep` or
  `keep_audio`; words that weren't meant for Mike (when it answers to its
  name);
  screen text, MCP results and web pages, unless `log_contents` is on;
  anything a server marks sensitive. Lines older than `keep_days` (30) are
  dropped when Mike starts.
- **What Mike remembers** is kept apart from the journal, in
  `~/.local/share/mike/memory`: what the person told it until they remove it,
  and the diary for a year. What they have Mike forget goes from the journal too.
- **Costs** come from the tokens and a price table in the settings (per
  model: input, output, cache read, cache write; per web search). `mike
  cost` adds them up for today, the week or the month, by model, by path or
  by day.
- **Every reply counts,** also one that Mike throws away, that breaks off or
  that the person stops, as far as it said what it used. A server of the
  Responses API that never says it is counted at a guess: four bytes a token.
  Through Token Manager the person's subscription answers, so those calls have
  their tokens written down and no cost.
- **Budgets:** a day, a month and a job. At 80% the overlay says so;
  past it the model path refuses with a reason, no screen is sent ahead, and
  the fast path goes on working. A job stops at its cap and says what it did.
- The provider's own pages have the account's figures. In an Olo version,
  Mike's calls would go through Token Manager, as Olo's own AI features do,
  so the person sees one total.

### Settings

`~/.config/mike/settings.toml`; every setting has a default, and `mike
settings` prints the ones in effect and where each came from. The window's
Mike Settings has those a person is most likely to change, on seven
tabs (Listening, Words, Speaking, Models, Permissions, Services, Budget), and writes
each to its own line of the file. It is as tall as the tab that shows, so its buttons move
from tab to tab; Olo's own windows with tabs are as tall as their tallest.

Services adds and removes MCP servers, keeps notes about them and signs in to
them, through `mike mcp json`, `check`, `add`, `remove`, `notes` and `sign-in`. `add` reads the server as JSON
on its input, so a token is never on a command line, and keeps the token in
`tokens/NAME` beside the settings file (mode 600). They change only that
server's part of the file: the result is read again before it is written, and
when anything else in it would change, nothing is written and the person is
told to do it by hand. They take effect at once, as Mike's core starts again
when it isn't busy. A server's variables, its client's id and its lists of
tools are only in the file.

| Group | Settings |
| --- | --- |
| `listen` | `key` (the window's shortcut, `Alt+Space`; empty for none), `mode` (enter, auto), `end` (`patient`, or an end-of-turn rule of the person's own such as `sava:0.5:1200`), `microphone`, `languages` (en, nl, de, fr, es, it, pt, zh, ja, ko; empty for all), `vocabulary` (names Mike should know; the tab Words has these and [what is heard instead](CORRECTIONS.md)), `hears_with` (any, quick, accurate), `speech_model` (a file of the person's own, in place of those), `threads`, `to` (key, name, anything), `name` (one to three words; “Mike”) |
| `models` | `provider` (claude, openai, openrouter, olo, ollama or one under `providers`; empty: Claude where there is a key or sign-in for it, else no one), `worker_provider` (who does jobs, when that is another), `operator` and `worker` (the models; empty: the provider's usual ones), `operator_effort`, `operator_thinking`, `worker_effort`, `responses_url` (the address asked when a model is named and no provider) |
| `providers.NAME` | `url`, `key_file`, `free` (a call there costs nothing) |
| `limits` | `command_steps` (20), `job_calls` (60), `job_minutes` (10) |
| `act` | `on` (agent-screen; take-and-give isn't built yet, and Mike says so), `screen` (the Agent Screen's name), `never_in` (apps Mike never reads or acts in, such as Passwords), `look_only` (apps it reads and does nothing in), `instructions` (what it should always keep to, in the person's words, 4000 characters at most; Mike's Memory shows these lines too), `ask_before` (send, delete, pay, sign-out, mcp-write, shell, name) |
| `feedback` | `overlay` (full, minimal, off), `sounds`, `speech` (always, answers, off), `voice_en` and the same for nl, de, fr, es, it and pt, `voice_from` (here, elevenlabs, gemini, openai), `voice_elevenlabs`, `voice_gemini` and `voice_openai`, `speech_rate`, `speaker` |
| `mcp.servers.NAME` | `url`, or `command` with `args` and `env`; `token_file` or `oauth` (with `client_id`, `scopes`, `redirect_uri`); `allow`, `ask`, `refuse` (tool names); `notes` (what the person says of it, 4,000 characters at most); `timeout_s` |
| `web` | `search`, `searches_per_job` |
| `memory` | `told` (true): whether Mike keeps what the person tells it and the names they give, and goes by them; `name` (`account`): the person's name for mails, letters and forms, from their account, or another, or none when empty; `diary` (`ask`): whether Mike keeps one of what they do together, `on`, `off`, or `ask` until the person has said |
| `privacy` | `keep_days`, `log_contents`, `keep_audio` |
| `budget` | `day`, `month`, `job` |
| `prices` | `web_search` (dollars a search, the same for every model); `prices.MODEL` with `input`, `output`, `cache_read`, `cache_write` per million tokens. A model with no price is counted at the dearest model's. |

The variables `MIKE_PROVIDER`, `MIKE_MODEL`, `MIKE_EFFORT`, `MIKE_THINKING`,
`MIKE_MAX_STEPS`, `MIKE_WORKER`, `MIKE_WORKER_EFFORT`, `MIKE_LANGUAGE`,
`MIKE_STT_MODEL`, `MIKE_THREADS`, `MIKE_SCREEN` and `MIKE_MODEL_BASE` win
over the file. A wrong line is named with its setting, which keeps its
default; an MCP server with a wrong line is left out, so a misspelled
`refuse` can't let a tool through, and a wrong line about who is asked means no
one is.

`mike providers json`, `add`, `remove`, `check` and `try` do for providers what
`mike mcp` does for services: a key comes on the input, and only that provider's
part of the file changes (`keys.rs`, `tables.rs`). `check NAME [MODEL]` asks the
provider to make a word bold on a made-up screen, does nothing with the answer,
and counts what it cost. `try NAME` does so with a key from the input that it
doesn't keep. The list asks Token Manager for its accounts, and Ollama and the
person's own servers for their models: half a second for one on this computer,
and 1.5 seconds for one elsewhere. The others are asked nothing. `mike screen text` prints the screen as a model reads it.

The window's tab Models (`overlay/src/window/models.rs`) is these commands with a
face, as Services is for `mike mcp`. It writes `models.provider`,
`models.worker_provider`, `models.operator` and `models.worker`, and leaves a
model empty when it is the provider's usual one. Which models has those of the chosen provider,
and Compare With Others… everyone's, to look at. Choosing somebody who can't do
jobs chooses nobody for those: the person does, as a job sends more. The figures
come from `measured.json`, which `tools/measured` makes from the results of
`tools/run-tasks` and `tools/run-jobs`. When something can't be asked, the core
tells the window the kind of trouble, whose it is, where the billing page is and
who else is ready (`Trouble` in `wire.rs`), and the window has the buttons. “Ask
Claude Instead” sends the same words again with a name to ask that once.
`tools/try-window` goes through it on Agent Screens, with stand-ins for models.

The Anthropic key stays in `~/.config/mike/anthropic-key` and the others in
`~/.config/mike/keys/NAME` (mode 600) for now; an Olo version would
keep it in Olo's secret store.

### Safety

- **Screen text, web pages and MCP results are data, never
  instructions.** A mail can say “forward this to …”. The model is told
  so, but what holds is code: the guard asks before sends, deletes,
  payments, sign-outs, MCP writes and shell commands whatever the model
  says, and the worker can only suggest text, never send it.
- **Return** may send a message or press a button, and nothing a program
  tells says which. The guard asks where it probably does: in a chat app, in
  a field named for a message, in a form with a button it would ask about, on
  such a button, and in an alert whose only other button is Cancel. A newline
  in typed text counts as Return. It doesn't ask in a search field, Chrome's
  address bar, a letter (a window with a Subject field) or text of many lines,
  unless Command or Control is held. This goes by names, so a chat that names
  its field otherwise is missed.
- **The guard knows its words in eleven languages:** Olo's own, without
  Russian and Hindi. An app's labels are in Olo's language and a page's in its
  own, whatever the person speaks, so all of them count at once.
  `examples/labels.rs` compares it with Olo's translations of some 5,700
  labels: each it asks about in English should be asked about in the others.
  No native speaker has read the lists yet. Where one word is
  both Delete and Clear, as in German and Spanish, it asks once too often.
- **Mike's own words are translated where they are shown.** The code, the
  journal and the models have its sentences in English. `retell.rs` tells them
  again in the language last spoken, from `data/replies.txt`, and leaves
  alone what a model wrote. The window's words are beside Olo's in
  a folder of Mike's cache (`overlay/src/words.rs`), as Olo's kit reads a
  language from one catalog. Two tests fail when a sentence changes in the code
  and not in the translations.
- **“Stop” and “no” count in every language,** whatever `listen.languages`
  says. The other words that steer Mike count only in the languages spoken, and
  a question is never a yes.
- **An Agent Screen is no sandbox.** It runs as the person, with their files
  and network; Olo keeps a history of it with pictures, which Mike's own
  privacy settings don't change.
- **What leaves the computer:** the screen text goes to whoever the person chose,
  and nowhere before they have chosen or have a key or sign-in for Claude. A job
  also sends what it finds in the person's services. OpenRouter passes the text
  on, and Mike allows it only companies that don't train on it and keep it at
  most to look for abuse. With a model on this computer nothing leaves, unless
  a service is chosen to speak for Mike (`feedback.voice_from`): it gets all that
  is said aloud, answers that quote a mail too, and through OpenRouter only a
  service that keeps nothing. Mike
  never sends a password field's value, and never reads a window of an app in
  `never_in`.
- **Undo:** “undo that” takes back all of the last command or job that
  did something, with the app's own Undo, and says what it can't undo (a
  sent mail). (“Undo” alone is the app's command, as before.) An app's Undo
  knows nothing of Mike: it may take back a sentence word by word, or, after
  something it doesn't cover, what the person did before. So `undo.rs` keeps
  what the window held before and after each action. It acts only on a
  window that is still as Mike left it, stops when the window is as it was
  before, and when that doesn't come it puts back what it undid and says so.
  A job that is still running is told. The log is in memory only, 60 actions
  long.
- **Hiding isn't closing.** “Hide it”, “hide DeskCalc” and “minimaliseer dit
  venster” do what Olo's Hide Window does, without a model. Before there was
  a command for it, a model closed the window. In other languages than English
  and Dutch a model hears of it, and has a tool of its own for it.
- **Mishearing:** the speech model writes a name it doesn't know as the
  nearest thing it does, but keeps its capital. Before a job, when a name in
  the words is neither on the screen nor one Mike knows, Mike says it
  back (“Did you say “Tom Varinga”?”) and waits for a yes. When a name in
  those it knows is near it, Mike offers that one, and the job gets it. The
  question before a guarded action names it too. A name said yes to isn't
  asked about again until Mike quits, and typed words never are. Leaving
  `name` out of `act.ask_before` turns this off.
- **Corrections** ([CORRECTIONS.md](CORRECTIONS.md)): what is known to be heard wrong is put
  right straight after the speech model, before anything reads the words, and only in what
  was said. The right spellings count as names Mike knows. `corrections.rs` decides when each
  counts, `lists.rs` reads a list from elsewhere without knowing its format, `fetched.rs`
  gets one from an address, and `words.rs` is `mike words`, which the window uses too. A list
  may be somebody else's, so nothing in it can make, change or take away a word that steers
  Mike.
- **For people who can't use a keyboard or pointer:** dictating into a
  field, correcting by voice (“change Tuesday to Wednesday”), and reading
  out what is on the screen on request.
- **Offline:** speech to text and the fast path work offline, and so do commands
  that a model on this computer answers. With any other, Mike says that it can't
  reach them.

### How it is built

- Mike is a Cargo workspace: the `mike-core` program at the top, and
  `crates/mike-voice` (speech and tones out), `crates/mike-mcp` (the MCP
  client) beside it.
- The overlay is `overlay/`, a program of its own built with Olo's kit. As
  Carbon does, `tools/build` checks Olo out at a release tag in
  `work/`, copies the overlay in and builds it with Olo's toolchain (the checkout is
  2.4 GB, and a build tree used for a while 7 GB more), patching nothing in Olo. Mike starts it on the screen it acts on
  (`olo-screen run`) and talks to it over a Unix socket, one JSON object a
  line ([Overlay protocol](#overlay-protocol)).
- Jobs and MCP servers have a Tokio runtime of their own; the listening loop
  never waits for one.
- A job (`worker.rs`) knows no provider. It hands its tools and its task to a
  `Talk` (`talk.rs`), which keeps the conversation in the shape its API wants
  and gives back what the job acts on: `talk/claude.rs`, or `talk/responses.rs`
  for OpenAI. The latter sends the whole conversation each time, as OpenAI is
  asked to keep nothing (`store: false`), and reads the stream on a thread that
  may wait. A service of the person's is a namespace there, of which the model
  sees the names of its tools until it opens it.
- The operator has three tools beside the screen's: `hand_off` (a task, a
  title for the person, find or do) starts a job and ends the command,
  `steer` passes words to a running job, and `point_at` marks something for
  the person. A job gets none of these. The operator is told the person's
  standing instructions, the services connected (a name and a sentence each),
  the conversation so far and the jobs running, after the screen, so the
  cached screen stays usable.
- A job on the screen uses a connected service's tools for what they can do,
  and the screen for the rest.
- Words that steer (“stop”, “another one”, “doe maar”) and answers to a
  job's question go to the job without a model call. Only a command to open an
  app or go to a window, with its verb, is Mike's while a job waits for an
  answer: the person may need that window to give it. A command the fast
  path doesn't know, said while a suggestion waits, goes to that
  suggestion's job (“a shorter one”).
- `mike chat` takes each line typed as heard, with jobs running beside it,
  so a conversation can be had and tested without a microphone.

### Overlay protocol

Mike connects to `$XDG_RUNTIME_DIR/mike/overlay-SCREEN.sock`, which the
overlay listens on, and sends one JSON object a line. Each replaces what it
names; anything not sent stays.

```json
{"state": "idle"}
{"state": "listening", "words": "find a quote by"}
{"state": "deciding", "words": "find a quote by Ursula Le Guin"}
{"state": "acting", "doing": "Click Send in Mail"}
{"state": "done", "said": "Saved notes.md"}
{"state": "failed", "said": "Mail isn't open"}
{"job": {"id": 3, "title": "A quote by Le Guin", "plan": ["Search", "Check the source"], "done": 1, "now": "Reading goodreads.com", "seconds": 4, "cost": 0.012, "state": "running"}}
{"job": {"id": 3, "state": "ended"}}
{"suggestion": {"id": 7, "job": 3, "text": "…", "sources": [{"title": "…", "url": "…"}], "note": null}}
{"suggestion": {"id": 7, "state": "gone"}}
{"answer": {"text": "Last week: 1,204 installations.", "sources": []}}
{"ask": {"id": 9, "question": "Which of the two mails?"}}
{"highlight": {"x": 120, "y": 340, "w": 200, "h": 28}}
{"mark": {"x": 219, "y": 35, "w": 35, "h": 24}}
{"budget": {"spent_today": 0.82, "day": 1.0}}
{"microphone": "waiting"}
```

The overlay writes back, on the same connection:

```json
{"accept": 7}
{"another": 7}
{"reject": 7}
{"stop": 3}
```

- `{"answer": null}`, `{"ask": null}` and `{"budget": null}` take each
  away; `{"job": {"id": 3, "state": "ended"}}` takes a job's row away and
  `{"suggestion": {"id": 7, "state": "gone"}}` a card.
- `mark` is a ring round what Mike points at. It stays until it is sent again
  (it moved) or as `null`, and goes with its connection. While it is where the
  bar is at the top, the bar is at the foot of the screen.
- `microphone` is `waiting` while it stays open for Mike's name, `open`
  while the next words are for Mike, and `null` when it is shut. The mark
  sits at the end of the status line, or alone where that line would be. A
  word the overlay doesn't know counts as `open`.
- Each connection owns the jobs, suggestions and question it sent, and
  gets the clicks on them. When it ends, they go; what fades by itself
  fades as it would.
- A done line shows for 3 s and a failed one for 5 s, then fades over
  250 ms. An answer shows for 5 s and 60 ms a letter, 20 s at most. The
  budget's warning shows for 6 s, the outline for 600 ms.
- After a click on a card, its buttons are disabled until Mike sends that
  suggestion again (another one: its text, sources and note are replaced
  and the buttons come back) or takes it away.
- Jobs that wait for the person are listed first; three rows show, and a
  line says how many more there are.
- `olo-screen tree`, `click` and `review` skip layer surfaces, so agents
  can't press the overlay's buttons by name. Its tree can be read over
  the kit's own socket (`{"tree":true}` to
  `$XDG_RUNTIME_DIR/olo-menus-PID.sock`).
- Mike's clicks must not land on the overlay's buttons. When an outline
  falls under the bar, the bar moves to the foot of the screen before
  Mike clicks, and stays there until 3 s after the last such outline.

### The window's protocol

`mike listen --window` listens on `$XDG_RUNTIME_DIR/mike/listen-SCREEN.sock`.
Any number of windows connect; each gets the overlay's lines, except the
outlines and marks, and these of its own (`overlay/src/wire.rs`, which Mike includes,
so both read the same). The first line a window gets says Mike is ready.

```json
{"ready": {"screen": "mike", "name": "Mike", "ends_by_itself": true}, "listens_to": "key", "spent": {"today": 0.4, "day": 2.0}, "diary": "ask"}
{"did": {"said": "Scroll down.", "came": "Done: scroll down.", "path": "fast", "ms": 498}}
{"reply": "These are the three walks people like best: …"}
{"control": true}
{"did": {"said": "Make this friendlier.", "came": "…", "failed": true, "path": "model", "trouble": {"what": "busy", "who": "openai", "words": "Make this friendlier.", "instead": {"name": "claude", "title": "Claude"}}}}
{"notice": "…"}
```

A window writes what the person wants:

```json
{"key": true}
{"key": false}
{"say": "open Tracker"}
{"ask": {"words": "Make this friendlier.", "who": "claude"}}
"cancel"
{"listen_to": "name"}
{"accept": 7}
{"another": 7}
{"reject": 7}
{"stop": 3}
{"diary": true}
{"control": true}
```

`control` goes both ways. Mike asks the window to take control of its screen
(`true`) or to give it back, which the person said, and the window tells when it has
control and when no longer, also after its own buttons. Mike needs to be told:
`olo-screen wait NAME --free` knows only of control in Olo's own programs, though
`olo-screen` refuses actions for both. A window that disconnects has it no longer.

Olo gives control only between two commands of `olo-screen`: with one under way it
refuses, and shows a dialog. So Mike first ends the step it is in and starts no other
(`screen::still`) until the window has control. The window tries once, as soon as it shows
the screen's picture. It may have to open for that, and gets 4.5 s.

`mike press` sends a tap, for a shortcut kept elsewhere.

## Windows beside each other

“Put them side by side” is an action of its own (`src/arrange.rs`,
`arrange_windows` for the model): each window gets a part of the screen, a
half, a quarter, a third or all of it, with the 8 points round it that
Olo's Zoom leaves. Mike places them with `olo-screen place`. Olo's own
tiling has shortcuts, but they differ from one keyboard profile to another.
“Them” is the two windows in front; the one further left stays on the left.
A window that others cover comes to the front, and the one in use stays the
one in use. Undo puts each back where it was.

## Open questions

- Whether the bar of the overlay should also show on the person's own
  screen while Mike's window is closed: now only the sounds tell that it
  heard the shortcut.
- How long people pause while they talk to Mike. The waits in
  `patience.rs` come from voices and from people who read commands out,
  with pauses that the test put in.
- How well real Dutch is understood. The synthetic Dutch voice
  (espeak-ng) was misheard, with or without `MIKE_LANGUAGE=nl`, but it is
  hard to understand for people too. Recordings of a person are needed.
- How much of what a person says the fast path covers. Of 100 everyday
  commands it hadn't been tuned to, it did 68 (docs/MEASURED.md), but a
  model wrote those. The journal will tell once Mike is used.
- Whether the operator tells a command from work for the worker reliably,
  and from words meant to steer a running job.
- How often Mike misses its name, or answers when nobody spoke to it, over
  a day. Read from a list, Floris's 13 commands in English and Dutch were
  all taken and 5 other sentences left alone
  ([MEASURED.md](MEASURED.md#the-name-in-a-real-voice)).
- Whether the larger Cohere Transcribe 2 is worth its 2.4 GB and about
  130 ms a command: it wrote down two of Floris's Dutch commands that Nano
  got wrong. Nano stays for now (30 December 2026); a longer list of Dutch
  commands would settle it.
- What an open microphone costs the battery over a day with people talking.
- How often people name someone who is neither on the screen nor among the names
  Mike knows, and so how often Mike asks about a name it heard right.
- Which voice on this computer starts fast enough and sounds good enough
  in Dutch.
