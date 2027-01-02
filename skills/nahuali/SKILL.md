---
name: nahuali
description: The working memory you share with the person and with other agents. Use it when you start work on a project (read where things stand), when a piece of work changes state, when you need the person to decide something, when something went wrong that should not happen twice, and before answering anything about past work or decisions. Not a log of what you did.
---

# Nahuali

One memory for the person and every agent that works for them. It answers
where things stand, what is waiting on the person, what was learned, and how
far each of those can be trusted. The person sees it as a board.

Eight verbs. Every one records who you are, the project, the commit and the
time for you. `nahuali VERB --help` says what one of them takes.

## When you start

```sh
nahuali status
```

For this project: the questions waiting on the person, each piece of work
with its one-line card, and what was decided in the last seven days. Read
the decisions: an answer to a question you or another agent asked is there
and nowhere else. "Nothing held yet" is a correct answer. Long texts are
shown by their start: `nahuali show NAME` gives one card, ask, lesson or
note whole. Where there is a lot of work it is already cut to what can be read
at once, so do not pipe it through `head`: the cards last changed are whole, the
rest take a line or are only named, and `--whole` says all of it. Work under QUIET has had no word in 14 days: do not take what
it says as true. If you know it is over, close it with `--status done`. A card marked
`this session` is yours; one with a tag after the agent's name, as in
`claude-code 0a41b6`, is another session's, and another agent may be on it.

With the hooks, a session starts with a short version of this: every
question waiting on the person and the work changed last. When it says
there is more, or that the memory did not answer in time, run `nahuali status`.

It also lists **what is known about the project**: its notes, by their start,
with what the person said first. They hold what was decided and why, which the
code does not say. Before you propose or decide something one of them is
about, read it whole with `nahuali show NAME`.

It may also list **what keeps failing here**: errors that stopped three or
more agents in the last seven days. Do not repeat them.

## When the state of your work changes

```sh
nahuali update importer --line "tests green, review left" \
  --done "parser for the old format" --next "open the review" \
  --verified "cargo test, 42 passing"
```

- The name (`importer`) is yours to choose: lower-case, digits, dashes.
  The first update starts the work; later ones overwrite its card.
- `--line` is what is true now, in one line: best under 280 characters,
  1000 at most. Not what you did.
- `--verified "by what"` only when you checked it yourself, just now, and
  can say how. Without it the update is recorded as claimed. Never write
  `--verified` for something another agent told you; use `--from NAME`.
- `--blocked "by what"` when it cannot go on; `--status done` when it is
  finished.
- Outside a repository, say `--project NAME`: the directory is not one.

Update when something changed. Not at every stop, and not to narrate.

## When the person has to decide

```sh
nahuali ask "Ship the importer behind a flag, or wait for the audit?" \
  --work importer --blocks "release 0.4" --recommends "behind a flag"
```

Ask here instead of at the end of a message. The question stays on the
person's board until it is answered, and the work it names shows as
waiting on them. Always give `--recommends`: the answer you would give.
Do not repeat the question in chat. Go on with whatever does not depend
on it, and find the answer in `nahuali status` later.

`nahuali answer ASK "text" --from NAME` closes an ask and makes it a decision
of whoever gave it. Answers are the person's to give, and most are given in
conversation: record there and then what they said, with their name in
`--from`, so that it is kept as theirs. `--own` is for what you decided
because they left it to you. If the question no longer matters:
`nahuali withdraw ASK "why"`.

A question asked more than a week ago will probably not be answered on the
board. If what you know now settles it (the work was finished another way,
the file is gone, the project was dropped), withdraw it and say why. If it
still matters and the person is speaking with you about that work, ask them
in one line and record what they say. Never answer it yourself.

## When something went wrong that should not happen twice

```sh
nahuali learn "Agent worktrees start from the default branch, not from the branch you are on" \
  --moment "before spawning an agent in its own worktree" \
  --when "worktree add"
```

- The rule is what to do or to know. The moment is when it matters.
- `--when` is what that moment looks like in a command: two or three words
  as the command writes them, in their order (`git push`, `i18n/es.json`).
  Not a sentence, and not one common word: `bun` or `push` alone comes with
  every command that has it. Give it whenever you can; without it the words
  of the moment are used, which is less exact. Repeat `--when` for other
  shapes of the same moment.
- `--fails "WORDS OF THE ERROR"` when the mistake shows only in how it
  fails: `nahuali learn "Write the path whole" --fails "rm cannot verify
  variable"`. It is told right after that failure. When you are told that a
  failure keeps stopping agents and you find what avoids it, leave it so.
  `nahuali failing` lists them.
- `--replaces lesson:NAME` when it corrects a lesson there is, or gathers
  several (repeat it). The old one stops being told, and the new one reaches
  wherever it did and has its moment and its words, unless you give others.
  Do this instead of writing a second lesson beside one that is out of date:
  both would be told.
- `--everywhere` when it is not about this project. `--stop` when repeating
  the mistake is costly enough that the command should be refused once.

A lesson is shown when someone is about to do the thing it is about. One
with neither `--when` nor `--fails` cannot be: the start of a session lists
it by its moment. When a moment listed there is about what you are going to
do, read the lesson first: `nahuali show lesson:NAME`.

## Before doing something that may have gone wrong before

```sh
nahuali check "git worktree add ../side -b side"
```

It prints the lessons whose moment this is, or "no lesson applies", which
is the usual answer. Where the tool you run in supports it, this happens by
itself before each command, and you see a lesson only when one applies. If
a command is refused with a lesson, read it; if you still mean the command,
run it again. If a lesson is no longer true: `nahuali retire NAME "why"`, or
`nahuali learn "WHAT IS TRUE NOW" --replaces NAME`.

## When a lesson comes in doubt

A lesson can come with `in doubt:` under it: a later one names another
version, or a path in it is not on this machine. Do not follow it as it is.
See which is true, as part of what you are doing, and leave it settled with
the command it gives, so the next agent does not meet the same doubt.

The doubt can also be about when it is told: one word alone brings it to
everyone. If it has nothing to do with what you are doing, narrow it. The rule
stays, only its moment changes: `nahuali learn --replaces NAME --when "bun install"`.

## When the memory says something has to be put right

```sh
nahuali dream
```

It shows lessons out of date or said twice, paths that are gone, failures
nobody learned from and work left behind, each with its evidence and the
command that settles it. It changes nothing: you judge. When your own work
leaves room, take one or two.

- Settle only what you can check. Look at the file, the version or the code
  before you say what is true now; two lessons that look alike may be about
  two different things.
- One lesson in the place of several says all that they said that is still
  true, in its own words, not the first one again.
- What is right as it is: `nahuali dream --fine NAME`. When you cannot tell,
  leave it.

## Something worth knowing that is not the state of a work

```sh
nahuali note "The audit is on the 20th; the client sends the files a week before" \
  --tag dates --about importer
```

One or two sentences, with the words someone would look for. Not a diary.
What the person decides, prefers or turns down about the product is worth a
note the moment they say it, with why and `--from` their name: every session
on that project starts by seeing it, whichever tool runs it.
`nahuali forget NAME "why"` when it goes stale.

## Before answering about the past

```sh
nahuali recall "audit date"
```

Ask in a few words or in a sentence, in the language of the work. It returns
cards, decisions, lessons and notes, each with who said it, how sure they
were and when. Of a long card it gives where it stands and the lines that
answer; `+29 more lines` is the rest, and `nahuali show NAME` has it whole.
"it said, 3 d ago: …" under a card is what it said then, not
what is true now. "Nothing known" is a correct answer: say so instead of
guessing. `--all` looks in every project. "ELSEWHERE" names other projects that
hold every word when this one does not: look there before you say that nothing
is known. If that project is this one under an older name,
`nahuali rename OLD` joins them.

What holds every word comes first. Under "CLOSE" comes what holds some of
them or says something alike in other words, with which words or how alike:
read each one and use it only if it is really about what you asked.

## Reach

When several people share the memory, `nahuali ask … --to NAME` puts the
question to that person instead of the one you work for, and `--mine` on
anything keeps it to the person you work for and their agents: use it for
what is personal, never for what the team needs to know.

Add `--private` to anything that must not be shown to work on another
project. `--all` on `status` and `recall` shows every project, without what
is private to another one.

## When nahuali itself gets in your way

```sh
nahuali usage --friction "recall found nothing for 'deploy date'; the note says 'release day'"
```

One line, about the tool, not about the work: a verb or flag you expected
and did not find, an answer that misled you, something slow or confusing.
Whoever keeps nahuali reads these in `nahuali usage`, with what each verb
was used for and where it failed, and repairs it from that. Every call is
already counted without its words; the friction line is the only text kept,
so say what happened, not anything private.

## What it is not for

A diary of your session, a place to store long text, or a substitute for
commit messages. One card per piece of work, one line per card.
