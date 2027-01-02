//! What is true now: the log folded in order.
//!
//! The order is the moment of each event and then its id, never the order
//! of the files or of the lines in them. Two copies of the same lines, read
//! in any order, give the same state: that is what lets two machines share
//! a log by copying files.

use std::collections::BTreeMap;

use crate::event::{Actor, Event, Status, Sure, What};
use crate::fails;
use crate::id;
use crate::rank::{self, Texts};
use crate::time::Time;
use crate::words::{self, Doing};

/// The four marks of an item: who, how sure, as of when, how far it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Marks {
    pub who: Actor,
    pub sure: Sure,
    pub at: Time,
    pub commit: Option<String>,
    pub project: String,
    pub private: bool,
    /// The person the speaker works for, when the line says.
    pub person: Option<String>,
    /// Only that person and their agents see it.
    pub mine: bool,
    /// The session of the tool an agent spoke in, when the line says.
    pub session: Option<String>,
}

impl Marks {
    /// Enough of the session to tell it from another: its last six letters
    /// and digits, `9f3a1c`. The last, because some tools begin theirs with
    /// the time, and two sessions started together would begin alike.
    pub fn tag(&self) -> Option<String> {
        let session = self.session.as_deref()?;
        let mut tail: Vec<char> = session.chars().rev().filter(char::is_ascii_alphanumeric).take(6).collect();
        tail.reverse();
        (!tail.is_empty()).then(|| tail.into_iter().collect::<String>().to_ascii_lowercase())
    }

    /// Those of an event, in the project it is of now.
    fn of(event: &Event) -> Self {
        Self {
            who: event.by.clone(),
            sure: event.sure.clone(),
            at: event.at,
            commit: event.commit.clone(),
            project: event.project.clone(),
            private: event.private,
            person: event.person.clone(),
            mine: event.mine,
            session: event.session.clone(),
        }
    }
}

/// One step in the past of an item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub at: Time,
    pub by: Actor,
    pub what: String,
}

/// A named piece of work and its one state card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Work {
    pub slug: String,
    pub title: String,
    pub goal: Option<String>,
    /// What the card says. What the board shows is [`State::standing`].
    pub status: Status,
    pub line: String,
    pub done: Vec<String>,
    pub next: Vec<String>,
    /// The marks of the last update.
    pub marks: Marks,
    pub since: Time,
    /// Oldest first.
    pub history: Vec<Change>,
}

/// How an ask ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Closed {
    /// It became a decision.
    Answered(String),
    Withdrawn(String),
}

/// A question for the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub id: String,
    pub question: String,
    pub blocks: Option<String>,
    pub recommends: Option<String>,
    /// The piece of work that waits on it, in the same project.
    pub work: Option<String>,
    /// Who is asked: the one named, or the person the asker works for.
    pub to: Option<String>,
    /// The marks of the asking.
    pub marks: Marks,
    pub closed: Option<(Closed, Marks)>,
}

impl Ask {
    pub fn is_open(&self) -> bool {
        self.closed.is_none()
    }

    /// Whether it waits on `person`: it names them, or it names nobody.
    pub fn is_for(&self, person: &str) -> bool {
        self.to.as_deref().is_none_or(|to| to == person)
    }
}

/// A rule learned from a failure, and the moment it applies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lesson {
    pub id: String,
    pub rule: String,
    pub moment: String,
    pub when: Vec<String>,
    /// The failures it is about, in words of what the error says.
    pub fails: Vec<String>,
    /// It applies to every project.
    pub everywhere: bool,
    /// It stops the act once, not only speaks to it.
    pub stop: bool,
    pub marks: Marks,
    pub retired: Option<(String, Marks)>,
    /// How many times it was shown to someone about to act, and when last.
    pub shown: u32,
    pub last_shown: Option<Time>,
    /// How many of those times it stopped the act.
    pub stopped: u32,
    /// The sessions it was shown in, and when last: once each is enough.
    pub sessions: BTreeMap<String, Time>,
}

/// A lesson nobody has been told of for this long has marks no command has.
const NEVER_COMES: u64 = 14 * 86_400;

impl Lesson {
    /// Whether nothing an agent runs brings it: it has no marks, or in all
    /// this time nothing had them.
    pub fn is_unseen(&self, now: Time) -> bool {
        let marked = !self.when.is_empty() || !self.fails.is_empty();
        // A plain word needs another of the moment beside it, which a command
        // seldom has: it is not counted on.
        let rarely = |w: &String| w.contains(',') || words::is_plain(w);
        let list = self.fails.is_empty() && self.when.iter().all(rarely);
        !marked || list || (self.shown == 0 && self.marks.at.until(now) >= NEVER_COMES)
    }

    pub fn in_force(&self) -> bool {
        self.retired.is_none()
    }

    /// How many agents were told of it since then.
    pub fn told_since(&self, since: Time) -> usize {
        self.sessions.values().filter(|at| **at >= since).count()
    }

    /// Its marks that are one plain word: every command with that word has
    /// them, whatever it is about. The name of a file is not one.
    pub fn plain_marks(&self) -> Vec<&str> {
        let plain = |w: &&str| w.chars().all(|c| c.is_alphanumeric() || c == '-');
        self.when.iter().map(|w| w.trim()).filter(|w| !w.is_empty()).filter(plain).collect()
    }
}

/// Something worth knowing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub id: String,
    pub text: String,
    pub tags: Vec<String>,
    pub about: Option<String>,
    pub marks: Marks,
    pub forgotten: Option<(String, Marks)>,
}

/// A lesson that applies to what is about to be done, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Applies<'a> {
    pub lesson: &'a Lesson,
    /// The mark it was brought by, or the words of its moment.
    pub because: Vec<String>,
}

/// Anything held, as something that can be searched for: its words, its
/// marks, and where it reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thing {
    /// `work:atlas/importer`, `ask:k3f9q2`, `decision:k3f9q2`, `lesson:…`, `note:…`.
    /// A question that was withdrawn is still an `ask:`.
    pub key: String,
    pub kind: &'static str,
    /// The first line shown for it.
    pub title: String,
    /// Every other line worth showing.
    pub detail: Vec<String>,
    pub marks: Marks,
    pub everywhere: bool,
}

impl Thing {
    /// All of its words, for whatever indexes it.
    pub fn text(&self) -> String {
        let mut text = self.title.clone();
        for line in &self.detail {
            text.push('\n');
            text.push_str(line);
        }
        text
    }
}

/// Something held that answers a question, and why it is offered.
#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub thing: Thing,
    /// Whether it holds every word asked for.
    pub every: bool,
    /// The words of the question it holds.
    pub holds: Vec<String>,
    /// How much of the question that is, from 0 to 1: a rare word counts more.
    pub share: f64,
    /// How alike a model finds it, when there is one.
    pub alike: Option<f64>,
    /// What the card said then, when that and not what it says now is what
    /// answers.
    pub before: Option<Change>,
}

/// How much of a question a text must hold to be offered without holding
/// all of it, each word counting for how rare it is. Of 91 questions agents
/// asked in 27 days of work, what held less than this was about something else.
const ENOUGH: f64 = 0.4;

/// What a card said before has to answer this much better than what it says
/// now to be offered in its place.
const BETTER: f64 = 1.25;

/// Where a piece of work stands, counting what waits on the person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    Moving,
    Blocked(String),
    /// Stopped on these open asks.
    Waiting(Vec<String>),
    NotStarted,
    /// It was moving, and nobody has said anything about it in a long time:
    /// what its card says may not be true any more.
    Quiet,
    Done,
}

impl Standing {
    pub fn word(&self) -> &'static str {
        match self {
            Self::Moving => "moving",
            Self::Blocked(_) => "blocked",
            Self::Waiting(_) => "waiting on the person",
            Self::NotStarted => "not started",
            Self::Quiet => "quiet",
            Self::Done => "done",
        }
    }

    /// What needs a person first comes first.
    fn rank(&self) -> u8 {
        match self {
            Self::Waiting(_) => 0,
            Self::Blocked(_) => 1,
            Self::Moving => 2,
            Self::NotStarted => 3,
            Self::Quiet => 4,
            Self::Done => 5,
        }
    }
}

/// Who is looking, and so how far they see.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope<'a> {
    /// One project, with what is private to it.
    Project(&'a str),
    /// Every project, from inside this one: what is private to another
    /// project stays out.
    AllFrom(&'a str),
    /// The person looking at their own memory.
    Everything,
}

impl Scope<'_> {
    pub fn sees(self, marks: &Marks) -> bool {
        match self {
            Self::Project(p) => marks.project == p,
            Self::AllFrom(p) => !marks.private || marks.project == p,
            Self::Everything => true,
        }
    }

    /// As [`Scope::sees`], for what may be meant for every project: it
    /// reaches a project it was not made in, unless it is private.
    pub fn reaches(self, marks: &Marks, everywhere: bool) -> bool {
        self.sees(marks) || (everywhere && !marks.private)
    }
}

/// Why a name did not lead to one thing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NoAsk {
    Unknown,
    /// Several start like that.
    Ambiguous(Vec<String>),
}

/// What a name leads to in a map: its whole name, with or without its kind
/// in front, or the start of it when only one starts that way.
fn find<'a, T>(map: &'a BTreeMap<String, T>, kind: &str, name: &str) -> Result<&'a T, NoAsk> {
    let name = name.strip_prefix(kind).unwrap_or(name).to_ascii_lowercase();
    if let Some(found) = map.get(&name) {
        return Ok(found);
    }
    if name.is_empty() {
        return Err(NoAsk::Unknown);
    }
    let mut found = map.range(name.clone()..).take_while(|(id, _)| id.starts_with(&name));
    match (found.next(), found.next()) {
        (Some((_, one)), None) => Ok(one),
        (Some((a, _)), Some((b, _))) => Err(NoAsk::Ambiguous(vec![a.clone(), b.clone()])),
        _ => Err(NoAsk::Unknown),
    }
}

/// Work that was moving is quiet after this long without a word.
pub const QUIET_AFTER: u64 = 14 * 86_400;

/// How long a question waits before it is doubtful that anyone will answer it.
/// Of 105 answered in a month of real work, half were within half an hour and
/// nineteen in twenty within three days.
pub const LONG_WAIT: u64 = 7 * 86_400;

/// A finished piece of work leaves the board a day later.
const DONE_STAYS: u64 = 86_400;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct State {
    works: BTreeMap<(String, String), Work>,
    asks: BTreeMap<String, Ask>,
    lessons: BTreeMap<String, Lesson>,
    notes: BTreeMap<String, Note>,
    /// The names projects had before, and the one each took.
    renamed: BTreeMap<String, String>,
    /// Events of a kind this version does not know.
    pub unknown: usize,
}

impl State {
    pub fn fold(events: &[Event]) -> Self {
        let mut ordered: Vec<&Event> = events.iter().collect();
        ordered.sort_by(|a, b| (a.at, &a.id).cmp(&(b.at, &b.id)));
        ordered.dedup_by(|a, b| a.id == b.id);
        let mut state = Self::default();
        // The names first: what was said before a project changed its name is
        // of the new one too.
        for event in &ordered {
            if let What::Rename(rename) = &event.what {
                // Whoever takes a name has it, even if it was left before.
                // That is also why no name ever leads back to itself.
                state.renamed.remove(&event.project);
                if rename.was != event.project {
                    state.renamed.insert(rename.was.clone(), event.project.clone());
                }
            }
        }
        for event in ordered {
            let project = state.called(&event.project);
            if project == event.project {
                state.apply(event);
            } else {
                let project = project.to_string();
                state.apply(&Event { project, ..event.clone() });
            }
        }
        state
    }

    /// What a project is called now.
    pub fn called<'a>(&'a self, project: &'a str) -> &'a str {
        let mut name = project;
        while let Some(new) = self.renamed.get(name) {
            name = new;
        }
        name
    }

    /// The names a project had before, in alphabetical order.
    pub fn was_called(&self, project: &str) -> Vec<&str> {
        let now = self.called(project);
        self.renamed.keys().map(String::as_str).filter(|old| self.called(old) == now).collect()
    }

    /// The same reach, by what its project is called now.
    fn now<'a>(&'a self, scope: Scope<'a>) -> Scope<'a> {
        match scope {
            Scope::Project(p) => Scope::Project(self.called(p)),
            Scope::AllFrom(p) => Scope::AllFrom(self.called(p)),
            Scope::Everything => Scope::Everything,
        }
    }

    fn apply(&mut self, event: &Event) {
        match &event.what {
            What::Work(set) => {
                let key = (event.project.clone(), set.work.clone());
                let fresh = !self.works.contains_key(&key);
                let work = self.works.entry(key).or_insert_with(|| Work {
                    slug: set.work.clone(),
                    title: set.work.clone(),
                    goal: None,
                    status: if set.line.is_some() || !set.done.is_empty() {
                        Status::Moving
                    } else {
                        Status::NotStarted
                    },
                    line: String::new(),
                    done: Vec::new(),
                    next: Vec::new(),
                    marks: Marks::of(event),
                    since: event.at,
                    history: Vec::new(),
                });
                let before = work.status.clone();
                if let Some(title) = &set.title {
                    work.title = title.clone();
                }
                if let Some(goal) = &set.goal {
                    work.goal = Some(goal.clone());
                }
                if let Some(status) = &set.status {
                    work.status = status.clone();
                }
                if let Some(line) = &set.line {
                    work.line = line.clone();
                }
                work.done.extend(set.done.iter().cloned());
                if let Some(next) = &set.next {
                    work.next = next.clone();
                } else if set.status == Some(Status::Done) {
                    // Finished work has nothing next, unless it says so.
                    work.next.clear();
                }
                let private = work.marks.private || event.private;
                work.marks = Marks { private, ..Marks::of(event) };
                let mut what = match &work.status {
                    Status::Blocked(why) => format!("blocked ({why})"),
                    other => other.word().to_string(),
                };
                if !fresh && before == work.status {
                    what = "updated".to_string();
                }
                if let Some(line) = &set.line {
                    what = format!("{what} · {line}");
                }
                work.history.push(Change { at: event.at, by: event.by.clone(), what });
            }
            What::Ask(open) => {
                // Two writers can draw the same short name. The later one
                // is then called by a longer piece of its own id.
                let name = if self.asks.contains_key(&open.ask) {
                    id::short(&event.id, 12)
                } else {
                    open.ask.clone()
                };
                let mut marks = Marks::of(event);
                if let Some(work) = &open.work
                    && let Some(work) = self.works.get(&(event.project.clone(), work.clone()))
                {
                    marks.private |= work.marks.private;
                }
                self.asks.entry(name.clone()).or_insert_with(|| Ask {
                    id: name,
                    question: open.question.clone(),
                    blocks: open.blocks.clone(),
                    recommends: open.recommends.clone(),
                    work: open.work.clone(),
                    to: open.to.clone().or_else(|| event.person.clone()),
                    marks,
                    closed: None,
                });
            }
            What::Answer(answer) => self.close(&answer.ask, Closed::Answered(answer.text.clone()), event),
            What::Withdraw(withdraw) => {
                self.close(&withdraw.ask, Closed::Withdrawn(withdraw.why.clone()), event)
            }
            What::Learn(learn) => {
                let name = if self.lessons.contains_key(&learn.lesson) {
                    id::short(&event.id, 12)
                } else {
                    learn.lesson.clone()
                };
                self.lessons.entry(name.clone()).or_insert_with(|| Lesson {
                    id: name,
                    rule: learn.rule.clone(),
                    moment: learn.moment.clone(),
                    when: learn.when.clone(),
                    fails: learn.fails.clone(),
                    everywhere: learn.everywhere,
                    stop: learn.stop,
                    marks: Marks::of(event),
                    retired: None,
                    shown: 0,
                    last_shown: None,
                    stopped: 0,
                    sessions: BTreeMap::new(),
                });
            }
            What::Retire(retire) => {
                if let Some(lesson) = self.lessons.get_mut(&retire.lesson)
                    && lesson.retired.is_none()
                {
                    lesson.retired = Some((retire.why.clone(), Marks::of(event)));
                }
            }
            What::Note(new) => {
                let name = if self.notes.contains_key(&new.note) {
                    id::short(&event.id, 12)
                } else {
                    new.note.clone()
                };
                let mut marks = Marks::of(event);
                if let Some(work) = &new.about
                    && let Some(work) = self.works.get(&(event.project.clone(), work.clone()))
                {
                    marks.private |= work.marks.private;
                }
                self.notes.entry(name.clone()).or_insert_with(|| Note {
                    id: name,
                    text: new.text.clone(),
                    tags: new.tags.clone(),
                    about: new.about.clone(),
                    marks,
                    forgotten: None,
                });
            }
            What::Forget(forget) => {
                if let Some(note) = self.notes.get_mut(&forget.note)
                    && note.forgotten.is_none()
                {
                    note.forgotten = Some((forget.why.clone(), Marks::of(event)));
                }
            }
            What::Shown(shown) => {
                for name in &shown.lessons {
                    if let Some(lesson) = self.lessons.get_mut(name) {
                        lesson.shown += 1;
                        lesson.stopped += u32::from(shown.stopped);
                        lesson.last_shown = Some(event.at);
                        if let Some(session) = &shown.session {
                            lesson.sessions.insert(session.clone(), event.at);
                        }
                    }
                }
            }
            // Read before anything else: see `fold`.
            What::Rename(_) => {}
            What::Unknown => self.unknown += 1,
        }
    }

    /// The first close of an ask stands. A second one, from a copy that had
    /// not seen the first, changes nothing.
    fn close(&mut self, ask: &str, how: Closed, event: &Event) {
        if let Some(ask) = self.asks.get_mut(ask)
            && ask.closed.is_none()
        {
            let private = ask.marks.private || event.private;
            ask.closed = Some((how, Marks { private, ..Marks::of(event) }));
        }
    }

    pub fn is_empty(&self) -> bool {
        self.works.is_empty() && self.asks.is_empty() && self.lessons.is_empty() && self.notes.is_empty()
    }

    pub fn lesson(&self, id: &str) -> Option<&Lesson> {
        self.lessons.get(id)
    }

    pub fn note(&self, id: &str) -> Option<&Note> {
        self.notes.get(id)
    }

    pub fn find_lesson(&self, name: &str) -> Result<&Lesson, NoAsk> {
        find(&self.lessons, "lesson:", name)
    }

    pub fn find_note(&self, name: &str) -> Result<&Note, NoAsk> {
        find(&self.notes, "note:", name)
    }

    /// The lessons in force that reach this scope, the newest first.
    pub fn lessons(&self, scope: Scope<'_>) -> Vec<&Lesson> {
        let scope = self.now(scope);
        let mut lessons: Vec<&Lesson> =
            self.lessons.values().filter(|l| l.in_force() && scope.reaches(&l.marks, l.everywhere)).collect();
        lessons.sort_by_key(|l| (std::cmp::Reverse(l.marks.at), l.id.clone()));
        lessons
    }

    /// The lessons that apply to what is about to be done: those that stop
    /// the act first, then the newest. Nothing that does not clearly belong
    /// to the act is returned, and returning nothing is a correct answer.
    pub fn check(&self, scope: Scope<'_>, doing: &Doing) -> Vec<Applies<'_>> {
        let mut applies: Vec<Applies<'_>> = self
            .lessons(scope)
            .into_iter()
            // One that is only about a failure has no command to wait for.
            .filter(|lesson| !lesson.when.is_empty() || lesson.fails.is_empty())
            .filter_map(|lesson| {
                words::marks(&lesson.moment, &lesson.when, doing).map(|because| Applies { lesson, because })
            })
            .collect();
        applies.sort_by_key(|a| !a.lesson.stop);
        applies
    }

    /// The lessons about a failure, by what its error says, the newest first.
    pub fn about_failure(&self, scope: Scope<'_>, error: &str) -> Vec<&Lesson> {
        let about = |lesson: &&Lesson| lesson.fails.iter().any(|words| fails::is_about(words, error));
        self.lessons(scope).into_iter().filter(about).collect()
    }

    /// The notes still kept that this scope sees, the newest first.
    pub fn notes(&self, scope: Scope<'_>) -> Vec<&Note> {
        let scope = self.now(scope);
        let mut notes: Vec<&Note> =
            self.notes.values().filter(|n| n.forgotten.is_none() && scope.sees(&n.marks)).collect();
        notes.sort_by_key(|n| (std::cmp::Reverse(n.marks.at), n.id.clone()));
        notes
    }

    /// Everything held that can be searched for. What was retired or
    /// forgotten is not among it.
    pub fn things(&self) -> Vec<Thing> {
        let mut things = Vec::new();
        for work in self.works.values() {
            let mut detail = vec![format!("{} · {}", self.standing(work).word(), work.line)];
            detail.extend(work.goal.iter().map(|g| format!("goal: {g}")));
            detail.extend(work.done.iter().map(|d| format!("done: {d}")));
            detail.extend(work.next.iter().map(|n| format!("next: {n}")));
            things.push(Thing {
                key: format!("work:{}/{}", work.marks.project, work.slug),
                kind: "work",
                title: if work.title == work.slug {
                    work.slug.clone()
                } else {
                    format!("{} ({})", work.title, work.slug)
                },
                detail,
                marks: work.marks.clone(),
                everywhere: false,
            });
        }
        for ask in self.asks.values() {
            match &ask.closed {
                None => {
                    let mut detail = Vec::new();
                    detail.extend(ask.blocks.iter().map(|b| format!("blocks {b}")));
                    detail.extend(ask.recommends.iter().map(|r| format!("recommends {r}")));
                    things.push(Thing {
                        key: format!("ask:{}", ask.id),
                        kind: "ask",
                        title: ask.question.clone(),
                        detail,
                        marks: ask.marks.clone(),
                        everywhere: false,
                    });
                }
                Some((Closed::Answered(text), marks)) => things.push(Thing {
                    key: format!("decision:{}", ask.id),
                    kind: "decision",
                    title: ask.question.clone(),
                    detail: vec![format!("answer: {text}")],
                    marks: marks.clone(),
                    everywhere: false,
                }),
                // Why a question stopped mattering is often what was decided.
                Some((Closed::Withdrawn(why), marks)) => things.push(Thing {
                    key: format!("ask:{}", ask.id),
                    kind: "withdrawn",
                    title: ask.question.clone(),
                    detail: vec![format!("withdrawn: {why}")],
                    marks: marks.clone(),
                    everywhere: false,
                }),
            }
        }
        for lesson in self.lessons.values().filter(|l| l.in_force()) {
            things.push(Thing {
                key: format!("lesson:{}", lesson.id),
                kind: "lesson",
                title: lesson.rule.clone(),
                detail: vec![format!("when: {}", lesson.moment)],
                marks: lesson.marks.clone(),
                everywhere: lesson.everywhere,
            });
        }
        for note in self.notes.values().filter(|n| n.forgotten.is_none()) {
            let mut detail = Vec::new();
            if !note.tags.is_empty() {
                detail.push(format!("tags: {}", note.tags.join(", ")));
            }
            detail.extend(note.about.iter().map(|a| format!("about {a}")));
            things.push(Thing {
                key: format!("note:{}", note.id),
                kind: "note",
                title: note.text.clone(),
                detail,
                marks: note.marks.clone(),
                everywhere: false,
            });
        }
        things
    }

    /// What is known about something. First what holds every word asked
    /// for; then what holds enough of them, or is close in meaning, each
    /// group best first. An empty answer is a correct one.
    ///
    /// `near` is what a model finds alike, by the key of each thing: every
    /// one it knows of, however little alike. `line` is how alike a thing
    /// has to be to be offered for that alone.
    pub fn answers(
        &self,
        scope: Scope<'_>,
        question: &str,
        near: &[(String, f64)],
        line: f64,
    ) -> Vec<Answer> {
        let scope = self.now(scope);
        let things: Vec<Thing> =
            self.things().into_iter().filter(|t| scope.reaches(&t.marks, t.everywhere)).collect();
        // What each thing says now, and after them what the cards said before.
        let mut before: Vec<(usize, &Change)> = Vec::new();
        for (i, thing) in things.iter().enumerate() {
            let card = thing.key.strip_prefix("work:").and_then(|key| key.split_once('/'));
            let Some(work) = card.and_then(|(project, slug)| self.work(project, slug)) else { continue };
            let past = work.history.len().saturating_sub(1);
            before.extend(work.history[..past].iter().map(|change| (i, change)));
        }
        // A thing is also found by its name: `k3f9q2`.
        let named =
            |t: &Thing| format!("{}\n{}", t.key.rsplit([':', '/']).next().unwrap_or_default(), t.text());
        let now = things.iter().map(named);
        let then = before.iter().map(|(i, change)| format!("{} {}", things[*i].title, change.what));
        // One hit for each thing: what it says, or what it said when that
        // answers clearly better.
        let mut hits: BTreeMap<usize, (rank::Hit, Option<&Change>)> = BTreeMap::new();
        let mut found = Texts::new(now.chain(then)).ask(question);
        found.sort_by_key(|hit| hit.text);
        for mut hit in found {
            let past = hit.text.checked_sub(things.len()).map(|i| before[i]);
            hit.text = past.map_or(hit.text, |(thing, _)| thing);
            let better = hits.get(&hit.text).is_none_or(|(kept, change)| {
                let least = if change.is_none() { kept.score * BETTER } else { kept.score };
                (hit.every, hit.score) > (kept.every, least) && (hit.every || !kept.every)
            });
            if better {
                hits.insert(hit.text, (hit, past.map(|(_, change)| change)));
            }
        }
        let place: BTreeMap<&str, usize> =
            things.iter().enumerate().map(|(i, t)| (t.key.as_str(), i)).collect();
        let near: BTreeMap<usize, f64> =
            near.iter().filter_map(|(key, alike)| Some((*place.get(key.as_str())?, *alike))).collect();
        let mut plain: Vec<rank::Hit> = hits.values().map(|(hit, _)| hit.clone()).collect();
        plain.sort_by(|a, b| b.score.total_cmp(&a.score));
        let order = rank::join(&plain, &near.iter().map(|(i, alike)| (*i, *alike)).collect::<Vec<_>>());
        let mut answers: Vec<(f64, Answer)> = Vec::new();
        for (i, score) in order {
            let hit = hits.remove(&i);
            let alike = near.get(&i).copied();
            let share = hit.as_ref().map_or(0.0, |(hit, _)| hit.share);
            if share < ENOUGH && alike.is_none_or(|alike| alike < line) {
                continue;
            }
            let (every, holds, change) =
                hit.map_or((false, Vec::new(), None), |(hit, change)| (hit.every, hit.holds, change));
            let thing = things[i].clone();
            answers.push((score, Answer { thing, every, holds, share, alike, before: change.cloned() }));
        }
        answers.sort_by(|(a, x), (b, y)| {
            y.every.cmp(&x.every).then(b.total_cmp(a)).then(y.thing.marks.at.cmp(&x.thing.marks.at))
        });
        answers.into_iter().map(|(_, answer)| answer).collect()
    }

    /// The past of a lesson, oldest first.
    pub fn lesson_history(&self, lesson: &Lesson) -> Vec<Change> {
        let mut past =
            vec![Change { at: lesson.marks.at, by: lesson.marks.who.clone(), what: "learned".to_string() }];
        if let Some(at) = lesson.last_shown {
            let stopped = if lesson.stopped > 0 {
                format!(", stopped the act {}", times(lesson.stopped))
            } else {
                String::new()
            };
            past.push(Change {
                at,
                by: lesson.marks.who.clone(),
                what: format!("shown {}{stopped}", times(lesson.shown)),
            });
        }
        if let Some((why, marks)) = &lesson.retired {
            past.push(Change { at: marks.at, by: marks.who.clone(), what: format!("retired · {why}") });
        }
        past
    }

    pub fn work(&self, project: &str, slug: &str) -> Option<&Work> {
        self.works.get(&(self.called(project).to_string(), slug.to_string()))
    }

    pub fn ask(&self, id: &str) -> Option<&Ask> {
        self.asks.get(id)
    }

    /// The ask a name leads to: its whole name, with or without `ask:`, or
    /// the start of it when only one ask starts that way.
    pub fn find_ask(&self, name: &str) -> Result<&Ask, NoAsk> {
        find(&self.asks, "ask:", name)
    }

    /// Where a piece of work stands: its card, unless an open ask holds it.
    pub fn standing(&self, work: &Work) -> Standing {
        if work.status == Status::Done {
            return Standing::Done;
        }
        let waiting: Vec<String> = self
            .asks
            .values()
            .filter(|a| {
                a.is_open() && a.marks.project == work.marks.project && a.work.as_deref() == Some(&work.slug)
            })
            .map(|a| a.id.clone())
            .collect();
        if !waiting.is_empty() {
            return Standing::Waiting(waiting);
        }
        match &work.status {
            Status::Moving => Standing::Moving,
            Status::Blocked(why) => Standing::Blocked(why.clone()),
            Status::NotStarted => Standing::NotStarted,
            Status::Done => Standing::Done,
        }
    }

    /// Where a piece of work stands as of a moment: as [`State::standing`],
    /// but work that was moving and has had no word for `QUIET_AFTER` is
    /// quiet. Nobody has to come back to say that it stopped.
    pub fn standing_at(&self, work: &Work, now: Time) -> Standing {
        match self.standing(work) {
            Standing::Moving if work.marks.at.until(now) >= QUIET_AFTER => Standing::Quiet,
            other => other,
        }
    }

    /// The projects that hold work of this name that is not done.
    pub fn projects_with(&self, slug: &str) -> Vec<&str> {
        let open = self.works.values().filter(|w| w.slug == slug && w.status != Status::Done);
        open.map(|w| w.marks.project.as_str()).collect()
    }

    /// Whether anything was ever said in a project.
    pub fn has_project(&self, project: &str) -> bool {
        self.works
            .values()
            .map(|w| &w.marks)
            .chain(self.asks.values().map(|a| &a.marks))
            .chain(self.lessons.values().map(|l| &l.marks))
            .chain(self.notes.values().map(|n| &n.marks))
            .any(|m| m.project == self.called(project))
    }

    /// What waits on the person, the longest wait first.
    pub fn open_asks(&self, scope: Scope<'_>) -> Vec<&Ask> {
        let scope = self.now(scope);
        let mut asks: Vec<&Ask> =
            self.asks.values().filter(|a| a.is_open() && scope.sees(&a.marks)).collect();
        asks.sort_by_key(|a| (a.marks.at, a.id.clone()));
        asks
    }

    /// The open asks that hold a piece of work back.
    pub fn asks_on(&self, project: &str, slug: &str) -> Vec<&Ask> {
        let project = self.called(project);
        let on = |a: &&Ask| a.marks.project == project && a.work.as_deref() == Some(slug);
        self.open_asks(Scope::Project(project)).into_iter().filter(on).collect()
    }

    /// The works on the board: what needs a person first, then the most
    /// recently touched. Finished work leaves a day after it was finished.
    pub fn works(&self, scope: Scope<'_>, now: Time) -> Vec<&Work> {
        let scope = self.now(scope);
        let mut works: Vec<&Work> = self
            .works
            .values()
            .filter(|w| scope.sees(&w.marks))
            .filter(|w| w.status != Status::Done || w.marks.at.until(now) < DONE_STAYS)
            .collect();
        works.sort_by_key(|w| {
            (self.standing_at(w, now).rank(), std::cmp::Reverse(w.marks.at), w.slug.clone())
        });
        works
    }

    /// Asks closed at or after `since`, the latest first.
    pub fn closed_asks(&self, scope: Scope<'_>, since: Time) -> Vec<&Ask> {
        let scope = self.now(scope);
        let mut asks: Vec<&Ask> = self
            .asks
            .values()
            .filter(|a| scope.sees(&a.marks))
            .filter(|a| a.closed.as_ref().is_some_and(|(_, marks)| marks.at >= since))
            .collect();
        asks.sort_by_key(|a| std::cmp::Reverse(a.closed.as_ref().map(|(_, m)| m.at)));
        asks
    }

    /// The past of an ask, oldest first.
    pub fn ask_history(&self, ask: &Ask) -> Vec<Change> {
        let mut past =
            vec![Change { at: ask.marks.at, by: ask.marks.who.clone(), what: "asked".to_string() }];
        if let Some((how, marks)) = &ask.closed {
            let what = match how {
                Closed::Answered(text) => format!("answered · {text}"),
                Closed::Withdrawn(why) => format!("withdrawn · {why}"),
            };
            past.push(Change { at: marks.at, by: marks.who.clone(), what });
        }
        past
    }
}

fn times(n: u32) -> String {
    if n == 1 { "once".to_string() } else { format!("{n} times") }
}
