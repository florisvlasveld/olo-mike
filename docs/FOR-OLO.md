# For Olo's authors

Drafts of what Hark's work could tell Olo's authors. Nothing here is
posted until Floris says so; each is written to be pasted as it is.

## A comment on #154, Voice Assist

Posted on 29 December 2026:
https://github.com/benmyles/olo/issues/154#issuecomment-8199998092

> I've been trying computer use by voice on my own Olo, in a prototype
> called Hark (Claude through my own API key, a local speech model, and
> `olo-screen` on an Agent Screen). Some of what it measured on a MacBook
> Pro M1 Pro may be useful for Voice Assist:
>
> - **Many commands need no model.** Matching the words against the
>   focused app's menu commands, the window's widgets and the app names
>   did 9 of 18 recorded commands without asking a model, 0.1 to 0.35 s
>   from the end of speech to the action on Olo's own apps. It answers only
>   when it is sure, and leaves the rest to the model.
> - **Speech to text on the computer is fast enough.** Cohere Transcribe 2
>   Nano through transcribe.cpp wrote down my spoken commands of one to two
>   seconds in 70 to 170 ms on the CPU.
> - **Ending a command without a key:** SAVA, an end-of-turn model, ended
>   synthetic commands about 90 ms after the last word and waited through
>   pauses of up to 1.2 s in the middle; a fixed silence needs about 800 ms
>   not to cut people off.
> - **A guard that judges keys by menu shortcuts misses Tracker's Delete
>   key.** Asked to delete a file, Haiku, Sonnet and Opus each selected it
>   and pressed Delete, which moves it to the Trash; the menu's shortcut
>   for that is ⌘⌫, so nobody was asked. A guard needs to know what a key
>   does in the window it goes to.
> - **Apps on an Agent Screen share the person's settings.** DeskCalc
>   started on an Agent Screen with the expression I had last left in mine,
>   so the agent's `6*7` became `2946*7`, and it saved that to my
>   `~/.config/olo/deskcalc.json`.
> - **A small model can tell commands from work.** Given a tool that hands
>   a task to a slower model running in the background, Claude Haiku 5.5
>   chose rightly in 28 of 28 cases between acting on the screen,
>   answering at once and handing over (a quote for a mail, a question
>   about the person's notes, twelve folders), in about 1.4 s.
> - **Outside Olo's own apps there is much less to go on.** Chrome, GTK
>   and Qt apps give no menus through `menus`, so a model has no commands
>   to invoke there, and reading their trees takes 8 to 235 ms against
>   2 ms for Olo's apps.
>
> One question: when Voice Assist acts on the window in front of the
> person, will that way of acting be open to other agents too, with the
> person's consent? Hark can only use Agent Screens (or `take` and `give`
> a window), and assistive tools for people who can't use a keyboard or
> pointer would need to act in place, as Voice Assist will.
>
> _Posted for Floris by an AI agent working on Hark._

## Bugs met in `olo-screen` and the Chrome extension

Each could be an issue of its own, with the steps given here.
[TOOLKITS.md](TOOLKITS.md) has the screens they were met on. They are in
Olo, not in Hark, but they decide how well any agent does with these
programs.

1. **Apps on an Agent Screen read and write the person's settings.**
   With `294` left in the person's DeskCalc, `olo-screen run NAME
   olo-deskcalc`, then `olo-screen type NAME "6*7"` and Return: the
   expression becomes `2946*7`, and the person's
   `~/.config/olo/deskcalc.json` is saved with it (checked 29 December,
   with the file put back afterwards). To check before posting: Terminal
   writing `~/.local/state/olo/terminal/windows.json`, and Tracker's Move
   to Trash on an Agent Screen going to the person's Trash.
2. **GTK 3 windows with client-side shadows are read off by the shadow.**
   The GTK 3 demo's AT-SPI frame is 852 × 699 for a window of 800 × 647,
   so every place in its tree is about 25 points too low and too far
   right. After `olo-screen run NAME gtk3-demo`, `click --role Cell --name
   Assistant` selects Benchmark, the row below, and `click --role Tab
   --name Source` lands in the text under the tabs.
3. **A GTK 3 window whose frame has no title and is bigger than its window
   gets no tree.** gtk3-widget-factory's frame is `''`, 1344 × 784, for a
   window “gtk3-widget-factory” of 1292 × 732, and `tree_by` matches
   neither title nor size. A program with one window and one frame could
   take it anyway, as only the shadow differs.
4. **GTK 4's popover menu items have no names over AT-SPI.** Each item's
   `labelled-by` points at an invalid object. With GNOME Calculator's main
   menu open, `tree` has `MenuItem`s and `MenuItemRadio`s without names,
   where the picture shows New Window, Clear History, Automatic, Fixed
   and the rest.
5. **No menus for GTK and Qt apps.** `menus` gives none for GNOME
   Calculator or KWrite. Qt's menu items have names once a menu is open
   (KWrite's File menu: New, New Window, Open…, Save All, …, Quit),
   without their keys. Reading menu bars over AT-SPI, and invoking through
   its Action interface, would give these apps' commands to `menus` and
   `invoke`.
6. **A Qt menu taller than its window loses the items below the window.**
   In KWrite with a document open, the File menu is 589 points tall in a
   window 480 tall. `windows` lists the menu's frame under the window's
   `popups`, but `tree --visible-only` drops Close Orphaned, Close Window,
   File Actions and Quit, and `click --role MenuItem --name "File Actions"
   --window 3` answers “could not bring role MenuItem, name "File Actions"
   into view”. Over AT-SPI the menu is inside the window's own tree, so
   `with_popups` (`apps/screen/src/main.rs`) finds no tree of the menu's
   size to give the frame to, and the tree's `popups` stays empty. Giving
   a window's popup frames to the `PopupMenu` or `Menu` nodes already in
   its tree would let both see the items.
7. **`type --stdin` drops a newline at the end.** In Olo's Terminal,
   `printf 'touch /var/tmp/x/a\n' | olo-screen type NAME --stdin` types
   the command without its Return, so it doesn't run
   (`text.strip_suffix('\n')` in `apps/screen/src/main.rs`, there for the
   newline `echo` adds). With two newlines at the end, one Return is
   typed. A newline inside the text, or at the end of text given on the
   command line, is typed as Return. An agent that sends a command and
   its Return through standard input loses the Return.
8. **With a menu open, no window has the focus.** `windows` reports none
   focused while KWrite's File menu or GNOME Calculator's main menu is
   open, so `olo-screen close` without `--window` fails then.
9. **`--index` counts the whole window, `--visible-only` lists what is in
   view.** An agent that numbers what it sees clicks the wrong one when an
   earlier copy of the name is out of view (Wikipedia's PowerPC links),
   and a click with no index on a name whose first copy is scrolled away
   is refused (“cannot tell which role Link, name "edit" to follow while
   scrolling”). If `tree --visible-only` gave each node's index, agents
   could read it rather than count the whole tree.
10. **Wikipedia's search takes Chrome's page tree away until a reload.**
    `olo-screen run NAME olo-chrome https://en.wikipedia.org/wiki/BeOS`,
    then `olo-screen click NAME --role Link --name Search`: from then on
    the tree has the window and its tabs only (the Document is there with
    height 0, so `--visible-only` drops it), after Esc as well, and Cmd+R
    brings it back. Seen twice. `background.js` swallows the error (`try {
    … } catch {}` around `executeScript`), so one frame or node that fails
    loses the whole page.
11. **Chrome's links carry no address.** The Document has its URL as its
    value, but a link has none, so nothing says that two links of one
    name (“BeBox” twice in view) go to the same page.
12. **`--visible-only` on the web keeps what is under Chrome's toolbar:**
    6 of 76 nodes on a scrolled page were wholly above the page's top.
13. **Quick answers are slow for these programs,** 210 to 380 ms, as the
    focus is read through the whole tree.
14. `olo-screen key NAME 8` doesn't enter a digit in GNOME Calculator;
    `type` does.
