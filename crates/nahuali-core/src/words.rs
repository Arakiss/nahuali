//! How a lesson's moment is recognised in what someone is about to do.
//!
//! No model is asked. Both texts become sets of plain terms, and a lesson
//! applies when the terms that mark its moment are all there. That makes
//! the answer the same every time, fast enough to run before every command,
//! and explainable: a lesson that is shown says which terms brought it.
//!
//! It is strict on purpose. A lesson that does not clearly belong to the
//! act is not shown, and "no lesson applies" is a correct answer.

use std::collections::BTreeSet;

use crate::shell::{self, Simple};

/// Words that mark nothing, in English and Spanish.
const STOP: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "before", "after", "by", "do", "for", "from", "in", "into",
    "is", "it", "its", "not", "of", "on", "or", "own", "that", "the", "their", "then", "this", "to", "when",
    "with", "you", "your", "al", "antes", "con", "de", "del", "el", "en", "es", "la", "las", "lo", "los",
    "no", "para", "por", "que", "se", "su", "un", "una", "y",
];

fn fold(c: char) -> char {
    match c {
        'á' | 'à' | 'ä' | 'â' => 'a',
        'é' | 'è' | 'ë' | 'ê' => 'e',
        'í' | 'ì' | 'ï' | 'î' => 'i',
        'ó' | 'ò' | 'ö' | 'ô' => 'o',
        'ú' | 'ù' | 'ü' | 'û' => 'u',
        'ñ' => 'n',
        other => other,
    }
}

/// The root of a word, roughly: `worktrees`, `spawning` and `pushed` become
/// `worktree`, `spawn` and `push`. Crude, and the same on both sides.
fn root(word: &str) -> String {
    for (ending, least) in [("ing", 4), ("ed", 4), ("s", 3)] {
        if let Some(stem) = word.strip_suffix(ending)
            && stem.chars().count() >= least
        {
            // `pushes` and `boxes` lose their whole ending; `worktrees` only its s.
            let hissing = ["sse", "she", "che", "xe", "ze"].iter().any(|h| stem.ends_with(h));
            return if ending == "s" && hissing {
                stem[..stem.len() - 1].to_string()
            } else {
                stem.to_string()
            };
        }
    }
    word.to_string()
}

/// The terms of a text, in the order they stand: lower case, accents
/// folded, split at anything that is not a letter or a digit, without the
/// words that mark nothing.
pub fn sequence(text: &str) -> Vec<String> {
    let folded: String = text.to_lowercase().chars().map(fold).collect();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w))
        .map(root)
        .filter(|w| !w.is_empty())
        .collect()
}

/// Words a question is made of and that say nothing of what it is about.
const ASKING: &[&str] = &[
    "about", "am", "any", "can", "could", "did", "does", "had", "has", "have", "how", "i", "if", "me", "my",
    "should", "so", "some", "than", "there", "these", "they", "those", "was", "we", "were", "what", "where",
    "which", "who", "whom", "why", "will", "would", "como", "cual", "cuales", "cuando", "cuanto", "cuantos",
    "donde", "esta", "este", "esto", "fue", "ha", "hay", "he", "hemos", "me", "mi", "o", "pero", "porque",
    "quien", "si", "sin", "sobre", "son", "sus", "tiene", "ya",
];

/// The terms a text is searched by, in the order they stand: those of
/// [`sequence`], without the ones a question is only asked with.
pub fn searched(text: &str) -> Vec<String> {
    asked(text).into_iter().map(|(term, _)| term).collect()
}

/// The terms a question asks for, each with the word it came from.
pub fn asked(text: &str) -> Vec<(String, String)> {
    let folded: String = text.to_lowercase().chars().map(fold).collect();
    folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !STOP.contains(w) && !ASKING.contains(w))
        .map(|w| (light(w), w.to_string()))
        .collect()
}

/// The root of a word of a question or of a text, in English and Spanish,
/// roughly and the same on both sides: `decisiones` and `decision`,
/// `graduated` and `graduate`, `publicada` and `publicar`.
fn light(word: &str) -> String {
    if !word.is_ascii() || word.len() < 4 || word.bytes().any(|b| b.is_ascii_digit()) {
        return word.to_string();
    }
    let mut stem = word;
    if let Some(one) = stem.strip_suffix("ies").filter(|s| s.len() >= 3) {
        return format!("{one}i");
    }
    if let Some(one) = stem.strip_suffix('s').filter(|s| s.len() >= 3 && !s.ends_with('s')) {
        stem = one;
    }
    for ending in ENDINGS {
        if let Some(rest) = stem.strip_suffix(ending).filter(|s| s.len() >= 4) {
            stem = rest;
            break;
        }
    }
    while stem.len() > 3 && stem.ends_with(['a', 'e', 'o']) {
        stem = &stem[..stem.len() - 1];
    }
    // `planning` and `plan`, `stopped` and `stop`.
    let b = stem.as_bytes();
    if b.len() > 4 && b[b.len() - 1] == b[b.len() - 2] {
        stem = &stem[..stem.len() - 1];
    }
    match stem.strip_suffix('y').filter(|s| s.len() >= 3) {
        Some(rest) => format!("{rest}i"),
        None => stem.to_string(),
    }
}

/// What verbs and the names made of them end in, the longest first.
const ENDINGS: &[&str] = &[
    "acione", "acion", "ation", "iendo", "ieron", "aban", "ando", "aron", "aba", "ado", "ada", "ian", "ido",
    "ida", "ing", "an", "ed", "ar", "er", "ir", "ly",
];

/// The terms of a text, as a set.
pub fn terms(text: &str) -> BTreeSet<String> {
    sequence(text).into_iter().collect()
}

/// How far apart the words of one mark may stand: a command is a few
/// words, and a script of two hundred lines has every word somewhere.
const SPAN: usize = 8;

/// The most terms of `wanted` that stand within `span` terms of each other
/// in `doing`, and which they are.
fn together(wanted: &BTreeSet<String>, doing: &[String], span: usize) -> Vec<String> {
    let mut best: Vec<String> = Vec::new();
    for start in 0..doing.len() {
        if !wanted.contains(&doing[start]) {
            continue;
        }
        let window = &doing[start..doing.len().min(start + span)];
        let found: BTreeSet<&String> = window.iter().filter(|term| wanted.contains(*term)).collect();
        if found.len() > best.len() {
            best = found.into_iter().cloned().collect();
        }
    }
    best
}

/// How many other words may stand between two words of a mark: `push
/// origin main --force` is still "push --force". Flags do not count.
const GAP: usize = 2;

/// What stands on either side of a name inside a longer word: the parts of
/// a path, of `key=value`, of `name@version`.
const EDGE: [char; 6] = ['/', ':', '=', '@', ',', ' '];

/// A word of a mark or of a command, ready to be compared: lower case,
/// accents folded, without the dashes of a flag or the slash that ends a
/// folder.
fn bare(word: &str) -> String {
    let folded: String = word.to_lowercase().chars().map(fold).collect();
    folded.trim_start_matches('-').trim_end_matches('/').to_string()
}

/// Whether a word of a command is, or names, a word of a mark: `es.json` is
/// in `i18n/es.json` and not in `files.json`; `preflight` is in
/// `scripts/preflight.sh` and not in `preflights`.
fn names(word: &str, mark: &str) -> bool {
    word.match_indices(mark).any(|(at, _)| {
        let (before, after) = (&word[..at], &word[at + mark.len()..]);
        before.chars().next_back().is_none_or(|c| EDGE.contains(&c))
            && after.chars().next().is_none_or(|c| c == '.' || EDGE.contains(&c))
    })
}

/// Whether the words of a mark stand in one simple command in their order,
/// each within a few words of the one before.
fn in_order(mark: &[String], command: &Simple) -> bool {
    let Some((first, rest)) = mark.split_first() else { return false };
    let words: Vec<String> = command.words.iter().map(|w| bare(w)).collect();
    words.iter().enumerate().filter(|(_, word)| names(word, first)).any(|(start, _)| {
        // A command that only looks is a moment when the mark names it.
        if command.looks && start != 0 {
            return false;
        }
        let mut at = start;
        rest.iter().all(|wanted| {
            let mut between = 0;
            for next in at + 1..words.len() {
                if names(&words[next], wanted) {
                    at = next;
                    return true;
                }
                between += usize::from(!command.words[next].starts_with('-'));
                if between > GAP {
                    return false;
                }
            }
            false
        })
    })
}

/// What someone is about to do.
#[derive(Clone, Debug)]
pub struct Doing {
    commands: Vec<Simple>,
    /// The terms of what is done, in order.
    terms: Vec<String>,
    /// It was said in words by someone who asks, not taken from a command.
    asked: bool,
}

impl Doing {
    /// A command about to run. Only what it does counts: not what it looks
    /// at, nor the texts it carries along.
    pub fn command(line: &str) -> Self {
        let commands: Vec<Simple> = shell::commands(line).into_iter().filter(|c| !c.helps).collect();
        let done: Vec<&str> =
            commands.iter().filter(|c| !c.looks).flat_map(|c| c.words.iter().map(String::as_str)).collect();
        let terms = sequence(&done.join(" "));
        Self { commands, terms, asked: false }
    }

    /// What someone says they are about to do, a command or a sentence, and
    /// asks about: every word of it counts.
    pub fn said(text: &str) -> Self {
        Self { commands: shell::commands(text), terms: sequence(text), asked: true }
    }

    fn has(&self, entry: &str) -> bool {
        let mark: Vec<String> = entry.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
        if self.commands.iter().any(|command| in_order(&mark, command)) {
            return true;
        }
        // In a sentence the words of a mark stand as words do.
        self.asked && {
            let phrase = sequence(entry);
            !phrase.is_empty() && self.terms.windows(phrase.len()).any(|near| near == phrase)
        }
    }
}

/// Whether a moment is in what is about to be done, and by which words.
///
/// With `when` given, one entry is enough: its words have to be in one
/// simple command, whole, in their order and almost next to each other.
/// Without it, the moment's own words are used: most of them have to be
/// there, near each other in any order, and never fewer than two unless it
/// has only one.
pub fn marks(moment: &str, when: &[String], doing: &Doing) -> Option<Vec<String>> {
    if !when.is_empty() {
        return when.iter().find(|entry| doing.has(entry)).map(|entry| vec![entry.clone()]);
    }
    let wanted = terms(moment);
    if wanted.is_empty() {
        return None;
    }
    let found = together(&wanted, &doing.terms, SPAN.max(wanted.len() * 3));
    let needed = (wanted.len() * 3).div_ceil(5).max(2).min(wanted.len());
    (found.len() >= needed).then_some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(text: &str) -> Vec<String> {
        terms(text).into_iter().collect()
    }

    #[test]
    fn a_text_becomes_its_plain_terms() {
        assert_eq!(set("Before spawning agents in their own worktrees"), ["agent", "spawn", "worktree"]);
        assert_eq!(
            set("git worktree add ../atlas-side -b side"),
            ["add", "atla", "b", "git", "side", "worktree"]
        );
        // `atlas` loses its s: crude, and the same on both sides, so it still meets itself.
        assert_eq!(set("La decisión sobre el importador"), ["decision", "importador", "sobre"]);
        assert!(terms("the of and").is_empty());
    }

    /// Whether a mark is in a command about to run.
    fn mark(when: &str, command: &str) -> bool {
        marks("x", &[when.to_string()], &Doing::command(command)).is_some()
    }

    #[test]
    fn an_entry_of_when_needs_all_of_its_words() {
        let doing = Doing::command("git worktree add ../side -b side");
        let when = vec!["worktree add".to_string(), "spawn agent".to_string()];
        assert_eq!(marks("whatever", &when, &doing), Some(vec!["worktree add".to_string()]));
        assert!(!mark("worktree add", "git worktree list"), "half an entry is not the moment");
        assert_eq!(
            marks("worktree list", &when, &Doing::command("git worktree list")),
            None,
            "with when given, the moment's words are not used"
        );
    }

    #[test]
    fn a_mark_is_whole_words_and_not_their_roots() {
        assert!(mark("es.json", "vim src/i18n/es.json"));
        assert!(!mark("es.json", "vim package.json"), "the short word counts too");
        assert!(!mark("packages/", "vim package.json"));
        assert!(mark("packages/", "mkdir packages/new"));
        assert!(mark("preflight", "./scripts/preflight.sh pr.md"), "a script goes by its name");
        assert!(!mark("codex-image", "cp ~/.codex/generated_images/a.png b.png"));
        assert!(!mark("bun", "rm -rf cache/bun-install"));
        assert!(mark("MIGRATE", "./migrate up"), "case does not matter");
    }

    #[test]
    fn a_mark_is_a_phrase_in_its_order_and_almost_unbroken() {
        assert!(mark("cargo install", "PATH=x cargo install --path crates/cli --locked"));
        assert!(!mark("cargo install", "vim Cargo.toml && npm install"));
        assert!(mark("push force", "git push origin main --force"));
        assert!(mark("push --force", "git push origin main --force"));
        assert!(mark("git push", "git -C ../side push -u origin side"));
        assert!(!mark("push force", "git push one two three --force"));
        assert!(
            !mark("worktree add", "git add . && git worktree prune"),
            "the other way round is another phrase"
        );
        assert!(!mark("git add", "git worktree prune; make add"), "two commands are not one");
        assert!(!mark("the", "anything at all"));
    }

    #[test]
    fn looking_at_a_word_is_not_its_moment() {
        for looks in [
            "grep -rn migrate crates/",
            "ls migrate && cat migrate.md",
            "git log --grep migrate",
            "echo \"then migrate\"",
            "migrate --help",
            "git commit -m \"migrate the last table\"",
            "WHERE=/srv/migrate make test",
        ] {
            assert!(!mark("migrate", looks), "{looks}");
        }
        for does in ["cd x && ./migrate up", "URL=\"$(migrate status)\" make", "bash -c 'migrate up'"] {
            assert!(mark("migrate", does), "{does}");
        }
        assert!(mark("git log", "git log -1"), "a mark that names what looks means it");
        assert!(mark("packages/", "cat a.json > packages/new/package.json"), "writing is doing");
    }

    #[test]
    fn without_when_most_of_the_moment_has_to_be_there() {
        let moment = "before building in more than two worktrees";
        let said = |text: &str| marks(moment, &[], &Doing::said(text)).is_some();
        assert!(said("cargo build in the third worktree, more to come"));
        assert!(!said("cargo build"), "one word in five is not the moment");
        assert!(!said(&format!("cargo build {} more worktree", "then run tests again and again ".repeat(6))));
        assert!(
            marks("deploying", &[], &Doing::command("deploy production")).is_some(),
            "a moment of one word needs that word"
        );
        assert!(marks("deploying", &[], &Doing::command("cat deploy.md")).is_none());
        assert!(
            marks("the", &[], &Doing::said("anything")).is_none(),
            "a moment that marks nothing matches nothing"
        );
    }

    #[test]
    fn whoever_asks_may_ask_in_a_sentence() {
        let when = ["worktree add".to_string()];
        assert!(marks("x", &when, &Doing::said("I'm about to run git worktree add for the side")).is_some());
        assert!(marks("x", &when, &Doing::said("git worktree add ../side")).is_some());
        assert!(marks("x", &when, &Doing::said("add a worktree")).is_none());
    }

    #[test]
    fn the_forms_of_a_word_have_one_root() {
        for forms in [
            &["cortan", "cortaban", "cortar", "cortado", "corta", "cortaron"][..],
            &["publicar", "publicada", "publicado", "publica", "publicando"],
            &["decision", "decisión", "decisions"],
            &["migracion", "migraciones", "migración"],
            &["graduate", "graduated", "graduates"],
            &["plan", "plans"],
            &["stopping", "stopped"],
            &["city", "cities"],
        ] {
            let roots: BTreeSet<String> = forms.iter().flat_map(|f| searched(f)).collect();
            assert_eq!(roots.len(), 1, "one_root: {forms:?} {roots:?}");
        }
        assert_ne!(searched("291485"), searched("291486"), "a number is itself");
    }
}
