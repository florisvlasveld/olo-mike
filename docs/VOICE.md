# Mike listens to you alone: a plan

Written on 31 December 2026, before anything was built or measured. The first figures
are in since: see [How we know it is good](#how-we-know-it-is-good). Floris asked
whether Mike could know a person by their voice, and whether it should know them
on each microphone. It is stage 11 of [the plan for providers](PROVIDERS.md#stages).

## In short

- With this on, Mike leaves alone what other voices say: a colleague, a
  housemate, the television.
- It is no lock. A recording of the person, or a copy of their voice made by a
  computer, gets through. The guard asks before what can't be undone, as it does
  now.
- It is off until the person turns it on, in Mike Settings ▸ Listening.
- The person has one voice, which Mike knows on one or more microphones.
- What Mike keeps of the voice stays on the computer and can be deleted.
- It is measured before any window is made. If it refuses the person too often, it
  isn't built.

## What it is for

It helps where the microphone is open all the time:

| `listen.to` | Without it | With it |
| --- | --- | --- |
| `key` | Whoever presses the key is at the computer | The same: the voice isn't looked at |
| `name` | Anyone can say “Mike, …” | Another voice that says the name is left alone |
| `anything` | All that is said nearby can go to a model | Only what the person says can |

`anything` gains most. Today it is for someone alone in a room, and it costs money
and sends out words that weren't meant for Mike. A voice that isn't the person's
would be dropped before anything is sent.

After the key, and for what is typed, Mike never asks whose voice it is. So nobody
can be locked out by a cold, a new headset or a bad day of the model.

## What it doesn't do

- **It doesn't keep out someone who tries.** Google took unlocking by voice away
  from phones because a recording or a similar voice could do it. Mike's words for
  this never say “secure”, “protected” or “only you can”.
- **It can't judge a yes.** “Yes” is over in well under a second, too short to
  know anyone by. After a question of the guard's in `anything`, a yes needs the
  name as it does now (“Mike, yes”), and those words together are still short. What
  a yes needs is for the measurement to say. The button in the window always works.
- **It doesn't tell two people apart to serve both.** One person, one voice. A
  second one is for later, if anybody asks.

## What it is like

### Learning a voice

In Mike Settings ▸ Listening, under what Mike listens to, a checkbox “Only to my
voice”. Turned on for the first time it opens a window with a short text to read
aloud, about half a minute, in the language Mike speaks. A second text in another
of the person's languages is offered, not asked. While they read, a bar shows that
Mike hears enough. If it is too noisy or too quiet, it says so at once.

At the end they say one command of their own, and Mike says whether it knew them.

### On each microphone

A voice sounds different through a laptop's own microphones, a headset with a wire
and one without. So Mike keeps what it learned for each microphone, under one name:

```
 ☑ Only to my voice

   Your voice                          Learned
   This computer's microphone          31 December
   Headset                             2 January
   [Learn on This Microphone…]  [Forget My Voice…]
```

- A voice is compared with what was learned on the microphone in use. Where that is
  nothing, with all of them.
- When Mike first hears through a microphone it doesn't know the person on, it
  offers to learn it there, once, in the window.
- Nobody has to know the word “fingerprint”.

### When it isn't sure

- What another voice said isn't answered, shown or written down, like words without
  the name today. When the microphone shuts, Mike says how many it left alone.
- In `name`, someone who said the name and is left alone may be the person after
  all. The window then has a line “Someone else said Mike”, without the words, and
  a button **That Was Me**. It does the command and adds that voice to what Mike
  knows. So the words are kept in memory for as long as the line is there, a minute at most.
- After three times That Was Me in a day Mike offers to learn the voice again.
- Mike never learns by itself from what it hears. It would slowly come to know
  whoever talks most.

## What is kept

- A few lists of numbers for each microphone, no sound. The sound of the text that
  was read is dropped when the numbers are made.
- In `~/.local/share/mike/voice/`, readable by the person alone. Not in the
  settings file, which people copy and share.
- Never in the journal, a log, a model's request or an update. The journal says only
  how many times a voice was left alone.
- Numbers like these can tell a person from others, so they are personal in the way a
  fingerprint is. Forget My Voice… deletes them all at once.

## How it is built

- **The model.** WeSpeaker's `voxceleb_resnet34_LM`, 26.5 MB, under CC BY 4.0, which
  asks for a credit. Carbon has it on this laptop. Mike fetches its own copy into
  `~/.local/share/mike/models`, only when the person turns this on, and leaves
  Carbon's alone. The measurement compared it with
  four others: ERes2NetV2, made for short sentences, takes too long, and ERes2Net does
  as well but worse beside a television.
- **The runtime.** ONNX Runtime, which `mike-voice` has for speaking. Now it is
  loaded in the program that speaks; whether listening gets it too, or
  asks that program, depends on what it costs in memory and time.
- **Where it goes.** In `src/open.rs`, once someone has finished speaking and beside
  the speech model, so that it adds no waiting. In `name` it needs to look only when
  the name was heard. In `anything` it looks before a word goes to a model, and
  before the screen is sent ahead.
- **Setting.** `listen.voice = "anyone"` or `"mine"`. If `"mine"` is set and there is no
  voice, Mike says so and listens to anyone, as a Mike that is deaf helps nobody.
- **With `mike listen`,** `--voice anyone` turns it off for one run, and `mike voice`
  says what is known and forgets it.

## How we know it is good

Measured on this laptop, with recordings and never with an open microphone:

- The person: sentences of about one, two and three seconds, in English and Dutch, on
  each microphone they use, on two different days.
- Others: public recordings of many people in both languages, and Mike's own voices.
- Learned on one microphone and heard on another, against learned on both.
- With a television's worth of noise mixed in.

The bar, set before measuring:

| | At most |
| --- | --- |
| The person is left alone, on a microphone Mike knows | 1 in 50 commands |
| Another voice is taken for the person's | 1 in 20 sentences |
| Time added to a command | 50 ms |

If the first can't be met with the second, Mike doesn't get this. People forgive a
Mike that hears the television once more easily than one that ignores them.

**The first figures,** of 31 December 2026, from public recordings of 101 people giving
commands ([MEASURED.md](MEASURED.md#knowing-a-voice)):

| With another voice taken 1 time in 20 | The person left alone |
| --- | --- |
| A headset that Mike learned | 1.0%: meets the bar |
| A microphone further off that Mike learned | 4.2%, and 0.9% with 2 seconds of speech or more |
| A headset, with a television on | 5.2% |
| Learned on the headset, heard further off | 9.4% |

So it can be good enough near the mouth, and further off for longer commands only. A
laptop's own microphones are in between, and those are what most people have. The 13
sentences of Floris's on this laptop were told from all others, but they were read on one
day. Whether to build this waits for their recordings on each microphone, on two
days: `tools/read-aloud laptop` takes about two minutes.

What is known from others, on other sentences than Mike's: a comparable model went from
0.6% errors to 1.5% when it heard only two seconds, and models of this kind from
about 1% to 7% on a set recorded with several devices. Many of Mike's commands are
shorter than two seconds.

## Stages

1. **Measure.** *Begun: public recordings done, Floris's own to come.* A program under `examples/` that compares recordings, two models,
   the figures in [MEASURED.md](MEASURED.md). Floris said yes on 31 December 2026 to
   using recordings of their voice for it, on this computer only: the thirteen kept
   since the day before, and new ones they make themself on each microphone.
2. **Decide,** with the figures: build it, build it for `anything` alone, or leave it.
3. **The core.** Learning, comparing, the setting and `mike voice`, tried with
   recordings through a source of the test's own, as `tools/open-mic` does.
4. **The window.** Pictures first, for Floris to choose from. Then the checkbox,
   learning, the microphones and That Was Me, in all of the window's languages.
5. **Docs,** and the credit for the model.

## Not known yet

- How well it does for Floris, on their microphones and on another day. This decides
  everything.
- What Mike should do with a short command it isn't sure of, on a microphone further off.
  Leaving it alone is what people won't forgive. Taking it when the name was said is
  what Mike does today.
- How much a wireless headset changes a voice. Its microphone sends less of the
  sound than the laptop's.
- Whether Olo's echo cancelling changes the voice enough to matter, as the person may
  turn it on or off after learning.
- What a yes by voice should need in `anything` with this on.
- Whether the text should be read, or whether a few commands of the person's own do
  better, as those are what Mike hears later.
- Whether Olo would rather have this for all of its apps. Its Face Unlock knows a
  person too. That is a question for its authors, once there are figures.

## Sources

Read on 31 December 2026:
[WeSpeaker's model](https://huggingface.co/Wespeaker/wespeaker-voxceleb-resnet34-LM/tree/main),
[ERes2NetV2, on short sentences](https://arxiv.org/pdf/2406.02167),
[3D-Speaker, on several devices](https://arxiv.org/pdf/2403.19971),
[Google and unlocking by voice](https://www.phonearena.com/news/google-assistant-android-phones-voice-match-unlocking-disabled_id114341).
The figures come from summaries of these papers, not from reading them whole.
