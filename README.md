<p align="center">
  <img src="assets/readme/banner.png" alt="nahuali, a working memory for a person and their agents" width="100%">
</p>

<p align="center">
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20or%20Apache%202.0-F6F0E8?style=flat-square&labelColor=1B100C" alt="License: MIT or Apache 2.0"></a>
  <img src="https://img.shields.io/badge/status-being%20built-F7913D?style=flat-square&labelColor=1B100C" alt="Status: being built">
  <img src="https://img.shields.io/badge/runs-on%20your%20machine-F6F0E8?style=flat-square&labelColor=1B100C" alt="Runs on your machine">
  <img src="https://img.shields.io/badge/built%20on-SurrealDB%204-F6F0E8?style=flat-square&labelColor=1B100C" alt="Built on SurrealDB 4">
  <img src="https://img.shields.io/badge/works%20with-Claude%20Code%20%C2%B7%20Codex%20%C2%B7%20Cursor-F6F0E8?style=flat-square&labelColor=1B100C" alt="Works with Claude Code, Codex and Cursor">
</p>

# nahuali

**A working memory for a person and their agents. It says where things stand, what is waiting on you, what was learned, and how far each of those can be trusted.**

When several agents work for you on several projects, the state of the work lives in chat scrollback and in each agent's head. Nahuali gives it one place. An agent says where its work stands and asks what it needs you to decide. You open one board, answer with one key, and the answer is where the agent looks next. What went wrong once is told to the next agent at the moment it is about to do it again, and what goes wrong over and over is learned [without anyone writing it down](#what-keeps-going-wrong-is-learned-by-itself).

Ask it a question in a sentence and every source of the answer is among its first five results for 91.9% of a public set of 470 questions, with no language model and nothing leaving your machine ([how it was measured](docs/benchmark.md)).

Nothing in it is a bare statement. Every card, question and decision carries who said it, whether it was verified or only claimed, when, and at which commit.

> [!NOTE]
> Nahuali is young: until 1.0, a minor version may change the command line. Each release ships binaries for macOS and Linux on [GitHub Releases](https://github.com/Arakiss/nahuali/releases). The eight verbs of its design exist: `status`, `update`, `ask`, `answer`, `learn`, `check`, `note` and `recall`. The screens on this page are drawn by the real interface on invented data.

## Why

These happened in real work, and each is a failure of memory, not of the model.

- After hours of work, nobody can say where things stand without digging through git and old messages.
- A question for the person is asked at the end of a long message, goes unanswered, and is asked again ten times because it lives nowhere.
- A lesson is written down somewhere and arrives after the mistake is made again.
- Ninety-four agents run into the same error on the same day, and none of them knows about the others.
- Automatic recall brings in something unrelated, once something private.
- Nobody can tell what was verified from what an agent merely reported.
- Writing things down costs a forced paragraph at every stop.

## What it holds

| Thing | What it is | Its life |
| --- | --- | --- |
| Work | A named piece of work with one card: what is true now, what is done, what is next | The card is overwritten. Its past stays readable behind it, with `nahuali show NAME`. Work nobody touches in 14 days is set apart as quiet |
| Ask | A question for you, with what it blocks and the answer the agent would give | Open and in sight until someone closes it. It never expires |
| Decision | An answered ask | Kept, with who decided |
| Lesson | A rule learned from a failure, with the moment it applies | Shown when that moment comes, in a command, in an error or, if neither shows it, by its moment when a session starts. Retired when it stops being true |
| Note | Something worth knowing | Kept until it goes stale and is forgotten |

Every one of them carries the same four marks.

| Mark | Says |
| --- | --- |
| who | You said it, an agent saw it, or an agent passes on what another told it. An agent is named with the session it spoke in, so two sessions of one tool are two speakers |
| how sure | Verified, and by what, or only claimed |
| as of | The moment and, for work in a repository, the commit |
| reach | The project it belongs to, and whether it is private to it |

## What it looks like

<table>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/tui/board-120x36.png" alt="The board: two questions waiting on the person, three pieces of work in motion with their one-line cards, what was learned this week, and the axolotl looking worried because a question has waited two days">
      <br><sub>The board. What waits on you comes first, then the work, and how much of it is verified.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/tui/board-question-120x36.png" alt="A question opened: what it blocks, the recommended answer, its four marks and its past">
      <br><sub>A question, with what it blocks, what the agent recommends, and its marks.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/tui/board-work-120x36.png" alt="A piece of work opened: its card, what is done, what is next, its four marks and every earlier state of the card">
      <br><sub>A piece of work. The card says what is true now, and its past is one step behind.</sub>
    </td>
    <td width="50%" valign="top">
      <img src="docs/screenshots/tui/recall-120x36.png" alt="The recall screen: a question typed at the top, one thing found by its words, and under it, apart, one thing close in meaning with how alike it is">
      <br><sub>Asking the memory. What holds every word comes first; what is only close is apart, and says why.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <img src="docs/screenshots/tui/board-80x24.png" alt="The same board in a terminal of 80 by 24 characters">
      <br><sub>The same board at 80×24. The axolotl falls back to half blocks where a terminal has no images.</sub>
    </td>
    <td width="50%" valign="top"></td>
  </tr>
</table>

The axolotl is not decoration. It is worried when a question has waited two days, listening when one is open, thinking when work is blocked, and happy when nothing waits on you.

## How agents use it

Through one small command. The project, the commit and the time are recorded for the agent, so it adds only judgement.

```sh
nahuali status                       # before starting: open asks, the cards, what was decided lately
nahuali update importer \
  --line "tests green, review left" \
  --done "parser for the old format" \
  --next "open the review" \
  --verified "cargo test, 42 passing"   # without this the update is recorded as only claimed
nahuali ask "Ship behind a flag, or wait for the audit?" \
  --work importer --blocks "release 0.4" --recommends "behind a flag"
nahuali answer k3f9q2 "Behind a flag." --from ada   # you said it in the chat: it is kept as your decision
```

This is what an agent reads when it starts.

```text
atlas · 1 waiting on the person · 2 pieces of work

WAITING ON THE PERSON
  ask:k3f9q2  Ship behind a flag, or wait for the audit?
              blocks release 0.4 · holds importer · recommends behind a flag
              asked by claude-code, an agent · 2 d ago

WORK
  importer  waiting on ask:k3f9q2 · tests green, review left
            done: parser for the old format
            next: open the review
            claude-code · this session · verified by cargo test, 42 passing · 12 min ago · commit abc1234
  pricing   not started
            codex 7e5f19 · claimed · 1 d ago

DECIDED IN THE LAST 7 DAYS
  ask:9x8y7z  Which of the two logos goes on the cover?
              answer: The blue one.
              decided by ada · 3 h ago
```

A board too long to be read at once is shortened, because the tools that run agents cut a long answer to its first lines. The cards last changed and the last decisions are whole, the others take a line, and work nobody touches is only named. `nahuali status --whole` says all of it.

A piece of work is never set to "waiting on the person" by hand. It waits while an open ask names it and stops waiting when that ask is closed. An agent that closes one has to say whose the answer is: yours, passed on with `--from`, or its own, with `--own`, and then it is shown as decided by an agent.

A question that has waited for more than a week is told apart, in one line, with any sign that it no longer matters: the work it held is finished, or a path it names is gone. Of 105 questions answered in a month of real work, half were answered within half an hour and nineteen in twenty within three days; later than that, hardly any was. Whoever finishes a piece of work is told of the question it held, because that is who knows what became of it. Nothing is answered or withdrawn by itself.

An agent's word carries the session of the tool it spoke in. What the session reading wrote says `this session`; what another session wrote carries the end of that session's id, `codex 7e5f19`, and is another agent's work, even when it is the same tool.

### A lesson arrives at the moment of the act

A lesson has a rule and the moment it applies. Its rule is not read out at the start of a session, where it would be one more paragraph to skim. It is shown when an agent is about to do the thing it is about.

```sh
nahuali learn "Agent worktrees start from the default branch, not from the branch you are on" \
  --moment "before spawning an agent in its own worktree" \
  --when "worktree add"
```

```text
$ git worktree add ../atlas-side -b side

nahuali · learned before, and it applies to what you are about to do
  lesson:k39s92  Agent worktrees start from the default branch, not from the branch you are on
                 when: before spawning an agent in its own worktree
                 matched: worktree add · learned by claude-code, an agent · 3 d ago · shown twice
```

| Rule | In practice |
| --- | --- |
| Its words decide | A lesson applies when the words that mark its moment are in the command, whole, in their order and almost unbroken. The answer is the same every time and says which mark brought it |
| What is done, not what is named | The command is read as the shell reads it. `grep push`, a commit message that says "push", a script's text or `--help` do nothing, and bring nothing |
| The command is not kept | Only the mark that brought the lesson is recorded. A command can carry a password |
| Strict | Half a moment is not the moment. "No lesson applies" is the usual answer |
| Once per session | An agent that has been told is not told again |
| It can stop the act | A lesson marked `--stop` refuses the command once. Running it again goes through, and the stop is recorded |
| Meaning is for whoever asks | `nahuali check` also shows lessons close in meaning, marked as likenesses. Before a command, unasked, only the words speak: replayed on 600 real commands, meaning brought five lessons and none was needed |
| Measured on real work | Of the 269 lessons that the rule of 0.14 told in 30 days of real work, judged by hand, 159 came with the act they are about, 59%. The rule of today keeps 147 of those and 17 of the other 110: 90%. Half of them were set aside while it was written; there it scored 76% at first, and a fault that this half showed was then put right. So 90% is what it does on commands it was fitted to, and use has still to confirm it. In most of them the command does not show whether the condition of the lesson holds: whoever is told judges that |
| No command shows some moments | "When changing colours" is in no command. Such a lesson is listed by its moment, not its rule, at the start of a session: about twenty lines at most, the project's own and the newest first. Of 85 lessons nobody had ever been told, 65 are now in front of whoever starts |
| It can be wrong | `nahuali lessons --told` says which are told most; `nahuali retire` takes a lesson out when it stops being true |
| One word is not a moment | A file or a folder counts when it is run or changed, not when it is read. A plain word, `bun`, counts when the command also has another word of the moment. If it still brings a lesson to 20 agents in a week, the lesson comes with that doubt, and `nahuali learn --replaces NAME --when "bun install"` narrows it and leaves the rule as it is |
| It can go out of date | `nahuali learn "WHAT IS TRUE NOW" --replaces NAME`. The correction reaches wherever the old one did and comes at the same moment, and the old one is no longer told. Its past is kept |

With `nahuali setup --hooks` this runs by itself before each command in Claude Code and in Codex. Anywhere else an agent asks: `nahuali check "what I am about to do"`.

### What keeps going wrong is learned by itself

Agents repeat each other's mistakes, and hardly ever write them down. Over 28 days of real work, 48% of the commands that failed did so in a way that had already stopped three other agents.

With the hooks in Claude Code, Codex and Antigravity, Nahuali hears each failure and keeps **one line of what the error says, without its names, paths, numbers and quotes**. When a shell says the cause in one line and what came of it in the next, both are kept. When three agents on a project, or three projects, have run into the same one:

- every agent that starts there is told, in Claude Code also those started within a session: at most five lines;
- one it has just happened to is told how often it happens, once, and asked to leave what avoids it;
- what is left comes back at that moment, right after the failure.

```sh
nahuali failing
nahuali learn "Name the worktree after the branch" --fails "fatal already exists"
```

```text
atlas · what keeps going wrong, in the last seven days

    4 agents of claude-code  fatal: … already exists
              told to 2 when they started; 1 ran into it all the same
              lesson:q7m2xd  Name the worktree after the branch
```

Played again over those 28 days, the five lines would have named 29% of all failures in Claude Code before they happened, 40% in Codex, where a single one had stopped 244 agents, and 46% in Antigravity. Whether an agent then avoids them is counted from 0.7.0 on: `nahuali failing` says how many were told when they started, and how many of those ran into it all the same.

To know whether telling an agent changes anything, some have to go without. `nahuali failing --control 5` leaves one session in five untold, drawn by its name, and `nahuali failing` compares what both run into, by tool, with the range those numbers allow. It is off until you ask, and it says "it cannot be said yet" for as long as that is so. Lessons are told to all.

A failure that three in four of those told run into all the same is no mistake of theirs: something is broken. Agents are no longer told of it, and `nahuali failing` says so to you.

| Rule | In practice |
| --- | --- |
| Never the command | Only the line of the error, with a gap for what is of that one time. An error can repeat a password; a quoted text, a value, a path or an address is not kept |
| Local only | `<home>/local/failures/`, readable by you alone, thirty days. It does not go to another machine or to a team |
| It can be off | `NAHUALI_FAILURES=off` |
| Claude Code, Codex and Antigravity | It is read from the record each keeps of its own session. How one tool fails says little to an agent of another, so each hears of its own. The lessons with `--fails` need it too |

### It starts by knowing what was decided

The code says what a program does. It does not say what was turned down, or why. So a session starts with the notes of its project, by their start: what the person said first, then what agents found out, the newest before the rest, in at most 3 KB, or less when the board is long: all of it together stays under the 10,000 characters a tool lets through. What does not fit is counted, and `nahuali recall` finds it.

When Claude Code compacts a long conversation, the agent forgets what it was told. Nahuali then gives it back what it had written on its own cards, whole, and tells it again the lessons whose moment comes.

### It dreams, and does not rewrite itself

What is held goes out of date, and says the same thing twice. Other memories have a model go over them and write them again. Nahuali goes over what it holds and shows what it doubts, with its evidence and the command that settles it.

Nobody has to ask for it. With the hooks, a doubt comes with the lesson it is about, before the command, to the agent that is there and can check it:

```text
  lesson:mvtqzj  Draw the maps with painter-6.2, never by hand
                 when: before drawing a map
                 in doubt: it names painter-6.2, and a later lesson painter-6.3
                   lesson:c4k8wd · atlas · 9 d ago: painter-6.3 took the place of painter-6.2
                   once you have seen which is true: nahuali learn "…" --replaces mvtqzj --replaces c4k8wd
                   right as it is: nahuali dream --fine n0da7t
```

And when a command fails as it did to three other agents, the next thing read is what one of them ran that worked. To see all the doubts at once:

```sh
nahuali dream
```

```text
atlas · 2 things to put right. Nothing was changed: judge each before you settle it

OUT OF DATE  dream:n0da7t
  one lesson names painter-6.2, and a later one painter-6.3
  lesson:mvtqzj  Draw the maps with painter-6.2, never by hand
    every project · told 214 times · 24 d ago
  lesson:c4k8wd  painter-6.3 took the place of painter-6.2
    atlas · told 3 times · 9 d ago
  if one took the place of the other: nahuali learn "…" --replaces mvtqzj --replaces c4k8wd

NOBODY LEARNED  dream:h2x9rs
  9 agents ran into this, and no lesson is about it
  (eval): command not found: timeout
  failed: timeout 60 bin/build --all maps
    worked: bin/build --all maps
  if you see what avoids it: nahuali learn "WHAT TO DO INSTEAD" --fails "WORDS OF THE ERROR"
```

| It looks for | How |
| --- | --- |
| Lessons out of date | One names a version, and a later one names the same thing with another |
| Lessons said more than once | They are alike in meaning, or in their words when there is no model |
| Paths that are gone | A lesson names a whole path that is not on this machine |
| Failures nobody learned from | They keep stopping agents and no lesson is about them. What those who got past them ran is read from their own records at that moment, with passwords and keys left out, and is not kept |
| Questions nobody answered | They have waited for more than a week. Those that seem not to matter any more come first |
| Lessons told too widely | A word alone brought one to 20 agents or more in a week |
| Work left behind | It was moving and has had no word for 14 days |

A version, a path and a lesson told too widely come with their lesson. For the rest, whoever starts first each day on a project is told in one line that there is something to put right. `--fine NAME` leaves something as it is for good, `--all` looks at every project. Nothing is lost by settling: a lesson that was replaced can still be read with `nahuali show`.

On a copy of a real memory, over the 136 lessons one project hears, an agent that was told nothing but to run it settled its six findings in one go: 14 lessons became 6, one of them had been sending agents to a model out of use, and two contradicted each other.

It does not rewrite on its own because we found no proof that it helps. In [a public test of memories that sleep](https://arxiv.org/abs/2608.20664), the one that consolidated solved 95 of 180 tasks and the one that kept everything as it was, 89: a difference its author does not take for one.

### Ask it a question

```sh
nahuali recall "why was the importer blocked by the vendor?"
```

```text
atlas · known about "why was the importer blocked by the vendor?": 2 things
  work:atlas/importer  importer
                       done · shipped
                       claude-code · claimed · 1 d ago
                       it said, 6 d ago: moving · blocked: the vendor's sandbox rejects our certificate

CLOSE (some of the words, or other words; judge them)
  work:atlas/pricing  pricing
                      moving · waits for the importer
                      claude-code · claimed · 1 d ago
                      holds importer · 0.77 alike
```

A question is asked in a few words or in a sentence, in English or in Spanish. Recall looks through the cards, the decisions, the lessons and the notes, and through **what each card said before**: a card is overwritten, and what it said last week can still be asked for.

| Rule | In practice |
| --- | --- |
| Every word first | What holds all you asked for comes first. The rest is apart, under CLOSE, and says which words it holds or how alike it is |
| A rare word counts more | A ticket number says more than "the client". What holds too little of the question is not offered |
| The past says it is the past | `it said, 6 d ago` stands under what is true now, never in its place |
| The lines that answer | Of a long card it gives where it stands and the lines with most of what was asked, then how many are left and the command that shows them. `--json` gives the card whole |
| Nothing is a normal answer | "Nothing known" is what an agent is told to repeat instead of guessing |
| Another project may know | When nothing here holds every word and another project does, the answer names it |
| Private stays private | Nothing private to another project is ever offered |

A project that changes its name keeps what it knew: `nahuali rename atlas borealis`. Nothing written changes, and `nahuali rename atlas atlas` gives it back.

### What is said in other words

```sh
nahuali setup --meaning     # once: a multilingual model, 220 MB, that runs on this machine
nahuali recall "cuándo es la auditoría"      # finds the note about the audit, in English
```

With the model installed every thing also carries a vector, kept in the database. Nothing leaves the machine: the model runs in the keeper, on the CPU, in about seven milliseconds a question. It adds what no word finds, and puts in better order what the words found.

### How well it finds

Measured on [LongMemEval-S](https://arxiv.org/abs/2410.10813), 470 questions, each asked of about 48 long conversations, by the same code `recall` runs, with no language model in the loop:

| | Every source among the first five | At least one |
| --- | --- | --- |
| nahuali, words and meaning | **91.9%** | **98.7%** |
| nahuali, words only | 87.0% | 97.4% |

How it was run, what others have published on the same data, and what this does not say: [`docs/benchmark.md`](docs/benchmark.md).

### Your own machines

```sh
nahuali node listen                                  # on the computer that stays on at home
NAHUALI_KEY=… nahuali node join pc.local:8746        # once, on each of your other machines
```

Every machine keeps a whole memory and works with no network. When two of them can see each other, each takes from the other the events it lacks. A memory is a set of events that never change, so there is nothing to merge and nothing to decide: the same events give the same state everywhere.

| Rule | In practice |
| --- | --- |
| Local first | A machine out of reach works on, and catches up when it is back |
| One that stays on is enough | Two laptops that only ever go to the computer at home end up holding the same |
| No server to install | The machine at home runs `nahuali`, nothing else |
| Sealed with one key | Drawn once and shared by your machines. Someone else on the Wi-Fi can neither read a message nor put an event in |

How to set up the machine at home, on Linux or inside Windows with WSL, is in [`docs/home.md`](docs/home.md).

### A team

```sh
nahuali team init ws://memory.example.com:8000    # once, by whoever runs the SurrealDB server
nahuali team add bob ws://memory.example.com:8000 # prints the passphrase bob joins with, once
NAHUALI_PASS=… nahuali team join ws://memory.example.com:8000 --name bob
```

Several people, each with their own agents, on one memory. Every verb works as before, and two things are new.

```sh
nahuali ask "Which of the two logos goes on the cover?" --to bob   # it waits on bob's board, not yours
nahuali note "What I want to raise in my review" --mine           # only you and your agents ever see it
```

| Rule | Who keeps it |
| --- | --- |
| A person reads what is shared and what is only theirs | The database server. What is only someone else's is never sent to your machine |
| A person writes only in their own name | The database server. A changed copy of Nahuali cannot write as someone else |
| Nothing written is changed or deleted | The database server |
| A line cannot say another person spoke | Every reader. It is read as its own person reporting what the other said |

No copy of Nahuali has to be trusted for these to hold: they are permissions of the SurrealDB server, defined by `nahuali team init`, and running it again brings a server to the current ones. Each machine keeps its own keeper, which signs in as its person and keeps the search index and the vectors on its own disk. `nahuali team leave` goes back to the memory on the machine, which was never touched.

### Any tool

```sh
nahuali setup            # writes the one page an agent reads, for Claude Code, Codex, Antigravity and Cursor
nahuali setup --hooks    # also, in each: the board at the start of a session, lessons before a command; in Claude Code, Codex and Antigravity, what keeps failing
nahuali mcp              # the same verbs over the Model Context Protocol
nahuali doctor           # whether every part is right, and what to do about the ones that are not
nahuali usage            # how it was used here lately, and where it got in the way
```

With the hooks, an agent is also reminded when its card may be old: when you next speak and there were commits since the card was written, once for each commit, stopping nothing.

The board at the start of a session is kept short however much is held: every question waiting on you, the eight pieces of work changed last and the last three decisions, about 2 KB, then a line that says how much more `nahuali status` shows. Finished work is not in it. The start of a session waits for the memory to wake, a fraction of a second. A hook before a command never waits: when no keeper is running it starts one and says nothing.

`nahuali setup --remove` takes out exactly what it put in and leaves the tools' own files as they were. What an agent is told about Nahuali is one page: [`skills/nahuali/SKILL.md`](skills/nahuali/SKILL.md).

### What it records about its own use

Every command, every call over MCP and every hook adds one line to a file on this machine, so that whoever keeps Nahuali can see how it is really used and repair it from that, not from a guess.

```sh
nahuali usage                  # the last 7 days: each verb, who calls, what failed, what was typed and does not exist
nahuali usage --since 30d --json
nahuali usage --friction "recall needed every word and I had to guess three times"
```

| Rule | In practice |
| --- | --- |
| Never what was said | A line holds the verb, the names of the flags, who called, the project, how long it took and how it ended. Not the words of a card, an ask, a note or a recall, and not the value of any flag. A sentence typed where a verb goes is kept as `(not a word)` |
| What does not exist is kept | A verb or a flag that Nahuali does not take is the clearest sign of what an agent expected to find, so it is kept by name and counted |
| Friction is said on purpose | `--friction` is the one text it keeps: a line an agent or the person writes about Nahuali itself, when it got in the way |
| Local only | The lines stay in `<home>/local/usage/`, one file a month. Nothing is sent anywhere, and nothing goes to another machine with the memory |
| It holds nobody up | A line is written after the command has answered. If it cannot be written, the command does not know |
| It can be off | `NAHUALI_USAGE=off` and nothing is recorded. `nahuali doctor` says which it is |

## The memory is yours

The memory lives in a database on your own machine, an embedded [SurrealDB](https://surrealdb.com), and comes out of it as plain lines of text whenever you ask.

```text
~/.local/share/nahuali/
  db/                  the database
  log/*.jsonl          lines to take in, from an export or from another machine
```

| Property | In practice |
| --- | --- |
| Nothing to install or manage | The first command that needs the memory starts the one process that keeps the database open. It leaves by itself when nobody speaks to it. No service, no password |
| Many at once | The board stays open while a dozen agents write. They all talk to that one keeper |
| Out as plain text | `nahuali export` prints every event as one line of JSON, with the time, who wrote it, how sure they were and what happened |
| In again, anywhere | A memory takes in the lines it finds in its `log/` folder, each one once. A backup, a move to another machine and two machines sharing a memory are all that same step |
| Order does not matter | The state is the events in order of their time. The same events give the same state wherever they came from and however often they arrive |

The whole format is in [`docs/format.md`](docs/format.md).

## How it works

```text
agents ── nahuali update / ask ──▶ the keeper ◀── nahuali answer ── you, on the board
                                       │
                                       ├─ SurrealDB: every event, added and never changed
                                       └─ folded in order of time ─▶ cards, open asks, decisions
```

Everything that happens is one event, added and never changed. What is true now is those events folded in order, so any card can be explained by the events behind it.

The rules live in [`nahuali-core`](crates/nahuali-core), which has no clock, no network and no process of its own, and does not know where events are kept. Whatever runs it says what time it is and who is speaking. Behind the command it is kept by SurrealDB. It also ships a store of plain files with no database at all, for a machine too small or too simple to run one.

| Crate | What it is |
| --- | --- |
| [`nahuali-core`](crates/nahuali-core) | The events, the fold and the verbs |
| [`nahuali-cli`](crates/nahuali-cli) | The `nahuali` command, the keeper of the database, the hooks and the MCP server |
| [`nahuali-embed`](crates/nahuali-embed) | The model that turns text into vectors, run in process on the CPU |
| [`nahuali-bench`](crates/nahuali-bench) | Recall measured on public data ([`docs/benchmark.md`](docs/benchmark.md)) |
| [`nahuali-view`](crates/nahuali-view) | The screens as a view model, with no dependencies |
| [`nahuali-tui`](crates/nahuali-tui) | The terminal renderer, with the animated axolotl |

## Running it

Download the archive for your machine from the [latest release](https://github.com/Arakiss/nahuali/releases/latest) (macOS on Apple silicon, Linux on x86_64 and arm64), check it against its `.sha256`, and put `nahuali` on your `PATH`:

```sh
tar -xzf nahuali-v*-aarch64-apple-darwin.tar.gz
install nahuali-v*-aarch64-apple-darwin/nahuali ~/.local/bin/
nahuali help
```

The macOS binary is not signed yet. Downloaded with a browser, macOS keeps it from running until you clear the quarantine: `xattr -d com.apple.quarantine ~/.local/bin/nahuali`.

Or build it with a Rust toolchain:

```sh
cargo install --locked --path crates/nahuali-cli
```

To see the interface on invented data, without a memory of your own:

```sh
cargo run -p nahuali-tui --example board
```

## Self-hosted, and a cloud beside it

Nahuali is meant to be open source that you run on your own machine or server, with a hosted service beside it for those who would rather not run it. The hosted service will run this same program, one separate installation per customer. Nothing is held back from the open version to make the hosted one better.

This repository is kept, from its first commit, as if it were already public. What belongs in it and what never does is in [`docs/boundaries.md`](docs/boundaries.md).

## What it does not do yet

- On one machine it does not prove who is speaking: "who" is what the speaker declared. On a team's server the person is proven by their passphrase, and their agents are still whoever they say they are.
- A team's passphrase is kept in a file only your user can read, not in a keychain.
- It does not encrypt. The memory is as private as the disk it is on.
- It does not run on Windows itself. It runs on Linux inside Windows (WSL), where it has not been tried yet.
- Meaning is a likeness, not an understanding. What is under CLOSE has to be judged by whoever asked: on real questions about one in four of the first answers there was about something else. Without the model there are only the words.
- The hooks are for Claude Code, Codex, Antigravity (`agy`) and Cursor. Codex runs them only after you review them once, in its `/hooks`. Antigravity and Cursor cannot add words to a command they let through, so a lesson that does not stop it is said right after it. Other tools use the command or MCP.
- What keeps failing is heard in Claude Code, Codex and Antigravity, not in Cursor. That telling an agent helps is counted, not yet shown.

## Roadmap

In this order, each when it is done. There are no dates.

1. ~~The cards and the asks, the verbs `status`, `update`, `ask` and `answer`, and the board on real work.~~
2. ~~Lessons, and `check`. An agent about to do something is told the lessons that apply, at that moment.~~
3. ~~Notes and `recall`, strict enough that an empty answer is a normal one.~~
4. ~~The same verbs over MCP, so no agent tool is special.~~
5. ~~Search by meaning beside search by words, on this machine.~~ And in one order, measured on public data.
6. ~~A team: several people on one memory, each seeing what reaches them.~~
7. ~~Your own machines: each with its memory, brought together when they meet.~~
8. ~~Releases you can install without a toolchain.~~
9. ~~What keeps going wrong, learned by itself.~~ Next, whether telling it helps, once there are weeks of real use to count.

A hosted service is not on this list. It may come one day; for now Nahuali is for one person, their agents and their own machines.

The definition the design starts from is [`docs/product.md`](docs/product.md).

## Brand

In Mesoamerican tradition a nahual is a person's animal double. The axolotl is ours. It never finishes growing up and it grows back what it loses, which is a fair description of a memory worth having. The name Nahuali and the axolotl are not covered by the licence of the code ([`assets/README.md`](assets/README.md)).

## License

The code is under either of the [MIT licence](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option. The name Nahuali and the axolotl are not covered by it: see [`assets/README.md`](assets/README.md). How to report a vulnerability is in [`SECURITY.md`](SECURITY.md), and how to contribute in [`CONTRIBUTING.md`](CONTRIBUTING.md).
