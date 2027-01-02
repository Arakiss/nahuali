//! `nahuali`: the verbs for agents and the board for a person.
//!
//! Exit status: 0 when it did what was asked, 1 when the memory refused
//! (and says why), 2 when the command line made no sense.

mod args;
mod doctor;
mod dream;
mod env;
mod heard;
mod help;
mod hook;
mod keeper;
mod live;
mod mcp;
mod more;
mod node;
mod remote;
mod setup;
mod team;
mod text;
mod uses;

use std::io::IsTerminal;
use std::process::ExitCode;
use std::time::Instant;

use args::Args;
use nahuali_core::event::WorkSet;
use nahuali_core::{Actor, Mind, NewAsk, Scope, Signature, Status, Sure, Time};
use nahuali_tui::anim::Motion;
use nahuali_tui::theme::ColorMode;
use remote::Remote;

pub(crate) const HELP: &str = "\
nahuali: a working memory for a person and their agents

  nahuali                     the board (at a terminal), or status (anywhere else)
  nahuali status              where this project stands: open asks, the cards, what was decided
  nahuali update WORK …       overwrite a work's card; the first update starts the work
  nahuali ask \"QUESTION\" …    put a question to the person; it stays in sight until closed
  nahuali answer ASK \"TEXT\"   close an ask; it becomes a decision
  nahuali learn \"RULE\" …      record a lesson and the moment it applies
  nahuali check \"DOING\"       say what you are about to do; get the lessons that apply
  nahuali note \"TEXT\" …       keep something worth knowing
  nahuali recall \"ABOUT\"      what is known about something; may be nothing
  nahuali show NAME           one card, ask, lesson or note whole, as the board names it, and how it got there
  nahuali rename OLD [NEW]    a project changed its name: NEW, or this one, keeps what OLD held, and
                              nothing written changes (`rename OLD OLD` gives it back)
  nahuali where               where the memory lives, which project this is, who you are
  nahuali doctor              whether every part is right, and what to do about the ones that are not
  nahuali compact             write the memory again without what it no longer needs, and without the
                              commands that showings held before 0.2.0
  nahuali export              every event as one line of JSON, to read or keep without nahuali

status
  --all                       every project (nothing private to another project)
  --whole                     every card and question whole, however long that is
  --json                      one JSON object

update WORK
  --line \"TEXT\"               the card in one line: what is true now, best under 280 characters
                              (every text here takes 1000; a longer one is shown by its start)
  --status moving|not-started|done
  --blocked \"BY WHAT\"         stopped, and by what
  --done \"TEXT\"               something finished (repeatable; adds to the card)
  --next \"TEXT\"               what comes next (repeatable; replaces what the card said)
  --title \"TEXT\"  --goal \"TEXT\"
  --verified \"BY WHAT\"        how this was checked; without it the update is only claimed

ask \"QUESTION\"
  --blocks \"WHAT\"             what cannot go on until it is answered
  --recommends \"ANSWER\"       the answer you would give
  --work WORK                 the work that waits on it
  --to PERSON                 who is asked, when it is not the person you work for

answer ASK \"TEXT\"
  --from NAME                 NAME said it, and you pass it on; an agent says this or --own
  --own                       the answer is your own, not the person's
  --withdraw                  the ask no longer needs an answer; TEXT says why
  nahuali withdraw ASK \"WHY\"  the same, said shorter

learn \"RULE\"
  --moment \"WHEN\"             when it applies, in words: \"before spawning an agent in a worktree\"
                              (or only --when, and the moment is that command)
  --when \"WORDS\"              two or three words a command has at that moment, as it writes them and in
                              their order: \"worktree add\", \"i18n/es.json\" (repeatable)
  --fails \"WORDS\"             or what its error says, when the mistake shows only in how it fails:
                              \"already exists worktree\" (repeatable)
  --replaces LESSON           it corrects that one, or gathers several (repeatable): they are no longer
                              told, and moment, words and reach are theirs unless you say others.
                              Without \"RULE\" the rule stays: --replaces LESSON --when \"WORDS\"
  --everywhere                it applies to every project
  --stop                      serious enough to stop the command once, not only to be told
  nahuali lessons             every lesson in force here (--told: the one told most often first)
  nahuali failing             what keeps going wrong here these days, heard from the records
                              of Claude Code, Codex and Antigravity (--json). Kept on this machine only; NAHUALI_FAILURES=off stops it
  nahuali failing --control N  see whether telling helps: one session in N (2 to 20) is not told when it
                              starts, and what both run into is compared. --control off stops it
  nahuali retire LESSON \"WHY\" it stopped being true
  nahuali dream               what this memory finds in itself: lessons out of date, said twice or told too
                              widely, paths that are gone, failures nobody learned from, work left behind.
                              It changes nothing (--all: every project, --json, --fine NAME: right as it is)

note \"TEXT\"
  --tag WORD                  a word to find it by (repeatable)
  --about WORK                the work it is about
  nahuali forget NOTE \"WHY\"   it went stale or was wrong

recall \"ABOUT\"
  --all                       every project (nothing private to another project)
  --json  --limit N

other tools
  nahuali setup [--hooks]     tell Claude Code, Codex, Antigravity and Cursor about nahuali;
                              --hooks brings the memory to an agent by itself; --remove takes it
                              out; --dry-run only says
  nahuali setup --meaning     install the model that finds what is said in other words (220 MB, once,
                              runs on this machine; nothing leaves it)
  nahuali mcp                 the same verbs over the Model Context Protocol, on standard input
  nahuali usage               how nahuali was used here lately, and where it got in the way
                              (--since 24h|7d|30d|all, --json). Kept on this machine only;
                              NAHUALI_USAGE=off stops it
  nahuali usage --friction \"TEXT\"   say in one line what about nahuali got in your way

your own machines
  nahuali node                who this machine talks to, and how the last time went
  nahuali node listen [ADDR]  this machine answers your others (default 0.0.0.0:8746)
  nahuali node join HOST:PORT bring this memory together with that one (NAHUALI_KEY)
  nahuali node sync           now, instead of at the next half minute
  nahuali node forget         keep to this machine again
  nahuali serve --stay        keep answering with nobody using it: for a service

a team
  nahuali team                where this memory is kept, and who you are on it
  nahuali team init URL       make a SurrealDB server ready to hold a team's memory
  nahuali team add NAME URL   a person, and the passphrase they join with
  nahuali team join URL --name NAME    keep this memory on the team's server (NAHUALI_PASS)
  nahuali team leave          back to the memory on this machine

everywhere
  --project NAME              default: the repository, or this directory
  --as NAME                   which agent is speaking; default: the tool that runs it
  --from NAME                 you pass on what NAME told you
  --private                   not to be offered to work on another project
  --mine                      only the person you work for, and their agents, see it
  --home DIR                  where the memory lives; default: NAHUALI_HOME, or your data directory

The commit, the time and the project are recorded for you.
";

const EVERYWHERE: [&str; 4] = ["project", "as", "from", "home"];

enum Failure {
    /// The command line made no sense.
    Usage(String),
    /// The memory refused.
    Refused(String),
    /// Something is not right, and this says what, as its whole answer.
    Told(String),
}

impl From<nahuali_core::Error> for Failure {
    fn from(e: nahuali_core::Error) -> Self {
        Self::Refused(e.to_string())
    }
}

fn usage(text: impl Into<String>) -> Failure {
    Failure::Usage(text.into())
}

/// Say the answer. Whoever reads it may have read enough and left, as
/// `head` does: that is no failure.
fn say(text: &str) {
    let _ = std::io::Write::write_all(&mut std::io::stdout(), text.as_bytes());
}

fn main() -> ExitCode {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    let started = Instant::now();
    let result = run(&argv);
    let took = started.elapsed();
    let code = match &result {
        Ok(out) => {
            say(out);
            ExitCode::SUCCESS
        }
        Err(Failure::Usage(text)) => {
            eprintln!("nahuali: {text}\n         `nahuali help` lists what it takes");
            ExitCode::from(2)
        }
        Err(Failure::Refused(text)) => {
            eprintln!("nahuali: {text}");
            ExitCode::from(1)
        }
        Err(Failure::Told(text)) => {
            say(text);
            ExitCode::from(1)
        }
    };
    // After what was asked has been said: recording holds nobody up.
    let _ = std::io::Write::flush(&mut std::io::stdout());
    uses::after_command(&argv, &result, took);
    code
}

fn parse(argv: &[String], valued: &[&str], flags: &[&str]) -> Result<Args, Failure> {
    let valued: Vec<&str> = EVERYWHERE.iter().chain(valued).copied().collect();
    let flags: Vec<&str> = ["private", "mine"].iter().chain(flags).copied().collect();
    Args::parse(argv, &valued, &flags).map_err(Failure::Usage)
}

fn open(args: &Args) -> Result<Mind<Remote>, Failure> {
    let home = env::home(args.value("home")).map_err(Failure::Usage)?;
    let me = me_at(&home);
    Ok(Mind::open_as(Remote::at(home), Some(me))?.in_session(env::session()))
}

/// The person this installation works for: who it is on its team's server,
/// or else whoever owns this machine's memory.
pub(crate) fn me_at(home: &std::path::Path) -> String {
    team::Server::read(home).map_or_else(env::person, |server| server.name)
}

/// The project spoken of, by what it is called now.
pub(crate) fn here(args: &Args, mind: &Mind<Remote>) -> Result<String, Failure> {
    let project = env::project(args.value("project")).map_err(Failure::Usage)?;
    Ok(mind.state().called(&project).to_string())
}

fn me(args: &Args) -> String {
    env::home(args.value("home")).map_or_else(|_| env::person(), |home| me_at(&home))
}

fn sign(args: &Args) -> Result<Signature, Failure> {
    let project = env::project(args.value("project")).map_err(Failure::Usage)?;
    Ok(Signature {
        who: env::actor(args.value("as"), args.value("from")).map_err(Failure::Usage)?,
        at_ms: env::now_ms(),
        entropy: env::entropy(),
        commit: env::commit(&project),
        project,
        private: args.has("private"),
        sure: args.value("verified").map_or(Sure::Claimed, |by| Sure::Verified(by.to_string())),
        person: Some(me(args)),
        mine: args.has("mine"),
    })
}

fn words<const N: usize>(args: &Args, what: &str) -> Result<[String; N], Failure> {
    <[String; N]>::try_from(args.words.clone()).map_err(|_| usage(what))
}

pub(crate) fn run(argv: &[String]) -> Result<String, Failure> {
    if let Some(name) = help::asked(argv) {
        return match verb(name) {
            Some(_) => Ok(help::section(name)),
            None => Err(usage(help::not_a_verb(name))),
        };
    }
    let (command, rest) = match argv.first().map(String::as_str) {
        None => (if std::io::stdout().is_terminal() { "board" } else { "status" }, argv),
        Some(first) if first.starts_with("--") && !matches!(first, "--help" | "--version") => {
            (if std::io::stdout().is_terminal() { "board" } else { "status" }, argv)
        }
        Some(first) => (first, &argv[1..]),
    };
    match command {
        "help" | "--help" | "-h" => Ok(HELP.to_string()),
        "--version" | "-V" => Ok(format!("nahuali {}\n", env!("CARGO_PKG_VERSION"))),
        other => match verb(other) {
            Some(verb) => verb(rest),
            None => Err(usage(help::not_a_verb(other))),
        },
    }
}

type Verb = fn(&[String]) -> Result<String, Failure>;

/// What runs a verb, for every verb nahuali has.
fn verb(name: &str) -> Option<Verb> {
    Some(match name {
        "status" => status,
        "update" => update,
        "ask" => ask,
        "answer" => answer,
        "withdraw" => withdraw,
        "where" => place,
        "show" => more::show,
        "board" => board,
        "export" => export,
        "learn" => more::learn,
        "check" => more::check,
        "lessons" => more::lessons,
        "failing" => more::failing,
        "dream" => dream::run,
        "retire" => more::retire,
        "note" => more::note,
        "recall" => more::recall,
        "forget" => more::forget,
        "rename" => more::rename,
        "hook" => hook::hook,
        "mcp" => mcp::mcp,
        "setup" => setup::setup,
        "team" => team::team,
        "node" => node::node,
        "doctor" => doctor::doctor,
        "usage" => uses::report,
        "serve" => serve,
        "stop" => stop,
        "compact" => compact,
        _ => return None,
    })
}

fn status(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &["all", "json", "whole"])?;
    let [] = words(&args, "status takes no words")?;
    let mind = open(&args)?;
    let project = here(&args, &mind)?;
    let report = text::Report {
        state: mind.state(),
        scope: if args.has("all") { Scope::AllFrom(&project) } else { Scope::Project(&project) },
        project: &project,
        now: Time::from_millis(env::now_ms()),
        damaged: mind.damaged,
        newer: mind.newer,
        me: &me(&args),
    };
    Ok(match () {
        () if args.has("json") => format!("{}\n", report.json()),
        () if args.has("whole") => report.whole(),
        () => report.text(),
    })
}

fn update(argv: &[String]) -> Result<String, Failure> {
    let mut args =
        parse(argv, &["line", "status", "blocked", "done", "next", "title", "goal", "verified"], &[])?;
    let [work] =
        words(&args, "update takes the name of one piece of work: nahuali update importer --line \"…\"")?;
    let work = placed(&mut args, &work)?;
    let status = match (args.value("blocked"), args.value("status")) {
        (Some(_), Some("done")) => return Err(usage("it is --blocked or it is done, not both")),
        // What blocks it says more than any other word for where it stands.
        (Some(why), _) => Some(Status::Blocked(why.to_string())),
        (None, Some("moving" | "in-progress" | "active")) => Some(Status::Moving),
        (None, Some("not-started" | "todo")) => Some(Status::NotStarted),
        (None, Some("done" | "completed" | "complete" | "finished")) => Some(Status::Done),
        (None, Some("blocked")) => return Err(usage("say what blocks it: --blocked \"by what\"")),
        (None, Some(other)) => {
            return Err(usage(format!("`{other}` is not a status: moving, not-started or done")));
        }
        (None, None) => None,
    };
    let mut mind = open(&args)?;
    let whereabouts = settle(&mut args, &mind, Some(&work))?;
    let next = args.values("next");
    let set = WorkSet {
        work,
        title: args.value("title").map(str::to_string),
        goal: args.value("goal").map(str::to_string),
        status,
        line: args.value("line").map(str::to_string),
        done: args.values("done"),
        next: (!next.is_empty()).then_some(next),
    };
    let work = mind.update(sign(&args)?, set).map_err(|e| match e {
        nahuali_core::Error::TooLong { what: "the card's line", .. } => Failure::Refused(format!(
            "{e}\n  the line is what is true now; what was done goes in --done, what comes next in --next"
        )),
        e => e.into(),
    })?;
    let mut waiting = String::new();
    // Finished with its question open: this is who knows what became of it.
    if work.status == Status::Done {
        for ask in mind.state().asks_on(&work.marks.project, &work.slug) {
            waiting.push_str(&format!(
                "  ask:{0} still waits on the person for it: {1}\n    \
                 if they told you: nahuali answer {0} \"WHAT THEY SAID\" · \
                 if it no longer matters: nahuali answer {0} \"WHY\" --withdraw\n",
                ask.id, ask.question
            ));
        }
    }
    Ok(format!("{}\n{waiting}{whereabouts}", text::work_line(mind.state(), &work)))
}

/// The name of a piece of work, given alone or as the board shows it when it
/// shows every project: `atlas/importer` is `importer` with `--project atlas`.
fn placed(args: &mut Args, work: &str) -> Result<String, Failure> {
    let work = work.strip_prefix("work:").unwrap_or(work);
    let Some((project, name)) = work.split_once('/') else { return Ok(work.to_string()) };
    let given = args.value("project").map(nahuali_core::id::slugify);
    if given.is_some_and(|given| given != project) {
        return Err(usage(format!("`{work}` is in {project}, and --project says another")));
    }
    args.assume("project", project);
    Ok(name.to_string())
}

/// Outside a repository the project is only the name of the directory, and
/// what is said there would start one that nobody meant. When one project
/// alone holds the work that is spoken of, it is that one. Either way the
/// answer says it; nothing is said when there is nothing to doubt.
fn settle(args: &mut Args, mind: &Mind<Remote>, work: Option<&str>) -> Result<String, Failure> {
    let project = env::project(args.value("project")).map_err(Failure::Usage)?;
    if env::sure_of_project(args.value("project")) || mind.state().has_project(&project) {
        return Ok(String::new());
    }
    if let [only] = work.map(|w| mind.state().projects_with(w)).unwrap_or_default()[..] {
        args.assume("project", only);
        return Ok(format!("  in {only}, the project that holds it: this directory is in no repository\n"));
    }
    Ok(format!(
        "  this starts the project `{project}`, named after this directory, which is in no repository; \
         if it is about another: --project NAME\n"
    ))
}

fn ask(argv: &[String]) -> Result<String, Failure> {
    let mut args = parse(argv, &["blocks", "recommends", "work", "to"], &[])?;
    let [question] = words(&args, "ask takes one question, in quotes: nahuali ask \"Ship behind a flag?\"")?;
    let work = args.value("work").map(str::to_string).map(|w| placed(&mut args, &w)).transpose()?;
    let mut mind = open(&args)?;
    let whereabouts = settle(&mut args, &mind, work.as_deref())?;
    let new = NewAsk {
        question,
        blocks: args.value("blocks").map(str::to_string),
        recommends: args.value("recommends").map(str::to_string),
        work,
        to: args.value("to").map(str::to_string),
    };
    let sig = sign(&args)?;
    let project = sig.project.clone();
    let ask = match mind.ask(sig, new) {
        Err(nahuali_core::Error::NoSuchWork(work)) => return Err(no_such_work(&mind, &project, &work)),
        asked => asked?,
    };
    Ok(format!(
        "ask:{} · open in {} · it stays on the person's board; `nahuali status` shows the answer when there is one\n{whereabouts}",
        ask.id, ask.marks.project
    ))
}

/// A question tied to a piece of work that is not there: the works that
/// are, and how to start the one that was meant.
fn no_such_work(mind: &Mind<Remote>, project: &str, work: &str) -> Failure {
    let now = nahuali_core::Time::from_millis(env::now_ms());
    let state = mind.state();
    let works = state.works(nahuali_core::Scope::Project(project), now);
    let open: Vec<&str> = works
        .iter()
        .filter(|w| w.status != nahuali_core::Status::Done)
        .map(|w| w.slug.as_str())
        .take(8)
        .collect();
    let here = if open.is_empty() {
        format!("{project} has no work in motion")
    } else {
        format!("its works in motion: {}", open.join(", "))
    };
    Failure::Refused(format!(
        "there is no work called `{work}` in this project\n  {here}\n  \
         to start it: nahuali update {work} --line \"…\", then ask again"
    ))
}

fn answer(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &["withdraw", "own"])?;
    let [ask, said] = words(
        &args,
        "answer takes an ask and the answer, in quotes: nahuali answer k3f9q2 \"Behind a flag\"",
    )?;
    let mut mind = open(&args)?;
    // The ask says which project it belongs to; the directory need not.
    let sig = sign_anywhere(&args)?;
    if args.has("withdraw") {
        let ask = mind.withdraw(sig, &ask, &said)?;
        Ok(format!("ask:{} · withdrawn · {}\n", ask.id, ask.question))
    } else {
        if let (Actor::Agent(agent), false, Ok(asked)) =
            (&sig.who, args.has("own"), mind.state().find_ask(&ask))
            && asked.closed.is_none()
            && asked.to.as_ref() != Some(agent)
        {
            return Err(whose(&asked.id, asked.to.clone().unwrap_or_else(|| me(&args)), &said));
        }
        let ask = mind.answer(sig, &ask, &said)?;
        Ok(format!(
            "ask:{} · answered, and kept as a decision in {} · {}\n",
            ask.id, ask.marks.project, ask.question
        ))
    }
}

/// An agent closes a question that was not put to it, and does not say whose
/// the answer is. In a month of real work 83 of 100 such answers were what the
/// person had said, and were kept as decided by the agent.
fn whose(ask: &str, person: String, said: &str) -> Failure {
    let said = said.replace(['\\', '"', '$', '`'], "").split_whitespace().collect::<Vec<_>>().join(" ");
    // A long one is not worth reading twice to run it once.
    let said = if said.chars().count() > 160 { "THE SAME WORDS".to_string() } else { said };
    Failure::Refused(format!(
        "whose answer is it? Nothing was kept\n  \
         {person} said it to you:  nahuali answer {ask} \"{said}\" --from {person}\n  \
         you decided it:  nahuali answer {ask} \"{said}\" --own"
    ))
}

/// `nahuali withdraw ASK "WHY"`: what `answer ASK "WHY" --withdraw` does.
fn withdraw(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let [_, _] = words(
        &args,
        "withdraw takes an ask and the reason, in quotes: nahuali withdraw k3f9q2 \"the cover was dropped\"",
    )?;
    // First, so that nothing after a `--` hides it.
    let line: Vec<String> = std::iter::once("--withdraw".to_string()).chain(argv.iter().cloned()).collect();
    answer(&line)
}

/// A signature for what does not depend on where it is said from.
fn sign_anywhere(args: &Args) -> Result<Signature, Failure> {
    let project = env::project(args.value("project")).unwrap_or_else(|_| "anywhere".to_string());
    Ok(Signature {
        who: env::actor(args.value("as"), args.value("from")).map_err(Failure::Usage)?,
        at_ms: env::now_ms(),
        entropy: env::entropy(),
        project,
        commit: None,
        private: args.has("private"),
        sure: Sure::Claimed,
        person: Some(me(args)),
        mine: args.has("mine"),
    })
}

fn place(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let home = env::home(args.value("home")).map_err(Failure::Usage)?;
    let project = env::project(args.value("project")).map_err(Failure::Usage)?;
    let who = env::actor(args.value("as"), args.value("from")).map_err(Failure::Usage)?;
    let kind = if who.is_person() { "the person" } else { "an agent" };
    let commit = env::commit(&project).unwrap_or_else(|| "none".to_string());
    let meaning = match nahuali_embed::spec(nahuali_embed::DEFAULT_MODEL) {
        Ok(spec) if nahuali_embed::installed(&home.join("models"), spec) => format!("on ({})", spec.id),
        _ => "off: words only. `nahuali setup --meaning` installs the model".to_string(),
    };
    Ok(format!(
        "memory   {}\nproject  {project}\nyou      {} ({kind})\ncommit   {commit}\nmeaning  {meaning}\n",
        home.display(),
        who.line()
    ))
}

fn board(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &["motion", "fps"], &["halfblocks", "256", "truecolor"])?;
    let [] = words(&args, "the board takes no words")?;
    let mut options = nahuali_tui::Options { force_halfblocks: args.has("halfblocks"), ..Default::default() };
    if args.has("256") {
        options.color = ColorMode::Ansi256;
    }
    if args.has("truecolor") {
        options.color = ColorMode::TrueColor;
    }
    if let Some(motion) = args.value("motion") {
        options.motion =
            Motion::parse(motion).ok_or_else(|| usage("--motion takes full, reduced or none"))?;
    }
    if let Some(fps) = args.value("fps") {
        options.fps = fps.parse().map_err(|_| usage("--fps takes a number"))?;
    }
    let mind = open(&args)?;
    let journal = mind.journal().clone();
    let src = live::Live::new(mind, me(&args)).finding(Box::new(move |about| {
        journal.near(about, "everything", "", None, 200, Some(0.0)).map(|(near, _)| near).unwrap_or_default()
    }));
    nahuali_tui::run(&src, options)
        .map_err(|e| Failure::Refused(format!("the terminal could not be drawn: {e}")))?;
    Ok(String::new())
}

/// Every event, as the lines a person can read and another memory can take in.
fn export(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let [] = words(&args, "export takes no words")?;
    let mind = open(&args)?;
    Ok(mind.events().iter().map(|e| e.line() + "\n").collect())
}

/// Be the keeper of a memory. Commands start one when they need it.
fn serve(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &["stay"])?;
    let home = env::home(args.value("home")).map_err(Failure::Usage)?;
    keeper::serve(&home, args.has("stay")).map_err(Failure::Refused)?;
    Ok(String::new())
}

/// Everything in a directory, in megabytes.
pub(crate) fn megabytes(dir: &std::path::Path) -> u64 {
    fn bytes(dir: &std::path::Path) -> u64 {
        let entries = std::fs::read_dir(dir).into_iter().flatten().flatten();
        entries
            .map(|e| match e.metadata() {
                Ok(m) if m.is_dir() => bytes(&e.path()),
                Ok(m) => m.len(),
                Err(_) => 0,
            })
            .sum()
    }
    bytes(dir) / 1_000_000
}

/// Write the memory again without what it no longer needs.
fn compact(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let [] = words(&args, "compact takes no words")?;
    let home = env::home(args.value("home")).map_err(Failure::Usage)?;
    if !Remote::at(&home).exists() {
        return Ok("nothing written yet\n".to_string());
    }
    if team::Server::read(&home).is_some() {
        return Err(Failure::Usage(
            "this memory is on the team's server: what is here is only its index".to_string(),
        ));
    }
    let db = home.join("db");
    let before = megabytes(&db);
    let done = keeper::compact(&home)
        .map_err(|why| Failure::Refused(format!("the memory was not compacted: {why}")))?;
    let commands = match done.commands {
        0 => String::new(),
        n => format!(" · {n} no longer hold the start of a command"),
    };
    Ok(format!(
        "{} events, every one checked{commands} · from {before} MB to {} MB\n",
        done.events,
        megabytes(&db)
    ))
}

/// Tell the keeper of a memory to leave. The next command starts another.
fn stop(argv: &[String]) -> Result<String, Failure> {
    let args = parse(argv, &[], &[])?;
    let home = env::home(args.value("home")).map_err(Failure::Usage)?;
    Ok(if Remote::at(home).stop() {
        "the keeper left\n".to_string()
    } else {
        "there was no keeper\n".to_string()
    })
}
