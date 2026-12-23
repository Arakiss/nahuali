//! What a failure says, without what is only of that one time.
//!
//! The same mistake is made with other names, other paths and other numbers
//! each time. Taken out, what is left is the same line, and two failures can
//! be told to be one. Taking them out is also what lets it be kept: an error
//! can repeat a password, a customer's address or the text of a file.

use crate::words;

/// What stands where something of that one time was.
const GAP: char = '…';
/// How much of the line is kept.
const LONGEST: usize = 180;
/// How many plain words it needs to say anything: `Exit code 1` does not.
const LEAST: usize = 3;

/// Words that say a line is the one about what went wrong.
const WRONG: &[&str] = &[
    "error",
    "fatal",
    "denied",
    "not found",
    "no such",
    "failed",
    "cannot",
    "can't",
    "unknown",
    "invalid",
    "refus",
    "blocked",
    "no matches",
    "not allowed",
    "unexpected",
];

/// The line of a failure that says what went wrong, with a gap for whatever
/// changes from one time to the next. None when it says nothing.
pub fn sign(text: &str) -> Option<String> {
    let text = without_colour(text);
    let lines = || text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with("Exit code"));
    let says = |line: &&str| {
        let line = line.to_lowercase();
        WRONG.iter().any(|w| line.contains(w))
    };
    // `PreToolUse:Bash hook error: …`: who refused it, and then why.
    let refused = lines().next().and_then(|line| line.split_once(" hook error: ")).map(|(_, why)| why);
    // Anything else a failed command printed is its own business.
    let line = refused.or_else(|| lines().find(says))?;
    let mut said = String::new();
    for word in unquoted(line).split_whitespace() {
        let word = plain(word);
        if word == GAP.to_string() && said.ends_with(GAP) {
            continue;
        }
        if said.chars().count() + word.chars().count() >= LONGEST {
            break;
        }
        if !said.is_empty() {
            said.push(' ');
        }
        said.push_str(&word);
    }
    let words = said.split(|c: char| !c.is_alphabetic()).filter(|w| w.chars().count() >= 3).count();
    (words >= LEAST).then_some(said)
}

/// Whether a failure is the one these words are about: all of them are in it.
pub fn is_about(words: &str, text: &str) -> bool {
    let wanted = words::terms(words);
    !wanted.is_empty() && wanted.is_subset(&words::terms(text))
}

fn without_colour(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next_if_eq(&'[').is_some() {
                while chars.next().is_some_and(|c| !c.is_ascii_alphabetic()) {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The line with whatever is between quotes left out. An apostrophe inside
/// a word quotes nothing.
fn unquoted(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let close = match chars[i] {
            '"' | '`' => chars[i],
            '\'' if i == 0 || !chars[i - 1].is_alphanumeric() => '\'',
            '«' => '»',
            '“' => '”',
            c => {
                out.push(c);
                i += 1;
                continue;
            }
        };
        out.push(GAP);
        match chars[i + 1..].iter().position(|c| *c == close) {
            Some(end) => i += end + 2,
            // Never closed: the rest is what was quoted.
            None => break,
        }
    }
    out
}

/// One word, or a gap when it is a name, a path, a number or a value.
fn plain(word: &str) -> String {
    let bare = word.trim_matches(|c: char| !c.is_alphanumeric() && !"$/~@…".contains(c));
    let of_this_time = bare.chars().any(|c| c.is_ascii_digit() || "$/\\@=~…{}<>*".contains(c))
        || bare.chars().count() > 24
        || bare.contains("::")
        || bare.trim_matches('.').contains('.')
        || bare.contains('_');
    if !of_this_time {
        return word.to_string();
    }
    let end: String = word.chars().rev().take_while(|c| ",;:.)".contains(*c)).collect();
    format!("{GAP}{}", end.chars().rev().collect::<String>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_mistake_with_other_names_is_one() {
        let one = sign("Exit code 128\nfatal: '/w/atlas/a1' already exists\n").unwrap();
        assert_eq!(one, "fatal: … already exists".to_string());
        assert_eq!(sign("fatal: '/w/borealis/x-9' already exists"), Some(one));
        assert_eq!(
            sign(
                "PreToolUse:Bash hook error: rm has a target nobody can verify (variable: $OUT2). Say it whole"
            ),
            sign(
                "PreToolUse:Bash hook error: rm has a target nobody can verify (variable: $S). Say it whole"
            ),
        );
        assert_eq!(
            sign("(eval):1: command not found: timeout"),
            sign("(eval):27: command not found: timeout"),
            "and where in the script it was does not matter"
        );
    }

    #[test]
    fn nothing_of_that_one_time_is_kept() {
        let said = sign(
            "error: login failed for ada@example.com with password=hunter2 at 10.0.0.7 token sk_live_abcdef 'Ada Lovelace'",
        )
        .unwrap();
        for secret in ["ada", "hunter2", "10.0", "sk_live", "Lovelace"] {
            assert!(!said.contains(secret), "{said}");
        }
        assert!(said.starts_with("error: login failed for …"), "{said}");
        let open = sign("error: could not parse the text \"my secret plan").unwrap();
        assert!(!open.contains("secret"), "a quote never closed: {open}");
    }

    #[test]
    fn the_line_that_says_what_went_wrong_is_the_one_kept() {
        let text = "Compiling atlas\nwarning about nothing\n\u{1b}[31merror\u{1b}[0m: the package has no such feature\nmore";
        assert_eq!(sign(text).unwrap(), "error: the package has no such feature");
        assert_eq!(sign("Bash hook error: Waiting here never ends").unwrap(), "Waiting here never ends");
        assert_eq!(sign("Exit code 1\nAda, the list of clients is ready"), None, "output is not an error");
        assert_eq!(sign("Exit code 1"), None);
        assert_eq!(sign("Exit code 1\n12"), None);
        assert_eq!(sign(""), None);
    }

    #[test]
    fn words_are_about_a_failure_when_all_of_them_are_in_it() {
        let text = "(eval):1: command not found: timeout";
        assert!(is_about("command not found timeout", text));
        assert!(!is_about("command not found gtimeout", text));
        assert!(!is_about("", text));
    }
}
