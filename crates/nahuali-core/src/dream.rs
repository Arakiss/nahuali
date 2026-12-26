//! What a memory finds in itself when it goes over what it holds: a lesson
//! that a later one leaves out of date, lessons that say the same, a path
//! that may be gone.
//!
//! It finds and never rewrites. What is found is a doubt with its evidence,
//! and whoever reads it decides: a rule put together by a machine out of
//! others can say what none of them did, and then it is told as a lesson.

use std::collections::{BTreeMap, BTreeSet};

use crate::state::Lesson;
use crate::words;

/// Two lessons that name the same thing with another number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outgrown {
    pub older: String,
    pub newer: String,
    /// `gpt-6.2`, in the older one.
    pub was: String,
    /// `gpt-6.3`, in the newer one.
    pub is: String,
}

/// Every name with a version in a text, by what it is without the number:
/// `pkg@1.4.0` is `pkg@#`. Only a number with a point in it is a version; a
/// ticket, a date or a step has none, and two of those are two things.
fn versions(text: &str) -> BTreeMap<String, BTreeSet<String>> {
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for word in text.split(|c: char| !(c.is_alphanumeric() || "@.-_/:".contains(c))) {
        let word = word.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase();
        // A path or an address is not a name.
        if word.contains('/') || word.contains(':') || !word.starts_with(|c: char| c.is_alphabetic()) {
            continue;
        }
        let Some(from) = word.find(|c: char| c.is_ascii_digit()) else { continue };
        let number: String =
            word[from..].chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect::<String>();
        let number = number.trim_end_matches('.');
        let name = word[..from].trim_end_matches(|c: char| !c.is_alphanumeric());
        if !number.contains('.') || name.chars().filter(|c| c.is_alphabetic()).count() < 2 {
            continue;
        }
        let shape = format!("{}#{}", &word[..from], &word[from + number.len()..]);
        found.entry(shape).or_default().insert(word);
    }
    found
}

/// Whether what one lesson says can answer another: they are heard in the same
/// place. Two projects may well use two versions of one thing.
fn meets(older: &Lesson, newer: &Lesson) -> bool {
    older.everywhere || newer.everywhere || older.marks.project == newer.marks.project
}

/// The lessons that name a version a later lesson names with another number,
/// and no other lesson of its own time: what was told most comes first.
pub fn outgrown(lessons: &[&Lesson]) -> Vec<Outgrown> {
    let mut by_age: Vec<(&Lesson, _)> = lessons.iter().map(|l| (*l, versions(&l.rule))).collect();
    by_age.sort_by(|(a, _), (b, _)| (a.marks.at, &a.id).cmp(&(b.marks.at, &b.id)));
    let mut found: Vec<(u32, Outgrown)> = Vec::new();
    for (i, (older, had)) in by_age.iter().enumerate() {
        for (shape, was) in had {
            // The last that speaks of it says how it is now.
            let later = by_age[i + 1..].iter().rev().filter(|(l, _)| meets(older, l));
            let last = later.into_iter().find_map(|(l, has)| Some((*l, has.get(shape)?)));
            let Some((newer, has)) = last else { continue };
            let Some(is) = has.difference(was).next() else { continue };
            let was = was.iter().next().expect("a shape has a word").clone();
            found.push((
                older.shown,
                Outgrown { older: older.id.clone(), newer: newer.id.clone(), was, is: is.clone() },
            ));
            break;
        }
    }
    found.sort_by_key(|(shown, _)| std::cmp::Reverse(*shown));
    found.into_iter().map(|(_, one)| one).collect()
}

/// How alike two lessons are by their words, from 0 to 1, for every pair
/// that shares some: a rare word counts more. For a memory with no model.
pub fn by_words(lessons: &[&Lesson]) -> Vec<(String, String, f64)> {
    let held: Vec<BTreeSet<String>> = lessons.iter().map(|l| words::terms(&l.rule)).collect();
    let mut often: BTreeMap<&str, usize> = BTreeMap::new();
    for word in held.iter().flatten() {
        *often.entry(word).or_default() += 1;
    }
    #[allow(clippy::cast_precision_loss)]
    let weight = |word: &str| (1.0 + lessons.len() as f64 / often[word] as f64).ln().powi(2);
    let long: Vec<f64> = held.iter().map(|h| h.iter().map(|w| weight(w)).sum::<f64>().sqrt()).collect();
    let mut pairs = Vec::new();
    for i in 0..lessons.len() {
        for j in i + 1..lessons.len() {
            let shared: f64 = held[i].intersection(&held[j]).map(|w| weight(w)).sum();
            if shared > 0.0 {
                pairs.push((lessons[i].id.clone(), lessons[j].id.clone(), shared / (long[i] * long[j])));
            }
        }
    }
    pairs
}

/// What says the same is close in meaning and shares its rare words too. By
/// meaning alone, lessons about one thing come before those that say one thing.
pub fn joined(
    meaning: &[(String, String, f64)],
    words: &[(String, String, f64)],
) -> Vec<(String, String, f64)> {
    let shared: BTreeMap<(&str, &str), f64> = words
        .iter()
        .flat_map(|(a, b, share)| [((a.as_str(), b.as_str()), *share), ((b.as_str(), a.as_str()), *share)])
        .collect();
    let share = |a: &str, b: &str| shared.get(&(a, b)).copied().unwrap_or(0.0);
    meaning.iter().map(|(a, b, alike)| (a.clone(), b.clone(), alike + share(a, b) / 2.0)).collect()
}

/// The most that are gathered at once: more is not read.
const TOGETHER: usize = 8;

/// The lessons that may say the same, in groups: around the one that is
/// alike to the most others, those alike to it. A lesson is in one group.
/// Never one alike to one that is alike to another: that way everything ends
/// up in the same group.
pub fn gather(pairs: &[(String, String, f64)], line: f64) -> Vec<Vec<String>> {
    let mut near: BTreeMap<&str, Vec<(&str, f64)>> = BTreeMap::new();
    for (a, b, alike) in pairs.iter().filter(|(a, b, alike)| a != b && *alike >= line) {
        near.entry(a).or_default().push((b, *alike));
        near.entry(b).or_default().push((a, *alike));
    }
    let mut groups = Vec::new();
    let mut taken: BTreeSet<&str> = BTreeSet::new();
    loop {
        let free = |of: &[(&str, f64)]| of.iter().filter(|(n, _)| !taken.contains(n)).count();
        let most = near
            .iter()
            .filter(|(name, of)| !taken.contains(*name) && free(of) > 0)
            .max_by_key(|(name, of)| (free(of), std::cmp::Reverse(**name)));
        let Some((name, of)) = most else { return groups };
        let mut others: Vec<(&str, f64)> = of.iter().filter(|(n, _)| !taken.contains(n)).copied().collect();
        others.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0)));
        let group: Vec<&str> =
            std::iter::once(*name).chain(others.into_iter().map(|(n, _)| n)).take(TOGETHER).collect();
        taken.extend(&group);
        groups.push(group.into_iter().map(str::to_string).collect());
    }
}

/// The whole paths a text names, as `/w/tools/draw.sh` or `~/tools/draw.sh`.
/// Not one with a gap to fill, nor one of a place that is always emptied.
pub fn paths(text: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    for word in text.split(|c: char| c.is_whitespace() || "`'\"()[],;«»“”".contains(c)) {
        let word = word.trim_end_matches(['.', ':', '!', '?']);
        let whole = word.starts_with("~/") || (word.starts_with('/') && word[1..].contains('/'));
        let gap = word.contains(['<', '>', '*', '$', '{', '…', '|', '=', '\\'])
            || word.split('/').any(|part| part.len() == 1 && part.chars().all(char::is_uppercase))
            || word.contains("...")
            || word.contains("//");
        let passing = ["/tmp/", "/private/", "/var/", "/dev/", "/proc/"].iter().any(|p| word.starts_with(p));
        if whole && !gap && !passing && !found.iter().any(|f| f == word) {
            found.push(word.to_string());
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::{Actor, Sure};
    use crate::state::Marks;
    use crate::time::Time;

    fn lesson(id: &str, at: u64, rule: &str) -> Lesson {
        Lesson {
            id: id.into(),
            rule: rule.into(),
            moment: "before drawing".into(),
            when: Vec::new(),
            fails: Vec::new(),
            everywhere: false,
            stop: false,
            marks: Marks {
                who: Actor::Agent("builder".into()),
                sure: Sure::Claimed,
                at: Time(at),
                commit: None,
                project: "atlas".into(),
                private: false,
                person: None,
                mine: false,
                session: None,
            },
            retired: None,
            shown: 0,
            last_shown: None,
            stopped: 0,
            sessions: BTreeMap::new(),
        }
    }

    #[test]
    fn a_name_with_a_later_number_leaves_the_older_lesson_in_doubt() {
        let old = lesson("old", 1, "Draw with `painter-6.2-pro`, always.");
        let new = lesson("new", 9, "Use painter-6.3-pro instead of painter-6.2-pro.");
        let found = outgrown(&[&new, &old]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].older.as_str(), found[0].newer.as_str()), ("old", "new"));
        assert_eq!((found[0].was.as_str(), found[0].is.as_str()), ("painter-6.2-pro", "painter-6.3-pro"));

        let same = lesson("same", 12, "painter-6.2-pro draws hands badly");
        assert!(outgrown(&[&old, &same]).is_empty(), "the same number");
        let other = lesson("other", 12, "sculptor-6.3-pro needs a mesh");
        assert!(outgrown(&[&old, &other]).is_empty(), "another name");

        let mut away = lesson("away", 14, "painter-6.4-pro is what we use");
        away.marks.project = "borealis".into();
        assert!(outgrown(&[&old, &away]).is_empty(), "another project may use another one");
        let mut wide = old.clone();
        wide.everywhere = true;
        assert_eq!(outgrown(&[&wide, &away]).len(), 1, "what is for all of them is in doubt in all");
    }

    #[test]
    fn a_ticket_a_date_or_a_step_is_not_a_version() {
        let a = lesson("a", 1, "AB#2210 of 28-nov-2026: step-3 took 1.5 s, see /w/v1.2/x and v1.2");
        let b = lesson("b", 2, "AB#2213 of 29-nov-2026: step-4 took 1.7 s, see /w/v1.3/x and v1.3");
        assert!(outgrown(&[&a, &b]).is_empty(), "{:?}", versions(&a.rule));
    }

    #[test]
    fn lessons_alike_to_one_are_gathered_and_not_those_alike_to_those() {
        let pair = |a: &str, b: &str, alike| (a.to_string(), b.to_string(), alike);
        let pairs = [
            pair("a", "b", 0.9),
            pair("a", "c", 0.86),
            pair("c", "d", 0.85),
            pair("e", "f", 0.95),
            pair("e", "a", 0.4),
        ];
        assert_eq!(gather(&pairs, 0.8), [vec!["a", "b", "c"], vec!["e", "f"]]);
        assert!(gather(&pairs, 0.99).is_empty());
    }

    #[test]
    fn the_same_said_in_nearly_the_same_words_is_alike() {
        let a = lesson("a", 1, "Never stop to ask before a local change");
        let b = lesson("b", 2, "Before a local change, never stop and ask the person");
        let c = lesson("c", 3, "Export the drawing in both themes");
        let pairs = by_words(&[&a, &b, &c]);
        let of = |x: &str, y: &str| pairs.iter().find(|p| p.0 == x && p.1 == y).map_or(0.0, |p| p.2);
        assert!(of("a", "b") > 0.5 && of("a", "c") < 0.3, "{pairs:?}");
    }

    #[test]
    fn only_a_whole_path_without_a_gap_is_one() {
        let text =
            "Run `~/tools/draw.sh` on /w/atlas/map.txt, not /tmp/x/y; /w/<name>/a, ~/v/X, a/b and /home.";
        assert_eq!(paths(text), ["~/tools/draw.sh", "/w/atlas/map.txt"]);
    }
}
