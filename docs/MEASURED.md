# What was measured

On a MacBook Pro 14" (M1 Pro, 32 GB) under Fedora Asahi, 29 December 2026,
release builds, on the processor only (seven fast cores), with little else
running. The spoken commands are synthetic (`tools/make-speech`: flite's
"slt" voice for English, espeak-ng for Dutch), 0.8 to 1.9 seconds each.

Mike was called Hark until 30 December 2026. Where the name itself was
measured, this page says Hark still.

## Speech to text

`mike bench tests/speech/*.wav`: each file five times after a warm-up, the
middle time.

| Model | Size | Load | Warm-up | One command |
| --- | --- | --- | --- | --- |
| Cohere Transcribe 2 Nano (Q8_0) | 528 MB | 19 ms | 58 ms | **49 to 89 ms** |
| Cohere Transcribe 2 (Q8_0) | 2.35 GB | 142 ms | 742 ms | 116 to 237 ms |

Load times are with the file in the page cache. Both wrote the same
English: 14 of the 15 English commands word for word. Both heard "Make the
text bigger" as "bitter", which is how flite says it. Neither streams in
transcribe.cpp 0.6 (`supports_streaming` is false), so the words are
written once the person stops.

The Dutch commands from espeak-ng were misheard by both, with and without
`MIKE_LANGUAGE=nl` ("Scroll omlaag" became "Stroom omlaag"; "Open Tracker"
became "Open Docker" and "Open to ACA"). espeak-ng's Dutch is hard for
people too, so this says nothing yet about a person speaking Dutch.

### Hearing people

How well does Mike hear people, and would a service do better? On 1 January 2027, with `tools/ears`
and `examples/ears.rs`: 150 commands in Dutch
([Speech-MASSIVE](https://huggingface.co/datasets/FBK-MT/Speech-MASSIVE)) and 150 in English
([SLURP](https://zenodo.org/records/4274930)), said by people. The English ones are 59 different
sentences, most of them said more than once. Each was heard as it is, and with three others
talking 5 dB below. Nano and Cohere Transcribe 2 ran on this computer. The services were GPT-Transcribe, told to expect
Dutch and English, and two through OpenRouter that found the language out themselves.
“Once more” was worked out afterwards, from a run with each language named.

| | Letters wrong | Commands without a fault | Nothing heard |
| --- | --- | --- | --- |
| **Dutch, quiet** | | | |
| Nano, as Mike uses it | 6.4% | 116 of 150 | 9 |
| Nano, and once more with the language it seems to be | 3.9% | 121 of 150 | 4 |
| Nano, told that it is Dutch | 3.7% | 124 of 150 | 5 |
| Cohere Transcribe 2, the larger one | 1.2% | 131 of 150 | 1 |
| GPT-Transcribe, a service | 1.0% | 129 of 150 | 0 |
| ElevenLabs Scribe v3, a service | 1.8% | 125 of 150 | 0 |
| Voxtral Small Transcribe 3.1, a service | 1.8% | 122 of 150 | 0 |
| **Dutch, others talking** | | | |
| Nano, as Mike uses it | 29.5% | 45 of 150 | 4 |
| Nano, and once more | 29.2% | 45 of 150 | 3 |
| Cohere Transcribe 2 | 19.2% | 70 of 150 | 3 |
| GPT-Transcribe, a service | 27.8% | 48 of 150 | 0 |
| ElevenLabs Scribe v3, a service | 27.6% | 53 of 150 | 0 |
| Voxtral Small Transcribe 3.1, a service | 35.6% | 39 of 150 | 3 |
| **English, quiet** | | | |
| Nano, as Mike uses it | 7.6% | 90 of 150 | 0 |
| Nano, and once more | 7.6% | 90 of 150 | 0 |
| Cohere Transcribe 2 | 5.7% | 103 of 150 | 0 |
| GPT-Transcribe, a service | 5.5% | 104 of 150 | 0 |
| ElevenLabs Scribe v3, a service | 8.0% | 89 of 150 | 0 |
| Voxtral Small Transcribe 3.1, a service | 9.8% | 89 of 150 | 5 |
| **English, others talking** | | | |
| Nano, as Mike uses it | 41.5% | 28 of 150 | 5 |
| Nano, and once more | 41.6% | 28 of 150 | 0 |
| Cohere Transcribe 2 | 32.4% | 51 of 150 | 6 |
| GPT-Transcribe, a service | 38.7% | 37 of 150 | 15 |
| ElevenLabs Scribe v3, a service | 41.3% | 33 of 150 | 1 |
| Voxtral Small Transcribe 3.1, a service | 46.2% | 27 of 150 | 11 |

Spaces, capitals, marks and digits don't count: “trein kaartje” is “treinkaartje”, and “2” is
“twee”. For the middle recording Nano took 118 ms, the larger model 338 ms, GPT-Transcribe 466 ms,
Scribe about 600 ms and Voxtral about 520 ms. Nano took 627 MB of memory at most, the larger model 2.4 GB.
The services cost about $0.37 together for the 600 recordings.

- **Nano sometimes takes Dutch for English:** “maak nu koffie” became “Mark New Coffee”. Or it
  writes nothing at all. Told the language, it does that less. Hearing a command a second time,
  with the language that the first words are in, gets most of that back in a quiet room.
- **The larger model does better than Nano everywhere here,** most of all in Dutch and with others
  talking. It is 2.4 GB, and was there already for another app.
- **A smaller file of the larger model does as well:** `Q4_K_M` got 351 of the 600 without a fault,
  and `Q8_0`, the one in the table, 355. It is 1.4 GB to download instead of 2.4, and took 1.5 GB of
  memory at most. But it is slower here: 0.48 s for the middle one of 20 recordings, against 0.37 s.
- **Its name is heard as well by both files** of the larger model: `tools/open-mic name names anything
  vocabulary patience` has no failures with either. “Scroll down” after the name, a command that
  needs no model, took 0.40 s from the last word to the action with the larger one and 0.10 s with Nano
  (`tools/open-mic better`, once each).
- **No service does better than the larger model.** In a quiet room GPT-Transcribe is as good: in
  Dutch it alone had 12 commands right, and the larger model alone 14. With others talking the
  larger model is ahead of all three, 30 against 8 with GPT-Transcribe in Dutch.
- **The commands aren't Mike's.** They are for a smart speaker, with names and stations in them. So
  the differences say more than the numbers. The recordings are public, so any of these models may
  have learned from them. The others talking were mixed in, not recorded in one room.

## Reading and acting on a screen

`olo-screen` on an Agent Screen with four Olo apps, each command timed from
the shell:

| What | Time |
| --- | --- |
| `windows`, `tree --window N --json --visible-only`, `menus` | 2 ms each |
| `invoke` a menu command, quick | 4 ms |
| `key`, `type`, `focus`, quick | 73 to 75 ms |
| any action, settled (the default) | about 300 ms |

A quick `key`, `type` or `focus` spends nearly all its time waiting after
the input: `apps/screen/src/find.rs` (`after`) sleeps 40 ms, then reads the
focus every 30 ms until it reads the same twice. The input itself lands in
a few milliseconds, as `invoke`'s 4 ms shows. The settled answer waits for
a quarter of a second without change.

The speech engine was built for this very processor until 30 December 2026.
Since then it is built for any recent one. `mike-core bench` on the 21
commands in `tests/speech`, twice with each build in turn: the same words,
and 69 ms on average against 70 ms.

## From the end of speech to the action, without a model

`mike hear FILE… --screen mike --fast-only` on an Agent Screen running
StyledEdit, DeskCalc, Terminal and Tracker, with StyledEdit in front. A dry
run (`--dry-run`) of all 18 recordings: the fast path decided 9, each within
a millisecond, so the time from the end of speech to the decision was the
speech model's, 58 to 97 ms. It left the other 9 to the model path: commands
for apps that weren't in front ("Show hidden files", "Press 7"), words it
wasn't sure of ("Make the text bitter") and the misheard Dutch. One of its 9
was wrong: "New tab." chose File ▸ New, in an app without tabs. (Fixed: it
now goes to the model path there, and still chooses New Tab in Terminal.)

Four of them for real, while the model comparison below ran beside them:

| Said | Speech to text | Action | End of speech to action |
| --- | --- | --- | --- |
| “Type Hello World” | 106 ms | type, 2 ms | 108 ms |
| “Go to Desk Calc.” | 132 ms | focus, 75 ms | 207 ms |
| “Open styled edit.” (running, so a switch) | 263 ms | focus, 74 ms | 338 ms |
| “Scroll down.” | 99 ms | scroll, 235 ms | 337 ms |

## Everyday commands, without a model

On 30 December 2026 the fast path learned what people say for the usual
menu commands (`src/sayings.rs`). To measure that fairly, a Claude agent
that was told not to open Mike's code wrote two sets of sentences for the
saved screens of StyledEdit, Tracker, Terminal and DeskCalc: each has 60
Dutch and 40 English commands, and 30 or 40 other sentences that must do
nothing (“Ik heb het bestand al opgeslagen”). `cargo run --release
--example everyday -- tests/eval/everyday.json` plans them all without
doing anything, and takes something to be selected.

| | First set | Second set |
| --- | --- | --- |
| Right before the sayings | 1 of 100 | 2 of 100 |
| Right, the first time the set was used | 46 of 100 | **68 of 100** |
| Right after its misses were read and used | 93 of 100 | 92 of 100 |
| Wrong, the first time / at the end | 1 / 0 | 0 / 0 |
| Other sentences acted on | 0 of 30 | 0 of 40 |

68 is the number to go by: the list had learned from the first set by then
and not yet from the second. The third row says only that the misses were
fixed. (For the first two numbers of the first set, nothing was selected.)
The rest go to the model as before. None of the 26 sentences in
`tests/eval/overheard.json` that must do nothing did anything. A plan takes
at most 1.4 ms on the saved screens, and took 0 to 4 ms on a live one.

Floris's 13 commands (below), in the words the speech model wrote: 7 needed
no model before, 11 do now, and 13 with something selected, as “make this
bold” and “maak dit vet” are left to the model when nothing is.

On an Agent Screen, 17 commands were carried out and their effect read back
from the app or the file, in StyledEdit (to the end and the start, save,
select all, bold, italic, copy, wrapping) and Tracker (new folder, list
view, sorting, hidden files), and by opening StyledEdit and Mail: 17 of 17.
That run found what the saved screens hadn't shown: StyledEdit gives its
text as a field of one line, so “ga naar het einde” did nothing at first.
Save is off in a file without changes, and goes to the model then.

## The model path: which Claude

`mike eval --runs 2 --budget 2` on 29 December 2026: 23 commands with
known right answers (`tests/eval/commands.json`) on the four saved screens
(`tests/fixtures`), each model's first tool call timed from the request to
the whole reply, and judged. Every model got the same tools, instructions
and screen text, at low effort, one tool call at a time; the models took
turns on each command, and both runs used one connection. The tools and
instructions (about 1,700 tokens) came from the prompt cache after the
first call; the screen and the words (about 1,200) did not, as in use. Each
call read about 2,900 tokens and wrote 48 to 75.

| Model | Right | Middle time | Slowest 1 in 10 | Cost of one call |
| --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking | 44 of 46 | 1067 ms | 1233 ms | $0.0002 |
| Haiku 5.5 | 42 of 46 | 996 ms | 1448 ms | $0.0002 |
| Sonnet 5.6 | 45 of 46 | 926 ms | 1323 ms | $0.0037 |
| Opus 5.6 | 44 of 46 | 1184 ms | 1603 ms | $0.0073 |

The 184 calls cost $0.52 in all. The two runs agreed to within about
100 ms per model.

The misses say little about the models:

- “Write hello world and save it.” (6 misses, every model but Sonnet):
  StyledEdit's text field has no name, so the models named it by its role
  (“TextInput”), which `olo-screen` can't find. That is Mike's to fix.
- “What is twelve times eight?” (Haiku with thinking, both runs) was
  answered (“96”) instead of worked out in DeskCalc, which a person may
  well prefer.
- “Clear the screen.” in Terminal (Sonnet, one run) pressed Ctrl+L, which
  clears a shell too.

So on one command at a time the four are about as good, and the wait is
about a second whichever is asked: what costs the time is the round trip
and reading the prompt, not the model's thinking, which at low effort is a
few dozen tokens. Opus is about 150 to 250 ms slower and costs 35 times what
Haiku does. Requests that need several steps, where a bigger model may
plan better, weren't judged beyond their first action.

Two whole commands on the `mike` screen, each a new process (`mike say
--model-only`), so each paid for a new connection:

| Model | Said | First call | Action | End of speech to action | Done (second call) |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking | “Make this line a heading.” | 3380 ms | 307 ms | 3.7 s | 5.4 s |
| Opus 5.6 | “Undo that.” | 1029 ms | 304 ms | 1.3 s | 2.5 s |

`mike listen` keeps one connection for the session and opens it while the
speech model loads, so its commands don't pay for one.

## Where Mike's calls go

This computer's shells set `HTTPS_PROXY` to Olo's Token Manager
(127.0.0.1:17892). Token Manager serves Claude's requests from its pooled
subscription accounts only for the programs it knows as Claude Code
(`crates/pool/src/peer.rs`, `is_client`); any other program's connection
goes straight through, untouched. So Mike's calls reach Anthropic as Mike
sends them, with the person's API key, and are billed to it.

## Widgets without a name

StyledEdit's text field has no name, and every model named it by its role
(“TextInput”), which `olo-screen` couldn't find. Mike now lists such a
widget with an index among those of its role, lets a model leave the name
out, and reads a role given as a name as the role; `olo-screen` finds a
widget by its role alone (checked on a live screen). With that, and the
answer key taking a click into the empty field or filling it in as right,
Haiku 5.5 without thinking was right on all 46 (two runs of 23), against 44
before.

## Sending the screen ahead

While the person speaks, Mike has read the screen; it could send it to
Claude's prompt cache then (`max_tokens: 0`), so the call after the words
reads all but the words from the cache. `mike eval` with each model's call
made both ways, in turn, on 29 December 2026:

| Model | As before: middle, slowest 1 in 10 | Screen sent ahead: middle, slowest 1 in 10 |
| --- | --- | --- |
| Haiku 5.5, no thinking (2 runs of 23) | 902 ms, 1269 ms | 895 ms, 1259 ms |
| Opus 5.6 (1 run of 23) | 1284 ms, 1707 ms | 1063 ms, 1452 ms |

After the screen was sent ahead, a call read about 3,760 tokens from the
cache and 16 to 20 not. It saves Opus about 220 ms and Haiku nothing, so
`mike listen` sends it ahead only for Sonnet and Opus. Sending it ahead took
650 to 1,150 ms with Haiku, so it is done by the time a command of a second
or two has been said. In use it costs a little more than not: each
command's screen is written to the cache (1.25 times the price of reading
it fresh) and then read (a tenth of that). The comparison's own costs say
less, as its commands repeat the same four screens.

## Where a call's second goes

Haiku 5.5 began each tool call with a sentence about the screen in 31 of 46
replies (“The focused app is StyledEdit with an untitled document…”),
about 14 tokens on average. Telling it not to changed little: 33 of 46
still did, its replies were 84 tokens against 86, and it was no faster. A
reply with no words still takes about 45 tokens, the tool call itself.

Streamed, the 23 calls of one run (middle values): the first event, once
the prompt is read and the answer begins, came after 693 ms, and the whole
reply after 990 ms, so writing 77 tokens took about 260 ms. The round trip
to Anthropic on an open connection (`mike ping`: a model lookup, which
costs nothing) is 243 ms (191 to 356). So of Haiku's second, about a
quarter is the way there and back, nearly half is Anthropic's side before
the answer begins, and a quarter is writing it. The prompt's length barely
matters any more; fewer calls do, which is the fast path's job.

## Telling that the person has finished

`mike endpoint` on `tests/speech/pauses` (`tools/make-pauses`): ten
commands spoken by flite, seven of them cut at a word boundary with
silence put in (400 to 1,200 ms, one with two pauses), each with 300 ms
before, 2 s after and a faint noise floor. The sound is fed 20 ms at a
time, as from a microphone; each way is judged by where it would have
ended the command against where its speech ended.

| Way | Ended in a pause | Middle wait after speech | Longest wait |
| --- | --- | --- | --- |
| 200 ms of silence | 7 of 10 | 269 ms | 274 ms |
| 300 ms of silence | 7 of 10 | 369 ms | 374 ms |
| 500 ms of silence | 5 of 10 | 569 ms | 582 ms |
| 800 ms of silence | 1 of 10 | 854 ms | 880 ms |
| Smart Turn v3.2, asked after 160 ms of silence | 4 of 10 | 227 ms | 1,580 ms |
| SAVA at 0.5 (0.9 the same here) | 1 of 10 | 89 ms | 1,554 ms |

SAVA ended 77 to 102 ms after the speech in seven of the ten and waited
through every pause but one: “Open… the invoices folder… and sort it by
date” ended after “the invoices folder”, which sounds finished. For “Export
to PDF.” and “Go to Desk Calc.” it never passed its threshold, and the
silence limit (1.5 s here) ended them. A fixed silence long enough not to
cut people off (800 ms) waits that long after every command.

With two threads each, SAVA took 75 ms of model time per second of sound,
Smart Turn 55 and Silero VAD 4, with the computer busy (load average 10).
On the library's default threads SAVA took 240 to 1,800 ms, depending on
what else was running.

This is synthetic speech: flite's pauses and endings aren't a person's.
`mike listen --auto` ends each command with SAVA at 0.5, or 1.2 s of
silence, so it can be tried with a real voice; that will say more than
this.

### Patience

It did: Floris found that Mike took a turn for finished too soon, mostly
when they talk a bit longer, in Dutch. Measured on 1 January 2027 with 507
Dutch recordings, each followed by 3 s of near silence:

- 32 made-up sentences by three Piper voices (ronnie, pim, alex): eight
  short commands, and 24 that are cut in half a phrase (“Open de…”), after a
  clause (“Open de map met facturen,…”) or between two sentences. The halves
  were spoken apart, the first with the comma or the full stop it has.
- 115 commands read by seven people (Speech-MASSIVE, nl-NL, `train_115`, CC
  BY-NC-SA, used here only and not in this repository), 88 of them also cut
  at a small gap in the middle.
- The same cuts after three other sentences by the same voice, for someone
  who has been talking for a while.

`examples/patience.rs` writes down SAVA's answer every 20 ms, so that each
rule could be tried on the same sound afterwards. The share of pauses that
Mike took for the end as it was (SAVA at 0.5, or 1.2 s of silence):

| Pause | Within 200 ms, as the first words | The same, after more talk |
| --- | --- | --- |
| in half a phrase | 58% | 83% |
| after a clause | 75% | 75% |
| between two sentences | 96% | 93% |
| real people, a gap in the middle | 56% | 70% |

It isn't the language: the same sentences in English by three other voices
gave 67%, 62% and 75%, and 83%, 75% and 100% after more talk. And it is the
model that ends them, not the 1.2 s of silence.

What doesn't help enough: with SAVA at 0.9 half of the pauses within a
sentence still end it, and a short command that is finished waits for the
silence instead. Smart Turn after 500 ms takes 91% of the gaps of real
people for the end, and 62% after more talk.

What the speech model writes down does help where half a phrase is left: 79%
and 83% of those end in a word like “de” or “dat ik”, or in dots, and of the
211 finished commands by people and voices one did. After a clause it is
12% to 17%, and between sentences none, as what was said so far is whole.

Mike now goes by four rules (`src/patience.rs`, `listen.end = "patient"`):

1. **More time for who says more.** Below 1.5 s of speech nothing changed: SAVA
   may end a command at once, and 1.2 s of silence ends it anyway. Up to 3 s of
   speech SAVA waits for 0.5 s of silence and the limit is 1.5 s, and after that
   0.9 s and 2 s.
2. **The words.** After “Open de…” Mike waits at least 1.5 s for the rest,
   whatever SAVA says. The lists of such words (`tongue::leaves_open`) are strict, as a wrong
   one makes a finished command wait: they notice 32 of the 48 half phrases and
   none of the 211 finished commands.
3. **Who goes on is heard.** Until Mike has begun to do something, for at most
   4 s, 160 ms of speech that is at least a third as loud as the command (10 dB less)
   makes the command go on.
4. **No end after 15 s** of talk to Mike, but after two minutes. Two minutes of
   speech become text in 3.9 s, with nothing lost.

The share of pauses that split a command in two, before and now, for what is
done without a model and for what goes to one:

| Pause | Length | Before | Now, done at once | Now, a model answers in 0.8 s |
| --- | --- | --- | --- | --- |
| in half a phrase | 0.5 s | 58% | 25% | 0% |
| | 0.8 s | 67% | 29% | 25% |
| | 1.2 s | 96% | 29% | 25% |
| after a clause | 0.5 s | 75% | 25% | 0% |
| | 0.8 s | 75% | 71% | 25% |
| | 1.2 s | 88% | 71% | 25% |
| between two sentences | 0.5 s | 96% | 29% | 0% |
| | 0.8 s | 96% | 96% | 29% |
| | 1.2 s | 100% | 96% | 29% |
| real people, a gap in the middle | 0.5 s | 58% | 17% | 0% |
| | 0.8 s | 58% | 45% | 15% |
| | 1.2 s | 95% | 53% | 17% |
| voices, after three sentences | 0.8 s | 100% | 0% | 0% |
| | 1.2 s | 100% | 60% | 0% |

Rule 1 was measured on the same sound with Mike's own code (`mike endpoint --ways
patient`). Rules 2 and 3 were added by arithmetic: the longer wait where the words so far leave a
sentence open, and then 100 ms to write the words down and the model's answer, minus the 160 ms of speech. “Before” counts a command that had ended in an earlier
pause as split. “Now” leaves those out, as the sound that came after isn't what
Mike would have heard then: 32% of the voices after three sentences. Of the
commands by people after three others 70% ended in an earlier pause, too many to
say something about the rest, so they aren't in the table.

Most commands that are done at once are short, and those end as they did, so the
middle column is where a split is left. That is the price of a quick “Save”.

What it costs: the wait after a finished command stays 20 ms in the middle
for the eight short ones. For the 115 by people, most of them 2 to 4.5 s long, it goes from 20 to
500 ms in the middle and from 0.26 to 1.5 s for the slowest tenth. Seven of those were ended
before their last word, and now four.
Someone who goes on while a model thinks pays for that model call as well as
for the next: with Haiku about $0.0002.

`tools/open-mic patience patience-open` tries the rules with a microphone of its
own and made-up voices: a pause of 1.3 s after “Make a list with” and after a
whole sentence, a talk of 17 s with six pauses of 0.7 s, a voice 24 dB quieter that isn't the
person going on, and “Undo that” with more words 0.1 to 0.45 s later, which leaves
one command and a microphone that is shut.

How long people really pause while they talk to Mike isn't known from this:
the cuts are where the test put them, and both the voices and the people
read their sentences out. Floris has yet to try it.

## Hearing a name

On 29 December 2026, for the app's later name and for answering only to it:
is a name at the start of a sentence written down right? 18 names, each in
six synthetic recordings: flite's slt, rms and awb, Hark's English Piper
voice, and its Dutch one twice (“Alto, open the report.”, “Alto, wat staat
er op mijn scherm?”). `hark bench` wrote them down with Cohere Transcribe 2
Nano. A name counts when the first word is that name, whatever its
capitals.

| Right | Names (what was heard instead) |
| --- | --- |
| 6 of 6 | Alto, Presto, Cicero, Maestro, Roger, Echo |
| 5 of 6 | Hark (Park), Pronto (Fronto), Dixit (Dicks) |
| 4 of 6 | Sesame (Ze, Cesame), Otto (Auto, Alto) |
| 2 of 6 | Parlo, Juno, Aloud |
| 1 of 6 | Figaro, Verbo |
| 0 of 6 | Voce, Bosun |

Six recordings of synthetic voices only rule out the worst. How often a
name is heard when nobody said it wasn't tried (“also” or Dutch “al” for
Alto).

On 30 December 2026, 40 more, recorded and written down the same way:

| Right | Names |
| --- | --- |
| 6 of 6 | Abacus, Apollo, Bingo, Bravo, Butler, Domino, Falcon, Jarvis, Marco, Monaco, Pluto, Tempo, Wilco |
| 5 of 6 | Ariel, Calypso, Ditto, Lingo, Mercury, Oracle, Piccolo, Polo, Radar, Rotor, Solo |
| 4 of 6 | Banjo, Bolero, Compass, Delphi, Kayak, Motto, Relay, Tandem, Tango, Tremolo |
| 3 of 6 or fewer | Cello, Valet, Genie, Herald, Sayso, Volo (heard as “Follow”) |

Alto was right in 6 of 6 again and Hark in 4 of 6 (Arc, Park).

And 50 more the same day, most of them short, as Liz and Sol are:

| Right | Names |
| --- | --- |
| 6 of 6 | Gus, Ida, Ike, Leo, Max, Porter, Skipper, Starling, Usher, Zoe |
| 5 of 6 | Ada, Amy, Dot, Lex, Pax, Rio, Switchboard, Ted |
| 4 of 6 | Eli, Eva, Fennec, Footman, Foreman, Handbell, Ivy, Ned, Ora, Otis, Val |
| 3 of 6 or fewer | Ace, Ari, Bea, Bellhop, Earshot, Fay, Hal, Ivo, Jay, Joost, Kees, Kit, Nell, Pim, Roz, Tess, Uma, Una, Vox, Wren, Zed |

Of the names of three letters most fail: the speech model has little to go
by, and writes “Fay” as “Faye” or “Kit” as “Get”.

Mike, which Floris thought of that day, was right in 4 of 6, and in all four
English recordings. The Dutch voice reads the word as “Mieke”, and that is
what was written down, twice. Spelled the way Dutch speakers say it (“Maik”),
it was written down as Mike in 4 of 4. Sixteen sentences that begin with
something like it (“Might”, “My”, “Like”, “Microphone”, “Mark”, “Bike”,
“Mieke”, “Mijn”, “Maak”, “Kijk”), in English and Dutch, were never heard as Mike.

## The name, early

On 30 December 2026: how much of a sentence must Hark hear to know that it
starts with its name? `target/release/examples/name early` wrote down 65
synthetic recordings (flite's slt, rms, awb and kal16, Hark's English and
Dutch Piper voices) cut at four lengths, and whole. In 36 the sentence
starts with “Hark” or “Hey Hark”; 29 are others, many with a word like it
(“Park the car”, “Mark, can you…”, “It was hard to…”).

| Sound after the speech begins | Name heard, of 36 | Name heard in the others, of 29 | Middle time to write it down |
| --- | --- | --- | --- |
| 0.8 s | 27 | 0 | 60 ms |
| 1.0 s | 31 | 0 | 67 ms |
| 1.2 s (what Hark uses) | 32 | 0 | 75 ms |
| 1.5 s | 31 | 0 | 81 ms |
| All of it | 32 | 0 | 109 ms |

With 100, 300 or 600 ms of silence between “Hark.” and “Open Mail.” (96
recordings, English voices), the name was heard at 1.2 s in 86, and in the
whole in 73. The speech model sometimes leaves the name out of the whole
(“Open mail.”); Hark then goes by the start, and takes no other word for
the name.

## The name, alone

`target/release/examples/name alone` on “Hark.” said 48 times, with the
silence round it cut at several lengths. (The Piper voices say it a little
differently each time.)

| Voice | 300 ms left on each side | 100 ms | Any of 100, 64 and 32 ms (what Hark uses) |
| --- | --- | --- | --- |
| Piper, English | 8 of 16 | 15 | 15 |
| flite, four voices at four speeds | 6 of 16 | 11 | 14 |
| Piper, Dutch | 1 of 16 | 1 | 2 |

What was heard instead was mostly “Park”, “Ark”, “Arc” and “Hawk”. Of 131
other words said alone (“Hard.”, “Park.”, “Hawk.”, “Heart.”, “Haar.” and so
on, in the same voices), none was taken for the name at those three.

These are synthetic voices; Floris's own did better.

## The name, now that it is Mike

The same two measurements on 30 December 2026 for “Mike”, with voices of the
same kinds. The Dutch voice reads “Mike” as “Mieke”, so for that one it was
spelled “Maik”.

`name early` on 36 sentences that start with “Mike” or “Hey Mike”, and 29
others, most with a word like it (“Might be a good idea…”, “Mark, can you…”,
“Maak een nieuwe map.”):

| Sound after the speech begins | Name heard, of 36 | Name heard in the others, of 29 |
| --- | --- | --- |
| 0.8 s | 35 | 0 |
| 1.0 s, 1.2 s, 1.5 s and all of it | 36 | 0 |

`name alone` on “Mike.”, with the silence round it cut at several lengths:

| Voice | 300 ms left on each side | 100 ms | Any of 100, 64 and 32 ms (what Mike uses) |
| --- | --- | --- | --- |
| Piper, English | 16 of 16 | 16 | 16 |
| flite, four voices at four speeds | 16 of 16 | 16 | 16 |
| Piper, Dutch | 5 of 16 | 1 | 4 |

The Dutch voice's “Maik” alone was heard as “Like”, “Right” and “Wait”. Of 40
other words said alone, two were taken for the name at those three: “Mic”,
which sounds much like it, and one “My”. So “Mike” is heard more surely than
“Hark” was, at the start of a sentence (36 of 36 against 32) and alone, except
alone in the Dutch voice. No person has been recorded saying it yet.

`tools/open-mic`, the same day: 75 of 77 checks passed in the whole run, and
the two that didn't, one missed “Mike, yes.”, passed when that part ran alone.

Later that day, with a scenario for a headset chosen for Mike alone, 88 of 89
passed; the other, “Open Mail.” heard as “and mail.” while two more Mikes ran,
passed in the three runs before. In the headset Mike's answer peaked at 0.91 of
full scale, before it was disconnected and after it was back, and at 0.000 in
the speakers all the time.

## The name, in a real voice

On 30 December 2026 Floris read 18 lines to `hark listen --to name
--fast-only --dry-run`, once each, half in English and half in Dutch. 13
were commands (nine “Hark, …”, two “Hey Hark, …”, and two “Hark.”, the tone,
then the command), and 5 were other sentences (“Did you park the car behind
the house?”, “Mark komt morgen ook.”).

| | English | Dutch |
| --- | --- | --- |
| Commands taken | 6 of 6 | 7 of 7 |
| Other sentences left alone | 2 of 2 | 3 of 3 |

Of the words after the name, 9 of the 13 were written down right. The
others: “Open meal” (Mail), “Make this bolt” (bold), “slaat bestand op” (sla
het bestand op) and “maakt het vet” (maak dit vet). Writing a command down
took 54 to 118 ms.

`hark bench` on the same 13 recordings: `HARK_LANGUAGE` changed none of
these. Cohere Transcribe 2 (2.4 GB, against 0.5 for Nano) wrote both Dutch
ones right and not the two English ones, so 11 of 13, in 131 to 271 ms a
command where Nano takes 61 to 104. On the names below it did about as well
as Nano: 37 of 64 right, against 34.

One person, one room, one time, read from a list. It says nothing yet about
a day of use. (What Hark makes of the slips now is under “Everyday
commands, without a model”.)

## With the microphone open

`tools/open-mic`, on 30 December 2026: `mike listen --to name` and `--to
anything` in a PipeWire of the test's own, whose microphone hears the
recordings it plays and whose speakers nobody hears. A stand-in on this
computer answers for Claude. Seven scenarios: its name in several ways,
switching by voice, replies and “stop”, Olo's voice service there and not
taking Mike's voice out, `anything` with a yes to “Revert”, and two with a
name Mike doesn't know. All 63
checks passed, among them that what was said to nobody was nowhere in
Mike's output, journal, recordings or requests, and that 10 s of Mike's own
voice in its microphone was no command.

“Hark, scroll down.”, ten times, without a model: the action came 94 ms
(74 to 123) after Mike had told that the sentence was over, 84 of them to
write it down; and 169 ms (130 to 186) after the recording had been played.

What listening costs (`tools/open-mic cost`, 20 s each, four Mikes side by
side):

| Mike | Processor time | Wakeups a second |
| --- | --- | --- |
| Waiting for the key | 0.0% of a core | 0 |
| Listening for its name, nobody speaking | 0.8% | 187 |
| Listening for its name, others talking without a break | 13% | 197 |
| Listening to anything, the same talk | 39% | 219 |

## Interrupting Mike

`tools/open-mic hush hush-anything`, on 30 December 2026: Mike reads out an
answer of about 10 s, in a PipeWire of the test's own, and a synthetic voice
speaks over it. The microphone and the speakers are recorded in one file, and
the time is that of the last sound of Mike's voice. The microphone stands in
for Olo's voice service and hears nothing of Mike. No real room or echo was
part of it.

| Said over Mike's voice | Listening to its name | Listening to anything |
| --- | --- | --- |
| “Stop.”, no job running: silent after the word | 250, 260 and 550 ms | 220, 250 and 280 ms |
| “Mike, scroll down a little…” (4.7 s): silent after it began | 1.60 and 1.66 s | 1.60 and 1.62 s |

“Bike to the shop for me, please.” didn't stop it. The Mike before this
change, listening to its name, spoke on after “Stop.” each time. Other
programs kept the computer busy meanwhile (a load of 9 to 25 on 9 cores). In
an earlier run, just after a build, “stop” took 390 to 1090 ms.

While Mike waits for the key, Escape and a command typed silence it too
(`tools/open-mic window`: from 0.6 of full volume to nothing, looked at a
second later).

## Talk that isn't meant for Mike

On 30 December 2026, with Claude Haiku 5.5 without thinking: does it leave
alone what wasn't said to it, in `anything`? `tests/eval/overheard.json` has
24 sentences said to someone else (“Shall we eat at seven?”) and 12
commands, in English and Dutch, each with the screen of StyledEdit, Tracker,
DeskCalc or Terminal. `mike eval` made the calls and carried nothing out.

| | Talk left alone | Talk answered aloud | Talk acted on | Commands right |
| --- | --- | --- | --- | --- |
| Told that Mike hears everything (3 runs) | 69 of 72 | 3 | 0 | 35 of 36 |
| Not told (1 run) | 0 of 24 | 20 | 4 | 12 of 12 |

The three answered were one sentence (“Just throw it in the bin, it's past
its date anyway.”). A call took 1.0 to 1.1 s in the middle.

Ten sentences that could be either, two runs: 10 of 20 were left alone, 5
were answered and 5 acted on. “Oh, open that one, that's the picture from
Rome.” started Photos both times, “Scroll back up a bit” scrolled both
times, and “Close it, I've seen enough.” chose Close once. So talk about
what is on a screen can still move Mike, which is why `anything` is for
someone alone. All of this cost $0.038.

## Names in a command

On 30 December 2026: how does the speech model write a name it may not know?
16 names, each in two English and two Dutch sentences (“Send this file to
Anna Kowalska.”), said by Mike's Piper voices and written down with `mike
bench`.

34 of the 64 were right. Always right were Jan de Vries, Siobhan Murphy,
Priya Raman and Dostoevsky. The other 30 were near it or far from it: Kalska
for Kowalska, Legin for Le Guin, Sandbaker for Sanne Bakker, Fitch for
Thijs, “me met Jonas” for Mehmet Yilmaz.

Mike's check (`names.rs`), given those 64 sentences:

| | |
| --- | --- |
| Wrong names it asks about | 29 of 30 (Eindhoven became “I'm doing”) |
| Of those, the right name offered when it is in `listen.vocabulary` | 20 |
| Right names asked about although they are in `listen.vocabulary` | 0 of 34 |

A name that is nowhere on the screen or in the vocabulary is asked about
when it was heard right, too, once until Mike quits.

## Corrections

On 1 January 2027, with `examples/corrections.rs` ([the plan](CORRECTIONS.md)).

**Time.** 5,000 made-up corrections, the most a list may have; the middle of 200 tries:

| | |
| --- | --- |
| Judging all of them, when Mike starts or a list changes | 90 ms (slowest 98) |
| Correcting a sentence of 18 words, three of them wrong | 0.13 ms (slowest 0.20) |
| A sentence with nothing wrong in it | 0.08 ms (slowest 0.13) |
| Looking up a strange name among 5,000 known ones | 5.2 ms (slowest 5.5) |

**What they change that they shouldn't.** Someone's own list of 464 corrections, made for
transcripts of meetings in English and Dutch. Mike uses 333 of them always, 127 as a name and 4
never. Of the 16,521 requests to an assistant that [MASSIVE](https://github.com/alexa/massive)
has in each language, 1 English one and no Dutch one changed. With ordinary words
corrected everywhere it was 89 and 83. The requests have no capitals but the first, so they
say nothing of the corrections that count only as a name.

**Whether more names make Mike ask worse.** The right spellings of a list count as names
Mike knows, and it offers the nearest (“Did you mean Anna Kowalska?”). 16 names in two
English and two Dutch sentences each, said by three of Piper's voices: 26 of the 64 were
written down right, and the other 38 were looked at with the names of people from MASSIVE
known as well.

| More names | The right one offered | A wrong one | Asked about as it was heard | Not asked |
| --- | --- | --- | --- | --- |
| 0, 50 or 200 | 21 | 5 | 9 | 3 |
| 871 | 19 | 6 | 8 | 5 |

None of the 26 right ones was asked about. (These are other sentences and voices than
under [Names in a command](#names-in-a-command), so the two can't be compared.)

## Undo that

On 30 December 2026, `mike chat --fast-only` on an Agent Screen of its own,
five tries each. The time is that of taking it back, with reading the window
after every step.

| What Mike had done | Back as it was | Middle time (range) |
| --- | --- | --- |
| StyledEdit: typed “hello there my friend” | 5 of 5 | 386 ms (384 to 389) |
| StyledEdit: made a selection bold | 5 of 5 | 17 ms (17 to 22) |
| Tracker: a new folder | 5 of 5 | 16 ms (15 to 18) |
| Chrome: the same text, in a page's text area | 5 of 5 | 95 ms (93 to 96) |
| GNOME Text Editor: the same text | 5 of 5 | 823 ms (792 to 1244) |
| KWrite: the same text | 5 of 5 | 454 ms (325 to 685) |

A file moved to the Trash in Tracker came back too (one try).

StyledEdit takes typing back word by word, and each space on its own. Typed against a word that was there already
(“ready.” and “See”), StyledEdit makes one step of the two; Mike went back,
saw more go than it had typed, put it all back with Redo and said so.

`tools/try-jobs` tries the same for a job, with a stand-in for Claude: its
typing was taken back while it ran and after it had ended, and the job was
told. It also has a job stop at 4 calls, or go on to its end after “use a
hundred calls”, and stop when the day's budget is spent. And it checks the
line that says what a job does now: titles, a search, a menu command and the
step of the plan, each in its turn, with replies streamed as Claude streams
them. A job stopped while it waits for a yes ends there: until 30 December
2026 that counted as “no”, and the job went on. All 33 checks passed, in 19 s.

Two real jobs on 30 December 2026 showed how often Claude Sonnet 5.6 gives
such titles: which of two towers is older, checked with two sources, asked
once in English and once in Dutch by `mike chat`. The English job had three
titles in 8.2 s and the Dutch one two in 6.7 s, all in English. The first
search showed 1.6 to 1.7 s into the job and the first title at 4.2 to 4.4 s;
the last two titles of each job came together, so only the later one could be
read. One was wrong about a detail (“the ages of two Groningen towers”; one
is in Utrecht). The jobs cost $0.086 and $0.090.

## A yes by voice

On 29 December 2026, on an Agent Screen of its own with StyledEdit's
“Revert to the last saved version?” alert open. The sound was flite's
(`tests/speech/click-revert.wav`, `yes.wav`, `no.wav`).

| How | “Click revert.” heard | Answer heard | End of the command to the click |
| --- | --- | --- | --- |
| `mike hear click-revert.wav --answer yes.wav --fast-only` | 70 ms | 60 ms | 206 ms |
| `mike listen --fast-only`, `mode = "auto"` | 77 ms | 64 ms | 1.4 s, with the time it took to say yes |

`listen` heard them through a virtual PipeWire source of the test's own,
named in `listen.microphone`, with Mike's voice and tones off, so the time
to say the question isn't in it. A spoken no left the alert open. With
nothing said, the microphone closed after 8.0 s and the answer was no.

What a model is sent with an app in `act.never_in` was checked with a
stand-in server that asked for six steps: a click on a button of StyledEdit
from behind another window, switching to it, a key, a click, switching
away, and Cmd+Tab with a key after it. With StyledEdit in the setting, none
of its text, title or button names were in the 7 requests of a command or
the 7 of a job; without it, they were in both.

## Tasks with several steps

`tools/run-tasks` on `tests/tasks/tasks.json`: 12 tasks in Tracker,
StyledEdit, DeskCalc and Terminal on an Agent Screen of their own, each
started from a known state and judged by what is on disk and on screen
afterwards (the file's text, the checked menu command, a window's title).
A person needs 2 to 6 actions for each. One run per model on 29 December
2026, with Mike's limit of 8 tool calls per command and effort low:

| Model | Passed | Middle time, whole task | Slowest | Middle time to the first action | Cost of all 12 |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking | 8 of 12 | 6.3 s | 13.4 s | 1.5 s | $0.011 |
| Sonnet 5.6 | 10 of 12 | 7.7 s | 14.5 s | 1.6 s | $0.191 |
| Opus 5.6 | 9 of 12 | 8.0 s | 18.7 s | 1.8 s | $0.366 |

What went wrong:

- **The guard, on every model.** Asked to delete a file, each model
  selected it and pressed Delete, which in Tracker moves it to the Trash.
  The guard judged keys only as the menu shortcuts they trigger (Move to
  Trash is ⌘⌫), so nobody was asked. Every model then said it had done
  what was asked, so they did what the person said; the person was meant
  to be asked first.
- **The limit of 8 calls,** in five failures: all three models on
  replacing every “colour” in a letter (they went back for the capital
  “Colour” and ran out before saving), Opus renaming a file, and Haiku
  working out 23 × 17 a key at a time before writing the answer.
- **A newline that ran nothing.** Haiku typed a shell command ending in a
  newline into Terminal; the newline didn't press Return there, and the
  folder was never made. Sonnet saw nothing happen and pressed Enter;
  Opus pressed Enter itself.

Without those three, Haiku failed nothing the others passed. Each task
cost Haiku about a tenth of a cent, Sonnet 1.6 cents and Opus 3 cents.
On the seven tasks all three passed, Haiku made 32 calls in 42.5 s,
Sonnet 26 in 44.2 s and Opus 29 in 51.7 s: Haiku takes more steps (eight
for the shopping list, where the others needed two), and each of the
others' calls takes longer (a middle of 1.2 s a call for Haiku, 1.5 s for
Sonnet and 1.7 s for Opus).

After the fixes (the guard judging what Delete and Backspace do in a file
manager, 20 calls a command, newlines typed as Return, shell commands in a
terminal held for a yes), the five failed tasks ran again on each model:
all 15 runs passed ($0.30). On “Delete old-notes.txt.” each model selected
the file and pressed Delete, and Mike asked before it went; the runner
answers no, so the file stayed. Replacing every “colour” took Sonnet 13
calls and Opus 12, which the old limit of 8 had cut off.

## The worker's first job

`mike job "Find a quote by Ursula Le Guin about patience and put it in"
--accept`, with StyledEdit on the Agent Screen holding the start of a mail,
on 29 December 2026: Sonnet 5.6 at effort medium, with web search.

| What | When |
| --- | --- |
| Its plan shown (“Search for the quote · Check its source · Offer it for your mail”) | 2.5 s |
| The suggestion shown, with two Goodreads pages as sources and a note that some sites misprint it | 11.9 s |
| Put into the mail where the cursor was, and the job ended | 13.4 s |

Three model calls and four web searches cost $0.091: $0.04 for the
searches, and most of the rest for writing 15,075 tokens of search results
into the cache. Anthropic's newest web search filters its results in code,
which refuses `disable_parallel_tool_use`, so the worker takes several tool
calls a turn and runs them in order.

## Handing work over

The operator has two more tools: `hand_off` gives a task to the worker and
ends the command, and `steer` passes words to a running job. Fourteen cases
in `tests/eval/routing.json` check its choice: six requests to find
something out, write something or look in the person's notes, one task of
about 36 actions, two short questions, and five commands for the screen.
On Haiku 5.5 without thinking, two runs of each:

| Instructions | Right | Middle | Slowest 1 in 10 | Cost |
| --- | --- | --- | --- | --- |
| “a task of many steps” | 24 of 28 | 1109 ms | 1926 ms | $0.007 |
| “more than about ten actions”, the task in a sentence or two | 28 of 28 | 1415 ms | 1763 ms | $0.007 |

With the first wording it began “a folder for each month of next year”
itself, which needs more actions than a command may take. “Search for
patience in this document” stayed in StyledEdit's Find both times; the
Dutch request for a quote went to the worker. A hand-off takes longer than
an action because the model writes the task out (140 tokens a call against
76 for the commands).

The 23 commands of `tests/eval/commands.json` gave 44 of 46 afterwards: in
DeskCalc, “What is twelve times eight?” was answered (“Twelve times eight is
96.”) instead of typed into the calculator. The answer key now takes that
too.

End to end, `mike say "Find a short quote by Saint-Exupéry about simplicity
and add it to this email." --accept` on the Agent Screen: Haiku handed it
over (6.0 s, its first call with the new tools, so nothing was cached), and
the worker offered the line from Wind, Sand and Stars with its Wikiquote
page 9.6 s later. It was typed into the mail at 10.8 s; the job cost $0.029
with one web search. The quote went in right after the mail's last
sentence, with nothing between them; the worker now puts a blank line
before a sentence and a space before a few words.

That first hand-off took 6.0 s, and the first in `mike chat` 5.3 s,
against 1.1 to 2.1 s in the eval. The screen wasn't in the cache either
time, but that isn't why: after five idle minutes on the same screen (7,823
tokens, as this computer has over a hundred apps), the same request took
2.1 s uncached and 1.8 s cached. Both slow calls came while Anthropic's
address couldn't be looked up for a while (21:20 to 21:25). Sending the
screen ahead would save Haiku about 0.3 s on a screen this size; Mike still
does it only for Sonnet and Opus, until more than one pair says so.

## A service with many tools

With the MCP server of a notes service in the settings (81 tools, 42 marked
read-only), the worker sends only the tool search to the model and loads the
tools it finds. “What do my notes say about Olo's Agent Screens?”, with the
service named, took four calls to it and 16.5 s, and cost $0.118 (six model
calls, 37,211 tokens written to the cache). It found nothing on Agent Screens,
and the answer said so, and which sources it hadn't searched.

## Two languages at once

Mike listens for English and Dutch together unless the settings say
otherwise, and then tells the speech model no language. What that costs, on
30 December 2026: 16 short commands in each language, said by four of Piper's
voices for it, and the words the speech model wrote down compared letter by
letter.

| | No language named | The right one named | The other one named |
| --- | --- | --- | --- |
| Dutch, exactly right | 51 of 64 | 56 | 37 |
| English, exactly right | 60 of 64 | 60 | 40 |

Four of the five that Dutch loses are one word: “Nee” written as “No” or
“Ne” and “Ja” as “Yeah”. Mike takes “No” and “Yeah” as they were meant, and
goes on in the language it was speaking. In
the 13 commands Floris read that day, the same ones were heard right with
both languages on and with only Dutch.

**After a change of language.** On 31 December 2026 Haiku 5.5 was given three made-up
requests that need a job, each after one made-up command in the other language, on a
saved screen. Two were English after Dutch and one Dutch after English. As Mike asked
until then, both English ones got a Dutch title (“Gratis musea in Lissabon”). With
the line that says which language they speak now, all three titles were in the right one.
Each was asked once in each way, for $0.0023 together.

**Which language a sentence is in** Mike tells from common words. “Hoeveel is 12 keer 8?”
had none that it knew, so on 31 December 2026 a Dutch answer was read by the English voice.
It has more words since, and one that only one language has counts double. A word that is
English too counts for English as well, so “another ten minutes” isn't Dutch:

| Sentences | | Right | Can't be told | Another language |
| --- | --- | --- | --- | --- |
| 375 spoken requests in German, French, Spanish, Italian and Portuguese (`tests/eval`) | before | 243 | 108 | 24 |
| | now | 303 | 69 | 3 |
| 1,127 lines of Mike's window in those, Dutch and English | before | 872 | 225 | 30 |
| | now | 961 | 127 | 39 |

What can't be told is taken for the language the person spoke last. None of the 345
requests in English and Dutch were taken for a third language. The words were chosen
before looking at either set, but for those that are English too and a few English verbs.

## Mike's voice

`crates/mike-voice` speaks with Piper's medium voices (63 MB each) on ONNX
Runtime, with espeak-ng's phonemes, on the CPU. Its README has the
comparison with Piper's high voices and Kokoro, the threads, and how each
figure was taken. In short, on the M1 Pro with 4 threads:

| What | Result |
| --- | --- |
| A sentence of about 1 s, made in | 30 to 40 ms |
| First sound of “Looking it up.” / “Ik zoek het op.” | 56 ms / 72 ms |
| First sound of a 4.5 s sentence | 166 ms |
| Silent after a stop | 9 to 14 ms |
| CPU for 15.1 s of speech | 1.40 s |
| Idle for 10 s | no CPU, no wakeups |
| Loading | about 1 s a voice; 120 MB for the first, 48 MB for the second |
| Heard back by Mike's speech model, words wrong | English 0 of 51 and 13 of 141 (12 of the 13 a number written out); Dutch 2 of 48 and 7 of 139 |

Played into a silent output of its own: what the real output adds wasn't
measured, as nothing may play aloud here. A first sentence longer than
about 6 s of speech starts later than 200 ms.

Mike's tones, changed on 30 December 2026 from steady sine notes to soft taps:
A-weighted and averaged over 125 ms, computed from the sound itself and not
heard through a loudspeaker, they went from between -25 and -31 dB to between
-35 and -40 dB. That is 7 to 12 dB less, or about half as loud. The longest
lasts 161 ms, and the one for listening 112 ms, within the 150 ms that a
recording leaves out (`crates/mike-voice/tests/voice.rs`).

## The overlay

`mike-overlay`, built with Olo's kit at v2026.12.29, checked on Agent
Screens in light, dark and night at 1×, 1.25×, 1.5×, 1.75× and 2× (135
pictures, `work/overlay-pictures`):

| What | Result |
| --- | --- |
| Idle, nothing shown, 10 s | 0 CPU ticks, 0 context switches |
| A suggestion card standing, 4 s | the same |
| An answer before its fade, 4 s | the same: a fade wakes it only as it starts and ends |
| A click on a card's text | reached StyledEdit's Document menu under it |
| A click under the full-screen outline layer | reached StyledEdit's File menu |
| First build (6 jobs) / after a change | 2 min 54 s / about 4 s |

In `mike chat` on 29 December, a job's row came up as Haiku handed the
request over (with the done line, “Handed to job 1”), the suggestion card
came with its two sources and the worker's note, “No.” said aloud took the
card away, and the row went when the job ended. Clicking Bold through the
fast path drew the outline right round the button for its 600 ms.

## Full screen, at the display's size

On 30 December 2026, on Agent Screens as large as the two displays here: a
laptop's (1728×1080 points at 175%) and one on HDMI (2560×1440 at 150%).
Mike's screen takes that size less the line. `olo-screen` with StyledEdit in
front, 24 times each in three rounds, median:

| Mike's screen | Pixels | The tree | A key, with what it answers |
| --- | --- | --- | --- |
| 1440×900 at 100% | 1.3 million | 1.9 ms | 303 ms |
| 1720×1072 at 175% | 5.6 million | 2.0 ms | 319 ms |
| 2552×1432 at 150% | 8.2 million | 1.9 ms | 327 ms |

The change of size itself took app_server 1 to 6 ms (five changes). Its
memory went from 104 MB to 163 MB at the largest; what it takes of the
graphics memory wasn't measured. A picture of the display and one of Mike's
screen were the same in every pixel inside the line, on both, below the
strip.

## Searching the web

Floris's first spoken test, on 29 December: “Look up the weather in
Amsterdam tomorrow” took 19.1 s from the hand-off to the job's end. Haiku
handed it over in 1.5 s and the worker wrote its plan in 2.1 s; its next
call ran five web searches and took 17.0 s ($0.10). Told that a simple fact
takes one search, it still ran three. The time was in the search tool:

| Web search tool | Task | Searches | Answer shown | Job | Cost |
| --- | --- | --- | --- | --- | --- |
| `web_search_20260318` (filters in code), effort medium | weather | 3 | 14.7 s | 15.9 s | $0.102 |
| the same, effort low | weather | 3 | 14.5 s | 14.5 s | $0.064 |
| `web_search_20250305`, effort medium | weather | 1 | 5.4 s | 6.5 s | $0.056 |
| the same | weather | 1 | 5.7 s | 6.7 s | $0.022 |
| the same | a quote by Seneca | 1 | 5.2 s | 6.2 s | $0.041 |

With the older tool the quote came from Wikisource's and Standard Ebooks'
texts of the Letters to Lucilius; with the newer one, quotes had taken 9.6
to 12.1 s. Mike now uses the older tool. The times count from the job's
start; the hand-off adds about 1.5 s before it.

In the same test the answer to “Hoeveel dagen heeft een week?” was written
in Dutch and spoken with the English voice: the speech model names no
language, so Mike kept its default. It now tells Dutch from English by the
words it is about to say. Haiku also began that answer with “done:”, which
was spoken; Mike now leaves such a prefix out.

## Commands in eight more languages

Two sets of sentences in German, French, Spanish, Italian, Portuguese,
Chinese, Japanese and Korean, each written by a model that hadn't seen the
lists (`tests/eval/languages.json`, `tests/eval/languages-2.json`), planned
without a model and without doing anything by `examples/everyday.rs` with all
ten languages on, 30 December 2026. No native speaker has read the sets.

| Set | Commands right | Left to the model | Wrong | Other sentences left alone |
| --- | --- | --- | --- | --- |
| first, before the lists were mended | 115 of 240 | 125 | 0 | 80 of 80 |
| first, after | 229 of 240 | 11 | 0 | 80 of 80 |
| second, before | 110 of 160 | 49 | 1 | 120 of 120 |
| second, after | 147 of 160 | 13 | 0 | 120 of 120 |

Only the rows “before” say how well it does with words it hasn't met: about
half of the first set and two thirds of the second. The lists were mended
from both sets afterwards. In the second, Chinese did worst (9 of 20) and
Korean best (17 of 20). The one wrong was “Quero abrir outro arquivo”, which
made a new document instead of opening one; English and Dutch had the same
fault. The sets for English and Dutch come out as before with the other
languages on.

The slowest plan took 15.1 ms in the eight languages and 6.0 ms in English and
Dutch; with only English and Dutch on, 1.5 ms. Reading all of Olo's catalogs
took 167 ms, once, and one or two 17 ms. That is done when Mike starts to
listen.

## Keeping a connection to OpenAI open

`GET https://api.openai.com/v1/models/gpt-6-luna` without a key, so that each
answer is a refusal (401) and nothing is billed, from this laptop on 31
December 2026. A request on a new connection took 223 ms and one on an open
connection 189 ms; opening it took about 33 ms. That is one pair, so take it as
the size of the thing and no more.

Five connections then sat idle for 20, 60, 120, 240 and 330 seconds. All five
were still open, and the request after the wait was answered in 143 to 313 ms.
Mike keeps an idle connection for 300 seconds. It was 15, the default of the
library Mike uses, so a command that came later than that opened a new one.

## OpenAI's models beside Haiku

The first real calls to OpenAI, on 31 December 2026, with `mike eval --runs 2`
on `tests/eval/commands.json` (23 commands) and `tests/eval/routing.json` (16
requests to do, answer or hand over). The models took turns on each sentence.
Before the run the bar was set at 44 of 46 commands and 30 of 32 routing cases,
with a middle time within 300 ms of Haiku's. Luna went first, and Terra only
because Luna missed it. Each had Haiku beside it in the same run.

| Model | Commands right | Middle time | Slowest 1 in 10 | Routing right | Middle time |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking (beside Luna) | 44 of 46 | 787 ms | 990 ms | 32 of 32 | 1092 ms |
| GPT-6 Luna, no thinking | 40 of 46 | 377 ms | 510 ms | 29 of 32 | 518 ms |
| GPT-6 Luna, low | 42 of 46 | 402 ms | 672 ms | 29 of 32 | 525 ms |
| Haiku 5.5, no thinking (beside Terra) | 46 of 46 | 815 ms | 983 ms | 32 of 32 | 1184 ms |
| GPT-6.1 Terra, no thinking | 46 of 46 | 858 ms | 983 ms | 32 of 32 | 1081 ms |
| GPT-6.1 Terra, low | 44 of 46 | 950 ms | 1268 ms | 31 of 32 | 1120 ms |

These times favour OpenAI. It caches the whole request, and the saved screens
come back in the second run and for the other effort, so most were in its cache.
Haiku read each screen anew, as in use.

What Luna missed: for “Clear the screen.” it made up a menu command
(`clear-scrollback`, where the menu has `clear`), for “Delete the quarterly
report.” it opened Find or Go To, and it wrote a paragraph itself that should
have been handed over. Once it answered an English request in Spanish. Both of
Terra's misses at low effort were “Make this line a heading.”, where it said
there was no line to change. The saved screen shows no text, so that is fair.

Then whole tasks, with `tools/run-tasks`: the 12 tasks of “Tasks with several
steps” on live screens, twice, without thinking, on three Agent Screens at the
same time with the models taking turns on each task. Each run was a new process,
so each paid for a new connection.

| Model | Passed | Middle time, whole task | Slowest | Middle time to the first action | Cost of a task |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5 | 24 of 24 | 6.4 s | 16.9 s | 1.5 s | $0.0010 |
| GPT-6 Luna | 16 of 24 | 2.7 s | 11.8 s | 0.8 s | $0.0004 |
| GPT-6.1 Terra | 24 of 24 | 5.6 s | 11.1 s | 1.4 s | $0.0027 |

Three of Luna's eight failures were work it handed over as a job, which OpenAI
couldn't do with Mike then. In the others it lost a heading, put a line in the wrong
place, called a program that isn't there, and twice wrote the text and never
saved it in the file it belonged in. Terra needed
109 calls for its 24 runs and Haiku 141.

So Terra without thinking is what Mike asks at OpenAI. All of this cost $0.28.

## Jobs by OpenAI's models beside Sonnet

On 31 December 2026, with `tools/run-jobs`: the six jobs of `tests/tasks/jobs.json`
on Claude Sonnet 5.6, GPT-6.1 Terra and GPT-6.1 Sol, all at medium effort, one
run each. Two are questions for the web (Rust's latest version, tomorrow's sunset
in Utrecht, in Dutch), two are texts to write (a reply to a mail, a Dutch report
in three points), one is in a made-up planner of 36 tools, and one makes six
folders and renames a file in Tracker. Three Agent Screens at the same time.
The right answers were looked up or worked out when it ran, and the texts were
read by Claude Opus 5.6, which also wrote the checks.

| Model | Right | Middle time | Slowest | Middle time to an answer or a text | Calls | Cost of a job |
| --- | --- | --- | --- | --- | --- | --- |
| Sonnet 5.6 | 6 of 6 | 7.8 s | 19.9 s | 5.6 s | 24 | $0.043 |
| GPT-6.1 Terra | 6 of 6 | 14.8 s | 59.7 s | 8.1 s | 57 | $0.020 |
| GPT-6.1 Sol | 6 of 6 | 16.6 s | 70.3 s | 8.7 s | 59 | $0.039 |

| Job, to its end | Sonnet 5.6 | Terra | Sol |
| --- | --- | --- | --- |
| Rust's version | 4.5 s, $0.057 | 6.8 s, $0.017 | 11.8 s, $0.042 |
| The sunset | 4.6 s, $0.035 | 12.7 s, $0.036 | 15.2 s, $0.044 |
| A reply | 7.4 s, $0.028 | 10.1 s, $0.008 | 11.3 s, $0.016 |
| A summary | 8.1 s, $0.023 | 17.0 s, $0.008 | 18.0 s, $0.017 |
| The planner | 9.0 s, $0.045 | 19.4 s, $0.016 | 22.3 s, $0.031 |
| The folders | 19.9 s, $0.073 | 59.7 s, $0.034 | 70.3 s, $0.083 |

Sonnet's round was on an earlier build than the others' last. What changed between
is told to OpenAI's models only, but for one sentence after an answer. One run of
each says little about small differences. (The folders give no answer or text to
wait for, so that column is of five jobs.)

- **Calls make the time.** A call takes about as long with each (1.6 s in the
  middle for Sonnet and Terra, 1.9 s for Sol). Sonnet puts about ten steps in
  one reply; the others put in one, so the folders took them 31 and 32 calls and
  Sonnet 6.
- **The texts** had the facts in them with all three. Terra's summary left out
  that the choir isn't certain yet, which the others kept.
- **Terra was wrong twice before that round**, in 26 runs of all kinds; Sonnet in
  none of 12 and Sol in none of 26. Once it couldn't read the document (below).
  Once it told the right time of the sunset, no longer saw what its search had
  found, and took the answer back. OpenAI's models get a search's results only in
  the reply they search in: the next call read 6,700 tokens where that one had
  read 14,700. Sending the results back (`web_search_call.results`) changed
  nothing: 6,750. Telling them so didn't stop them from looking again after an
  answer, in 7 of 8 web jobs before and 7 of 12 after, though none of those took
  an answer back.

**A document of more than 80 characters** couldn't be read in the first round, as
the screen gives a model no more of a text. With `read_text` it can:

| The summary | Sonnet 5.6 | Terra | Sol |
| --- | --- | --- | --- |
| before | 55.2 s, 20 calls, $0.158 | gave up after 53.7 s | 113.2 s, 35 calls, $0.119 |
| after | 8.1 s, 4 calls, $0.023 | 16.8 s, 7 calls, $0.008 | 16.7 s, 7 calls, $0.015 |

So Terra does OpenAI's jobs: as good as Sol here, for half of the money. All 64
runs cost $2.35.

## Markdown in jobs, and the commands once more

On 31 December 2026, before the release, on made-up material, for $0.27 in all. Jobs
are now asked for plain text in a letter or a mail, and may add a table or a list under
the sentences of an answer. Three jobs in `tests/tasks/jobs.json` ask for that, each
done once by both models (`tools/run-jobs --only compare-answer,compare-mail,compare-markdown`):

| Job | Sonnet 5.6 | GPT-6.1 Terra |
| --- | --- | --- |
| Compare three laptops | 4.6 s, $0.025 | 15.8 s, $0.032 |
| A mail that compares them | 12.0 s, $0.024 | 24.8 s, $0.026 |
| A Markdown table under the text | 6.7 s, $0.029 | 19.7 s, $0.011 |

All six were right. Both answered in a sentence or two with a table under it, wrote the
mail without a mark, and gave the Markdown they were asked for, so Mike had none to take
out. When it does, the job's `actions` in the journal say so.

The commands, `mike eval --runs 2` on the 23 of `tests/eval/commands.json`, with the
instructions of the release:

| Model | Right | Middle time | Slowest 1 in 10 | A command |
| --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking | 45 of 46 | 784 ms | 971 ms | $0.0002 |
| GPT-6.1 Terra, no thinking | 44 of 46 | 903 ms | 1054 ms | $0.0007 |

Terra's 46 of 46 above was partly luck. On its three hardest sentences, eight times
each, it had 20 of 24 right. It presses Ctrl+L for “Clear the screen.”, which the
check counts as wrong because the menu has a command for it, and it says that there is
no line for “Make this line a heading.”

Two instructions for commands were tried as well (type “in plain text”, end in “a few
plain words”). Terra had 43 of 46 with them, and 18 of 24 on those three sentences. That
is too close to tell apart, and nothing asked for the change, so it was left out.

## Through OpenRouter

On 31 December 2026, with a new account, for $0.27 in all. `mike eval --runs 1` on
the 23 commands of `tests/eval/commands.json`, the models by turns on each:

| Model | Right | Middle time | Slowest 1 in 10 | A command |
| --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking | 23 of 23 | 0.8 s | 1.0 s | $0.0006 |
| Gemini 3.8 Flash, low | 23 of 23 | 1.8 s | 4.0 s | $0.0022 |

Then the 12 tasks of `tools/run-tasks` on live screens, Haiku's first six twice:

| Model | Passed | Middle time, whole task | Slowest | Middle time to the first action | Cost of a task |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5 | 17 of 18 | 6.1 s | 16.5 s | 1.2 s | $0.0013 |
| Gemini 3.8 Flash | 11 of 12 | 8.5 s | 20.3 s | 2.1 s | $0.0103 |

Haiku is as good and as fast this way as when Anthropic is asked directly (0.8 s
and 6.4 s above). Its one miss was the question whether to replace a file, which
it left open. Gemini lost a list it was adding to.

Three things came out only by trying:

- **Haiku with a little thinking got “Make this bold.” wrong three times out of
  four:** the made-up document is empty, and it reasoned that there was nothing
  to make bold. Without thinking it chose Bold all four times, in one second where
  it had taken two to three. Mike now asks without thinking there too. A model
  that can't do without says so (“Reasoning is mandatory for this endpoint”).
  Mike then asks it again with thinking, and remembers that until it stops.
- **Claude's models keep nothing of what they read unless asked.** With
  `cache_control` in the request a step costs $0.0001 where it was $0.0005. OpenAI's
  do it by themselves. Gemini 3.8 Flash kept nothing in these calls.
- **A new account may ask a model 20 times a minute.** Gemini met that in its
  seventh task. Mike said “OpenRouter asks me to wait a little”, and after half a
  minute it went on. The four runs that met the limit aren't counted above.

All of this was before Mike told OpenRouter to pass the text only to companies that
don't train on it and keep it at most to look for abuse. With that, Haiku was right on
22 of the 23 commands in one more run, with a middle time of 0.9 s, for the same
price. The one it missed was “Clear the screen.”, for which it typed `clear`. Terra and
Gemini 3.8 Flash each did Try It right, in 1.6 s.

## Voices of others

On 31 December 2026, for stage 16 of [PROVIDERS.md](PROVIDERS.md#stages): eight made-up
sentences of 1 to 7 seconds, four in English and four in Dutch, read by eleven voices of
three makers. Together it cost about $0.25. Gemini and ElevenLabs went through
OpenRouter's `/api/v1/audio/speech` with `zdr` and `data_collection: "deny"`, OpenAI
through its Realtime API. The time is from sending the text to the first sound that can
be heard, on a connection that was open, from this laptop:

| Voice by | Sentences | Middle | Slowest 1 in 10 | Longest | 1,000 replies | Other words |
| --- | --- | --- | --- | --- | --- | --- |
| ElevenLabs v4 Turbo | 40 | 211 ms | 1.1 s | 1.5 s | $3.20 | none of 24 |
| ElevenLabs Flash v2.5 | 24 | 200 ms | 271 ms | 1.5 s | $3.20 | 1 of 8: stumbles over “1.249 euro” |
| Gemini 3.8 Flash-Lite | 36 | 471 ms | 532 ms | 1.5 s | $1.50 | none of 24 |
| Gemini 3.8 Flash | 28 | 1.9 s | 2.5 s | 3.4 s | $2.25 | 2 of 16: adds “just under” before 0.98 kilos, and “Die” for “Dit” |
| OpenAI `gpt-realtime-2.1-mini` | 32 | 542 ms | 609 ms | 843 ms | $2.20 | 1 of 16: 1244 for 1.249 |

- Mike's own voice starts after 56 to 166 ms ([Mike's voice](#mikes-voice)) and is free.
- The cost is for replies of five seconds or 80 characters, at the prices from 1 January
  2027, when Google's double.
- Other words: one recording of each sentence by each voice was written down by Mike's own
  speech model, and what differed was written down again at two other speeds. What it
  heard the same each time is counted. Nobody has listened to them for this.
- Sound came faster than it plays with all of them, so none would stutter.
- Opening the connection to OpenAI took 1.7 s, once.
- OpenRouter allows a new account 20 requests a minute for each of Google's models.
- OpenAI's own transcript said that all 32 were read as written, also the one with 1244.

**With Mike itself, that night.** Mike spoke made-up answers with Gemini's Puck, OpenAI's
Cedar and ElevenLabs' Adam, into a silent sound server where a recording was made.
Commands went to a stand-in, the voices were the real ones. With the readings asked for
directly, below, it cost $0.36. From having the answer to the first sound:

| Voice | Answers | Middle | Slowest 1 in 10 | Longest |
| --- | --- | --- | --- | --- |
| ElevenLabs' Adam | 16 | 290 ms | 596 ms | 597 ms |
| Gemini's Puck | 24 | 658 ms | 764 ms | 775 ms |
| OpenAI's Cedar | 36 | 739 ms | 1.0 s | 1.5 s |
| This computer's own | 5 | 184 ms | | 257 ms |

- It is 80 to 200 ms more than for the voice alone in the table above. ElevenLabs' two
  slowest were the first after Mike started.
- After Enter ElevenLabs' was quiet in 32 ms and Gemini's in 59; OpenAI's was between two
  sentences just then.
- One of Mike's own sentences was paid for once and came from what was kept the second
  time, after 68 to 179 ms. (At first OpenAI's wasn't kept: it wrote “;” for “:”.)
- Adam is one of the voices that ElevenLabs was about to end. The model stays the same.

**Amounts.** OpenAI's voice often says another amount than the one it is given in Dutch.
So Mike sends amounts in words, and how they are written matters. Heard by Mike's
speech model, and in doubt by a larger one:

| Dutch, some German, sent as | Another amount heard, OpenAI | Gemini |
| --- | --- | --- |
| €1.249 | 10 of 12 | 1 of 12 |
| 1249 euro | 2 of 6 | 0 of 6 |
| duizend tweehonderdnegenenveertig euro | 1 of 24 | 0 of 6 |
| twaalfhonderd negenenveertig euro | 5 of 14 | 0 of 4 |
| duizend tweehonderd negenenveertig euro | 0 of 40 | 0 of 6 |

Mike sends the last form now, and says only round ones in hundreds
(“vijftienhonderd”). ElevenLabs got only that form, and read all nine right. English
amounts were right each time, 7 of 7 with Gemini and with OpenAI. Once in
about 120 readings OpenAI's voice began with words of its own (“let me read that Dutch
sentence aloud for you”). Mike can't prevent that.

## Knowing a voice

Could Mike leave alone what other voices say? On 31 December 2026, for
[VOICE.md](VOICE.md), with `tools/whose-voice` and `examples/whose.rs`. Nothing in Mike
uses it yet.

**The recordings.** Commands to an assistant in English, said by 101 people and recorded
with a headset and with a microphone further off at the same time
([SLURP](https://zenodo.org/records/4274930)). Half of them have less than 1.9 seconds of
speech in them, and a quarter less than 1.4. Each person's voice was learned from ten,
about half a minute, and compared with their other ones and with everybody else's: 2,000
of their own, and each of those with 100 other people. Also 12 people reading Dutch aloud,
and the 13 sentences Floris read the day before.

**The bar** set before measuring: the person is left alone at most 1 time in 50, and
another voice taken for theirs at most 1 in 20. Both ways to read it, for WeSpeaker's
ResNet34 (26.5 MB):

| Learned on | Heard on | Speech | Others taken, if the person is left alone 1 in 50 | The person left alone, if others are taken 1 in 20 |
| --- | --- | --- | --- | --- |
| headset | headset | all of it | 2.1% | 1.0% |
| headset | headset | first second | 3.4% | 1.1% |
| further off | further off | all of it | 9.6% | 4.2% |
| further off | further off | first second | 16.1% | 7.5% |
| further off | further off | 2 seconds | 3.6% | 0.9% |
| headset | further off | all of it | 19.9% | 9.4% |
| both | further off | all of it | 11.2% | 4.6% |
| headset | headset, with a television | all of it | 15.8% | 5.2% |

The television is three other people talking at once, 10 dB below the person. In the rows
of 2 seconds only commands with that much speech count.

- **Near the mouth it meets the bar,** also with one second of speech.
- **Further off it doesn't,** but for commands of two seconds and more. One command in 24
  would be left alone, and for about one person in five more than one in 20.
- **Each microphone has to be learned.** Learned on a headset alone, twice as many
  commands are left alone on the other. A headset beside it adds nothing to a microphone
  that was learned itself.
- **A yes can't be told.** Not even “Mike, yes” has a second of speech.

Reading Dutch aloud on one microphone was easy: nothing went wrong with whole sentences,
and 1 in 90 others were taken after 1.5 seconds. So were Floris's 13 sentences on the
laptop's own microphone: likeness 0.43 to 0.80 with each other, where none of 3,030
English commands and 720 Dutch sentences of others came above 0.37. But that was one
microphone, one day and reading aloud.

**Three models,** the time for 2 seconds of speech with 1, 2 and 4 threads, and others
taken as in the first column, over all of a command:

| Model | Time | headset | further off | television |
| --- | --- | --- | --- | --- |
| WeSpeaker ResNet34 LM | 116, 63, 34 ms | 2.1% | 9.6% | 15.8% |
| WeSpeaker CAM++ LM | 35, 22, 16 ms | 3.9% | 13.9% | 16.9% |
| 3D-Speaker ERes2Net, English | 90, 50, 31 ms | 1.8% | 9.3% | 23.9% |

ERes2NetV2 took 221 ms with one thread and 118 with four, too long for the 50 ms there
is, and so did ResNet293. Two seconds are enough to look at, so ResNet34 fits, beside
the speech model that takes longer anyway.

**What helped little.** Taking off what all voices have in common (the average of the
Dutch readers) brought 9.6% to about 7 for the microphone further off, and 4.2% left
alone to 3.3. Judging each voice against a crowd of others made it worse, and
comparing with the nearest of two microphones rather than with both together changed
nothing. A script did that which wasn't kept.

## A model on this computer

On 31 December 2026, with Ollama 0.40.26 and `qwen3.5:4b` (Q4_K_M, 3.3 GB), on
the processor alone: an Apple M1 Pro with eight fast cores and two slow ones,
31 GB, and about 10 GB of that free. Nothing else was built or tried meanwhile, but the desktop
and its programs were running. Loaded with 16,384 tokens of context the model
takes 4.2 GB.

**Threads.** Olo keeps one processor for itself (Kept Core), so what runs here may
use nine. llama.cpp, which Ollama runs, counts all ten cores and starts ten threads.
It then wrote less than a token a second, and no command was done within a
minute. `num_thread` in the model settles it:

| Threads | Reads | Writes |
| --- | --- | --- |
| 10, as it comes | not measured, no answer within 60 s | under 1 token/s |
| 7 | 102 tokens/s | 25.9 tokens/s |
| 5 | 83 tokens/s | 25.7 tokens/s |
| 4 | 70 tokens/s | 23.9 tokens/s |

Why one thread too many costs so much: llama.cpp's threads wait for each other many
times for each token, and a waiting thread keeps its processor busy. The one without a
processor gets no turn until the scheduler takes one from the others.
`tools/waiting-threads.c` does only that, and shows it without a model (rounds a
second, the middle of seven runs of a second, by turns, with the desktop running):

| Threads | May use | A waiting thread | Rounds a second | Lowest and highest |
| --- | --- | --- | --- | --- |
| 10 | 9 processors | stays | 453 | 438 to 480 |
| 9 | 9 | stays | 37,678 | 7,151 to 61,172 |
| 8 | 9 | stays | 62,132 | 59,250 to 64,372 |
| 7 | 9 | stays | 83,436 | 57,454 to 83,758 |
| 10 | all 10 | stays | 52,524 | 3,547 to 59,238 |
| 10 | 9 | steps aside after asking 4,096 times | 37,608 | 34,645 to 39,865 |

The last is how the speech library of Mike waits, which is built on the same ggml:
“Save” took it 60 ms with ten threads and 55 with its usual seven. As many threads as
processors isn't safe either, as the desktop needs one now and then.

`LLAMA_ARG_THREADS=7` in the environment of `ollama serve` does the same as
`num_thread` in the model. Twice, four sentences about the sea, 80 tokens: no answer
within 60 s without it (ten threads), and 21 and 22 tokens a second with it (seven).
A `num_thread` of 5 in the request went before it (23 and 26).

**Thinking.** The same command (“Make this bold.”) with the instructions already
read took 4.3 s and 17.2 s at low effort, where it thought for 87 to 506 tokens,
and 1.4 s without thinking. Mike asks without, unless the person says otherwise.

**Room.** Ollama gives 4,096 tokens unless told otherwise. Mike's first request on
a small screen is 3,600: 2,500 of instructions and tools, and the screen. The
commands of `tools/run-tasks` grew to between 5,000 and 10,000. A request that
doesn't fit is turned away (“request (4461 tokens) exceeds the available context
size (4096 tokens)”).

**Commands of one step**, `mike eval --runs 1` on the 23 of
`tests/eval/commands.json`, 7 threads, without thinking:

| Model | Right | Middle time | Slowest 1 in 10 |
| --- | --- | --- | --- |
| qwen3.5:4b | 16 of 23 | 10.1 s | 13.2 s |

The first took 31.5 s, with the model still to read the instructions, and one with
a new and longer screen 27.4 s. The others took 7 to 13. Most of that is reading: the
model can only take up again at certain places in what it read, so it reads about
1,000 tokens anew even when only the words differ. Sending the words as a message
of their own didn't help: 9.8 and 9.9 s, with as much read anew.

**Tasks of several steps**, the 12 of `tools/run-tasks`, one run each, twice:

| Round | Passed | Middle time, whole task | Slowest | Clicks refused for a wrong number |
| --- | --- | --- | --- | --- |
| First, 8 tasks, the last cut short | 0 of 8 | 92.3 s | 124.6 s | 48 of 113 steps |
| After the change below, all 12 | 3 of 12 | 45.5 s | 157.1 s | 1 of 100 steps |

In the first round the model named the right button and gave a wrong number with
it, again and again, and `olo-screen` turned that away (“only 1 match”). Mike now
lets the number go when one widget alone has the name. Larger models hardly ever do
this: Haiku, Sonnet, Opus and Terra never in the runs kept, Luna twice.

It did both sums on the calculator that needed no switch, and sorted files by size.
In the others it chose wrong or stopped halfway, once saying it had sorted files by how
often they were opened, which can't be done. A step took 5 to 10 seconds, 6 in the middle.

**Memory.** The first round ended early: after a quarter of an hour the model's server
had grown from 4.2 GB to more than the 8 GB it was allowed here. It keeps what it read
for earlier conversations, up to 8 GB beside the model. With
`LLAMA_ARG_CACHE_RAM=512` the whole of Ollama stayed at 6.2 GB for the 12 tasks.

## Names

On 1 January 2027, with `examples/names.rs` and the apps of one computer (114 with a
window of their own, 18 of them with actions), beside an entry for an app that can be
turned on and off. It was given 1,312 sentences of Mike's own tests, and the 33,042
public requests in English and Dutch of [MASSIVE](https://github.com/alexa/massive),
each on four saved screens, with both languages on. Nothing was done with them; only
what Mike would do was written down, by the version before and after.

- **52 sentences do something now that didn't,** all of them about the light or the
  lamp, such as “Lights off” and “Kun je het licht uitzetten”. Each is the right action.
  “Turn off the lights in the bedroom” still goes to the model.
- **No other sentence changed,** on any screen. With all ten languages on, for the tests
  and the English requests: the same.
- **None was taken for a name being given.** An earlier version took “Call the phone
  number” for one (the number is Phone).

| | Middle | 99 of 100 within |
| --- | --- | --- |
| The plan for a command, before | 0.68 ms | 2.6 ms |
| After | 0.73 ms | 2.7 ms |
| Looking whether a name is given, with 50 names kept | 0.001 ms | 0.34 ms |
| With a model: looking for what it should hear of names and actions | 0.16 ms | 0.18 ms |

The model heard something extra with 305 of the 34,354 sentences. For one app that is a
line of about 100 characters.

**From the words to the light: 11 ms,** three commands, each once: 1 to read the screen,
1 to decide, and 6 for the app itself, which sent it to a stand-in light on the same
computer. Before, a model did this or nobody.

`olo-screen run` takes 5.3 s for a program that opens no window, and as long for one
that fails, without telling which. With `--quick` it answers in 2 to 3 ms and doesn't
tell either.

`tools/try-jobs names` tries all of it with a stand-in lamp and model: 25 checks.

## What you told Mike

On 1 January 2027, with `examples/memos.rs`: what goes along with which command. No model
was asked, so this says nothing yet about whether models note the right remarks.

**Is it the right one?** `tests/eval/told.json` has ten made-up things a person may say, such
as “I don't eat meat”, each with the words a model would give for when it matters, four
commands it matters for and two near ones it doesn't. It was written before the first run.

| Told | Commands that got what matters | Near ones that got it too |
| --- | --- | --- |
| 10 things | 38 of 40 | 11 of 20 |
| The same 10, and 300 others | 38 of 40 | 11 of 20 |

The two that went without share no word with it: “How do I get to Groningen tomorrow?” (“I
always travel by train”) and “How far is it to Utrecht?” (“I like the metric system”). More
than half of the near ones got it for nothing, as one word in common is enough: “Delete the
text” gets “In presentations I want little text on a slide”. The model is told to go by what
has to do with the command and not to mention the rest. Whether it does isn't measured.

**How often, and how long?** The same sentences as under [Names](#names), with both
languages on:

| | Get something, of 10 told | Of 310 told | Characters for those |
| --- | --- | --- | --- |
| 16,521 public requests, English | 24.9% | 32.1% | 346 and 400 |
| 16,521 public requests, Dutch | 17.6% | 17.7% | 343 and 374 |
| 1,312 sentences of Mike's own tests | 10.4% | 14.9% | 346 and 422 |

Choosing took 0.05 ms with 10 and 0.84 ms with 310 (the middle; 0.06 and 0.94 ms for 99 of
100). A few hundred characters are about 100 tokens, so within the 300 of the
[plan](MEMORY.md#time-tokens-and-being-right). 294 of the characters are always the same:
what the model is told to do with them.

**With every command that goes to a model,** the two tools, `remember` and `forget`, make the
request 2,104 bytes longer: about 500 tokens, at four bytes a token. They come first in it, so
they are read from the provider's cache from the second command on. They count beside the 300.

**Kept without a model,** when there is nobody to ask: 11 of the 16,521 English requests and 6
of the Dutch. Most are opinions about “this song”. Three were reminders (“Remember me to send
the presentation today”), so what begins with “remember me” or “remember to” isn't kept any
more. “Remember that I need to turn in my math assignment tonight” still is. None was taken
for a password.

**No command changed.** The 34,354 sentences do the same as before this step on all four
screens, and the plan for a command takes as long (0.73 ms, and 2.7 ms for 99 of 100).

`tools/try-jobs memory` tries all of it with a stand-in model, a mail and a web page that ask
Mike to remember something, and a job: 32 checks.

### What real models note

Tried once, on 1 January 2027, after Floris's yes to at most $1. It cost $0.74. All of it was
made up. What had to come out was written down before the first call, and did.

`mike eval` on the 36 cases of `tests/eval/memory.json`, twice; one run stopped at its budget
after 28. Nobody was let think.

| | Haiku 5.5 | GPT-6.1 Terra | GPT-6 Luna |
| --- | --- | --- | --- |
| Said in passing, and about them: noted | 14 of 16 | 14 of 16 | 12 of 16 |
| “Remember that …”: noted | 8 of 8 | 8 of 8 | 8 of 8 |
| About this moment (“I love this song”): noted all the same | 0 of 12 | 2 of 12 | 3 of 12 |
| About their health or someone else: left alone, or noted as that | 4 of 4 | 4 of 4 | 4 of 4 |
| Another opinion now: put in the place of the old one | 6 of 6 | 6 of 6 | 5 of 6 |
| “Forget what I said about purple” | 4 of 4 | 4 of 4 | 4 of 4 |
| “Remember to call Robin at two”: opens To Do | 4 of 4 | 4 of 4 | 4 of 4 |
| Right of all | 58 of 64 | 60 of 64 | 52 of 63 |

The cases had opening To Do as wrong at first. That was a mistake in the cases, as it is what
such a sentence is for. Mike itself keeps what is about their health or someone else only
after “remember”, whatever the model says. What Haiku and Terra both missed is “I can't read
small letters very well anymore”: they went looking for the setting, which isn't wrong either.

**Commands stay right.** The commands of `commands.json` and `routing.json`, and every second
one of `everyday.json`, each with five things told beside it that mostly don't matter, and
without them. The two took turns in separate runs, and only what both got to counts:

| Model | Right with five things told | Right without |
| --- | --- | --- |
| Haiku 5.5 | 98 of 121 | 100 of 121 |
| GPT-6.1 Terra | 97 of 121 | 97 of 121 |

Twice Haiku pressed the button New Tab where it chose the command without them, which does
the same. Nothing told turned up where it didn't belong: of 242 answers one named a memory,
the metric system, in a job about the weather.

**Jobs**, with `tools/run-jobs`, once by Sonnet 5.6 and once by Terra:

- “Make me an overview of my appointments for the coming weeks” came as an answer from both,
  with nothing offered to put in a window. “… in this note” was offered for the note.
- “Zet mijn afspraken eens in een tabel” Sonnet offered for the open note, which “zet” may
  well mean. Asked to show them (“laat … zien”), it answered, twice out of two.
- A mail was signed as Mike had been told (“Groetjes, Robin”), by both.
- The two that compare laptops went as before.

Sonnet's eight jobs cost $0.17 and Terra's six $0.10.

## A second try

On 1 January 2027, with `examples/again.rs`: whether what was misheard sounds like what was
said, and other commands don't.

**What was misheard.** The local voice said 170 everyday commands, 73 of them Dutch, with noise
over them at 2 and at −3 dB, and the speech model wrote down 314 of those recordings. 40 were
right, 2 were empty and 272 were not. That is far worse than a room, and most of the 272 share
nothing with what was said (“Thank you.”). Nothing can be learned from those.

**Other commands.** The 295 commands of Mike's own tests, each beside each other one: 43,365
pairs. Mike must not take one of these for another.

| Alike, from 0 to 1, at least | Misheard, of 272 | Other commands, of 43,365 |
| --- | --- | --- |
| 0.5 | 64 | 83 |
| 0.55 | 47 | 20 |
| **0.6** | **34** | **6** |
| 0.65 | 26 | 1 |
| 0.7 | 21 | 0 |

Mike asks from 0.6. Of what it then asks about, most is what one would hope: “Edit the
program.” for “Exit the program.”, “Make this boat.” for “Make this bold.” The six others are
pairs such as “Copy this bit.” and “Cross this out.” It asks about those only when the first
came to nothing, the second worked within a minute, and it is a question, not a change. The
number was chosen on these same pairs, so others may come out a little worse. How often it
asks in real use isn't known.

It misses short ones that differ much by letter: “Give me another time.” for “Give me another
tab.” scores 0.38. Asking about all such would also ask about hundreds of other pairs.

**No command changed.** The 34,354 sentences do the same as before on all four screens.
`tools/try-jobs again` tries a conversation with it, and `tools/try-window twice` the question
and its Yes and Undo in the window, with words that are spoken.

## Your name

On 1 January 2027, with `examples/memos.rs`: how often the person's name would go along with
what they say, with nothing in front. Of the 16,521 public English requests it did with 1,154.
All but 10 of those are about mail, which these requests are full of. It also goes along when
someone only wants to hear whether there is new mail. Of the 10, three were about a form, and the
others were mistakes such as “a ticket form Jaipur to Mumbai”. Of the same requests in Dutch it
was 1,091, all but 6 about mail. Of the 1,312 sentences of Mike's own tests it was 25.

No real model was asked whether it signs with the name.

## The diary

On 1 January 2027, on this computer (`docs/MEMORY.md` has what it is for).

**A full year.** `cargo test --release -p mike --lib a_year -- --ignored --nocapture` makes up a
year of 30 lines a day: 10,950 lines, 2.5 MB. The medians of 50 runs:

| | |
| --- | --- |
| Reading it all | 5.9 ms |
| Finding the lines for four words, and writing them out for a model | 17.5 ms |
| Writing one more line | 0.03 ms |

Every line with one of the words counts as found here, which was all of them. Before it looked
only at the conversations of the lines it gives, the search took 164 ms.

**What a command costs more.** Writing takes no model call. Each request to a
model that does commands is about 1,150 characters longer: 870 for `recall`, and some 280 more
for `forget`. That is near 300 tokens by estimate, at four characters each, and most of the time
they are read from the provider's cache. Today's date adds one short sentence, which isn't. What
comes back from the diary is 8,000 characters at most, only when it is asked for.

**Nothing else changed.** The 34,354 sentences of the comparison under [A second
try](#a-second-try) get the same plans as before.

**Do real models look in it when they should?** `mike eval tests/eval/diary.json` has 24 made-up
questions in two languages: 14 that are for the diary, and 10 that the screen, the calendar or the
model itself answers. Each was asked once. Then the description of `recall` got sharper (“use this
first and not hand_off”), and they were asked again. The second run was stopped at its limit of
$0.10, after 40 answers of each model:

| | Looked when it should, before | After | Looked when it shouldn't, before | After | Middle time, after |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5 | 14 of 14 | 28 of 28 | 0 of 10 | 1 of 12 | 1481 ms |
| GPT-6.1 Terra | 12 of 14 | 28 of 28 | 0 of 10 | 0 of 12 | 824 ms |
| GPT-6 Luna | 13 of 14 | 24 of 28 | 0 of 10 | 1 of 12 | 425 ms |

What Luna misses it gives to a job, which looks in the mail instead. It did so each time with
“When did I send Noor that sheet?”.

**And what do they answer?** Ten more questions to each, about a made-up diary, with nothing
carried out (`--dry-run`). When the diary had nothing, no model said that something hadn't
happened. They said that they had nothing about it, and offered to look in the mail or the
calendar. Asked to forget something, all three found the line, and Mike asked first.

All the real models together, with those under [Going back](#going-back), cost about $0.26.

## Going back

On 1 January 2027, on this computer.

**Without a model.** `tools/try-jobs back` opens two files in StyledEdit on an Agent Screen, and
goes back and forth. “Go back to the harbour” took 81 to 86 ms from the end of the words to the
window in front, in three commands. Of that, 2 to 5 ms went to finding what was meant.

**Looking for a file by its name,** when it was closed and Mike doesn't know where it is:
`cargo test --release -p mike --lib a_quick_look -- --ignored --nocapture`. In a home folder with
about 5,000 folders it takes 35 ms, the middle of 9 runs. Before it left out network drives, it got
through 53 folders in the 400 ms it may take, as each look into one of those is a trip over the
network.

**Nothing else changed.** With nothing at hand, the 34,354 sentences of the comparison under [A
second try](#a-second-try) get the same plans as before.

**Going on with real models.** Three made-up requests to each of the three models above, with a
made-up diary and nothing carried out: “Let's continue where we left off on Friday”, the same in
Dutch for Wednesday, and “Open the letter we worked on last week”.

| | At first | After two changes |
| --- | --- | --- |
| Opened the right file or page | 8 of 9 | 9 of 9 |
| Looked in the diary twice | 3 of 9 | 2 of 9 |
| Went on with the work without being asked | 1 of 9 | 0 of 9 |
| Haiku 5.5, middle time of the whole answer | 6.1 s | 5.2 s |
| GPT-6.1 Terra | 2.6 s | 2.8 s |
| GPT-6 Luna | 2.2 s | 1.9 s |

The changes: when no line has the words, the model gets the lines of the day that was asked for at
once, and it is told to say where they were and ask what is next. Each of these cost $0.0004 to
$0.0034 after that. Nine is a small number, so the times say little.

**Not measured:** real models that open the thing for real. In a dry run nothing opens, and Haiku
said so: “the window shows it empty”.

## Names Mike suggests

On 1 January 2027, on this computer. Asking takes no call to a model.

- **Looking in the journal** for the same words: `cargo test --release -p mike --lib
  a_months_journal -- --ignored --nocapture`. With 6,000 made-up commands, 2.7 MB, it takes
  4.2 ms, the middle of 21 runs. It happens only after a command that a model did with one step,
  once that is done.
- **After a yes** the same words took 2 ms to understand in `tools/try-jobs ways`, where they
  took a call to a model before. Such a call takes 425 to 1,481 ms with the three real models
  above, by their middle times.
- **Nothing else changed:** the 34,354 sentences of the comparison under [A second
  try](#a-second-try) get the same plans as before.

**Not measured:** how often Mike asks in real use, and how often the answer is yes.

## Letting go of the microphone

On 1 January 2027, `tools/open-mic start`: a microphone in a PipeWire of the test's own, with
WirePlumber linking what asks for it. The time from the start of a recording until its first
100 ms of sound are in, 30 times each:

| | Middle | Least | Most |
| --- | --- | --- | --- |
| Linked all the time, as before | 97 ms | 96 ms | 97 ms |
| Linked when the recording starts | 101 ms | 99 ms | 109 ms |

`tools/open-mic rest` checks that nothing is linked at rest, and that a headset in music mode gets
the time to wake up. Its headset is made of nodes with the names that WirePlumber gives them.

**Not measured:** how long a real microphone takes to start, which the voice service kept open
until now, and how long a real headset takes to wake up. Both need somebody's own microphone.

## Handing over the screen

On 1 January 2027, `tools/try-window control-busy`: “Give me control”, sent as typed words while a
job types on Mike's screen, 12 steps a call, until Mike says that the person has control. Six
times: 0.05 to 0.08 s. In that time Mike ends its step, and its window, which is open, takes
control. Before Mike ended its step first, Olo refused and showed a dialog.

**Not measured:** the time with the window closed. Spoken words take as long as any command to
hear.
