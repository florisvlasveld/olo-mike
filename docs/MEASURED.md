# What was measured

On a MacBook Pro 14" (M1 Pro, 32 GB) under Fedora Asahi, 29 December 2026,
release builds, on the processor only (seven fast cores), with little else
running. The spoken commands are synthetic (`tools/make-speech`: flite's
"slt" voice for English, espeak-ng for Dutch), 0.8 to 1.9 seconds each.

## Speech to text

`hark bench tests/speech/*.wav`: each file five times after a warm-up, the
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
`HARK_LANGUAGE=nl` ("Scroll omlaag" became "Stroom omlaag"; "Open Tracker"
became "Open Docker" and "Open to ACA"). espeak-ng's Dutch is hard for
people too, so this says nothing yet about a person speaking Dutch.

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

## From the end of speech to the action, without a model

`hark hear FILE… --screen hark --fast-only` on an Agent Screen running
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

## The model path: which Claude

`hark eval --runs 2 --budget 2` on 29 December 2026: 23 commands with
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
  (“TextInput”), which `olo-screen` can't find. That is Hark's to fix.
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

Two whole commands on the `hark` screen, each a new process (`hark say
--model-only`), so each paid for a new connection:

| Model | Said | First call | Action | End of speech to action | Done (second call) |
| --- | --- | --- | --- | --- | --- |
| Haiku 5.5, no thinking | “Make this line a heading.” | 3380 ms | 307 ms | 3.7 s | 5.4 s |
| Opus 5.6 | “Undo that.” | 1029 ms | 304 ms | 1.3 s | 2.5 s |

`hark listen` keeps one connection for the session and opens it while the
speech model loads, so its commands don't pay for one.

## Where Hark's calls go

This computer's shells set `HTTPS_PROXY` to Olo's Token Manager
(127.0.0.1:17892). Token Manager serves Claude's requests from its pooled
subscription accounts only for the programs it knows as Claude Code
(`crates/pool/src/peer.rs`, `is_client`); any other program's connection
goes straight through, untouched. So Hark's calls reach Anthropic as Hark
sends them, with the person's API key, and are billed to it.

## Widgets without a name

StyledEdit's text field has no name, and every model named it by its role
(“TextInput”), which `olo-screen` couldn't find. Hark now lists such a
widget with an index among those of its role, lets a model leave the name
out, and reads a role given as a name as the role; `olo-screen` finds a
widget by its role alone (checked on a live screen). With that, and the
answer key taking a click into the empty field or filling it in as right,
Haiku 5.5 without thinking was right on all 46 (two runs of 23), against 44
before.

## Sending the screen ahead

While the person speaks, Hark has read the screen; it could send it to
Claude's prompt cache then (`max_tokens: 0`), so the call after the words
reads all but the words from the cache. `hark eval` with each model's call
made both ways, in turn, on 29 December 2026:

| Model | As before: middle, slowest 1 in 10 | Screen sent ahead: middle, slowest 1 in 10 |
| --- | --- | --- |
| Haiku 5.5, no thinking (2 runs of 23) | 902 ms, 1269 ms | 895 ms, 1259 ms |
| Opus 5.6 (1 run of 23) | 1284 ms, 1707 ms | 1063 ms, 1452 ms |

After the screen was sent ahead, a call read about 3,760 tokens from the
cache and 16 to 20 not. It saves Opus about 220 ms and Haiku nothing, so
`hark listen` sends it ahead only for Sonnet and Opus. Sending it ahead took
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
to Anthropic on an open connection (`hark ping`: a model lookup, which
costs nothing) is 243 ms (191 to 356). So of Haiku's second, about a
quarter is the way there and back, nearly half is Anthropic's side before
the answer begins, and a quarter is writing it. The prompt's length barely
matters any more; fewer calls do, which is the fast path's job.

## Telling that the person has finished

`hark endpoint` on `tests/speech/pauses` (`tools/make-pauses`): ten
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
`hark listen --auto` ends each command with SAVA at 0.5, or 1.2 s of
silence, so it can be tried with a real voice; that will say more than
this.
