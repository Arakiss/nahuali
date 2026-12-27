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

/// Whether a mark is the name of a file or a folder.
fn is_file(mark: &str) -> bool {
    mark.contains(['/', '.'])
}

/// Whether a mark is one plain word, which says little by itself: `bun` and
/// `wait` are, `db:migrate` and `board-pdf` are names somebody gave.
pub fn is_plain(mark: &str) -> bool {
    let mark = mark.trim().trim_start_matches('-');
    !mark.is_empty() && mark.chars().all(char::is_alphanumeric)
}

/// Whether a command is the moment that a mark of one word stands for.
///
/// One word says little: `bun` is in every command that runs it, and
/// `packages/atlas` in every command that reads from there. So a file counts
/// when it is run or changed. Any other name counts when it is what is done:
/// the program, its verb, a flag, or a file that goes by it and is run or
/// changed. And a plain word needs another one of the moment in the same
/// command, for it is seldom the name of one thing only.
fn alone(written: &str, mark: &str, moment: &str, command: &Simple) -> bool {
    let on = command.acts_on();
    if is_file(written) {
        return on.iter().any(|on| names(&bare(on), mark));
    }
    let is = |word: &str| names(bare(word).rsplit('/').next().unwrap_or_default(), mark);
    // `scripts/preflight.sh`, `CHANGELOG.md`: a file that goes by that name.
    if !command.asks() && on.iter().any(|word| is_file(word) && is(word)) {
        return true;
    }
    let program = on.first().is_some_and(|word| is(word));
    let verbs = command.verbs();
    let verb = verbs.iter().any(|w| is(w));
    // `tool status` is nobody's moment, unless the mark is `status`.
    if (command.looks && !program) || (command.asks() && !verb) {
        return false;
    }
    let mut own = command.words.iter().skip(1).filter(|w| w.starts_with('-'));
    if !(program || verb || own.any(|w| is(w))) {
        return false;
    }
    if !is_plain(written) {
        return true;
    }
    let own = sequence(mark);
    let wanted = terms(moment);
    // The folders a command works in say nothing of what it does.
    let said: Vec<&str> = command.words.iter().map(String::as_str).filter(|w| !w.contains('/')).collect();
    sequence(&said.join(" ")).iter().any(|word| !own.contains(word) && wanted.contains(word))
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

    fn has(&self, entry: &str, moment: &str) -> bool {
        let mark: Vec<String> = entry.split_whitespace().map(bare).filter(|w| !w.is_empty()).collect();
        if let ([one], false) = (mark.as_slice(), self.asked) {
            return self.commands.iter().any(|command| alone(entry, one, moment, command));
        }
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
        return when.iter().find(|entry| doing.has(entry, moment)).map(|entry| vec![entry.clone()]);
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
        marks("up", &[when.to_string()], &Doing::command(command)).is_some()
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
    fn a_file_is_a_moment_when_it_is_run_or_changed() {
        for does in [
            "vim packages/maps/a.json",
            "Edit /w/atlas/packages/maps/a.json",
            "sed -i s/a/b/ packages/maps/a.json",
            "echo x > packages/maps/a.json",
            "cp draft.json packages/maps/a.json",
            "git add docs packages/maps",
            "nice -n 10 bun test packages/maps",
            "bash packages/maps/build.sh",
            "python3 -B packages/maps/check.py --all",
        ] {
            assert!(mark("packages/maps", does), "{does}");
        }
        for reads in [
            "python3 show.py packages/maps/a.json",
            "node draw.mjs ../side/packages/maps/a.json out.png",
            "cp packages/maps/a.json /tmp/a.json",
            "lsof +D packages/maps",
        ] {
            assert!(!mark("packages/maps", reads), "{reads}");
        }
    }

    #[test]
    fn a_plain_word_needs_another_of_its_moment() {
        let told = |when: &str, moment: &str, command: &str| {
            marks(moment, &[when.to_string()], &Doing::command(command)).is_some()
        };
        let moment = "before updating the dependencies with install";
        assert!(told("bun", moment, "bun install"));
        for other in ["bun test", "bun run draw", "bun /srv/install/draw.ts"] {
            assert!(!told("bun", moment, other), "{other}");
        }
        assert!(told("detach", "before a checkout in a worktree", "git checkout --detach 1a2b3c"));
        // A name that somebody gave is enough by itself.
        assert!(told("db:migrate", "x", "bun run dev run -- bun run db:migrate"));
        assert!(told("board-pdf", "x", "bun tools/board-pdf.ts board.json"));
        assert!(told("CHANGELOG", "x", "vim CHANGELOG.md"));
        assert!(!told("map-tool", "x", "map-tool status"), "asking how it is does nothing");
        assert!(!told("map-tool", "x", "map-tool --version"));
        assert!(told("map-tool", "x", "map-tool draw"));
        // Whoever asks in words is answered as before.
        assert!(marks(moment, &["bun".into()], &Doing::said("run bun")).is_some());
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
            "migrate status",
            "git commit -m \"migrate the last table\"",
            "WHERE=/srv/migrate make test",
        ] {
            assert!(!mark("migrate", looks), "{looks}");
        }
        for does in ["cd x && ./migrate up", "URL=\"$(migrate up)\" make", "bash -c 'migrate up'"] {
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
