# Changelog

All notable changes to this project are written here. The format is based on
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.18.1] - 2027-01-02

### Fixed

- the start of a session fits in what a tool lets through ([#48](https://github.com/Arakiss/nahuali/pull/48))

## [0.18.0] - 2027-01-02

### Added

- what is known of a project reaches whoever works on it ([#46](https://github.com/Arakiss/nahuali/pull/46))

## [0.17.0] - 2026-12-27

### Added

- **failing:** `nahuali failing --control N` leaves one session in N untold of what keeps failing, and compares by tool what both run into, with the range the numbers allow. Off until someone asks
- **failing:** a failure that three in four of those told run into all the same is said to be broken, for a person to mend, and agents are no longer told of it when they start

## [0.16.0] - 2026-12-27

### Changed

- **answer:** an agent that closes a question says whose the answer is, with `--from NAME` or `--own`. Without either nothing is kept, and both commands come back ready to run. In a month of real work 83 of the 100 answers kept as decided by an agent were what the person had told it. A question put to an agent with `--to` is still answered by it as it is

### Fixed

- **status:** a decision passed on is shown as of who made it, `decided by ada, passed on by claude-code`, and not as of an agent

## [0.15.0] - 2026-12-27

### Changed

- **lessons:** a lesson is told when its moment is what is done, not when one of its words is somewhere in the command. A file or a folder counts when it is run or changed, not when it is read. A plain word (`bun`) needs another word of the moment in the same command. Asking a tool for its `status` or its version is nobody's moment. Of the 269 lessons told in 30 days of real work, 59% came with the act they are about; of those the new rule tells, 90%
- **lessons:** one whose marks are all plain words is also listed by its moment at the start of a session, for a command may never bring it

## [0.14.4] - 2026-12-27

### Fixed

- **failures:** a known failure is heard in what ended well ([#41](https://github.com/Arakiss/nahuali/pull/41))
- **tui:** the board leaves when asked in a terminal that does not answer ([#40](https://github.com/Arakiss/nahuali/pull/40))

## [0.14.3] - 2026-12-27

### Fixed

- **keeper:** it holds no pipe of whoever started it ([#39](https://github.com/Arakiss/nahuali/pull/39))

## [0.14.2] - 2026-12-27

### Fixed

- **hook:** a message is read whole and the pipe is not waited for ([#38](https://github.com/Arakiss/nahuali/pull/38))

## [0.14.1] - 2026-12-27

### Fixed

- **learn:** a lesson narrowed keeps whose rule it is ([#37](https://github.com/Arakiss/nahuali/pull/37))

## [0.14.0] - 2026-12-27

### Changed

- **status:** a board too long to be read at once is shortened. Tools that run
  agents cut a long answer to its first lines, and in a project of 96 pieces of
  work the 37 KB it took were cut before the first of them. Now the cards last
  changed and the last decisions are whole, the others take a line, and work
  nobody touches is named: 13 KB, with all 96. `--whole` says all of it, and a
  board that fits is as it was

## [0.13.1] - 2026-12-27

### Fixed

- **failures:** the line that says why is kept with the one that says what ([#34](https://github.com/Arakiss/nahuali/pull/34))

## [0.13.0] - 2026-12-27

### Changed

- **recall:** of a long card, only where it stands and the lines that answer,
  with how many are left and what shows them. Thirty-two questions asked of real
  work took 171 KB to read and now take 113, and the longest answer went from
  24.9 to 8.9. `--json` gives the card whole, as before

### Fixed

- **keeper:** one is started at a time, and stop leaves none ([#35](https://github.com/Arakiss/nahuali/pull/35))

## [0.12.0] - 2026-12-27

A lesson that everyone is told is a lesson nobody reads.

### Added

- **hooks:** a lesson that a word alone has brought to 20 agents in a week comes
  with that doubt, and with the command that narrows it. In four days of real
  work one such lesson was told 28 times, of the 68 that any was
- **learn:** `--replaces NAME --when "WORDS"` without a rule keeps the rule and
  changes only when it is told
- **dream:** finds the lessons told too widely

## [0.11.1] - 2026-12-27

### Fixed

- every name the board gives leads to what it names ([#31](https://github.com/Arakiss/nahuali/pull/31))

## [0.11.0] - 2026-12-26

A question nobody answers does not wait for ever in silence.

### Added

- **status:** questions that have waited for more than a week are told apart,
  with any sign that they no longer matter: the work they held is finished, or a
  path they name is gone. At the start of a session each takes one line
- **update:** finishing a piece of work names the questions it held, to who knows
  what became of them
- **dream:** finds the questions nobody answered, the doubtful ones first. In a
  month of real work 21 of 31 open ones had waited for more than a week, and two
  of those showed such a sign. With nine of them in one project, what a session
  reads when it starts is a quarter shorter

## [0.10.0] - 2026-12-26

Nobody has to ask the memory to dream.

### Added

- **hooks:** a lesson that is out of date, or that names a path that is gone, is
  told with that doubt, what the later lesson says and the command that settles
  it. It comes before the command it is about, to the agent that can check it,
  also when the later lesson was learned on another project. `nahuali check`
  shows it too
- **failures:** when a command fails as it did to three other agents and no
  lesson is about it, what one of them ran next and worked is shown there and
  then
- **usage:** how many lessons were told in doubt, and how many failures with what
  worked for another

### Fixed

- **dream:** two projects that use two versions of one thing are no longer taken
  for one lesson out of date

## [0.9.0] - 2026-12-23

The memory goes over what it holds, and does not rewrite itself.

### Added

- **dream:** `nahuali dream` shows what may have to be put right, each with its
  evidence and the command that settles it: lessons a later one leaves out of
  date, lessons that say the same, paths that are gone, failures nobody learned
  from, with what those who got past them ran, and work left behind. It changes
  nothing. On 220 lessons of real work it found the one that had been told 617
  times too many, and five that said the same
- **hooks:** whoever starts first each day on a project is told in one line when
  there is something to put right

### Fixed

- **learn:** a list with commas in `--when` is refused, with how to say it. No
  command has such a list, so the lesson was never told, and having a mark it
  was not listed at the start either. Those there are, and any lesson nobody has
  been told of in 14 days, are now listed by their moment: 10 of 220

## [0.8.0] - 2026-12-23

A correction reaches wherever the mistake did.

### Added

- **learn:** `--replaces LESSON` corrects a lesson, or gathers several into one.
  The old one stops being told and stays in the past; the new one takes its
  moment, its words and its reach. In 28 days of real work a lesson that named a
  model out of use was told 617 times after its correction had been written: the
  old one was for every project, the new one for a single one
- **failures:** what fails in Antigravity is heard too, and told at its next
  call to the model, before its next command. Played again over 28 days, 619 of
  1,109 failures had already stopped three other agents, and the start of a
  session would have named 46% of them
- **mcp:** `learn` takes `fails` and `replaces`

### Fixed

- **show:** a lesson that was retired and a note that was forgotten can still be
  read by name, with why. Their past was kept and there was no way to it

## [0.7.0] - 2026-12-23

### Added

- **failures:** `nahuali failing` says how many agents were told of a failure
  when they started, and how many of those ran into it all the same. It counts
  from this version on

## [0.6.0] - 2026-12-23

What did not reach an agent, now does.

### Added

- **lessons:** one whose moment no command and no error shows, as "when
  changing colours", is listed by that moment at the start of a session. Of 219
  lessons in force, 85 had never been told to anyone; 65 of them are now in
  front of whoever starts
- **failures:** what fails in Codex is heard too. Played again over 28 days, 663
  of 1,415 failures had already stopped three other agents, one alone had
  stopped 244, and the start of a session would have named 40% of them. Each
  tool hears of its own failures; `nahuali failing` shows them all

### Changed

- **learn:** says so when a lesson has no command to wait for

### Fixed

- **setup:** `--hooks` leaves each hook where it was. It moved its own to the
  end, and Codex, which trusts a hook by its place, then ran neither it nor the
  one it had changed places with until they were reviewed again. If that
  happened to you with 0.5.0, open Codex and type `/hooks`

## [0.5.0] - 2026-12-23

It learns from what goes wrong without anyone writing it down. Over 28 days
of real work, 48% of the commands that failed did so in a way that had
already stopped three other agents.

**After upgrading**, run `nahuali setup --hooks` again: there is a new hook.

### Added

- **failures:** in Claude Code, what fails the same way for three agents, or
  on three projects, is said to every agent that starts there, those within a
  session too, and once to one it has just happened to. One line of the error
  is kept, without names, paths, numbers or quotes, on this machine only.
  `NAHUALI_FAILURES=off` stops it
- **learn:** `--fails "WORDS OF THE ERROR"` tells a lesson right after that
  failure
- **failing:** a verb that lists what keeps going wrong, with the lessons
  there are about it

### Changed

- **hooks:** the start of a session waits for the memory to wake. One start
  in eight got only a line that it was asleep
- **hooks:** after a conversation is compacted, an agent is given back whole
  what it had written on its cards, and lessons can be told to it again
- **hooks:** a lesson is told once to each agent. One started within a session
  was not told what the main one had been

## [0.4.0] - 2026-12-23

Recall answers a question. Agents ask in sentences, and until now recall
wanted every word of them: of 105 questions asked in 27 days of work, 83
found nothing by their words.

### Added

- **recall:** ask in a few words or in a sentence, in English or Spanish. What
  holds every word comes first; what is close comes after, and says which
  words it holds or how alike it is
- **recall:** what a card said before can be asked for, and is said to be the
  past
- **recall:** anything is found by its name too, as `recall k3f9q2`
- **benchmark:** measured on LongMemEval-S, a public data set: every source
  among the first five for 91.9% of 470 questions, at least one for 98.7%.
  How, against what, and what it does not say is in `docs/benchmark.md`

### Changed

- **recall:** `--json` says with each thing which words it `holds`, what
  `share` of the question that is, and what it said `before`. `near` now also
  has what holds some of the words
- **keeper:** the database no longer keeps an index of words. An index made by
  an older version is taken out at the first start

### Fixed

- **keeper:** taking in an export, or everything another machine holds, no
  longer grows with the square of its size. A memory of 6,759 events took 30
  seconds at every start and the first commands gave up; it takes under one

## [0.3.0] - 2026-12-23

What 27 days of real use by three agent tools showed, repaired.

**After upgrading**, run `nahuali compact` once: it takes out the commands
that lessons recorded before 0.2.0, which can carry a password, and gives
the disk back. Upgrade every copy of `nahuali` on a machine together: an
older one does not find the keeper of this one.

### Added

- **compact:** write the memory again without what it no longer needs, every
  event checked before the new one takes its place. A real memory went from
  829 MB to 11 MB, and its first command after a quiet while from 6.5 s to
  0.2 s ([#17](https://github.com/Arakiss/nahuali/pull/17))
- **show:** one card, ask, lesson or note whole, and how it got there, also
  over MCP ([#18](https://github.com/Arakiss/nahuali/pull/18))
- **board:** work that was moving and has had no word for 14 days is set
  apart as quiet, in `status`, at the start of a session and on the board
  ([#18](https://github.com/Arakiss/nahuali/pull/18))

### Changed

- **cli:** a line holds 1000 characters instead of 280, and is shown by its
  start where many are shown together. One update in nine was refused for it
  ([#18](https://github.com/Arakiss/nahuali/pull/18))
- **cli:** `--state`, `--summary` and `--holds` are taken as what they mean,
  `atlas/importer` works wherever work is named, and `learn --when` no
  longer needs `--moment` ([#18](https://github.com/Arakiss/nahuali/pull/18))
- **cli:** outside a repository, an update goes to the one project that holds
  that work, and an answer says when a project is started
  ([#18](https://github.com/Arakiss/nahuali/pull/18))
- **deps:** SurrealDB 4.1, which opens a memory written by 4.0
  ([#15](https://github.com/Arakiss/nahuali/pull/15))

### Fixed

- **keeper:** a command with another `TMPDIR` finds the same keeper instead of
  failing after twenty seconds with its update lost
  ([#17](https://github.com/Arakiss/nahuali/pull/17))
- **keeper:** the database no longer grows each time the keeper starts
  ([#17](https://github.com/Arakiss/nahuali/pull/17))
- **recall:** says "8 of 30 things" where it said "8"
  ([#18](https://github.com/Arakiss/nahuali/pull/18))
- **cli:** `nahuali status | head` no longer panics
  ([#17](https://github.com/Arakiss/nahuali/pull/17))

## [0.2.0] - 2026-12-23

### Added

- **lessons:** tell a lesson when a command does it, not when it names it ([#16](https://github.com/Arakiss/nahuali/pull/16))

## [0.1.1] - 2026-11-27

### Fixed

- **hook:** take the session from the hook's input ([#11](https://github.com/Arakiss/nahuali/pull/11))
- **cli:** say what was meant when a call is wrong ([#10](https://github.com/Arakiss/nahuali/pull/10))

## [0.1.0] - 2026-11-27

The first release: a working memory for a person and their agents, with
prebuilt binaries for macOS on Apple silicon and for Linux on x86_64 and
arm64.

### Added

- **Work, asks, decisions:** `status`, `update`, `ask` and `answer`. One card
  per piece of work, overwritten and with its past kept; questions for the
  person that stay in sight until answered, with what they block and the
  answer the agent recommends; the answer kept as a decision.
- **Lessons:** `learn`, `check`, `lessons` and `retire`. A rule learned from a
  failure is told to the next agent at the moment it is about to repeat it,
  and can stop the command once.
- **Notes and recall:** `note`, `forget` and `recall`, strict enough that an
  empty answer is a normal one. With `setup --meaning`, a local model
  (about 220 MB, on the CPU, nothing leaves the machine) also finds what was
  said in other words, kept apart from what the words find.
- **Four marks on everything:** who said it (an agent with its session), whether
  it was verified and by what, when and at which commit, and how far it reaches.
- **The board:** `nahuali` at a terminal, read and answered with the keyboard.
- **Agent tools:** `setup --hooks` brings the board to the start of a session
  and the lessons before a command in Claude Code, Codex, Antigravity and
  Cursor ([#8](https://github.com/Arakiss/nahuali/pull/8)); `mcp` serves the
  same verbs over the Model Context Protocol to any other.
- **Your machines and a team:** `node` brings the memories of your own machines
  together; `team` keeps a shared memory on a SurrealDB server, each person
  seeing what reaches them.
- **Its own health:** `doctor` checks every part and says what to do; `usage`
  reports how nahuali was used and where it got in the way
  ([#4](https://github.com/Arakiss/nahuali/pull/4),
  [#5](https://github.com/Arakiss/nahuali/pull/5)).
- **Releases:** a version is cut, built and published by itself when a change
  that a user meets lands on `main`.

[Unreleased]: https://github.com/Arakiss/nahuali/compare/v0.18.1...HEAD
[0.18.1]: https://github.com/Arakiss/nahuali/compare/v0.18.0...v0.18.1
[0.18.0]: https://github.com/Arakiss/nahuali/compare/v0.17.0...v0.18.0
[0.17.0]: https://github.com/Arakiss/nahuali/compare/v0.16.0...v0.17.0
[0.16.0]: https://github.com/Arakiss/nahuali/compare/v0.15.0...v0.16.0
[0.15.0]: https://github.com/Arakiss/nahuali/compare/v0.14.4...v0.15.0
[0.14.4]: https://github.com/Arakiss/nahuali/compare/v0.14.3...v0.14.4
[0.14.3]: https://github.com/Arakiss/nahuali/compare/v0.14.2...v0.14.3
[0.14.2]: https://github.com/Arakiss/nahuali/compare/v0.14.1...v0.14.2
[0.14.1]: https://github.com/Arakiss/nahuali/compare/v0.14.0...v0.14.1
[0.14.0]: https://github.com/Arakiss/nahuali/compare/v0.13.1...v0.14.0
[0.13.1]: https://github.com/Arakiss/nahuali/compare/v0.13.0...v0.13.1
[0.13.0]: https://github.com/Arakiss/nahuali/compare/v0.12.0...v0.13.0
[0.12.0]: https://github.com/Arakiss/nahuali/compare/v0.11.1...v0.12.0
[0.11.1]: https://github.com/Arakiss/nahuali/compare/v0.11.0...v0.11.1
[0.11.0]: https://github.com/Arakiss/nahuali/compare/v0.10.0...v0.11.0
[0.10.0]: https://github.com/Arakiss/nahuali/compare/v0.9.0...v0.10.0
[0.9.0]: https://github.com/Arakiss/nahuali/compare/v0.8.0...v0.9.0
[0.8.0]: https://github.com/Arakiss/nahuali/compare/v0.7.0...v0.8.0
[0.7.0]: https://github.com/Arakiss/nahuali/compare/v0.6.0...v0.7.0
[0.6.0]: https://github.com/Arakiss/nahuali/compare/v0.5.0...v0.6.0
[0.5.0]: https://github.com/Arakiss/nahuali/compare/v0.4.0...v0.5.0
[0.4.0]: https://github.com/Arakiss/nahuali/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/Arakiss/nahuali/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/Arakiss/nahuali/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/Arakiss/nahuali/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/Arakiss/nahuali/releases/tag/v0.1.0
