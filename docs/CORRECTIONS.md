# Corrections, of your own and from elsewhere: a plan

Written on 1 January 2027, before anything was built. Floris asked that day whether
Mike could take corrections from a file or a web address, as many people have such a
list already. It is stage 17 of [the plan for providers](PROVIDERS.md#stages), and comes
before stage 11.

## In short

- Mike gets a list of corrections: what it hears, and what you meant (“Kalska” is
  Kowalska). Until then it only had the right spellings, in Names I say, and asked.
- The list can be typed, taken from a file, or fetched from a web address each day.
- Mike works out the format by itself and shows what it found before it keeps anything.
- A correction that could spoil an ordinary command is held back. You see which, and why.
- The list stays on this computer. Only the corrected command goes to the model that
  was chosen, as every command does.

## Which corrections are risky

Most lists were made for dictation or for meetings. There, “Show” can be written down as
the name Shaw without much harm. Mike gets commands, and those begin with “Show” all
the time: “Shaw me the notes” is a command it can't do.

So Mike looks at each correction when it comes in, and puts it in one of three groups:

| Group | Which | When it is used |
| --- | --- | --- |
| **Always** | What was heard is no ordinary word (“Kalska”), or only the capitals change (“olo” is Olo) | Wherever it is heard as a whole word |
| **As a name** | What was heard is an ordinary word too (“Show”, “Kun”, “Mark”), or is made of such words | Only with a capital, and not as the first word: “Mail Show about Friday”, and never “Show me the notes” |
| **Never** | The words that steer Mike (yes, no, stop, wait, undo that, in all its languages), its own name, and small words such as “to” and “de” | Not at all, and it can't be turned on |

**An ordinary word** is one of the 20,000 most used in a language the person speaks to
Mike. The [lists](https://github.com/hermitdave/FrequencyWords) come from film
subtitles and may be passed on under CC BY-SA 4.0, with a credit and as files of their own.

**Why the capital works:** the speech model nearly always writes a name with one, also
a name it gets wrong, and `names.rs` counts on that already. The first word of a
sentence has a capital anyway, and so does what follows “Mike,” so neither counts. In German all nouns
have one, so there the second group isn't used in German sentences.

A fourth group, **when it is all you say**, is for whole commands. No list can fill it: see
[below](#a-whole-command).

Some more things are looked at:

- **Two corrections that disagree.** The same word with two meanings, or a word that is
  another one's right spelling or stands in Names I say: neither is used until the
  person chooses.
- **One pass.** The longest goes first, and what one correction wrote no other changes.
- **What is on the screen wins.** If a button, a menu or an app is called what was heard,
  it is left as it is.
- **A yes stays a yes.** The words that steer Mike are recognised before any correction,
  and nothing is corrected into one. So a list from elsewhere can't turn a no into
  something else, or make a yes.
- **Only names and words.** What is heard and what is meant may each have 80 characters,
  on one line: a list can't bring in a whole command.

### Does it work?

Tried on 1 January 2027 with a script, outside Mike, and a list of 468 corrections that
someone had made for transcripts of meetings in English and Dutch. Four of them had gone
from that list when the public requests were tried. Sentences that changed:

| | All corrections used | With this check |
| --- | --- | --- |
| 915 commands from Mike's own tests | 22 | 0 |
| 16,521 English requests to an assistant | 39 | 1 |
| 16,521 Dutch ones | 42 | 0 |

The requests are [MASSIVE](https://github.com/alexa/massive) (CC BY 4.0), and weren't
looked at when the check was thought of; the 915 commands were. They are written without
capitals, so the script gave each a first capital. They therefore say nothing about the
second group. In the 915 commands, which have their capitals, it changed nothing.

135 of the 468 went to the second group. A shorter list of ordinary words held back
fewer, but let more through: with 5,000 words 6 English and 14 Dutch requests changed,
with 50,000 as many as with 20,000.

**What it can't know** is whether a Johan is your Johan. A correction that makes one real
name of another is right for the people you talk about and wrong for everyone else. The common ones
land in the second group. For the rest there are the next two things.

### When one goes wrong all the same

- **You see it.** Where Mike shows what it heard, a corrected word is marked, with what
  was heard. One click there turns that correction off.
- **The guard still asks.** Before a mail goes out or something is deleted, Mike says
  what it is about to do, with the corrected name in it.

### A whole command

Added on 1 January 2027. When you say something that comes to nothing, and say it again
within a minute, and then it works, Mike looks whether the two sound alike. If they do, it
asks below the reply: “Take “Clothes the tap” as “Close the tab” from now on?”, with Yes
beside it. Saying yes does the same.

- **It counts only when it is all you say,** with or without “Mike,” before it. “Put the
  clothes by the tap” stays as it is.
- **What comes to nothing** is a command that failed, one the model only talked about, and
  one you undid or stopped. What you typed is never misheard.
- **Mike asks once** for each pair until it quits, asks nothing aloud, and keeps nothing
  without a yes. The next words answer it or end it. “Undo that” and Undo take it back.
- **Never** for the words that steer Mike, for two that differ in a number, or for opposites
  such as “mute” and “unmute”. Nor in a private conversation, or for what the microphone
  overheard.
- **It is no name to know.** In Words the row says “Clothes the tap (when it is all you
  say)”, and there it can be changed or removed.

## What it is like

Chosen by Floris from pictures, on 1 January 2027. The first ones showed every setting
of every correction at once, with nine buttons round one list. That was too much.

**A tab Words** in Mike Settings, beside Listening. It has one row for each word you
mean, with all that Mike hears instead beside it: “Kowalska: Kalska, Kovalska,
Kowalsca”. Names I say is part of this list: a name Mike should only know has nothing
beside it. Where Mike is careful, the row says so: “Show (as a name)”. Above the list is
a field to find a word, below it Add…, Edit…, Remove and Import…. Changes count at once,
as they do for the MCP servers.

- **Edit…** has the word, and what Mike hears with commas between. For a word of the
  second group it says why Mike is careful, with one checkbox to correct it everywhere.
- **Import…** takes a file or a web address and shows what it found before anything is
  kept: the format, which side is which with a button to swap them, the corrections, and
  how many are in each group.
- **Imported Lists…**, a link below the list once there is one, shows where they came
  from and when, with Check Now for an address, and Remove…. What you changed or removed
  yourself stays that way when a list is fetched again. Yours win from any other.

**In the conversation**, where most mistakes are seen:

- A corrected word is underlined. A click on it says what was heard, with Don't Correct
  This and Edit Corrections….
- A click on a word that is wrong has Correct “Kalska”…. It asks what you meant, and that
  is all. Most people would rarely need the tab, then, but to import a list.
- Both only for what was said. What you typed is as you typed it.
- Mike then writes in the conversation what changed: from now on “Kalska” is Kowalska.

Names I say in the settings file (`listen.vocabulary`) keeps working. The right spellings
of a list count as names Mike knows, so it asks about them less often.

## Files

Mike looks at what is in a file, not at its name:

- **Plain text:** one on each line, with `->`, `=>`, `=`, a tab or a comma between, or right
  spellings alone.
- **CSV:** with commas, semicolons or tabs, with or without a first line of titles.
- **JSON:** a list of objects with two texts in them (`pattern` and `replacement`, `from`
  and `to`, `original` and `replacement`), at whatever depth, or one object with a text
  for each word. Several words that were heard may share one right spelling, as
  [AssemblyAI](https://www.assemblyai.com/docs/pre-recorded-audio/custom-spelling) has it.

**Which side is right** isn't the same everywhere: [Wispr
Flow](https://docs.wisprflow.ai/articles/8955301725-how-do-i-bulk-import-for-dictionary-and-snippets)
has the misheard word first, [Talon](https://github.com/talonhub/community) the right one. Titles and keys tell.
Without them Mike counts: several misheard words share one right spelling, and hardly
ever the other way round. When that doesn't settle it either, it asks in the preview.

No model is asked to read the file: nobody would expect their list of names to go to one.

A file that is imported again takes the place of the list it gave before, by its name.

Corrections that are patterns (regular expressions) are left out at first, and Mike says
how many, as Floris agreed. It is hard to see what a pattern can spoil.

## Web addresses

- The same formats, over `https`, or `http` on this computer itself. A web page, which an
  address often gives to someone who isn't signed in, is refused.
- If the address wants a key, the person gives it, and the header it goes in when that
  isn't `Authorization`. Mike keeps it in a file of its own (`keys/corrections/` beside the
  settings, mode 600), and sends it to that address only: with a key it goes along with no
  redirect.
- In the window an address is looked at when the person says so (Check Now, or Return), and
  not while it is typed: half an address may be somebody else's.
- Fetched when Mike starts and once a day, and when asked. If it fails, Mike tries again
  each hour, and the last good list stays. Imported Lists says why it failed and which list
  Mike goes by. After two days the tab Words says so too.
- A list that doesn't say which word is the misheard one is read as it was when the person
  looked at it, also when its words change later.
- What is new goes through the same check, and Mike says how many it held back.
- What is gone at the address goes from Mike too, but for what the person changed or
  turned off.
- At most 1 MB and 5,000 corrections.

A list from an address isn't the person's own work, and whoever keeps it can change
it later. That is why it can't touch the words that steer Mike.

## How it is built

- **Where:** after the speech model and before anything reads the words, for what was
  spoken only. What is typed is never corrected.
- **Kept in** `~/.local/share/mike/corrections/`: `own.json` with your own and what you
  chose about others, and a file for each list, which says where it came from. They are
  not in `settings.toml`, which would grow by hundreds of lines.
- **One place for the rules:** `mike-core` reads, checks and changes the lists. The window
  asks it to (`mike words`), and a Mike that runs sees that a file has changed.
- **Tried** by `tools/try-window corrected`, which says a name through a microphone that is no
  person's: heard wrong, corrected from the conversation, and right the next time. And by
  `tools/try-window fetched`, with a server of its own that asks for a key, gets a longer
  list, and breaks.
- **The journal** has what was heard and what it became, as it has the words now.
- **Time:** 0.13 ms for a sentence with 5,000 corrections
  ([MEASURED.md](MEASURED.md#corrections)). Judging them takes 90 ms, so Mike does that
  when it starts.

## Stages

Each ends in a commit.

1. **Pictures** of the list, the preview and a corrected word, to choose from. Done.
2. **The core:** the list, the check, what it does to what Mike hears. A test
   with a list made to do harm, which has every ordinary word of the commands in `tests` as
   a misheard name: only a word with a capital inside a sentence may change. Done.
3. **The window,** import from a file, and correcting from the conversation. Done.
4. **Web addresses,** with a server of the test's own. Done.
5. **The README:** a part of its own on corrections, with the formats and a picture, and the
   places that speak of `vocabulary`. DESIGN.md, MEASURED.md and NEWS.md too. Done.

## Not known yet

- Chinese, Japanese and Korean: no spaces between words, so “as a whole word” means
  nothing there. At first corrections are for the other seven languages.
- How MacWhisper names the two texts in the file it exports. Its page doesn't say.

## Sources

Read on 1 January 2027: [Wispr
Flow](https://docs.wisprflow.ai/articles/8955301725-how-do-i-bulk-import-for-dictionary-and-snippets),
[MacWhisper](https://docs.macwhisper.com/article/37-find-and-replace-in-transcriptions),
[Superwhisper](https://superwhisper.com/docs/get-started/interface-vocabulary),
[Talon's community files](https://raw.githubusercontent.com/talonhub/community/main/core/vocabulary/vocabulary.py),
[AssemblyAI](https://www.assemblyai.com/docs/pre-recorded-audio/custom-spelling),
[FrequencyWords](https://github.com/hermitdave/FrequencyWords),
[MASSIVE](https://github.com/alexa/massive).
