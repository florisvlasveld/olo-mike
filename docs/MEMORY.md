# What Mike remembers: a plan

Written on 1 January 2027, before anything was built. All of its [stages](#stages) are done
since that day, and they say what came out otherwise. Floris asked that day for a memory,
short and long, that costs next to no time or tokens. It is stage 18 of
[the plan for providers](PROVIDERS.md#stages).

## In short

- Mike remembers what you tell it, which app or thing you mean by a word, what you did
  together, and what you had in hand a moment ago. These are four small memories, as each
  is used in another way.
- An ordinary command never waits for an extra model call because of it. Much of it works
  without any model.
- Only your own words make Mike remember something. A mail or a web page can't.
- You see what it notes, when it notes it, and can undo that. Everything is in one window.
- It is kept in plain files on this computer. What Mike uses for a command goes to the
  model you chose, with that command.
- Mike gets its own memory. The ones that exist want a server, a database or a model call
  for each thing they store.

## The four memories

| | For example | When it is looked at | Kept |
| --- | --- | --- | --- |
| **Names** | “the lamp” is the lamp app, “email” is Thunderbird, “my regular browser” | Before any model, with each command | Until you remove it |
| **What you told Mike** | “I think purple is an ugly color” | With a command it has to do with, and with each job | Until you remove it |
| **The diary** | “We made the slides for the spring meeting” | When you ask about the past | A year |
| **At hand** | The mail you just had open | When you go back to something | Until Mike quits |

What Mike had before: the last 8 exchanges, until ten minutes after the last command;
standing wishes, which the person typed in Mike Settings (`act.instructions`); and the
journal. Mike looks in that for one thing only: whether a model found the same app for the
same words before.

### Names

- A name stands for an app, something an app can do, a connected service, a folder or a
  web address. Nothing else, and it has to exist on this computer.
- **Most need no memory.** An app says in its desktop entry what it is for (`Keywords`,
  such as “light” and “lamp”) and what it can do at once (`Actions`). With them “turn off
  the light” works the first time, without a model. On one computer 112 of 347 entries had
  keywords, and 25 had actions.
- **Keywords never open an app.** Many are ordinary words, such as “new”, “time” and
  “door”, and “open the image” is no wish for an image viewer. They count only for turning
  something on or off, and for the other things an app can do at once.
- Of two apps that answer to a word, the one you named wins. If you named neither, the
  model decides. (The one you used last counts since stage 5.)
- “My regular browser” is the one you call so, else the browser open on Mike's screen,
  else Olo's Chrome.
- An action goes past the guard by its name, as a button does. “Undo that” after Turn Off
  is Turn On; any other action Mike can't take back, and it says so.
- **You give a name** by saying so: “remember that the lamp is Key Light”, “always use
  Thunderbird for email”. What you say in passing counts only where the app says itself
  that it is for that, or where it is a thing every desktop has an app for: “the lamp is
  Key Light”, but not “the problem is Slack”.
- By voice a name can only stand for an app. What an app does at once, a folder, a file, a
  web address or a connected service goes through the window, or through `mike memory name`.
  Of a service only the model hears, as no command can open one.
- The model hears of a name only when it is in your words, and of what an app can do only
  when the app and the action are.
- **A second try teaches Mike what it hears wrong.** “Clothes the tap” comes to nothing, you
  say it again, and “Close the tab” works. The two sound alike, so Mike asks once whether to
  take the first for the second from now on. Only a yes keeps it, as a
  [correction](CORRECTIONS.md#a-whole-command) that counts when it is all you say. Floris
  asked for it after a conversation in which the same command was misheard twice.
- **Mike suggests a name itself.** A model works out that “the music thing” is your music app.
  The second time it does, Mike asks: “For “music thing”, always use Cassette?” After a yes it
  takes no model any more. A phrase can be a name too: “good night” for the lamp's Turn Off.
  It asks once, and a no holds.

### What you told Mike

- **“Remember …”** is noted in your own words, with the date.
- **An opinion in passing** is noted too, if it is about you, said to Mike, and would change
  how Mike does something later. “I love this song” isn't. Floris agreed to this on
  1 January 2027.
- **Only after “remember”:** what you say about your health, your beliefs or money, or about
  someone else.
- **Never:** passwords, codes and card numbers. Mike says that the password manager is the
  place for them.
- **Changing your mind** replaces the old one. Mike never keeps two that disagree.
- **“Forget that I don't like purple”** removes it. “Forget that”, and nothing more, still
  starts a new conversation.

**“Remember” often means “remind me”.** In 16,521 public requests to an assistant
([MASSIVE](https://github.com/alexa/massive), English), 19 begin with it. 10 of those are for
once, like “Remember to send the presentation at one”. Those go to To-Do, and Mike says so.
“Don't forget …” is the same. Of the 9 that are to last, most say “this song” or “this
email”: then Mike shows what it takes “this” to be, and asks before it keeps it.

### Your name

Added on 1 January 2027, when Floris asked whether Mike knew theirs. It didn't.

- Mike takes the full name from your account on this computer. Another name, or none, is a
  setting (`memory.name`), and Mike's Memory has a checkbox for it that shows the name.
- A model hears of it only when what you say or what is in front is about a mail, a letter or
  a form, as it goes to whoever runs that model. It is for signing and filling in, not for
  calling you by it.
- What you tell Mike yourself, such as “remember that my name is Robin”, comes first.

### The diary

- One line for each thing you ask: when, what you said, what came of it in Mike's own closing
  words, and the apps, files and pages it was about. How a job ended goes with the line it
  began with. Mike writes it from what it has already, so it takes no model call. (The plan was
  one entry for each conversation. Lines are easier to find and to take out, and each says which
  conversation it is of.)
- Scrolling, volume and going from window to window aren't in it. What was in front then is,
  once for each conversation: a name without words.
- Nor is anything with a password or a code in it, of a private window of a browser, or of an
  app that Mike stays out of.
- It is kept for a year, and the journal for 30 days as now.
- **Questions about the past** take one extra call: the model says what to look for and
  between which days, Mike looks here, and the model answers from what was found. The model can
  look for words in both your languages at once. It gets the lines that fit best, with the rest
  of those conversations: 50 lines and 8,000 characters at most.
- The models are told today's date, which they weren't before. They need it for “Friday” and
  “last week”.
- **Mike gives the date** of what it found. If it finds nothing, it says that it has nothing
  about it. “Did we order that present for Robin?” is never answered with “no”, as you may have
  ordered it without Mike. It offers to look in your mail instead.

### At hand

- The last 20 things you had in front of you with Mike: the window, its title, and the
  page or file if Mike can tell.
- “Back to that email” goes to the last mail you had in front, and so for a page, a file, an app
  or a word of the title. The newest that fits is meant, and no model is asked. If nothing fits,
  the model gets the list, and picks.
- If the window is gone, Mike opens the thing again, where it knows how: a page by its address,
  a file by where it is. An address is kept without what signs somebody in.
- It is only in memory, and gone when Mike quits. “Don't remember this” empties it too.

## Time, tokens and being right

What it may cost at most, as set beforehand, and what came out:

| | Limit | Measured |
| --- | --- | --- |
| A command without a model | 1 ms more | [0.05 ms more](MEASURED.md#names) |
| A command with a model | No extra call, and 300 tokens more at most | No extra call, and [about 100 tokens](MEASURED.md#what-you-told-mike) when something fits. The tools are about 800 more by estimate, mostly read from the provider's cache |
| A question about the past | One call more | One more, and two in [2 of 9](MEASURED.md#going-back) tries to go on with something |
| Noting something | No extra call: the model that does the command notes it along the way | No extra call |
| The [commands with known answers](MEASURED.md#the-model-path-which-claude) | As many right with 300 memories that don't matter as with none | With [five beside them](MEASURED.md#what-real-models-note), which is the most a command gets: 98 of 121 and 100 without for Haiku, 97 and 97 for Terra |

300 tokens more cost $0.00003 with Haiku 5.5. Being distracted is the greater danger. In
[OP-Bench](https://arxiv.org/html/2601.13722v1) every setup with a memory did worse than the
same assistant without one, by 26 to 61%, on a test of bringing up what doesn't matter. In
[PersistBench](https://arxiv.org/html/2602.01146) a strict filter cured most of that, but then
97% of the cases where a memory would have helped went wrong.

So Mike chooses like this:

- **Names** never go to a model as memories. They are worked out here.
- **A command** gets at most 5 of the things you told Mike: those that share a word with it,
  or are about the app in front.
- **Words that aren't shared** are the hard part: “make this slide look better” has no
  “purple” in it. So when something is noted, the model also gives a few words for when it
  matters (colors, slides, design), in the languages you speak. These are for matching alone,
  and no model sees them again.
- **A job** gets up to 30, as it has the time, and more often makes something where your taste
  counts.

**No database.** Going through 40,000 made-up diary lines (9.9 MB, about 100 a day for a
year) for three words took 7 ms: the median of 21 runs, twice, on 1 January 2027, with a
throwaway Rust program, outside Mike. Embeddings are left out until the tests show that
words alone miss too much.

## What must hold

1. **Only your words make a memory.** What is noted is what you said, word for word, and Mike
   checks in code that you said it. The worker, which reads mail and web pages, can't note
   anything. In [a study of this](https://arxiv.org/html/2606.04329) planted instructions got
   into the memory of two agents half the time, and the filters it tried missed many.
2. **Nothing in passing with an open microphone** that listens to everything. It may be
   somebody else talking.
3. **A memory is never a yes.** The guard asks as it does now.
4. **The diary is data.** A window's title or a page's name in it can come from a stranger. It
   goes to the model as such, as the screen does.
5. **Forgetting is real.** The words also go from the diary and the journal, wherever that
   memory was made, used or quoted. When the diary has other lines about the same thing, Mike
   says how many, and asks whether those are to go too. A line taken out of the diary also goes
   from the journal, with each answer that was given from it. Numbers stay, for the
   budget. What a provider keeps of earlier commands is up to
   that provider.
6. **Apps Mike stays out of** (`act.never_in`) are in none of the four.

## On and off

- **What I tell Mike:** on from the start.
- **What we did:** Mike asks once, in its window after three commands, or aloud the first time
  you ask about the past. Until you say yes there is no diary.
- **“Don't remember this”:** for the rest of the conversation nothing is noted or kept in the
  diary, and the journal gets the numbers only.
- Turned off, Mike neither notes nor uses anything. What is there stays until you remove it.

## What it is like

Floris chose this from pictures on 1 January 2027:

- **A window of its own,** Mike's Memory, from the menu and from Mike Settings, which has
  seven tabs already. It has two tabs, What You Told Mike and What We Did, with a field to
  search. Both look like pages of a diary, not like tables. What you told Mike can be
  changed and removed there.
- **In the conversation,** a quiet line when something is noted: “Noted: I think purple is
  an ugly color”, with Undo.
- **“Went by …”** is under every reply for which Mike used something you told it. Not for
  names: what Mike opened shows that already.
- **The wishes typed in Mike Settings** become part of this list, as Names I say became
  part of Words. The setting in the file keeps working.

## Why not one that exists

| | What it wants |
| --- | --- |
| [Mem0](https://github.com/mem0ai/mem0) | Python or Node, a store for vectors, and a model call for each thing it stores |
| [Graphiti](https://github.com/getzep/graphiti) | Python, a graph database, and several calls for each thing |
| [Letta](https://github.com/letta-ai/letta) | A server that runs the whole agent |
| [Claude's memory tool](https://platform.claude.com/docs/en/agents-and-tools/tool-use/memory-tool) | Claude only. It looks in its files before each task, which would be a call more |
| [The MCP memory server](https://github.com/modelcontextprotocol/servers/tree/main/src/memory) | Node, and a model that calls it each time |

Simple ways do well besides. [SmartSearch](https://arxiv.org/html/2603.15599) searches the
plain text of old conversations, without a model to store or to search, and reports 88 to
93% on two tests that are much used. It finds that putting the best on top matters more
than structure. In [one comparison](https://arxiv.org/html/2602.19320) an elaborate system
took 32 seconds a turn.

Who has a memory elsewhere can connect it as an MCP server, and jobs can use it, as now.

## How it is built

- **Kept in** `~/.local/share/mike/memory/`, readable by you alone: `told.json` with the names
  and what you told Mike, and `diary.jsonl`. At hand is never written down.
- **One place for the rules:** `mike-core` notes, finds and forgets. The window asks it to
  (`mike memory`), as it does for corrections.
- **Three tools for the operator:** `remember`, `forget` and `recall`. They make each request
  about 800 tokens longer by estimate, most of the time read from the provider's cache.
  `recall` is there without a diary too: that is how Mike knows to ask for one, or to say that
  it has none.
- **“Forget that …”** never needs a model when it is clear what is meant. **“Remember …”**
  does without one only when there is nobody to ask, or when the model doesn't answer: the
  words for when it matters come from a model.
- **What a model went by** it says with a number at the end of its words, which Mike takes
  out and shows as “Went by …”.
- **The journal** says which memories a command was given and which it went by, so a wrong one
  can be found.

## Stages

Each ends in a commit.

1. **Pictures:** Mike's Memory, the line in the conversation, the question about the
   diary, and an answer about the past. Done on 1 January 2027.
2. **Names:** keywords and actions of apps, and the names you give. Done on 1 January 2027
   ([measured](MEASURED.md#names)): in `src/told.rs`, with `mike memory` and the setting
   `memory.told`. Mike notes, uses, undoes and forgets a name without a model, in all its
   languages. The line with Undo in the conversation comes with the window, in stage 3.
   Until then “undo that” does it.
3. **What you told Mike:** noting, choosing, forgetting, and the window for it. Done on
   1 January 2027 ([measured](MEASURED.md#what-you-told-mike)): in `src/memo.rs`, with a
   test in which a mail and a web page try to get something remembered. The window has one
   page until the diary comes, and then the two tabs. Learning from a second try
   (`src/again.rs`, [measured](MEASURED.md#a-second-try)), “Hide it” and your name
   (`src/person.rs`, [measured](MEASURED.md#your-name)) came after it, on the same day.
4. **The diary:** writing it, asking about it, its switch, and forgetting there too. Done on
   1 January 2027 ([measured](MEASURED.md#the-diary)): in `src/diary.rs`, with the two tabs in
   Mike's Memory. Three real models were asked about a made-up one: they look in it when they
   should, and none said that something didn't happen.
5. **Going back:** what is at hand, which of two apps you used last, and “let's continue
   where we left off on Friday”, which opens the files and pages again. Done on 1 January 2027
   ([measured](MEASURED.md#going-back)), in `src/hand.rs`.
6. **Mike suggests a name itself:** “Shall I always use this app for the lamp?”, when a
   model found the same way more than once. Done on 1 January 2027
   ([measured](MEASURED.md#names-mike-suggests)), in `src/ways.rs`.
7. **The README,** DESIGN.md, MEASURED.md and NEWS.md. A release takes the first part of
   NEWS.md alone, so all of this goes in one part, with “Hide it” and the tables. Done on
   1 January 2027, with two pictures of Mike's Memory (`tools/pictures memory`).

The tests use stand-in servers. Whether real models note the right things was tried once at the
end of stage 3, with made-up sentences and after a yes to what it might cost
([measured](MEASURED.md#what-real-models-note)).

Not now: playing back a whole task that went well.
[EchoPath](https://neurips.cc/virtual/2026/165722) reports over 90% fewer tokens with
that, and about 60% less time. It is the largest gain of all these, but a playback that
goes wrong clicks the wrong things. The names come first.

## Not known yet

- Which file a window shows. For a page Chrome gives the address, but Olo's apps tell only the
  title. Mike looks for a file of that name, and when there are more it asks which one. It would
  be surer if Olo told where a window's file is.
- Whether the words for when something matters are enough, or embeddings are needed after all.
- How “this song” and “this email” are best kept.

## Sources

Read on 1 January 2027, the papers in part. Most figures are the authors' own, and no
two tests are alike. [ConvoMem](https://arxiv.org/html/2511.10523v1), which finds that giving the
model everything works best for the first 30 conversations, was read too. The rest is linked
where it is used.
