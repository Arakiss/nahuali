//! What a question brings back.

use nahuali_core::event::WorkSet;
use nahuali_core::{Actor, MemJournal, Mind, NewNote, Scope, Signature, Sure};

fn agent(minute: u64) -> Signature {
    Signature {
        who: Actor::Agent("builder".into()),
        at_ms: 1_760_000_000_000 + minute * 60_000,
        entropy: u128::from(minute) << 40,
        project: "atlas".into(),
        commit: None,
        private: false,
        sure: Sure::Claimed,
        person: None,
        mine: false,
    }
}

fn mind(notes: &[&str]) -> Mind<MemJournal> {
    let mut mind = Mind::open(MemJournal::default()).unwrap();
    for (i, text) in notes.iter().enumerate() {
        mind.note(agent(i as u64), NewNote { text: (*text).into(), ..NewNote::default() }).unwrap();
    }
    mind
}

fn titles(mind: &Mind<MemJournal>, question: &str) -> Vec<String> {
    let answers = mind.state().answers(Scope::Project("atlas"), question, &[], 0.65);
    answers.into_iter().map(|a| a.thing.title).collect()
}

const NOTES: &[&str] = &[
    "The audit is on the 20th; the client sends the files a week before",
    "The importer reads three export formats",
    "The cover uses the blue logo",
    "Lunch is at noon",
    "Las migraciones se publican los martes",
    "The importer lost a column in March",
];

#[test]
fn a_question_is_asked_in_a_sentence_and_answered_by_what_shares_enough_of_it() {
    let m = mind(NOTES);
    assert_eq!(titles(&m, "what day does the client want the audit?"), [NOTES[0]]);
    assert_eq!(titles(&m, "¿cuándo publicamos una migración?"), [NOTES[4]], "in Spanish, by its roots");
    assert!(titles(&m, "how do I schedule a kubernetes deploy").is_empty(), "nothing is a correct answer");
    assert!(titles(&m, "what is it about, and when?").is_empty(), "words that ask bring nothing");
}

#[test]
fn what_holds_every_word_comes_before_what_holds_some_and_each_says_which() {
    let m = mind(NOTES);
    let answers = m.state().answers(Scope::Project("atlas"), "importer formats", &[], 0.65);
    assert_eq!(answers[0].thing.title, NOTES[1]);
    assert!(answers[0].every);
    assert!(answers[1..].iter().all(|a| !a.every && a.holds == ["importer"]), "{answers:?}");
}

#[test]
fn what_a_card_said_before_is_found_and_is_said_to_be_the_past() {
    let mut m = mind(NOTES);
    let card = |line: &str| WorkSet { work: "parser".into(), line: Some(line.into()), ..WorkSet::default() };
    m.update(agent(10), card("blocked: the vendor sandbox rejects certificates")).unwrap();
    m.update(agent(11), card("shipped")).unwrap();
    let answers = m.state().answers(Scope::Project("atlas"), "vendor sandbox certificates", &[], 0.65);
    assert_eq!(answers.len(), 1);
    assert_eq!(answers[0].thing.key, "work:atlas/parser");
    assert!(answers[0].before.as_ref().unwrap().what.contains("rejects certificates"));
    let now = m.state().answers(Scope::Project("atlas"), "parser shipped", &[], 0.65);
    assert_eq!(now[0].before, None, "what it says now is not the past");
}

#[test]
fn a_thing_is_found_by_its_name() {
    let m = mind(NOTES);
    let name = m.state().things()[0].key.strip_prefix("note:").unwrap().to_string();
    let answers = m.state().answers(Scope::Project("atlas"), &name, &[], 0.65);
    assert_eq!(answers.len(), 1);
    assert!(answers[0].thing.key.ends_with(&name));
}

#[test]
fn a_likeness_is_offered_above_its_line_and_lifts_what_the_words_found() {
    let m = mind(NOTES);
    let key = |title: &str| m.state().things().into_iter().find(|t| t.title == title).unwrap().key;
    let ask = |question: &str, near: &[(String, f64)]| {
        let answers = m.state().answers(Scope::Project("atlas"), question, near, 0.65);
        answers.into_iter().map(|a| a.thing.title).collect::<Vec<_>>()
    };
    assert_eq!(ask("inspection", &[(key(NOTES[0]), 0.7), (key(NOTES[3]), 0.6)]), [NOTES[0]]);
    let (one, other) = (key(NOTES[1]), key(NOTES[5]));
    assert_eq!(ask("importer", &[(one.clone(), 0.5), (other.clone(), 0.8)])[0], NOTES[5]);
    assert_eq!(ask("importer", &[(one, 0.8), (other, 0.5)])[0], NOTES[1]);
    assert!(ask("inspection", &[("note:gone".into(), 0.99)]).is_empty(), "what is not held is not offered");
}

#[test]
fn the_same_things_and_question_give_the_same_order() {
    let m = mind(NOTES);
    let first = titles(&m, "importer client blue");
    assert!((0..20).all(|_| titles(&m, "importer client blue") == first));
}
