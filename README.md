# Hark

Say what to do, and an Olo screen does it. Hark is a prototype of fast
computer use by voice for [Olo](https://olo-desktop.com): it writes down
what you say on your own computer, matches it against what the screen
shows, and acts through Olo's interface for agents. A model is asked only
when the words don't match anything on the screen.

Hark isn't part of Olo, and Olo's authors don't make it.

[docs/DESIGN.md](docs/DESIGN.md) says how it works and why;
[docs/MEASURED.md](docs/MEASURED.md) has the timings.

## The window

Build Hark (Rust, CMake and a C++ compiler; the toolchain in
`rust-toolchain.toml`) and its window, then put it among your applications:

```sh
cargo build --release
tools/build-overlay                  # the window and the overlay; checks Olo out in work/
target/release/hark-window --install
```

From then on, open Hark from Deskbar or the palette. It starts the Agent
Screen it acts on and shows it live beside what you said and what came of
it. Tap ⌥Space (Option and Space) and speak, or hold it while you speak; it
works from any app, also while the window is closed. You can type a command
as well. At the top you choose what Hark listens to: the shortcut, its
name, or anything.

- **Another shortcut:** File ▸ Hark Settings…, Record…, and press it. The
  microphone key of an Apple keyboard (F5) mutes the microphone in Olo
  before any app sees it, so Hark can't have it. With Fn it is F5, which
  Hark can have.
- **Without the sidebar:** View ▸ Hide Sidebar (⌥⌘S) leaves the live
  screen, larger, with a bar under it that has the buttons, the field and
  what came of your last command. The arrow in that bar brings the sidebar
  back. You can also drag its edge to make it wider or put it away. Hark
  remembers how you left it.
- **Full screen:** View ▸ Enter Full Screen (⇧⌘F) shows Hark's screen on
  the whole of yours, in an orange frame with a strip above it, so you
  can't take it for your own. Escape goes back. Take Control sends your
  pointer and keys to it.
- **Closing the window** leaves Hark running, with an icon in Deskbar that
  opens it again. Quit (⌘Q) ends it.

## In a terminal

Hark drives an Agent Screen, never your own screen. Start one and watch it
in Agent Screens:

```sh
olo-screen start hark
olo-screen run hark olo-styled-edit
olo-screen watch hark
```

Then speak to it. Press Enter, say a command, press Enter again:

```sh
target/release/hark listen
```

Or give it a sound file, or the words alone:

```sh
target/release/hark hear tests/speech/save.wav
target/release/hark say "export to PDF"
target/release/hark say "click refresh" --dry-run
target/release/hark chat
```

The usual menu commands work in plain Dutch and English without a model:
“sla het bestand op”, “maak hier een nieuwe map aan”, “sort these by date”,
“zet regelnummers aan”, “maak dit vet” with something selected, “ga naar
het einde”. So do windows: “put them side by side” takes the two in front,
“zet Datebook links en Mailroom rechts” the ones it names, and “maximize”
the one in use. “Undo that” puts them back.

`hark listen --auto` needs no second Enter: it hears when you've finished
speaking (SAVA, an end-of-turn model, or 1.2 s of silence; `--end WAY`
picks another way, see `hark endpoint`). It needs
`silero-vad-v6.2-F32.gguf` and `sava-Q8_0.gguf` in either model folder.

With `--to name` the microphone stays open and Hark takes what starts with
its name: “Hark, open Mail”, or “Hark”, a tone, and then the command.
Other talk is written down on this computer to look for the name, then
dropped: it isn't shown, kept or sent. For 8 seconds after Hark has asked,
answered or offered something you can go on without the name, and “stop”
works while a job runs. `--to anything` takes everything it hears as said
to it, so use it alone in a room: what the fast path doesn't know goes to
the model, whoever said it, and there a yes counts only as “Hark, yes”. Say
“only listen to your name”, “listen to everything” or “wait for the key” to
switch until Hark quits. Enter still takes your next words, and `q` with
Enter quits.

Before Hark sends, deletes, pays, signs out or runs a shell command that
can't be undone, it asks. While it listens, say “yes” or “no”: with
`--auto` the microphone opens by itself once the question has been said,
for at most 8 seconds; otherwise press Enter, say it, press Enter, or type
`y` or `n`. Silence is a no, and so is anything but a plain yes, asked
twice. In `hark chat` the next line is the answer, and `hark hear FILE
--answer yes.wav` takes it from a sound file.

“Undo that” takes back what Hark did last, all of it, with the app's own
Undo, and says what can't be taken back, such as a mail that was sent.
“Undo” alone is the app's own command.

When a job is about someone whose name is neither on the screen nor in
`vocabulary`, Hark first asks whether it heard the name right (“Did you say
“Tom Varinga”?”).

`--dry-run` decides without acting, `--fast-only` never asks a model,
`--screen NAME` picks another screen. Each command prints what was heard,
which path decided, what was done and how long each part took, and is
added to `~/.local/state/hark/commands.jsonl`.

## The speech model

Hark looks for Cohere Transcribe 2 Nano (528 MB) in
`~/.local/share/hark/models`, then for the models Carbon keeps in
`~/.local/share/carbon/models`. `HARK_STT_MODEL` names another GGUF file
that transcribe.cpp reads. `HARK_LANGUAGE=nl` tells it you speak Dutch.

```sh
mkdir -p ~/.local/share/hark/models
curl -L -o ~/.local/share/hark/models/cohere-transcribe-2.0-nano-Q8_0.gguf \
  https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q8_0.gguf
```

## The model path

Commands the fast path isn't sure of go to a model, with the screen as
text and a tool for each kind of action.

With an Anthropic credential, that model is Claude. Hark takes the first
it finds: `ANTHROPIC_API_KEY`, the file `~/.config/hark/anthropic-key`
(which only you may read: `chmod 600`), or a sign-in from `ant auth login`.
To save a key without it reaching your shell's history:

```sh
mkdir -p ~/.config/hark && (umask 077; read -rsp 'Key: ' k && printf '%s\n' "$k" > ~/.config/hark/anthropic-key); echo
```

The model is Claude Haiku 5.5, without thinking: on one-step commands it
chose as well as Sonnet 5.6 and Opus 5.6, as fast, for a 35th of Opus's
price ([docs/MEASURED.md](docs/MEASURED.md)). `HARK_MODEL` picks another
(`HARK_MODEL=claude-opus-5-6` for requests with several steps),
`HARK_EFFORT` its effort (`low`), and `HARK_THINKING=on` lets Haiku think.

Without one, Hark uses OpenAI's Responses API through Olo's Token Manager
(`http://127.0.0.1:17891/codex`, a Codex account), as Olo's AI features do;
`HARK_MODEL_BASE` and `HARK_MODEL_KEY` point it elsewhere. Without either,
Hark still does what the fast path matches.

## Working with Claude on a task

Some requests are work rather than commands: “find a quote by Le Guin about
patience for this mail”, “what do my notes say about the roadmap?”, “make
a folder for each month of next year”. The model hands these to a worker,
Claude Sonnet 5.6, which runs beside Hark while you go on. It can search
the web, ask the MCP servers in your settings (Vea, say) and act on the
screen, and it shows its plan and progress as it goes. Text it writes for
you is offered, with its sources, and goes in only when you say “put it
in”; “another one” asks for a different one and “no” leaves it out. “Stop”
ends a job, “wait” and “go on” pause it, and when it asks you something,
your next words are the answer. A job ends at 60 model calls, 10 minutes or
$0.50, whichever comes first (`[limits]` and `[budget]` in the settings).
Say so when one may take more: “… and take up to twenty minutes”, or while
it runs, “give it another ten minutes” or “you can spend a dollar”.

`hark chat` is a conversation typed rather than spoken: each line is taken
as heard, with jobs running beside it. `hark job WORDS…` gives the words
to the worker directly, and asks on the terminal what the job asks
(`--accept` puts its first suggestion in). Both cost money; a job like the
ones above cost between $0.03 and $0.12 ([docs/MEASURED.md](docs/MEASURED.md)).

`hark eval` compares models on the commands in `tests/eval/commands.json`.
It calls each model about 50 times, which costs money: `--budget DOLLARS`
stops it there (2 unless you say). `tests/eval/routing.json` checks which
requests the model hands to the worker, answers or does itself, and
`tests/eval/overheard.json` whether it leaves alone what was said to
someone else. `cargo run --release --example everyday -- FILE… --misses`
says how many of a file's commands need no model, which costs nothing.

## The overlay

While Hark listens (and in `hark chat`), a bar at the top of the screen it
acts on shows what it hears and does, an outline round each widget just
before Hark clicks or types there, each job with its plan, time, cost and
a Stop button, and cards for suggestions (No, Another One, Put It In),
answers and questions. It takes no keys, and clicks pass through it except
on its buttons. It is `hark-overlay`, built with Olo's kit at a release
tag, as Carbon is:

```sh
tools/build-overlay          # checks Olo out in work/ (about 2.6 GB) and builds it
```

Hark finds it beside its own program (`target/release/hark-overlay`), in
`HARK_OVERLAY`, or on the PATH, and starts it on the screen with
`olo-screen run`. `[feedback] overlay` is `full`, `minimal` (only what
Hark hears and does) or `off`.

## Hearing Hark

While it listens, Hark plays short soft taps (listening, stopped, done, needs
your yes, failed) and says answers, questions and suggestions aloud, in
the language you spoke, with Piper's voices on this computer. Pressing
Enter to speak stops it talking. Fetch the two default voices once (126
MB, checked against their SHA-256):

```sh
target/release/hark voices fetch
```

`hark voices` lists the voices it knows. It needs espeak-ng's library
(`espeak-ng` on Fedora) for the phonemes; without it, or without the
voices, Hark shows what it would have said. `[feedback]` in the settings
sets `speech` (always, answers, off), `sounds`, `voice_en`, `voice_nl` and
`speech_rate`. `hark chat`, `say` and `hear` stay silent.
[crates/hark-voice](crates/hark-voice/README.md) says how the voice was
chosen and measured.

## Settings

Hark reads `~/.config/hark/settings.toml`, or `settings.toml` in
`$HARK_CONFIG_HOME/hark` or `$XDG_CONFIG_HOME/hark` when one of them is set.
Every setting has a default, so the file holds only what you change. The
window's settings and `hark settings set NAME VALUE` change one line of it
and leave the rest, your comments too:

```toml
[models]
operator = "claude-haiku-5-5"
worker = "claude-sonnet-5-6"
worker_effort = "medium"

[listen]
key = "Alt+Space"  # the window's shortcut; "" for none
mode = "auto"    # commands end by themselves, as with --auto
to = "key"       # or "name" or "anything", as with --to
name = "Hark"    # what it answers to, one to three words
vocabulary = ["Ursula Le Guin"]  # names you say often
microphone = "default"  # or a PipeWire source's name (wpctl status -n)

[act]
never_in = ["Passwords"]  # apps Hark never reads or acts in
ask_before = ["send", "delete", "pay", "sign-out", "mcp-write", "shell", "name"]

[privacy]
keep_audio = true  # recordings, in ~/.local/state/hark/sound for keep_days

[budget]
day = 2.0        # dollars a day, local time
month = 20.0
job = 0.5

[mcp.servers.vea]
url = "http://127.0.0.1:7486/mcp"
token_file = "~/.vea/mcp-http-token"
timeout_s = 120  # Vea's first search can take a minute or two

[prices.claude-opus-5-6]
input = 4.0      # dollars per million tokens
```

The groups are `listen`, `models`, `limits`, `act`, `feedback`, `web`,
`privacy`, `budget`, `prices` and `mcp.servers.NAME` (see
[docs/DESIGN.md](docs/DESIGN.md), “Settings”). The environment variables
`HARK_MODEL`, `HARK_EFFORT`, `HARK_THINKING`, `HARK_MAX_STEPS`,
`HARK_WORKER`, `HARK_WORKER_EFFORT`, `HARK_LANGUAGE`, `HARK_STT_MODEL`,
`HARK_THREADS`, `HARK_SCREEN` and `HARK_MODEL_BASE` win over the file. When a line of the file is wrong, Hark
names the line and the setting, keeps that setting's default and reads the
rest. Keep tokens out of the file: put each in a file only you can read and
name that file with `token_file`.

`never_in` names an app by part of its app id or its window's title. Hark
can start such an app and switch to or from its window, but reads nothing
in it, does nothing there, and tells no model its titles; that holds for
commands, jobs and suggestions alike. `ask_before` is what Hark asks about:
leave one out and it goes ahead without asking. With `mcp-write` left out,
the tools a server's own `ask` list names still ask. A microphone that is
named but isn't there gives no sound; Hark never takes another instead.
Names in `vocabulary` need no question, and are offered when Hark heard
something near them. A speech model that takes words to listen for (Parakeet
Ultra, not Cohere Transcribe) gets them too.

`hark settings` prints every setting in effect and where it came from, and
never a key or a token. `hark cost [today|week|month|all] [--by
model|path|day]` adds up what the model calls cost, from the journal. From
80% of a budget Hark warns you; at 100% it asks no model until the day or
the month is over, a job stops, and commands the fast path matches still
work.

## Looking inside

```sh
target/release/hark screen               # the screen as the model reads it, and its size
target/release/hark ping                 # the round trip to Anthropic
target/release/hark endpoint             # ways of telling a command has ended, judged
```

## Tests

```sh
cargo test --release
tools/make-speech        # the spoken commands in tests/speech, again
tools/make-pauses        # the ones with pauses, in tests/speech/pauses
target/release/hark bench tests/speech/*.wav
tools/open-mic           # an open microphone and the window's protocol, end to end, in a sound system of its own
tools/build-overlay --test --clippy  # the overlay and the window
tools/try-jobs           # jobs, their limits and “undo that”, on an Agent Screen
```

`open-mic` and `try-jobs` put a stand-in in Claude's place, so they cost nothing. Each
says at its top which Agent Screens it needs.
