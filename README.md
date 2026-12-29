# Hark

Say what to do, and an Olo screen does it. Hark is a prototype of fast
computer use by voice for [Olo](https://olo-desktop.com): it writes down
what you say on your own computer, matches it against what the screen
shows, and acts through Olo's interface for agents. A model is asked only
when the words don't match anything on the screen.

Hark isn't part of Olo, and Olo's authors don't make it.

[docs/DESIGN.md](docs/DESIGN.md) says how it works and why;
[docs/MEASURED.md](docs/MEASURED.md) has the timings.

## Try it

Hark drives an Agent Screen, never your own screen. Start one and watch it
in Agent Screens:

```sh
olo-screen start hark
olo-screen run hark olo-styled-edit
olo-screen watch hark
```

Build Hark (Rust, CMake and a C++ compiler; the toolchain in
`rust-toolchain.toml`):

```sh
cargo build --release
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
```

`hark listen --auto` needs no second Enter: it hears when you've finished
speaking (SAVA, an end-of-turn model, or 1.2 s of silence; `--end WAY`
picks another way, see `hark endpoint`). It needs
`silero-vad-v6.2-F32.gguf` and `sava-Q8_0.gguf` in either model folder.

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

`hark eval` compares models on the commands in `tests/eval/commands.json`.
It calls each model about 50 times, which costs money: `--budget DOLLARS`
stops it there (2 unless you say).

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
```
