# How the memory is kept

A Nahuali memory lives in a database on your own machine, and comes out of
it as plain lines of text whenever you ask.

```
<home>/db/                   the database: an embedded SurrealDB
<home>/log/*.jsonl           lines to take in: from an export, or from another machine
<home>/local/keeper.log      what the keeper said; stays on this machine
<home>/local/keeper.lock     locked while a keeper that a command started lives, so that there is one
<home>/local/dreams          what `nahuali dream` found and somebody judged right; stays on this machine
<home>/local/usage/*.jsonl   how nahuali itself was used, one file a month; stays on this machine
```

`<home>` is `--home`, then `NAHUALI_HOME`, then `$XDG_DATA_HOME/nahuali`,
then `~/.local/share/nahuali`. Reading a memory that does not exist creates
nothing.

## The keeper

A database on disk is opened by one process at a time, and a memory is used
by several at once: the board stays open while agents write. So one process
has the database open, the keeper, and every command talks to it.

- The first command that needs the memory starts a keeper. Nothing is
  installed, nothing asks for a password, and there is no service to manage.
- Commands reach it over a socket that only your user can open:
  `<home>/local/keeper.sock`, so whoever finds the memory finds its keeper.
  A path longer than 100 bytes is too long for a socket: then it is in
  `/tmp/nahuali-<uid>`, a directory that has to be only yours.
- It leaves by itself after ten minutes of silence, and the next command
  starts another. `nahuali stop` makes it leave now.
- Opening the database is what makes it the only one: a second keeper for
  the same memory is refused.
- A keeper started by an older build steps aside when a newer command
  speaks to it.
- Before it leaves it closes the database, which sorts into its files what
  was only in its log. A keeper that is starting waits for that.

`nahuali compact` writes the whole memory again in a new database, checks
that every event is in it, and only then puts it in the place of the old
one. What was overwritten stays behind, and so do the commands that
showings held before 0.2.0. Each machine compacts its own.

The database is SurrealDB, embedded in the `nahuali` program itself. The
same code can speak to a SurrealDB server instead, which is how a team or a
hosted installation would run it.

## One event, one record, one line

Everything that happens is one event. In the database it is a record of the
table `event`. Out of it, it is one line of JSON:

```json
{"v":1,"id":"01M786GSCH9BNF470HFAZ58K88","at":"2026-11-12T15:37:45Z","by":{"agent":"claude-code"},"project":"atlas","sure":{"verified":"cargo test"},"commit":"abc1234","what":{"work":{"work":"importer","line":"tests green, review left"}}}
```

| Field | Meaning |
|---|---|
| `v` | The version of the format. This is version 1. |
| `id` | Unique, and sorts by the moment it was made (a ULID). It is the record's id. |
| `at` | When, in UTC. |
| `by` | Who: `{"person":"ada"}`, `{"agent":"claude-code"}`, or `{"reported":{"by":"lead","from":"scout"}}` when one passes on what another said. |
| `person` | The person the speaker works for: themselves, when a person speaks. Absent in lines from before people were told apart. |
| `session` | The session of the tool an agent spoke in: one conversation, from its start to its end. Never a person's. Absent when the tool does not say, and in lines from before sessions. |
| `mine` | Present and `true` when only that person and their agents may see it. |
| `project` | Where it belongs. |
| `private` | Present and `true` when it must not be offered to work on another project. |
| `sure` | `"claimed"`, or `{"verified":"by what"}`. |
| `commit` | For work in a repository: the commit it was true at. |
| `what` | What happened: one of the kinds below. |

The first five and `sure` are the four marks of `docs/product.md`: who, how
sure, as of, and reach. No event exists without them.

`session` is part of who. It comes from the environment the tool gives the
agent: `CLAUDE_CODE_SESSION_ID` for Claude Code, `CODEX_THREAD_ID` for
Codex, `ANTIGRAVITY_CONVERSATION_ID` for Antigravity, `CURSOR_CONVERSATION_ID`
for Cursor, or `NAHUALI_SESSION` for any other. Agents that a
session starts inside itself, as Claude Code's subagents, inherit its
session and so are that session too. It sits beside
`by` and not inside it, because a reader from before sessions refuses a `by`
of two keys and would lose the line, while a field it does not know it
ignores. Where it is shown, a session is its last six letters and digits,
`claude-code 0a41b6`: the last, because Codex begins its ids with the time,
and two sessions started together would begin alike. What was written in
the session that is reading says `this session` instead, and in `status
--json` its marks carry `"this_session": true`.

| Kind | Fields | Effect |
|---|---|---|
| `work` | `work`, and any of `title`, `goal`, `status`, `line`, `done`, `next` | Overwrites that work's card. A field left out keeps what it had; `done` adds; `next` replaces. The first one starts the work. |
| `ask` | `ask`, `question`, and optionally `blocks`, `recommends`, `work`, `to` | Opens a question for a person: the one named in `to`, or else the person the asker works for. |
| `answer` | `ask`, `text` | Closes the ask. It is now a decision. |
| `withdraw` | `ask`, `why` | Closes the ask without an answer. |
| `learn` | `lesson`, `rule`, `moment`, and optionally `when`, `fails`, `everywhere`, `stop` | Records a lesson and the moment it applies. `fails` holds the words of an error it is about. |
| `retire` | `lesson`, `why` | The lesson stopped being true. |
| `note` | `note`, `text`, and optionally `tags`, `about` | Keeps something worth knowing. |
| `forget` | `note`, `why` | The note went stale or was wrong. |
| `rename` | `was` | The event's `project` was called `was` before. Whatever is said under that name, before or since, is of this project. A project that `was` itself has its own name back. |
| `shown` | `lessons`, `marks`, `doing`, and optionally `session`, `stopped` | Lessons were shown to someone about to act, brought by those `marks`. `doing` is empty: until 0.2.0 it held the start of the command, and a reader from then needs it there. Written by the machine. |

`status` is `"moving"`, `"not-started"`, `"done"` or `{"blocked":"by what"}`.
"Waiting on the person" is never written: a work waits while an open ask
names it, and stops waiting when that ask is closed.

A record keeps the line whole, and beside it the fields to query by: `at`
as a time, `project`, `by`, whether a person said it, whether it was
verified, whether it is private, and the kind.

## What is true now

Events are only ever added. The state is every event, in order of `at` and
then `id`, applied one after another.

- A card is whatever the latest `work` event left it as.
- The first close of an ask stands. A later one changes nothing.
- A work marked private stays private, whatever later events say.
- Names of projects are settled before anything else, so a line says the name
  the project had when it was written and is read under the one it has now.
  When two projects become one, work of the same name is one card. A version
  from before `rename` ignores it, and keeps showing two projects.
- A lesson is in force until it is retired, and a note is kept until it is
  forgotten. Neither is ever changed: a better one is a new one.

Because the order comes from the events themselves, the same events give
the same state wherever they came from and however often they arrive.

Work that was moving and has had no word for 14 days is shown as quiet. It
is not an event: nobody said it, and any update ends it. Work blocked, or
waiting on an answer, is not quiet however old it is.

A line holds 1000 characters, a goal, a question, a rule or a note 2000. All
of it is kept. Where many are shown together only the first 280 are, and
`nahuali show NAME` shows one whole.

Which project something is about: `--project`, then `NAHUALI_PROJECT`, then
the repository of this directory. Outside a repository it is the name of the
directory, and that is a guess. So an update to work that one project alone
holds goes to that project, and an answer says when a project is started.

## When a lesson applies

No model is asked. A command about to run is read as the shell reads it: a
few simple commands, each a program and its words. What counts is what it
does, so three things are left out:

- **What it only looks at.** `grep`, `ls`, `cat`, `git log` and the like
  change nothing, and neither does `--help`. A file written with `>` does
  count. A mark that names such a program (`git log`) still means it.
- **What it carries along.** A commit message, a script's text, the body of
  a here-document: a quoted text with spaces in it is something written, not
  something done. What is given to `sh -c`, or stands in `$(…)`, is done.
- **What it only names on the way**, as in `WHERE=/srv/atlas make`. A
  variable the script set to a plain text is read as that text where it is
  used.

Then a lesson applies by its marks:

- With `when` given, one entry is enough: its words have to be in one simple
  command, in their order and with at most two others between one and the
  next, flags not counted. A word is itself or a whole part of a path or of
  `key=value`, whatever the case: `es.json` is in `i18n/es.json` and not in
  `files.json`, and `preflight` is in `scripts/preflight.sh`.
  `git push origin main --force` is "push force".
- Without it, the moment's own words are used, cut to a rough root: three in
  five of them have to be there, near each other, and never fewer than two
  unless the moment has only one.

`nahuali check` may be asked in a sentence, so there every word counts.

A lesson reaches the project it was learned in, or every project when it
says so and is not private. A lesson marked `stop` refuses the command once
per session; the second time it goes through. Every showing is an event,
so a lesson knows how often it was shown and how often it stopped an act.
The event holds the marks that brought the lesson and nothing else of the
command: a command can carry a password, and events are kept and go to
other machines. Until 0.2.0 it held its first 280 characters: a line that
still brings them is kept without them, and `nahuali compact` takes them
out of what was kept before.

## What can be searched

What can be asked for is every card, open ask, decision, lesson in force and
note, as they stand now, and what each card said before. All of it is folded
from the events each time; there is no index to disagree with them.

`recall` weighs each text by the words it shares with the question (BM25
over passages of 120 words; lower case, accents folded, a light root for
English and Spanish, and without the words a question is only asked with).
It reaches as far as the asker does: its own project and what is meant for
every project, or with `--all` everything that is not private to another
project. A question that was withdrawn is found with why it was; what was
retired or forgotten is not there to be found.

| Offered | When |
| --- | --- |
| First | It holds every word asked for |
| Then, as close, with the words it holds | It holds at least 0.4 of the question, each word counting for how rare it is |
| Then, as close, with how alike it is | A model finds it at least 0.65 alike |

Within each group the order is the sum of two scores: the words' score over
the best one's, and how alike the model finds it, from 0.5 (nothing) to 0.8
(all). What a card said before is offered in place of what it says now only
when it answers a quarter better, and it is said to be the past.

The order is measured on public data by `crates/nahuali-bench`: see
[`benchmark.md`](benchmark.md).

## Meaning

`nahuali setup --meaning` installs a multilingual model of 107 million
parameters under `<home>/models` (220 MB; each file is checked against a
pinned hash). The keeper loads it when it starts and runs it on the CPU.
Nothing is sent anywhere.

With it, the table `thing` holds one record for each thing with `vec`, a
vector of 384 numbers for its words, and the table `vector` remembers every vector
already computed by the text it is of, so a keeper that starts again
computes only what is new. Vectors are derived: they are in no event and
in no export, and deleting them loses nothing.

A question is turned into a vector the same way and compared with every
thing the asker may see, in the database, by cosine likeness. What is at
least 0.65 alike is offered even when it shares no word, and is said to be
a likeness. `NAHUALI_NEAR` moves the line. The measurement
behind it is `cargo run --release -p nahuali-embed --example near`.

For lessons, meaning is for whoever asks: `nahuali check` shows the
lessons close in meaning to what is about to be done, after those its
words brought, and says they are likenesses. Before a command, unasked,
only the words speak. Replayed over six hundred real commands, meaning
brought five lessons and none was needed.

How well the words do it was measured on 27 days of work of three tools.
Of 100 lessons told by 0.1.1, drawn at random and judged by hand before the
rule above was run on them, 52 belonged to what the command did. The rule
above tells 50 of those 52, and 7 of the other 48.

At the size of one person's memory every vector is compared. SurrealDB's
approximate index (HNSW) answers the same question for millions; it is not
defined yet because it is not needed yet.

## Your own machines

One person's machines each keep a whole memory and bring them together
when they meet (`nahuali node listen`, `join`, `sync`, `forget`). Setting
it up is in `docs/home.md`.

```
<home>/local/node.json       the memory's key, where this machine answers, which machines it goes to
```

A machine that goes to another asks it which events it holds, takes the
ones it lacks and gives the ones the other lacks. Events are never changed,
so nothing has to be merged; the rules of "What is true now" make the same
events the same state on every machine. A keeper goes to each machine it
knows every half minute while it runs, and a machine that listens answers
whoever comes.

Every message is one frame: four bytes of length, twenty-four bytes used
once, and one line of JSON sealed with the memory's key by
XChaCha20-Poly1305. A frame that does not open with the key ends the talk.
Inside, three questions: `ids` (which events are here), `give` (these
ids, please), `take` (here are lines you lack).

The search index and the vectors stay on each machine: they are derived.

## A team

A team's events live in a SurrealDB server that every member reaches
(`nahuali team init`, `add`, `join`). Everything above stays the same; what
changes is where the table `event` is, and who is let do what with it.

```
<home>/local/server.json     the server's address, who you are on it, your passphrase
<home>/db/                   still here: the search index and the vectors, derived on this machine
```

Each machine keeps its own keeper. It signs in to the server as its
person, writes events there, looks every second for what others wrote, and
derives its own index from the events it is let read.

The server keeps each person to their reach, with its own permissions:

| A member may | Because |
|---|---|
| read an event that is not `mine`, or that is their own | `FOR select WHERE mine = false OR person = $auth.name` |
| write an event only as themselves | `FOR create WHERE person = $auth.name` |
| change or delete nothing | `FOR update, delete NONE` |
| read no other member's record | `person` is readable only by its own member |
| add, change or remove no member, and sign nobody up | `person` has no other permission, and `member` only signs in |

`nahuali team init` defines these with `OVERWRITE`, so running it again on a
server that holds other rules, from an older build or set by hand, leaves it
holding these. What was written stays, and whoever was signed in stays
signed in.

`team::reach`, in `nahuali-cli`, tries every way a client can reach an event
or a member (200 cases, as each member and as a connection that never signed
in) against a throwaway server, and compares what the server then holds with
the rules written out again by hand. Nine plants each take one protection
away, or one allowance, and each must be missed by its own rule and no other.

So what is only one person's is never sent to another's machine, and a
copy of Nahuali that was changed cannot write as someone else. The server
vouches for who wrote a record, not for what the line inside it says, so
two more rules are kept by every reader: a record whose line names another
person as its own is left out, and a line that says another person spoke
is read as its own person reporting what the other said.

A passphrase is drawn at random by `team add`, shown once, and kept by the
server only as an argon2 hash. On the member's machine it is in
`server.json`, readable by that user alone.

Joining does not move anything: what was on the machine stays in its own
database, and `nahuali team leave` goes back to it. To bring it to the
team, export it and put the lines in `log/` after joining; they are taken
in as yours.

## Out, and in again

`nahuali export` prints every event as one line. That file is yours: it
can be read without Nahuali, kept as a backup, or put under version control.

A memory takes in every `*.jsonl` file under its `log/` folder when its
keeper starts. An event that is already there is not taken twice, and a
line that cannot be read is left out and counted. So:

- **A backup** is the output of `nahuali export`.
- **Moving to another machine** is putting that file in the other memory's
  `log/`.
- **Two machines sharing a memory** is each exporting to a file the other
  takes in, with any tool that copies files. Nothing has to be merged: if
  both closed the same ask before they met, both end up agreeing on the
  earlier close, and if both updated the same card, the later update is the
  card and the earlier one is in its past.

## What a reader tolerates

- A line it cannot parse (torn, or edited by hand) is left out and counted.
- A line whose `v` is higher than it knows is left out.
- A kind of `what` it does not know is kept and has no effect.
- A field it does not know is ignored.

So two installations on different versions can exchange lines, and the
older one loses only what it could not have understood.

## Without a database

The part that holds the rules, `nahuali-core`, does not know where events
are kept. It also ships a journal that keeps them as plain files, with no
database and no keeper, for tests and for a machine too small or too simple
to run one. The format of the lines is the same.

## Its own use

Apart from the memory, nahuali keeps a line about each time it is used:
each command, each call over MCP and each hook. They are not events, are
not exported and never go to another machine. `nahuali usage` reads them.

```json
{"v":1,"at":"2026-11-25T21:40:12Z","surface":"cli","verb":"recall","by":"claude-code","project":"atlas","flags":["all"],"ms":38,"outcome":"ok","counts":{"found":0,"near":0},"version":"0.1.0"}
```

| Field | Meaning |
|---|---|
| `v` | The version of this format. This is version 1. |
| `at` | When, in UTC. The file is named after its month: `2026-11.jsonl`. |
| `surface` | `cli`, `mcp` or `hook`. |
| `verb` | The verb, or the kind of hook. A sentence where a verb goes is `(not a word)`. The help of one verb is `help` and the verb: `help setup`. |
| `by` | The tool or agent that called, or `person`. Never the person's name. |
| `project` | The project it spoke of, when there was one. |
| `flags` | The names of the flags given, without their values. |
| `ms` | How long the command took. |
| `outcome` | `ok`, `error`, or `told`: the command did its job and found things to look at, as `doctor` does when a part is not right. Its exit status is still 1. Older lines say this as `error` with kind `told`, and are read the same. |
| `kind` | For an error: `unknown-verb`, `unknown-flag`, `missing-value`, `usage` or `refused`. A verb of the old nahuali is an `unknown-verb`. |
| `unknown` | For an unknown verb or flag: the name as typed. |
| `said` | For an error: its first line, with what was quoted in it left out. |
| `counts` | What the command gave: `found` and `near` for a recall, `lessons` for a check, `said`, `told` and `stopped` for a hook. |
| `cold` | Present and `true` when this command had to start the keeper. |
| `friction` | In a line written by `nahuali usage --friction`: the text, as its writer gave it. |
| `version` | The version of nahuali that wrote it. |

A line that is not understood is skipped. `NAHUALI_USAGE=off` records nothing.

## What it does not do

- On one machine it does not prove who is speaking. `by` is what the
  speaker declared: a tool that runs agents names them, and an agent can
  name itself. An agent that answers an ask is shown as an agent. On a
  team's server the person is proven; their agents are still whoever they
  say they are.
- It does not encrypt. The memory is as private as the disk it is on.
- It reads every event on every command and folds them in the program.
  That is fast for what a person and their agents write in years.
- Meaning is a likeness. It finds about half of what is said in other
  words, and it is kept apart from what the words find.
- The keeper speaks over a Unix socket. Windows is not supported yet.

## SurrealDB's licence

SurrealDB is under the Business Source License 1.1 until 2030-01-01, when
it becomes Apache 2.0. Its grant allows any use except offering it as a
"Database Service", which the licence defines as an offering that lets
third parties create, manage or control schemas or tables. Running Nahuali
for yourself is plainly allowed. A hosted Nahuali does not hand schemas to
its customers, so it reads as allowed too; that reading should be confirmed
before a hosted service depends on it.
