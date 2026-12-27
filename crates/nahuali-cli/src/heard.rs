//! What goes wrong again and again, learned without anyone writing it down.
//!
//! Before each command the hook reads what the tool added to its own record
//! of the session since the last time, and keeps of every call that failed
//! one line: what the error says, without the names, paths, numbers and
//! quotes of that one time ([`fails::sign`]). The record is read and not a
//! hook on failures because a command refused by another hook, or by the
//! tool itself, fails without calling one, and those are half of them.
//!
//! What failed the same way for three agents on this project, or on three
//! projects, is known here. It is said to an agent when it starts, and once
//! to one it has just happened to.
//!
//! A failure that is already known is heard as well in what a command
//! printed that ended well: with others after it, `one; two` ends as `two`
//! does. Without it, telling an agent looked like it had helped each time.
//!
//! It stays in this machine's own folder of the memory
//! (`<home>/local/failures/`), readable by its user only, for thirty days.
//! `NAHUALI_FAILURES=off` stops it. Whatever goes wrong here is dropped: it
//! never holds up a command.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use nahuali_core::{Time, fails};
use serde_json::{Value, json};

const DAY: u64 = 86_400;
/// How far back a failure still says something of today.
const LATELY: u64 = 7 * DAY;
/// How long a line of it is kept.
const KEPT: u64 = 30 * DAY;
/// How many agents, or projects, make a failure one that is known.
const OFTEN: usize = 3;
/// How much of a session met for the first time is read, from its end.
const FIRST: u64 = 512 * 1024;
/// How many are said at the start of a session. Replayed over 28 days of
/// work, five said a quarter of all failures before they happened; eight,
/// little more.
pub const SAID: usize = 5;
/// How many have to be told of a failure before it is said that telling them
/// does not avoid it.
const TRIED: usize = 20;
/// The tools whose record can be read.
const CLAUDE: &str = "claude-code";
const CODEX: &str = "codex";
pub const ANTIGRAVITY: &str = "antigravity";
/// How a lesson told before a command begins.
pub const LEARNED: &str = "nahuali · learned before";

/// Who is acting: a session, and within it which agent.
#[derive(Clone, Debug)]
pub struct Agent {
    tool: &'static str,
    name: String,
    record: PathBuf,
}

impl Agent {
    /// What a lesson told to it is written under. An agent within a session
    /// has not read what the main one was told.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// From what the tool says of itself: its session, its record, and the
    /// agent within it when it is not the main one.
    pub fn of(input: &Value, tool: Option<&str>) -> Option<Self> {
        if tool == Some(ANTIGRAVITY) {
            let name = input["conversationId"].as_str().filter(|s| is_name(s))?;
            let record = PathBuf::from(input["transcriptPath"].as_str().filter(|p| !p.is_empty())?);
            return Some(Self { tool: ANTIGRAVITY, name: name.to_string(), record });
        }
        let session = input["session_id"].as_str().filter(|s| is_name(s))?;
        let main = Path::new(input["transcript_path"].as_str()?);
        if tool == Some(CODEX) {
            // Every agent of Codex has a record of its own, that ends in its
            // name: `rollout-2026-12-20T11-19-40-<name>.jsonl`.
            let stem = main.file_stem()?.to_str()?;
            let name = stem.get(stem.len().checked_sub(36)?..).filter(|n| is_name(n))?;
            return Some(Self { tool: CODEX, name: name.to_string(), record: main.to_path_buf() });
        }
        let tool = CLAUDE;
        let Some(agent) = input["agent_id"].as_str().filter(|a| is_name(a)) else {
            return Some(Self { tool, name: session.to_string(), record: main.to_path_buf() });
        };
        // An agent within a session has a record of its own, beside it.
        let record = main.with_extension("").join("subagents").join(format!("agent-{agent}.jsonl"));
        Some(Self { tool, name: format!("{session}.{agent}"), record })
    }
}

/// Something that never becomes a path of its own.
fn is_name(text: &str) -> bool {
    !text.is_empty() && text.len() <= 80 && text.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A failure that keeps happening.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    /// What the error says.
    pub sign: String,
    /// How many agents ran into it.
    pub agents: usize,
    /// Of which tools.
    pub tools: BTreeSet<String>,
    /// How many agents were told of it when they started, and how many of
    /// those ran into it all the same.
    pub told: usize,
    pub despite: usize,
}

impl Known {
    /// Whether knowing of it does not avoid it: three in four of those told
    /// ran into it all the same. It is no mistake of theirs. Something is
    /// broken, and it is for the person to mend.
    pub fn is_broken(&self) -> bool {
        self.told >= TRIED && self.despite * 4 >= self.told * 3
    }
}

/// Whether this is stopped, by `NAHUALI_FAILURES=off`.
pub fn off() -> bool {
    std::env::var("NAHUALI_FAILURES").is_ok_and(|v| v.eq_ignore_ascii_case("off"))
}

fn kept_in(local: &Path) -> PathBuf {
    local.join("failures")
}

/// Everything here is one person's: nobody else on the machine reads it.
fn private_dir(dir: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

fn private_file(path: &Path, append: bool) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new().create(true).write(true).append(append).truncate(!append).mode(0o600).open(path)
}

/// Where an agent's record was read up to, and what it was already told.
#[derive(Default)]
struct Mark {
    upto: Option<u64>,
    told: BTreeSet<String>,
    /// The known failures seen in what ended well, by their marks.
    within: BTreeSet<String>,
}

fn mark_of(local: &Path, agent: &Agent) -> PathBuf {
    kept_in(local).join("read").join(&agent.name)
}

fn read_mark(path: &Path) -> Mark {
    let Some(held) = fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
    else {
        return Mark::default();
    };
    let all = |of: &str| {
        held[of].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(str::to_string)).collect()
    };
    Mark { upto: held["upto"].as_u64(), told: all("told"), within: all("within") }
}

fn write_mark(path: &Path, mark: &Mark, record: &Path) -> std::io::Result<()> {
    private_dir(path.parent().unwrap_or(path))?;
    let held = json!({ "upto": mark.upto, "told": mark.told, "within": mark.within, "record": record });
    private_file(path, false)?.write_all(held.to_string().as_bytes())
}

/// What failed since the last time, kept. Given back is what this agent was
/// not told of before, the newest first.
pub fn listen(local: &Path, agent: &Agent, project: &str, now: Time) -> Vec<Failed> {
    if off() { Vec::new() } else { heard(local, agent, project, now).unwrap_or_default() }
}

fn heard(local: &Path, agent: &Agent, project: &str, now: Time) -> Option<Vec<Failed>> {
    let place = mark_of(local, agent);
    let mut mark = read_mark(&place);
    let (text, upto) = since(&agent.record, mark.upto)?;
    mark.upto = Some(upto);
    let errors = match agent.tool {
        CODEX => failures_of_codex(&text),
        ANTIGRAVITY => failures_of_antigravity(&text),
        _ => failures(&text),
    };
    let signs: Vec<(String, String)> =
        errors.into_iter().filter_map(|e| Some((fails::sign(&e)?, e))).collect();
    let mut new = Vec::new();
    if !signs.is_empty() {
        // Those before this one: an agent is not told that it is often itself.
        let before = known(local, project, Some(agent.tool), now);
        keep(local, agent, project, now, signs.iter().map(|(sign, _)| sign)).ok()?;
        for (sign, error) in signs.into_iter().rev() {
            if mark.told.insert(sign.clone()) {
                let agents = before.iter().find(|k| k.sign == sign).map_or(0, |k| k.agents);
                new.push(Failed { sign, error, agents });
            }
        }
    }
    let printed = ended_well(agent.tool, &text);
    if !printed.is_empty() {
        let within: Vec<String> = known(local, project, Some(agent.tool), now)
            .into_iter()
            .map(|k| k.sign)
            .filter(|sign| {
                !mark.within.contains(&self::mark(sign)) && printed.iter().any(|p| fails::is_in(sign, p))
            })
            .collect();
        keep(local, agent, project, now, within.iter()).ok()?;
        mark.within.extend(within.iter().map(|sign| self::mark(sign)));
    }
    write_mark(&place, &mark, &agent.record).ok()?;
    Some(new)
}

/// What each command that ended well printed.
fn ended_well(tool: &str, text: &str) -> Vec<String> {
    let may = |l: &&str| match tool {
        CLAUDE => l.contains("\"tool_result\"") && !l.contains("\"is_error\":true"),
        _ => l.contains("\"exit_code\":0"),
    };
    let mut printed = Vec::new();
    for line in text.lines().filter(may) {
        let Ok(line) = serde_json::from_str::<Value>(line) else { continue };
        match tool {
            CODEX => {
                let item = &line["payload"]["item"];
                if item["type"] == "CommandExecution" {
                    printed.extend(item["aggregated_output"].as_str().map(str::to_string));
                }
            }
            ANTIGRAVITY if line["source"] == "MODEL" => {
                let content = line["content"].as_str().unwrap_or_default();
                printed.extend(content.split_once("Command output:").map(|(_, said)| said.to_string()));
            }
            // Only a command gives back what it wrote apart, as `stdout`: a
            // file that was read may hold any error, and none is of now.
            CLAUDE if line["type"] == "user" && line["toolUseResult"]["stdout"].is_string() => {
                let parts = line["message"]["content"].as_array().into_iter().flatten();
                printed.extend(parts.filter(|p| p["type"] == "tool_result").filter_map(said_by));
            }
            _ => {}
        }
    }
    printed
}

/// A failure that has just happened.
pub struct Failed {
    pub sign: String,
    /// All it said. It is looked at and never kept.
    pub error: String,
    /// How many other agents it is known to have happened to; 0 when it is
    /// not one that keeps happening.
    pub agents: usize,
}

/// What a record says after `upto`, up to its last whole line.
fn since(record: &Path, upto: Option<u64>) -> Option<(String, u64)> {
    let long = record.metadata().ok()?.len();
    // A record that got shorter is another one.
    since_byte(record, upto.filter(|at| *at <= long).unwrap_or_else(|| long.saturating_sub(FIRST)))
}

fn since_byte(record: &Path, from: u64) -> Option<(String, u64)> {
    let mut file = File::open(record).ok()?;
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let whole = bytes.iter().rposition(|b| *b == b'\n').map_or(0, |at| at + 1);
    bytes.truncate(whole);
    Some((String::from_utf8_lossy(&bytes).into_owned(), from + whole as u64))
}

/// What each call that failed gave back, in the order it did.
fn failures(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut errors = Vec::new();
    // Most lines are long and say nothing of a failure: they are not parsed.
    for line in text.lines().filter(|l| l.contains("\"is_error\":true")) {
        let Ok(line) = serde_json::from_str::<Value>(line) else { continue };
        // The same result can stand in the record again, as part of a request.
        if line["type"] != "user" {
            continue;
        }
        for part in line["message"]["content"].as_array().into_iter().flatten() {
            if part["type"] != "tool_result" || part["is_error"] != true {
                continue;
            }
            if !seen.insert(part["tool_use_id"].as_str().unwrap_or_default().to_string()) {
                continue;
            }
            let Some(said) = said_by(part) else { continue };
            // The person said no: that is an answer, not a mistake. And a
            // lesson that stopped a command has been read already.
            if !said.starts_with("The user doesn't want") && !said.contains(LEARNED) {
                errors.push(said);
            }
        }
    }
    errors
}

/// The words of a result, in either of the shapes it is written in.
fn said_by(result: &Value) -> Option<String> {
    match &result["content"] {
        Value::String(said) => Some(said.clone()),
        Value::Array(parts) => {
            Some(parts.iter().filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n"))
        }
        _ => None,
    }
}

/// The same, in the record of Codex: a command with its exit code, or a call
/// that never became a command, refused by a hook or by Codex itself.
fn failures_of_codex(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    for line in text.lines().filter(|l| l.contains("\"exit_code\":") || l.contains("Script failed")) {
        let Ok(line) = serde_json::from_str::<Value>(line) else { continue };
        let payload = &line["payload"];
        let said = match payload["type"].as_str() {
            Some("item_completed") => {
                let item = &payload["item"];
                if item["type"] != "CommandExecution"
                    || item["exit_code"].as_i64().is_none_or(|code| code == 0)
                {
                    continue;
                }
                item["aggregated_output"].as_str().unwrap_or_default().to_string()
            }
            Some("custom_tool_call_output" | "function_call_output") => {
                let parts = payload["output"].as_array().into_iter().flatten();
                let said = parts.filter_map(|p| p["text"].as_str()).collect::<Vec<_>>().join("\n");
                let Some((_, error)) = said.split_once("Script error:") else { continue };
                if !said.starts_with("Script failed") {
                    continue;
                }
                unwrapped(error.trim())
            }
            _ => continue,
        };
        if !said.contains(LEARNED) {
            errors.push(said);
        }
    }
    errors
}

/// The same, in the record of Antigravity: a step that ended in an error, or
/// a command with its exit code. Under a few lines of its own is what it said.
fn failures_of_antigravity(text: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let may = |l: &&str| ["\"exit_code\":", "\"ERROR\"", "\"INVALID\""].iter().any(|w| l.contains(w));
    for line in text.lines().filter(may) {
        let Ok(line) = serde_json::from_str::<Value>(line) else { continue };
        if line["source"] != "MODEL" || line["type"] == "PLANNER_RESPONSE" {
            continue;
        }
        let broke = matches!(line["status"].as_str(), Some("ERROR" | "INVALID"));
        if !broke && line["exit_code"].as_i64().is_none_or(|code| code == 0) {
            continue;
        }
        let content = line["content"].as_str().unwrap_or_default();
        let printed = content.split_once("Command output:").map(|(_, printed)| printed.trim());
        let said = line["error"].as_str().or(printed).unwrap_or_default();
        if !said.is_empty() && !said.contains(LEARNED) {
            errors.push(said.to_string());
        }
    }
    errors
}

/// `exec_command failed: CreateProcess { message: "Unsupported(\"why\")" }`: why.
fn unwrapped(error: &str) -> String {
    let Some((what, message)) = error.split_once("{ message: \"") else { return error.to_string() };
    let what = what.split(':').next().unwrap_or(what);
    let why = message.split_once("(\\\"").map_or(message, |(_, why)| why);
    let why = why.replace("\\\\n", "\n").replace("\\n", "\n");
    format!("{what}: {}", why.lines().next().unwrap_or_default().trim_end_matches(['"', '\\', ')', '}', ' ']))
}

/// What stands for a failure where only which one it is matters.
fn mark(sign: &str) -> String {
    let hash =
        sign.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    format!("{hash:016x}")
}

/// Some sessions are not told of what keeps failing, so that what they run
/// into can be compared with what the others do. Off until someone asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control {
    /// One session in this many is not told.
    pub one_in: u64,
    pub since: Time,
}

fn control_in(local: &Path) -> PathBuf {
    local.join("control.json")
}

pub fn control(local: &Path) -> Option<Control> {
    let held: Value = serde_json::from_str(&fs::read_to_string(control_in(local)).ok()?).ok()?;
    let one_in = held["one_in"].as_u64().filter(|n| *n >= 2)?;
    Some(Control { one_in, since: Time(held["since"].as_u64()?) })
}

/// Begin to compare, or stop. What was counted under another share is not
/// mixed with this one.
pub fn set_control(local: &Path, one_in: Option<u64>, now: Time) -> std::io::Result<()> {
    let Some(one_in) = one_in else {
        return match fs::remove_file(control_in(local)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    private_dir(local)?;
    private_file(&control_in(local), false)?
        .write_all(json!({ "one_in": one_in, "since": now.0 }).to_string().as_bytes())
}

impl Control {
    /// Whether this agent is one of those that are not told. All the agents of
    /// a session go together, for they tell each other.
    pub fn spares(&self, agent: &Agent) -> bool {
        let session = agent.name.split('.').next().unwrap_or(&agent.name);
        let drawn = format!("{}{session}", self.since.0)
            .bytes()
            .fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
        // The low bits of this hash follow the last letters too closely.
        (drawn ^ (drawn >> 32)).is_multiple_of(self.one_in)
    }
}

/// Sessions, and how many of them ran into something that was known to keep
/// failing when they started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Arm {
    pub sessions: usize,
    pub ran_into: usize,
}

impl Arm {
    pub fn share(&self) -> f64 {
        if self.sessions == 0 { 0.0 } else { self.ran_into as f64 / self.sessions as f64 }
    }
}

/// What came of telling some and not others, among those of one tool: how
/// one fails says nothing of another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Trial {
    pub tool: String,
    pub told: Arm,
    pub not_told: Arm,
}

impl Trial {
    /// How many points fewer of those told ran into it, from the least to the
    /// most that these numbers allow (95%, by Newcombe's method).
    pub fn saved(&self) -> (f64, f64) {
        let range = |arm: &Arm| {
            let (n, p, z) = (arm.sessions.max(1) as f64, arm.share(), 1.96_f64);
            let middle = p + z * z / (2.0 * n);
            let wide = z * (p * (1.0 - p) / n + z * z / (4.0 * n * n)).sqrt();
            let whole = 1.0 + z * z / n;
            ((middle - wide) / whole, (middle + wide) / whole)
        };
        let (a, b) = (self.not_told.share(), self.told.share());
        let ((a_low, a_high), (b_low, b_high)) = (range(&self.not_told), range(&self.told));
        let least = (a - b) - ((a - a_low).powi(2) + (b_high - b).powi(2)).sqrt();
        let most = (a - b) + ((a_high - a).powi(2) + (b - b_low).powi(2)).sqrt();
        (least * 100.0, most * 100.0)
    }
}

/// What is known so far of whether telling helps, on every project, by tool.
pub fn trials(local: &Path, control: Control, now: Time) -> Vec<Trial> {
    let since = control.since.0.max(now.0.saturating_sub(KEPT));
    // By tool and session: whether it was told, and of each since when.
    type Began = BTreeMap<(String, String), (bool, BTreeMap<String, u64>)>;
    let mut began = Began::new();
    let mut failed: Vec<((String, String), String, u64)> = Vec::new();
    let files: BTreeSet<PathBuf> = [Time(since), now].into_iter().map(|at| file_of(local, at)).collect();
    for text in files.iter().filter_map(|f| fs::read_to_string(f).ok()) {
        for line in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
            let (Some(at), Some(agent)) = (line["at"].as_u64(), line["agent"].as_str()) else { continue };
            if at < since || at > now.0 {
                continue;
            }
            let tool = line["tool"].as_str().unwrap_or(CLAUDE).to_string();
            let who = (tool, agent.split('.').next().unwrap_or(agent).to_string());
            for (key, told) in [("told", true), ("not_told", false)] {
                for mark in line[key].as_array().into_iter().flatten().filter_map(Value::as_str) {
                    let one = began.entry(who.clone()).or_insert_with(|| (told, BTreeMap::new()));
                    one.1.entry(mark.to_string()).or_insert(at);
                }
            }
            if let Some(sign) = line["sign"].as_str() {
                failed.push((who, mark(sign), at));
            }
        }
    }
    let due = |who: &(String, String), mark: &String| began.get(who).and_then(|(_, marks)| marks.get(mark));
    let hit: BTreeSet<&(String, String)> = failed
        .iter()
        .filter(|(who, mark, at)| due(who, mark).is_some_and(|since| at >= since))
        .map(|(who, ..)| who)
        .collect();
    let mut trials: BTreeMap<&str, Trial> = BTreeMap::new();
    for (who, (told, _)) in &began {
        let trial = trials.entry(&who.0).or_insert_with(|| Trial {
            tool: who.0.clone(),
            told: Arm::default(),
            not_told: Arm::default(),
        });
        let arm = if *told { &mut trial.told } else { &mut trial.not_told };
        arm.sessions += 1;
        arm.ran_into += usize::from(hit.contains(who));
    }
    trials.into_values().collect()
}

/// Keep that an agent was told of these when it started, or that it was one
/// of those that are not. Without it nobody could say whether telling helps.
pub fn told(local: &Path, agent: &Agent, project: &str, now: Time, known: &[Known], said: bool) {
    let marks: Vec<String> = known.iter().map(|k| mark(&k.sign)).collect();
    let key = if said { "told" } else { "not_told" };
    let line =
        json!({ "at": now.0, "tool": agent.tool, "agent": agent.name, "project": project, key: marks });
    let _ = private_dir(&kept_in(local))
        .and_then(|()| private_file(&file_of(local, now), true)?.write_all(format!("{line}\n").as_bytes()));
}

/// The file of the thirty days a moment is in.
fn file_of(local: &Path, at: Time) -> PathBuf {
    kept_in(local).join(format!("{}.jsonl", at.0 / KEPT))
}

fn keep<'a>(
    local: &Path,
    agent: &Agent,
    project: &str,
    now: Time,
    signs: impl Iterator<Item = &'a String>,
) -> std::io::Result<()> {
    let lines: String = signs
        .map(|sign| {
            json!({ "at": now.0, "tool": agent.tool, "agent": agent.name, "project": project, "sign": sign })
                .to_string()
                + "\n"
        })
        .collect();
    if lines.is_empty() {
        return Ok(());
    }
    private_dir(&kept_in(local))?;
    private_file(&file_of(local, now), true)?.write_all(lines.as_bytes())
}

/// What keeps going wrong, for whoever works on this project with this tool:
/// what stopped the most agents in the last days first. How one tool fails
/// says little to an agent of another.
pub fn known(local: &Path, project: &str, tool: Option<&str>, now: Time) -> Vec<Known> {
    #[derive(Default)]
    struct Seen {
        agents: BTreeSet<String>,
        here: BTreeSet<String>,
        projects: BTreeSet<String>,
        tools: BTreeSet<String>,
        /// When each agent last ran into it.
        last: BTreeMap<String, u64>,
    }
    if off() {
        return Vec::new();
    }
    let mut seen: BTreeMap<String, Seen> = BTreeMap::new();
    // Which agents were told of each when they started, and when first.
    let mut told: BTreeMap<String, BTreeMap<String, u64>> = BTreeMap::new();
    let since = now.0.saturating_sub(LATELY);
    let files: BTreeSet<PathBuf> = [Time(since), now].into_iter().map(|at| file_of(local, at)).collect();
    for text in files.iter().filter_map(|f| fs::read_to_string(f).ok()) {
        for line in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
            let (Some(at), Some(agent), Some(of)) =
                (line["at"].as_u64(), line["agent"].as_str(), line["project"].as_str())
            else {
                continue;
            };
            // Before 0.6.0 there was one.
            let by = line["tool"].as_str().unwrap_or(CLAUDE);
            if at < since || at > now.0 || tool.is_some_and(|tool| tool != by) {
                continue;
            }
            for mark in line["told"].as_array().into_iter().flatten().filter_map(Value::as_str) {
                told.entry(mark.to_string()).or_default().entry(agent.to_string()).or_insert(at);
            }
            let Some(sign) = line["sign"].as_str() else { continue };
            let one = seen.entry(sign.to_string()).or_default();
            one.agents.insert(agent.to_string());
            one.tools.insert(by.to_string());
            one.last.insert(agent.to_string(), at);
            one.projects.insert(of.to_string());
            if of == project {
                one.here.insert(agent.to_string());
            }
        }
    }
    // What happened on another project is said here only when it is not
    // about any of them: it happened on three.
    let mut known: Vec<Known> = seen
        .into_iter()
        .filter(|(_, one)| one.here.len() >= OFTEN || one.projects.len() >= OFTEN)
        .map(|(sign, one)| {
            let everywhere = one.projects.len() >= OFTEN;
            let agents = if everywhere { one.agents.len() } else { one.here.len() };
            let told = told.remove(&mark(&sign)).unwrap_or_default();
            let despite = told.iter().filter(|(who, at)| one.last.get(*who).is_some_and(|l| l >= at)).count();
            Known { sign, agents, tools: one.tools, told: told.len(), despite }
        })
        .collect();
    known.retain(|one| !is_ordinary(&one.sign));
    known.sort_by(|a, b| b.agents.cmp(&a.agents).then_with(|| a.sign.cmp(&b.sign)));
    known
}

/// How much of a record is read to see how a failure was got past.
const FAR: u64 = 16 * 1024 * 1024;
/// How many calls after a failure can still be about it.
const AFTER: usize = 6;

/// What agents of this project did when this happened to them and then
/// worked: the command that failed and the one that did not, where they part.
/// It is looked for in their own records when someone asks, and never kept.
pub fn got_past(local: &Path, project: &str, sign: &str, now: Time, most: usize) -> Vec<(String, String)> {
    let since = now.0.saturating_sub(LATELY);
    let files: BTreeSet<PathBuf> = [Time(since), now].into_iter().map(|at| file_of(local, at)).collect();
    let mut agents: BTreeMap<(String, String), u64> = BTreeMap::new();
    for text in files.iter().filter_map(|f| fs::read_to_string(f).ok()) {
        for line in text.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()) {
            if line["sign"] != sign || line["project"] != project {
                continue;
            }
            if let (Some(agent), Some(at)) = (line["agent"].as_str(), line["at"].as_u64()) {
                let tool = line["tool"].as_str().unwrap_or(CLAUDE);
                agents.insert((agent.to_string(), tool.to_string()), at);
            }
        }
    }
    let mut agents: Vec<_> = agents.into_iter().collect();
    agents.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
    let mut found: Vec<(String, String)> = Vec::new();
    for ((agent, tool), _) in agents.into_iter().take(4 * most) {
        if found.len() == most {
            break;
        }
        if !agent.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)) {
            continue;
        }
        let mark = fs::read_to_string(kept_in(local).join("read").join(&agent)).unwrap_or_default();
        let Some(record) =
            serde_json::from_str::<Value>(&mark).ok().and_then(|m| m["record"].as_str().map(PathBuf::from))
        else {
            continue;
        };
        let from = record.metadata().map_or(0, |m| m.len().saturating_sub(FAR));
        let Some((text, _)) = since_byte(&record, from) else { continue };
        let calls = calls(&tool, &text);
        let failed = |error: &String| fails::sign(error).as_deref() == Some(sign);
        let past = calls.iter().enumerate().find_map(|(i, (tried, error))| {
            error.as_ref().filter(|e| failed(e))?;
            let next = calls[i + 1..].iter().take(AFTER);
            next.filter(|(_, error)| error.is_none()).find_map(|(then, _)| parted(tried, then))
        });
        if let Some(past) = past.filter(|p| !found.contains(p)) {
            found.push(past);
        }
    }
    found
}

/// The commands in a record, in order, each with its error when it failed.
fn calls(tool: &str, text: &str) -> Vec<(String, Option<String>)> {
    let mut calls: Vec<(String, Option<String>)> = Vec::new();
    // Where each call is, by the name its result calls it.
    let mut place: BTreeMap<String, usize> = BTreeMap::new();
    for raw in text.lines() {
        let may =
            ["tool_use", "tool_result", "CommandExecution", "run_command", "\"exit_code\"", "\"ERROR\""];
        if !may.iter().any(|w| raw.contains(w)) {
            continue;
        }
        let Ok(line) = serde_json::from_str::<Value>(raw) else { continue };
        match tool {
            CODEX => {
                let item = &line["payload"]["item"];
                let command = item["command"].as_array().and_then(|c| c.last()).and_then(Value::as_str);
                if let Some(command) = command.filter(|_| item["type"] == "CommandExecution") {
                    calls.push((command.to_string(), failures_of_codex(raw).pop()));
                }
            }
            ANTIGRAVITY => {
                let Some(step) = line["step_index"].as_u64() else { continue };
                for (i, call) in line["tool_calls"].as_array().into_iter().flatten().enumerate() {
                    let Some(said) = call["args"]["CommandLine"].as_str() else { continue };
                    // Its arguments are written as JSON within JSON.
                    let command = serde_json::from_str::<String>(said).unwrap_or_else(|_| said.to_string());
                    place.insert((step + 1 + i as u64).to_string(), calls.len());
                    calls.push((command, None));
                }
                if let (Some(at), Some(error)) =
                    (place.get(&step.to_string()), failures_of_antigravity(raw).pop())
                {
                    calls[*at].1 = Some(error);
                }
            }
            _ => {
                for part in line["message"]["content"].as_array().into_iter().flatten() {
                    if let (Some(id), Some(command)) =
                        (part["id"].as_str(), part["input"]["command"].as_str())
                    {
                        place.insert(id.to_string(), calls.len());
                        calls.push((command.to_string(), None));
                    } else if part["is_error"] == true
                        && let Some(at) = part["tool_use_id"].as_str().and_then(|id| place.get(id))
                    {
                        calls[*at].1 = Some(said_by(part).unwrap_or_default());
                    }
                }
            }
        }
    }
    calls
}

/// How much of a command is shown, around where it parts from the other.
const PART: usize = 160;

/// Two commands from a little before where they part, when they are about the
/// same thing: when they share half of their words.
fn parted(failed: &str, worked: &str) -> Option<(String, String)> {
    let (a, b): (Vec<&str>, Vec<&str>) =
        (failed.split_whitespace().collect(), worked.split_whitespace().collect());
    let (of_a, of_b): (BTreeSet<&str>, BTreeSet<&str>) =
        (a.iter().copied().collect(), b.iter().copied().collect());
    let shared = of_a.intersection(&of_b).count();
    if a == b || shared * 4 < of_a.len() + of_b.len() {
        return None;
    }
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count().saturating_sub(2);
    let show = |words: &[&str]| {
        let mut said = if same > 0 { "… ".to_string() } else { String::new() };
        for word in &words[same.min(words.len())..] {
            if said.chars().count() + word.chars().count() > PART {
                said.push('…');
                break;
            }
            said.push_str(&veiled(word));
            said.push(' ');
        }
        said.trim_end().to_string()
    };
    Some((show(&a), show(&b)))
}

/// A word of a command without what may be a secret in it.
fn veiled(word: &str) -> String {
    let secret = |name: &str| {
        let name = name.to_uppercase();
        ["PASS", "TOKEN", "SECRET", "KEY", "AUTH", "CREDENTIAL"].iter().any(|w| name.contains(w))
    };
    if let Some((name, _)) =
        word.split_once(['=', ':']).filter(|(name, value)| secret(name) && !value.is_empty())
    {
        return format!("{name}=…");
    }
    let long = |w: &str| {
        w.len() >= 24
            && w.chars().any(|c| c.is_ascii_digit())
            && w.chars().all(|c| c.is_ascii_alphanumeric() || "_-+=".contains(c))
    };
    let address = word.contains("://") && word.contains('@');
    if address || long(word.trim_matches(['"', '\''])) { "…".to_string() } else { word.to_string() }
}

/// Looking for something that is not there is how one looks. It happens to
/// everyone and says nothing to the next; a lesson can still be about it.
fn is_ordinary(sign: &str) -> bool {
    let sign = sign.to_lowercase();
    ["no such file or directory", "file does not exist", "no matches found"].iter().any(|w| sign.contains(w))
}

/// Let go of what is too old to say anything. At the start of a session.
pub fn tidy(local: &Path, now: Time) {
    let old = |path: &Path| {
        let age = path.metadata().and_then(|m| m.modified()).ok().and_then(|at| at.elapsed().ok());
        age.is_some_and(|age| age.as_secs() > KEPT)
    };
    let dir = kept_in(local);
    let marks = fs::read_dir(dir.join("read")).into_iter().flatten().filter_map(Result::ok).map(|e| e.path());
    let files = fs::read_dir(&dir).into_iter().flatten().filter_map(Result::ok).map(|e| e.path());
    let this = file_of(local, now);
    for path in marks.chain(files.filter(|f| f.extension().is_some_and(|x| x == "jsonl") && *f != this)) {
        if old(&path) {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("nahuali-heard-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Self(dir)
        }

        fn agent(&self, name: &str) -> Agent {
            Agent { tool: CLAUDE, name: name.into(), record: self.0.join(format!("{name}.jsonl")) }
        }

        fn fails(&self, agent: &Agent, id: &str, error: &str) {
            let line = json!({ "type": "user", "message": { "content": [
                { "type": "tool_result", "tool_use_id": id, "is_error": true, "content": error } ] } });
            let mut file = OpenOptions::new().create(true).append(true).open(&agent.record).unwrap();
            writeln!(file, "{line}").unwrap();
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const NOW: Time = Time(1_800_000_000);

    #[test]
    fn what_stops_three_agents_is_known_to_the_fourth_and_said_to_it_once() {
        let place = Place::new("three");
        for (i, name) in ["a", "b", "c"].iter().enumerate() {
            let agent = place.agent(name);
            place.fails(&agent, "t1", &format!("fatal: '/w/{name}' already exists"));
            let failed = listen(&place.0, &agent, "atlas", NOW).remove(0);
            assert_eq!(failed.agents, 0, "agent {i}: not yet one that keeps happening");
        }
        assert_eq!(
            known(&place.0, "atlas", None, NOW),
            [Known {
                sign: "fatal: … already exists".into(),
                agents: 3,
                tools: BTreeSet::from([CLAUDE.to_string()]),
                told: 0,
                despite: 0,
            }]
        );
        assert!(known(&place.0, "borealis", None, NOW).is_empty(), "it is atlas's own");
        assert!(known(&place.0, "atlas", None, Time(NOW.0 + 8 * DAY)).is_empty(), "and of these days");

        let fourth = place.agent("d");
        place.fails(&fourth, "t1", "fatal: '/w/other' already exists");
        assert_eq!(listen(&place.0, &fourth, "atlas", NOW)[0].agents, 3);
        assert!(listen(&place.0, &fourth, "atlas", NOW).is_empty(), "nothing new failed");
        place.fails(&fourth, "t2", "fatal: '/w/again' already exists");
        assert!(listen(&place.0, &fourth, "atlas", NOW).is_empty(), "it was told already");
    }

    #[test]
    fn whether_telling_helped_is_known() {
        let place = Place::new("helped");
        for name in ["a", "b", "c"] {
            let agent = place.agent(name);
            place.fails(&agent, "t1", "fatal: '/w/x' already exists");
            listen(&place.0, &agent, "atlas", NOW);
        }
        let all = known(&place.0, "atlas", None, NOW);
        for (name, runs_into_it) in [("d", false), ("e", true), ("f", false)] {
            let agent = place.agent(name);
            told(&place.0, &agent, "atlas", NOW, &all, true);
            if runs_into_it {
                place.fails(&agent, "t1", "fatal: '/w/y' already exists");
                listen(&place.0, &agent, "atlas", NOW);
            }
        }
        // One that had run into it before it was told is no proof against.
        told(&place.0, &place.agent("a"), "atlas", Time(NOW.0 + 5), &all, true);
        let one = &known(&place.0, "atlas", None, Time(NOW.0 + 9))[0];
        assert_eq!((one.agents, one.told, one.despite), (4, 4, 1));
    }

    #[test]
    fn some_are_not_told_and_what_they_run_into_is_compared() {
        let place = Place::new("trial");
        let error = "fatal: '/w/x' already exists";
        for name in ["a", "b", "c"] {
            let agent = place.agent(name);
            place.fails(&agent, "t1", error);
            listen(&place.0, &agent, "atlas", NOW);
        }
        assert_eq!(control(&place.0), None, "nobody asked for it");
        set_control(&place.0, Some(4), NOW).unwrap();
        let control = control(&place.0).unwrap();
        let all = known(&place.0, "atlas", None, NOW);
        let (mut spared, mut hit) = (0, 0);
        for i in 0..400 {
            // Names that differ only at the end, as those of sessions can.
            let agent = place.agent(&format!("01a2b4fc-26fe-7092-be94-{i:012}"));
            let within = place.agent(&format!("{}.helper", agent.name));
            assert_eq!(control.spares(&agent), control.spares(&within), "a session goes together");
            let spares = control.spares(&agent);
            spared += usize::from(spares);
            told(&place.0, &agent, "atlas", NOW, &all, !spares);
            // Half of those not told run into it, and a tenth of the others.
            if i % if spares { 2 } else { 10 } == 0 {
                hit += usize::from(spares);
                place.fails(&within, "t1", error);
                listen(&place.0, &within, "atlas", NOW);
                listen(&place.0, &within, "atlas", NOW);
            }
        }
        assert!((60..140).contains(&spared), "about one in four: {spared}");
        let [trial] = &trials(&place.0, control, NOW)[..] else { panic!("one tool") };
        assert_eq!(trial.not_told, Arm { sessions: spared, ran_into: hit });
        assert_eq!(trial.told.sessions, 400 - spared);
        let (least, most) = trial.saved();
        assert!(least > 10.0 && most < 65.0, "{least} {most}");
        let few = Trial {
            told: Arm { sessions: 9, ran_into: 1 },
            not_told: Arm { sessions: 3, ran_into: 1 },
            tool: CLAUDE.into(),
        };
        assert!(few.saved().0 < 0.0 && few.saved().1 > 0.0, "a few say nothing: {:?}", few.saved());
        assert_eq!(
            known(&place.0, "atlas", None, NOW)[0].told,
            400 - spared,
            "who was not told is not counted"
        );
        // Another share begins again, and none ends it.
        set_control(&place.0, Some(2), Time(NOW.0 + 1)).unwrap();
        let again = super::control(&place.0).unwrap();
        assert!(trials(&place.0, again, Time(NOW.0 + 1)).is_empty());
        for _ in 0..2 {
            set_control(&place.0, None, NOW).unwrap();
            assert_eq!(super::control(&place.0), None);
        }
    }

    #[test]
    fn what_everyone_told_runs_into_is_broken_and_no_mistake_of_theirs() {
        let place = Place::new("broken");
        let fails = |name: &str| {
            let agent = place.agent(name);
            place.fails(&agent, "t1", "bell: Operation not permitted (os error 1)");
            listen(&place.0, &agent, "atlas", NOW);
        };
        ["a", "b", "c"].iter().for_each(|name| fails(name));
        let all = known(&place.0, "atlas", None, NOW);
        for i in 0..20 {
            assert!(!known(&place.0, "atlas", None, NOW)[0].is_broken(), "after {i} nobody can say");
            told(&place.0, &place.agent(&format!("n{i}")), "atlas", NOW, &all, true);
            if i % 5 != 0 {
                fails(&format!("n{i}"));
            }
        }
        assert!(known(&place.0, "atlas", None, NOW)[0].is_broken(), "sixteen of twenty");
        for i in 20..24 {
            told(&place.0, &place.agent(&format!("n{i}")), "atlas", NOW, &all, true);
        }
        assert!(
            !known(&place.0, "atlas", None, NOW)[0].is_broken(),
            "sixteen of twenty-four is two in three"
        );
    }

    #[test]
    fn a_known_failure_is_heard_in_what_ended_well_and_nothing_else_is() {
        let place = Place::new("within");
        let ran = |agent: &Agent, id: &str, wrong: bool, said: &str| {
            let line = match agent.tool {
                CODEX => json!({ "type": "event_msg", "payload": { "type": "item_completed", "item": {
                    "type": "CommandExecution", "exit_code": i64::from(wrong), "aggregated_output": said } } }),
                ANTIGRAVITY => json!({ "source": "MODEL", "type": "RUN_COMMAND", "status": "DONE",
                    "exit_code": i64::from(wrong), "content": format!("The command ended.\nCommand output:\n{said}") }),
                _ => json!({ "type": "user", "toolUseResult": { "stdout": said, "stderr": "" }, "message": {
                    "content": [{ "type": "tool_result", "tool_use_id": id, "is_error": wrong, "content": said }] } }),
            };
            let mut file = OpenOptions::new().create(true).append(true).open(&agent.record).unwrap();
            writeln!(file, "{line}").unwrap();
            listen(&place.0, agent, "atlas", NOW)
        };
        for tool in [CLAUDE, CODEX, ANTIGRAVITY] {
            let agent = |name: &str| {
                let name = format!("{tool}-{name}");
                Agent { tool, record: place.0.join(format!("{name}.jsonl")), name }
            };
            let count = || {
                let all = known(&place.0, "atlas", Some(tool), NOW);
                all.iter().map(|k| (k.sign.clone(), k.agents, k.told, k.despite)).collect::<Vec<_>>()
            };
            let bell = "bell: Operation not permitted (os error 1)";
            // Until it is known, what a command that ended well says is its own.
            ran(&agent("0"), "t", false, &format!("{bell}\nmap drawn"));
            assert!(count().is_empty(), "{tool}");
            for name in ["a", "b", "c"] {
                ran(&agent(name), "t", true, bell);
            }
            let sign = "bell: Operation not permitted (os error …)".to_string();
            assert_eq!(count(), [(sign.clone(), 3, 0, 0)], "{tool}");

            let all = known(&place.0, "atlas", Some(tool), NOW);
            for name in ["d", "e", "f"] {
                told(&place.0, &agent(name), "atlas", NOW, &all, true);
            }
            let new = ran(&agent("d"), "t1", false, &format!("ready\n  {bell}\nmap drawn"));
            assert!(new.is_empty(), "{tool}: it went on, and is not stopped to be told");
            ran(&agent("d"), "t2", false, bell);
            ran(
                &agent("e"),
                "t1",
                false,
                "the note says: bell: Operation not permitted (os error 1), and why",
            );
            assert_eq!(count(), [(sign, 4, 3, 1)], "{tool}: one ran into it all the same, once");
            let kept = fs::read_to_string(file_of(&place.0, NOW)).unwrap();
            assert!(!kept.contains("map drawn"), "{tool}: nothing else of it is kept");
        }
        // A file that was read holds the errors of other days.
        let agent = Agent { tool: CLAUDE, name: "reader".into(), record: place.0.join("reader.jsonl") };
        let read = json!({ "type": "user", "toolUseResult": { "type": "text" }, "message": { "content": [
            { "type": "tool_result", "tool_use_id": "t", "content": "bell: Operation not permitted (os error 1)" } ] } });
        fs::write(&agent.record, format!("{read}\n")).unwrap();
        listen(&place.0, &agent, "atlas", NOW);
        assert_eq!(known(&place.0, "atlas", Some(CLAUDE), NOW)[0].agents, 4);
    }

    #[test]
    fn what_happens_on_three_projects_is_about_none_of_them() {
        let place = Place::new("projects");
        for project in ["atlas", "borealis", "cobalt"] {
            let agent = place.agent(project);
            place.fails(&agent, "t1", "(eval):1: command not found: timeout");
            listen(&place.0, &agent, project, NOW);
        }
        assert_eq!(known(&place.0, "delta", None, NOW).len(), 1);
        for project in ["atlas", "borealis", "cobalt"] {
            let agent = place.agent(project);
            place.fails(&agent, "t2", "cat: /w/x: No such file or directory");
            listen(&place.0, &agent, project, NOW);
        }
        assert_eq!(known(&place.0, "delta", None, NOW).len(), 1, "looking for a file is no mistake");
    }

    #[test]
    fn only_what_failed_is_heard_and_nothing_of_it_but_what_went_wrong() {
        let place = Place::new("only");
        let agent = place.agent("a");
        let error = "error: login failed for password=hunter2";
        let block = json!({ "type": "tool_result", "tool_use_id": "t", "is_error": true, "content": error });
        let lines = [
            json!({ "type": "api-request-blob", "message": { "content": [block] } }),
            json!({ "type": "user", "message": { "content": "it says \"is_error\":true" } }),
            json!({ "type": "user", "message": { "content": [ { "type": "tool_result", "is_error": true,
                "tool_use_id": "n", "content": "The user doesn't want to proceed with this tool use." } ] } }),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        fs::write(&agent.record, &text).unwrap();
        assert!(listen(&place.0, &agent, "atlas", NOW).is_empty());
        place.fails(&agent, "t", error);
        assert!(!listen(&place.0, &agent, "atlas", NOW).is_empty());
        let kept = fs::read_to_string(file_of(&place.0, NOW)).unwrap();
        assert_eq!(kept.lines().count(), 1);
        assert!(!kept.contains("hunter2"), "{kept}");
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(file_of(&place.0, NOW).metadata().unwrap().permissions().mode() & 0o077, 0);
    }

    #[test]
    fn a_line_still_being_written_waits_for_its_end() {
        let place = Place::new("half");
        let agent = place.agent("a");
        place.fails(&agent, "t1", "fatal: '/w/a' already exists");
        let whole = fs::read_to_string(&agent.record).unwrap();
        fs::write(&agent.record, &whole[..whole.len() - 9]).unwrap();
        assert!(listen(&place.0, &agent, "atlas", NOW).is_empty());
        fs::write(&agent.record, &whole).unwrap();
        assert!(!listen(&place.0, &agent, "atlas", NOW).is_empty());
    }

    #[test]
    fn an_agent_within_a_session_has_a_record_of_its_own() {
        let input = json!({ "session_id": "s-1", "transcript_path": "/r/s-1.jsonl", "agent_id": "a9" });
        let agent = Agent::of(&input, Some(CLAUDE)).unwrap();
        assert_eq!(agent.name, "s-1.a9");
        assert_eq!(agent.record, Path::new("/r/s-1/subagents/agent-a9.jsonl"));
        let odd = json!({ "session_id": "../../x", "transcript_path": "/r/s-1.jsonl" });
        assert!(Agent::of(&odd, None).is_none(), "a name never becomes a path");
    }

    #[test]
    fn codex_is_heard_in_its_own_shape_and_apart() {
        let place = Place::new("codex");
        let name = "01a292f6-d7ae-7353-a918-ea71b32d0385";
        let record = place.0.join(format!("rollout-2026-12-20T11-19-40-{name}.jsonl"));
        let agent =
            Agent::of(&json!({ "session_id": "s-1", "transcript_path": record }), Some(CODEX)).unwrap();
        assert_eq!(agent.name, name);
        let ran = |code: i64, said: &str| {
            json!({ "type": "event_msg", "payload": { "type": "item_completed", "item": {
                "type": "CommandExecution", "exit_code": code, "aggregated_output": said } } })
        };
        let refused = "Script failed\nWall time 0.1 seconds\nOutput:\n\nScript error:\nexec_command failed: CreateProcess { \
             message: \"UnsupportedOperation(\\\"writable root /w/out contains symlink component /w; symlinked writable \
             roots are not supported.\\\\nIf you trust it, set a key\\\")\" }";
        let lines = [
            ran(0, "error: only the words of one"),
            ran(1, "error: the branch is not there"),
            json!({ "type": "response_item", "payload": { "type": "custom_tool_call_output",
                "output": [{ "type": "input_text", "text": refused }] } }),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let signs: Vec<_> = failures_of_codex(&text).iter().map(|e| fails::sign(e).unwrap()).collect();
        assert_eq!(
            signs,
            [
                "error: the branch is not there",
                "… failed: writable root … contains symlink component …; symlinked writable roots are not supported."
            ]
        );
        for agent in ["a", "b", "c"] {
            let agent = Agent { tool: CODEX, name: agent.into(), record: record.clone() };
            fs::write(&record, &text).unwrap();
            listen(&place.0, &agent, "atlas", NOW);
        }
        assert_eq!(known(&place.0, "atlas", Some(CODEX), NOW).len(), 2);
        assert!(known(&place.0, "atlas", Some(CLAUDE), NOW).is_empty(), "another tool fails in other ways");
        assert_eq!(known(&place.0, "atlas", None, NOW).len(), 2, "a person sees all");
    }

    #[test]
    fn antigravity_is_heard_in_its_own_shape() {
        let input = json!({ "conversationId": "c-1", "transcriptPath": "/r/c-1/logs/transcript.jsonl" });
        let agent = Agent::of(&input, Some(ANTIGRAVITY)).unwrap();
        assert_eq!((agent.name(), agent.record.to_str().unwrap()), ("c-1", "/r/c-1/logs/transcript.jsonl"));
        assert!(Agent::of(&json!({ "conversationId": "c-1" }), Some(ANTIGRAVITY)).is_none(), "no record");

        let step = |more: Value| {
            let mut step = json!({ "source": "MODEL", "type": "GENERIC", "status": "DONE" });
            step.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            step
        };
        let ran = |said: &str| {
            format!(
                "Created At: 2026-12-20T01:02:01+01:00\nCommand exited with code 1.\n\nCommand output:\n{said}"
            )
        };
        let lines = [
            step(
                json!({ "exit_code": 1, "content": ran("error: Cannot find package 'left' from '/w/a.ts'\r\n") }),
            ),
            step(json!({ "exit_code": 0, "content": ran("error: only words") })),
            step(
                json!({ "exit_code": 1, "content": "Command exited with code 1.\n\nNo output from the command." }),
            ),
            step(
                json!({ "status": "ERROR", "error": "invalid line range: StartLine 9 is greater than EndLine 4",
                "content": "Encountered error in step execution: invalid line range" }),
            ),
            step(json!({ "content": "a file that holds \"ERROR\" and \"exit_code\": 1" })),
            step(
                json!({ "type": "PLANNER_RESPONSE", "status": "ERROR", "error": "the model did not answer" }),
            ),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let signs: Vec<_> = failures_of_antigravity(&text).iter().map(|e| fails::sign(e).unwrap()).collect();
        assert_eq!(signs.len(), 2, "{signs:?}");
        assert!(signs[0].starts_with("error: Cannot find package"), "{signs:?}");
        assert!(signs[1].contains("is greater than EndLine"), "{signs:?}");
    }

    #[test]
    fn how_a_failure_was_got_past_is_read_from_the_records() {
        let place = Place::new("past");
        let error = "(eval):1: command not found: timeout";
        let agent = place.agent("a");
        let call = |id: &str, command: &str| {
            json!({ "type": "assistant", "message": { "content": [
                { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command } } ] } })
        };
        let gave = |id: &str, bad: bool, said: &str| {
            json!({ "type": "user", "message": { "content": [
                { "type": "tool_result", "tool_use_id": id, "is_error": bad, "content": said } ] } })
        };
        let lines = [
            call("t1", "cd /w/atlas && timeout 60 bin/build --all"),
            gave("t1", true, error),
            call("t2", "git status"),
            gave("t2", false, "clean"),
            call("t3", "cd /w/atlas && API_TOKEN=hunter2 bin/build --all"),
            gave("t3", false, "built"),
        ];
        fs::write(&agent.record, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        listen(&place.0, &agent, "atlas", NOW);
        let sign = fails::sign(error).unwrap();
        let past = got_past(&place.0, "atlas", &sign, NOW, 3);
        assert_eq!(
            past,
            [("… && timeout 60 bin/build --all".into(), "… && API_TOKEN=… bin/build --all".into())].map(
                |(a, b): (String, String)| (
                    a.replace("… &&", "… /w/atlas &&"),
                    b.replace("… &&", "… /w/atlas &&")
                )
            )
        );
        assert!(
            got_past(&place.0, "borealis", &sign, NOW, 3).is_empty(),
            "another project's commands stay there"
        );
    }

    #[test]
    fn each_tool_has_its_commands_read_with_how_they_ended() {
        let codex = |code: i64, command: &str, said: &str| {
            json!({ "payload": { "type": "item_completed", "item": { "type": "CommandExecution", "exit_code": code,
                "command": ["/bin/zsh", "-lc", command], "aggregated_output": said } } })
        };
        let text = format!("{}\n{}\n", codex(1, "a b", "error: no"), codex(0, "a c", "fine"));
        assert_eq!(calls(CODEX, &text), [("a b".into(), Some("error: no".into())), ("a c".into(), None)]);

        let lines = [
            json!({ "step_index": 4, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "tool_calls": [
                { "name": "read_file", "args": { "Path": "\"/w/a\"" } },
                { "name": "run_command", "args": { "CommandLine": "\"echo \\\"b\\\"\"" } } ] }),
            json!({ "step_index": 5, "source": "MODEL", "type": "GENERIC", "status": "ERROR", "error": "of the file" }),
            json!({ "step_index": 6, "source": "MODEL", "type": "GENERIC", "status": "DONE", "exit_code": 1,
                "content": "Command exited with code 1.\n\nCommand output:\nerror: of the command" }),
        ];
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        assert_eq!(calls(ANTIGRAVITY, &text), [("echo \"b\"".into(), Some("error: of the command".into()))]);
    }

    #[test]
    fn a_command_is_shown_without_what_may_be_a_secret() {
        assert_eq!(veiled("DB_PASSWORD=hunter2"), "DB_PASSWORD=…");
        assert_eq!(veiled("postgres://ada:hunter2@host/db"), "…");
        assert_eq!(veiled("sk-0123456789abcdef0123456789"), "…");
        for plain in ["--size=4", "/w/atlas/crates/importer/src/reads_9.rs", "HEAD~1", "origin/main"] {
            assert_eq!(veiled(plain), plain);
        }
        assert!(parted("ls /w/a", "git push origin main").is_none(), "another thing altogether");
    }
}
