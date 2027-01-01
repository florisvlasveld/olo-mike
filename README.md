# Mike

Say what to do, and an Olo screen does it. Mike is fast computer use by
voice for [Olo](https://olo-desktop.com): it writes down what you say on
your own computer, matches it against what the screen shows, and acts
through Olo's interface for agents. A model
([Claude, OpenAI's or another](#the-model-path)) is asked only when the words
don't match anything on the screen. Longer work goes to Claude or OpenAI, and
can use [your own services](#your-own-services-mcp) too: any MCP server,
added in Mike's settings.

![Mike's window: what was said on the left, and the screen it acts on beside it](docs/pictures/window.png)

**What it does**

- **Everyday commands without a model**, in ten languages: menus, windows, typing,
  “where is Export?”, “undo that”.
- **Speech stays on this computer:** both writing down what you say, with a quick or a more
  accurate [speech model](#the-speech-models), and Mike's own voice.
- **[Names it gets wrong](#names-and-words-mike-gets-wrong)** you put right once, from the
  conversation or with a list you have already.
- **[It remembers what you tell it](#what-mike-remembers),** and goes back to what you
  worked on. It keeps a diary of what you did together, if you want one.
- **[You choose the model](#the-model-path) for the rest:** Claude, OpenAI, OpenRouter, a
  ChatGPT account in Olo's Token Manager, Ollama on this computer, or a server of your
  own. Mike Settings shows how each did in Mike's own tests: how often it was right, how
  long it took and what it cost.
- **[Longer jobs](#longer-jobs) go on in the background:** finding things out, writing
  text for you to accept, or many steps on the screen, with
  [your own services](#your-own-services-mcp) if you add them.
- **A [screen of its own](#the-window)** beside the conversation, or on the whole of
  yours. You can take control of it at any time.
- **Answers aloud and on the screen,** with lists, tables and code drawn as they are meant.
- **It asks before** it sends, deletes, pays or signs out, and keeps to a budget for a day.

[NEWS.md](NEWS.md) has what changed.

Mike isn't part of Olo, and Olo's authors don't make it.

[docs/DESIGN.md](docs/DESIGN.md) says how it works and why;
[docs/MEASURED.md](docs/MEASURED.md) has the timings.

## Installing it

Each Mike release is built for one Olo release. Take the one for the Olo you
run (Preferences ▸ About Olo shows its version) from the
[releases](https://github.com/florisvlasveld/olo-mike/releases): `x86_64`,
or `aarch64` for an Olo you built yourself from that release's tag. Unpack
it and run its installer:

```sh
tar --zstd -xf mike-*-$(uname -m).tar.zst
mike/install.sh
```

That puts `mike` in `~/.local/bin`, what it starts in `~/.local/lib/mike`, and
Mike among your applications. `install.sh PREFIX` puts it somewhere else, and
`uninstall.sh` takes it away and leaves your settings, the speech models, the
journal and what Mike remembers. Mike needs [the speech models](#the-speech-models) too, and for
what it doesn't know by itself [a model it may ask](#the-model-path): Claude
or another, with a key of yours that its maker charges you for, or one on this
computer.

**Updates.** A Mike from a release asks GitHub once a day whether there is a
newer one for your Olo, and says so at the foot of its window, with Install.
Install fetches it, checks it, puts it in place, and the window goes on as the
new one, with your conversation and what you were typing. While Mike is
working on something, that waits. File ▸ Check for Updates… asks at once, and
Check for Updates Automatically turns the daily look off. In a terminal it is
`mike --check-update` and `mike --update`. GitHub hears the app's name and
nothing about you. It sees your internet address, as with any download.

**Building it** takes Rust, CMake and a C++ compiler (the toolchain is in
`rust-toolchain.toml`). `target/release/mike` runs from there, or pack it and
install that. A Mike that you built never looks for updates.

```sh
tools/build                  # Mike, its window and its overlay; checks Olo out in work/
ZSTD_LEVEL=3 tools/package work/olo-v2026.12.29 v2026.12.29-dev $(uname -m) work/dist
tar -C work/dist --zstd -xf work/dist/mike-2026.12.29-dev-$(uname -m).tar.zst
work/dist/mike/install.sh
```

## The window

Open Mike from Deskbar or the palette. It starts the Agent
Screen it acts on and shows it live beside what you said and what came of
it. Tap ⌥Space (Option and Space) and speak, or hold it while you speak; it
works from any app, also while the window is closed. You can type a command
as well. In the menu at the top you choose what Mike listens to: the
shortcut, its name, or anything.

- **Replies** can have headings, lists, tables, code and links, and the window
  draws them. Copy in Show Reply takes the words without Markdown's marks, and a
  table so that a spreadsheet takes it. The same goes for text Mike puts into
  your document or mail: no marks, unless you ask for Markdown.

  ![A reply with a table, whole over Mike's screen, with Copy and Close](docs/pictures/reply.png)

- **Another shortcut:** File ▸ Mike Settings…, Record…, and press it. The
  microphone key of an Apple keyboard (F5) mutes the microphone in Olo
  before any app sees it, so Mike can't have it. With Fn it is F5, which
  Mike can have.
- **Without the sidebar:** View ▸ Hide Sidebar (⌥⌘S) leaves the live
  screen, larger, with a bar under it that has the buttons, the field and
  what came of your last command. The arrow in that bar brings the sidebar
  back. You can also drag its edge to make it wider or put it away. Mike
  remembers how you left it.
- **Full screen:** the button at the foot of the window (or ⇧⌘F) shows Mike's
  screen on the whole of yours, in your display's own size and just as sharp,
  with an orange line round it so that you can't take it for your own. Back in its
  window it is 1440×900 again. (A screen that an older Mike or `olo-screen`
  started keeps its size until you stop and start it, in the Screen menu
  above it.) A strip over its top says what Mike does and has the
  buttons. It goes away by itself and comes back when you move the pointer
  or Mike asks something. Escape goes back. Take Control sends your pointer
  and keys to Mike's screen, and then you get the strip by moving the
  pointer to the top edge.
- **Taking over for a moment:** say “give me control” (or press Take Control), and
  your pointer and keys go to Mike's screen. Mike still hears you but does nothing
  there. A job that needs the screen waits, and the wait doesn't count for its time.
  Say “your turn again” or “you can go on” to give it back, in any of the languages
  you chose under “I speak”.
- **Another microphone or speaker:** Mike uses the ones Olo uses. In
  File ▸ Mike Settings… you can choose others for Mike alone, such as a
  headset. While one you chose isn't connected Mike hears or says nothing,
  and never takes another instead. Olo takes noise and echo out of its own
  input only.
- **A Bluetooth headset** stays in its music mode while Mike waits for the key, as Mike
  lets go of the microphone then. When you press the key the headset may need a second or
  more before it hears you. Mike shows that it waits, and its tone comes once you can speak.
- **Closing the window** leaves Mike running, with an icon in Deskbar that
  opens it again. Quit (⌘Q) ends it.

## Names and words Mike gets wrong

The speech model writes a name it doesn't know as something near it: Kowalska becomes
“Kalska”. Tell Mike once, and from then on it puts the name right before it does anything
with your words.

- **In the conversation:** click the wrong word, choose Correct “Kalska”…, and type what
  you meant. A word that Mike put right has a line under it. Click that one to see what
  was heard, or to choose Don't Correct This.
- **All of them** are in Mike Settings ▸ Words, where you add, change and remove them. A
  name with nothing beside it is one Mike should only know, so that it asks less often
  whether it heard it right.

![Mike Settings, the tab Words: names, and what Mike hears instead of them](docs/pictures/settings-words.png)

**Mike is careful with ordinary words.** If “Show” is sometimes the name Shaw, “Show me
the notes” still has to work. So Mike corrects an ordinary word only as a name: with a
capital, and not at the start of a sentence. Edit… has a checkbox to correct it
everywhere. Words that steer Mike, such as “yes” and “stop”, and words of nearly every
sentence are never corrected.

**A list you have already**, from a dictation app or your team, goes in with Import….
Mike works out how it is written, and shows what it found before it keeps anything:

| | For example |
| --- | --- |
| Text | `Kalska -> Kowalska` on each line, also with `=>`, `=`, a tab or a comma |
| A table (CSV) | `heard,correct` as the first line and `Kalska,Kowalska` below it, also with semicolons or tabs |
| JSON | `[{"from": ["Kalska", "Kovalska"], "to": "Kowalska"}]`, `[{"heard": "Kalska", "correct": "Kowalska"}]` or `{"Kalska": "Kowalska"}` |
| Names alone | `Anna Kowalska` on each line |

When a list doesn't say which word is the misheard one, Mike asks you to look, and Swap
Columns turns them round. Patterns (regular expressions) are left out, and Mike says how
many there were. A list can have 5,000 words and take 1 MB.

**From a web address** the list stays up to date: Mike looks there when it starts and
once a day. The address begins with `https`, or is on this computer. If it asks for a
key, fill that in, and the name of the header it goes in if that isn't `Authorization`. When
the address fails, Mike goes on with the list it had, and Imported Lists… says what is
wrong. What you changed or removed yourself stays that way.

Only what you say is corrected, and what you type is left alone. In Chinese, Japanese and
Korean Mike doesn't correct yet. The lists are in `~/.local/share/mike/corrections` on
this computer, and no model reads them. In a terminal:

```sh
mike words                                  # all of them
mike words add Kowalska Kalska Kovalska     # what you mean, then what Mike hears
mike words look names.csv                   # what is in a list, and how careful Mike is with it
mike words import https://example.com/names.json --key < key.txt
mike words try "mail Kalska about Friday"   # what becomes of it
```

## What Mike remembers

Tell Mike something once, and it goes by that later. What you told it and the diary are in
Mike's Memory (in the Mike menu), where you can read them and take things out.

| What you told it | The diary |
| --- | --- |
| ![Mike's Memory, the tab What You Told Mike: five lines, such as “I like my mails short”](docs/pictures/memory-told.png) | ![Mike's Memory, the tab What We Did: three things by day, with what came of them](docs/pictures/memory-diary.png) |

- **What you like and how you work.** Say “remember that I like my mails short”, or say it in
  passing: “I think purple is an ugly color”. Mike keeps your own words and says so, with
  Undo. When it uses them, “Went by …” is under the reply.
- **What you call an app.** “Always use Thunderbird for email”, or “remember that the sums are
  DeskCalc”. “Open the sums” then needs no model. When a model has found the same app for the
  same words twice, Mike asks whether to keep that name.
- **What an app does at once** you don't have to tell. “Turn off the light” works when you
  have one app for a lamp, and that app says so itself.
- **What you did together,** if you let Mike keep a diary. It asks once. The diary has a short
  line for each thing, and keeps it for a year. Ask “what did we do last week?”, or say
  “let's continue where we left off on Friday”, and Mike opens the file or the page again.
- **What you had in front.** “Go back to that email” goes to the last one, and so for a page, a
  file, an app or a word of the title. If you closed it, Mike opens it again where it can. It
  knows the last 20 things, until you quit Mike.
- **What it heard wrong.** When “Clothes the tap” comes to nothing and “Close the tab” works,
  Mike asks whether to take the first for the second from now on. After a yes it is in Mike
  Settings ▸ Words.
- **Your name,** from your account on this computer, for mails, letters and forms. Mike's
  Memory has a checkbox for that.

**To take something back,** say “forget that I don't like purple”. Mike takes those words out of
its journal too. “Don't remember this” keeps the rest of the conversation out of all of it, and
then the journal has only the numbers, such as what it cost.

**Some things Mike doesn't keep.** What you say about your health, your beliefs, money or
other people it keeps only after “remember”, and a password or a code never. Private windows
of a browser and the apps in `never_in` stay out of the diary. A mail or a web page can't make
Mike remember something: only what you say or type can.

**What a model gets to see:** with a command at most five of the things you told Mike, those that
have to do with it, and with a longer job up to thirty. What is marked Always goes with every one,
and your name with those about a mail, a letter or a form. When you ask about the past it gets the
lines of the diary that fit your question. The rest stays in `~/.local/share/mike/memory` on this
computer, in files that only you can read. In a terminal:

```sh
mike memory                              # what you told it, and the names
mike memory add I like my mails short
mike memory name email Thunderbird       # also for a folder, a file or a web address
mike memory forget email
mike memory diary                        # what you did together; on and off switch it
```

## In a terminal

Mike drives an Agent Screen, never your own screen. Start one and watch it
in Agent Screens:

```sh
olo-screen start mike
olo-screen run mike olo-styled-edit
olo-screen watch mike
```

**An Agent Screen is not a sandbox.** It has its own windows, pointer and
Chrome profile, but it runs as you: what Mike opens there has your files, your
apps' accounts and your network. What holds Mike back is what it asks before
doing (`ask_before`) and the apps you keep it out of (see
[Settings](#settings)), not the screen.

**Olo keeps a history of each Agent Screen**, with pictures of what was on it
and what was done, for a month or 512 MB, whichever comes first. That is
Olo's, not Mike's: `log_contents` and `never_in` don't change it, so an app
that Mike stays out of is in those pictures when it is open there. In Olo's
Preferences ▸ AI you can keep it for a shorter time, a day at least; it has no
off. `olo-screen stop mike` and then `olo-screen history mike --clear` empties
it.

Then speak to it. Press Enter, say a command, press Enter again:

```sh
mike listen
```

Or give it a sound file, or the words alone:

```sh
mike hear tests/speech/save.wav
mike say "export to PDF"
mike say "click refresh" --dry-run
mike chat
```

The usual menu commands work without a model in plain English, Dutch, German,
French, Spanish, Italian, Portuguese, Chinese, Japanese and Korean:
“sla het bestand op”, “maak hier een nieuwe map aan”, “sort these by date”,
“zet regelnummers aan”, “maak dit vet” with something selected, “ga naar
het einde”. “Where is Export?” or “waar zit Opslaan?” does nothing: Mike says
where it is and puts a mark round it, which leads you through the menus and
stays until you use it, say “got it”, or go on to something else. Windows work
without a model as well: “put them side by side” takes the two in front,
“zet StyledEdit links en Tracker rechts” the ones it names, and “maximize”
or “hide it” the one in use. “Undo that” puts them back.

`mike listen --auto` needs no second Enter: it hears when you've finished
speaking (`--end WAY` picks another way, see `mike endpoint`). A short command
is done at once. When you say more, Mike gives you longer to think, and it waits
when your words can't be all yet (“Open the…”). Go on before it has done
anything, and it takes all of it as one command: the small microphone beside
your words shows that it still listens.

With `--to name` the microphone stays open and Mike takes what starts with
its name: “Mike, open Mail”, or “Mike”, a tone, and then the command. Other
talk is written down on this computer to look for the name, then dropped: it
isn't shown, kept or sent. For 8 seconds after Mike has asked, answered or
offered something you can go on without the name, and “stop” works while a
job runs or Mike speaks. `--to anything` takes everything it hears as said
to it, so use it alone in a room: what the fast path doesn't know goes to
the model, whoever said it, and there a yes counts only as “Mike, yes”. Say
“only listen to your name”, “listen to everything” or “wait for the key” to
switch until Mike quits. Enter still takes your next words, and `q` with
Enter quits.

Before Mike sends, deletes, pays, signs out or runs a shell command that
can't be undone, it asks. While it listens, say “yes” or “no”: with
`--auto` the microphone opens by itself once the question has been said,
for at most 8 seconds; otherwise press Enter, say it, press Enter, or type
`y` or `n`. Silence is a no, and so is anything but a plain yes, asked
twice. In `mike chat` the next line is the answer, and `mike hear FILE
--answer yes.wav` takes it from a sound file.

“Undo that” takes back what Mike did last, all of it, with the app's own
Undo, and says what can't be taken back, such as a mail that was sent.
“Undo” alone is the app's own command.

When a job is about someone whose name is neither on the screen nor among the
[names Mike knows](#names-and-words-mike-gets-wrong), Mike first asks whether it
heard the name right (“Did you say “Tom Varinga”?”).

`--dry-run` decides without acting, `--fast-only` never asks a model,
`--screen NAME` picks another screen. Each command prints what was heard,
which path decided, what was done and how long each part took, and is
added to `~/.local/state/mike/commands.jsonl`.

## The speech models

There are two to choose from, in Mike Settings ▸ Listening ▸ Hears with. Both run on this
computer, and what you say stays there.

| | Quick | Accurate |
| --- | --- | --- |
| Model | Cohere Transcribe 2 Nano | Cohere Transcribe 2 |
| To download | 0.5 GB | 1.4 GB |
| Memory | 0.6 GB | 1.5 GB |
| A command takes | about 0.1 s | about 0.4 s |
| Right of 150 commands in Dutch | 116 | 130 |
| Right of 150 commands in English | 90 | 104 |

Those were commands for a smart speaker, by many people
([how they were measured](docs/MEASURED.md#hearing-people)). When you choose one that isn't here,
Mike downloads it from Hugging Face and hears with the other until it has come. Without a
window, `mike hearing` shows both and `mike hearing fetch quick` gets one:

```sh
mike hearing fetch quick
```

Mike looks for them in `~/.local/share/mike/models`, then among the models Carbon keeps in
`~/.local/share/carbon/models`. `MIKE_STT_MODEL`, or `listen.speech_model` in the settings,
names another GGUF file that transcribe.cpp reads. `MIKE_LANGUAGE=nl` tells it you speak Dutch.

Commands work in the languages chosen under “I speak” in Mike Settings (the
setting `listen.languages`; `MIKE_LANGUAGE=en,de` for one run): English, Dutch
and Olo's own language unless you choose others. “Stop” and “no” count in all
of them. Mike's window is in the language Olo is in, and what Mike says itself
in the one you last spoke; a yes or a no alone doesn't change that. Nobody who grew up with them has checked the eight
newer languages or the Dutch texts yet: a wrong or odd word is a line to mend
in [data/speech](data/speech) (what you say),
[data/replies.txt](data/replies.txt) (what Mike says) or
[overlay/src/words.txt](overlay/src/words.txt) (its window).

Two small ones tell it when someone speaks and when a command has ended (30
MB together). The window and `mike listen --auto` need them:

```sh
mkdir -p ~/.local/share/mike/models
curl -L -o ~/.local/share/mike/models/silero-vad-v6.2-F32.gguf \
  https://huggingface.co/handy-computer/silero-vad-v6.2-gguf/resolve/a9b2d61c20ae4ddf3644edb34969e8185a485448/silero-vad-v6.2-F32.gguf
curl -L -o ~/.local/share/mike/models/sava-Q8_0.gguf \
  https://huggingface.co/handy-computer/sava-gguf/resolve/14148ff23a26fb049b8491388b9b23c3ddd05834/sava-Q8_0.gguf
```

## The model path

Commands the fast path isn't sure of go to a model, with the screen as
text and a tool for each kind of action.

You choose who that is, and until you do Mike asks no one and says so. What the
fast path matches still works. The first command that needs a model gets a
button, Choose…, that opens Mike Settings ▸ Models. When you have chosen, the
same command has one that says Do It Now.

![The settings, at Models: who Mike can ask, whom it asks, and how each model did in Mike's own tests](docs/pictures/settings-models.png)

- **Add a Key…** takes a key, sees whose it is and tries it at once.
- **Try It** has the one you selected make a word bold on a made-up screen, and
  says what it chose, how fast and for how much.
- **Which models** has those of whom you chose, with how each did in Mike's own
  tests, and takes the name of another. **Compare With Others…** puts everyone's
  beside each other.
- **See What Is Sent…** shows Mike's screen as a model reads it.

When a model can't be asked, the conversation says why, with a button for what
helps: another key, the provider's page for your credit, or trying again. With a
second provider ready there is also Ask Claude Instead (or whoever it is), for
that command alone.

`mike providers` lists the same in a terminal:

| Name | Who answers | What it needs |
| --- | --- | --- |
| `claude` | Claude | a key, or a sign-in from `ant auth login` |
| `openai` | OpenAI | a key |
| `openrouter` | the models OpenRouter has | a key |
| `olo` | ChatGPT, through Olo's Token Manager | a Codex account there |
| `ollama` | [a model on this computer](#a-model-on-this-computer) | Ollama running, and `models.operator` with the model's name |

```sh
mike providers add openai                    # asks for the key and doesn't show it
mike settings set models.provider openai
mike providers check openai                  # one small question, which costs a little
```

If you have a key or a sign-in for Claude and choose nothing, that counts as
choosing Claude. Mike takes the first it finds: `ANTHROPIC_API_KEY`, the file
`~/.config/mike/anthropic-key`, or the sign-in. The other keys come from
`OPENAI_API_KEY` or `OPENROUTER_API_KEY`, else from `~/.config/mike/keys/NAME`.
Only you may read these files, and Mike refuses one that others can read.

Mike never goes to another provider by itself, also when yours is busy or
refuses the key. When it is busy, Mike asks it once more. The screen's text goes
to whoever you choose, so choose someone you trust with it.

OpenRouter passes the text on to the company that runs the model you ask. Mike
allows only companies that, by OpenRouter's account, don't train on it, and that
keep it only to look for abuse, if at all. Claude, GPT and Gemini all run at such
companies. On 31 December 2026 half of OpenRouter's models that can work with Mike
did, and few of the free ones. For another, Mike says that it has no such company.

[Longer jobs](#longer-jobs) go to the one you choose as well, if that is Claude
or OpenAI. The others can't do
them with Mike, and it says so when a job comes up. To have commands done by one
and jobs by another, name the second in `models.worker_provider`:
`mike settings set models.worker_provider claude`. In our test of six jobs
OpenAI's GPT-6.1 Terra did them as well as Claude Sonnet, for half the money and
in about twice the time.

A server of your own that speaks OpenAI's Responses API gets a name and an
address in the settings file:

```toml
[models]
provider = "desk"
operator = "qwen3:8b"            # the model to ask for

[providers.desk]
url = "http://192.168.1.20:8080"
free = true                      # nothing to pay for a call; without it, calls count for your budgets
```

A key for it (`mike providers add desk`) goes only to an https address or to
this computer.

With Claude the model is Claude Haiku 5.5, without thinking: on one-step
commands it chose as well as Sonnet 5.6 and Opus 5.6, as fast, for a 35th of
Opus's price, and it did all of our tasks of several steps too
([docs/MEASURED.md](docs/MEASURED.md)). `MIKE_MODEL` picks another
(`MIKE_MODEL=claude-opus-5-6`), `MIKE_EFFORT` its effort (`low`), and
`MIKE_THINKING=on` lets Haiku think.

Each of the others has a usual model too, apart from Ollama and your own
servers. OpenAI's is GPT-6.1 Terra, without thinking: it was as good and as
fast as Haiku in our tests, and costs about three times as much, a quarter of
a cent for a task of a few steps. GPT-6 Luna (`models.operator = "gpt-6-luna"`)
is twice as fast and cheaper than both, and got a third of those tasks wrong
([docs/MEASURED.md](docs/MEASURED.md)). OpenRouter's is Claude Haiku 5.5, as
good and as fast as when Anthropic is asked directly. For another, give its name
there, such as `models.operator = "google/gemini-3.8-flash"`: that one did 11 of
12 tasks, for a cent each. OpenRouter lets a new account ask a model 20 times a
minute, which two or three longer commands can reach. If you named a model in
`models.operator` or `models.worker` for one provider, change or remove that
line when you choose another. `MIKE_PROVIDER` chooses for one run, and
`MIKE_MODEL_BASE` and `MIKE_MODEL_KEY` point one run at an address of your own.

Every provider's calls count for your budgets, except those of Token Manager
(your subscription answers them), of Ollama and of a server you call free.
OpenRouter says what each call cost. For the others Mike knows the prices of
Anthropic's and OpenAI's models. One it doesn't know counts at the dearest
one's price, unless `[prices.MODEL]` in the settings gives its own.

### A model on this computer

With `ollama` nothing of your screen leaves the computer, and there is nothing
to pay. It is slower and wrong more often. On our laptop (Apple M1 Pro, on its
processor alone) Qwen 3.5 4B chose right for 16 of 23 commands of one step, in
ten seconds each, and finished 3 of our 12 tasks of several steps. Haiku and
Terra did all of those ([docs/MEASURED.md](docs/MEASURED.md)). It can't do
longer jobs with Mike.

It needs:

- **Ollama 0.13.3 or later**, the first with the API that Mike uses. Fedora 44's
  package is older; [ollama.com](https://ollama.com/download/linux) has a newer
  one.
- **A model that can use tools, with room for 16,000 tokens.** Ollama gives
  4,096 on a computer without a large graphics card, and a command of several
  steps needs up to 10,000.
- **Memory.** This model takes 4 GB. Beside that Ollama's server keeps up to 8 GB
  of earlier conversations. `LLAMA_ARG_CACHE_RAM=512` in the environment of
  `ollama serve` limits that to 512 MB; it then took 6 GB in all.
- **Fewer threads than processors.** Olo keeps one processor for itself
  (Preferences ▸ Performance ▸ Scheduler ▸ Kept Core). Ollama doesn't see that.
  On a processor with one thread to a core, such as Apple's, it starts one too
  many, all the others wait for that one, and it was more than twenty times
  slower.

The room and the threads go in a model of your own, made from one you download:

```sh
ollama pull qwen3.5:4b                       # 3.3 GB
printf 'FROM qwen3.5:4b\nPARAMETER num_ctx 16384\nPARAMETER num_thread 7\n' > Modelfile
ollama create mike -f Modelfile
mike settings set models.provider ollama
mike settings set models.operator mike
mike providers check ollama                  # the first answer takes longest: the model has to load
```

7 threads suit eight fast cores of which Olo keeps one; take one less than you
have. Try It in Mike Settings says so when the model has too little room. Mike
gives a model on this computer three minutes to answer and the others one.

## Longer jobs

Some requests are work rather than commands: “find a quote by Le Guin about
patience for this mail”, “what do my notes say about the roadmap?”, “make
a folder for each month of next year”. The model hands these to a worker, which
runs beside Mike while you go on: Claude Sonnet 5.6, or GPT-6.1 Terra if you chose
OpenAI. It can search
the web, use [your own services](#your-own-services-mcp) and act on the
screen. “Summarize the front page of Hacker News in a draft email” needs no
open mail: the job opens your mail app, starts the message and offers you the
text there. One line says what it is doing: what it searches for, the menu
command it chooses (“Choosing File ▸ Save”) or what it is thinking about.
Beside that are the step of its plan, the time and the cost. Text it writes
for you is offered, with its sources, and goes in only when you say “put it
in”; “another one” asks for a different one and “no” leaves it out. “Stop”
ends a job, “wait” and “go on” pause it, and when it asks you something,
your next words are the answer (“open Mail” or “go to Tracker” still does
that, and the job waits on). A job ends at 60 model calls, 10 minutes or
$0.50, whichever comes first (`[limits]` and `[budget]` in the settings).
Say so when one may take more: “… and take up to twenty minutes”, or while
it runs, “give it another ten minutes” or “you can spend a dollar”.

![A job at work, in dark: what it is doing, the step of its plan, the time and the cost](docs/pictures/job.png)

`mike chat` is a conversation typed rather than spoken: each line is taken
as heard, with jobs running beside it. `mike job WORDS…` gives the words
to the worker directly, and asks on the terminal what the job asks
(`--accept` puts its first suggestion in). Both cost money; a job like the
ones above cost between $0.03 and $0.12 with Claude ([docs/MEASURED.md](docs/MEASURED.md)).

`mike eval` compares models on the commands in `tests/eval/commands.json`.
It calls each model about 50 times, which costs money: `--budget DOLLARS`
stops it there (2 unless you say). `--models` names them, with how each is
asked after a slash: `claude-haiku-5-5/off,openai:gpt-6-luna/off,openai:gpt-6.1-terra/medium`
compares Haiku and Luna without thinking and Terra at medium effort. `openai:`
and `openrouter:` take the key in `OPENAI_API_KEY` or `OPENROUTER_API_KEY`,
else in the file `~/.config/mike/keys/openai` or `…/openrouter` (which only you
may read); `olo:` asks Token Manager and `ollama:` this computer.
`tests/eval/routing.json` checks which
requests the model hands to the worker, answers or does itself, and
`tests/eval/overheard.json` whether it leaves alone what was said to
someone else. `cargo run --release --example everyday -- FILE… --misses`
says how many of a file's commands need no model, which costs nothing.

## Your own services (MCP)

Mike's jobs can use any [MCP](https://modelcontextprotocol.io) server: your
notes, your calendar, your team's tasks. Add one in Mike Settings ▸ Services,
and then ask as you would ask for anything else: “what do my notes say about
the roadmap?”.

![The settings, at Services: three MCP servers, two with their tools and one to sign in to](docs/pictures/settings-services.png)

- **Add…** takes a server with an address, or a program that Mike starts. It
  can get in without signing in, with a token, or by a sign-in in your browser
  (Sign In…).
- **The list** says of each whether it answers and how many tools it has, or
  what is wrong.
- **Remove…** takes one out again, with its sign-in or the token Mike kept.
- **Notes…** is for what Mike should know about it: what you use it for, and how.
  Some services say little about themselves, or don't know your habits (“my work
  tasks are under Office”). A job reads your notes after what the service says of
  itself, and they go first. Commands don't read them.

A service can also have documents to read, such as a guide to its tools. A job
sees which there are and reads the ones it needs.

Adding, removing and notes take effect at once, without Save. A token you type there
goes in a file of its own in `~/.config/mike/tokens` that only you can read,
and never in `settings.toml`.

A tool that its server marks as read-only runs without a question. Any other
asks you first, unless you turn that off (Permissions ▸ Changes in connected
services). What a tool finds goes to whoever does the job, with the rest of it.

The same in a terminal:

```sh
echo '{"url": "https://example.com/mcp", "oauth": true}' | mike mcp add notes
mike mcp sign-in notes       # prints the address to open in your browser
mike mcp check notes         # does it answer, and with how many tools?
mike mcp                     # every server's tools, which ask first, and what it has to read
echo 'My reading notes. Titles are in Latin.' | mike mcp notes notes
mike mcp remove notes
```

`add` reads `url` or `command`, and one of `token`, `token_file` and `oauth`.
`notes` reads your notes about a service; without a word in them, they go.
What a server needs beyond that goes in [the settings file](#settings), under
`[mcp.servers.NAME]`: `env` for a program, `client_id`, `scopes` and
`redirect_uri` for a sign-in, `timeout_s`, and `allow`, `ask` and `refuse` with
the names of its tools.

## The overlay

While Mike listens (and in `mike chat`), a bar at the top of the screen it
acts on shows what it hears and does, an outline round each widget just
before Mike clicks or types there, each job with its plan, time, cost and
a Stop button, and cards for suggestions (No, Another One, Put It In),
answers and questions. It takes no keys, and clicks pass through it except
on its buttons.

| “Where is Export to PDF?” | “Move it to the Trash.” |
| --- | --- |
| ![A mark round the File menu, and the answer at the top of the screen](docs/pictures/where.png) | ![Mike asks before it moves a file to the Trash](docs/pictures/asks.png) |

The overlay is `mike-overlay`, built with Olo's kit at a release tag, as
Carbon is:

```sh
tools/build          # checks Olo out in work/ (2.4 GB) and builds it
```

Mike finds it beside its own program (`mike-core`), in `MIKE_OVERLAY`, or on
the PATH, and starts it on the screen with `olo-screen run`. One that is
still there from another version of Mike is ended first. `[feedback] overlay` is `full`, `minimal` (only what
Mike hears and does) or `off`.

## Hearing Mike

While it listens, Mike plays short soft taps (listening, stopped, done,
needs your yes, failed) and says answers, questions and suggestions aloud,
in the language you spoke, with Piper's voices on this computer. Of a long answer
it says the first sentences, about 15 seconds, and that the rest is on the screen.
“Read it out” has it say all of it, and “read the rest” what it left out. The whole
answer is in the conversation; in full screen, or with the sidebar put away, the button
Show Reply shows it over Mike's screen. “Show me the rest” does that anywhere, and opens
Mike's window for it when that is closed. Of a table or code it says only that it is
on the screen. The key you
speak with stops it talking, and so do Escape in its window (in full screen
it closes the reply or goes back instead) and a command you type. While the microphone is open,
its name or “stop” does too, if Olo's voice service takes Mike's own voice
out of the microphone.

Choose a voice for each language in Mike Settings ▸ Speaking: thirty in all,
men's and women's, American and British for English. **Listen** lets you hear
one, and the slider sets how fast Mike speaks. A voice is 63 MB and is fetched
when you listen to it or save it, and checked against its SHA-256. For the
languages you speak, `mike voices fetch` gets the usual ones at once:

```sh
mike voices fetch
```

**A service can speak for Mike**, if you like its voices better: ElevenLabs or
Gemini through OpenRouter, or OpenAI. Mike Settings ▸ Speaking compares how soon
each begins and what it costs, and has all the voices of the one you choose. They
are made by a computer too. All that Mike says aloud goes to that service then, answers that
quote a mail or a note as well. When it can't speak, or your budget is spent, the voice on
this computer takes over, and Mike tells you once. OpenAI's may change a word now and then.

`mike voices` lists the voices it knows and `mike voices try NAME` lets you
hear one. `mike voices of gemini` has those of a service, and `mike voices try
gemini:Puck` costs what a reply does. If you use two languages, each answer comes in the one you just
spoke, with that language's voice. Mike needs espeak-ng's library
(`espeak-ng` on Fedora) for the phonemes; without it, or without the
voices, Mike shows what it would have said. `[feedback]` in the settings
sets `speech` (always, answers, off), `sounds`, `speech_rate` and a voice for each
language (`voice_en`, `voice_nl`, `voice_de`, `voice_fr`, `voice_es`,
`voice_it`, `voice_pt`), and `voice_from` who speaks (here, elevenlabs, gemini,
openai), with a voice for each (`voice_gemini`). Mike has no voice of its own for
Chinese, Japanese and Korean, so unless a service speaks it shows its answers in
those and says nothing. `mike chat`, `say` and `hear` stay silent.
[crates/mike-voice](crates/mike-voice/README.md) says how the voice was
chosen and measured.

## Settings

Mike reads `~/.config/mike/settings.toml`, or `settings.toml` in
`$MIKE_CONFIG_HOME/mike` or `$XDG_CONFIG_HOME/mike` when one of them is set.
Every setting has a default, so the file holds only what you change. File ▸
Mike Settings… has the ones you are most likely to change: how Mike listens
and speaks, whom it asks, the names it should know, the apps it stays out of or only looks
in, what it asks before, [the MCP servers its
jobs may use](#your-own-services-mcp) and what it may spend. That window and
`mike settings set NAME VALUE` change one line of the file and leave the rest,
your comments too. A list with spaces in its names goes in brackets (`mike
settings set listen.vocabulary '["Ursula Le Guin", "Olo"]'`), and a list you
wrote over several lines is left for you to change:

```toml
[models]
provider = "claude"
operator = "claude-haiku-5-5"
worker = "claude-sonnet-5-6"
worker_effort = "medium"

[listen]
key = "Alt+Space"  # the window's shortcut; "" for none
mode = "auto"    # commands end by themselves, as with --auto
to = "key"       # or "name" or "anything", as with --to
name = "Mike"    # what it answers to, one to three words
vocabulary = ["Ursula Le Guin"]  # names Mike should know; Mike Settings ▸ Words has more
microphone = "default"  # the one Olo uses, or a PipeWire source's name (wpctl status -n)

[feedback]
speaker = "default"  # the one Olo uses, or a PipeWire sink's name

[act]
never_in = ["Passwords"]  # apps Mike never reads or acts in
look_only = ["Thunderbird"]  # apps it reads and scrolls, and does nothing else in
instructions = "Keep what you write short."  # Mike's Memory has these lines too
ask_before = ["send", "delete", "pay", "sign-out", "mcp-write", "shell", "name"]

[memory]
told = true      # false: Mike neither keeps nor uses what you tell it
diary = "on"     # or "off"; "ask" until you have said
name = "account"  # your name for mails, letters and forms, or another, or "" for none

[privacy]
keep_audio = true  # recordings, in ~/.local/state/mike/sound for keep_days

[budget]
day = 2.0        # dollars a day, local time
month = 20.0
job = 0.5

[mcp.servers.notes]
url = "http://127.0.0.1:8080/mcp"
token_file = "~/.config/notes/token"
timeout_s = 120  # for a server that takes its time

[prices.claude-opus-5-6]
input = 4.0      # dollars per million tokens
```

The groups are `listen`, `models`, `limits`, `act`, `feedback`, `web`, `memory`,
`privacy`, `budget`, `prices`, `providers.NAME` and `mcp.servers.NAME` (see
[docs/DESIGN.md](docs/DESIGN.md), “Settings”). The environment variables
`MIKE_PROVIDER`, `MIKE_MODEL`, `MIKE_EFFORT`, `MIKE_THINKING`,
`MIKE_MAX_STEPS`, `MIKE_WORKER`, `MIKE_WORKER_EFFORT`, `MIKE_LANGUAGE`,
`MIKE_STT_MODEL`, `MIKE_THREADS`, `MIKE_SCREEN` and `MIKE_MODEL_BASE` win over
the file. When a line of the file is wrong, Mike names the line and the
setting, keeps that setting's default and reads the rest. A wrong line about
who Mike asks makes it ask no one. Keep tokens out of the file: put each in a file only you can read and
name that file with `token_file`.

`never_in` names an app by part of its app id or its window's title. Mike
can start such an app and switch to or from its window, but reads nothing
in it, does nothing there, and tells no model its titles; that holds for
commands, jobs and suggestions alike. `look_only` names them the same way:
Mike reads and scrolls those and can point at things in them, but clicks,
types and chooses nothing there. An app in both lists is closed to it.

`instructions` go along with every command that a model answers and with every
job. What you say at the moment comes first, and nothing in them counts as a
yes to what Mike must ask about. They are in [Mike's Memory](#what-mike-remembers), marked
Always, and what you tell Mike to do with everything goes there as well.

`ask_before` is what Mike asks about:
leave one out and it goes ahead without asking. With `mcp-write` left out,
the tools a server's own `ask` list names still ask. A microphone or
speaker that is named but isn't there gives no sound until it is; Mike never
takes another instead.
Names in `vocabulary` are in Mike Settings ▸ Words too. They need no question, and are
offered when Mike heard something near them. A speech model that takes words to listen for
(Parakeet Ultra, not Cohere Transcribe) gets those in `vocabulary`.

`mike settings` prints every setting in effect and where it came from, and
never a key or a token. `mike cost [today|week|month|all] [--by
model|path|day]` adds up what the model calls cost, from the journal. From
80% of a budget Mike warns you; at 100% it asks no model until the day or
the month is over, a job stops, and commands the fast path matches still
work.

| What Mike may do | How it speaks |
| --- | --- |
| ![The settings, at Permissions: the apps Mike stays out of, and what it asks before](docs/pictures/settings-permissions.png) | ![The settings, at Speaking: who speaks for Mike, what each costs, and the voice](docs/pictures/settings-speaking.png) |

## Looking inside

```sh
mike screen               # the screen as the model reads it, and its size
mike ping                 # the round trip to whoever Mike asks
mike endpoint             # ways of telling a command has ended, judged
```

## Tests

```sh
cargo test --release     # some need the speech model and the voices
tools/make-speech        # the spoken commands in tests/speech, again
tools/make-pauses        # the ones with pauses, in tests/speech/pauses
target/release/mike bench tests/speech/*.wav
tools/open-mic           # an open microphone and the window's protocol, end to end, in a sound system of its own
tools/build --test --clippy  # all of Mike, the overlay and the window too
tools/try-jobs           # jobs, their limits, what is spent, what Mike remembers and “undo that”, on an Agent Screen
tools/try-window         # Mike's window: whom Mike asks, a key, words it gets wrong, its memory, and what goes wrong
tools/run-tasks          # twelve tasks of several steps, by several models; it asks real models and costs money
tools/run-jobs           # six longer jobs, the same way
tools/pictures           # the pictures on this page, again
```

`open-mic`, `try-jobs`, `try-window` and `pictures` put a stand-in in the place of
Claude, and the middle two of OpenAI too, so they cost nothing. (`run-jobs` stops at `--budget`, $1 unless you say.) Each says at its top which Agent Screens it needs.
