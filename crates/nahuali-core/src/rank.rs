//! Which of the things held answer a question, best first.
//!
//! A question is a sentence, and what answers it seldom holds every word of
//! it. Each text is weighed by the words it shares with the question: a word
//! few texts hold says more than one that most of them do (BM25). A long
//! text is read in passages, so that one paragraph about the question is not
//! lost among twenty about something else.
//!
//! No model is asked and nothing is drawn at random: the same texts and the
//! same question give the same order, and each hit says which words brought
//! it. Whoever has a model joins what it finds with [`join`].

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::words;

/// How fast a word repeated in one passage stops adding.
const K1: f64 = 1.2;
/// How much a long passage is held against itself.
const B: f64 = 0.75;
/// How many words one passage has at most, and how many it shares with the
/// one before it.
const PASSAGE: usize = 120;
const OVERLAP: usize = 30;

/// One text that shares words with the question.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    /// Which of the texts, by the order they were given in.
    pub text: usize,
    pub score: f64,
    /// How much of what the question says is in it, from 0 to 1: each word
    /// counts for how rare it is.
    pub share: f64,
    /// Whether every word of the question is in it.
    pub every: bool,
    /// The words of the question it holds, as they were asked.
    pub holds: Vec<String>,
}

#[derive(Clone, Debug, Default)]
struct Passage {
    text: usize,
    words: HashMap<String, u32>,
    len: usize,
}

/// Texts ready to be asked about.
#[derive(Clone, Debug, Default)]
pub struct Texts {
    count: usize,
    passages: Vec<Passage>,
    /// How many texts hold each word.
    held_by: HashMap<String, usize>,
}

impl Texts {
    pub fn new<S: AsRef<str>>(texts: impl IntoIterator<Item = S>) -> Self {
        let mut all = Self::default();
        for text in texts {
            let sequence = words::searched(text.as_ref());
            for word in sequence.iter().collect::<BTreeSet<_>>() {
                *all.held_by.entry(word.clone()).or_default() += 1;
            }
            let mut start = 0;
            loop {
                let end = sequence.len().min(start + PASSAGE);
                all.passages.push(passage(all.count, &sequence[start..end]));
                if end == sequence.len() {
                    break;
                }
                start = end - OVERLAP;
            }
            all.count += 1;
        }
        all
    }

    /// How much a word says: the fewer texts hold it, the more. One that no
    /// text holds says as much as the rarest that one does.
    fn weight(&self, word: &str) -> f64 {
        let held = *self.held_by.get(word).unwrap_or(&1) as f64;
        ((self.count as f64 - held + 0.5) / (held + 0.5) + 1.0).ln()
    }

    /// Every text that shares a word with the question, best first.
    pub fn ask(&self, question: &str) -> Vec<Hit> {
        let mut asked: BTreeMap<String, (f64, String)> = BTreeMap::new();
        for (term, word) in words::asked(question) {
            let weight = self.weight(&term);
            asked.entry(term).or_insert((weight, word));
        }
        let all: f64 = asked.values().map(|(weight, _)| weight).sum();
        let mean =
            self.passages.iter().map(|p| p.len).sum::<usize>() as f64 / self.passages.len().max(1) as f64;
        let mut score = vec![0.0_f64; self.count];
        let mut holds: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); self.count];
        for p in &self.passages {
            let mut here = 0.0;
            for (term, (weight, _)) in &asked {
                let Some(times) = p.words.get(term) else { continue };
                let (times, long) = (f64::from(*times), 1.0 - B + B * p.len as f64 / mean.max(1.0));
                here += weight * times * (K1 + 1.0) / (times + K1 * long);
                holds[p.text].insert(term);
            }
            score[p.text] = score[p.text].max(here);
        }
        let mut hits: Vec<Hit> = (0..self.count)
            .filter(|&text| score[text] > 0.0)
            .map(|text| Hit {
                text,
                score: score[text],
                share: holds[text].iter().map(|term| asked[*term].0).sum::<f64>() / all,
                every: holds[text].len() == asked.len(),
                holds: holds[text].iter().map(|term| asked[*term].1.clone()).collect(),
            })
            .collect();
        hits.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.text.cmp(&b.text)));
        hits
    }
}

/// How alike two texts are when they have nothing to do with each other,
/// and when one plainly answers the other, for the model Nahuali installs.
const UNLIKE: f64 = 0.5;
const ALIKE: f64 = 0.8;

/// One order out of two: what the words say and what a model says of the
/// same texts, each with how alike it is to the question. The two are put
/// on one scale and added, so what both find comes before what one does.
pub fn join(hits: &[Hit], near: &[(usize, f64)]) -> Vec<(usize, f64)> {
    let top = hits.first().map_or(1.0, |h| h.score);
    let mut joined: BTreeMap<usize, f64> = hits.iter().map(|h| (h.text, h.score / top)).collect();
    for (text, alike) in near {
        *joined.entry(*text).or_default() += ((alike - UNLIKE) / (ALIKE - UNLIKE)).clamp(0.0, 1.0);
    }
    let mut joined: Vec<(usize, f64)> = joined.into_iter().collect();
    joined.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
    joined
}

fn passage(text: usize, sequence: &[String]) -> Passage {
    let mut words = HashMap::new();
    for word in sequence {
        *words.entry(word.clone()).or_default() += 1;
    }
    Passage { text, words, len: sequence.len() }
}
