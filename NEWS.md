# What changed

## Mike hears you better

It waits until you have finished, can hear with a larger speech model, and gives you control
of its screen when you ask.

### Mike lets you finish

- **Mike took you for finished too soon,** mostly when you said more than a few words. Now it
  waits longer the more you say. “Save” is as quick as it was.
- **Words that can't be all,** such as “Open the…”, get time for the rest to come.
- **Go on before Mike has done anything,** and it takes all of it as one command. The small
  microphone beside your words shows that it still listens, for 4 seconds at most.
- **You can talk for two minutes.** It was 15 seconds, also in the middle of a word.

### A speech model to choose

- **Hears with: Quick or Accurate,** in Mike Settings ▸ Listening. Quick is the one you have.
  Accurate is larger. In a test with 300 commands in Dutch and English it misheard about a
  quarter fewer, and it was ahead most in Dutch.
- **It takes more of your computer:** 1.5 GB of memory where Quick takes 0.6, and about 0.3 s
  more for each command. What you say stays on this computer with both.
- **Mike downloads it when you save** (1.4 GB), unless it is here already. Until then it hears
  with Quick. Mike Settings shows how far it is, with a button to stop.

### Take over by voice

- **“Give me control”** lets you use Mike's screen yourself, as Take Control does, and opens
  Mike's window if it is closed. “Your turn again” or “you can go on” gives it back. Both work
  without a model, in each of Mike's ten languages that you chose under “I speak” in Mike Settings.
- **A job waits while you have control.** Then it looks at the screen again before it goes on.
  Before, it kept trying, and each try cost a model call.
- **Waiting doesn't count for a job's time,** also when you paused it with “wait”.
- **A command that can't be done meanwhile** says so in your language, with what to say to give
  control back.

### Mike stays when Olo is upgraded

- **On computers with an ARM processor, such as Apple's, Mike could stop** when Deskbar started
  again, as it does when Olo is upgraded. Olo's compiler had put an instruction in Mike's window
  that those processors refuse. It is out, and a build that has it stops now. Mike for Olo
  2027.01.01 had it in its first release.

## Mike remembers what you tell it

Tell Mike something once, and it goes by that later. You see what it keeps when it keeps it,
and can take it back. All of it is in Mike's Memory, in the Mike menu.

### What you tell it

- **Say “remember that I like my mails short”,** or say it in passing: “I think purple is an
  ugly color”. Mike keeps your own words, with Undo beside them. When it uses them, “Went by …”
  is under the reply.
- **“Forget that I don't like purple”** takes it out, also of the journal. “Don't remember
  this” keeps the rest of the conversation out.
- What you say about your health, your beliefs, money or other people is kept only after
  “remember”, and a password never. A mail or a web page can't make Mike remember something.
- **Apps go by the names you use.** After “always use Thunderbird for email” or “remember that
  the sums are DeskCalc”, those words work without a model. When a model has found the same app
  for the same words twice, Mike asks whether to keep that name.
- **“Turn off the light”** works without a model when you have one app for a lamp and it can do
  that. So does “new private window in Firefox”.
- Mike uses the full name of your account on this computer in mails, letters and forms. Mike's
  Memory has a checkbox for it.
- The wishes you typed in Mike Settings ▸ Permissions are in Mike's Memory now, and work as
  they did.

### What you did together

- **Mike can keep a diary,** and asks you once. It has a short line for each thing you did, for a
  year, on this computer. Ask “what did we do last week?”, and Mike answers from the lines that
  fit, with the dates. When it finds nothing it says so, as you may have done it without Mike.
- **“Go back to that email”** goes to the last one you had in front, and so for a page, a file, an
  app or a word of the title. Mike opens it again if you closed it and it knows where it is.
- **“Let's continue where we left off on Friday”** opens the file or the page you worked on then,
  and Mike asks what is next. This needs the diary.

### What Mike hears

- **When you say something again** because Mike heard it wrong, and then it works, Mike asks
  whether to take the first for the second from now on.
- **Mike lets go of the microphone when it isn't listening.** It used to hold it all day, which
  kept a Bluetooth headset in call mode: music sounded as on a telephone, and the button on the
  headset didn't play or pause. Such a headset may need a second or more before it hears you.
  Mike shows that it waits, and its tone comes once you can speak.

### In the window and on its screen

- **“Hide it” hides a window,** and “undo that” brings it back. A model used to close it.
- **A table in a suggestion is drawn as a table,** in the window and on Mike's screen. The window
  shows a suggestion line for line, and says when it goes in as Markdown.
- **Which models** in Mike Settings has only those of the provider you chose. Compare With
  Others… has everyone's.
- Mike Settings is as tall as the tab you look at.

## Names Mike gets wrong, you put right once

- **Click a wrong word in the conversation** and say what you meant. From then on Mike
  puts it right before it does anything with your words. A word it corrected has a line
  under it, and a click says what was heard.
- **Mike Settings has a tab Words** with all the names Mike should know and what it hears
  instead. “Names I say”, which was in the tab Listening, is part of it now.
- **Import a list you have already,** from a dictation app or your team: text, a table or
  JSON, from a file or a web address. Mike works out how it is written and shows what it
  found before it keeps anything. It looks at a web address once a day.
- **Mike is careful with ordinary words.** If you have it correct “Show” to the name Shaw, “Show
  me the notes” still works. Words that steer Mike, such as “yes” and “stop”, are never
  corrected, whatever a list says.
- In a terminal `mike words` does the same.

## A service can speak for Mike

- Mike can speak with a voice of ElevenLabs or Gemini, through OpenRouter, or of
  OpenAI. **Mike Settings ▸ Speaking** compares how soon each begins and what a hundred
  replies cost, and lets you hear all of its voices. The voice on this computer is
  still the one Mike begins with, and it stays free.
- What Mike says aloud goes to the service you choose, also where it quotes a mail or a
  note. Through OpenRouter, Mike allows only services that keep none of it.
- When the service doesn't answer, or your budget is spent, the voice on this computer
  takes over in the middle of an answer. Mike shows why, and says so once.
- Those voices speak Chinese, Japanese and Korean too, which Mike had no voice for.
- What they cost counts in your budget. Mike's own fixed sentences are kept, so they
  are paid for once.
- Mike tells better which language a sentence is in. A short question in Dutch, such as
  “Hoeveel is 12 keer 8?”, no longer gets its answer in the English voice.

## You choose who Mike asks, and replies are drawn

Mike can ask OpenAI and others as well as Claude, and Mike Settings has a tab to choose.
Replies show as they are meant, with tables and lists, and a long one can be read whole.

### Who Mike asks

- Mike can ask OpenAI, OpenRouter, a ChatGPT account in Olo's Token Manager,
  Ollama on this computer, or a server of your own, as well as Claude. At OpenAI
  Mike asks GPT-6.1 Terra, which did about as well as Claude Haiku in
  our tests.
- **Mike Settings has a tab for it, Models.** It says who is ready, takes a key
  and tries it at once, and shows how each model did in Mike's own tests: how
  often it was right, how long it took and what it cost. See What Is Sent… shows
  Mike's screen as a model reads it. In a terminal `mike providers` does the
  same.
- The first command that needs a model has a button to choose one, and then a
  button to do that command after all.
- Longer jobs go to the one you choose too, if that is Claude or OpenAI: with the
  web, your own services and the screen, and within the same limits. Name another
  for jobs alone in `models.worker_provider`.
- **If you used Mike without a Claude key, through Token Manager, choose it
  once:** `mike settings set models.provider olo`. Mike used to go there by
  itself. Now it asks no one until you have chosen, and says so. With a key or
  sign-in for Claude and nothing chosen, nothing changes.
- When a model can't be asked, Mike says why in a sentence and in your
  language: the key is refused, the account has no credit left, the server is
  busy or can't be reached. The window has a button for what helps, and one to
  ask somebody else that once, if you have a second provider.
- Through OpenRouter Claude Haiku is as good and as fast as asked directly, and
  Gemini works as well. OpenRouter passes the screen's text on to the company
  that runs the model; Mike allows only those that don't train on it, and that
  keep it only to look for abuse, if at all. Mike Settings says so too.
- A model on this computer works too, with Ollama 0.13.3 or later. It is slower
  and wrong more often than the others; the README says how to set one up so that
  it has the room and the speed it can have.
- When an answer takes too long, or a model has too little room for what Mike
  sends, Mike says that, with a button for what helps.
- The conversation says which model answered. The foot of the window counts
  commands when there is nothing to pay for them.
- New settings take effect once the last command is over. They could wait until
  you gave the next one.
- A server that is busy is asked once more before Mike gives up.
- A job whose model stops before it has an answer says so. It used to say “Done.”
- A job can read a long document, mail or page whole. It used to see the first 80
  characters of a text, so “summarize this” took a minute of detours or failed.
- When one of its steps on the screen fails, a job looks again before it goes on.

### Your budgets count everything

- What a command spent and did is kept when it fails halfway, and Mike says
  what it had done by then. It used to forget both.
- Models reached with `MIKE_MODEL_BASE` count for your budgets now, at
  OpenAI's prices for its models. Calls through Olo's Token Manager are
  written down without a cost, as your subscription answers them.
- Replies that break off, or that you stop, count too, and so does the screen
  Mike sends ahead to Sonnet or Opus while you speak. Once a budget is spent,
  it no longer sends that.
- A model without a price counts at that of the dearest one Mike knows, which
  is now GPT-6 Astra: $10 a million tokens in and $50 out.
- Mike notices a sign-in from `ant auth login` by itself.
- MCP servers that Mike starts no longer see variables that begin with
  `OPENAI_` or `OPENROUTER_`, as they never saw your Anthropic key. Give one
  that needs such a variable its own, under `env` in the settings.
- A key in `MIKE_MODEL_KEY` goes only to an https address or to this computer.

### Services that say little about themselves

- Tell Mike what a service is for and how you use it: Mike Settings ▸ Services ▸
  Notes…. Longer jobs read it, after what the service says of itself.
- A job can read the documents a service offers, such as a guide to its tools.
  `mike mcp` lists them.

### Your answers and your language

- When you answer Mike's question and it can't make out what you said, it asks
  “Yes or no?” once more. It could take a short “yes” that the speech model gave
  no text for as silence, and start nothing.
- After you go from one language to another, Mike follows with your next
  command. It could go on in Dutch after a single command in Dutch.

### Replies with tables, lists and code

- Models write Markdown, and Mike showed its marks as they were. The conversation and
  Show Reply now draw it: headings, bold, lists, quotes, code, links and tables. A table
  that is too wide for the sidebar is a list there for each row.
- Mike no longer says the marks aloud (“asterisk asterisk”), nor a link's whole address. Of a
  table or code it says that it is on the screen.
- The card on Mike's screen draws bold, lists and code. For a table, say “show me the rest”.
- What Mike puts into your letter or mail has no marks, unless you ask for Markdown.
- Copy copies a reply without them too, and a table so that a spreadsheet takes it.

### Long replies

- Show Reply shows a long reply whole, over Mike's screen, when you can't see the
  conversation: in full screen, and with the sidebar put away. “Show me the rest” does it
  by voice.
- Of a long reply Mike says the first sentences aloud, and now also that the rest is on the
  screen. Say “read it out” or “read the rest” to hear more. It could stop at
  the “1.” of a list, right after saying what was in it.

### Smaller things

- A reply of several lines no longer has empty boxes in Mike's status line.
- Mike's window has a button Full Screen, at its foot. It was only in the View menu
  and under ⇧⌘F.
- `mike COMMAND --help` prints help. It used to run the command, and
  `mike listen --help` listened. A mistyped option ends `mike listen` too.

## Add your own services

- Mike Settings has a new tab, Services, with the MCP servers Mike's jobs can
  look things up in and change things in. Add one with its address or as a
  program Mike starts, sign in to it in your browser or give it a token, and
  remove it again. The list says whether each one answers.
- A token you type there is kept in a file only you can read.
- `mike mcp add`, `remove` and `check` do the same in a terminal.
- A job no longer hears of services you don't have.

## Where a menu inside a menu is

- “Where is Export?” now finds a menu inside another menu too, such as
  File ▸ Export in StyledEdit, without asking a model. Mike says where it is
  and puts a mark round it, as it did for commands.
- “Here is Save.” is now said in the language you asked in. It was always in
  English.

## Ten languages, a voice you choose, and a yes before Return sends

### Choose Mike's voice

- Mike has a new voice in English: an American man's, and brisker than before.
- Choose another in Mike Settings ▸ Speaking. There are thirty in seven
  languages, men's and women's, American and British for English. Each
  language you speak has its own.
- Listen lets you hear a voice before you choose it, and a slider sets how fast
  Mike speaks. The speed in the settings file did less than it said; now it
  does what it says.
- Mike fetches a voice you choose by itself (63 MB). Until it is there, one you
  already have speaks.

### Mike speaks ten languages

- The commands that need no model now work in German, French, Spanish, Italian,
  Portuguese, Chinese, Japanese and Korean too, besides English and Dutch: “Speichere
  das unter einem anderen Namen”, “ファイルを保存して”. So do yes, no, stop, undo and
  the other words that steer Mike.
- Mike's window, its settings and what it says itself are in Olo's
  language or in the one you speak. A yes or a no alone doesn't change the
  language it answers in.
- Choose your languages in Mike Settings ▸ Listening. Olo's own is on by
  itself.
- Mike speaks German, French, Spanish, Italian and Portuguese once you have
  picked a voice for them in Mike Settings ▸ Speaking. It has no voice for
  Chinese, Japanese and Korean yet and shows its answers in those.
- No native speaker has checked the words. If one is wrong or odd, please say so.
- “Open another file” no longer makes a new document.
- “Open disk calc” opens DeskCalc: two words may sound like one app.

### Mike asks before Return sends, and shows you where things are

- Mike asks before it presses Return where that may send a message or press a
  button such as Pay. It also asks before Share, Comment, Confirm and
  Transfer.
- What Mike asks about it now also knows in German, French, Spanish, Italian,
  Portuguese, Chinese, Japanese and Korean: “Papierkorb leeren” and “送信” wait
  for your yes as Send does.
- Ask “Where is Export?” and Mike puts a mark round it, and does nothing else.
  The mark leads you through the menus. Say “got it” to take it away.
- Tell Mike once what it should always keep to, such as “Use Thunderbird for
  email”, in Mike Settings ▸ Permissions.
- Apps under “Only looks in” are read and scrolled, and nothing else is done
  in them.
- A job can open an app itself. Ask for a summary in a draft email, and it
  opens your mail, starts the message and offers the text there. It used to ask
  you to do that.
- “Open Mail” is done at once while a job waits for your answer, and is no
  longer taken as the answer.
- A job uses a service you have connected, such as your tasks or calendar,
  before it clicks through an app.
- The README says what an Agent Screen doesn't protect you from, and how long
  Olo keeps its history.

## See what a job is doing, and more settings in the window

- While Mike works on a job, one line says what it is doing: the menu command
  it chooses, what it searches for, or in a few words what it is thinking
  about. When there is none of those, it names the step of its plan.
- On Mike's screen that line has a row of its own under the job's title.
- A job that waits for your answer says so there and in the window.
- “Stop” also ends a job that is asking you whether it may do something. It
  only took that as a “no” and went on.
- Mike Settings has tabs, and more to set: the languages you speak, names Mike
  should know, the apps it stays out of, what it asks you before, and a budget
  for a month and for a job. The rest is still in the settings file.

## Easier to interrupt

- While Mike's microphone is open, “stop” ends what it is saying, also when
  no work is running. It needs Olo's voice service to take Mike's own voice
  out of the microphone.
- Escape in Mike's window and a command you type end it too. In full screen
  Escape still goes back to the window.
- When Mike listens to anything, its name stops it while you are still
  speaking.

## Full screen in your display's own size

- In full screen Mike's screen has the size of your display, and is just as
  sharp. Back in the window it is 1440×900 again, and windows that would
  stick out are moved in.
- A screen that is already running keeps its size until you stop and start
  it once, in the Screen menu above it.
- What Mike listens to is chosen in one menu, in place of three buttons.

## The first Mike

Say what to do, and an Olo screen does it. Mike listens on your own computer,
to a shortcut or to its name, and shows what it does in its window.
