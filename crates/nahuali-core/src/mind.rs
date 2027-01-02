//! The verbs. Each one checks what it is given, appends one line and folds
//! it in. The caller brings the moment and the speaker: this code has no
//! clock and draws nothing at random.

use std::fmt;
use std::io;

use crate::event::{
    self, Actor, AskOpen, Event, Learn, Line, NoteNew, Shown, Status, Sure, VERSION, What, WorkSet,
};
use crate::id;
use crate::journal::Journal;
use crate::state::{Ask, Closed, Lesson, NoAsk, Note, State, Work};
use crate::time::Time;
use crate::words;

/// Who writes a line, when, and with which marks.
#[derive(Clone, Debug)]
pub struct Signature {
    pub who: Actor,
    /// Milliseconds since 1970, UTC.
    pub at_ms: u64,
    /// Bits drawn at random by the caller, new for every line.
    pub entropy: u128,
    pub project: String,
    pub commit: Option<String>,
    pub private: bool,
    pub sure: Sure,
    /// The person the speaker works for.
    pub person: Option<String>,
    /// Only that person and their agents are to see it.
    pub mine: bool,
}

/// A card update: a field left out keeps what it had.
pub type Update = WorkSet;

#[derive(Clone, Debug, Default)]
pub struct NewAsk {
    pub question: String,
    pub blocks: Option<String>,
    pub recommends: Option<String>,
    pub work: Option<String>,
    /// Who is asked, when it is not the person the asker works for.
    pub to: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct NewLesson {
    pub rule: String,
    pub moment: String,
    pub when: Vec<String>,
    /// The failures it is about, each as a few words of what the error says.
    pub fails: Vec<String>,
    pub everywhere: bool,
    pub stop: bool,
    /// The lessons it takes the place of. What is not said of it, it has
    /// from them: when it applies, how far it reaches and whether it stops.
    /// In the place of one alone, also the rule.
    pub replaces: Vec<String>,
}

impl NewLesson {
    /// The moment some words of a command say, when nobody says it better.
    pub fn before(when: &[String]) -> String {
        format!("before `{}`", when.join("` or `"))
    }
}

#[derive(Clone, Debug, Default)]
pub struct NewNote {
    pub text: String,
    pub tags: Vec<String>,
    pub about: Option<String>,
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    /// A name that is not lower-case letters, digits and dashes.
    BadName {
        what: &'static str,
        given: String,
    },
    /// A text that has to say something and says nothing.
    Empty(&'static str),
    TooLong {
        what: &'static str,
        limit: usize,
        /// How many characters were given.
        has: usize,
    },
    /// An update that changes nothing.
    Nothing,
    NoSuchWork(String),
    NoSuchAsk(String),
    AmbiguousAsk {
        given: String,
        could_be: Vec<String>,
    },
    /// The ask was closed before, and how.
    AlreadyClosed {
        ask: String,
        how: String,
    },
    /// No lesson or note goes by that name, or several do.
    NoSuch {
        what: &'static str,
        given: String,
        could_be: Vec<String>,
    },
    /// It was retired or forgotten before.
    Gone {
        what: &'static str,
        name: String,
    },
    /// One lesson cannot take the place of several projects' own, unless it
    /// is for every project.
    SeveralProjects(Vec<String>),
    /// A project that already goes by the name it is given.
    SameProject {
        was: String,
        now: String,
    },
    /// A moment whose words mark nothing: the lesson would never be shown.
    MarksNothing(String),
    /// Words of an error that many errors have.
    MarksNoFailure(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the memory could not be read or written: {e}"),
            Self::BadName { what, given } => {
                write!(f, "`{given}` is not a name for {what}: use lower-case letters, digits and dashes")?;
                match as_name(given) {
                    Some(name) if name != *given => write!(f, ", as `{name}`"),
                    _ => Ok(()),
                }
            }
            Self::Empty(what) => write!(f, "{what} needs words"),
            Self::TooLong { what, limit, has } => {
                write!(f, "{what} is one line of at most {limit} characters, and this one has {has}")
            }
            Self::Nothing => write!(
                f,
                "an update says at least one thing: a status, a line, something done or what is next"
            ),
            Self::NoSuchWork(work) => write!(f, "there is no work called `{work}` in this project"),
            Self::NoSuchAsk(ask) => write!(f, "there is no ask called `{ask}`"),
            Self::AmbiguousAsk { given, could_be } => {
                write!(f, "`{given}` could be ask:{}", could_be.join(" or ask:"))
            }
            Self::AlreadyClosed { ask, how } => write!(f, "ask:{ask} was already {how}"),
            Self::NoSuch { what, given, could_be } if could_be.is_empty() => {
                write!(f, "there is no {what} called `{given}`")
            }
            Self::NoSuch { what, given, could_be } => {
                write!(f, "`{given}` could be {what}:{}", could_be.join(&format!(" or {what}:")))
            }
            Self::Gone { what, name } => write!(f, "{what}:{name} is no longer kept"),
            Self::SeveralProjects(projects) => write!(
                f,
                "those lessons belong to {}: say --everywhere if the new one is for every project, or replace them one by one",
                projects.join(" and ")
            ),
            Self::SameProject { was, now } if was == now => write!(f, "`{now}` is already its name"),
            Self::SameProject { was, now } => write!(f, "what was said in `{was}` is already of `{now}`"),
            Self::MarksNoFailure(text) => write!(
                f,
                "`{text}` could be any error: give two words of it or more, as in --fails \"command not found: timeout\""
            ),
            Self::MarksNothing(text) => {
                write!(
                    f,
                    "`{text}` has no word that marks a moment: say what the agent would be doing, as in --when \"worktree add\""
                )
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// What a name or a title may hold.
const TITLE: usize = 280;
/// What a line may hold. It is kept whole, and shown whole to whoever asks
/// for that card. Where many are shown together, the start is shown. Of the
/// lines given in 27 days of work, 1 in 150 was longer than this.
const LINE: usize = 1000;
const TEXT: usize = 2000;

/// One line, with runs of white space made one space.
fn clean(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn said(what: &'static str, text: &str, limit: usize) -> Result<String, Error> {
    let text = clean(text);
    if text.is_empty() {
        return Err(Error::Empty(what));
    }
    if text.chars().count() > limit {
        return Err(Error::TooLong { what, limit, has: text.chars().count() });
    }
    Ok(text)
}

fn maybe(what: &'static str, text: &Option<String>, limit: usize) -> Result<Option<String>, Error> {
    text.as_deref().map(|t| said(what, t, limit)).transpose()
}

/// What a name that is not one would be as one: `Agy global config` is
/// `agy-global-config`. None when nothing of it is left.
fn as_name(given: &str) -> Option<String> {
    let name = id::slugify(given);
    id::is_slug(&name).then_some(name)
}

fn named(what: &'static str, given: &str) -> Result<(), Error> {
    if id::is_slug(given) { Ok(()) } else { Err(Error::BadName { what, given: given.to_string() }) }
}

pub struct Mind<J> {
    journal: J,
    events: Vec<Event>,
    state: State,
    /// Lines that could not be read: torn by a crash, or edited by hand.
    pub damaged: usize,
    /// Lines written by a newer version.
    pub newer: usize,
    /// Whose eyes this is: what is only another person's is not here.
    viewer: Option<String>,
    /// The session of the tool whatever this writes is said in.
    session: Option<String>,
}

impl<J: Journal> Mind<J> {
    pub fn open(journal: J) -> Result<Self, Error> {
        Self::open_as(journal, None)
    }

    /// Open as one person sees it: an event that is only another person's
    /// is left out before anything is folded, as if it had never arrived.
    pub fn open_as(journal: J, viewer: Option<String>) -> Result<Self, Error> {
        let mut mind = Self {
            journal,
            events: Vec::new(),
            state: State::default(),
            damaged: 0,
            newer: 0,
            viewer,
            session: None,
        };
        mind.reload()?;
        Ok(mind)
    }

    /// Write as an agent speaking in `session`: the conversation of the tool
    /// that runs it. One process speaks in one session. What a person says
    /// is written without it, whatever is given here.
    pub fn in_session(mut self, session: Option<String>) -> Self {
        self.session = session;
        self
    }

    /// Read the journal again: another writer may have added to it.
    pub fn reload(&mut self) -> Result<(), Error> {
        let (mut events, mut damaged, mut newer) = (Vec::new(), 0, 0);
        for line in self.journal.read()? {
            match Event::read(&line) {
                Line::Event(event) if event.mine && self.viewer.is_some() && event.person != self.viewer => {}
                Line::Event(event) => events.push(*event),
                Line::Damaged => damaged += 1,
                Line::Newer => newer += 1,
            }
        }
        self.state = State::fold(&events);
        (self.events, self.damaged, self.newer) = (events, damaged, newer);
        Ok(())
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn journal(&self) -> &J {
        &self.journal
    }

    pub fn events(&self) -> &[Event] {
        &self.events
    }

    fn write(&mut self, sig: Signature, what: What) -> Result<String, Error> {
        named("a project", &sig.project)?;
        let session = if sig.who.is_person() { None } else { self.session.clone() };
        let event = Event {
            v: VERSION,
            id: id::ulid(sig.at_ms, sig.entropy),
            at: Time::from_millis(sig.at_ms),
            by: sig.who,
            person: sig.person,
            session,
            mine: sig.mine,
            project: sig.project,
            private: sig.private,
            sure: sig.sure,
            commit: sig.commit,
            what,
        };
        self.journal.append(&event.line())?;
        let id = event.id.clone();
        self.events.push(event);
        self.state = State::fold(&self.events);
        Ok(id)
    }

    /// Overwrite a work's card. The first update of a name starts the work.
    pub fn update(&mut self, sig: Signature, set: Update) -> Result<Work, Error> {
        named("a piece of work", &set.work)?;
        let status = match &set.status {
            Some(Status::Blocked(why)) => Some(Status::Blocked(said("what blocks it", why, LINE)?)),
            other => other.clone(),
        };
        let set = WorkSet {
            work: set.work.clone(),
            title: maybe("a title", &set.title, TITLE)?,
            goal: maybe("a goal", &set.goal, TEXT)?,
            status,
            line: maybe("the card's line", &set.line, LINE)?,
            done: set.done.iter().map(|d| said("something done", d, LINE)).collect::<Result<_, _>>()?,
            next: set
                .next
                .as_ref()
                .map(|n| n.iter().map(|x| said("what is next", x, LINE)).collect::<Result<_, _>>())
                .transpose()?,
        };
        let says_something = set.title.is_some()
            || set.goal.is_some()
            || set.status.is_some()
            || set.line.is_some()
            || !set.done.is_empty()
            || set.next.is_some();
        let starts = self.state.work(&sig.project, &set.work).is_none();
        if !says_something && !starts {
            return Err(Error::Nothing);
        }
        let (project, slug) = (sig.project.clone(), set.work.clone());
        self.write(sig, What::Work(set))?;
        Ok(self.state.work(&project, &slug).expect("it was just written").clone())
    }

    /// Put a question to the person. It stays open, and in sight, until it
    /// is answered or withdrawn.
    pub fn ask(&mut self, sig: Signature, new: NewAsk) -> Result<Ask, Error> {
        let question = said("a question", &new.question, TEXT)?;
        let blocks = maybe("what it blocks", &new.blocks, LINE)?;
        let recommends = maybe("a recommendation", &new.recommends, TEXT)?;
        if let Some(work) = &new.work {
            named("a piece of work", work)?;
            if self.state.work(&sig.project, work).is_none() {
                return Err(Error::NoSuchWork(work.clone()));
            }
        }
        let id = id::ulid(sig.at_ms, sig.entropy);
        let name = [6, 8, 10, 12]
            .into_iter()
            .map(|len| id::short(&id, len))
            .find(|name| self.state.ask(name).is_none())
            .expect("twelve characters of an id are not taken");
        let to = match &new.to {
            Some(to) => {
                named("a person", to)?;
                Some(to.clone())
            }
            None => None,
        };
        let open = AskOpen { ask: name.clone(), question, blocks, recommends, work: new.work, to };
        self.write(sig, What::Ask(open))?;
        Ok(self.state.ask(&name).expect("it was just written").clone())
    }

    fn open_ask(&self, name: &str) -> Result<Ask, Error> {
        let ask = self.state.find_ask(name).map_err(|e| match e {
            NoAsk::Unknown => Error::NoSuchAsk(name.to_string()),
            NoAsk::Ambiguous(could_be) => Error::AmbiguousAsk { given: name.to_string(), could_be },
        })?;
        if let Some((how, marks)) = &ask.closed {
            let how = match how {
                Closed::Answered(text) => format!("answered by {}: {text}", marks.who.line()),
                Closed::Withdrawn(why) => format!("withdrawn by {}: {why}", marks.who.line()),
            };
            return Err(Error::AlreadyClosed { ask: ask.id.clone(), how });
        }
        Ok(ask.clone())
    }

    fn close(&mut self, mut sig: Signature, ask: &Ask, what: What) -> Result<Ask, Error> {
        // The close belongs where the ask belongs, wherever it is said from.
        sig.project = ask.marks.project.clone();
        sig.private |= ask.marks.private;
        self.write(sig, what)?;
        Ok(self.state.ask(&ask.id).expect("it was there").clone())
    }

    /// Close an ask with an answer. It becomes a decision.
    pub fn answer(&mut self, sig: Signature, ask: &str, text: &str) -> Result<Ask, Error> {
        let text = said("an answer", text, TEXT)?;
        let ask = self.open_ask(ask)?;
        let what = What::Answer(event::Answer { ask: ask.id.clone(), text });
        self.close(sig, &ask, what)
    }

    /// Record a lesson and the moment it applies.
    ///
    /// One that takes the place of others reaches wherever they did: a
    /// correction that reached less would leave the old one being told.
    pub fn learn(&mut self, mut sig: Signature, mut new: NewLesson) -> Result<Lesson, Error> {
        let same_rule = new.rule.trim().is_empty();
        let old = self.replaced(&mut sig, &mut new)?;
        let rule = said("a lesson", &new.rule, TEXT)?;
        let moment = said("the moment it applies", &new.moment, LINE)?;
        let when: Vec<String> =
            new.when.iter().map(|w| said("a mark of the moment", w, TITLE)).collect::<Result<_, _>>()?;
        for entry in &when {
            if words::terms(entry).is_empty() {
                return Err(Error::MarksNothing(entry.clone()));
            }
        }
        let fails: Vec<String> =
            new.fails.iter().map(|f| said("words of an error", f, TITLE)).collect::<Result<_, _>>()?;
        for entry in &fails {
            // One word of an error is in many errors.
            if words::terms(entry).len() < 2 {
                return Err(Error::MarksNoFailure(entry.clone()));
            }
        }
        if when.is_empty() && fails.is_empty() && words::terms(&moment).is_empty() {
            return Err(Error::MarksNothing(moment));
        }
        let id = id::ulid(sig.at_ms, sig.entropy);
        let name = [6, 8, 10, 12]
            .into_iter()
            .map(|len| id::short(&id, len))
            .find(|name| self.state.lesson(name).is_none())
            .expect("twelve characters of an id are not taken");
        let learn = Learn {
            lesson: name.clone(),
            rule,
            moment,
            when,
            fails,
            everywhere: new.everywhere,
            stop: new.stop,
        };
        let mut signed = sig.clone();
        // A rule that was not said again is still whose it was: the agent that
        // narrows when it is told passes it on.
        if let (true, [one], Actor::Agent(by)) = (same_rule, old.as_slice(), &sig.who)
            && let Actor::Person(from) | Actor::Reported { from, .. } = &one.marks.who
        {
            signed.who = Actor::Reported { by: by.clone(), from: from.clone() };
        }
        self.write(signed, What::Learn(learn))?;
        for lesson in old {
            sig.entropy = sig.entropy.wrapping_add(1);
            sig.project = lesson.marks.project;
            let why = format!("replaced by lesson:{name}");
            self.write(sig.clone(), What::Retire(event::Retire { lesson: lesson.id, why }))?;
        }
        Ok(self.state.lesson(&name).expect("it was just written").clone())
    }

    /// The lessons a new one takes the place of, and in it what they leave it.
    fn replaced(&self, sig: &mut Signature, new: &mut NewLesson) -> Result<Vec<Lesson>, Error> {
        let mut old: Vec<Lesson> = Vec::new();
        for given in &new.replaces {
            let found = self.state.find_lesson(given).map_err(|e| no_such("lesson", given, e))?;
            if !found.in_force() {
                return Err(Error::Gone { what: "lesson", name: found.id.clone() });
            }
            if !old.iter().any(|l| l.id == found.id) {
                old.push(found.clone());
            }
        }
        let Some(first) = old.first() else { return Ok(old) };
        if new.rule.trim().is_empty() && old.len() == 1 {
            new.rule = first.rule.clone();
        }
        if new.moment.trim().is_empty() {
            // Said by its words and not by anyone, it goes with them.
            let by_words = !new.when.is_empty() && first.moment == NewLesson::before(&first.when);
            new.moment = if by_words { NewLesson::before(&new.when) } else { first.moment.clone() };
        }
        let all = |of: fn(&Lesson) -> &Vec<String>| {
            let mut all: Vec<String> = Vec::new();
            for words in old.iter().flat_map(of) {
                if !all.contains(words) {
                    all.push(words.clone());
                }
            }
            all
        };
        if new.when.is_empty() {
            new.when = all(|l| &l.when);
            // A list no command ever has would keep the new one from being told too.
            new.when.retain(|w| !w.contains(','));
        }
        if new.fails.is_empty() {
            new.fails = all(|l| &l.fails);
        }
        new.everywhere |= old.iter().any(|l| l.everywhere);
        new.stop |= old.iter().any(|l| l.stop);
        sig.private |= old.iter().any(|l| l.marks.private);
        sig.mine |= old.iter().any(|l| l.marks.mine);
        let mut projects: Vec<String> = old.iter().map(|l| l.marks.project.clone()).collect();
        projects.sort();
        projects.dedup();
        match projects.as_slice() {
            [one] => sig.project = one.clone(),
            // What is private to a project is told on no other.
            _ if new.everywhere && !sig.private => {}
            _ => return Err(Error::SeveralProjects(projects)),
        }
        Ok(old)
    }

    /// Retire a lesson that stopped being true.
    pub fn retire(&mut self, mut sig: Signature, lesson: &str, why: &str) -> Result<Lesson, Error> {
        let why = said("the reason", why, TEXT)?;
        let found = self.state.find_lesson(lesson).map_err(|e| no_such("lesson", lesson, e))?.clone();
        if !found.in_force() {
            return Err(Error::Gone { what: "lesson", name: found.id });
        }
        sig.project = found.marks.project.clone();
        self.write(sig, What::Retire(event::Retire { lesson: found.id.clone(), why }))?;
        Ok(self.state.lesson(&found.id).expect("it was there").clone())
    }

    /// Keep something worth knowing.
    pub fn note(&mut self, sig: Signature, new: NewNote) -> Result<Note, Error> {
        let text = said("a note", &new.text, TEXT)?;
        let tags: Vec<String> = new.tags.iter().map(|t| said("a tag", t, 48)).collect::<Result<_, _>>()?;
        if let Some(work) = &new.about {
            named("a piece of work", work)?;
            if self.state.work(&sig.project, work).is_none() {
                return Err(Error::NoSuchWork(work.clone()));
            }
        }
        let id = id::ulid(sig.at_ms, sig.entropy);
        let name = [6, 8, 10, 12]
            .into_iter()
            .map(|len| id::short(&id, len))
            .find(|name| self.state.note(name).is_none())
            .expect("twelve characters of an id are not taken");
        self.write(sig, What::Note(NoteNew { note: name.clone(), text, tags, about: new.about }))?;
        Ok(self.state.note(&name).expect("it was just written").clone())
    }

    /// Forget a note that went stale or was wrong.
    pub fn forget(&mut self, mut sig: Signature, note: &str, why: &str) -> Result<Note, Error> {
        let why = said("the reason", why, TEXT)?;
        let found = self.state.find_note(note).map_err(|e| no_such("note", note, e))?.clone();
        if found.forgotten.is_some() {
            return Err(Error::Gone { what: "note", name: found.id });
        }
        sig.project = found.marks.project.clone();
        sig.private |= found.marks.private;
        self.write(sig, What::Forget(event::Forget { note: found.id.clone(), why }))?;
        Ok(self.state.note(&found.id).expect("it was there").clone())
    }

    /// Say that the project of `sig` was called `was` before. What is held
    /// under that name is of the new one from here on, and so is whatever is
    /// said under it later. Nothing that was written changes: to say that a
    /// project was called what it is called gives it its own name back.
    pub fn rename(&mut self, sig: Signature, was: &str) -> Result<(), Error> {
        named("a project", was)?;
        let (now, own) = (self.state.called(was), was == sig.project);
        // Its own name back, when it has it; or the name it already goes by.
        if now == sig.project {
            return Err(Error::SameProject { was: was.to_string(), now: now.to_string() });
        }
        if !own && !self.state.has_project(was) {
            return Err(Error::NoSuch { what: "project", given: was.to_string(), could_be: Vec::new() });
        }
        self.write(sig, What::Rename(event::Rename { was: was.to_string() })).map(|_| ())
    }

    /// Record that lessons were shown to someone about to act, and the
    /// marks that brought them. Never what was about to be done: a command
    /// can carry a password, and this is kept and goes to other machines.
    pub fn shown(
        &mut self,
        sig: Signature,
        lessons: Vec<String>,
        marks: Vec<String>,
        session: Option<String>,
        stopped: bool,
    ) -> Result<(), Error> {
        if lessons.is_empty() {
            return Ok(());
        }
        self.write(sig, What::Shown(Shown { lessons, marks, doing: String::new(), session, stopped }))
            .map(|_| ())
    }

    /// Close an ask that no longer needs an answer.
    pub fn withdraw(&mut self, sig: Signature, ask: &str, why: &str) -> Result<Ask, Error> {
        let why = said("the reason", why, TEXT)?;
        let ask = self.open_ask(ask)?;
        let what = What::Withdraw(event::Withdraw { ask: ask.id.clone(), why });
        self.close(sig, &ask, what)
    }
}

fn no_such(what: &'static str, given: &str, e: NoAsk) -> Error {
    let could_be = match e {
        NoAsk::Unknown => Vec::new(),
        NoAsk::Ambiguous(names) => names,
    };
    Error::NoSuch { what, given: given.to_string(), could_be }
}
