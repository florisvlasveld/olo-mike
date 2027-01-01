# Choosing who Mike asks: a plan

Written on 31 December 2026, before anything was built. It covers OpenAI and
other providers beside Claude, how the person chooses one, and what that is
like to use. Floris settled the open choices the same day
([Decided](#decided)).

## In short

- Mike speaks two APIs and no more: Anthropic's Messages API and OpenAI's
  Responses API. The second also reaches OpenRouter, Ollama and, later, the
  API accounts Olo is planning.
- Commands can go to any of them, jobs to Claude or OpenAI.
- The person sees one question, “Who may Mike ask?”, and it comes when a
  command first needs a model. They paste a key, see it work, and Mike does
  what they had asked. The one choice covers commands and jobs.
- Mike never moves to another company by itself, and asks no one until
  somebody has been chosen.
- The window comes when OpenAI can do jobs too, not before.
- Costs came first: the budgets didn't count the OpenAI path at all.

## How it is now

Read from the code on 31 December 2026, before stage 1; nothing here was run.
Points 1 to 4 and 6 to 9 are mended since, and half of 5
([Stages](#stages)).

| | Commands (the operator) | Jobs (the worker) |
| --- | --- | --- |
| Claude | yes | yes |
| Responses API | yes, `gpt-6-luna` through Token Manager's Codex accounts, or `MIKE_MODEL_BASE` and `MIKE_MODEL_KEY` | no |

What is missing or wrong on the Responses path:

1. **It records no tokens and no cost** (`brain.rs`, `Brain::run`), so `mike
   cost` and the budgets don't see it. With a paid key, nothing would stop it.
2. **It has only met stand-in servers.** `docs/MEASURED.md` has no figure for
   any model but Claude's, and `mike eval` can only ask Claude.
3. **Each command opens a new connection** (`agent` is made for each run).
   That was fine for Token Manager on this computer. A server far away needs
   one that stays open, as Claude's does.
4. **It doesn't try again** when a server is busy (429, 503). Olo's own AI
   features do.
5. **Its key can only be a variable**, and Mike Settings shows nothing of
   models or keys.

What concerns both:

6. **A command that fails halfway loses its costs and its actions.** When the
   third call fails, the journal hears nothing of the first two or of what
   they did.
7. **Without a Claude key Mike goes to OpenAI unasked**, when Token Manager has
   a Codex account. Without either, the person gets an error with an address
   in it.
8. **An `ant auth login` sign-in probably isn't noticed.** The README says it is
   enough, but `claude::has_credential` looks only for variables and the key
   file. Commands would go to OpenAI while jobs go to Claude.
9. **A handed-over job fails without Claude**, after Mike has taken it on.
   The MCP servers don't connect either, as they run on Claude's session
   (`Live::new` in `main.rs`).

What already holds for every provider: the tools, the guard, the person's yes,
and `act.never_in` are in Mike's own code, not in the model.

## Which providers

| Provider | How | Commands | Jobs | Why |
| --- | --- | --- | --- | --- |
| Claude | as now | yes | yes | the only one measured |
| OpenAI | Responses API, own key | yes | yes | the most likely second key |
| Token Manager's ChatGPT accounts | Responses API, no key | yes | to be tried | what Olo's own AI features use |
| OpenRouter | Responses API, own key | yes | no | one key for many makers' models, Gemini's too |
| Ollama | Responses API, no key | yes | no | nothing leaves the computer |
| Any other address | Responses API | yes | no | for people who know what they want |

Jobs need a web search with its sources and a search among many tools.
Ollama doesn't fully support either, and for OpenRouter it wasn't tried.

Price is no reason to change: GPT-6 Luna costs what Haiku 5.5 does ($0.10 a
million tokens in, $0.50 out), and Terra, which Mike asks since stage 4, ten
times that for each token. The reasons are the key people already have,
and models on their own computer.

**Gemini directly: no.** Google documents only Chat Completions for its
OpenAI-compatible address. That would be a third API for Mike to speak, for
models OpenRouter also has.

**A model on this computer: allowed, not promised.** Tried in stage 9
(docs/MEASURED.md). To know:

- Ollama gives a model 4,096 tokens of context when the graphics memory is
  under 24 GiB, and its OpenAI-compatible API can't ask for more. A command of
  several steps grows to between 5,000 and 10,000, and Ollama turns away what
  doesn't fit. So it must be raised in Ollama itself, or in a model made from the
  one downloaded. Mike says so when it meets it, and Try It says it beforehand.
- On this laptop's processor a small model takes four to ten seconds for a step,
  once it has read the instructions, and is wrong far more often than Haiku.
- Olo keeps a processor for itself, and Ollama starts a thread for each core there
  is. With one too many it wrote less than a token a second, and 26 with seven.
  [FOR-OLO.md](FOR-OLO.md) says what Olo could do about it.
- The `llama-server` installed on this laptop seems to have no Responses API yet.

## Olo's part

Olo has nothing Mike can use for this today. Preferences ▸ AI chooses among
OpenAI's models for Olo's own features, and Token Manager holds Claude and
ChatGPT subscriptions.

It is coming: Ben approved API accounts in Token Manager for any
OpenAI-compatible provider
([benmyles/olo#233](https://github.com/benmyles/olo/issues/233)). Each has an
address of its own, a key from the password manager, a default model, prices,
budgets and a test button. It waits for the next release, and there was no code
for it on 30 December 2026.

So Mike gets a small version of its own, shaped so that an Olo account fits in
later as one more provider with an address and no key. Mike won't build what
Olo will do better: a password manager's picker, a budget for each account,
request parameters, a list of ten presets.

Mike keeps away from the Claude sign-ins in Token Manager, as
[DESIGN.md](DESIGN.md) says: those are for Claude Code.

## What it is like to use

Rules for all of it:

- **Nothing before it is needed.** No set-up at the first start. Much of what
  people say needs no model, and Mike should show that first.
- **People choose who, not how.** The usual way has no “API”, “endpoint” or
  “base URL” in it.
- **What was said is never lost.** Whatever goes wrong, the words stay, with a
  button to try them again.
- **Where the screen's text goes is said before it goes there.**
- **Quiet when it works.** One word in a line that is already there.

### The first command that needs a model

Today this ends in an error. Instead, the conversation shows:

> **Write a nicer opening line.**
> I can't work this one out by myself. Choose who I may ask, and I'll do it.
> [Choose…]

Mike says aloud, once: “I need a model for that one. The choice is in my
window.” After that it only shows it.

When a provider is ready, the same entry offers **Do It Now**. It doesn't start
by itself, as the person may be somewhere else by then.

### Choosing

Mike Settings gets a tab, Models, after Speaking (the figures are examples):

```
 Mike does much by itself. For the rest it asks a model.

 ┌───────────────────────────┬──────────────────────┐
 │ Who                       │ State                │
 ├───────────────────────────┼──────────────────────┤
 │ Claude                    │ Ready                │
 │ OpenAI                    │ Ready                │
 │ ChatGPT, in Token Manager │ No account there     │
 │ Ollama, on this computer  │ Not running          │
 └───────────────────────────┴──────────────────────┘
 [ Add a Key… ]  [ Remove… ]  [ Try It ]

 Mike asks:  [ OpenAI ▾ ]     This week: 41 commands, $0.04, usually 0.9 s
             Does what Mike can't work out by itself, such as “make this
             sound friendlier”.
             [ ] Another for jobs
                 A job takes several steps, such as looking something up and
                 writing a mail about it.
 ▸ Which models

 What is on Mike's screen goes to OpenAI with each command that needs a
 model. A job also sends what it finds in your services.
 See What Is Sent…
```

- **One choice sets both**, with a good model for each. “Another for jobs”
  unfolds a second menu, for OpenAI with commands and Claude with jobs, say.
  When the one chosen can't do jobs (Ollama), the second menu is there by
  itself, and says why.
- **What the two choices mean is under them**, in a dim line, as in Olo's own
  settings and Mike's other tabs. Floris asked whether an info icon with a
  bubble would do it. Olo has none, and the words would be hidden from whoever
  needs them.
- **Which models** is folded. Open, it has the models for commands and those
  for jobs, with how each did in Mike's own tests ([below](#comparing-models)).
- **What is there already comes first.** Mike looks for keys in its
  environment, asks Token Manager whether it has a ChatGPT account, and looks
  whether Ollama runs. It asks only this computer, and servers the person added
  for the models they have.
- **The line under the menu is the person's own**, from the journal: how many
  commands, what they cost and how long they usually took. Until there are any
  it isn't there.
- **The menus name models as people do** (“Claude Haiku 5.5”), with the ones
  Mike was measured with first. “Other…” takes any name.
- **The line about where the text goes** changes the moment another provider is
  chosen, before Save. With two providers it names both, each with what it
  gets.
- **See What Is Sent…** shows the screen as the model reads it, which `mike
  screen` prints today. It answers the question better than a promise does.

### Comparing models

Which models shows what Mike's tests found, and nothing else. Since 1 January 2027 it lists
only the models of who was chosen in the menus above, as Floris expected of it. Everyone's are
beside each other, as below but with nothing to choose, in a window of their own behind
“Compare With Others…”:

```
 For commands:                 Tasks right   Time for a task   100 tasks cost
 (•) Claude Haiku 5.5            24 of 24         6.4 s            $0.10
 ( ) GPT-6.1 Terra  OpenAI       24 of 24         5.6 s            $0.27
 ( ) GPT-6 Luna  OpenAI          16 of 24         2.7 s            $0.04
 ( ) Other…                      not measured

 From Mike's own tests, 31 December 2026.
```

- **How often it is right comes first.** By speed and cost alone Luna would look
  best, and it got a third of the tasks wrong.
- **What a hundred tasks cost**, as nobody can weigh $0.0004.
- **Counts, not percentages or stars.** “16 of 24” shows how small the test was.
- **The person's own figures aren't among them.** Mike knows what their commands
  cost and how long they took, not whether they were right, and they were other
  commands.
- **Nothing made up.** A model that wasn't tested says “not measured”.
- **One source.** The tests write a small file that comes with Mike, and the
  window reads it, so each figure has a date and was measured.
- Jobs get the same, from stage 7:

```
 For jobs:                     Jobs right    Time for a job    10 jobs cost
 (•) Claude Sonnet 5.6           6 of 6           7.8 s            $0.43
 ( ) GPT-6.1 Terra  OpenAI       6 of 6          14.8 s            $0.20
 ( ) GPT-6.1 Sol  OpenAI         6 of 6          16.6 s            $0.39
```

- No larger charts: people choose once and rarely look again. The Budget tab may
  have one bar for today and one for this month.

Floris saw it in pictures on 31 December 2026, with bars for time and cost, with
the numbers alone, and with a bar for how often it is right, and chose the
numbers alone for now. The rest of the Models tab and Add a Key are approved as
they were drawn.

### Adding a key

One field: “Paste a key”. Mike sees whose it is from how it begins (`sk-ant-`,
`sk-or-`, `sk-`) and says so: “This is an OpenAI key.” It tries the key at
once and answers in place: “It works. OpenAI answered in 0.9 s.” Under the
field, **Get a Key…** opens the provider's own page, and **Another Address…**
unfolds the field for one.

The key is kept in a file only the person can read. It is never shown again,
not even in part.

### Try It

Try It sends a made-up screen, never the person's, and shows what came of it:

> “Make this bold.” OpenAI chose Font ▸ Bold in 0.9 s, for $0.0002.

It is a real check, as the model has to use Mike's tools to pass. And it lets
the person feel how quick a provider is before they choose it.

### Day to day

The conversation already has a line like “10:53 PM, 0.3 s, no model”. A command
that asked one says who: “10:54 PM, 1.1 s, Claude Haiku 5.5”.

The foot of the window has “Today: $0.12 of $2.00”. With a subscription or a
model on this computer there is nothing to pay for each command, so it says
“Today: 14 commands asked ChatGPT”.

### When something is wrong

Each has one sentence without a status code, and one button:

| What happened | Mike says | Button |
| --- | --- | --- |
| The key is refused | OpenAI doesn't take this key any more. | New Key… |
| No credit | Your OpenAI account has no credit left. | Open Billing… |
| Too busy, after one more try | OpenAI asks me to wait a little. | Try Again |
| No network | I can't reach OpenAI. What I can do by myself still works. | Try Again |
| Ollama is off | Ollama isn't running on this computer. | Try Again |
| No whole answer in time | Ollama took too long to answer. | Try Again |
| The conversation doesn't fit | Ollama gives this model too little room for all I send. | Show How… |
| Unknown model | OpenAI has no model called “…”. | Choose… |
| Only companies that keep it | OpenRouter has no company for “…” that promises not to keep what I send. | Choose… |
| Nobody for jobs | This is a longer job, and Ollama can't do those with me. | Choose… |

With a second provider set up there is one more button, “Ask Claude Instead”,
for that command alone. The whole error is in the journal.

### How we know it is good

- With a key on the clipboard, from the first command that needs a model to
  that command done takes less than a minute and four clicks. (As built: Choose…,
  Add a Key…, Save and Do It Now, with Enter for Add. With the mouse alone it is
  five.)
- Floris does it once from nothing, without reading the README.
- Pictures of the tab, the card and the errors come before the code for them.

## How it is built

### Settings

```toml
[models]
provider = "openai"               # commands and jobs
worker_provider = "claude"        # only when jobs go to another
operator = "gpt-6.1-sol"          # only when it isn't the provider's usual one

[providers.openai]                # only what differs from the default
key_file = "~/.config/mike/keys/openai"

[providers.desk]                  # one of the person's own
url = "http://192.168.1.20:8080"
free = true                       # nothing to pay for each call
```

| Built in | Address | Key | What it costs |
| --- | --- | --- | --- |
| `claude` | Anthropic's | as now | Mike's price table |
| `openai` | `https://api.openai.com` | `OPENAI_API_KEY`, else its file | Mike's price table |
| `openrouter` | `https://openrouter.ai/api` | `OPENROUTER_API_KEY`, else its file | what each reply says |
| `olo` | `http://127.0.0.1:17891/codex` | none | nothing for each call |
| `ollama` | `http://127.0.0.1:11434` | none | nothing |

- `provider` decides, not the model's name: OpenRouter calls Claude's models
  `anthropic/…`, so a name that begins with `claude-` says too little. Without
  it, a chosen model's name decides as it does now, so that settings people
  have keep working. A Claude key that is there with nothing else chosen
  counts as choosing Claude, as today.
- Each provider has a usual model for commands and one for jobs, so changing
  `provider` alone is enough. The defaults in `Models` become “the provider's
  usual one”.
- `MIKE_MODEL_BASE`, `MIKE_MODEL_KEY` and `models.responses_url` keep working
  as a provider without a name. `MIKE_PROVIDER` is new.
- An address may end in `/v1` or not, as people paste both.

### Costs

- Read `usage` from `response.completed`, and from `response.incomplete`, which
  is billed too.
- OpenAI's `input_tokens` includes what came from the cache
  (`input_tokens_details.cached_tokens`) and what went in it
  (`cache_write_tokens`). Mike counts these apart, so they are taken off. The
  docs only show this in an example. The first real reply agrees (31 December
  2026): 2,680 tokens in, of which 2,677 went in the cache.
- What a call cost is the first of: what the reply says (OpenRouter's
  `usage.cost`), the person's `[prices]`, Mike's table, the dearest model's
  price. A call is never counted as free unless its provider is.
- Mike's table gets OpenAI's prices, in dollars a million tokens as read on 31
  December 2026:

  | Model | In | From the cache | Into the cache | Out |
  | --- | --- | --- | --- | --- |
  | `gpt-6-luna` | 0.10 | 0.01 | 0.125 | 0.50 |
  | `gpt-6.1-terra` | 1.00 | 0.05 | 1.25 | 5.00 |
  | `gpt-6.1-sol` | 2.00 | 0.10 | 2.50 | 10.00 |
  | `gpt-6-astra` | 10.00 | 1.00 | 12.50 | 50.00 |

  Astra is then the dearest, so a model without a price counts at $10 and $50
  where it was $4 and $20.
- Token Manager's calls are marked free in the journal, with their tokens.

### Keys and privacy

- A key goes only to an `https` address or to this computer.
- Key files are refused when others can read them, as the Anthropic one is.
- `settings::held_secrets` learns every provider's key, so none reaches a log.
  `KEPT_FROM_SERVERS` in `mike-mcp` gets `OPENAI_` and `OPENROUTER_`, so no MCP
  server sees them.
- The window gives a key to `mike providers add` on its input, never on a
  command line, as `mike mcp add` does.
- Every request says `store: false`. OpenAI still keeps what is sent for up to
  30 days to look for abuse, and says it doesn't train on it by default.

### Models that differ

- Luna can be told not to think (`none`), as Haiku can, and so can Terra. Sol
  can't. `operator_thinking = false` sends that where a model takes it. Which
  is better for Mike, `none` or `low`, is for the comparison to say.
- Mike sends `xhigh` where `max` is asked, except to one model. OpenAI's pages
  now say Luna, Terra and Sol take `max` (stage 3).
- `strict` tools, `include` and `prompt_cache_key` aren't on Ollama's list of
  what it takes. It takes them without a word, and its calls came whole and
  right (stage 9). It can be told not to think, which Mike does unless the
  person says otherwise: thinking cost 87 to 506 tokens a command, at 26 a
  second.
- OpenRouter takes all the fields Mike sends, also `strict` and `include`, with
  models of Anthropic, OpenAI and Google, and calls came whole and right (stage
  9). Haiku and Terra can be asked not to think. Gemini 3.5 to 3.8 Flash refuse a
  request that says so, and Mike then asks again with thinking. Gemini's sealed
  thoughts go back with each step, as OpenAI's do.
- Claude's models at OpenRouter get `cache_control`, as they keep nothing
  otherwise.
- OpenRouter passes what it gets on to a company that runs the model, and unless
  told otherwise also to one that keeps it or trains on it. Mike sends
  `data_collection: "deny"` and `zdr: true`, as Floris decided on 31 December 2026.
  Under the second a company may still keep things to look for abuse, and OpenAI
  and Google may. Claude's models are run by Google and Amazon then. The price and
  the time stay the same. 224 of the 434 models with tools have such a company.
  The Models tab says where the text goes.

### Jobs with either

`worker.rs` was written in Anthropic's types throughout: the request, the reply,
the results of tools and the words a person adds meanwhile. What a job does
with them (limits, questions, suggestions, the guard, undo) has nothing to do
with who answers.

So the part that talks moved out (stage 5), behind one interface with two
makers:

- It is given the instructions, the tools and the first message. It sends, and
  gives back what the job acts on: the tool calls, the words, why the reply
  ended, tokens and searches. Then it takes the tools' results and what the
  person added.
- **It keeps the conversation itself, in its own API's shape.** A model's sealed
  thinking and its searches have to go back as they came, and the job never
  needs to look in them.
- While a reply comes in, it tells the same three things as now (`Heard`): a
  title, a search, a search done.

| What a job uses | Claude | OpenAI |
| --- | --- | --- |
| Web search | `web_search_20250305`, `max_uses` | `web_search`, $10 a 1,000 as well; `max_tool_calls` for each reply, and the tool left out once the job's searches are used up |
| Sources | citations | `url_citation` |
| Finding a tool among many | BM25 search, `defer_loading` | `tool_search`, `defer_loading` |
| What it thinks about, for the line | thinking titles | summaries (`reasoning.summary`), which may need a verified account; else the step of the plan, as now |
| Cache | marked in the request | by itself, from 1,024 tokens |
| Refused | another Claude model answers | none: the job ends and says so |
| A search left open, a reply that pauses | rules of its own | doesn't happen: a search is done within the reply |

`max_tool_calls` counts all of OpenAI's own tools, so a page it opens or a look
among the services takes a place too. A reply may get fewer searches than the job
has left, never more. `open_page` isn't counted as a search in the costs, as the
docs name a price for searches alone.

The names of MCP tools need no change: OpenAI takes the same characters, and
longer names.

The operator's two loops stay as they are. They are short, and tuned and
measured apart.

## Stages

Each ends in a commit that works by itself, with tests against stand-in
servers. Only stages 4, 7 and 9 ask a real model.

1. **Count everything.** *Built on 31 December 2026.* Tokens and costs on the
   Responses path; a run that fails halfway keeps its calls and actions, on both
   paths; OpenAI's prices; the `ant` sign-in noticed. Four things came up on
   the way and are counted too: the screen sent ahead (which also went on after
   a budget was spent), replies thrown away for not matching a tool, replies of
   a job that broke off, and those the person stopped. `tools/try-jobs costs`
   shows a spent budget stopping the Responses path, `tools/open-mic ahead` the
   screen sent ahead.
2. **Compare anything.** *Built on 31 December 2026.* `mike eval` asks both
   APIs and opens a Claude session only when a Claude model takes part. A
   contender may name its provider and its effort (`openai:gpt-6-luna/off`,
   `openai:gpt-6.1-terra/medium`), and a model's name may have a slash in it.
   Four parts of stage 3 came with it, as a comparison needs them: the built-in
   providers with their addresses (`src/providers.rs`), the key files, keys that
   go only over https or to this computer and are hidden everywhere, and a
   connection that stays open from one request to the next. (It stayed open for
   15 seconds only, until stage 3.)
3. **Providers in the settings.** *Built on 31 December 2026.* `provider`,
   `worker_provider` and `[providers.NAME]`, `mike providers
   json|add|remove|check`, the connection opened before the first command and
   kept for five minutes, one more try when a server is busy, and errors by kind
   rather than by text, for the window (`src/trouble.rs`), with a sentence for
   each in the ten languages. Without a choice Mike asks no one, and says so.
   Two rules came with it: a slip in the settings makes Mike ask no one, rather
   than somebody else, and a job that the chosen provider can't do is turned
   down before Mike takes it on. What a call cost comes from OpenRouter's reply.
   `tools/try-jobs providers` goes through all of it with stand-ins; no real
   server but Token Manager's, which has no account here, has been asked yet.
4. **Measure Luna.** *Done on 31 December 2026, for $0.28.* Luna missed the bar
   and Terra met it, so Terra without thinking is the usual model for commands
   at OpenAI ([MEASURED.md](MEASURED.md), “OpenAI's models beside Haiku”). The
   plan was: the commands and the routing cases, twice, for Haiku
   without thinking, Luna without and Luna at `low`: about 230 calls, some
   $0.05, stopped at $0.50. Then `tools/run-tasks` for commands of several
   steps, within the same $0.50. Luna is the usual model for commands if it is
   right on at least 44 of 46 commands and 30 of 32 routing cases, and its
   middle time is within 300 ms of Haiku's in the same run. If it isn't, Terra
   gets the same test, from the same $0.50. The figures go in MEASURED.md
   whatever they are.
5. **Jobs through one interface, with Claude alone.** *Built on 31 December
   2026.* `src/talk.rs` has the interface and `src/talk/claude.rs` Claude's side;
   `worker.rs` has no type of Anthropic's left. Nothing changes for the person:
   the scenarios of `tools/try-jobs` pass as before, and the 103 requests they
   send are the same as those of the Mike before it, but for what the screen
   showed. Jobs and MCP servers have a runtime of their own. A job's rules can
   now be tested without a server, and `tools/try-jobs service` has a job use one
   of the person's own services. Meanwhile Floris gets pictures of the window, as
   looking at them needs no code.
6. **Jobs on OpenAI.** *Built on 31 December 2026, against a stand-in.* `src/talk/responses.rs` is the second
   maker, and `src/responses.rs` has what commands and jobs share of the API. The
   stand-in of `tools/try-jobs` speaks it too and turns away what OpenAI's docs
   say it refuses, and each scenario runs with both. How items go back is taken from Codex's
   source, and the stream's events from OpenAI's Python library.
7. **Measure jobs.** *Done on 31 December 2026, for $2.35 of the $3
   (docs/MEASURED.md).* `tools/run-jobs` does it. All three did all six jobs right
   in the last round, so Terra does OpenAI's jobs, as the cheaper of a tie. On the
   way it turned out that a job couldn't read a document of more than 80
   characters; it can now. The plan was six jobs on Sonnet 5.6, Terra 6.1 and Sol
   6.1, one run each: two questions for the web, two texts to write, one with a made-up MCP
   service of many tools, one of many steps on the screen. About $1.50, stopped
   at $3. Judged on whether it is right, its sources, the time and the cost.
   The best of Terra and Sol does OpenAI's jobs; Terra costs half as much, so
   it wins a tie.
8. **The window.** *Built on 31 December 2026, against stand-ins.* As Floris
   approved it in pictures: the Models tab, Add a Key, Try It, the card for the
   first command, the errors with their buttons, the line in the conversation and
   the foot. All words are in the ten other languages the window has, which no
   native speaker has checked. New beside the plan are the lines that say what
   the two choices mean. `tools/try-window` goes through it as a person would,
   and with `--languages` it takes pictures of the widest pages in each. On the
   way it turned out that new settings could wait for the next command before
   they took effect, for services too; they now wait only for the last one to
   end.
9. **OpenRouter and Ollama, tried for real.** *Done on 31 December 2026, for about
   $0.27 of the $0.50 (docs/MEASURED.md).* Both stay on the built-in list. Through
   OpenRouter Haiku is as good and as fast as asked directly, and Gemini 3.8 Flash
   did 11 of 12 tasks. A small model on this laptop chose right for 16 of 23 commands
   of one step and did 3 of 12 tasks, so it is for people who want nothing to
   leave the computer, and the README says what to expect. What Mike learned from it: to
   ask without thinking at both, to ask again where a model must think, to have
   Claude's models at OpenRouter keep what they read, to let a wrong number go beside
   a name there is one of, to wait three minutes for a model on this computer, and to
   say it when an answer takes too long or a model has too little room.
10. **Docs.** *Done on 31 December 2026.* README (“The model path”, “Longer jobs”),
    DESIGN.md (the model path, the worker, settings, “What leaves the
    computer”), NEWS.md. The stages before bring their own share; this is the
    read-through before a release.
11. **Mike listens to you alone.** Leaving alone what other voices say, for who
    wants that. It isn't about providers, so it has [a plan of its own](VOICE.md).
    It begins with measuring whether it can be good enough. Added on 31 December
    2026, when Floris asked for it. It comes after the release and after stages 16 and
    17, as Floris decided: it waits for recordings of their voice on two days.
12. **Services that say little about themselves.** *Done on 31 December 2026.* An MCP server can say how to use
    it when it connects. Mike gives that to jobs and not to commands. That of
    Floris's notes service says to read its guide first, and Claude did so in all three
    jobs that used it, for one more step of 1 to 2 seconds and about a cent. So what works stays as it is,
    and nothing is read ahead: every job would pay for it, also those that don't
    need the service. Two things are missing, added on 31 December 2026 for before
    the release:
    - **Notes of the person's own** for each service (“Search by project name
      first”), in Mike Settings ▸ Services and as `notes` under
      `[mcp.servers.NAME]`. They go along with jobs only, after what the server says.
    - **A guide that is a document.** Some servers offer theirs as a resource and
      not as a tool, which Mike can't open. A job gets a way to see which there
      are and read one, cut to the same length as a tool's result.

    Tried with a made-up server that explains itself only in a resource, with
    Claude's API and with OpenAI's, against the stand-ins (`tools/try-jobs guide`),
    and the notes in the window (`tools/try-window notes`). Not tried: whether a real
    model opens such a guide by itself.
13. **A Full Screen button in the window.** *Done on 31 December 2026.* Asked for by Floris that day:
    people may want it often, and now it is only in the View menu and under ⇧⌘F. The
    header, the tabs and Take Control are Olo's own pane, which has no room for a
    button of Mike's. So it goes in Mike's part:
    - with the sidebar, either in its top row, between what Mike listens to and Talk,
      or in its last line, at the right of what was spent today. Floris chooses from
      pictures, with German and French beside English, as the row is narrow;
    - without the sidebar, in the bar under the screen, beside Take Control;
    - in the pane's Screen menu too, which does take items from the program around it.

    It says “Full Screen”, shows its shortcut when the pointer rests on it, and does
    what the menu does. The strip in full screen keeps Exit Full Screen.

    Floris chose the last line. In the top row the menu beside it lost its words in
    Dutch (“Luistert na…”). The button is at the left of that line and what was spent
    at the right: they asked whether people would take it for the one that sends what
    is typed above it, and at the right it stood where such a button would be.
    `tools/try-window full` presses it in all three places.

14. **Long replies.** *Done on 31 December 2026.* Floris asked that day how to read a reply
    that is longer than its card, and whether Mike reads all of it aloud. The conversation has
    it, but not in full screen, where there is none. Now:
    - Mike says the first sentences and that the rest is on the screen, and no longer
      stops at the “1.” of a list;
    - “read it out” and “read the rest” say more, in every language Mike speaks;
    - Show Reply, in the strip in full screen and in the bar without the sidebar, shows
      it whole over the picture. The first idea was a button on the card, but that is on
      Mike's screen, where a person can't press anything without taking control;
    - “show me the rest” does the same by voice, and opens Mike's window when it is closed.
      Floris chose that it doesn't open by itself, for now: it covers what Mike does.

    Tried with `tools/open-mic aloud` and `tools/try-window reply`.

15. **Replies in Markdown.** *Done on 31 December 2026.* Floris asked that day whether
    the cards draw it, as models write it a lot. They didn't: marks showed as they were, and
    Mike's voice said them (“asterisk asterisk two hours”, and an address letter by letter).
    - **The conversation and Show Reply** draw all of it: headings, bold, lists, quotes,
      code, links and tables. A table with too little room for its columns becomes a list for
      each row, so that no word is broken. A link opens on a click and says where it goes;
      a picture is only its description, and nothing is fetched. Floris chose this from
      pictures.
    - **The voice** says no marks and only a link's words, an address by its site's name,
      and of a table or code that it is on the screen. `tools/open-mic marks`: the
      same answer takes as long to say with marks as without.
    - **The status line** and the bar under the screen show the words alone.
    - **The card on Mike's screen** draws bold, lists and code. It has eight lines and goes
      away, so for a table it says to say “show me the rest”. (Since 1 January 2027 it draws
      tables too, as far as 14 lines go.)
    - **Their documents:** no marks in what Mike puts into a letter or a mail, unless they
      ask for Markdown. The model is told, and Mike takes out what it writes all the same;
      `suggest` has a word, `as_is`, for Markdown they asked for and for code.
    - **Copy** gives the words without marks, and a table's cells a tab apart, for a
      spreadsheet. Floris agreed to that rather than the Markdown as it came.
    - **The models** are asked for plain sentences in short answers, and may use Markdown
      where it helps, as in a comparison.

    Tried with `tools/try-window marked`, `wide` and `card`, and `tools/try-jobs place`, and
    with Sonnet and Terra on three made-up jobs ([MEASURED.md](MEASURED.md), “Markdown in
    jobs”). Commands keep the instructions they had: those already ask for a few words.

16. **A better voice, from a service.** *Built on 31 December 2026, and tried with
    all three of the real services that night.* Asked for by Floris that day, to come before stage 11: they like that speech stays on this computer, but not how Mike's
    voice sounds. The voice on this computer stays the default.
    - **Which services:** Gemini and ElevenLabs through OpenRouter, and OpenAI. Mike has
      a place for both keys already. OpenAI's models for reading a text aloud stop on 6
      January 2027. The one it names instead, `gpt-realtime-2.1-mini`, may change the
      words, as OpenAI says itself, and Mike says so beside it. Google Cloud's own voices
      need a sign-in to Google Cloud, not a key.
    - **All of a service's voices** are offered, to choose from by listening, as with the
      voices on this computer. Floris decided that rather than a few picked for people:
      on that day 30 of Gemini's, 21 of ElevenLabs' and 10 of OpenAI's. OpenRouter
      publishes the lists, and Mike asks for them each time: ElevenLabs ends [all of its
      standard voices](https://elevenlabs.io/docs/overview/capabilities/voices) on 31
      December 2026, for new ones. When a chosen voice is gone, the person is told. A service's voice speaks all
      of Mike's languages, so there is one to choose and not one for each language.
    - **One model for each service,** which Mike picks: ElevenLabs v4 Turbo and Gemini 3.8
      Flash-Lite, the [quick ones that kept to the words](MEASURED.md#voices-of-others).
      Each begins with a man's voice, as Floris decided: Puck for Gemini, Cedar for OpenAI
      (which doesn't say who its voices sound like; its pitch is a man's), and for
      ElevenLabs the first American man it has, as its voices are about to change.
    - **What is sent:** all that Mike says aloud, answers that quote a mail or a note too.
      Floris agreed, for who turns this on. Mike Settings ▸ Speaking says so beside the
      choice, and of OpenAI's that they are made by a computer, as OpenAI asks.
    - **When it can't:** the voice on this computer takes over when the service is slow,
      refuses or can't be reached, or when the day's budget is spent. It waits 2.5 seconds
      for the first sound and goes on at the sentence that broke off. The person is told
      that this happened and why, once and not at every sentence: a line in the window, and
      aloud after the answer. The service is left alone for a minute then, and twice as
      long each time it fails again, up to ten minutes.
    - **Costs** count in the budget and are shown beside the choice, as a reply costs more
      than most commands do.
    - **Quick all the same:** the connection is kept open, and Mike's fixed sentences
      (“Looking it up.”) are made once in the chosen voice and kept.
    - **The same words:** amounts go out in words, as three of the voices' mistakes were
      in a number or beside one. In Dutch and German they have spaces (“duizend
      tweehonderd negenenveertig”): OpenAI's voice read [none of 40 wrong like
      that](MEASURED.md#voices-of-others), and 10 of 12 in figures. What Mike asks before something that can't be undone is
      on the screen too, in the exact words.
    - **Stopping** is as quick as now.
    - **Its key** can be added from the Speaking tab. It is for speaking alone: Mike
      doesn't ask that provider for commands because of it.
    - **In order:** pictures of the Speaking tab, of which Floris chose the one that
      compares the four; the core with a stand-in for the services; the window; then a
      test with the real ones, for at most $0.50, which took $0.36. ElevenLabs still
      had its old voices then; Mike reads its list each time, so the new ones come by
      themselves.

    Tried with `tools/open-mic elsewhere` and `elsewhere-openai` for what is heard, and
    `tools/try-window speaking` and `gone` for the window.

17. **Corrections, of your own and from elsewhere.** What Mike hears, and what you meant:
    typed, from a file, or from a web address. It isn't about providers either, so it has
    [a plan of its own](CORRECTIONS.md). Added on 1 January 2027, when Floris asked for it,
    and it comes before stage 11. What could spoil an ordinary command is held back, and
    patterns are left out at first. **Done**, the same day.

18. **A memory.** Which app you mean by a word, what you told Mike, what you did together, and
    what you had in hand a moment ago. An ordinary command gets no extra model call for it.
    [A plan of its own](MEMORY.md) too, added on 1 January 2027, when Floris asked for it.
    **Done**, the same day.

19. **Hearing through a service.** *Measured on 1 January 2027, and ended there: no
    service does better than a larger model on this computer.* Asked
    for by Floris on 1 January 2027: what stage 16 did for Mike's voice, for what Mike hears. Until then all speech is written down
    on this computer. That stays the default.
    - **What for:** fewer misheard commands, above all in Dutch, in a noisy room and with
      names. Whether a service does better there isn't known, so it is measured first. If
      it hardly does, this stage ends there.
    - **The model on this computer stays at work.** It hears Mike's name, “stop”, yes and no,
      and when someone has finished. It also writes down every command as it does now, which
      takes 49 to 89 ms, so its words are there when the service is slow or can't be reached.
    - **What is sent:** only the sound of what is meant for Mike. That is what is said after
      the key, or after this computer heard the name. What others say in the room never goes,
      and with `anything` nothing does, as nobody can tell there who is meant. The names Mike
      should know can go along, as most services take a list of words to expect. Beside the
      choice it says that a recording of your voice leaves the computer, and to whom.
    - **Quick all the same.** A command that needs no model is now [done 0.1 to 0.3 s after the last
      word](MEASURED.md#from-the-end-of-speech-to-the-action-without-a-model). Waiting for a service
      would add to that each time. So both
      listen at once: when this computer's words are a command Mike knows, it does it, and the
      service's words count for what goes to a model. To be measured: how often Mike would then do the
      wrong thing at once, where the service had it right.
    - **Which services,** as their pages had it on 1 January 2027:

      | | A minute of speech | Words to expect | More than one language | What is kept |
      | --- | --- | --- | --- | --- |
      | [GPT-Transcribe](https://developers.openai.com/api/docs/models/gpt-transcribe), OpenAI | $0.0045 | yes | told which to expect | [nothing](https://developers.openai.com/api/docs/guides/your-data), and no training |
      | [GPT-Live-Transcribe](https://developers.openai.com/api/docs/models/gpt-live-transcribe), OpenAI, while you speak | $0.017 | yes | told which to expect | 30 days, to look for abuse |
      | ElevenLabs Scribe v3, Mistral's Voxtral and others, through [OpenRouter](https://openrouter.ai/docs/guides/overview/multimodal/stt) | $0.0033, $0.004 | some of them | one, or it finds out | as the company says; Mike asks only those that don't keep it |

      A command of four seconds costs about $0.0003 with the first. The keys are the ones Mike
      has a place for already. The first is the likely one to begin with: it keeps nothing,
      and takes both the names and the languages a person speaks.
    - **As with the voices:** it is chosen in Mike Settings, its costs count in the budget,
      and the person is told once when this computer's words were used because the service
      couldn't be reached.
    - **In order:** first measure, with public recordings of people giving commands, in both
      languages, quiet and with others talking, after a yes to what it may cost. Floris's own
      recordings stay on this computer. Then pictures, the core with a stand-in, the window,
      and a test with the real ones.
    - **What came out,** on 300 commands that people said
      ([MEASURED.md](MEASURED.md#hearing-people)). These are the ones without a fault, of 150:

      | | Nano, as now | The larger model, here | GPT-Transcribe | Scribe v3 | Voxtral Small 3.1 |
      | --- | --- | --- | --- | --- | --- |
      | Dutch, quiet | 116 | 131 | 129 | 125 | 122 |
      | Dutch, others talking | 45 | 70 | 48 | 53 | 39 |
      | English, quiet | 90 | 103 | 104 | 89 | 89 |
      | English, others talking | 28 | 51 | 37 | 33 | 27 |

      A service would cost money and send someone's voice away, and hears no better than the
      larger model. That one takes about 0.2 s more a command than Nano, and 2.4 GB of memory where
      Nano takes 0.6.
20. **Patience with someone who talks longer.** *Done on 1 January 2027; the setting waits.* Floris told
    that Mike sometimes took a turn for finished too soon, mostly when they talked a bit longer, in
    Dutch.
    - **How it was:** the turn model ended a command when it found it at least 0.5 likely
      that someone had finished, or 1.2 s of silence did. How long they had been talking
      played no part, and any command ended after 15 s, also in the middle of a word. It
      ended [more than half of the pauses within a sentence](MEASURED.md#patience), and more
      of them after someone had talked for a while. English was no better.
    - **What was built:** more time for who says more, while a short command is as quick as
      it was; a longer wait after words that can't be all (“Open the…”); what someone adds
      before Mike has done anything belongs to the command; and two minutes instead of 15 s
      ([DESIGN.md](DESIGN.md#when-a-command-ends)).
    - **Later, once Floris has tried it:** a choice in Mike Settings ▸ Listening for how long
      Mike waits, if it is still needed. Until then `listen.end = "sava:0.5:1200"` in the
      settings file is how it was.

21. **A headset's button.** *Its first part is done.* Floris asked on 1 January 2027 whether the button of a
    Bluetooth headset could have Mike listen, beside the shortcut and the name. Their headset's
    button did nothing in Olo either.
    - **First, let go of the microphone.** *Done on 1 January 2027.* At rest Mike stayed linked
      to Olo's microphone. Olo's voice service keeps the real microphone open for as long as
      anything is linked to it (`apps/voice/src/engine.rs`), and a headset whose microphone is
      open is in call mode: music sounds as on a telephone, and its button is for calls. Floris
      quit Mike, and the button played and paused again. Now Mike unlinks between commands, and
      waits for a headset to wake up before it says that it listens
      ([DESIGN.md](DESIGN.md#when-mike-listens)).
    - **Then see what the button sends** in music mode and in call mode, by hand. In music mode
      BlueZ gives a press to one program, and that is Olo.
    - **The idea:** a press has Mike listen when nothing plays, and plays or pauses when
      something does. Olo has to hand the press on for it, so it needs a change there. Holding
      the button, which on many headsets calls the assistant, would be nicer, but the PipeWire
      here (1.6.12) seems not to pass that on.
    - **What may spoil it:** a headset takes a moment to go to call mode. No words are lost in
      it since the first part, but the person waits. How long is still to be seen with a real
      headset: Mike writes it in its output (“the headset took … ms”). WirePlumber's own half
      second of it is a setting (`bluetooth.autoswitch-switch-timeout`), which Olo could lower.

22. **Control by voice.** *Done on 1 January 2027.* Floris asked that day for “Give me control”
    and “Take back control”. There were only the buttons, Take Control and Stop Controlling.
    - **It is done in Mike alone.** While someone controls Mike's screen, Olo refuses what
      Mike does there, but Mike still hears them and can read the screen. Mike tells its
      window, which has the picture, to take control or to give it back. A window that is
      closed opens for it. Mike says how it stands only after it has looked. Olo refuses
      control while a step is under way, with a dialog, so Mike ends its step first and
      starts no other.
    - **Without a model,** in all ten languages, each counting for who chose it under “I
      speak”, as with most words that steer Mike: “give me control”, “hand me control”, “let
      me take over”, and “take back control”, “your turn again”, “you can go on”. The second
      kind counts only while the person has control: at other times it is a command like any
      other. “I'll do it myself” doesn't ask for control, as it is also a no to something Mike
      offers.
    - **A job** that was refused on the screen got Olo's answer to a program as the result of
      its step, and went on spending model calls. Now it waits, without any, and the
      wait doesn't count for its time. Then it gets the screen as it is, and hears that its step
      wasn't done. A command says that the person has control, and how to give it back.
    - **Left as it is:** control in another program of Olo's, such as Agent Screens, can only
      be given back there. Mike says so.

23. **Choosing who hears.** *Done on 1 January 2027.* From stage 19: the larger model on this computer
    hears better than the small one, and only a setting in the file chose it. Floris asked whether a
    person can choose, and took the menu of two drawings.
    - **In Mike Settings ▸ Listening,** under “I speak”: Hears with Quick, the small model, or
      Accurate, the larger one. The menu has the time and the memory each takes. The setting is
      `listen.hears_with`. Until someone chooses, it is `any`, the first model found, as before.
    - **Where the larger model isn't,** Mike downloads it after Save (`src/hearing.rs`), in pieces
      of 16 MB. A download that is cut off goes on where it was, also when Mike started again in between,
      and the file is checked before it is used. Mike hears with the other meanwhile, and takes
      the new one without starting again. The settings show how far it is, with Stop.
    - **The file to download is the 1.4 GB one.** Where another app already keeps the larger
      file, Mike reads that.

Later, after stage 11: **talking with Mike through GPT-Live**, an idea of Floris's of the
same day. OpenAI's GPT-Live 1.2 listens and speaks at once and hands work to any model the
app runs. It could be a way to talk something through, beside commands and not in their
place: the microphone's sound goes to OpenAI for as long as it is open, it has no wake word
and no push to talk, it costs $0.05 a minute and $0.02 on standby, and Mike's own model
would still do each command. OpenAI's pages don't name Dutch, so that is tried first.

Later, with a plan of its own: **Olo's API accounts**, when they exist. Mike
finds them by itself and lists them with the rest, with the key in the password
manager.

## Decided

By Floris on 31 December 2026:

1. **Jobs go to OpenAI too**, not to Claude alone.
2. **They come before the window.** The Models tab appears once OpenAI can do
   everything.
3. **Without a Claude key and without a choice, Mike asks no one.** Someone who
   relies on Token Manager's ChatGPT account today has to choose it once.
4. **A small version in Mike now**, rather than waiting for Olo's accounts.
5. **One choice covers commands and jobs**, with another for jobs as the
   exception.
6. **Nothing by voice**: which provider Mike asks is seen and changed in Mike
   Settings only.
7. **Two comparisons with real models:** at most $0.50 for commands (stage 4)
   and at most $3 for jobs (stage 7). Both use saved or made-up material,
   nothing of Floris's own. Floris puts the OpenAI key in its file.

## Not known yet

- Whether OpenAI allows a program like Mike to use a ChatGPT subscription
  through Token Manager. Looked up on 31 December 2026: its [terms for signing in
  with ChatGPT](https://openai.com/policies/sign-in-with-chatgpt-terms/), of 4
  November 2026, say “Use the user's plan only for the application they
  connected” and “Do not provide general-purpose API access for other tools or
  unrelated requests.” They don't mention a token manager on the person's own
  computer, but read plainly they are against it: the person connected Olo, not
  Mike. A sign-in of Mike's own is what they provide for. Floris decided on 31
  December 2026 that ChatGPT stays in the list; it can only be chosen where Token
  Manager has an account.
- Whether Haiku's instructions can be made to suit Luna. They were tuned on
  Claude. Terra does as well with them as Haiku, and Luna doesn't: it makes up
  menu commands and hands over work it could do itself.
- Whether a ChatGPT account in Token Manager may ask Terra.
- What a refused request looks like on each provider. Claude's fallback to
  another model has no counterpart on the Responses path.
- Why OpenAI's models make one call a reply in jobs, where Sonnet makes about
  ten. Mike allows more and says so, and the docs say these models can. It is
  most of the difference in time.
- How to have OpenAI's models see what they found. OpenAI reads a search's
  results in the reply it is done in and not when they are sent back, and with
  `store: false` it keeps none. In most web jobs they looked again after they
  had answered, and once took a right answer back. Mike now tells the models how
  it is, which hasn't stopped them from looking again.
- Whether they open the right service among several. The test had one, with 36
  tools, and they found the three they needed.
- A conversation above 272,000 tokens costs twice as much at OpenAI, which Mike
  doesn't count. A job's $0.50 is mostly spent before that.
- Whether a ChatGPT account in Token Manager takes the web search and the tool
  search. This laptop has no such account to try.

## Sources

Read on 31 December 2026:
[GPT-6 Luna](https://developers.openai.com/docs/models/gpt-6-luna),
[OpenAI's text to speech](https://developers.openai.com/api/docs/guides/text-to-speech.md),
[GPT-Live and delegation](https://developers.openai.com/api/docs/guides/live-delegation.md),
[Gemini's speech](https://aistudio.google.com/docs/speech-generation),
[OpenRouter's text to speech](https://openrouter.ai/docs/guides/overview/multimodal/tts.md),
[OpenAI's prices](https://developers.openai.com/api/docs/pricing),
[prompt caching](https://developers.openai.com/api/docs/guides/prompt-caching),
[OpenAI and your data](https://developers.openai.com/api/docs/guides/your-data),
[tool search](https://developers.openai.com/api/docs/guides/tools-tool-search),
[web search](https://developers.openai.com/api/docs/guides/tools-web-search),
[reasoning](https://developers.openai.com/api/docs/guides/reasoning),
[Terra 6.1](https://developers.openai.com/docs/models/gpt-6.1-terra),
[Sol 6.1](https://developers.openai.com/docs/models/gpt-6.1-sol),
[Gemini's OpenAI compatibility](https://ai.google.dev/gemini-api/docs/openai),
[Ollama's OpenAI compatibility](https://docs.ollama.com/api/openai-compatibility),
[Ollama's context length](https://docs.ollama.com/context-length),
[OpenRouter's Responses API](https://openrouter.ai/docs/api/reference/responses/overview),
[OpenRouter's usage accounting](https://openrouter.ai/docs/use-cases/usage-accounting).
