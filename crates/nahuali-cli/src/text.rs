//! What `status` says: where things stand, in as few lines as say it, with
//! who said each thing, how sure they were and as of when. Written for an
//! agent to read at the start of its work, and short enough for a person.

use nahuali_core::state::LONG_WAIT;
use std::collections::BTreeSet;

use nahuali_core::{
    Actor, Answer, Ask, Closed, Lesson, Marks, Scope, Standing, State, Status, Thing, Time, Work, words,
};
use serde_json::{Value, json};

/// Decisions stay in `status` this long, so whoever asked finds the answer.
pub const DECIDED_FOR: u64 = 7 * 86_400;

/// How much of the board `Report::brief` lets in, past the open asks.
pub struct Budget {
    /// Pieces of work, the most recently changed.
    pub works: usize,
    /// Bytes for the work shown. One card is shown even if it is longer.
    pub bytes: usize,
    /// Decisions, the latest.
    pub decided: usize,
}

pub struct Report<'a> {
    pub state: &'a State,
    pub scope: Scope<'a>,
    pub project: &'a str,
    pub now: Time,
    /// Lines of the log nobody could read, and lines from a newer version.
    pub damaged: usize,
    pub newer: usize,
    /// The person whoever reads this works for.
    pub me: &'a str,
}

impl Report<'_> {
    fn wide(&self) -> bool {
        !matches!(self.scope, Scope::Project(_))
    }

    fn asks(&self) -> Vec<&Ask> {
        self.state.open_asks(self.scope)
    }

    fn works(&self) -> Vec<&Work> {
        self.state.works(self.scope, self.now)
    }

    fn quiet(&self, work: &Work) -> bool {
        self.state.standing_at(work, self.now) == Standing::Quiet
    }

    fn decided(&self) -> Vec<&Ask> {
        self.state.closed_asks(self.scope, Time(self.now.0.saturating_sub(DECIDED_FOR)))
    }

    /// `atlas/` in front of a name when more than one project is in sight.
    fn place(&self, marks: &Marks) -> String {
        if self.wide() { format!("{}/", marks.project) } else { String::new() }
    }

    /// Who and when, for what is a saying and not a claim about the world:
    /// an ask, an answer. An agent that decides is named as one.
    fn said(&self, marks: &Marks) -> String {
        said(marks, self.now)
    }

    fn marks(&self, marks: &Marks) -> String {
        let mut parts = vec![who(marks)];
        if ours(marks) {
            parts.push("this session".to_string());
        }
        parts.extend([marks.sure.line(), marks.at.ago(self.now)]);
        if let Some(commit) = &marks.commit {
            parts.push(format!("commit {commit}"));
        }
        if marks.private {
            parts.push("private".to_string());
        }
        if marks.mine {
            parts.push("only yours".to_string());
        }
        parts.join(" · ")
    }

    /// Where the project stands, all of it.
    pub fn whole(&self) -> String {
        let (works, decided) = (self.works(), self.decided());
        self.board(&works, &decided, (0, 0), false)
    }

    /// Where the project stands, in what whoever asks will get to read. Tools
    /// that run agents cut a long answer to its first lines, and the work is
    /// not in them: of 37 KB, one showed the first two. So when it is long,
    /// the cards last changed are whole, the others take a line, and work
    /// nobody touches is only named. Nothing is left out without a name.
    pub fn text(&self) -> String {
        let whole = self.whole();
        if whole.len() <= FITS {
            return whole;
        }
        let (quiet, open): (Vec<&Work>, Vec<&Work>) = self.works().into_iter().partition(|w| self.quiet(w));
        let mut latest = open.clone();
        latest.sort_by_key(|w| std::cmp::Reverse(w.marks.at));
        let is_in = |some: &[&Work], one: &Work| some.iter().any(|w| std::ptr::eq(*w, one));
        let mut shown: Vec<&Work> = Vec::new();
        for work in latest {
            shown.push(work);
            // One card is always shown, however long it is.
            if shown.len() > 1 && self.works_text(&shown).len() > CARDS {
                shown.pop();
                break;
            }
        }
        // In the order of the board: what needs somebody comes first.
        let (shown, others): (Vec<&Work>, Vec<&Work>) = open.into_iter().partition(|w| is_in(&shown, w));
        let decided = self.decided();
        let (last, earlier) = decided.split_at(decided.len().min(DECISIONS));
        let mut out = self.board(&shown, last, (others.len() + quiet.len(), earlier.len()), true);
        if !earlier.is_empty() {
            out.push_str("\nDECIDED BEFORE THOSE (`nahuali show NAME` gives the answer)\n");
            for ask in earlier {
                let Some((how, marks)) = &ask.closed else { continue };
                let name = format!("{}ask:{}", self.place(&ask.marks), ask.id);
                let how = if matches!(how, Closed::Answered(_)) { "answered" } else { "withdrawn" };
                let (ago, question) = (marks.at.ago(self.now), start(&ask.question, GLANCE));
                out.push_str(&format!("  {name}  {how} · {ago} · {question}\n"));
            }
        }
        if !others.is_empty() {
            out.push_str("\nMORE WORK (one line each; `nahuali show NAME` gives a card whole)\n");
            for work in others {
                let name = format!("{}{}", self.place(&work.marks), work.slug);
                let standing = match self.state.standing_at(work, self.now) {
                    Standing::Blocked(why) => format!("blocked by {}", start(&why, GLANCE)),
                    other => other.word().to_string(),
                };
                let line = start(&work.line, GLANCE);
                out.push_str(&format!("  {name}  {standing} · {} · {line}\n", work.marks.at.ago(self.now)));
            }
        }
        if !quiet.is_empty() {
            out.push_str(&format!(
                "\nQUIET ({} nobody has touched in 14 days; what they say may not be true)\n",
                crate::more::count(quiet.len(), "piece of work", "pieces of work")
            ));
            let mut line = String::new();
            for work in &quiet {
                let name = format!("{}{}", self.place(&work.marks), work.slug);
                if !line.is_empty() && line.chars().count() + name.chars().count() > WIDE {
                    out.push_str(&format!("  {line},\n"));
                    line.clear();
                }
                line.push_str(if line.is_empty() { "" } else { ", " });
                line.push_str(&name);
            }
            out.push_str(&format!("  {line}\n"));
        }
        out.push_str("\nShortened to be read at once: `nahuali status --whole` says all of it\n");
        out
    }

    /// What a session is shown when it starts: every open ask, and only as
    /// much work and as many decisions as `budget` lets in, the most
    /// recently changed first. Finished work is not in it. What is left out
    /// is counted at the end, and `status` shows it all. Nothing when no
    /// ask, open work or decision is held. Lessons do not count: they
    /// arrive at their moment, not at the start.
    pub fn brief(&self, budget: &Budget) -> Option<String> {
        let (mut quiet, mut open): (Vec<&Work>, Vec<&Work>) =
            self.works().into_iter().filter(|w| w.status != Status::Done).partition(|w| self.quiet(w));
        let decided = self.decided();
        if self.asks().is_empty() && open.is_empty() && quiet.is_empty() && decided.is_empty() {
            return None;
        }
        // Work taken up again after a long while: what was said last is all
        // there is to start from.
        if open.is_empty() {
            open = std::mem::take(&mut quiet);
        }
        let mut recent = open.clone();
        recent.sort_by_key(|w| std::cmp::Reverse(w.marks.at));
        let mut kept: Vec<&str> = Vec::new();
        for work in &recent {
            if kept.len() == budget.works {
                break;
            }
            kept.push(&work.slug);
            let shown: Vec<&Work> =
                open.iter().copied().filter(|w| kept.contains(&w.slug.as_str())).collect();
            // One card is always shown, however long it is.
            if kept.len() > 1 && self.works_text(&shown).len() > budget.bytes {
                kept.pop();
                break;
            }
        }
        let all = open.len();
        open.retain(|w| kept.contains(&w.slug.as_str()));
        let told = decided.len().min(budget.decided);
        let mut out =
            self.board(&open, &decided[..told], (all + quiet.len() - open.len(), decided.len() - told), true);
        let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let mut left = Vec::new();
        if all > open.len() {
            left.push(count(all - open.len(), "more piece of work", "more pieces of work"));
        }
        if !quiet.is_empty() {
            let one = "piece of work nobody has touched in 14 days";
            left.push(count(quiet.len(), one, "pieces of work nobody has touched in 14 days"));
        }
        if decided.len() > told {
            left.push(count(decided.len() - told, "more decision", "more decisions"));
        }
        if !left.is_empty() {
            out.push_str(&format!("\n+{} · `nahuali status` shows them all\n", left.join(", +")));
        }
        Some(out)
    }

    /// The notes of this project, by their start, in at most so many bytes:
    /// what somebody said before what an agent found out, then the newest. A
    /// note helps only whoever knows to ask for it, and an agent that is not
    /// told what was decided proposes again what was turned down.
    pub fn known(&self, bytes: usize) -> Option<String> {
        let mut notes = self.state.notes(self.scope);
        notes.sort_by_key(|n| (matches!(n.marks.who, Actor::Agent(_)), std::cmp::Reverse(n.marks.at)));
        let mut out = String::new();
        let mut told = 0;
        for note in &notes {
            let line = format!("  note:{}  {}\n", note.id, start(&note.text, KNOWN));
            if told > 0 && out.len() + line.len() > bytes {
                break;
            }
            out.push_str(&line);
            told += 1;
        }
        if told == 0 {
            return None;
        }
        if told < notes.len() {
            out.push_str(&format!(
                "  +{} more · `nahuali recall \"ABOUT\"` finds them\n",
                notes.len() - told
            ));
        }
        Some(format!(
            "KNOWN ABOUT THIS PROJECT\nWhat was said or found out here, by its start. Before you propose or decide \
             something one of them is about, read it whole: `nahuali show NAME`\n{out}"
        ))
    }

    /// The lessons whose moment no command and no error shows, by their
    /// moment, in at most so many bytes: this project's own first, then the
    /// newest. Nobody was ever told five in six of them. An agent cannot be
    /// told when their moment comes, but it can know that they are there.
    pub fn moments(&self, bytes: usize) -> Option<String> {
        let mut lessons = self.state.lessons(self.scope);
        lessons.retain(|l| l.is_unseen(self.now));
        lessons.sort_by_key(|l| (l.marks.project != self.project, std::cmp::Reverse(l.marks.at)));
        let mut out = String::new();
        let mut told = 0;
        for lesson in &lessons {
            let line = format!("  lesson:{}  {}\n", lesson.id, start(&lesson.moment, MOMENT));
            if told > 0 && out.len() + line.len() > bytes {
                break;
            }
            out.push_str(&line);
            told += 1;
        }
        if told == 0 {
            return None;
        }
        if told < lessons.len() {
            out.push_str(&format!("  +{} more · `nahuali lessons` shows them all\n", lessons.len() - told));
        }
        Some(format!(
            "LESSONS TO READ WHEN THEIR MOMENT COMES\nNo command has shown it, so nothing else will tell you. \
             If one is about what you are going to do, read it first: `nahuali show NAME`\n{out}"
        ))
    }

    /// What this very session wrote on its cards, nothing left out: for when
    /// its own conversation has been compacted.
    pub fn own(&self) -> Option<String> {
        let mut out = String::new();
        let mine = |w: &&Work| ours(&w.marks) && w.status != Status::Done;
        for work in self.works().into_iter().filter(mine) {
            out.push_str(&format!("  {} · {}\n", work.slug, work.line));
            out.extend(work.done.iter().map(|done| format!("    done: {done}\n")));
            out.extend(work.next.iter().map(|next| format!("    next: {next}\n")));
        }
        (!out.is_empty()).then(|| {
            format!("Your conversation was compacted. What you had written down yourself, whole:\n{out}")
        })
    }

    /// The board, with `works` and `decided` as what is shown of them and
    /// `hidden` as how many of each are left out but still counted. In `short`,
    /// what has waited long takes one line.
    fn board(&self, works: &[&Work], decided: &[&Ask], hidden: (usize, usize), short: bool) -> String {
        let asks = self.asks();
        let (old, recent): (Vec<&Ask>, Vec<&Ask>) =
            asks.iter().partition(|a| a.marks.at.until(self.now) >= LONG_WAIT);
        let whose = if self.wide() { "every project" } else { self.project };
        let mut out = String::new();
        let lessons = self.state.lessons(self.scope).len();
        let count = |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        let learned = if lessons == 0 {
            String::new()
        } else {
            format!(" · {} in force", count(lessons, "lesson", "lessons"))
        };
        if asks.is_empty() && works.is_empty() && decided.is_empty() && hidden == (0, 0) {
            let held =
                if lessons == 0 { "nothing held yet".to_string() } else { format!("no work held{learned}") };
            out.push_str(&format!("{whose} · {held}\n"));
        } else {
            out.push_str(&format!(
                "{whose} · {} waiting on the person{} · {}{learned}\n",
                asks.len(),
                match old.len() {
                    0 => String::new(),
                    n => format!(" ({n} for more than a week)"),
                },
                count(works.len() + hidden.0, "piece of work", "pieces of work")
            ));
        }
        if !recent.is_empty() {
            out.push_str("\nWAITING ON THE PERSON\n");
            out.extend(recent.iter().map(|ask| self.ask_block(ask)));
        }
        if !old.is_empty() {
            out.push_str(
                "\nASKED MORE THAN A WEEK AGO (if what you know settles one or it no longer matters: \
                 nahuali answer ASK \"WHY\" --withdraw)\n",
            );
            for ask in &old {
                if short {
                    let mut about = vec![ask.marks.at.ago(self.now)];
                    about.extend(crate::dream::moot(self.state, ask));
                    let name = format!("{}ask:{}", self.place(&ask.marks), ask.id);
                    let about = about.join(" · ");
                    out.push_str(&format!("  {name}  {} · {about}\n", start(&ask.question, OLD)));
                } else {
                    out.push_str(&self.ask_block(ask));
                }
            }
        }
        out.push_str(&self.works_text(works));
        if !decided.is_empty() {
            out.push_str("\nDECIDED IN THE LAST 7 DAYS\n");
            for ask in decided {
                let Some((how, marks)) = &ask.closed else { continue };
                let name = format!("{}ask:{}", self.place(&ask.marks), ask.id);
                let pad = " ".repeat(name.chars().count() + 4);
                out.push_str(&format!("  {name}  {}\n", start(&ask.question, SHOWN)));
                match how {
                    Closed::Answered(text) => {
                        let text = start(text, SHOWN);
                        out.push_str(&format!(
                            "{pad}answer: {text}\n{pad}decided by {}\n",
                            decided_by(marks, self.now)
                        ))
                    }
                    Closed::Withdrawn(why) => {
                        let why = start(why, SHOWN);
                        out.push_str(&format!("{pad}withdrawn: {why}\n{pad}by {}\n", self.said(marks)))
                    }
                }
            }
        }
        if self.damaged > 0 {
            out.push_str(&format!(
                "\nnote: {} of the log could not be read and was left out\n",
                lines(self.damaged)
            ));
        }
        if self.newer > 0 {
            out.push_str(&format!(
                "\nnote: {} of the log was written by a newer nahuali and was left out\n",
                lines(self.newer)
            ));
        }
        out
    }

    /// One question, with all that is known of it.
    fn ask_block(&self, ask: &Ask) -> String {
        let name = format!("{}ask:{}", self.place(&ask.marks), ask.id);
        let pad = " ".repeat(name.chars().count() + 4);
        let mut out = format!("  {name}  {}\n", start(&ask.question, SHOWN));
        let mut about = Vec::new();
        if let Some(blocks) = &ask.blocks {
            about.push(format!("blocks {}", start(blocks, GLANCE)));
        }
        if let Some(work) = &ask.work {
            about.push(format!("holds {work}"));
        }
        if let Some(to) = ask.to.as_deref().filter(|to| *to != self.me) {
            about.push(format!("for {to}"));
        }
        if let Some(recommends) = &ask.recommends {
            about.push(format!("recommends {}", start(recommends, SHOWN)));
        }
        if !about.is_empty() {
            out.push_str(&format!("{pad}{}\n", about.join(" · ")));
        }
        let moot = crate::dream::moot(self.state, ask);
        if !moot.is_empty() {
            out.push_str(&format!("{pad}in doubt: {}\n", moot.join(" · ")));
        }
        out.push_str(&format!("{pad}asked by {}\n", self.said(&ask.marks)));
        out
    }

    /// The work part of the board.
    fn works_text(&self, works: &[&Work]) -> String {
        let mut out = String::new();
        let (quiet, works): (Vec<&Work>, Vec<&Work>) = works.iter().partition(|w| self.quiet(w));
        if !works.is_empty() {
            out.push_str("\nWORK\n");
            // One column for the names, as wide as the longest.
            let wide = works
                .iter()
                .map(|w| self.place(&w.marks).chars().count() + w.slug.chars().count())
                .max()
                .unwrap_or(0);
            for work in &works {
                let name = format!("{:<wide$}", format!("{}{}", self.place(&work.marks), work.slug));
                let pad = " ".repeat(wide + 4);
                let standing = match self.state.standing_at(work, self.now) {
                    Standing::Blocked(why) => format!("blocked by {why}"),
                    Standing::Waiting(asks) => format!("waiting on ask:{}", asks.join(", ask:")),
                    other => other.word().to_string(),
                };
                let line = if work.line.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", start(&work.line, SHOWN))
                };
                out.push_str(&format!("  {name}  {standing}{line}\n"));
                if let Some(goal) = &work.goal {
                    out.push_str(&format!("{pad}goal: {}\n", start(goal, SHOWN)));
                }
                if let Some(last) = work.done.last() {
                    let more = if work.done.len() > 1 {
                        format!(" (and {} before)", work.done.len() - 1)
                    } else {
                        String::new()
                    };
                    out.push_str(&format!("{pad}done: {}{more}\n", start(last, SHOWN)));
                }
                if !work.next.is_empty() {
                    out.push_str(&format!(
                        "{pad}next: {}\n",
                        work.next.iter().map(|n| start(n, SHOWN)).collect::<Vec<_>>().join("; ")
                    ));
                }
                out.push_str(&format!("{pad}{}\n", self.marks(&work.marks)));
            }
        }
        if !quiet.is_empty() {
            out.push_str("\nQUIET (nobody has touched it in 14 days; what it says may not be true)\n");
            let names: Vec<String> =
                quiet.iter().map(|w| format!("{}{}", self.place(&w.marks), w.slug)).collect();
            let wide = names.iter().map(|n| n.chars().count()).max().unwrap_or(0);
            for (work, name) in quiet.iter().zip(&names) {
                let name = format!("{name:<wide$}");
                let line = if work.line.is_empty() {
                    String::new()
                } else {
                    format!(" · {}", start(&work.line, GLANCE))
                };
                let (who, ago) = (who(&work.marks), work.marks.at.ago(self.now));
                out.push_str(&format!("  {name}  {who} · {ago}{line}\n"));
            }
            out.push_str(
                "  `nahuali show NAME` says what it was; `nahuali update NAME --status done` closes it\n",
            );
        }
        out
    }

    pub fn json(&self) -> Value {
        let marks = |m: &Marks| {
            json!({
                "who": m.who,
                "sure": m.sure,
                "at": m.at,
                "commit": m.commit,
                "project": m.project,
                "private": m.private,
                "person": m.person,
                "mine": m.mine,
                "session": m.session,
                "this_session": ours(m),
            })
        };
        let asks: Vec<Value> = self
            .asks()
            .iter()
            .map(|a| {
                json!({
                    "ask": a.id, "question": a.question, "blocks": a.blocks,
                    "recommends": a.recommends, "work": a.work, "to": a.to, "marks": marks(&a.marks),
                })
            })
            .collect();
        let works: Vec<Value> = self
            .works()
            .iter()
            .map(|w| {
                let (standing, why, waiting) = match self.state.standing_at(w, self.now) {
                    Standing::Blocked(why) => ("blocked", Some(why), Vec::new()),
                    Standing::Waiting(asks) => ("waiting", None, asks),
                    Standing::Moving => ("moving", None, Vec::new()),
                    Standing::NotStarted => ("not-started", None, Vec::new()),
                    Standing::Quiet => ("quiet", None, Vec::new()),
                    Standing::Done => ("done", None, Vec::new()),
                };
                json!({
                    "work": w.slug, "title": w.title, "goal": w.goal, "standing": standing,
                    "blocked_by": why, "waiting_on": waiting, "line": w.line,
                    "done": w.done, "next": w.next, "marks": marks(&w.marks),
                })
            })
            .collect();
        let decided: Vec<Value> = self
            .decided()
            .iter()
            .filter_map(|a| {
                let (how, m) = a.closed.as_ref()?;
                let (kind, text) = match how {
                    Closed::Answered(text) => ("answered", text),
                    Closed::Withdrawn(why) => ("withdrawn", why),
                };
                Some(json!({ "ask": a.id, "question": a.question, "closed": kind, "text": text, "marks": marks(m) }))
            })
            .collect();
        json!({
            "project": self.project,
            "every_project": self.wide(),
            "asks": asks,
            "works": works,
            "decided": decided,
            "unreadable_lines": self.damaged,
            "newer_lines": self.newer,
        })
    }
}

fn lines(n: usize) -> String {
    if n == 1 { "1 line".to_string() } else { format!("{n} lines") }
}

/// The longest board that is given whole, in bytes: a tool that runs agents
/// cuts what it shows them somewhere past this.
const FITS: usize = 12_000;
/// How much of a longer one goes to whole cards.
const CARDS: usize = 4_000;
/// How many decisions of a longer one are whole, the latest.
const DECISIONS: usize = 8;
/// How long a line of names is.
const WIDE: usize = 110;

/// How much of a text is shown where many are shown together.
const SHOWN: usize = 280;
/// And where each has only a line.
const GLANCE: usize = 100;
/// How much of a question that has waited long is shown at the start.
const OLD: usize = 160;

/// The start of a text, cut between words, when it is longer than fits.
fn start(text: &str, shown: usize) -> std::borrow::Cow<'_, str> {
    let Some((end, _)) = text.char_indices().nth(shown) else { return text.into() };
    let cut = text[..end].rfind(' ').unwrap_or(end);
    format!("{} …", &text[..cut]).into()
}

/// One card whole: all it says and how it got there, the latest first.
pub fn whole(state: &State, work: &Work, now: Time) -> String {
    let standing = match state.standing_at(work, now) {
        Standing::Blocked(why) => format!("blocked by {why}"),
        Standing::Waiting(asks) => format!("waiting on ask:{}", asks.join(", ask:")),
        other => other.word().to_string(),
    };
    let mut out = format!("{}/{} · {standing}\n", work.marks.project, work.slug);
    if work.title != work.slug {
        out.push_str(&format!("  {}\n", work.title));
    }
    if !work.line.is_empty() {
        out.push_str(&format!("  now: {}\n", work.line));
    }
    out.extend(work.goal.iter().map(|g| format!("  goal: {g}\n")));
    out.extend(work.next.iter().map(|n| format!("  next: {n}\n")));
    out.extend(work.done.iter().map(|d| format!("  done: {d}\n")));
    out.push_str(&format!("  {} · {}\n", who(&work.marks), work.marks.sure.line()));
    if !work.history.is_empty() {
        out.push_str("\nHOW IT GOT HERE\n");
        for change in work.history.iter().rev().take(20) {
            out.push_str(&format!(
                "  {}  {} · {}\n",
                change.at.ago(now),
                change.by.line(),
                start(&change.what, SHOWN)
            ));
        }
        if work.history.len() > 20 {
            out.push_str(&format!("  and {} before\n", work.history.len() - 20));
        }
    }
    out
}

/// One line that says where a piece of work stands after an update.
pub fn work_line(state: &State, work: &Work) -> String {
    let standing = match state.standing(work) {
        Standing::Blocked(why) => format!("blocked by {why}"),
        Standing::Waiting(asks) => format!("waiting on ask:{}", asks.join(", ask:")),
        other => other.word().to_string(),
    };
    let line = if work.line.is_empty() { String::new() } else { format!(" · {}", start(&work.line, SHOWN)) };
    format!("{}/{} · {standing}{line}", work.marks.project, work.slug)
}

/// Whether it was said in the session that is reading it now.
fn ours(marks: &Marks) -> bool {
    marks.session.is_some() && marks.session == crate::env::session()
}

/// Who said it: `claude-code 9f3a1c`, the agent and the end of the session
/// it spoke in, so that another session's work is not taken for one's own.
/// The session reading is not tagged: `this session` says it.
fn who(marks: &Marks) -> String {
    let tag = marks.tag().filter(|_| !ours(marks)).map(|t| format!(" {t}")).unwrap_or_default();
    match &marks.who {
        Actor::Reported { by, from } => format!("{by}{tag} (from {from})"),
        Actor::Person(name) | Actor::Agent(name) => format!("{name}{tag}"),
    }
}

/// Who said something and when, with what an agent's word is worth.
pub fn said(marks: &Marks, now: Time) -> String {
    let who = if marks.who.is_person() { who(marks) } else { format!("{}, an agent", who(marks)) };
    let this = if ours(marks) { " · this session" } else { "" };
    let private = if marks.private { " · private" } else { "" };
    format!("{who}{this} · {}{private}", marks.at.ago(now))
}

/// Who decided, and when. An answer passed on is of whoever gave it, not of
/// the agent that wrote it down.
fn decided_by(marks: &Marks, now: Time) -> String {
    let Actor::Reported { by, from } = &marks.who else { return said(marks, now) };
    let private = if marks.private { " · private" } else { "" };
    format!("{from}, passed on by {by} · {}{private}", marks.at.ago(now))
}

/// How much of a lesson's moment is shown where many are.
const MOMENT: usize = 100;

/// How much of a note is shown when a session starts.
const KNOWN: usize = 130;

/// How what was found out about a failure is left to the next.
pub const TEACH: &str = "Whoever finds what avoids one of them leaves it to the next: \
     nahuali learn \"WHAT TO DO INSTEAD\" --fails \"WORDS OF THE ERROR\"";

/// What keeps going wrong, each with the lessons there are about it.
pub fn failing(state: &State, scope: Scope<'_>, known: &[crate::heard::Known], whose: bool) -> String {
    let mut out = String::new();
    for one in known {
        let tools = one.tools.iter().map(String::as_str).collect::<Vec<_>>().join(", ");
        let of = if whose { format!(" of {tools}") } else { String::new() };
        out.push_str(&format!("  {:>3} agents{of}  {}\n", one.agents, one.sign));
        if whose && one.told > 0 {
            out.push_str(&format!(
                "              told to {} when they started; {} ran into it all the same\n",
                one.told, one.despite
            ));
        }
        if whose && one.is_broken() {
            out.push_str(
                "              knowing of it does not avoid it: something is broken, and it is for a person to \
                 mend. Agents are no longer told when they start\n",
            );
        }
        for lesson in state.about_failure(scope, &one.sign).into_iter().take(2) {
            out.push_str(&format!("              lesson:{}  {}\n", lesson.id, start(&lesson.rule, SHOWN)));
        }
    }
    out
}

/// A lesson as it is shown to someone about to act: the rule, its moment,
/// and what brought it: the words it matched, or how alike it is in meaning.
pub fn lesson_block(
    lesson: &Lesson,
    because: &[String],
    alike: Option<f64>,
    doubts: Option<&Vec<String>>,
    now: Time,
) -> String {
    let name = format!("lesson:{}", lesson.id);
    let pad = " ".repeat(name.chars().count() + 4);
    let mut out = format!("  {name}  {}\n{pad}when: {}\n", lesson.rule, lesson.moment);
    let mut marks = Vec::new();
    if let Some(alike) = alike {
        marks.push(format!("close in meaning ({alike:.2}), not the same words"));
    } else if !because.is_empty() {
        marks.push(format!("matched: {}", because.join(", ")));
    }
    marks.push(format!("learned by {}", said(&lesson.marks, now)));
    if lesson.everywhere {
        marks.push("every project".to_string());
    }
    if lesson.shown > 0 {
        marks.push(format!(
            "shown {}",
            if lesson.shown == 1 { "once".to_string() } else { format!("{} times", lesson.shown) }
        ));
    }
    if lesson.stop {
        marks.push("stops the act once".to_string());
    }
    out.push_str(&format!("{pad}{}\n", marks.join(" · ")));
    for doubt in doubts.into_iter().flatten() {
        out.push_str(&format!("{pad}{doubt}\n"));
    }
    out
}

/// Anything recalled, with its marks, and how alike it is when it was
/// found by meaning and not by its words.
pub fn thing_block(thing: &Thing, wide: bool, alike: Option<f64>, now: Time) -> String {
    let pad = " ".repeat(thing.key.chars().count() + 4);
    let mut out = format!("  {}  {}\n", thing.key, thing.title);
    for line in &thing.detail {
        out.push_str(&format!("{pad}{line}\n"));
    }
    let mut marks = match thing.kind {
        "work" => {
            let mut parts = vec![who(&thing.marks)];
            if ours(&thing.marks) {
                parts.push("this session".to_string());
            }
            parts.extend([thing.marks.sure.line(), thing.marks.at.ago(now)]);
            parts.extend(thing.marks.commit.iter().map(|c| format!("commit {c}")));
            if thing.marks.private {
                parts.push("private".to_string());
            }
            parts.join(" · ")
        }
        "decision" => format!("decided by {}", decided_by(&thing.marks, now)),
        "ask" => format!("asked by {}", said(&thing.marks, now)),
        "withdrawn" => format!("by {}", said(&thing.marks, now)),
        _ => said(&thing.marks, now),
    };
    if wide && thing.kind != "work" {
        marks.push_str(&format!(" · {}", thing.marks.project));
    }
    if let Some(alike) = alike {
        marks.push_str(&format!(" · {alike:.2} alike"));
    }
    out.push_str(&format!("{pad}{marks}\n"));
    out
}

/// How many lines of a card come with an answer, past where it stands.
const LINES: usize = 4;

/// What of a card answers a question: where it stands, and the lines that
/// hold most of what was asked, in their order. A card that has been worked on
/// for a month has thirty more, about other things. How many are left out is
/// said, with what shows them.
fn answering(thing: &Thing, asked: &BTreeSet<String>) -> Thing {
    let mut thing = thing.clone();
    if thing.kind != "work" || thing.detail.len() <= 1 + LINES {
        return thing;
    }
    let holds = |line: &String| {
        words::searched(line).into_iter().filter(|w| asked.contains(w)).collect::<BTreeSet<_>>().len()
    };
    let mut lines: Vec<(usize, usize)> =
        thing.detail.iter().enumerate().skip(1).map(|(at, line)| (at, holds(line))).collect();
    lines.retain(|(_, held)| *held > 0);
    // Of two that hold as much, the later says what is true now.
    lines.sort_by_key(|(at, held)| std::cmp::Reverse((*held, *at)));
    let mut kept: BTreeSet<usize> = lines.into_iter().take(LINES).map(|(at, _)| at).collect();
    kept.insert(0);
    let left = thing.detail.len() - kept.len();
    let mut at = 0..;
    thing.detail.retain(|_| at.next().is_some_and(|at| kept.contains(&at)));
    let name = thing.key.strip_prefix("work:").unwrap_or(&thing.key);
    thing.detail.push(format!("+{left} more lines · nahuali show {name}"));
    thing
}

/// Something that answers a question, with what brought it: nothing more to
/// say when it holds every word now.
pub fn answer_block(answer: &Answer, question: &str, wide: bool, now: Time) -> String {
    let asked: BTreeSet<String> = words::searched(question).into_iter().collect();
    let mut out = thing_block(&answering(&answer.thing, &asked), wide, None, now);
    let pad = " ".repeat(answer.thing.key.chars().count() + 4);
    if let Some(before) = &answer.before {
        out.push_str(&format!("{pad}it said, {}: {}\n", before.at.ago(now), start(&before.what, SHOWN)));
    }
    if !answer.every {
        let mut why = Vec::new();
        if !answer.holds.is_empty() {
            why.push(format!("holds {}", answer.holds.join(", ")));
        }
        why.extend(answer.alike.map(|alike| format!("{alike:.2} alike")));
        out.push_str(&format!("{pad}{}\n", why.join(" · ")));
    }
    out
}
