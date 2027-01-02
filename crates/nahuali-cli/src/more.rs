//! The second and third parts: lessons that arrive at the moment of the
//! act, and notes that are recalled only when they clearly belong.

use nahuali_core::{Answer, Doing, Lesson, Mind, NewLesson, NewNote, Scope, Thing, Time};
use serde_json::json;

use crate::remote::Remote;
use crate::{Failure, env, here, open, parse, placed, settle, sign, sign_anywhere, text, usage, words};

/// `nahuali learn "RULE" --moment "WHEN" [--when "WORDS"]… [--replaces LESSON]… [--everywhere] [--stop]`
pub fn learn(argv: &[String]) -> Result<String, Failure> {
    let mut args = parse(argv, &["moment", "when", "fails", "replaces"], &["everywhere", "stop"])?;
    let replaces = args.values("replaces");
    let changes = ["moment", "when", "fails"].iter().any(|name| args.value(name).is_some())
        || args.has("everywhere")
        || args.has("stop");
    let rule = match (args.words.is_empty(), replaces.len()) {
        // What it says stays; when it is told is what changes.
        (true, 1) if changes => String::new(),
        (true, 1) => {
            return Err(usage(format!(
                "say what changes: the rule, in quotes, or when it is told, as in \
                 nahuali learn --replaces {} --when \"git push\"",
                replaces[0]
            )));
        }
        (true, 2..) => {
            return Err(usage(
                "one lesson in the place of several says all that they said: nahuali learn \"…\" --replaces A --replaces B",
            ));
        }
        _ => {
            let [rule] = words(
                &args,
                "learn takes one rule, in quotes: nahuali learn \"Agent worktrees start from the default branch\" --moment \"before spawning an agent in a worktree\"",
            )?;
            rule
        }
    };
    // The words of a command say when as well as a sentence does.
    let marks = args.values("when");
    if let Some(list) = marks.iter().find(|w| w.contains(',')) {
        let each = list.split(',').map(str::trim).filter(|w| !w.is_empty());
        let each: Vec<String> = each.take(4).map(|w| format!("--when \"{w}\"")).collect();
        return Err(usage(format!(
            "--when takes the words of one command, in their order, and no command has \"{list}\"\n  \
             say each moment apart, in words only it has: {}",
            each.join(" ")
        )));
    }
    let from_marks = (!marks.is_empty()).then(|| NewLesson::before(&marks));
    let fails = args.values("fails");
    let from_fails = (!fails.is_empty()).then(|| format!("it fails with \"{}\"", fails.join("\" or \"")));
    // One that takes the place of another has its moment from it.
    let from_old = (!replaces.is_empty()).then(String::new);
    let said = args.value("moment").map(str::to_string);
    let moment = said.or(from_old).or(from_marks).or(from_fails).ok_or_else(|| {
        usage(
            "a lesson needs the moment it applies: --moment \"before …\"\n  \
                 --moment says when, in words (\"before pushing to main\"); \
                 --when gives words of the command that mark it (\"git push\")",
        )
    })?;
    let new = NewLesson {
        rule,
        moment,
        when: args.values("when"),
        fails,
        everywhere: args.has("everywhere"),
        stop: args.has("stop"),
        replaces,
    };
    let marks_given = !new.when.is_empty();
    let mut mind = open(&args)?;
    let placed = new.everywhere || !new.replaces.is_empty();
    let whereabouts = if placed { String::new() } else { settle(&mut args, &mind, None)? };
    let instead = new.replaces.clone();
    let lesson = mind.learn(sign(&args)?, new)?;
    let reach = if lesson.everywhere { "every project".to_string() } else { lesson.marks.project.clone() };
    let marks = if lesson.when.is_empty() && !lesson.fails.is_empty() {
        String::new()
    } else if lesson.when.is_empty() {
        format!("the words of its moment ({})", lesson.moment)
    } else {
        lesson.when.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" or ")
    };
    let does = if lesson.stop { "stops the act once" } else { "is told" };
    let mut moments = Vec::new();
    if !marks.is_empty() {
        moments.push(format!("when what is about to be done has {marks}"));
    }
    if !lesson.fails.is_empty() {
        let fails = lesson.fails.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>().join(" or ");
        moments.push(format!("after something fails with {fails}"));
    }
    let moments = moments.join(", and ");
    let unseen = if lesson.when.is_empty() && lesson.fails.is_empty() {
        "  no command is marked, so it is listed by its moment at the start of each session. If a command or an \
         error shows that moment, --when \"WORDS\" or --fails \"WORDS\" brings it right then\n"
    } else {
        ""
    };
    let often = match lesson.when.iter().find(|w| nahuali_core::words::is_plain(w)) {
        Some(word) => format!(
            "  \"{word}\": one plain word comes only with a command that has another word of the moment; \
             two or three that only this moment has, as \"git push\", are told when they should be\n"
        ),
        None => String::new(),
    };
    let instead = if instead.is_empty() {
        String::new()
    } else {
        let old: Vec<_> =
            instead.iter().map(|l| format!("lesson:{}", l.strip_prefix("lesson:").unwrap_or(l))).collect();
        let from = if marks_given || lesson.when.is_empty() { "" } else { "; its marks are theirs" };
        format!("  in the place of {}, no longer told{from}\n", old.join(" and "))
    };
    Ok(format!(
        "lesson:{} · in force in {reach} · {does} {moments}\n{instead}{often}{unseen}{whereabouts}",
        lesson.id
    ))
}

/// A lesson that applies to an act: by the words that mark its moment, or
/// only by being close to it in meaning.
pub struct Told<'a> {
    pub lesson: &'a Lesson,
    pub because: Vec<String>,
    /// How alike, when it was not the words that brought it.
    pub alike: Option<f64>,
}

/// The lessons that apply to what is about to be done. Those brought by
/// their words come first; then, with `meaning` and a model in this memory,
/// those close in meaning that the words missed. Meaning is for whoever
/// asks: on real commands, unasked, it brought lessons nobody needed.
pub fn told<'a>(mind: &'a Mind<Remote>, project: &str, doing: &str, meaning: bool) -> Vec<Told<'a>> {
    let scope = Scope::Project(project);
    let state = mind.state();
    // Whoever asks may ask in a sentence; a hook brings the command itself.
    let about = if meaning { Doing::said(doing) } else { Doing::command(doing) };
    let mut told: Vec<Told<'a>> = state
        .check(scope, &about)
        .into_iter()
        .map(|a| Told { lesson: a.lesson, because: a.because, alike: None })
        .collect();
    // A long script is close to everything and to nothing: only a command
    // short enough to be about one thing is compared by meaning.
    if !meaning || doing.chars().count() > 400 {
        return told;
    }
    // No model, or a keeper that does not answer: the words are enough.
    let near = mind
        .journal()
        .near(doing, "project", project, Some("lesson"), 3, None)
        .map(|(near, _)| near)
        .unwrap_or_default();
    for (key, alike) in near {
        let Some(lesson) = key.strip_prefix("lesson:").and_then(|name| state.lesson(name)) else { continue };
        if lesson.in_force()
            && scope.reaches(&lesson.marks, lesson.everywhere)
            && !told.iter().any(|t| t.lesson.id == lesson.id)
        {
            told.push(Told { lesson, because: Vec::new(), alike: Some(alike) });
        }
    }
    told
}

/// `nahuali check "WHAT I AM ABOUT TO DO"`
pub fn check(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &["session"], &["json"])?;
    let [doing] = words(
        &args,
        "check takes what you are about to do, in quotes: nahuali check \"git worktree add ../side\"",
    )?;
    let mut mind = open(&args)?;
    let sig = sign(&args)?;
    let now = Time::from_millis(sig.at_ms);
    let (out, names, marks) = {
        let applies = told(&mind, &sig.project, &doing, true);
        let local = env::home(args.value("home")).map_err(Failure::Usage)?.join("local");
        let telling: Vec<_> = applies.iter().map(|a| a.lesson).collect();
        let doubts = crate::dream::doubts(mind.state(), &local, &sig.project, &telling, now);
        let out = if args.has("json") {
            let lessons: Vec<_> = applies
                .iter()
                .map(|a| {
                    json!({
                        "lesson": a.lesson.id, "rule": a.lesson.rule, "moment": a.lesson.moment, "stop": a.lesson.stop,
                        "because": a.because, "alike": a.alike, "shown": a.lesson.shown,
                        "doubts": doubts.get(&a.lesson.id),
                    })
                })
                .collect();
            format!("{}\n", json!({ "applies": lessons }))
        } else if applies.is_empty() {
            "no lesson applies\n".to_string()
        } else {
            let mut out = format!("{} to this\n", count(applies.len(), "lesson applies", "lessons apply"));
            for a in &applies {
                out.push_str(&text::lesson_block(
                    a.lesson,
                    &a.because,
                    a.alike,
                    doubts.get(&a.lesson.id),
                    now,
                ));
            }
            out
        };
        crate::uses::count("lessons", applies.len());
        let marks = applies.iter().flat_map(|a| a.because.clone()).collect::<Vec<_>>();
        (out, applies.iter().map(|a| a.lesson.id.clone()).collect::<Vec<String>>(), marks)
    };
    mind.shown(sig, names, marks, args.value("session").map(str::to_string), false)?;
    Ok(out)
}

/// `nahuali lessons`: every lesson in force here, the newest first or, with
/// `--told`, the one told most often: the first to narrow or to retire.
pub fn lessons(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &["all", "told"])?;
    let [] = words(&args, "lessons takes no words")?;
    let mind = open(&args)?;
    let project = here(&args, &mind)?;
    let scope = if args.has("all") { Scope::AllFrom(&project) } else { Scope::Project(&project) };
    let mut lessons = mind.state().lessons(scope);
    if args.has("told") {
        lessons.sort_by_key(|l| std::cmp::Reverse(l.shown));
    }
    if lessons.is_empty() {
        return Ok(format!("{project} · no lesson in force\n"));
    }
    let now = Time::from_millis(env::now_ms());
    let mut out = format!("{project} · {} in force\n", count(lessons.len(), "lesson", "lessons"));
    for lesson in lessons {
        out.push_str(&text::lesson_block(lesson, &[], None, None, now));
    }
    Ok(out)
}

/// `nahuali retire LESSON "WHY"`
pub fn retire(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let [lesson, why] = words(
        &args,
        "retire takes a lesson and the reason, in quotes: nahuali retire ab12cd \"no longer true since 2.0\"",
    )?;
    let mut mind = open(&args)?;
    let lesson = mind.retire(sign_anywhere(&args)?, &lesson, &why)?;
    Ok(format!("lesson:{} · retired · {}\n", lesson.id, lesson.rule))
}

/// `nahuali note "TEXT" [--tag T]… [--about WORK]`
pub fn note(argv: &[String]) -> Result<String, Failure> {
    let mut args = parse(argv, &["tag", "about"], &[])?;
    let [said] = words(
        &args,
        "note takes one thing worth knowing, in quotes: nahuali note \"The audit is on the 20th\"",
    )?;
    let about = args.value("about").map(str::to_string).map(|w| placed(&mut args, &w)).transpose()?;
    let mut mind = open(&args)?;
    let whereabouts = settle(&mut args, &mind, about.as_deref())?;
    let new = NewNote { text: said, tags: args.values("tag"), about };
    let note = mind.note(sign(&args)?, new)?;
    Ok(format!("note:{} · kept in {}\n{whereabouts}", note.id, note.marks.project))
}

/// `nahuali forget NOTE "WHY"`
pub fn forget(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let [note, why] =
        words(&args, "forget takes a note and the reason, in quotes: nahuali forget ab12cd \"it moved\"")?;
    let mut mind = open(&args)?;
    let note = mind.forget(sign_anywhere(&args)?, &note, &why)?;
    Ok(format!("note:{} · forgotten · {}\n", note.id, note.text))
}

/// How alike a thing has to be to be offered for its meaning alone. Below
/// it, eight of nine things were about something else. `NAHUALI_NEAR` moves it.
pub fn line() -> f64 {
    std::env::var("NAHUALI_NEAR").ok().and_then(|v| v.parse().ok()).unwrap_or(0.65)
}

/// `nahuali recall "WHAT ABOUT"`: what is known about something, asked in a
/// few words or in a sentence. An empty answer is a correct one.
pub fn recall(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &["limit"], &["all", "json", "keys"])?;
    let [about] =
        words(&args, "recall takes what you want to know about, in quotes: nahuali recall \"audit date\"")?;
    let limit = match args.value("limit") {
        Some(n) => n.parse::<usize>().map_err(|_| usage("--limit takes a number"))?,
        None => 8,
    };
    let mind = open(&args)?;
    let project = here(&args, &mind)?;
    let scope = if args.has("all") { Scope::AllFrom(&project) } else { Scope::Project(&project) };
    let near = mind
        .journal()
        .near(&about, if args.has("all") { "all" } else { "project" }, &project, None, 200, Some(0.0))
        .map(|(near, _)| near)
        .unwrap_or_default();
    // What the database itself says is alike, before anything here looks at
    // it: for whoever wants to see that its own reach is right.
    if args.has("keys") {
        return Ok(near.iter().map(|(key, _)| format!("{key}\n")).collect());
    }
    let answers = mind.state().answers(scope, &about, &near, line());
    let (all, whole) = (answers.len(), answers.iter().filter(|a| a.every).count());
    let shown = &answers[..all.min(limit)];
    let (found, close) = shown.split_at(whole.min(shown.len()));

    crate::uses::count("found", found.len());
    crate::uses::count("near", close.len());
    let whose = if args.has("all") { "every project" } else { project.as_str() };
    if args.has("json") {
        let thing = |a: &Answer| {
            let t = &a.thing;
            json!({
                "key": t.key, "kind": t.kind, "title": t.title, "detail": t.detail, "alike": a.alike,
                "holds": a.holds, "share": (a.share * 100.0).round() / 100.0,
                "before": a.before.as_ref().map(|b| json!({ "at": b.at, "by": b.by, "what": b.what })),
                "marks": {
                    "who": t.marks.who, "sure": t.marks.sure, "at": t.marks.at,
                    "commit": t.marks.commit, "project": t.marks.project, "private": t.marks.private,
                },
            })
        };
        let list = |answers: &[Answer]| answers.iter().map(thing).collect::<Vec<_>>();
        let (found, near) = (list(found), list(close));
        return Ok(format!("{}\n", json!({ "about": about, "found": found, "of": all, "near": near })));
    }
    let now = Time::from_millis(env::now_ms());
    let elsewhere = if whole == 0 && !args.has("all") {
        elsewhere(mind.state(), &project, &about)
    } else {
        String::new()
    };
    if all == 0 {
        return Ok(format!("{whose} · nothing known about \"{about}\"\n{elsewhere}"));
    }
    let known = if all > shown.len() {
        format!("{} of {all} things · `--limit {}` shows more", shown.len(), all.min(50))
    } else {
        count(all, "thing", "things")
    };
    let mut out = match whole {
        0 => format!("{whose} · nothing holds every word of \"{about}\"; close to it: {known}\n"),
        _ => format!("{whose} · known about \"{about}\": {known}\n"),
    };
    for answer in found {
        out.push_str(&text::answer_block(answer, &about, args.has("all"), now));
    }
    if !close.is_empty() {
        out.push_str("\nCLOSE (some of the words, or other words; judge them)\n");
        for answer in close {
            out.push_str(&text::answer_block(answer, &about, args.has("all"), now));
        }
    }
    out.push_str(&elsewhere);
    Ok(out)
}

/// The projects that do hold every word of a question nothing here holds
/// whole: otherwise "nothing known" would be taken for nobody knowing.
fn elsewhere(state: &nahuali_core::State, project: &str, about: &str) -> String {
    let mut held: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
    for answer in state.answers(Scope::AllFrom(project), about, &[], line()) {
        if answer.every && answer.thing.marks.project != project {
            *held.entry(answer.thing.marks.project).or_default() += 1;
        }
    }
    let mut held: Vec<(String, usize)> = held.into_iter().collect();
    held.sort_by_key(|(name, n)| (std::cmp::Reverse(*n), name.clone()));
    let Some((first, _)) = held.first() else { return String::new() };
    let first = first.clone();
    let named: Vec<String> = held
        .iter()
        .take(ELSEWHERE)
        .map(|(name, n)| format!("{name} ({})", count(*n, "thing", "things")))
        .collect();
    let more = held.len().saturating_sub(ELSEWHERE);
    let more = if more == 0 { String::new() } else { format!(" and {}", count(more, "other", "others")) };
    format!(
        "\nELSEWHERE, holding every word: {}{more}\n  `--project {first}` or `--all` shows it\n",
        named.join(", ")
    )
}

/// How many other projects an answer names.
const ELSEWHERE: usize = 3;

/// `nahuali rename OLD [NEW]`: a project that changed its name keeps what
/// it knew.
pub fn rename(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let what = "rename takes the name a project had and the one it has now, or this project's if you leave it out: \
                nahuali rename atlas borealis";
    let mut sig = sign_anywhere(&args)?;
    let was = match args.words.as_slice() {
        [was] => was.clone(),
        [was, now] => {
            sig.project = now.clone();
            was.clone()
        }
        _ => return Err(usage(what)),
    };
    let mut mind = open(&args)?;
    let now = sig.project.clone();
    let works = |project: &str| -> Vec<String> {
        let all =
            mind.state().things().into_iter().filter(|t| t.kind == "work" && t.marks.project == project);
        all.map(|t| t.key.rsplit('/').next().unwrap_or_default().to_string()).collect()
    };
    let (before, after) = (works(mind.state().called(&was)), works(mind.state().called(&now)));
    let both: Vec<String> = before.into_iter().filter(|slug| after.contains(slug)).collect();
    mind.rename(sig, &was)?;
    if was == now {
        return Ok(format!("{now} · has its own name again, and what was said under it\n"));
    }
    let held = mind.state().things().iter().filter(|t| t.marks.project == now).count();
    let mut out = format!(
        "{now} · holds what `{was}` held: {} in all, and whatever is still said under that name\n  \
         to give it back: nahuali rename {was} {was}\n",
        count(held, "thing", "things")
    );
    if !both.is_empty() {
        out.push_str(&format!("  both had work of this name, and it is one card now: {}\n", both.join(", ")));
    }
    Ok(out)
}

pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

/// `nahuali show NAME`: one thing whole. A name is what the board calls it:
/// `importer`, `atlas/importer`, `ask:k3f9q2`, `lesson:…`, `note:…`.
pub fn show(argv: &[String]) -> Result<String, Failure> {
    let mut args = parse(argv, &[], &["json"])?;
    let [name] = words(&args, "show takes one name, as the board says it: nahuali show importer")?;
    let now = Time::from_millis(env::now_ms());
    let kinds = ["ask:", "decision:", "lesson:", "note:"];
    let mind = open(&args)?;
    let project = here(&args, &mind)?;
    // `atlas/ask:k3f9q2` is how the board of every project says it.
    let bare = name.split_once('/').map_or(name.as_str(), |(_, rest)| rest);
    // `answer k3f9q2` takes the name alone, and so does this, whole. A piece
    // of work called that comes first.
    let alone = |id: &str| {
        let state = mind.state();
        state.projects_with(id).is_empty()
            && (state.ask(id).is_some() || state.lesson(id).is_some() || state.note(id).is_some())
    };
    let named = kinds.iter().find_map(|kind| bare.strip_prefix(kind));
    if let Some(id) = named.or_else(|| Some(bare).filter(|id| alone(id))) {
        let mut things: Vec<Thing> = mind
            .state()
            .things()
            .into_iter()
            .filter(|t| kinds.iter().any(|k| t.key.strip_prefix(k).is_some_and(|i| i.starts_with(id))))
            .filter(|t| Scope::AllFrom(&project).reaches(&t.marks, t.everywhere))
            .collect();
        return match (things.pop(), things.is_empty()) {
            (Some(thing), true) => Ok(text::thing_block(&thing, true, None, now)),
            (Some(_), false) => Err(Failure::Refused(format!("more than one thing starts as `{bare}`"))),
            _ => gone(mind.state(), bare, &project, now)
                .ok_or_else(|| Failure::Refused(format!("nothing is called `{bare}`"))),
        };
    }
    let slug = placed(&mut args, &name)?;
    settle(&mut args, &mind, Some(&slug))?;
    let from = project;
    let project = here(&args, &mind)?;
    let state = mind.state();
    let work = state
        .work(&project, &slug)
        .filter(|w| Scope::AllFrom(&from).reaches(&w.marks, false))
        .ok_or_else(|| {
            let others = state.projects_with(&slug);
            Failure::Refused(match others.is_empty() {
                true => format!("there is no work called `{slug}` in {project}"),
                false => format!(
                    "there is no work called `{slug}` in {project}\n  it is in: {}",
                    others.iter().map(|p| format!("{p}/{slug}")).collect::<Vec<_>>().join(", ")
                ),
            })
        })?;
    Ok(text::whole(state, work, now))
}

/// A lesson that is no longer told, or a note no longer kept, with why.
fn gone(state: &nahuali_core::State, name: &str, project: &str, now: Time) -> Option<String> {
    let scope = Scope::AllFrom(project);
    if let Ok(lesson) = state.find_lesson(name)
        && let Some((why, marks)) = &lesson.retired
        && scope.reaches(&lesson.marks, lesson.everywhere)
    {
        let block = text::lesson_block(lesson, &[], None, None, now);
        return Some(format!("{block}  no longer told: {why} · {}\n", text::said(marks, now)));
    }
    let note = state.find_note(name).ok()?;
    let (why, marks) = note.forgotten.as_ref().filter(|_| scope.sees(&note.marks))?;
    Some(format!("  note:{}  {}\n  no longer kept: {why} · {}\n", note.id, note.text, text::said(marks, now)))
}

/// `nahuali failing [--json]`: what keeps going wrong on this project.
pub fn failing(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &["control"], &["json"])?;
    let [] = words(&args, "failing takes no words")?;
    if crate::heard::off() {
        return Err(Failure::Refused(
            "failures are not listened to here: NAHUALI_FAILURES is off".to_string(),
        ));
    }
    let mind = open(&args)?;
    let project = here(&args, &mind)?;
    let local = env::home(args.value("home")).map_err(Failure::Usage)?.join("local");
    let now = Time::from_millis(env::now_ms());
    if let Some(share) = args.value("control") {
        let one_in = match share {
            "off" => None,
            share => Some(share.parse::<u64>().ok().filter(|n| (2..=20).contains(n)).ok_or_else(|| {
                Failure::Usage(
                    "--control takes how many sessions there are for each one that is not told, from 2 to 20, \
                     or off: nahuali failing --control 5"
                        .to_string(),
                )
            })?),
        };
        crate::heard::set_control(&local, one_in, now)
            .map_err(|e| Failure::Refused(format!("it could not be kept: {e}")))?;
        return Ok(match one_in {
            Some(n) => format!(
                "from now on one session in {n}, drawn by its name, is not told when it starts what keeps failing. \
                 What the others run into is compared with it in `nahuali failing`. Lessons are told to all. \
                 To stop: nahuali failing --control off\n"
            ),
            None => "every session is told what keeps failing, and nothing is compared\n".to_string(),
        });
    }
    let known = crate::heard::known(&local, &project, None, now);
    let control = crate::heard::control(&local);
    let trials = control.map(|c| crate::heard::trials(&local, c, now)).unwrap_or_default();
    crate::uses::count("found", known.len());
    if args.has("json") {
        let known: Vec<_> = known
            .iter()
            .map(|k| {
                let lessons = mind.state().about_failure(Scope::Project(&project), &k.sign);
                json!({ "fails": k.sign, "agents": k.agents, "tools": k.tools, "told": k.told, "despite": k.despite,
                        "broken": k.is_broken(), "lessons": lessons.iter().map(|l| &l.id).collect::<Vec<_>>() })
            })
            .collect();
        let arm = |arm: &crate::heard::Arm| json!({ "sessions": arm.sessions, "ran_into": arm.ran_into });
        let trials = trials.iter().map(|t| {
            let (least, most) = t.saved();
            json!({ "tool": t.tool, "told": arm(&t.told), "not_told": arm(&t.not_told), "points_saved": [least, most] })
        });
        let control = control.map(|c| {
            json!({ "one_in": c.one_in, "since": c.since.to_string(), "tools": trials.collect::<Vec<_>>() })
        });
        return Ok(format!("{}\n", json!({ "project": project, "failing": known, "control": control })));
    }
    let trial = control.map(|c| compared(c, &trials)).unwrap_or_default();
    if known.is_empty() {
        return Ok(format!(
            "{project} · nothing has failed the same way for three agents in the last seven days\n{trial}"
        ));
    }
    let head = format!("{project} · what keeps going wrong, in the last seven days\n\n");
    Ok(head
        + &text::failing(mind.state(), Scope::Project(&project), &known, true)
        + "\n"
        + text::TEACH
        + "\n"
        + &trial)
}

/// Whether telling helps, as far as these numbers go and no further.
fn compared(control: crate::heard::Control, trials: &[crate::heard::Trial]) -> String {
    let arm = |arm: &crate::heard::Arm| {
        format!("{} of {} ({:.0}%)", arm.ran_into, arm.sessions, arm.share() * 100.0)
    };
    let mut out = format!(
        "\nDOES TELLING HELP?  on every project, since {}, one session in {} is not told\n  \
         sessions that ran into something known to keep failing when they started\n",
        &control.since.to_string()[..10],
        control.one_in
    );
    if trials.is_empty() {
        out.push_str("    none has started since where something keeps failing\n");
    }
    for trial in trials {
        let (least, most) = trial.saved();
        let so = if trial.told.sessions == 0 || trial.not_told.sessions == 0 {
            "it cannot be said yet: there is nobody to compare with".to_string()
        } else if least > 0.0 {
            format!("telling helps: between {least:.0} and {most:.0} points fewer ran into one")
        } else if most < 0.0 {
            format!("telling does harm: between {:.0} and {:.0} points more ran into one", -most, -least)
        } else {
            format!("it cannot be said yet: from {:.0} points more to {most:.0} fewer", -least)
        };
        out.push_str(&format!(
            "    {}  told {} · not told {}\n      {so}\n",
            trial.tool,
            arm(&trial.told),
            arm(&trial.not_told)
        ));
    }
    out
}
