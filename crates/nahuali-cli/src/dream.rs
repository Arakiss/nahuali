//! What the memory finds in itself when it goes over all it holds: lessons
//! out of date or said twice, paths that are gone, failures nobody has
//! learned from, work nobody touches.
//!
//! Nobody has to ask for it. What is in doubt about a lesson goes with the
//! lesson when it is told ([`doubts`]), which is when it can do harm and when
//! someone is there who can check it.
//!
//! It changes nothing. Each finding comes with what it was seen in and the
//! command that settles it, for an agent or a person to judge. A memory that
//! rewrites itself can put a wrong thing where a right one was, and nobody is
//! there to see it.
//!
//! What was judged right as it is stays judged, on this machine, in
//! `<home>/local/dreams`.

use std::collections::{BTreeMap, BTreeSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use nahuali_core::state::{Ask, LONG_WAIT, QUIET_AFTER};
use nahuali_core::{Lesson, Mind, Scope, Standing, State, Status, Time, dream, id};
use serde_json::json;

use crate::remote::Remote;
use crate::{Failure, env, heard, open, parse, words};

/// How many are shown at once: a long list is put off. Their lessons are shown
/// whole: what is not read cannot be kept in the one that takes their place.
const SHOWN: usize = 3;
/// How many pieces of work left behind are named.
const NAMED: usize = 5;
/// How close in meaning two lessons have to be to be looked at at all.
const CLOSE: f64 = 0.6;
/// How alike two are when they may say the same: by meaning and half of what
/// they share in words, or by words alone when there is no model. Of 220
/// lessons of real work, the pairs over the first line said the same in seven
/// of ten; by meaning alone, in three of the ten closest.
const ALIKE: f64 = 0.95;
const ALIKE_IN_WORDS: f64 = 0.28;

/// One thing that may have to be put right.
pub struct Dream {
    /// What it is called by, the same while what it is about is the same.
    pub name: String,
    pub kind: &'static str,
    said: Vec<String>,
    about: Vec<String>,
}

impl Dream {
    fn new(kind: &'static str, about: Vec<String>, said: Vec<String>) -> Self {
        let mut of = about.clone();
        of.sort();
        let mut hasher = DefaultHasher::new();
        (kind, of).hash(&mut hasher);
        let name = id::short(&id::ulid(0, u128::from(hasher.finish())), 6);
        Self { name, kind, said, about }
    }
}

fn cut(rule: &str, most: usize) -> String {
    if rule.chars().count() <= most {
        return rule.to_string();
    }
    format!("{}…", rule.chars().take(most).collect::<String>().trim_end())
}

fn told(lesson: &Lesson) -> String {
    let reach = if lesson.everywhere { "every project" } else { &lesson.marks.project };
    let times = match lesson.shown {
        0 => "never told".to_string(),
        1 => "told once".to_string(),
        n => format!("told {n} times"),
    };
    format!("{reach} · {times}")
}

fn one(lesson: &Lesson, now: Time) -> String {
    let name = &lesson.id;
    format!("lesson:{name}  {}\n    {} · {}", lesson.rule, told(lesson), lesson.marks.at.ago(now))
}

/// What one lesson in the place of these would be.
fn instead(lessons: &[&Lesson]) -> String {
    let projects: BTreeSet<&str> = lessons.iter().map(|l| l.marks.project.as_str()).collect();
    let all = projects.len() > 1 && !lessons.iter().any(|l| l.everywhere);
    let replaces: Vec<String> = lessons.iter().map(|l| format!("--replaces {}", l.id)).collect();
    format!("nahuali learn \"…\" {}{}", replaces.join(" "), if all { " --everywhere" } else { "" })
}

/// All that is found, what costs most to leave as it is first.
pub fn all(mind: &Mind<Remote>, local: &Path, project: &str, scope: Scope<'_>, now: Time) -> Vec<Dream> {
    let state = mind.state();
    let lessons = state.lessons(scope);
    let mut found = Vec::new();
    let mut spoken: BTreeSet<String> = BTreeSet::new();
    for (pair, older, newer) in outgrown(state, project) {
        if !scope.reaches(&older.marks, older.everywhere) {
            continue;
        }
        spoken.extend([older.id.clone(), newer.id.clone()]);
        found.push(Dream::new(
            OUT_OF_DATE,
            vec![older.id.clone(), newer.id.clone()],
            vec![
                format!("one lesson names {}, and a later one {}", pair.was, pair.is),
                one(older, now),
                one(newer, now),
                format!("if one took the place of the other: {}", instead(&[older, newer])),
            ],
        ));
    }
    found.extend(gone(&lessons, project, now));
    found.extend(wide(&lessons, now));
    found.extend(alike(mind, &lessons, scope, project, &spoken, now));
    found.extend(unlearned(state, local, project, now));
    found.extend(unanswered(state, scope, now));
    found.extend(quiet(state, scope, now));
    let settled = settled(local);
    found.retain(|dream| !settled.contains(&dream.name));
    found
}

const OUT_OF_DATE: &str = "out of date";
const PATH_GONE: &str = "a path is gone";
const TOO_WIDE: &str = "told too widely";
const UNANSWERED: &str = "nobody answered";
const LEFT_BEHIND: &str = "left behind";
/// How many agents a word alone brings a lesson to in a week before it is
/// doubtful that it marks a moment. In four days of real work one such word
/// brought its lesson 28 times, of the 68 that any lesson was told.
const WIDELY: usize = 20;
const WEEK: u64 = 7 * 86_400;
/// How much of the later lesson goes with the one in doubt.
const LATER: usize = 300;

/// The lessons a later one leaves in doubt, with it. One for every project is
/// answered by what any of them learned later, if it is not private.
fn outgrown<'a>(state: &'a State, project: &str) -> Vec<(dream::Outgrown, &'a Lesson, &'a Lesson)> {
    let lessons = state.lessons(Scope::AllFrom(project));
    let both = |pair: dream::Outgrown| {
        let (older, newer) = (state.lesson(&pair.older)?, state.lesson(&pair.newer)?);
        Some((pair, older, newer))
    };
    dream::outgrown(&lessons).into_iter().filter_map(both).collect()
}

/// What is in doubt about the lessons that are going to be told, by lesson:
/// it is said with each, to who can see now which is true.
pub fn doubts(
    state: &State,
    local: &Path,
    project: &str,
    telling: &[&Lesson],
    now: Time,
) -> BTreeMap<String, Vec<String>> {
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    if telling.is_empty() {
        return found;
    }
    let settled = settled(local);
    let mut add = |lesson: &Lesson, dream: &Dream, said: Vec<String>| {
        if !settled.contains(&dream.name) {
            let lines = found.entry(lesson.id.clone()).or_default();
            lines.extend(said);
            lines.push(format!("  right as it is: nahuali dream --fine {}", dream.name));
        }
    };
    for (pair, older, newer) in outgrown(state, project) {
        if !telling.iter().any(|l| l.id == older.id) {
            continue;
        }
        let dream = Dream::new(OUT_OF_DATE, vec![older.id.clone(), newer.id.clone()], Vec::new());
        let said = vec![
            format!("in doubt: it names {}, and a later lesson {}", pair.was, pair.is),
            format!(
                "  lesson:{} · {} · {}: {}",
                newer.id,
                newer.marks.project,
                newer.marks.at.ago(now),
                cut(&newer.rule, LATER)
            ),
            format!("  once you have seen which is true: {}", instead(&[older, newer])),
        ];
        add(older, &dream, said);
    }
    for dream in gone(telling, project, now) {
        let Some(lesson) = telling.iter().find(|l| l.id == dream.about[0]) else { continue };
        let said = vec![
            format!("in doubt: {} is not on this machine", dream.about[1..].join(" and ")),
            format!("  once you have seen what is true: {}", instead(&[lesson])),
        ];
        add(lesson, &dream, said);
    }
    for dream in wide(telling, now) {
        let Some(lesson) = telling.iter().find(|l| l.id == dream.about[0]) else { continue };
        let said = vec![
            format!("in doubt: {}", dream.said[0]),
            format!("  if this is not its moment: {}", narrower(lesson)),
        ];
        add(lesson, &dream, said);
    }
    crate::uses::count("doubts", found.len());
    found
}

/// The whole paths a text names that are not on this machine.
fn missing(text: &str) -> Vec<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let missing = |path: &String| {
        let whole = path.strip_prefix('~').map_or_else(|| path.clone(), |rest| format!("{home}{rest}"));
        // On a disk that is not here now, nothing is there and nothing is gone.
        let mut parts = Path::new(&whole).components();
        let root: std::path::PathBuf = parts.by_ref().take(3).collect();
        root.exists() && !Path::new(&whole).exists()
    };
    dream::paths(text).into_iter().filter(missing).collect()
}

/// What makes it doubtful that a question still matters. Nothing here answers
/// it: the work may be finished because someone guessed.
pub fn moot(state: &State, ask: &Ask) -> Vec<String> {
    let mut signs = Vec::new();
    let held = ask.work.as_ref().and_then(|slug| state.work(&ask.marks.project, slug));
    if let Some(work) = held.filter(|w| w.status == Status::Done) {
        signs.push(format!("the work it holds, {}, is finished", work.slug));
    }
    let gone = missing(&ask.question);
    if !gone.is_empty() {
        signs.push(format!("{} is not on this machine", gone.join(" and ")));
    }
    signs
}

/// Questions nobody has answered in so long that nobody may: those with a sign
/// that they no longer matter come first.
fn unanswered(state: &State, scope: Scope<'_>, now: Time) -> Option<Dream> {
    let mut asks = state.open_asks(scope);
    asks.retain(|a| a.marks.at.until(now) >= LONG_WAIT);
    let count = asks.len();
    if count == 0 {
        return None;
    }
    let mut asks: Vec<(&Ask, Vec<String>)> = asks.into_iter().map(|a| (a, moot(state, a))).collect();
    asks.sort_by_key(|(_, signs)| signs.is_empty());
    let mut said = vec![format!(
        "{} on the person for more than a week",
        crate::more::count(count, "question has waited", "questions have waited")
    )];
    said.extend(asks.iter().take(NAMED).map(|(ask, signs)| {
        let mut about = vec![ask.marks.project.clone(), ask.marks.at.ago(now)];
        about.extend(signs.iter().cloned());
        format!("ask:{}  {}\n    {}", ask.id, cut(&ask.question, 200), about.join(" · "))
    }));
    if count > NAMED {
        said.push(format!("and {} more", count - NAMED));
    }
    said.push("if one no longer matters: nahuali answer ASK \"WHY\" --withdraw".into());
    said.push("if it does: ask the person when you next speak, in one line".into());
    let about = asks.iter().map(|(a, _)| a.id.clone()).collect();
    Some(Dream::new(UNANSWERED, about, said))
}

/// Lessons that send whoever reads them to a path that is not there.
fn gone(lessons: &[&Lesson], project: &str, now: Time) -> Vec<Dream> {
    let mut found = Vec::new();
    // A path is of the machine it was written on: of another project's
    // lessons this machine may know nothing.
    for lesson in lessons.iter().filter(|l| l.everywhere || l.marks.project == project) {
        let paths: Vec<String> = missing(&lesson.rule);
        if paths.is_empty() {
            continue;
        }
        let mut about = vec![lesson.id.clone()];
        about.extend(paths.clone());
        found.push(Dream::new(
            PATH_GONE,
            about,
            vec![
                format!("a lesson names {}, which is not on this machine", paths.join(" and ")),
                one(lesson, now),
                format!("if it moved: {}", instead(&[lesson])),
                format!("if it is no longer true: nahuali retire {} \"WHY\"", lesson.id),
            ],
        ));
    }
    found.sort_by_key(|dream| {
        std::cmp::Reverse(lessons.iter().find(|l| l.id == dream.about[0]).map(|l| l.shown))
    });
    found
}

/// Lessons that a word alone brings to everyone: told so often, they are not
/// read when they matter. Those told most come first.
fn wide(lessons: &[&Lesson], now: Time) -> Vec<Dream> {
    let since = Time(now.0.saturating_sub(WEEK));
    let mut found: Vec<(usize, Dream)> = Vec::new();
    for lesson in lessons {
        let (marks, agents) = (lesson.plain_marks(), lesson.told_since(since));
        if marks.is_empty() || agents < WIDELY {
            continue;
        }
        let mut about = vec![lesson.id.clone()];
        about.extend(marks.iter().map(|m| m.to_string()));
        let said = vec![
            format!(
                "{agents} agents were told of it in the last 7 days, and a word alone brings it: `{}`",
                marks.join("`, `")
            ),
            one(lesson, now),
            format!("if most of them were doing something else: {}", narrower(lesson)),
        ];
        found.push((agents, Dream::new(TOO_WIDE, about, said)));
    }
    found.sort_by_key(|(agents, _)| std::cmp::Reverse(*agents));
    found.into_iter().map(|(_, dream)| dream).collect()
}

/// The same lesson, told at fewer moments: the marks that are more than a
/// word stay.
fn narrower(lesson: &Lesson) -> String {
    let plain = lesson.plain_marks();
    let exact = lesson.when.iter().filter(|w| !plain.contains(&w.trim()));
    let exact: String = exact.map(|w| format!(" --when \"{w}\"")).collect();
    format!("nahuali learn --replaces {}{exact} --when \"TWO OR THREE WORDS ONLY ITS MOMENT HAS\"", lesson.id)
}

fn line(measured: f64) -> f64 {
    std::env::var("NAHUALI_ALIKE").ok().and_then(|v| v.parse().ok()).unwrap_or(measured)
}

/// Lessons that may say the same.
fn alike(
    mind: &Mind<Remote>,
    lessons: &[&Lesson],
    scope: Scope<'_>,
    project: &str,
    spoken: &BTreeSet<String>,
    now: Time,
) -> Vec<Dream> {
    let wide = if matches!(scope, Scope::Project(_)) { "project" } else { "all" };
    // No model, or a keeper that does not answer: words are enough for some.
    let words = dream::by_words(lessons);
    let (pairs, line) = match mind.journal().alike(wide, project, CLOSE) {
        Ok(Some(pairs)) => (dream::joined(&pairs, &words), line(ALIKE)),
        _ => (words, line(ALIKE_IN_WORDS)),
    };
    let find = |id: &String| lessons.iter().find(|l| l.id == *id).copied();
    let pairs: Vec<_> = pairs
        .into_iter()
        .filter(|(a, b, _)| !(spoken.contains(a) && spoken.contains(b)))
        .filter(|(a, b, _)| find(a).is_some() && find(b).is_some())
        .collect();
    dream::gather(&pairs, line)
        .into_iter()
        .map(|group| {
            let mut group: Vec<&Lesson> = group.iter().filter_map(find).collect();
            group.sort_by_key(|l| l.marks.at);
            let mut said = vec![format!("{} lessons may say the same", group.len())];
            said.extend(group.iter().map(|l| one(l, now)));
            said.push(format!("if one can say it all: {}", instead(&group)));
            Dream::new("said more than once", group.iter().map(|l| l.id.clone()).collect(), said)
        })
        .collect()
}

/// Failures that keep stopping agents and that no lesson is about, with what
/// those who got past them did.
fn unlearned(state: &State, local: &Path, project: &str, now: Time) -> Vec<Dream> {
    heard::known(local, project, None, now)
        .into_iter()
        .filter(|known| state.about_failure(Scope::Project(project), &known.sign).is_empty())
        .map(|known| {
            let mut said = vec![format!("{} agents ran into this, and no lesson is about it", known.agents)];
            said.push(known.sign.clone());
            for (failed, worked) in heard::got_past(local, project, &known.sign, now, 3) {
                said.push(format!("failed: {failed}\n    worked: {worked}"));
            }
            said.push("if you see what avoids it: nahuali learn \"WHAT TO DO INSTEAD\" --fails \"WORDS OF THE ERROR\"".into());
            Dream::new("nobody learned", vec![known.sign], said)
        })
        .collect()
}

/// Work that was moving and that nobody has said anything of in a long time.
fn quiet(state: &State, scope: Scope<'_>, now: Time) -> Option<Dream> {
    let mut works = state.works(scope, now);
    works.retain(|w| state.standing_at(w, now) == Standing::Quiet);
    let last = works.iter().map(|w| w.marks.at).min()?;
    works.sort_by_key(|w| w.marks.at);
    let count = works.len();
    let days = QUIET_AFTER / 86_400;
    let mut said = vec![match count {
        1 => format!("one piece of work has had no word for {days} days"),
        n => {
            format!("{n} pieces of work have had no word for {days} days, the oldest since {}", last.ago(now))
        }
    }];
    said.extend(works.iter().take(NAMED).map(|w| {
        format!("{}/{}  {}\n    {}", w.marks.project, w.slug, cut(&w.line, 160), w.marks.at.ago(now))
    }));
    if count > NAMED {
        said.push(format!("and {} more", count - NAMED));
    }
    said.push("if one is finished: nahuali update WORK --status done --project PROJECT".into());
    let about = works.iter().map(|w| format!("{}/{}", w.marks.project, w.slug)).collect();
    Some(Dream::new(LEFT_BEHIND, about, said))
}

fn settled(local: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(local.join("dreams")).unwrap_or_default().lines().map(str::to_string).collect()
}

/// `nahuali dream [--all] [--json] [--fine NAME]…`
pub fn run(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &["fine"], &["all", "json"])?;
    let [] = words(&args, "dream takes no words")?;
    let mind = open(&args)?;
    let project = env::project(args.value("project")).map_err(Failure::Usage)?;
    let local = env::home(args.value("home")).map_err(Failure::Usage)?.join("local");
    let now = Time::from_millis(env::now_ms());
    let scope = if args.has("all") { Scope::AllFrom(&project) } else { Scope::Project(&project) };
    let found = all(&mind, &local, &project, scope, now);
    let fine: Vec<String> =
        args.values("fine").iter().map(|n| n.strip_prefix("dream:").unwrap_or(n).to_string()).collect();
    if !fine.is_empty() {
        if let Some(unknown) = fine.iter().find(|n| !found.iter().any(|d| d.name == **n)) {
            return Err(Failure::Refused(format!("nothing found here is called dream:{unknown}")));
        }
        let mut kept = settled(&local);
        kept.extend(fine.iter().cloned());
        let lines: String = kept.iter().map(|n| format!("{n}\n")).collect();
        std::fs::write(local.join("dreams"), lines).map_err(|e| Failure::Refused(e.to_string()))?;
        return Ok(format!("{} · fine as it is, and not shown again\n", fine.join(", ")));
    }
    crate::uses::count("found", found.len());
    if args.has("json") {
        let found: Vec<_> = found
            .iter()
            .map(|d| json!({ "name": d.name, "kind": d.kind, "about": d.about, "said": d.said }))
            .collect();
        return Ok(format!("{}\n", json!({ "project": project, "found": found })));
    }
    if found.is_empty() {
        return Ok(format!("{project} · nothing to put right\n"));
    }
    let mut out = format!(
        "{project} · {} to put right. Nothing was changed: judge each before you settle it\n",
        crate::more::count(found.len(), "thing", "things")
    );
    for dream in found.iter().take(SHOWN) {
        out.push_str(&format!("\n{}  dream:{}\n", dream.kind.to_uppercase(), dream.name));
        for said in &dream.said {
            out.push_str(&format!("  {said}\n"));
        }
    }
    if found.len() > SHOWN {
        out.push_str(&format!(
            "\n{} more: they come when these are settled, or all at once with --json.\n",
            found.len() - SHOWN
        ));
    }
    out.push_str("\nWhat is right as it is: nahuali dream --fine NAME\n");
    Ok(out)
}

/// Once a day on each project, to whoever starts first: that there is
/// something to put right. Never what, which would be one more thing to read.
pub fn nudge(mind: &Mind<Remote>, local: &Path, project: &str, now: Time) -> Option<String> {
    let mark = local.join(format!("dreamt-{project}"));
    let today = (now.0 / 86_400).to_string();
    if std::fs::read_to_string(&mark).is_ok_and(|day| day == today) {
        return None;
    }
    let _ = std::fs::write(&mark, &today);
    let found = all(mind, local, project, Scope::Project(project), now);
    let kinds: BTreeSet<&str> = found.iter().map(|d| d.kind).collect();
    // Work left behind and old questions are on the board already.
    if kinds.iter().all(|kind| [LEFT_BEHIND, UNANSWERED].contains(kind)) {
        return None;
    }
    crate::uses::count("dreams", found.len());
    Some(format!(
        "nahuali · {} in this memory may have to be put right ({}). When your own work leaves room: `nahuali dream`",
        crate::more::count(found.len(), "thing", "things"),
        kinds.into_iter().collect::<Vec<_>>().join(", ")
    ))
}
