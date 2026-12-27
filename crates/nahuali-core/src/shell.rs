//! A command line read as what it is: a few simple commands, each a program
//! and its words.
//!
//! Enough of the shell's grammar to tell three things apart that a bag of
//! words cannot: what is done from what is only looked at (`git push` and
//! `grep push`), one command from the next (`git add . && git worktree
//! list` is not `worktree add`), and what is done from what is only written
//! down (a commit message, the body of a here-document, a script's text).
//! It runs nothing. The one thing it expands is a variable the same script
//! set to a plain text: `S=scripts/film.sh; "$S" cut` runs `film.sh`. A line
//! it cannot make sense of gives fewer words, never an error.

use std::collections::HashMap;

/// One simple command: the words of it that are its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Simple {
    /// The program first, then its words in order.
    pub words: Vec<String>,
    /// It only reads or prints: it changes nothing and starts nothing.
    pub looks: bool,
    /// It asks a program what it takes, and does nothing else.
    pub helps: bool,
}

/// Programs that only read or print. Talking to the memory is among them: it
/// is nobody's moment, unless a mark names it.
const LOOKS: &[&str] = &[
    "[",
    "[[",
    "awk",
    "basename",
    "bat",
    "cat",
    "cd",
    "cmp",
    "command",
    "comm",
    "cut",
    "date",
    "df",
    "diff",
    "dirname",
    "du",
    "echo",
    "egrep",
    "env",
    "export",
    "false",
    "fd",
    "fgrep",
    "file",
    "find",
    "for",
    "grep",
    "head",
    "jq",
    "less",
    "ls",
    "md5",
    "more",
    "nahuali",
    "nl",
    "od",
    "printf",
    "ps",
    "pwd",
    "readlink",
    "realpath",
    "rg",
    "sed",
    "seq",
    "set",
    "sha256sum",
    "shasum",
    "sleep",
    "sort",
    "stat",
    "strings",
    "tail",
    "test",
    "tr",
    "tree",
    "true",
    "type",
    "uniq",
    "wc",
    "which",
    "xxd",
    "yq",
];

/// Programs that change every file they are given. A tool that edits is
/// among them: what it is about to do is written `Edit PATH`.
const CHANGES: &[&str] = &[
    "apply_patch",
    "chmod",
    "edit",
    "emacs",
    "mkdir",
    "multiedit",
    "nano",
    "notebookedit",
    "nvim",
    "patch",
    "rm",
    "rmdir",
    "rsync",
    "sed",
    "tee",
    "touch",
    "trash",
    "truncate",
    "unlink",
    "vi",
    "vim",
    "write",
];

/// Programs that change the last thing they are given, and only read the rest.
const CHANGES_LAST: &[&str] = &["cp", "install", "ln"];

/// What `git` does to the files it is given.
const GIT_CHANGES: &[&str] = &["add", "mv", "rm"];

/// Verbs that ask and change nothing, whatever the program.
const ASKS: &[&str] = &["doctor", "info", "list", "ls", "ps", "status", "version", "whoami"];

/// Programs that run the script they are given.
const RUNS: &[&str] =
    &["bash", "bun", "bunx", "dash", "deno", "ksh", "node", "npx", "perl", "ruby", "sh", "uv", "uvx", "zsh"];

/// Programs that run the rest of their words as a command.
const LAUNCHES: &[&str] = &["caffeinate", "env", "nice", "time", "xargs"];

impl Simple {
    /// What this command is told to do: its verb, and the script or the verb
    /// behind each `run` (`bun run dev run -- bun run db:migrate`).
    pub fn verbs(&self) -> Vec<&str> {
        let mut words = self.words.iter().skip(1).map(String::as_str).filter(|w| !w.starts_with('-'));
        let mut verbs: Vec<&str> = words.next().into_iter().collect();
        let mut behind = verbs.first().is_some_and(|w| *w == "run");
        for word in words {
            if behind {
                verbs.push(word);
            }
            behind = word == "run";
        }
        verbs
    }

    /// Whether it only asks a program how things are: `tool status`.
    pub fn asks(&self) -> bool {
        let verb = self.words.iter().skip(1).find(|w| !w.starts_with('-'));
        let flag = |w: &String| matches!(w.as_str(), "-h" | "-V" | "--version");
        verb.is_some_and(|w| ASKS.contains(&w.as_str()) || w.starts_with("list_") || w.starts_with("get_"))
            || self.words.iter().skip(1).any(flag)
    }

    /// The files this command runs or changes, not those it only reads: a
    /// script that is given `packages/new/a.json` does nothing to it that can
    /// be known from here.
    pub fn acts_on(&self) -> Vec<&str> {
        let mut words = self.words.as_slice();
        while let Some((first, rest)) = words.split_first() {
            if !LAUNCHES.contains(&base(first)) {
                break;
            }
            // `nice -n 10 node a.mjs`: past its flags and their numbers.
            let own =
                rest.iter().take_while(|w| w.starts_with('-') || w.parse::<f64>().is_ok() || assigns(w));
            words = &rest[own.count()..];
        }
        let Some((first, rest)) = words.split_first() else { return Vec::new() };
        let mut on = vec![first.as_str()];
        if self.looks {
            return on;
        }
        let program = base(first).to_lowercase();
        let mut given = rest.iter().map(String::as_str).filter(|w| !w.starts_with('-'));
        match program.as_str() {
            "mv" => on.extend(given),
            "git" => {
                if rest.iter().any(|w| GIT_CHANGES.contains(&w.as_str())) {
                    on.extend(given);
                }
            }
            name if CHANGES.contains(&name) => on.extend(given),
            name if CHANGES_LAST.contains(&name) => on.extend(given.next_back()),
            name if RUNS.contains(&name) || name.starts_with("python") => {
                // `bun run film.ts`: the script is behind the verb.
                on.extend(given.find(|w| !matches!(*w, "run" | "test" | "x")));
            }
            _ => {}
        }
        on
    }
}

/// What `git` does when it changes nothing.
const GIT_LOOKS: &[&str] = &[
    "blame",
    "cat-file",
    "describe",
    "diff",
    "grep",
    "log",
    "ls-files",
    "ls-remote",
    "ls-tree",
    "merge-base",
    "reflog",
    "rev-list",
    "rev-parse",
    "shortlog",
    "show",
    "status",
];

/// Words the shell itself takes before a command.
const BEFORE: &[&str] =
    &["!", "{", "do", "elif", "else", "exec", "if", "nohup", "sudo", "then", "time", "until", "while"];

const SHELLS: &[&str] = &["bash", "dash", "ksh", "sh", "zsh"];

/// How deep a shell inside a shell is followed.
const DEEP: usize = 4;

#[derive(Clone, Debug, Default)]
struct Word {
    text: String,
    /// Quoted, and with a space in it: a text the command carries along.
    carried: bool,
}

/// What a script set its variables to.
type Vars = HashMap<String, String>;

/// A value longer than this is a text, not the name of something.
const VALUE: usize = 1024;

/// A word with the variables the script set put in their place.
fn expanded(word: &str, vars: &Vars) -> String {
    if vars.is_empty() || !word.contains('$') {
        return word.to_string();
    }
    let mut out = String::new();
    let mut rest = word;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let (name, left) = match after.strip_prefix('{').and_then(|a| a.split_once('}')) {
            Some((name, left)) => (name, left),
            None => {
                let end = after.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(after.len());
                after.split_at(end)
            }
        };
        match vars.get(name) {
            Some(value) => out.push_str(value),
            None => out.push_str(&rest[at..rest.len() - left.len()]),
        }
        rest = left;
    }
    out.push_str(rest);
    out
}

/// The simple commands of a line or a script, in order.
pub fn commands(script: &str) -> Vec<Simple> {
    let mut out = Vec::new();
    read(script, 0, &mut Vars::new(), &mut out);
    out
}

fn read(script: &str, deep: usize, vars: &mut Vars, out: &mut Vec<Simple>) {
    if deep > DEEP {
        return;
    }
    let text: Vec<char> = without_documents(script).chars().collect();
    let mut at = 0;
    while at < text.len() {
        at = list(&text, at, None, deep, vars, out);
    }
}

/// The base name of a program: `/usr/bin/git` is `git`.
fn base(word: &str) -> &str {
    word.rsplit('/').next().unwrap_or(word)
}

/// Whether a word sets a variable: `NAME=value`.
fn assigns(word: &str) -> bool {
    word.split_once('=').is_some_and(|(name, _)| {
        !name.is_empty()
            && !name.starts_with(|c: char| c.is_ascii_digit())
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    })
}

/// Take one simple command, already cut into words, and what it writes to.
fn finish(
    words: &mut Vec<Word>,
    writes: &mut Vec<String>,
    deep: usize,
    vars: &mut Vars,
    out: &mut Vec<Simple>,
) {
    for target in writes.drain(..) {
        out.push(Simple {
            words: vec!["write".to_string(), expanded(&target, vars)],
            looks: false,
            helps: false,
        });
    }
    let mut taken = std::mem::take(words);
    let skip = taken.iter().take_while(|w| BEFORE.contains(&w.text.as_str()) || assigns(&w.text)).count();
    let exports = taken.get(skip).is_some_and(|w| matches!(w.text.as_str(), "export" | "local" | "readonly"));
    for word in taken.iter().take(if exports { taken.len() } else { skip }) {
        if assigns(&word.text)
            && let Some((name, value)) = word.text.split_once('=')
        {
            let value = if value.len() > VALUE { String::new() } else { expanded(value, vars) };
            vars.insert(name.to_string(), if value.len() > VALUE { String::new() } else { value });
        }
    }
    taken.drain(..skip);
    for word in &mut taken {
        if !word.carried {
            word.text = expanded(&word.text, vars);
        }
    }
    // A shell given its script as a word runs it: the script is what is done.
    for (i, word) in taken.iter().enumerate() {
        let name = base(&word.text);
        let script = if SHELLS.contains(&name) {
            taken[i + 1..]
                .iter()
                .position(|w| w.text.starts_with('-') && !w.text.starts_with("--") && w.text.contains('c'))
                .and_then(|flag| taken.get(i + 1 + flag + 1))
        } else if i == 0 && matches!(name, "eval" | "ssh") {
            taken[1..].iter().find(|w| w.carried)
        } else {
            None
        };
        if let Some(script) = script {
            read(&script.text, deep + 1, vars, out);
        }
    }
    let own: Vec<String> = taken.into_iter().filter(|w| !w.carried).map(|w| w.text).collect();
    let Some(program) = own.first().map(|w| base(w).to_string()) else { return };
    let second = || {
        // `git -C DIR -c KEY=VALUE push`: the first word that is not a flag or its value.
        let mut rest = own[1..].iter();
        while let Some(word) = rest.next() {
            match word.as_str() {
                "-C" | "-c" => {
                    rest.next();
                }
                flag if flag.starts_with('-') => {}
                word => return Some(word.to_string()),
            }
        }
        None
    };
    let changes = |flags: &[&str]| own.iter().any(|w| flags.iter().any(|f| w.starts_with(f)));
    let looks = match program.as_str() {
        "git" => second().is_some_and(|verb| GIT_LOOKS.contains(&verb.as_str())),
        "sed" => !changes(&["-i", "--in-place"]),
        "find" => !changes(&["-delete", "-exec"]),
        name => LOOKS.contains(&name),
    };
    let helps = own.iter().skip(1).any(|w| w == "--help") || own.iter().skip(1).any(|w| w == "help");
    out.push(Simple { words: own, looks, helps });
}

/// Read commands from `at` until `end` closes them, or the text ends.
/// Returns where it stopped.
fn list(
    text: &[char],
    mut at: usize,
    end: Option<char>,
    deep: usize,
    vars: &mut Vars,
    out: &mut Vec<Simple>,
) -> usize {
    let mut words: Vec<Word> = Vec::new();
    let mut writes: Vec<String> = Vec::new();
    let mut word: Option<Word> = None;
    // The next word is where the output of this command goes.
    let mut into = false;
    macro_rules! close {
        () => {
            if let Some(done) = word.take() {
                if std::mem::take(&mut into) {
                    if !done.text.starts_with("/dev/") && !done.text.is_empty() {
                        writes.push(done.text);
                    }
                } else {
                    words.push(done);
                }
            }
        };
    }
    while at < text.len() {
        let c = text[at];
        if Some(c) == end {
            close!();
            finish(&mut words, &mut writes, deep, vars, out);
            return at + 1;
        }
        match c {
            '\\' => {
                match text.get(at + 1) {
                    // The line goes on.
                    Some('\n') => close!(),
                    Some(next) => word.get_or_insert_default().text.push(*next),
                    None => {}
                }
                at += 2;
                continue;
            }
            '\'' => {
                let close = text[at + 1..].iter().position(|c| *c == '\'').map_or(text.len(), |n| at + 1 + n);
                let inside: String = text[at + 1..close].iter().collect();
                let word = word.get_or_insert_default();
                word.carried |= inside.contains(char::is_whitespace);
                word.text.push_str(&inside);
                at = close + 1;
                continue;
            }
            '"' => {
                at = quoted(text, at + 1, word.get_or_insert_default(), deep, vars, out);
                continue;
            }
            '$' if text.get(at + 1) == Some(&'(') && text.get(at + 2) != Some(&'(') => {
                word.get_or_insert_default();
                at = list(text, at + 2, Some(')'), deep + 1, vars, out);
                continue;
            }
            '`' => {
                word.get_or_insert_default();
                at = list(text, at + 1, Some('`'), deep + 1, vars, out);
                continue;
            }
            '#' if word.is_none() => {
                at = text[at..].iter().position(|c| *c == '\n').map_or(text.len(), |n| at + n);
                continue;
            }
            '>' => {
                // `2>&1` goes to no file, and the 2 is no word.
                if word.as_ref().is_some_and(|w| w.text.chars().all(|c| c.is_ascii_digit())) {
                    word = None;
                }
                close!();
                while text.get(at + 1).is_some_and(|c| matches!(c, '>' | '|')) {
                    at += 1;
                }
                if text.get(at + 1) == Some(&'&') {
                    at += 2;
                    while text.get(at).is_some_and(|c| c.is_ascii_digit() || *c == '-') {
                        at += 1;
                    }
                    continue;
                }
                into = true;
            }
            ';' | '|' | '&' | '\n' | '(' | ')' => {
                close!();
                into = false;
                finish(&mut words, &mut writes, deep, vars, out);
            }
            c if c.is_whitespace() => close!(),
            c => word.get_or_insert_default().text.push(c),
        }
        at += 1;
    }
    close!();
    finish(&mut words, &mut writes, deep, vars, out);
    at
}

/// The inside of double quotes, from just after they open. A command
/// substituted in it is a command.
fn quoted(
    text: &[char],
    mut at: usize,
    word: &mut Word,
    deep: usize,
    vars: &mut Vars,
    out: &mut Vec<Simple>,
) -> usize {
    while at < text.len() {
        match text[at] {
            '"' => return at + 1,
            '\\' => {
                if let Some(next) = text.get(at + 1) {
                    word.text.push(*next);
                }
                at += 2;
            }
            '$' if text.get(at + 1) == Some(&'(') && text.get(at + 2) != Some(&'(') => {
                at = list(text, at + 2, Some(')'), deep + 1, vars, out);
            }
            c => {
                word.carried |= c.is_whitespace();
                word.text.push(c);
                at += 1;
            }
        }
    }
    at
}

/// A script without the bodies of its here-documents: they are something
/// written, not something done.
fn without_documents(script: &str) -> String {
    let mut out = String::new();
    let mut until: Option<String> = None;
    for line in script.lines() {
        if let Some(end) = &until {
            if line.trim() == end {
                until = None;
            }
            continue;
        }
        out.push_str(line);
        out.push('\n');
        if let Some(at) = line.find("<<") {
            let word: String = line[at + 2..]
                .trim_start_matches('-')
                .trim_start()
                .trim_start_matches(['\'', '"', '\\'])
                .chars()
                .take_while(|c| c.is_alphanumeric() || *c == '_')
                .collect();
            if !word.is_empty() && !line[at + 2..].starts_with('<') {
                until = Some(word);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(script: &str) -> Vec<String> {
        commands(script).into_iter().map(|c| c.words.join(" ")).collect()
    }

    fn done(script: &str) -> Vec<String> {
        commands(script).into_iter().filter(|c| !c.looks && !c.helps).map(|c| c.words.join(" ")).collect()
    }

    #[test]
    fn a_line_is_cut_into_its_simple_commands() {
        assert_eq!(said("git add . && git push; ls | wc -l"), ["git add .", "git push", "ls", "wc -l"]);
        assert_eq!(said("git add . \\\n  file.rs\ngit push"), ["git add . file.rs", "git push"]);
        assert_eq!(said("(cd x && make) & make test"), ["cd x", "make", "make test"]);
        assert_eq!(said("make # then git push"), ["make"]);
        assert_eq!(said(""), Vec::<String>::new());
    }

    #[test]
    fn what_a_command_carries_along_is_not_its_own() {
        assert_eq!(said("git commit -m \"fix git push\" -q"), ["git commit -m -q"]);
        assert_eq!(
            said("python3 - <<'EOF'\ngit push\nEOF\ngit status"),
            ["python3 - << EOF", "git status"].map(|s| s.replace("<< EOF", "<<EOF"))
        );
        assert_eq!(said("cp \"$SRC\" 'plain'"), ["cp $SRC plain"], "a quoted word without spaces is a word");
    }

    #[test]
    fn a_command_inside_another_is_a_command() {
        assert_eq!(said("URL=\"$(tool login ada)\" run"), ["tool login ada", "run"]);
        assert_eq!(said("X=`tool login` run"), ["tool login", "run"]);
        assert_eq!(said("bash -lc 'cd x && git push'"), ["cd x", "git push", "bash -lc"]);
        assert_eq!(said("docker exec db sh -c \"psql -f a.sql\""), ["psql -f a.sql", "docker exec db sh -c"]);
        assert_eq!(said("echo $((1 + 2))").len(), 2, "arithmetic is no command, and breaks nothing");
    }

    #[test]
    fn a_variable_the_script_set_is_what_it_was_set_to() {
        assert_eq!(done("S=\"$HOME/film.sh\"; \"$S\" cut"), ["$HOME/film.sh cut"]);
        assert_eq!(done("export D=out; A=${D}/a.mp4 && cp x $A"), ["cp x out/a.mp4"]);
        assert_eq!(done("run $NOBODY ${SET-x} $"), ["run $NOBODY ${SET-x} $"], "what is not known stays");
        assert_eq!(done("bash -c 'S=film.sh; $S cut'"), ["film.sh cut", "bash -c"]);
        let grows = format!("A=xxxxxxxx;{}run $A", "A=$A$A$A$A;".repeat(200));
        assert!(commands(&grows).iter().all(|c| c.words.iter().all(|w| w.len() < 8192)), "it stays small");
    }

    #[test]
    fn looking_is_not_doing() {
        assert!(done("ls packages; grep -rn push . | head; cat a.md; git -C x log; cd y").is_empty());
        assert_eq!(done("git -C x push && sed -i s/a/b/ f && find . -delete").len(), 3);
        assert!(done("tool up --help; tool help up").is_empty());
        assert_eq!(done("if test -e x; then make; fi"), ["make", "fi"]);
        assert_eq!(done("FOO=1 sudo make install"), ["make install"]);
    }

    #[test]
    fn a_file_written_to_is_written() {
        assert_eq!(done("cat a > pkg/new.json"), ["write pkg/new.json"]);
        assert_eq!(done("echo x >> log 2>&1"), ["write log"]);
        assert!(done("ls 2>/dev/null >/dev/null").is_empty());
    }

    #[test]
    fn a_line_cut_short_or_senseless_is_no_error() {
        for odd in
            ["\"", "'", "$(", "`", "a \\", "$(((", ">", "2>", "<<", "&&", "\"$(\"", "é'ñ", "a=\"$(b \"c"]
        {
            commands(odd);
        }
        let nested = "$(".repeat(5000);
        commands(&nested[..2000]);
    }
}
