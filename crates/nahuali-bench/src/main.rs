//! How well Nahuali finds what answers a question, on LongMemEval-S.
//!
//! ```text
//! cargo run --release -p nahuali-bench -- DATA.json                      # the words
//! cargo run --release -p nahuali-bench -- DATA.json MODELS_DIR CACHE_DIR # and the meaning
//! ```
//!
//! Each of its 500 questions comes with about 48 conversations, of which one
//! to six hold the answer. The conversations are put in order by the same
//! code `nahuali recall` runs, and what is counted is whether those that hold
//! the answer come among the first five and the first ten. The 30 questions
//! nobody can answer are left out, as others leave them out.
//!
//! The model reads what the person said in each conversation, in pieces of
//! 1,200 characters, at most three of each turn. The vectors are kept in the
//! cache, so a run that is stopped goes on from where it was.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, Write};
use std::path::Path;
use std::thread;
use std::time::Instant;

use nahuali_core::rank::{self, Texts};
use nahuali_embed::{DEFAULT_MODEL, Embedder, LocalEmbedder};
use serde::Deserialize;

const PIECE: usize = 1200;
const PIECES: usize = 3;
/// One question in five was used to choose how the order is made. The
/// others were looked at once, when it was chosen.
const CHOSEN_ON: usize = 5;

#[derive(Deserialize)]
struct Turn {
    role: String,
    content: String,
}

#[derive(Deserialize)]
struct Question {
    question_id: String,
    question_type: String,
    question: String,
    answer_session_ids: Vec<String>,
    haystack_session_ids: Vec<String>,
    haystack_sessions: Vec<Vec<Turn>>,
}

impl Question {
    fn has_an_answer(&self) -> bool {
        !self.question_id.ends_with("_abs")
    }
}

/// What came of one question: which of the first ten hold the answer.
struct Came {
    number: usize,
    kind: String,
    right: Vec<bool>,
    needed: usize,
}

type Vectors = HashMap<String, Vec<Vec<f32>>>;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(data) = args.first() else {
        return Err("give the path of longmemeval_s_cleaned.json".into());
    };
    let questions: Vec<Question> = serde_json::from_reader(BufReader::new(File::open(data)?))?;
    let started = Instant::now();
    report("the words", &order(&questions, None));
    println!("  {:.1?} for {} questions\n", started.elapsed(), questions.len());
    if let (Some(models), Some(cache)) = (args.get(1), args.get(2)) {
        let vectors = embed(&questions, models.as_ref(), cache.as_ref())?;
        report("the words and the meaning", &order(&questions, Some(&vectors)));
    }
    Ok(())
}

fn workers() -> usize {
    thread::available_parallelism().map_or(2, |n| (n.get() / 2).max(1))
}

/// Every question asked of its own conversations.
fn order(questions: &[Question], vectors: Option<&Vectors>) -> Vec<Came> {
    let workers = workers();
    thread::scope(|scope| {
        let handles: Vec<_> = (0..workers)
            .map(|worker| {
                scope.spawn(move || {
                    let mine = questions.iter().enumerate().skip(worker).step_by(workers);
                    mine.filter(|(_, q)| q.has_an_answer())
                        .map(|(number, q)| ask(number, q, vectors))
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles.into_iter().flat_map(|h| h.join().expect("a worker does not fail")).collect()
    })
}

fn ask(number: usize, q: &Question, vectors: Option<&Vectors>) -> Came {
    let whole = |turns: &Vec<Turn>| turns.iter().map(|t| t.content.as_str()).collect::<Vec<_>>().join("\n");
    let hits = Texts::new(q.haystack_sessions.iter().map(whole)).ask(&q.question);
    let near: Vec<(usize, f64)> = vectors.map_or_else(Vec::new, |vectors| {
        let asked = &vectors[&asked_key(&q.question)][0];
        let alike = |v: &Vec<f32>| v.iter().zip(asked).map(|(a, b)| f64::from(a * b)).sum::<f64>();
        q.haystack_session_ids
            .iter()
            .enumerate()
            .filter_map(|(i, id)| Some((i, vectors.get(id)?.iter().map(alike).fold(0.0, f64::max))))
            .collect()
    });
    // A conversation given twice counts once.
    let mut first: Vec<&str> = Vec::new();
    for (i, _) in rank::join(&hits, &near) {
        let id = q.haystack_session_ids[i].as_str();
        if !first.contains(&id) {
            first.push(id);
        }
    }
    let right = first.iter().take(10).map(|id| q.answer_session_ids.iter().any(|a| a == id)).collect();
    let needed = q.answer_session_ids.iter().collect::<HashSet<_>>().len();
    Came { number, kind: q.question_type.clone(), right, needed }
}

fn report(what: &str, came: &[Came]) {
    println!("{what:<28}    n   every@5   any@5  every@10  any@10");
    row("all", came.iter());
    row("  chosen on", came.iter().filter(|c| c.number.is_multiple_of(CHOSEN_ON)));
    row("  held out", came.iter().filter(|c| !c.number.is_multiple_of(CHOSEN_ON)));
    let kinds: BTreeMap<&str, ()> = came.iter().map(|c| (c.kind.as_str(), ())).collect();
    for kind in kinds.keys() {
        row(kind, came.iter().filter(|c| c.kind == *kind));
    }
}

fn row<'a>(name: &str, came: impl Iterator<Item = &'a Came>) {
    let came: Vec<&Came> = came.collect();
    let among = |first: usize, every: bool| {
        let good = came.iter().filter(|c| {
            let found = c.right.iter().take(first).filter(|right| **right).count();
            if every { found == c.needed } else { found > 0 }
        });
        good.count() as f64 * 100.0 / came.len().max(1) as f64
    };
    println!(
        "{name:<28} {:>4}   {:>6.1}  {:>6.1}   {:>6.1}  {:>6.1}",
        came.len(),
        among(5, true),
        among(5, false),
        among(10, true),
        among(10, false)
    );
}

fn asked_key(question: &str) -> String {
    format!("q:{}", question.replace('\n', " "))
}

/// Everything the model has to read, each once: the name of what it is of,
/// and the text.
fn texts(questions: &[Question]) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for q in questions {
        if seen.insert(asked_key(&q.question)) {
            all.push((asked_key(&q.question), q.question.clone()));
        }
        for (id, turns) in q.haystack_session_ids.iter().zip(&q.haystack_sessions) {
            if !seen.insert(id.clone()) {
                continue;
            }
            let said = turns.iter().filter(|t| t.role == "user");
            let pieces = said.flat_map(|t| pieces(&t.content).into_iter().take(PIECES));
            all.extend(pieces.enumerate().map(|(n, piece)| (format!("s:{id}:{n}"), piece)));
        }
    }
    all
}

fn pieces(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    for word in text.split_whitespace() {
        let last = out.last_mut().expect("there is one");
        if !last.is_empty() && last.len() + word.len() > PIECE {
            out.push(word.to_string());
        } else {
            if !last.is_empty() {
                last.push(' ');
            }
            last.push_str(word);
        }
    }
    out.retain(|piece| !piece.is_empty());
    out
}

fn embed(questions: &[Question], models: &Path, cache: &Path) -> Result<Vectors, Box<dyn std::error::Error>> {
    fs::create_dir_all(cache)?;
    let mut held = read(cache)?;
    let lacking: Vec<(String, String)> =
        texts(questions).into_iter().filter(|(key, _)| !held.contains_key(key)).collect();
    if !lacking.is_empty() {
        eprintln!("{} texts for the model to read", lacking.len());
        thread::scope(|scope| {
            for worker in 0..workers() {
                let lacking = &lacking;
                scope.spawn(move || {
                    let model =
                        LocalEmbedder::open(models, DEFAULT_MODEL).expect("the model is installed there");
                    let open = |end: &str| {
                        let path = cache.join(format!("{worker}.{end}"));
                        OpenOptions::new()
                            .create(true)
                            .append(true)
                            .open(path)
                            .expect("the cache can be written")
                    };
                    let (mut vectors, mut keys) = (open("vec"), open("vec.keys"));
                    let mine: Vec<_> = lacking.iter().skip(worker).step_by(workers()).collect();
                    for some in mine.chunks(32) {
                        let texts: Vec<&str> = some.iter().map(|(_, text)| text.as_str()).collect();
                        let read = model.embed_passages(&texts).expect("the model reads any text");
                        for ((key, _), vector) in some.iter().zip(read) {
                            let bytes: Vec<u8> = vector.iter().flat_map(|f| f.to_le_bytes()).collect();
                            vectors.write_all(&bytes).expect("the cache can be written");
                            writeln!(keys, "{key}").expect("the cache can be written");
                        }
                    }
                });
            }
        });
        held = read(cache)?;
    }
    // The pieces of one conversation together, under its name.
    let mut vectors = Vectors::new();
    for (key, vector) in held {
        let name = match key.strip_prefix("s:").and_then(|rest| rest.rsplit_once(':')) {
            Some((id, _)) => id.to_string(),
            None => key,
        };
        vectors.entry(name).or_default().push(vector);
    }
    Ok(vectors)
}

fn read(cache: &Path) -> std::io::Result<HashMap<String, Vec<f32>>> {
    let mut held = HashMap::new();
    for entry in fs::read_dir(cache)? {
        let path = entry?.path();
        if path.extension().is_none_or(|end| end != "vec") {
            continue;
        }
        let bytes = fs::read(&path)?;
        let keys = fs::read_to_string(path.with_extension("vec.keys"))?;
        // The model Nahuali installs gives 384 numbers of four bytes.
        for (key, vector) in keys.lines().zip(bytes.chunks_exact(384 * 4)) {
            let vector = vector.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
            held.insert(key.to_string(), vector.collect());
        }
    }
    Ok(held)
}
