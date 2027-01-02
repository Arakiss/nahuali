//! The keeper: the one process that has the database open (`nahuali serve`).
//!
//! It holds an embedded SurrealDB under `<home>/db`, answers the commands
//! of this user over a socket, and leaves when nobody has spoken to it for
//! a while.
//!
//! Two tables. `event` is the memory: every event, added and never changed,
//! kept whole as the line it was written as and with its marks as fields.
//! `thing` is derived from it and can be thrown away: one record per card,
//! ask, decision, lesson and note as they stand now, with a vector when a
//! model is installed, so what is said in other words can be found too. `vector` remembers the vectors already computed, by the text
//! they are of, so a keeper that starts again computes only what is new.
//!
//! A keeper closes the database before it leaves. The database writes first
//! to a log, and sorts it into its files when it is closed; a process that
//! just ends leaves the whole log for the next one to read.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use nahuali_core::State;
use nahuali_core::event::{Event, Line, What};
use nahuali_embed::testing::WordEmbedder;
use nahuali_embed::{DEFAULT_MODEL, Embedder, LocalEmbedder};
use serde_json::{Value, json};
use surrealdb::Surreal;
use surrealdb::engine::any::Any;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::{Mutex, Notify};

use crate::node::{self, Node};
use crate::remote;
use crate::team::Server;

/// How long the keeper stays with nobody speaking to it.
const IDLE: u64 = 600;

/// How many things are written to the index in one transaction.
const INDEXED_AT_ONCE: usize = 100;

/// And how many events.
const WRITTEN_AT_ONCE: usize = 500;

/// Until 0.3.0 the words of each thing were searched here too, by an index
/// that wanted every one of them. They are weighed by the core now.
const SCHEMA: &str = "
DEFINE TABLE IF NOT EXISTS event SCHEMALESS;
DEFINE INDEX IF NOT EXISTS event_project ON event FIELDS project;
DEFINE INDEX IF NOT EXISTS event_at ON event FIELDS at;
DEFINE TABLE IF NOT EXISTS thing SCHEMALESS;
DEFINE INDEX IF NOT EXISTS thing_key ON thing FIELDS key;
REMOVE INDEX IF EXISTS thing_text ON thing;
REMOVE ANALYZER IF EXISTS words;
DEFINE TABLE IF NOT EXISTS vector SCHEMALESS;
DEFINE INDEX IF NOT EXISTS vector_of ON vector FIELDS of;
";

/// How `thing` is made. A keeper that finds an index made another way makes
/// it again; with the same one, it writes only what changed since.
const INDEX: u64 = 2;

/// The database being written while a memory is compacted, and the one it
/// takes the place of.
const FRESH: &str = "db.new";
pub const BEFORE: &str = "db.before";

/// What a keeper that finds another one says.
const TAKEN: &str = "another keeper has this memory";

/// How long a keeper waits for one that is leaving to close the database.
const CLOSING: Duration = Duration::from_secs(15);

/// What the keeper knows beyond the database: the events in memory, and
/// which things it has indexed and in what shape.
#[derive(Default)]
struct Held {
    events: Vec<Event>,
    indexed: HashMap<String, u64>,
    /// Vectors already computed, by the model and the text they are of.
    vectors: HashMap<u64, Vec<f32>>,
    /// How many lines the events' database held at the last look.
    seen: usize,
    /// Every line by the id of its event, as the database gives them, when
    /// this machine's is the one that holds them. With each, the session it
    /// is a showing in, if it is one.
    lines: BTreeMap<String, (Option<String>, String)>,
}

/// The session of a line that says lessons were shown. None for any other.
fn shown_in(line: &str) -> Option<String> {
    if !line.contains("\"shown\"") {
        return None;
    }
    match Event::read(line) {
        Line::Event(event) => match event.what {
            What::Shown(shown) => Some(shown.session.unwrap_or_default()),
            _ => None,
        },
        _ => None,
    }
}

fn by_event(lines: Vec<String>) -> BTreeMap<String, (Option<String>, String)> {
    lines.into_iter().filter_map(|line| Some((id_of(&line)?, (shown_in(&line), line)))).collect()
}

/// Whether an event still holds the start of a command.
fn holds_command(event: &Event) -> bool {
    matches!(&event.what, What::Shown(shown) if !shown.doing.is_empty())
}

fn read_events(lines: &[String]) -> Vec<Event> {
    lines
        .iter()
        .filter_map(|line| match Event::read(line) {
            Line::Event(event) => Some(*event),
            _ => None,
        })
        .collect()
}

/// How alike two texts have to be for one to be offered for the other.
/// Measured with `cargo run -p nahuali-embed --example near`: at this line
/// eight of nine things offered were answers, and half the answers that
/// shared no word were found. `NAHUALI_NEAR` moves it.
const NEAR: f64 = 0.65;

/// The model that turns text into vectors, when there is one.
fn meaning(home: &Path) -> Option<Arc<dyn Embedder>> {
    match std::env::var("NAHUALI_MEANING").as_deref() {
        Ok("off") => None,
        Ok("test") => Some(Arc::new(WordEmbedder)),
        _ => LocalEmbedder::open(&home.join("models"), DEFAULT_MODEL)
            .ok()
            .map(|m| Arc::new(m) as Arc<dyn Embedder>),
    }
}

/// A vector as SurrealQL writes it.
fn written(vector: &[f32]) -> String {
    let numbers: Vec<String> = vector.iter().map(|x| format!("{x:.6}")).collect();
    format!("[{}]", numbers.join(","))
}

fn of(model: &str, words: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (model, words).hash(&mut hasher);
    hasher.finish()
}

fn reach(scope: Option<&str>) -> &'static str {
    match scope {
        Some("everything") => "true",
        Some("all") => "(private = false OR project = $project)",
        _ => "(project = $project OR (everywhere = true AND private = false))",
    }
}

struct Keeper {
    /// The database on this machine: what is derived, and the events too
    /// unless a team's server holds them.
    db: Surreal<Any>,
    /// Where the events are: here, or on the team's server.
    events: Surreal<Any>,
    /// Who this installation is on the team's server, when there is one.
    member: Option<String>,
    held: Mutex<Held>,
    started: Instant,
    /// Seconds after `started` when someone last spoke.
    spoken: AtomicU64,
    leave: Notify,
    stamp: u64,
    meaning: Option<Arc<dyn Embedder>>,
    /// Rung when there may be vectors to compute.
    behind: Notify,
    /// The other machines of this memory, when there are any.
    node: Option<Node>,
    /// How the last meeting with each of them went.
    met: Mutex<HashMap<String, Met>>,
}

/// The stack of each of the keeper's threads.
const STACK: usize = 32 * 1024 * 1024;

/// How a meeting went: how many events were taken and given, or why not.
type Met = Result<(usize, usize), String>;

/// A meeting with another machine takes no longer than this.
const MEETING: Duration = Duration::from_secs(30);
/// How often this machine goes to the others.
const EVERY: u64 = 30;

/// The id an event line carries, without reading the rest of it.
fn id_of(line: &str) -> Option<String> {
    match Event::read(line) {
        Line::Event(event) => Some(event.id),
        _ => None,
    }
}

/// A line that says lessons were shown, without what the command said. Until
/// 0.2.0 such a line held the start of it, and a command can carry a
/// password. An older command, another machine or an export may still bring
/// one. Every other line is as it was.
fn without_command(line: &str) -> Cow<'_, str> {
    if !line.contains("\"doing\"") {
        return Cow::Borrowed(line);
    }
    let Ok(mut value) = serde_json::from_str::<Value>(line) else { return Cow::Borrowed(line) };
    match value.pointer_mut("/what/shown/doing") {
        Some(doing) if doing.as_str().is_some_and(|said| !said.is_empty()) => {
            *doing = json!("");
            Cow::Owned(value.to_string())
        }
        _ => Cow::Borrowed(line),
    }
}

/// Write events where they are kept, all of them or none. Returns how many
/// were new: one that is there already stays as it is.
async fn put(to: &Surreal<Any>, member: Option<&str>, lines: &[(Event, String)]) -> Result<usize, String> {
    let rows: Vec<Value> = lines
        .iter()
        .map(|(event, line)| {
            // Whose it is: what the line says, or whoever brings in a line
            // from before people were told apart.
            let person = event.person.as_deref().or(member).unwrap_or_default();
            json!({
                "id": event.id, "at": event.at.rfc3339(), "project": event.project, "by": event.by.name(),
                "person": person, "mine": event.mine, "said": event.by.is_person(),
                "verified": event.sure.is_verified(), "private": event.private, "kind": kind(&event.what),
                "line": line,
            })
        })
        .collect();
    let mut answer = to
        .query(
            "INSERT IGNORE INTO event (SELECT id, <datetime> at AS at, project, by, person, mine, \
             said AS said_by_person, verified, private, kind, line FROM $rows) RETURN VALUE id",
        )
        .bind(("rows", rows))
        .await
        .map_err(text)?;
    let kept: Vec<Value> = answer.take(0).map_err(text)?;
    Ok(kept.len())
}

fn kind(what: &What) -> &'static str {
    match what {
        What::Work(_) => "work",
        What::Ask(_) => "ask",
        What::Answer(_) => "answer",
        What::Withdraw(_) => "withdraw",
        What::Learn(_) => "learn",
        What::Retire(_) => "retire",
        What::Note(_) => "note",
        What::Forget(_) => "forget",
        What::Rename(_) => "rename",
        What::Shown(_) => "shown",
        What::Unknown => "unknown",
    }
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

impl Keeper {
    /// Keep one event. Keeping it twice changes nothing.
    async fn keep(&self, line: &str) -> Result<bool, String> {
        let line = without_command(line);
        let line = line.as_ref();
        let Line::Event(event) = Event::read(line) else {
            return Err("that is not a line of a Nahuali log".to_string());
        };
        let mut held = self.held.lock().await;
        let kept = put(
            &self.events,
            self.member.as_deref(),
            std::slice::from_ref(&((*event).clone(), line.to_string())),
        )
        .await?;
        if kept == 0 {
            // Already there, or the server would not have it.
            let mut there = self
                .events
                .query("SELECT VALUE id FROM event WHERE id = $id")
                .bind(("id", format!("event:{}", event.id)))
                .await
                .map_err(text)?;
            let there: Vec<Value> = there.take(0).unwrap_or_default();
            let mut by_key = self
                .events
                .query("SELECT VALUE line FROM event WHERE line = $line LIMIT 1")
                .bind(("line", line.to_string()))
                .await
                .map_err(text)?;
            let by_key: Vec<String> = by_key.take(0).unwrap_or_default();
            if there.is_empty() && by_key.is_empty() {
                let who = self.member.as_deref().unwrap_or("you");
                return Err(format!(
                    "the team's server refused it: on it you are {who}, and you write only in that name"
                ));
            }
            return Ok(false);
        }
        held.seen += 1;
        if self.member.is_none() {
            held.lines.insert(event.id.clone(), (shown_in(line), line.to_string()));
        }
        // A showing changes nothing that can be searched for.
        let shows = matches!(event.what, What::Shown(_));
        held.events.push(*event);
        if shows {
            return Ok(true);
        }
        self.index(&mut held).await?;
        Ok(true)
    }

    /// Keep many events that come together, from an export or from another
    /// machine: those already held are passed over, and what can be searched
    /// for is brought up to them once, at the end. Returns how many were new
    /// and how many could not be read or were refused.
    async fn keep_all<'a>(&self, lines: impl Iterator<Item = &'a str>) -> Result<(usize, usize), String> {
        let (mut new, mut bad) = (0, 0);
        if self.member.is_some() {
            // A team's server says of each line whether it takes it.
            for line in lines {
                match self.keep(line).await {
                    Ok(kept) => new += usize::from(kept),
                    Err(_) => bad += 1,
                }
            }
            return Ok((new, bad));
        }
        let mut held = self.held.lock().await;
        let mut known: HashSet<String> = held.events.iter().map(|e| e.id.clone()).collect();
        let mut fresh: Vec<(Event, String)> = Vec::new();
        for line in lines {
            let line = without_command(line);
            match Event::read(&line) {
                Line::Event(event) if known.insert(event.id.clone()) => {
                    fresh.push((*event, line.into_owned()))
                }
                Line::Event(_) => {}
                _ => bad += 1,
            }
        }
        for handful in fresh.chunks(WRITTEN_AT_ONCE) {
            put(&self.events, None, handful).await?;
        }
        new += fresh.len();
        held.seen += new;
        for (event, line) in fresh {
            held.lines.insert(event.id.clone(), (shown_in(&line), line));
            held.events.push(event);
        }
        if new > 0 {
            self.index(&mut held).await?;
        }
        Ok((new, bad))
    }

    /// Bring `thing` in line with the events: write what changed, remove
    /// what is no longer held.
    async fn index(&self, held: &mut Held) -> Result<(), String> {
        let things = State::fold(&held.events).things();
        let mut seen = HashMap::with_capacity(things.len());
        let mut changed = Vec::new();
        for thing in &things {
            let words = thing.text();
            let vector = self
                .meaning
                .as_ref()
                .and_then(|m| held.vectors.get(&of(m.model(), &words)))
                .map_or_else(|| "NONE".to_string(), |v| written(v));
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            (
                &words,
                &thing.marks.project,
                thing.marks.private,
                thing.everywhere,
                thing.marks.at.0,
                vector.len(),
            )
                .hash(&mut hasher);
            let shape = hasher.finish();
            seen.insert(thing.key.clone(), shape);
            if held.indexed.get(&thing.key) == Some(&shape) {
                continue;
            }
            changed.push((thing, vector, shape));
        }
        // A query is a transaction of its own: one thing at a time, making
        // the index again would take seconds.
        for handful in changed.chunks(INDEXED_AT_ONCE) {
            let mut query = String::from("BEGIN TRANSACTION;");
            for (i, (_, vector, _)) in handful.iter().enumerate() {
                query.push_str(&format!(
                    "DELETE thing WHERE key = $key{i}; \
                     CREATE thing CONTENT {{ key: $key{i}, kind: $kind{i}, project: $project{i}, \
                     private: $private{i}, everywhere: $everywhere{i}, at: <datetime> $at{i}, \
                     shape: $shape{i}, vec: {vector} }};"
                ));
            }
            query.push_str("COMMIT TRANSACTION;");
            let mut query = self.db.query(query);
            for (i, (thing, _, shape)) in handful.iter().enumerate() {
                query = query
                    .bind((format!("key{i}"), thing.key.clone()))
                    .bind((format!("kind{i}"), thing.kind))
                    .bind((format!("project{i}"), thing.marks.project.clone()))
                    .bind((format!("private{i}"), thing.marks.private))
                    .bind((format!("everywhere{i}"), thing.everywhere))
                    .bind((format!("at{i}"), thing.marks.at.rfc3339()))
                    .bind((format!("shape{i}"), shape.to_string()));
            }
            query.await.map_err(text)?.check().map_err(text)?;
        }
        for gone in held.indexed.keys().filter(|key| !seen.contains_key(*key)) {
            self.db.query("DELETE thing WHERE key = $key").bind(("key", gone.clone())).await.map_err(text)?;
        }
        held.indexed = seen;
        if self.meaning.is_some() {
            self.behind.notify_one();
        }
        Ok(())
    }

    /// The texts held that have no vector yet, a few at a time.
    fn lacking(&self, held: &Held, most: usize) -> Vec<String> {
        let Some(model) = &self.meaning else { return Vec::new() };
        let mut lacking: Vec<String> = State::fold(&held.events)
            .things()
            .iter()
            .map(nahuali_core::Thing::text)
            .filter(|words| !held.vectors.contains_key(&of(model.model(), words)))
            .collect();
        lacking.sort();
        lacking.dedup();
        lacking.truncate(most);
        lacking
    }

    /// Compute the vectors still lacking, a few at a time, and bring the
    /// index up to them. The model runs away from whoever is waiting for
    /// an answer, and nobody is kept out for longer than one handful takes.
    /// Returns whether any is still lacking after `handfuls`.
    async fn catch_up(&self, handfuls: usize) -> Result<bool, String> {
        let Some(model) = self.meaning.clone() else { return Ok(false) };
        for _ in 0..handfuls {
            let texts = self.lacking(&*self.held.lock().await, 16);
            if texts.is_empty() {
                return Ok(false);
            }
            let (model_for, asked) = (model.clone(), texts.clone());
            let vectors = tokio::task::spawn_blocking(move || {
                let texts: Vec<&str> = asked.iter().map(String::as_str).collect();
                model_for.embed_passages(&texts).map_err(|e| e.to_string())
            })
            .await
            .map_err(text)??;
            let mut held = self.held.lock().await;
            for (words, vector) in texts.iter().zip(vectors) {
                let key = of(model.model(), words);
                self.db
                    .query(format!("CREATE vector CONTENT {{ of: $of, v: {} }}", written(&vector)))
                    .bind(("of", key.to_string()))
                    .await
                    .map_err(text)?
                    .check()
                    .map_err(text)?;
                held.vectors.insert(key, vector);
            }
            self.index(&mut held).await?;
        }
        Ok(!self.lacking(&*self.held.lock().await, 1).is_empty())
    }

    /// The things closest in meaning to what is asked, each with how alike
    /// it is, down to the line below which nothing is offered.
    async fn near(&self, request: &Value) -> Result<Vec<Value>, String> {
        let Some(model) = &self.meaning else { return Ok(Vec::new()) };
        // What was just written has to be findable by whoever asks next. A
        // memory that arrived all at once is caught up with behind.
        self.catch_up(4).await?;
        let asked = request["q"].as_str().unwrap_or_default().trim();
        if asked.is_empty() {
            return Ok(Vec::new());
        }
        let vector = model.embed_query(asked).map_err(text)?;
        // Whoever asks may ask for a higher line; the environment moves it for everyone.
        let line = std::env::var("NAHUALI_NEAR")
            .ok()
            .and_then(|v| v.parse().ok())
            .or(request["line"].as_f64())
            .unwrap_or(NEAR);
        let kind = if request["kind"].is_string() { "AND kind = $kind" } else { "" };
        let query = format!(
            "SELECT key, vector::similarity::cosine(vec, {}) AS sim FROM thing WHERE vec != NONE AND {} {kind} \
             ORDER BY sim DESC LIMIT $limit",
            written(&vector),
            reach(request["scope"].as_str())
        );
        let mut answer = self
            .db
            .query(query)
            .bind(("project", request["project"].as_str().unwrap_or_default().to_string()))
            .bind(("kind", request["kind"].as_str().unwrap_or_default().to_string()))
            .bind(("limit", request["limit"].as_u64().unwrap_or(5).min(1000)))
            .await
            .map_err(text)?;
        let rows: Vec<Value> = answer.take(0).map_err(text)?;
        Ok(rows
            .into_iter()
            .filter(|row| row["sim"].as_f64().is_some_and(|sim| sim >= line))
            .map(|row| json!([row["key"], row["sim"]]))
            .collect())
    }

    /// The lessons in force that are alike to each other, two by two.
    async fn alike(&self, request: &Value) -> Result<Vec<Value>, String> {
        if self.meaning.is_none() {
            return Ok(Vec::new());
        }
        let line = request["line"].as_f64().unwrap_or(NEAR);
        let query = format!(
            "SELECT key, vec FROM thing WHERE vec != NONE AND kind = 'lesson' AND {}",
            reach(request["scope"].as_str())
        );
        let project = request["project"].as_str().unwrap_or_default().to_string();
        let mut answer = self.db.query(query).bind(("project", project)).await.map_err(text)?;
        let rows: Vec<Value> = answer.take(0).map_err(text)?;
        let held: Vec<(&str, Vec<f64>)> = rows
            .iter()
            .filter_map(|row| {
                let vec: Vec<f64> = row["vec"].as_array()?.iter().filter_map(Value::as_f64).collect();
                let long = vec.iter().map(|x| x * x).sum::<f64>().sqrt();
                let name = row["key"].as_str()?.strip_prefix("lesson:")?;
                (long > 0.0).then(|| (name, vec.iter().map(|x| x / long).collect()))
            })
            .collect();
        let mut pairs = Vec::new();
        for (i, (a, of_a)) in held.iter().enumerate() {
            for (b, of_b) in &held[i + 1..] {
                let alike: f64 = of_a.iter().zip(of_b).map(|(x, y)| x * y).sum();
                if alike >= line {
                    pairs.push(json!([a, b, alike]));
                }
            }
        }
        Ok(pairs)
    }

    async fn lines(&self) -> Result<Vec<String>, String> {
        if self.member.is_none() {
            let mut answer =
                self.events.query("SELECT VALUE line FROM event ORDER BY id ASC").await.map_err(text)?;
            return answer.take(0).map_err(text);
        }
        // The server vouches for who wrote each record, not for what the
        // line inside it says. A line that names another person as its
        // own is not this team's line.
        let mut answer =
            self.events.query("SELECT person, line FROM event ORDER BY id ASC").await.map_err(text)?;
        let rows: Vec<Value> = answer.take(0).map_err(text)?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                let (wrote, line) = (row["person"].as_str()?, row["line"].as_str()?);
                match Event::read(line) {
                    Line::Event(event) if event.person.as_deref().is_some_and(|said| said != wrote) => None,
                    _ => Some(line.to_string()),
                }
            })
            .collect())
    }

    /// The index as it was left, so that only what changed is written.
    async fn left(&self) -> Result<HashMap<String, u64>, String> {
        let mut answer = self.db.query("SELECT VALUE made FROM meta:index").await.map_err(text)?;
        let made: Vec<u64> = answer.take(0).unwrap_or_default();
        if made != [INDEX] {
            self.db
                .query("DELETE thing; UPSERT meta:index SET made = $made;")
                .bind(("made", INDEX))
                .await
                .map_err(text)?
                .check()
                .map_err(text)?;
            return Ok(HashMap::new());
        }
        let mut answer = self.db.query("SELECT key, shape FROM thing").await.map_err(text)?;
        let rows: Vec<Value> = answer.take(0).map_err(text)?;
        Ok(rows
            .iter()
            .filter_map(|row| {
                // One without a shape was written by an older keeper: it is
                // known, so that it can go, and like nothing, so that it is written again.
                let shape = row["shape"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
                Some((row["key"].as_str()?.to_string(), shape))
            })
            .collect())
    }

    /// The lines a command asks for: all, or all but what was shown in
    /// another session than its own.
    async fn read(&self, request: &Value) -> Result<Vec<String>, String> {
        let wanted = |session: &Option<String>| match (request["shown_in"].as_str(), session) {
            (Some(mine), Some(theirs)) => !mine.is_empty() && mine == theirs,
            _ => true,
        };
        if self.member.is_none() {
            let held = self.held.lock().await;
            return Ok(held
                .lines
                .values()
                .filter(|(s, _)| wanted(s))
                .map(|(_, line)| line.clone())
                .collect());
        }
        Ok(self.lines().await?.into_iter().filter(|line| wanted(&shown_in(line))).collect())
    }

    /// Every event held, by its id.
    async fn by_id(&self) -> Result<HashMap<String, String>, String> {
        Ok(self.lines().await?.into_iter().filter_map(|line| id_of(&line).map(|id| (id, line))).collect())
    }

    /// Answer another machine of this memory: say which events are here,
    /// give the ones it asks for, take the ones it brings.
    async fn answer_peer(self: Arc<Self>, mut stream: tokio::net::TcpStream) {
        let Some(cipher) = self.node.as_ref().and_then(|n| n.cipher().ok()) else { return };
        // Whatever is not sealed with this memory's key ends the talk.
        while let Ok(request) = node::receive(&mut stream, &cipher).await {
            self.spoken.store(self.started.elapsed().as_secs(), Ordering::Relaxed);
            let answer = match request["op"].as_str() {
                Some("ids") => match self.by_id().await {
                    Ok(held) => json!({ "ids": held.keys().collect::<Vec<_>>() }),
                    Err(why) => json!({ "error": why }),
                },
                Some("give") => match self.by_id().await {
                    Ok(held) => {
                        let wanted =
                            request["ids"].as_array().into_iter().flatten().filter_map(Value::as_str);
                        json!({ "lines": wanted.filter_map(|id| held.get(id)).collect::<Vec<_>>() })
                    }
                    Err(why) => json!({ "error": why }),
                },
                Some("take") => {
                    let lines = request["lines"].as_array().into_iter().flatten().filter_map(Value::as_str);
                    match self.keep_all(lines).await {
                        Ok((new, _)) => json!({ "new": new }),
                        Err(why) => json!({ "error": why }),
                    }
                }
                _ => json!({ "error": "this machine does not know that" }),
            };
            if node::send(&mut stream, &cipher, &answer).await.is_err() {
                break;
            }
        }
    }

    /// Go to one machine: take the events it has and this one lacks, and
    /// give it the ones it lacks. Returns how many went each way.
    async fn meet(&self, addr: &str) -> Result<(usize, usize), String> {
        let cipher = self.node.as_ref().ok_or("this memory keeps to this machine")?.cipher()?;
        let mut stream = tokio::time::timeout(Duration::from_secs(3), tokio::net::TcpStream::connect(addr))
            .await
            .map_err(|_| "no answer in three seconds".to_string())?
            .map_err(|e| e.to_string())?;
        node::send(&mut stream, &cipher, &json!({ "op": "ids" })).await?;
        let theirs = node::receive(&mut stream, &cipher)
            .await
            .map_err(|_| "it does not share this memory's key".to_string())?;
        let theirs: std::collections::HashSet<String> = theirs["ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|id| id.as_str().map(str::to_string))
            .collect();
        let mine = self.by_id().await?;

        let wanted: Vec<&String> = theirs.iter().filter(|id| !mine.contains_key(*id)).collect();
        let mut took = 0;
        if !wanted.is_empty() {
            node::send(&mut stream, &cipher, &json!({ "op": "give", "ids": wanted })).await?;
            let given = node::receive(&mut stream, &cipher).await?;
            let lines = given["lines"].as_array().into_iter().flatten().filter_map(Value::as_str);
            took = self.keep_all(lines).await?.0;
        }
        let lacking: Vec<&String> =
            mine.iter().filter(|(id, _)| !theirs.contains(*id)).map(|(_, line)| line).collect();
        let mut gave = 0;
        if !lacking.is_empty() {
            node::send(&mut stream, &cipher, &json!({ "op": "take", "lines": lacking })).await?;
            gave = node::receive(&mut stream, &cipher).await?["new"].as_u64().unwrap_or(0) as usize;
        }
        Ok((took, gave))
    }

    /// Go to every machine this one knows, and remember how each went.
    async fn consolidate(&self) -> Value {
        let peers = self.node.as_ref().map(|n| n.peers.clone()).unwrap_or_default();
        for addr in &peers {
            let how = match tokio::time::timeout(MEETING, self.meet(addr)).await {
                Ok(how) => how,
                Err(_) => Err("it took too long".to_string()),
            };
            self.met.lock().await.insert(addr.clone(), how);
        }
        self.met_so_far().await
    }

    async fn met_so_far(&self) -> Value {
        let met = self.met.lock().await;
        let peers: Vec<Value> = self
            .node
            .iter()
            .flat_map(|n| &n.peers)
            .map(|addr| match met.get(addr) {
                Some(Ok((took, gave))) => json!({ "addr": addr, "took": took, "gave": gave }),
                Some(Err(why)) => json!({ "addr": addr, "error": why }),
                None => json!({ "addr": addr }),
            })
            .collect();
        json!({ "ok": true, "peers": peers })
    }

    /// Take what others wrote on the team's server since the last look.
    async fn sync(&self) -> Result<(), String> {
        let mut counted =
            self.events.query("SELECT VALUE count() FROM event GROUP ALL").await.map_err(text)?;
        let counted: Vec<u64> = counted.take(0).unwrap_or_default();
        let there = counted.first().copied().unwrap_or(0) as usize;
        let mut held = self.held.lock().await;
        if there == held.seen {
            return Ok(());
        }
        let lines = self.lines().await?;
        held.seen = lines.len();
        held.events = read_events(&lines);
        self.index(&mut held).await
    }

    async fn answer(&self, request: &Value) -> Value {
        if request["stamp"].as_u64() != Some(self.stamp) {
            // A newer build is speaking: step aside and let it start its own.
            self.leave.notify_one();
            return json!({ "ok": false, "stale": true });
        }
        let done = match request["op"].as_str() {
            Some("read") => self.read(request).await.map(|lines| json!({ "ok": true, "lines": lines })),
            Some("append") => match request["line"].as_str() {
                Some(line) => self.keep(line).await.map(|new| json!({ "ok": true, "new": new })),
                None => Err("append takes a line".to_string()),
            },
            Some("near") => self
                .near(request)
                .await
                .map(|near| json!({ "ok": true, "near": near, "meaning": self.meaning.is_some() })),
            Some("alike") => self
                .alike(request)
                .await
                .map(|pairs| json!({ "ok": true, "alike": pairs, "meaning": self.meaning.is_some() })),
            Some("consolidate") => Ok(self.consolidate().await),
            Some("node") => Ok(self.met_so_far().await),
            Some("health") => {
                let held = self.held.lock().await;
                Ok(json!({
                    "ok": true,
                    "events": held.events.len(),
                    "commands": held.events.iter().filter(|e| holds_command(e)).count(),
                    "things": held.indexed.len(),
                    "lacking": self.lacking(&held, usize::MAX).len(),
                    "meaning": self.meaning.is_some(),
                    "up": self.started.elapsed().as_secs(),
                }))
            }
            Some("ping") => Ok(json!({ "ok": true })),
            Some("stop") => {
                self.leave.notify_one();
                Ok(json!({ "ok": true }))
            }
            _ => Err("the keeper does not know that".to_string()),
        };
        done.unwrap_or_else(|error| json!({ "ok": false, "error": error }))
    }

    async fn talk(self: Arc<Self>, stream: UnixStream) {
        let (read, mut write) = stream.into_split();
        let mut lines = BufReader::new(read).lines();
        while let Ok(Some(line)) = lines.next_line().await {
            self.spoken.store(self.started.elapsed().as_secs(), Ordering::Relaxed);
            let answer = match serde_json::from_str::<Value>(&line) {
                Ok(request) => self.answer(&request).await,
                Err(_) => json!({ "ok": false, "error": "a request is one line of JSON" }),
            };
            if write.write_all(format!("{answer}\n").as_bytes()).await.is_err() {
                break;
            }
        }
    }
}

/// Lines from an export or from another machine: everything under
/// `<home>/log` is taken in, once per event.
async fn take_in(keeper: &Keeper, home: &Path) {
    let Ok(entries) = std::fs::read_dir(home.join("log")) else { return };
    let (mut new, mut bad) = (0, 0);
    for path in entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
    {
        let Ok(bytes) = std::fs::read(&path) else { continue };
        let lines = String::from_utf8_lossy(&bytes);
        match keeper.keep_all(lines.lines().filter(|l| !l.trim().is_empty())).await {
            Ok((kept, unread)) => (new, bad) = (new + kept, bad + unread),
            Err(why) => eprintln!("{} was not taken in: {why}", path.display()),
        }
    }
    if new > 0 || bad > 0 {
        eprintln!("took in {new} new line(s) from log/, left out {bad} it could not read");
    }
}

/// The database of a memory, for this process alone. While another keeper
/// answers, it is that one's. One that no longer answers is leaving, and is
/// waited for: it closes the database before it goes.
async fn open(home: &Path) -> Result<Surreal<Any>, String> {
    // Compacting was cut short between its two last steps.
    let (db, before) = (home.join("db"), home.join(BEFORE));
    if !db.exists() && before.exists() {
        std::fs::rename(&before, &db).map_err(text)?;
    }
    let path = format!("surrealkv://{}", home.join("db").display());
    let began = Instant::now();
    let this = remote::Remote::at(home);
    loop {
        // Looked at before trying: a try that fails empties the file that
        // says which process has it.
        let why = match this.holder() {
            Some(pid) => format!("process {pid} has the database open"),
            None => match surrealdb::engine::any::connect(&path).await.map_err(text) {
                Err(why) if why.contains("already locked") => why,
                opened => return opened,
            },
        };
        if this.answers() {
            return Err(TAKEN.to_string());
        }
        if began.elapsed() > CLOSING {
            return Err(why);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Wait until the database at `home` is closed: every handle on it is gone,
/// what it held in memory is in its files, and its lock is free. Returns
/// that lock, now held here: while it is, nobody else opens the database.
async fn closed(db: &Path) -> Result<std::fs::File, String> {
    let began = Instant::now();
    while began.elapsed() < CLOSING {
        if let Ok(lock) = std::fs::File::open(db.join("LOCK"))
            && lock.try_lock().is_ok()
        {
            return Ok(lock);
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    Err("the database did not close in time; what it held is in its log".to_string())
}

/// What compacting did.
pub struct Compacted {
    pub events: usize,
    /// How many of them held the start of a command.
    pub commands: usize,
}

/// Write the whole memory again in a new database, without what the old one
/// carries along: what was overwritten, and the commands that showings held.
/// The new one takes its place only once it is closed and holds every event.
async fn rewrite(home: &Path) -> Result<Compacted, String> {
    // Holding the database is what keeps every keeper out meanwhile.
    let old = open(home).await?;
    old.use_ns("nahuali").use_db("memory").await.map_err(text)?;
    let mut answer = old
        .query("SELECT VALUE line FROM event ORDER BY id ASC; SELECT of, v FROM vector;")
        .await
        .map_err(text)?;
    let lines: Vec<String> = answer.take(0).map_err(text)?;
    let vectors: Vec<Value> = answer.take(1).map_err(text)?;
    let commands = lines.iter().filter(|line| matches!(without_command(line), Cow::Owned(_))).count();
    let lines: Vec<String> = lines.iter().map(|line| without_command(line).into_owned()).collect();

    let fresh = home.join(FRESH);
    if fresh.exists() {
        // Left by one that was cut short: it never took the place of `db`.
        std::fs::remove_dir_all(&fresh).map_err(text)?;
    }
    let new =
        surrealdb::engine::any::connect(format!("surrealkv://{}", fresh.display())).await.map_err(text)?;
    new.use_ns("nahuali").use_db("memory").await.map_err(text)?;
    new.query(SCHEMA).await.map_err(text)?.check().map_err(text)?;
    let mut events = Vec::with_capacity(lines.len());
    for line in &lines {
        let Line::Event(event) = Event::read(line) else {
            return Err("it holds a line from a newer nahuali: compact it with that one".to_string());
        };
        events.push((*event, line.clone()));
    }
    for handful in events.chunks(500) {
        put(&new, None, handful).await?;
    }
    for handful in vectors.chunks(200) {
        new.query("INSERT INTO vector $rows RETURN NONE")
            .bind(("rows", handful.to_vec()))
            .await
            .map_err(text)?
            .check()
            .map_err(text)?;
    }
    let mut answer = new.query("SELECT VALUE line FROM event ORDER BY id ASC").await.map_err(text)?;
    let written: Vec<String> = answer.take(0).map_err(text)?;
    if written != lines {
        return Err(format!("{} events were written of {}: nothing was changed", written.len(), lines.len()));
    }
    // Both are closed before either is moved. A database writes to the path
    // it was opened at until it is closed: the old one, moved while open,
    // would write its last files over the new one.
    drop(new);
    drop(closed(&fresh).await?);
    drop(old);
    let lock = closed(&home.join("db")).await?;
    let last = std::fs::read_to_string(home.join("db").join("LOCK")).unwrap_or_default();
    if !matches!(last.trim(), "") && last.trim() != std::process::id().to_string() {
        return Err("another process wrote to it meanwhile: run it again".to_string());
    }

    let (db, before) = (home.join("db"), home.join(BEFORE));
    if before.exists() {
        std::fs::remove_dir_all(&before).map_err(text)?;
    }
    std::fs::rename(&db, &before).map_err(text)?;
    std::fs::rename(&fresh, &db).map_err(text)?;
    drop(lock);
    std::fs::remove_dir_all(&before).map_err(text)?;
    Ok(Compacted { events: lines.len(), commands })
}

async fn run(home: &Path, stay: bool) -> Result<(), String> {
    let began = Instant::now();
    std::fs::create_dir_all(home.join("local")).map_err(text)?;
    if Marked::is_on(home) {
        return Err("the memory is being compacted".to_string());
    }
    // Opening the database is what makes this the only keeper: a second
    // one is refused here and leaves.
    let db = open(home).await?;
    db.use_ns("nahuali").use_db("memory").await.map_err(text)?;
    db.query(SCHEMA).await.map_err(text)?.check().map_err(text)?;
    // A team's events are on its server, signed in to as this person.
    let server = Server::read(home);
    let events = match &server {
        Some(server) => server.connect().await?,
        None => db.clone(),
    };
    let opened = began.elapsed();
    let keeper = Arc::new(Keeper {
        db,
        events,
        member: server.as_ref().map(|s| s.name.clone()),
        held: Mutex::new(Held::default()),
        started: Instant::now(),
        spoken: AtomicU64::new(0),
        leave: Notify::new(),
        stamp: remote::stamp(),
        meaning: meaning(home),
        behind: Notify::new(),
        // A team's server already brings its machines together.
        node: if server.is_some() { None } else { Node::read(home) },
        met: Mutex::new(HashMap::new()),
    });
    let times;
    {
        let mut held = keeper.held.lock().await;
        let mut kept = keeper.db.query("SELECT of, v FROM vector").await.map_err(text)?;
        let rows: Vec<Value> = kept.take(0).map_err(text)?;
        for row in rows {
            let (Some(of), Some(v)) =
                (row["of"].as_str().and_then(|s| s.parse::<u64>().ok()), row["v"].as_array())
            else {
                continue;
            };
            held.vectors.insert(of, v.iter().filter_map(|x| x.as_f64().map(|x| x as f32)).collect());
        }
        let lines = keeper.lines().await?;
        held.seen = lines.len();
        held.events = read_events(&lines);
        if keeper.member.is_none() {
            held.lines = by_event(lines);
        }
        held.indexed = keeper.left().await?;
        let read = began.elapsed();
        keeper.index(&mut held).await?;
        times = (opened, read, began.elapsed());
    }
    take_in(&keeper, home).await;
    let taken = began.elapsed();

    let socket = remote::ready_socket(home).map_err(text)?;
    let listener = UnixListener::bind(&socket).map_err(text)?;
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&socket, std::fs::Permissions::from_mode(0o600)).map_err(text)?;
    }
    let idle = if stay {
        u64::MAX
    } else {
        std::env::var("NAHUALI_IDLE_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(IDLE)
    };
    let secs = |d: Duration| format!("{:.2} s", d.as_secs_f64());
    let ready = format!(
        "ready in {}: database {}, events {}, index {}, log/ {}",
        secs(began.elapsed()),
        secs(times.0),
        secs(times.1 - times.0),
        secs(times.2 - times.1),
        secs(taken - times.2)
    );
    if stay {
        eprintln!("keeping {} (stays until told to leave; {ready})", home.display());
    } else {
        eprintln!("keeping {} (leaves after {idle} s of silence; {ready})", home.display());
    }
    // The other machines of this memory: answer them here, and go to them.
    let answering = match keeper.node.as_ref().and_then(|n| n.listen.clone()) {
        Some(addr) => match tokio::net::TcpListener::bind(&addr).await {
            Ok(listener) => {
                eprintln!("answering the other machines at {addr}");
                Some(listener)
            }
            Err(why) => {
                eprintln!("cannot answer the other machines at {addr}: {why}");
                None
            }
        },
        None => None,
    };
    // Everything that runs beside this loop, to be ended before leaving.
    let mut beside = tokio::task::JoinSet::new();
    if let Some(listener) = answering {
        let keeper = keeper.clone();
        beside.spawn(async move {
            let mut talks = tokio::task::JoinSet::new();
            while let Ok((stream, _)) = listener.accept().await {
                talks.spawn(keeper.clone().answer_peer(stream));
                while talks.try_join_next().is_some() {}
            }
        });
    }
    // Vectors are computed behind whoever is being answered.
    if keeper.meaning.is_some() {
        let keeper = keeper.clone();
        beside.spawn(async move {
            loop {
                keeper.behind.notified().await;
                loop {
                    match keeper.catch_up(8).await {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(why) => {
                            eprintln!("could not compute vectors: {why}");
                            break;
                        }
                    }
                }
            }
        });
    }
    let goes = keeper.node.as_ref().is_some_and(|n| !n.peers.is_empty());
    let mut seconds: u64 = EVERY - 1;
    loop {
        tokio::select! {
            accepted = listener.accept() => {
                if let Ok((stream, _)) = accepted {
                    beside.spawn(keeper.clone().talk(stream));
                }
            }
            Some(_) = beside.join_next() => {}
            () = keeper.leave.notified() => break,
            () = tokio::time::sleep(Duration::from_secs(1)) => {
                if keeper.member.is_some()
                    && let Err(why) = keeper.sync().await
                {
                    eprintln!("could not look at the team's server: {why}");
                }
                seconds += 1;
                if goes && seconds.is_multiple_of(EVERY) {
                    let keeper = keeper.clone();
                    beside.spawn(async move {
                        keeper.consolidate().await;
                    });
                }
                if keeper.started.elapsed().as_secs().saturating_sub(keeper.spoken.load(Ordering::Relaxed)) >= idle {
                    break;
                }
            }
        }
    }
    let _ = std::fs::remove_file(&socket);
    // Let the answer to whoever said "stop" reach them.
    tokio::time::sleep(Duration::from_millis(50)).await;
    beside.shutdown().await;
    drop(keeper);
    if let Err(why) = closed(&home.join("db")).await {
        eprintln!("{why}");
    }
    eprintln!("left");
    Ok(())
}

/// Be the keeper of the memory at `home`. With `stay` it never leaves by
/// itself: for a machine that is there for the others.
pub fn serve(home: &Path, stay: bool) -> Result<(), String> {
    runtime()?.block_on(run(home, stay))
}

/// `nahuali compact`: the memory written again, with nothing it does not need.
pub fn compact(home: &Path) -> Result<Compacted, String> {
    let _marked = Marked::begin(home)?;
    let runtime = runtime()?;
    // While others work, a keeper may have started just before the mark.
    let mut again = 3;
    loop {
        remote::Remote::at(home).stop();
        match runtime.block_on(rewrite(home)) {
            Err(why) if why == TAKEN && again > 0 => again -= 1,
            done => return done,
        }
    }
}

/// The mark that a memory is being compacted: a keeper that would start
/// leaves at once, and the command that wanted it tries again until it can.
struct Marked(PathBuf);

/// A mark older than this was left by a compaction that was cut short.
const MARKED_FOR: Duration = Duration::from_secs(120);

impl Marked {
    fn begin(home: &Path) -> Result<Self, String> {
        let mark = Self(home.join("local").join("compacting"));
        std::fs::create_dir_all(home.join("local")).map_err(text)?;
        if Self::is_on(home) {
            // Not dropped here: the mark is another's.
            std::mem::forget(mark);
            return Err("it is already being compacted".to_string());
        }
        std::fs::write(&mark.0, std::process::id().to_string()).map_err(text)?;
        Ok(mark)
    }

    fn is_on(home: &Path) -> bool {
        let made = std::fs::metadata(home.join("local").join("compacting")).and_then(|m| m.modified());
        made.is_ok_and(|made| made.elapsed().is_ok_and(|age| age < MARKED_FOR))
    }
}

impl Drop for Marked {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    // The database runs its queries deep: with the stack a thread gets by
    // default, an unoptimised build falls off the end of it.
    tokio::runtime::Builder::new_multi_thread().thread_stack_size(STACK).enable_all().build().map_err(text)
}
