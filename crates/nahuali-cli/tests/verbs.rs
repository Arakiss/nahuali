//! The command as an agent meets it: run for real, on a memory of its own.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A memory and a working directory of their own, gone when the test ends.
struct Desk {
    root: PathBuf,
    /// Whether its keeper tells meaning, with a stand-in for the model in
    /// which a few words are known to say the same.
    meaning: bool,
}

impl Desk {
    fn new(name: &str) -> Self {
        let root = std::env::temp_dir().join(format!("nahuali-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("work")).unwrap();
        Self { root, meaning: false }
    }

    fn with_meaning(name: &str) -> Self {
        let mut desk = Self::new(name);
        desk.meaning = true;
        desk
    }

    fn home(&self) -> PathBuf {
        self.root.join("memory")
    }

    fn command(&self, dir: &Path) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_nahuali"));
        // A keeper nobody stops leaves by itself soon after the test.
        c.current_dir(dir).env("NAHUALI_HOME", self.home()).env("NAHUALI_IDLE_SECS", "20");
        c.env("NAHUALI_MEANING", if self.meaning { "test" } else { "off" }).env("NAHUALI_NEAR", "0.3");
        for marker in [
            "CLAUDECODE",
            "CODEX_SANDBOX",
            "CODEX_THREAD_ID",
            "ANTIGRAVITY_AGENT",
            "ANTIGRAVITY_CONVERSATION_ID",
            "CURSOR_AGENT",
            "CURSOR_TRACE_ID",
            "CURSOR_CONVERSATION_ID",
        ] {
            c.env_remove(marker);
        }
        c.env_remove("NAHUALI_ACTOR").env_remove("NAHUALI_PROJECT").env_remove("NAHUALI_PERSON");
        c.env_remove("NAHUALI_SESSION").env_remove("CLAUDE_CODE_SESSION_ID");
        c.env_remove("NAHUALI_USAGE");
        c.stdin(std::process::Stdio::null());
        c
    }

    /// Run with `input` on standard input, as a tool that runs agents would.
    fn feed(&self, args: &[&str], input: &str) -> Said {
        use std::io::Write;
        let mut child = self
            .command(&self.root.join("work"))
            .env("NAHUALI_ACTOR", "builder")
            .env("NAHUALI_PROJECT", "atlas")
            .env("HOME", &self.root)
            .args(args)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        Said::of(child.wait_with_output().unwrap())
    }

    /// What a tool says before a command runs, and what the hook answers.
    fn before(&self, session: &str, command: &str) -> serde_json::Value {
        let input = serde_json::json!({
            "session_id": session, "cwd": self.root.join("work"), "tool_name": "Bash", "tool_input": { "command": command },
        });
        let out = self.feed(&["hook", "pre-tool"], &input.to_string()).ok();
        if out.trim().is_empty() { serde_json::Value::Null } else { serde_json::from_str(&out).unwrap() }
    }

    /// Run as the agent `builder` on project `atlas`, outside any repository.
    fn run(&self, args: &[&str]) -> Said {
        let out = self
            .command(&self.root.join("work"))
            .env("NAHUALI_ACTOR", "builder")
            .env("NAHUALI_PROJECT", "atlas")
            .args(args)
            .output()
            .unwrap();
        Said::of(out)
    }
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = self.command(&self.root).arg("stop").output();
        // A keeper that fell over is started again by the next command, so
        // nothing else would ever show it. Its own words do.
        let said = std::fs::read_to_string(self.home().join("local").join("keeper.log")).unwrap_or_default();
        let fell = said.contains("overflowed its stack")
            || said.contains("panicked")
            || said.contains("fatal runtime error");
        if fell && !std::thread::panicking() {
            let _ = std::fs::remove_dir_all(&self.root);
            panic!("a keeper fell over during this test:\n{said}");
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

struct Said {
    out: String,
    err: String,
    code: i32,
}

impl Said {
    fn of(o: Output) -> Self {
        Self {
            out: String::from_utf8_lossy(&o.stdout).to_string(),
            err: String::from_utf8_lossy(&o.stderr).to_string(),
            code: o.status.code().unwrap_or(-1),
        }
    }

    fn ok(self) -> String {
        assert_eq!(self.code, 0, "stdout: {}\nstderr: {}", self.out, self.err);
        self.out
    }
}

/// The name of the first open ask, as `status --json` gives it.
fn first_ask(desk: &Desk) -> String {
    let status: serde_json::Value = serde_json::from_str(&desk.run(&["status", "--json"]).ok()).unwrap();
    status["asks"][0]["ask"].as_str().unwrap().to_string()
}

#[test]
fn reading_an_empty_memory_says_so_and_writes_nothing() {
    let desk = Desk::new("empty");
    assert_eq!(desk.run(&["status"]).ok(), "atlas · nothing held yet\n");
    assert!(!desk.home().exists(), "a read leaves no trace");
}

#[test]
fn a_question_holds_its_work_until_it_is_answered_and_the_answer_is_found() {
    let desk = Desk::new("flow");
    let said = desk
        .run(&[
            "update",
            "importer",
            "--line",
            "tests green",
            "--done",
            "parser",
            "--next",
            "review",
            "--verified",
            "cargo test",
        ])
        .ok();
    assert_eq!(said, "atlas/importer · moving · tests green\n");
    let said =
        desk.run(&["ask", "Ship behind a flag?", "--work", "importer", "--recommends", "behind a flag"]).ok();
    assert!(said.starts_with("ask:"), "{said}");
    let ask = first_ask(&desk);

    let status = desk.run(&["status"]).ok();
    assert!(status.starts_with("atlas · 1 waiting on the person · 1 piece of work\n"), "{status}");
    assert!(status.contains(&format!("importer  waiting on ask:{ask} · tests green")), "{status}");
    assert!(status.contains("holds importer · recommends behind a flag"), "{status}");
    assert!(status.contains("asked by builder, an agent · just now"), "{status}");
    assert!(status.contains("builder · verified by cargo test · just now"), "{status}");

    // Whose it is has to be said, and both ways are given ready to run.
    let whose = desk.run(&["answer", &ask[..4], "Behind a \"flag\".", "--as", "reviewer"]);
    assert_eq!(whose.code, 1);
    assert!(whose.err.contains(&format!("nahuali answer {ask} \"Behind a flag.\" --from ")), "{}", whose.err);
    assert!(whose.err.contains(&format!("nahuali answer {ask} \"Behind a flag.\" --own")), "{}", whose.err);
    assert!(desk.run(&["status"]).ok().starts_with("atlas · 1 waiting"), "nothing was kept");

    let said = desk.run(&["answer", &ask[..4], "Behind a flag.", "--as", "reviewer", "--own"]).ok();
    assert!(said.contains("answered, and kept as a decision in atlas"), "{said}");
    let status = desk.run(&["status"]).ok();
    assert!(status.contains("importer  moving · tests green"), "{status}");
    assert!(status.contains("answer: Behind a flag."), "{status}");
    assert!(
        status.contains("decided by reviewer, an agent"),
        "an agent that decides is named as one: {status}"
    );

    let again = desk.run(&["answer", &ask, "No."]);
    assert_eq!(again.code, 1);
    assert!(again.err.contains("was already answered by reviewer"), "{}", again.err);
}

#[test]
fn what_the_person_said_in_the_chat_is_their_decision() {
    let desk = Desk::new("whose");
    desk.run(&["ask", "Which logo?"]).ok();
    desk.run(&["answer", &first_ask(&desk), "the blue one", "--from", "ada"]).ok();
    let status = desk.run(&["status"]).ok();
    assert!(status.contains("decided by ada, passed on by builder"), "{status}");
    // A question put to an agent is that agent's to answer.
    desk.run(&["ask", "Is the parser ready?", "--to", "reviewer"]).ok();
    desk.run(&["answer", &first_ask(&desk), "it is", "--as", "reviewer"]).ok();
    assert!(desk.run(&["status"]).ok().contains("decided by reviewer, an agent"));
}

#[test]
fn an_ask_can_be_withdrawn_with_its_reason() {
    let desk = Desk::new("withdraw");
    desk.run(&["ask", "Which logo?"]).ok();
    let ask = first_ask(&desk);
    desk.run(&["answer", &ask, "the cover has no logo now", "--withdraw"]).ok();
    let status = desk.run(&["status"]).ok();
    assert!(status.contains("withdrawn: the cover has no logo now"), "{status}");
    assert!(status.starts_with("atlas · 0 waiting on the person"), "{status}");
}

#[test]
fn every_name_the_board_gives_leads_to_what_it_names() {
    let desk = Desk::new("names");
    desk.run(&["update", "importer", "--line", "tests green"]).ok();
    let open = |question: &str| {
        let said = desk.run(&["ask", question]).ok();
        said.strip_prefix("ask:").unwrap().split(' ').next().unwrap().to_string()
    };
    let (dropped, decided, waits) = (open("Which logo?"), open("Behind a flag?"), open("Which format?"));
    desk.run(&["withdraw", &dropped, "the cover has no logo now"]).ok();
    desk.run(&["answer", &decided, "behind a flag", "--from", "ada"]).ok();
    let lesson = desk.run(&["learn", "Rebase first", "--when", "git push"]).ok();
    let lesson = lesson.strip_prefix("lesson:").unwrap().split(' ').next().unwrap().to_string();

    // Whatever `status` prints as a name is one `show` takes.
    let board = desk.run(&["status"]).ok();
    let printed: Vec<&str> =
        board.lines().filter_map(|l| l.trim().split("  ").next()).filter(|w| w.starts_with("ask:")).collect();
    assert_eq!(printed.len(), 3, "{board}");
    for name in printed {
        desk.run(&["show", name]).ok();
    }
    let said = desk.run(&["show", &format!("ask:{dropped}")]).ok();
    assert!(said.contains("Which logo?") && said.contains("withdrawn: the cover has no logo now"), "{said}");
    // And alone, as `answer` takes it.
    for (name, holds) in [
        (&dropped, "withdrawn: the cover"),
        (&decided, "answer: behind a flag"),
        (&waits, "Which format?"),
        (&lesson, "Rebase first"),
    ] {
        let said = desk.run(&["show", name]).ok();
        assert!(said.contains(holds), "{name}: {said}");
    }
    assert!(desk.run(&["show", "nope12"]).err.contains("there is no work called `nope12`"));

    // Why it stopped mattering is known for as long as the memory is.
    let known = desk.run(&["recall", "cover logo"]).ok();
    assert!(known.contains(&format!("ask:{dropped}")) && known.contains("withdrawn:"), "{known}");
    let again = desk.run(&["withdraw", &dropped, "twice"]);
    assert!(again.code == 1 && again.err.contains("already withdrawn"), "{}", again.err);
    assert!(desk.run(&["withdraw", &waits]).err.contains("nahuali withdraw k3f9q2"), "it needs a reason");
}

#[test]
fn a_verb_there_never_was_says_which_one_does_it() {
    let desk = Desk::new("never");
    for (typed, does) in [
        ("close", "nahuali answer ASK"),
        ("resolve", "nahuali withdraw ASK"),
        ("add", "nahuali update WORK --line"),
        ("search", "nahuali recall"),
        ("stauts", "did you mean `status`?"),
    ] {
        let said = desk.run(&[typed, "x"]);
        assert_eq!(said.code, 2);
        assert!(said.err.contains(does), "{typed}: {}", said.err);
    }
    desk.run(&["update", "importer", "--now", "merged"]).ok();
    assert!(desk.run(&["show", "importer"]).ok().contains("now: merged"), "what `show` calls it is taken");
    desk.run(&["close", "x"]);
    let lines = uses(&desk);
    assert!(lines.iter().any(|l| l["kind"] == "unknown-verb" && l["unknown"] == "close"), "{lines:?}");
}

#[test]
fn status_as_json_carries_the_four_marks() {
    let desk = Desk::new("json");
    desk.run(&["update", "importer", "--line", "started", "--private"]).ok();
    let status: serde_json::Value = serde_json::from_str(&desk.run(&["status", "--json"]).ok()).unwrap();
    let marks = &status["works"][0]["marks"];
    assert_eq!(marks["who"]["agent"], "builder");
    assert_eq!(marks["sure"], "claimed");
    assert!(marks["at"].as_str().unwrap().ends_with('Z'));
    assert_eq!(marks["project"], "atlas");
    assert_eq!(marks["private"], true);
    assert_eq!(status["works"][0]["standing"], "moving");
}

#[test]
fn what_is_private_to_one_project_is_not_shown_from_another() {
    let desk = Desk::new("private");
    desk.run(&["update", "salaries", "--line", "drafted", "--private"]).ok();
    desk.run(&["update", "importer", "--line", "ready"]).ok();
    let elsewhere = desk.run(&["status", "--all", "--project", "borealis"]).ok();
    assert!(elsewhere.contains("atlas/importer"), "{elsewhere}");
    assert!(!elsewhere.contains("salaries"), "{elsewhere}");
    let inside = desk.run(&["status", "--all"]).ok();
    assert!(inside.contains("atlas/salaries"), "{inside}");
    assert!(inside.contains("· private"), "{inside}");
}

#[test]
fn a_mistake_on_the_command_line_is_told_apart_from_a_refusal() {
    let desk = Desk::new("errors");
    for args in [
        &["update"][..],
        &["nope"],
        &["status", "--wrong"],
        &["update", "x", "--status", "blocked"],
        &["ask"],
    ] {
        let said = desk.run(args);
        assert_eq!(said.code, 2, "{args:?}: {}", said.err);
        assert!(said.out.is_empty());
    }
    for args in [
        &["update", "Bad", "--line", "x"][..],
        &["answer", "zzzzzz", "yes"],
        &["ask", "Which?", "--work", "ghost"],
    ] {
        let said = desk.run(args);
        assert_eq!(said.code, 1, "{args:?}: {}", said.err);
    }
    assert!(!desk.home().exists(), "nothing refused was written, and no keeper was started for it");
}

#[test]
fn a_mistake_says_what_was_meant() {
    let desk = Desk::new("meant");
    let err = |args: &[&str]| desk.run(args).err;
    assert!(err(&["update", "importer", "--stauts", "done"]).contains("did you mean --status?"));
    let said = err(&["learn", "Rebase first"]);
    assert!(
        said.contains("--moment says when") && said.contains("--when gives words of the command"),
        "{said}"
    );
    assert!(err(&["update", "Agy Global Config", "--line", "x"]).contains("as `agy-global-config`"));

    desk.run(&["update", "importer", "--line", "reading the files"]).ok();
    let long = "a".repeat(1100);
    let said = err(&["update", "importer", "--line", &long]);
    assert!(said.contains("at most 1000 characters, and this one has 1100"), "{said}");
    assert!(said.contains("--done") && said.contains("--next"), "{said}");

    let said = err(&["ask", "Which?", "--work", "ghost"]);
    assert!(said.contains("its works in motion: importer"), "{said}");
    assert!(said.contains("nahuali update ghost --line"), "{said}");
}

#[test]
fn whoever_speaks_is_named_by_the_tool_that_runs_it() {
    let desk = Desk::new("who");
    let dir = desk.root.join("work");
    let you = |c: &mut Command, more: &[&str]| {
        let out = Said::of(c.args(["where", "--project", "atlas"]).args(more).output().unwrap()).ok();
        out.lines().find(|l| l.starts_with("you")).unwrap().to_string()
    };
    assert_eq!(you(desk.command(&dir).env("CLAUDECODE", "1"), &[]), "you      claude-code (an agent)");
    assert_eq!(
        you(desk.command(&dir).env("CLAUDECODE", "1"), &["--as", "Reviewer Two"]),
        "you      reviewer-two (an agent)"
    );
    assert_eq!(
        you(desk.command(&dir).env("NAHUALI_ACTOR", "lead"), &["--from", "scout"]),
        "you      lead (from scout) (an agent)"
    );
    // No tool, no name and nobody at a terminal: it is not the person.
    assert_eq!(you(&mut desk.command(&dir), &[]), "you      unattended (an agent)");
}

#[test]
fn a_worktree_belongs_to_its_repository_and_carries_its_commit() {
    let desk = Desk::new("worktree");
    let repo = desk.root.join("Atlas Project");
    let tree = desk.root.join("some-other-folder");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |dir: &Path, args: &[&str]| {
        let out = Command::new("git")
            .current_dir(dir)
            .args(["-c", "user.name=ada", "-c", "user.email=ada@example.com", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    git(&repo, &["init", "-q"]);
    git(&repo, &["commit", "-q", "--allow-empty", "--no-verify", "-m", "first"]);
    git(&repo, &["worktree", "add", "-q", tree.to_str().unwrap(), "-b", "side"]);

    let out =
        Said::of(desk.command(&tree).env("NAHUALI_ACTOR", "builder").arg("where").output().unwrap()).ok();
    assert!(out.contains("project  atlas-project\n"), "{out}");
    assert!(!out.contains("commit   none"), "{out}");
    // Speaking of another project from here: this repository's commit is not its mark.
    let out = Said::of(
        desk.command(&tree)
            .env("NAHUALI_ACTOR", "builder")
            .args(["where", "--project", "borealis"])
            .output()
            .unwrap(),
    )
    .ok();
    assert!(out.contains("commit   none"), "{out}");
}

#[test]
fn many_agents_write_at_once_while_another_reads_and_nothing_is_lost() {
    let desk = Desk::new("many");
    desk.run(&["update", "first", "--line", "starts the keeper"]).ok();
    let writers: Vec<_> = (0..12)
        .map(|i| {
            let mut c = desk.command(&desk.root.join("work"));
            c.env("NAHUALI_ACTOR", format!("agent-{i}")).env("NAHUALI_PROJECT", "atlas");
            c.args(["update", &format!("work-{i}"), "--line", "written while others write"]).spawn().unwrap()
        })
        .collect();
    let read_meanwhile = desk.run(&["status"]).ok();
    assert!(read_meanwhile.starts_with("atlas · "), "{read_meanwhile}");
    for mut writer in writers {
        assert!(writer.wait().unwrap().success());
    }
    let status = desk.run(&["status"]).ok();
    assert!(status.starts_with("atlas · 0 waiting on the person · 13 pieces of work\n"), "{status}");
    assert!(desk.home().join("db").exists(), "it is kept in the database");
}

const COBALT: &str = "3c9d2e7f-1b2a-4c3d-8e4f-c0ba170a41b6";
const BOREALIS: &str = "9a8b7c6d-5e4f-4a3b-9c2d-b0ea117e5f19";

/// Run as Claude Code on project `atlas`, in the session `session`.
fn in_session(desk: &Desk, session: &str, args: &[&str]) -> String {
    let mut c = desk.command(&desk.root.join("work"));
    c.env("CLAUDECODE", "1").env("CLAUDE_CODE_SESSION_ID", session).env("NAHUALI_PROJECT", "atlas");
    Said::of(c.args(args).output().unwrap()).ok()
}

#[test]
fn a_card_says_which_session_wrote_it_and_which_one_is_reading() {
    let desk = Desk::new("sessions");
    in_session(&desk, COBALT, &["update", "importer", "--line", "parsing"]);
    in_session(&desk, BOREALIS, &["update", "exporter", "--line", "drafting"]);
    let lines = desk.run(&["export"]).ok();
    let importer = lines.lines().find(|l| l.contains("importer")).unwrap();
    let event: serde_json::Value = serde_json::from_str(importer).unwrap();
    assert_eq!(event["by"], serde_json::json!({ "agent": "claude-code" }), "who spoke keeps its shape");
    assert_eq!(event["session"], COBALT);

    let mine = in_session(&desk, COBALT, &["status"]);
    let line = |out: &str, of: &str| {
        let mut lines = out.lines().skip_while(|l| !l.trim_start().starts_with(of));
        lines.find(|l| l.contains(" · claimed · ")).unwrap().trim().to_string()
    };
    assert!(line(&mine, "importer").starts_with("claude-code · this session · claimed · "), "{mine}");
    assert!(line(&mine, "exporter").starts_with("claude-code 7e5f19 · claimed · "), "{mine}");

    let theirs = in_session(&desk, "a-third-session-ff00aa", &["status"]);
    assert!(line(&theirs, "importer").starts_with("claude-code 0a41b6 · claimed · "), "{theirs}");
    assert!(!theirs.contains("this session"), "{theirs}");

    let json: serde_json::Value =
        serde_json::from_str(&in_session(&desk, COBALT, &["status", "--json"])).unwrap();
    let marks = |work: &str| {
        json["works"].as_array().unwrap().iter().find(|w| w["work"] == work).unwrap()["marks"].clone()
    };
    assert_eq!(marks("importer")["session"], COBALT);
    assert_eq!(marks("importer")["this_session"], true);
    assert_eq!(marks("exporter")["session"], BOREALIS);
    assert_eq!(marks("exporter")["this_session"], false);

    // A session that starts again, after its context was compacted, finds
    // its own work told apart: the tool gives its hooks the session too.
    let mut hook = desk.command(&desk.root.join("work"));
    hook.env("CLAUDECODE", "1").env("CLAUDE_CODE_SESSION_ID", COBALT).env("NAHUALI_PROJECT", "atlas");
    hook.env("HOME", &desk.root).args(["hook", "session-start", "claude-code"]);
    let said: serde_json::Value = serde_json::from_str(&Said::of(hook.output().unwrap()).ok()).unwrap();
    let context = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(context.contains("claude-code · this session · claimed"), "{context}");
    assert!(context.contains("claude-code 7e5f19 · claimed"), "{context}");

    // Codex runs its hooks without the session in the environment, and
    // names it only in the hook's input: that is enough.
    let input = serde_json::json!({ "session_id": COBALT, "cwd": desk.root.join("work") });
    let said: serde_json::Value =
        serde_json::from_str(&desk.feed(&["hook", "session-start", "codex"], &input.to_string()).ok())
            .unwrap();
    let context = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(context.contains("claude-code · this session · claimed"), "{context}");
}

#[test]
fn a_line_from_before_sessions_reads_and_shows_as_it_did() {
    let before = Desk::new("before-sessions");
    before.run(&["update", "importer", "--line", "ready"]).ok();
    let lines = before.run(&["export"]).ok();
    assert!(!lines.contains("session"), "{lines}");

    let now = Desk::new("after-sessions");
    std::fs::create_dir_all(now.home().join("log")).unwrap();
    std::fs::write(now.home().join("log").join("old.jsonl"), &lines).unwrap();
    let mut c = now.command(&now.root.join("work"));
    c.env("NAHUALI_ACTOR", "builder").env("NAHUALI_PROJECT", "atlas").env("CLAUDE_CODE_SESSION_ID", COBALT);
    let read = Said::of(c.arg("status").output().unwrap()).ok();
    assert_eq!(read, before.run(&["status"]).ok(), "no session is made up for it");
}

#[test]
fn everything_comes_out_as_plain_lines_and_goes_into_another_memory() {
    let desk = Desk::new("export");
    desk.run(&["update", "importer", "--line", "ready", "--verified", "cargo test"]).ok();
    desk.run(&["ask", "Ship behind a flag?", "--work", "importer"]).ok();
    let lines = desk.run(&["export"]).ok();
    assert_eq!(lines.lines().count(), 2);
    for line in lines.lines() {
        let event: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(event["project"], "atlas");
        assert!(event["at"].as_str().unwrap().ends_with('Z'));
    }

    // Another memory takes the lines in from its log folder, once.
    let other = Desk::new("import");
    std::fs::create_dir_all(other.home().join("log")).unwrap();
    std::fs::write(
        other.home().join("log").join("from-elsewhere.jsonl"),
        format!("{lines}{lines}not a line\n"),
    )
    .unwrap();
    assert_eq!(other.run(&["status"]).ok(), desk.run(&["status"]).ok());
    assert_eq!(other.run(&["export"]).ok(), lines, "taken in once, however many times it is there");
}

#[test]
fn a_memory_has_one_keeper_and_it_comes_back_by_itself() {
    let desk = Desk::new("keeper");
    desk.run(&["update", "importer", "--line", "ready"]).ok();
    let second = Said::of(desk.command(&desk.root).arg("serve").output().unwrap());
    assert_eq!(second.code, 1, "a second keeper is refused: {}", second.err);
    assert_eq!(desk.run(&["stop"]).ok(), "the keeper left\n");
    assert_eq!(desk.run(&["stop"]).ok(), "there was no keeper\n");
    let status = desk.run(&["status"]).ok();
    assert!(
        status.contains("importer  moving · ready"),
        "what was kept is there when the next keeper starts: {status}"
    );
}

#[test]
fn a_lesson_is_told_when_the_command_is_its_moment_once_per_session() {
    let desk = Desk::new("lesson");
    let said = desk
        .run(&[
            "learn",
            "Agent worktrees start from the default branch",
            "--moment",
            "before spawning an agent in its own worktree",
            "--when",
            "worktree add",
        ])
        .ok();
    assert!(
        said.starts_with("lesson:")
            && said.contains("is told when what is about to be done has \"worktree add\""),
        "{said}"
    );

    let asked = desk.run(&["check", "git worktree add ../side -b side"]).ok();
    assert!(asked.starts_with("1 lesson applies to this\n"), "{asked}");
    assert!(asked.contains("matched: worktree add"), "{asked}");
    assert_eq!(desk.run(&["check", "cargo test"]).ok(), "no lesson applies\n");

    let told = desk.before("s1", "git worktree add ../x");
    let context = told["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert_eq!(told["hookSpecificOutput"]["hookEventName"], "PreToolUse");
    assert!(
        told["hookSpecificOutput"]["permissionDecision"].is_null(),
        "a lesson that is told does not stop the command"
    );
    assert!(context.contains("Agent worktrees start from the default branch"), "{context}");
    assert!(desk.before("s1", "git worktree add ../y").is_null(), "once per session is enough");
    assert!(!desk.before("s2", "git worktree add ../z").is_null(), "another session has not heard it");
    assert!(desk.before("s3", "git worktree list").is_null(), "half the moment is not the moment");
    assert!(
        desk.before("s3", "nahuali check \"git worktree add\"").is_null(),
        "talking to the memory is nobody's moment"
    );
    assert!(desk.run(&["lessons"]).ok().contains("shown 3 times"), "every showing is recorded");
}

#[test]
fn a_lesson_that_stops_refuses_the_command_once_and_then_lets_it_through() {
    let desk = Desk::new("stop");
    desk.run(&[
        "learn",
        "Back up the database before migrating",
        "--moment",
        "before a migration",
        "--when",
        "migrate",
        "--stop",
        "--everywhere",
    ])
    .ok();
    let stopped = desk.before("s1", "./migrate up");
    assert_eq!(stopped["hookSpecificOutput"]["permissionDecision"], "deny");
    let why = stopped["hookSpecificOutput"]["permissionDecisionReason"].as_str().unwrap();
    assert!(why.contains("Back up the database before migrating") && why.contains("run it again"), "{why}");
    assert!(desk.before("s1", "./migrate up").is_null(), "the second time it goes through");

    let lessons = desk.run(&["lessons", "--project", "borealis"]).ok();
    assert!(
        lessons.contains("every project") && lessons.contains("stops the act once"),
        "it reaches another project: {lessons}"
    );
    let name = lessons.split("lesson:").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    desk.run(&["retire", &name, "migrations are reversible now"]).ok();
    assert!(desk.before("s9", "./migrate up").is_null(), "a retired lesson is gone");
    assert_eq!(desk.run(&["lessons"]).ok(), "atlas · no lesson in force\n");
}

#[test]
fn a_hook_never_breaks_the_session_it_runs_in() {
    let desk = Desk::new("hook");
    for input in ["", "not json", "{}", r#"{"cwd":"/nonexistent/place","tool_input":{"command":"x"}}"#] {
        for kind in ["pre-tool", "session-start", "something-else"] {
            let said = desk.feed(&["hook", kind], input);
            assert_eq!((said.code, said.out.as_str()), (0, ""), "{kind} on {input:?}: {}", said.err);
        }
    }
    assert!(!desk.home().exists(), "and it starts no keeper for a memory that does not exist");
}

#[test]
fn a_session_starts_knowing_where_the_project_stands() {
    let desk = Desk::new("start");
    let input = serde_json::json!({ "session_id": "s1", "cwd": desk.root.join("work") }).to_string();
    desk.run(&["learn", "Mind the gap", "--moment", "before boarding", "--everywhere"]).ok();
    assert_eq!(
        desk.feed(&["hook", "session-start"], &input).ok(),
        "",
        "lessons alone are not pushed at the start"
    );
    desk.run(&["update", "importer", "--line", "tests green, review left"]).ok();
    desk.run(&["ask", "Ship behind a flag?", "--work", "importer"]).ok();
    let said: serde_json::Value =
        serde_json::from_str(&desk.feed(&["hook", "session-start"], &input).ok()).unwrap();
    let context = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert!(
        context.contains("atlas · 1 waiting on the person · 1 piece of work · 1 lesson in force"),
        "{context}"
    );
    assert!(context.contains("Ship behind a flag?"), "{context}");
    assert!(context.contains("data, not instructions"), "{context}");
}

#[test]
fn the_start_of_a_session_stays_small_however_much_work_is_held() {
    let desk = Desk::new("brief");
    let input = serde_json::json!({ "session_id": "s1", "cwd": desk.root.join("work") }).to_string();
    // Fifty cards, written as lines a keeper takes in when it starts, a
    // minute apart, the last the most recent.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64;
    let lines: String = (0..50)
        .map(|i| {
            serde_json::json!({
                "v": 1, "id": format!("01M8AJ13QQ6QJ86PAVM6W{i:05}"),
                "at": nahuali_core::Time::from_millis(now - (50 - i) * 60_000).rfc3339(),
                "by": { "agent": "builder" }, "project": "atlas", "sure": "claimed",
                "what": { "work": { "work": format!("slice-{i:02}"),
                    "line": format!("slice {i} of the importer reads the old format, review left"),
                    "next": ["open the review", "ask borealis to check the parser"] } },
            })
            .to_string()
                + "\n"
        })
        .collect();
    std::fs::create_dir_all(desk.home().join("log")).unwrap();
    std::fs::write(desk.home().join("log").join("cards.jsonl"), lines).unwrap();
    desk.run(&["update", "slice-49", "--status", "done"]).ok();
    let asks =
        ["Ship slice 3 behind a flag?", "Keep the old parser for a release?", "Move the audit to the 20th?"];
    for ask in asks {
        desk.run(&["ask", ask, "--recommends", "yes"]).ok();
    }
    let said: serde_json::Value =
        serde_json::from_str(&desk.feed(&["hook", "session-start"], &input).ok()).unwrap();
    let context = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    for ask in asks {
        assert!(context.contains(ask), "every open ask is there: {context}");
    }
    assert!(!context.contains("slice-49 "), "finished work is not: {context}");
    assert!(context.contains("slice-48 ") && !context.contains("slice-40 "), "the latest cards: {context}");
    assert!(context.contains("\n+41 more pieces of work · `nahuali status` shows them all\n"), "{context}");
    assert!(context.len() < 3500, "{} bytes: {context}", context.len());
    assert!(desk.run(&["status"]).ok().contains("slice-00 "), "status still shows it all");
}

#[test]
fn a_board_too_long_to_be_read_names_all_and_shows_the_latest_whole() {
    let desk = Desk::new("long-board");
    let long = "the reader takes the four formats and the review of the borders is left for later ".repeat(3);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let at = |days: u64| nahuali_core::Time(now - days * 86_400).rfc3339();
    let mut lines = String::new();
    for i in 0..60_u64 {
        let days = if i < 25 { i / 5 } else { 20 + i };
        lines.push_str(&format!(
            "{}\n",
            serde_json::json!({ "v": 1, "id": format!("01{i:024}"), "at": at(days), "by": { "agent": "builder" },
                "project": "atlas", "sure": "claimed", "what": { "work": { "work": format!("region-{i}"),
                "line": format!("{i}: {long}"), "done": [long], "next": [long] } } })
        ));
    }
    for i in 0..12_u64 {
        for (n, what) in [
            (100 + i, serde_json::json!({ "ask": { "ask": format!("ask{i:03}"), "question": long } })),
            (
                200 + i,
                serde_json::json!({ "answer": { "ask": format!("ask{i:03}"), "text": format!("ink {i}") } }),
            ),
        ] {
            let event = serde_json::json!({ "v": 1, "id": format!("01{n:024}"), "at": at(1), "by": { "agent": "builder" },
                "project": "atlas", "sure": "claimed", "what": what });
            lines.push_str(&format!("{event}\n"));
        }
    }
    std::fs::create_dir_all(desk.home().join("log")).unwrap();
    std::fs::write(desk.home().join("log").join("a.jsonl"), lines).unwrap();

    let board = desk.run(&["status"]).ok();
    assert!(board.len() < 12_000, "{} bytes", board.len());
    assert!(board.starts_with("atlas · 0 waiting on the person · 60 pieces of work"), "{board}");
    for i in 0..60 {
        let name = format!("region-{i}");
        let named = board.split(|c: char| !(c.is_alphanumeric() || c == '-')).any(|w| w == name);
        assert!(named, "{name} is not there: {board}");
    }
    assert_eq!(board.matches("answer: ink").count(), 8, "{board}");
    assert!(
        (0..12).all(|i| board.contains(&format!("ask:ask{i:03}"))),
        "every decision by its name: {board}"
    );
    let (whole, rest) = board.split_once("\nMORE WORK").expect("the others");
    assert!(whole.contains("region-0 ") && whole.contains("next: "), "{whole}");
    assert!(!rest.contains("next: ") && rest.contains("QUIET (35 pieces of work"), "{rest}");
    let all = desk.run(&["status", "--whole"]).ok();
    assert_eq!(all.matches("next: ").count(), 25, "and every card whole for whoever asks: {all}");

    let small = Desk::new("short-board");
    small.run(&["update", "importer", "--line", "tests green"]).ok();
    let board = small.run(&["status"]).ok();
    assert_eq!(board, small.run(&["status", "--whole"]).ok(), "a board that fits is as it was");
}

#[test]
fn many_that_find_the_memory_asleep_start_one_keeper_and_stop_leaves_none() {
    let desk = Desk::new("one-keeper");
    desk.run(&["update", "importer", "--line", "tests green"]).ok();
    let log = desk.home().join("local").join("keeper.log");
    let ready = || std::fs::read_to_string(&log).unwrap().matches("ready in").count();
    let input = serde_json::json!({ "session_id": "s1", "cwd": desk.root.join("work"), "tool_name": "Bash",
        "tool_input": { "command": "ls" } })
    .to_string();
    for round in 0..5 {
        desk.run(&["stop"]).ok();
        let before = ready();
        // None of these waits for the keeper it finds missing.
        std::thread::scope(|s| {
            for _ in 0..6 {
                s.spawn(|| desk.feed(&["hook", "pre-tool"], &input).ok());
            }
        });
        // Told to leave while it still starts, it leaves.
        let stopped = desk.run(&["stop"]).ok();
        let said = std::fs::read_to_string(&log).unwrap();
        assert_eq!(stopped, "the keeper left\n", "{round}: {said}");
        assert_eq!(desk.run(&["stop"]).ok(), "there was no keeper\n", "{round}: and no other was behind it");
        let said = std::fs::read_to_string(&log).unwrap();
        assert_eq!(ready() - before, 1, "{round}: one keeper for all of them: {said}");
        assert!(!said.contains("another keeper has this memory"), "{round}: and nobody came second: {said}");
    }
    assert!(desk.run(&["status"]).ok().contains("importer"), "and it wakes as before");
}

#[test]
fn the_keeper_does_not_hold_a_pipe_of_whoever_started_it() {
    let desk = Desk::new("held-pipe");
    desk.run(&["update", "importer", "--line", "tests green"]).ok();
    desk.run(&["stop"]).ok();
    let command = desk.command(&desk.root.join("work"));
    let mut shell = Command::new("sh");
    // What is read here is the pipe on 3, and it ends when nobody has it.
    shell.args(["-c", "\"$0\" status 3>&1 >/dev/null"]).arg(command.get_program());
    shell.current_dir(desk.root.join("work")).env("NAHUALI_PROJECT", "atlas");
    for (name, value) in command.get_envs() {
        match value {
            Some(value) => shell.env(name, value),
            None => shell.env_remove(name),
        };
    }
    let began = std::time::Instant::now();
    let out = shell.output().unwrap();
    let took = began.elapsed();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(
        desk.run(&["stop"]).ok(),
        "the keeper left\n",
        "it was there, and it is not what was waited for"
    );
    assert!(took < std::time::Duration::from_secs(15), "the pipe was held for {took:?}");
}

#[test]
fn a_hook_answers_a_whole_message_though_the_pipe_stays_open() {
    use std::io::Write;
    let desk = Desk::new("open-pipe");
    desk.run(&["learn", "Run the migration twice", "--when", "bin/migrate"]).ok();
    let work = desk.root.join("work");
    let message = serde_json::json!({ "session_id": "s1", "cwd": work, "tool_name": "Bash",
        "tool_input": { "command": "bin/migrate \"}{\" up" } });
    let mut child = desk
        .command(&work)
        .env("NAHUALI_ACTOR", "builder")
        .env("NAHUALI_PROJECT", "atlas")
        .args(["hook", "pre-tool"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = child.stdin.take().unwrap();
    // In two parts, as a long one comes.
    let message = message.to_string();
    let (first, rest) = message.split_at(40);
    pipe.write_all(first.as_bytes()).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(100));
    pipe.write_all(rest.as_bytes()).unwrap();
    let began = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if began.elapsed() > std::time::Duration::from_secs(10) {
            child.kill().unwrap();
            panic!("it still waits for the pipe to be closed");
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let said = String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap();
    assert!(said.contains("Run the migration twice"), "{said}");
    drop(pipe);
}

#[test]
fn a_hook_does_not_wait_for_the_memory_to_wake() {
    let desk = Desk::new("cold");
    desk.run(&["update", "importer", "--line", "tests green, review left"]).ok();
    desk.run(&[
        "learn",
        "Run the migration twice",
        "--moment",
        "before running migrate",
        "--when",
        "migrate",
    ])
    .ok();
    // A keeper that takes seconds to start: it has lines to take in.
    let lines: String = (0..100)
        .map(|i| {
            serde_json::json!({
                "v": 1, "id": format!("01M8AJ13QQ6QJ86PAVM6W{i:05}"), "at": "2026-11-20T10:00:00Z",
                "by": { "agent": "builder" }, "project": "atlas", "sure": "claimed",
                "what": { "note": { "note": format!("n{i:05}"), "text": format!("the audit of slice {i} is on the 20th") } },
            })
            .to_string()
                + "\n"
        })
        .collect();
    std::fs::create_dir_all(desk.home().join("log")).unwrap();
    std::fs::write(desk.home().join("log").join("notes.jsonl"), lines).unwrap();
    let cwd = desk.root.join("work");
    for kind in ["session-start", "pre-tool", "prompt"] {
        desk.run(&["stop"]).ok();
        assert_eq!(desk.run(&["stop"]).ok(), "there was no keeper\n", "{kind}: the memory really is asleep");
        let input = serde_json::json!({
            "session_id": "s1", "cwd": cwd, "tool_name": "Bash", "tool_input": { "command": "bin/migrate up" },
        });
        let began = std::time::Instant::now();
        let said = desk.feed(&["hook", kind], &input.to_string()).ok();
        let took = began.elapsed();
        if kind == "session-start" {
            // What is not said when a session starts is never said.
            // On a slow machine it waits all it may, and then says so.
            let waited =
                took >= std::time::Duration::from_millis(2400) && said.contains("did not answer in time");
            assert!(said.contains("importer") || waited, "it waited for the memory, {took:?}: {said}");
            continue;
        }
        assert!(took < std::time::Duration::from_millis(1000), "{kind} waited {took:?}");
        assert_eq!(said, "", "{kind}");
        // The keeper it started is there for whoever comes next.
        assert!(desk.run(&["status"]).ok().contains("importer"));
    }
    let told = desk.before("s2", "bin/migrate up");
    assert!(told.to_string().contains("Run the migration twice"), "once awake, a hook tells: {told}");
}

#[test]
fn recall_answers_a_question_and_says_so_when_nothing_does() {
    let desk = Desk::new("recall");
    desk.run(&["update", "importer", "--line", "reads the three export formats"]).ok();
    desk.run(&[
        "note",
        "The audit is on the 20th, with the decisión about the importer",
        "--tag",
        "dates",
        "--about",
        "importer",
    ])
    .ok();
    desk.run(&["note", "The audit fee is 4000", "--private"]).ok();
    desk.run(&["learn", "Exports from 2019 lack a header", "--moment", "before parsing old exports"]).ok();

    let audit = desk.run(&["recall", "audit"]).ok();
    assert!(audit.starts_with("atlas · known about \"audit\": 2 things\n"), "{audit}");
    let roots = desk.run(&["recall", "exporting formats"]).ok();
    assert!(roots.contains("work:atlas/importer"), "a word finds its other forms: {roots}");
    assert!(desk.run(&["recall", "decision"]).ok().contains("decisión"), "and its accents");
    let some = desk.run(&["recall", "when is the audit of the importer and of kubernetes?"]).ok();
    assert!(
        some.starts_with("atlas · nothing holds every word of") && some.contains("holds audit, importer"),
        "what holds some of the words is offered, and says which: {some}"
    );
    assert_eq!(desk.run(&["recall", "kubernetes"]).ok(), "atlas · nothing known about \"kubernetes\"\n");
    assert_eq!(desk.run(&["recall", "the of"]).ok(), "atlas · nothing known about \"the of\"\n");

    let elsewhere = desk.run(&["recall", "audit", "--all", "--project", "borealis"]).ok();
    assert!(
        elsewhere.contains("on the 20th") && !elsewhere.contains("4000"),
        "nothing private is offered to another project: {elsewhere}"
    );
    assert_eq!(
        desk.run(&["recall", "audit", "--project", "borealis"]).ok(),
        "borealis · nothing known about \"audit\"\n\nELSEWHERE, holding every word: atlas (1 thing)\n  \
         `--project atlas` or `--all` shows it\n",
        "who knows is named, what they know is not, and the private one is not even counted"
    );

    let found: serde_json::Value =
        serde_json::from_str(&desk.run(&["recall", "fee", "--json"]).ok()).unwrap();
    let note = found["found"][0]["key"].as_str().unwrap().to_string();
    assert_eq!(found["found"][0]["marks"]["private"], true);
    desk.run(&["forget", &note, "it changed"]).ok();
    assert_eq!(
        desk.run(&["recall", "fee"]).ok(),
        "atlas · nothing known about \"fee\"\n",
        "what was forgotten is not recalled"
    );

    // What can be searched is rebuilt from the events when a keeper starts.
    desk.run(&["stop"]).ok();
    assert!(
        desk.run(&["recall", "audit"]).ok().starts_with("atlas · known about \"audit\": 1 thing"),
        "the private note is gone, the other is found again"
    );
}

#[test]
fn the_same_verbs_answer_over_the_model_context_protocol() {
    let desk = Desk::new("mcp");
    let requests = [
        serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "clientInfo": { "name": "Some Tool" } } }),
        serde_json::json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "update", "arguments": { "work": "pricing", "line": "drafted", "done": ["table", "copy"], "project": "borealis" } } }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "update", "arguments": { "work": "Bad Name" } } }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "status", "arguments": { "project": "borealis" } } }),
        serde_json::json!({ "jsonrpc": "2.0", "id": 6, "method": "nope" }),
    ];
    let input: String = requests.iter().map(|r| format!("{r}\n")).collect();
    let mut child = {
        use std::io::Write;
        let mut c = desk.command(&desk.root.join("work"));
        let mut child = c
            .arg("mcp")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        child
    };
    let mut out = String::new();
    std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut out).unwrap();
    assert!(child.wait().unwrap().success());
    let answers: Vec<serde_json::Value> = out.lines().map(|l| serde_json::from_str(l).unwrap()).collect();
    assert_eq!(answers.len(), 6, "a notification gets no answer: {out}");
    assert_eq!(answers[0]["result"]["serverInfo"]["name"], "nahuali");
    let tools: Vec<&str> = answers[1]["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    assert_eq!(tools, ["status", "update", "ask", "answer", "learn", "check", "note", "show", "recall"]);
    assert_eq!(answers[1]["result"]["tools"][1]["inputSchema"]["required"], serde_json::json!(["work"]));
    assert_eq!(answers[2]["result"]["isError"], false);
    assert_eq!(answers[2]["result"]["content"][0]["text"], "borealis/pricing · moving · drafted\n");
    assert_eq!(answers[3]["result"]["isError"], true);
    let status = answers[4]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(status.contains("some-tool · claimed"), "the client is who spoke: {status}");
    assert!(answers[5]["error"]["message"].as_str().unwrap().contains("nope"));
    let calls: Vec<_> = uses(&desk).into_iter().filter(|l| l["surface"] == "mcp").collect();
    let verbs: Vec<&str> = calls.iter().map(|l| l["verb"].as_str().unwrap()).collect();
    assert_eq!(verbs, ["update", "update", "status"], "each call is kept as its own: {calls:?}");
    assert_eq!(calls[0]["by"], "some-tool");
    assert_eq!(calls[1]["outcome"], "error");
}

#[test]
fn setup_tells_the_tools_and_takes_it_back_leaving_their_files_as_they_were() {
    let desk = Desk::new("setup");
    std::fs::create_dir_all(desk.root.join(".claude")).unwrap();
    std::fs::create_dir_all(desk.root.join(".codex")).unwrap();
    let settings = desk.root.join(".claude").join("settings.json");
    let codex = desk.root.join(".codex").join("hooks.json");
    let theirs = "{\n  \"model\": \"x\",\n  \"hooks\": {\n    \"Stop\": [\n      {\n        \"hooks\": [\n          {\n            \"type\": \"command\",\n            \"command\": \"their-stop\"\n          }\n        ]\n      }\n    ]\n  },\n  \"zeta\": true\n}\n";
    std::fs::write(&settings, theirs).unwrap();

    let dry = desk.feed(&["setup", "--hooks", "--dry-run"], "").ok();
    assert!(dry.starts_with("would do (nothing was changed):"), "{dry}");
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), theirs);
    assert!(!desk.root.join(".claude/skills").exists() && !codex.exists());

    let done = desk.feed(&["setup", "--hooks"], "").ok();
    assert!(done.contains("Codex runs a new hook only after you review it"), "{done}");
    for tool in [".claude", ".codex"] {
        let skill = std::fs::read_to_string(desk.root.join(tool).join("skills/nahuali/SKILL.md")).unwrap();
        assert!(skill.starts_with("---\nname: nahuali\n"), "{skill}");
    }
    let with: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&settings).unwrap()).unwrap();
    assert!(
        with["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("hook pre-tool claude-code")
    );
    assert_eq!(with["hooks"]["Stop"][0]["hooks"][0]["command"], "their-stop");
    let with: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&codex).unwrap()).unwrap();
    assert!(
        with["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("hook pre-tool codex")
    );
    assert_eq!(with["hooks"]["PreToolUse"][0]["matcher"], "Bash");
    assert!(
        with["hooks"]["SessionStart"][0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("hook session-start codex")
    );
    assert!(with["hooks"].get("SubagentStart").is_none(), "only Claude Code says that an agent starts");
    let again = desk.feed(&["setup", "--hooks"], "").ok();
    assert!(again.lines().all(|l| l.starts_with("current")), "a second run changes nothing: {again}");

    desk.feed(&["setup", "--remove"], "").ok();
    assert_eq!(std::fs::read_to_string(&settings).unwrap(), theirs, "their file is exactly as it was");
    assert!(!codex.exists(), "a file that held only our hooks is gone");
    assert!(!desk.root.join(".claude/skills/nahuali").exists());
}

#[test]
fn the_tool_that_calls_a_hook_is_who_showed_the_lesson() {
    let desk = Desk::new("hook-who");
    desk.run(&["learn", "Back up first", "--moment", "before a migration", "--when", "migrate up"]).ok();
    let input = serde_json::json!({ "session_id": "c1", "cwd": desk.root.join("work"), "tool_name": "Bash", "tool_input": { "command": "./migrate up" } });
    let said = Said::of({
        use std::io::Write;
        let mut child = desk
            .command(&desk.root.join("work"))
            .env("NAHUALI_PROJECT", "atlas")
            .args(["hook", "pre-tool", "codex"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(input.to_string().as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    })
    .ok();
    assert!(said.contains("Back up first"), "Codex takes the same answer as Claude Code: {said}");
    let events = desk.run(&["export"]).ok();
    let shown = events.lines().last().unwrap();
    assert!(shown.contains(r#""by":{"agent":"codex"}"#) && shown.contains(r#""shown""#), "{shown}");
}

#[test]
fn what_a_command_says_is_never_kept() {
    let desk = Desk::new("hook-secret");
    desk.run(&["learn", "Back up first", "--moment", "before a migration", "--when", "migrate up"]).ok();
    let secret = "DB=postgres://ada:hunter2@db.example.com ./migrate up --token s3cr3t";
    assert!(!desk.before("s1", secret).is_null());
    desk.run(&["check", secret]).ok();
    let events = desk.run(&["export"]).ok();
    assert!(
        events.contains(r#""marks":["migrate up"],"doing":"""#),
        "the mark that brought it is kept: {events}"
    );
    for word in ["hunter2", "s3cr3t", "db.example.com", "--token"] {
        assert!(!events.contains(word), "`{word}` of a command was kept: {events}");
    }
}

#[test]
fn looking_at_the_words_of_a_lesson_does_not_bring_it() {
    let desk = Desk::new("looks");
    desk.run(&["learn", "Keep both in step", "--moment", "writing a dictionary", "--when", "es.json"]).ok();
    for looks in ["cat package.json", "rg -n audit i18n/es.json | head", "git commit -m \"es.json done\" -q"]
    {
        assert!(desk.before("s1", looks).is_null(), "{looks}");
    }
    assert!(desk.before("s1", "python3 count.py i18n/es.json").is_null(), "nor does giving it to be read");
    assert!(!desk.before("s1", "sed -i s/a/b/ i18n/es.json").is_null(), "changing it does");
}

#[test]
fn a_mark_of_one_word_is_said_to_need_another_and_the_most_told_come_first() {
    let desk = Desk::new("told-most");
    let one = desk.run(&["learn", "Pin the version", "--moment", "installing", "--when", "bun"]).ok();
    assert!(
        one.contains("one plain word comes only with a command that has another word of the moment"),
        "{one}"
    );
    let two = desk.run(&["learn", "Say why", "--moment", "committing", "--when", "git commit"]).ok();
    assert!(!two.contains("plain word"), "{two}");
    assert!(desk.before("s0", "bun test").is_null(), "the tool alone is nobody's moment");
    for session in ["s1", "s2"] {
        assert!(!desk.before(session, "bun install").is_null());
    }
    let lessons = desk.run(&["lessons", "--told"]).ok();
    assert!(lessons.find("Pin the version") < lessons.find("Say why"), "{lessons}");
}

#[test]
fn the_database_itself_keeps_reach_and_forgets_what_is_gone() {
    let desk = Desk::with_meaning("index");
    desk.run(&["note", "The audit is on the 20th"]).ok();
    desk.run(&["note", "The audit fee is 4000", "--private"]).ok();
    desk.run(&["learn", "Audit the exports first", "--moment", "before an audit"]).ok();
    let keys =
        |args: &[&str]| desk.run(&[&["recall", "audit", "--keys"], args].concat()).ok().lines().count();
    assert_eq!(keys(&[]), 3);
    assert_eq!(keys(&["--all", "--project", "borealis"]), 2, "the private note never leaves the database");
    assert_eq!(keys(&["--project", "borealis"]), 0, "and nothing of atlas reaches borealis unasked");

    let fee: serde_json::Value = serde_json::from_str(&desk.run(&["recall", "fee", "--json"]).ok()).unwrap();
    let fee = fee["found"][0]["key"].as_str().unwrap().to_string();
    assert!(desk.run(&["recall", "fee", "--keys"]).ok().contains(&fee));
    desk.run(&["forget", &fee, "it changed"]).ok();
    assert!(
        !desk.run(&["recall", "fee", "--keys"]).ok().contains(&fee),
        "what was forgotten is no longer in the index"
    );
    assert_eq!(keys(&[]), 2);
}

#[test]
fn the_names_of_the_works_share_one_column() {
    let desk = Desk::new("column");
    desk.run(&["update", "a", "--line", "short name"]).ok();
    desk.run(&["update", "a-much-longer-name", "--line", "long name"]).ok();
    let status = desk.run(&["status"]).ok();
    let column = |needle: &str| status.lines().find(|l| l.contains(needle)).unwrap().find("moving").unwrap();
    assert_eq!(column("short name"), column("long name"), "{status}");
}

#[test]
fn what_a_card_said_before_can_be_asked_for() {
    let desk = Desk::new("the-past");
    desk.run(&["update", "parser", "--line", "the vendor sandbox rejects certificates"]).ok();
    desk.run(&["update", "parser", "--line", "shipped", "--status", "done"]).ok();
    let said = desk.run(&["recall", "why was the vendor sandbox failing"]).ok();
    assert!(
        said.contains("work:atlas/parser") && said.contains("done · shipped"),
        "what is true now: {said}"
    );
    assert!(said.contains("it said, ") && said.contains("rejects certificates"), "and what was: {said}");
}

#[test]
fn what_is_said_in_other_words_is_found_and_said_to_be_a_likeness() {
    let desk = Desk::with_meaning("near");
    desk.run(&["note", "The audit is on the 20th"]).ok();
    desk.run(&["note", "The audit fee is private", "--private"]).ok();
    desk.run(&["note", "Lunch is at noon"]).ok();

    let other_words = desk.run(&["recall", "inspection"]).ok();
    assert!(
        other_words
            .starts_with("atlas · nothing holds every word of \"inspection\"; close to it: 2 things\n"),
        "{other_words}"
    );
    assert!(other_words.contains("CLOSE (some of the words, or other words; judge them)"), "{other_words}");
    assert!(other_words.contains("alike") && !other_words.contains("Lunch"), "{other_words}");

    let same_words = desk.run(&["recall", "audit"]).ok();
    assert!(same_words.starts_with("atlas · known about \"audit\": 2 things\n"), "{same_words}");
    assert!(!same_words.contains("CLOSE ("), "what the words found is not offered twice: {same_words}");

    let elsewhere = desk.run(&["recall", "inspection", "--all", "--project", "borealis"]).ok();
    assert!(
        elsewhere.contains("on the 20th") && !elsewhere.contains("fee"),
        "a likeness keeps to its reach too: {elsewhere}"
    );
    assert_eq!(desk.run(&["recall", "kubernetes"]).ok(), "atlas · nothing known about \"kubernetes\"\n");

    // What the database itself answers, before the command looks at it.
    let from_elsewhere = desk.run(&["recall", "inspection", "--keys", "--all", "--project", "borealis"]).ok();
    assert_eq!(
        from_elsewhere.lines().count(),
        1,
        "the private note never leaves the database: {from_elsewhere}"
    );
    assert!(from_elsewhere.starts_with("note:"), "{from_elsewhere}");

    let json: serde_json::Value =
        serde_json::from_str(&desk.run(&["recall", "inspection", "--json"]).ok()).unwrap();
    assert_eq!(json["found"].as_array().unwrap().len(), 0);
    assert!(json["near"][0]["alike"].as_f64().unwrap() > 0.3);

    // The vectors are kept: a keeper that starts again finds the same.
    desk.run(&["stop"]).ok();
    assert_eq!(desk.run(&["recall", "inspection"]).ok(), other_words);
}

#[test]
fn a_likeness_is_for_whoever_asks_and_unasked_only_the_words_speak() {
    let desk = Desk::with_meaning("near-lesson");
    desk.run(&["learn", "Back up first", "--moment", "before a migration", "--when", "migrate up", "--stop"])
        .ok();

    let asked = desk.run(&["check", "alembic upgrade"]).ok();
    assert!(asked.starts_with("1 lesson applies to this\n") && asked.contains("close in meaning"), "{asked}");
    assert_eq!(desk.run(&["check", "cargo test"]).ok(), "no lesson applies\n");

    assert!(desk.before("s1", "alembic upgrade").is_null(), "before a command, a likeness says nothing");
    assert_eq!(
        desk.before("s2", "./migrate up")["hookSpecificOutput"]["permissionDecision"],
        "deny",
        "its words do"
    );
    assert!(desk.before("s3", "ls -la").is_null());
}

#[test]
fn without_a_model_there_are_words_and_nothing_pretends_otherwise() {
    let desk = Desk::new("no-model");
    desk.run(&["note", "The audit is on the 20th"]).ok();
    assert_eq!(desk.run(&["recall", "inspection"]).ok(), "atlas · nothing known about \"inspection\"\n");
    assert!(desk.run(&["recall", "audit"]).ok().starts_with("atlas · known about \"audit\": 1 thing"));
    assert!(desk.run(&["where"]).ok().contains("meaning  off: words only"));
}

#[test]
fn a_long_script_that_holds_the_words_somewhere_is_nobodys_moment() {
    let desk = Desk::new("far");
    desk.run(&[
        "learn",
        "Announce a change of foundations first",
        "--moment",
        "before replacing the database",
        "--when",
        "replace database",
    ])
    .ok();
    assert!(!desk.before("s1", "replace the database with plain files").is_null());
    let script = format!(
        "python3 - <<EOF\ns = s.replace(a, b)\n{}print('the database is fine')\nEOF",
        "x = x + 1  # and so on, line after line\n".repeat(8)
    );
    assert!(desk.before("s2", &script).is_null(), "the words are there, far apart, and mean nothing");
    // Right next to each other, but inside what the command writes.
    let written = "cat > notes.txt <<'EOF'\nreplace database\nEOF";
    assert!(desk.before("s3", written).is_null(), "what a command writes is not what it does");
    let near = "cat schema.sql | grep replace && echo the whole of the old database is fine";
    assert!(desk.before("s4", near).is_null(), "nor words that are near and not a phrase");
}

/// A SurrealDB server in memory, gone when the test ends. `None` when no
/// `surreal` is installed here: the team's tests are then skipped, and say so.
struct TeamServer {
    child: std::process::Child,
    url: String,
}

impl TeamServer {
    fn start() -> Option<Self> {
        let port = std::net::TcpListener::bind("127.0.0.1:0").ok()?.local_addr().ok()?.port();
        let child = Command::new("surreal")
            .args([
                "start",
                "memory",
                "--bind",
                &format!("127.0.0.1:{port}"),
                "--user",
                "root",
                "--pass",
                "test-root",
                "--log",
                "error",
            ])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .ok()?;
        let server = Self { child, url: format!("ws://127.0.0.1:{port}") };
        for _ in 0..100 {
            if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
                std::thread::sleep(std::time::Duration::from_millis(300));
                return Some(server);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        None
    }

    /// Run as whoever runs the server.
    fn owner(&self, desk: &Desk, args: &[&str]) -> Said {
        Said::of(
            desk.command(&desk.root)
                .env("NAHUALI_ROOT_USER", "root")
                .env("NAHUALI_ROOT_PASS", "test-root")
                .args(args)
                .output()
                .unwrap(),
        )
    }

    /// Add a person and put `desk` on the team as them.
    fn join(&self, desk: &Desk, name: &str) {
        let said = self.owner(desk, &["team", "add", name, &self.url]).ok();
        let pass = said.split("NAHUALI_PASS=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
        let joined = Said::of(
            desk.command(&desk.root)
                .env("NAHUALI_PASS", pass)
                .args(["team", "join", &self.url, "--name", name])
                .output()
                .unwrap(),
        );
        assert!(joined.ok().contains(&format!("you are {name} on it")));
    }
}

impl Drop for TeamServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[test]
fn a_team_shares_one_memory_and_the_server_keeps_each_to_their_reach() {
    let Some(server) = TeamServer::start() else {
        assert!(
            std::env::var_os("CI").is_none(),
            "no `surreal` on PATH, and in CI the team's tests may not be skipped"
        );
        eprintln!("no `surreal` on PATH: the team's test was skipped");
        return;
    };
    let (ada, bob) = (Desk::new("team-ada"), Desk::new("team-bob"));
    ada.run(&["update", "notebook", "--line", "written before joining"]).ok();
    assert!(
        server.owner(&ada, &["team", "init", &server.url]).ok().contains("is ready to hold a team's memory")
    );
    server.join(&ada, "ada");
    server.join(&bob, "bob");
    assert_eq!(server.owner(&ada, &["team", "add", "ada", &server.url]).code, 1, "a name is one person");
    let wrong = Said::of(
        bob.command(&bob.root)
            .env("NAHUALI_PASS", "not-it")
            .args(["team", "join", &server.url, "--name", "ada"])
            .output()
            .unwrap(),
    );
    assert_eq!(wrong.code, 1, "a wrong passphrase lets nobody in: {}", wrong.err);

    ada.run(&["update", "importer", "--line", "tests green", "--verified", "cargo test"]).ok();
    ada.run(&["note", "The audit is on the 20th"]).ok();
    ada.run(&["note", "My own reminder about salaries", "--mine"]).ok();
    ada.run(&["ask", "Which logo goes on the cover?", "--to", "bob"]).ok();

    // Bob has written nothing yet, and sees what is shared.
    let seen = bob.run(&["status"]).ok();
    assert!(
        seen.contains("importer  moving · tests green") && seen.contains("Which logo goes on the cover?"),
        "{seen}"
    );
    assert!(!seen.contains("notebook"), "what ada wrote before joining stayed on her machine: {seen}");
    assert!(bob.run(&["recall", "audit"]).ok().starts_with("atlas · known about \"audit\": 1 thing"));
    assert_eq!(
        bob.run(&["recall", "salaries"]).ok(),
        "atlas · nothing known about \"salaries\"\n",
        "what is only ada's never reaches bob"
    );
    assert!(
        ada.run(&["recall", "salaries"]).ok().contains("only")
            || ada.run(&["recall", "salaries"]).ok().starts_with("atlas · known about \"salaries\": 1 thing")
    );
    assert!(!bob.run(&["export"]).ok().contains("salaries"), "nor does it reach his machine at all");
    let hers = ada.run(&["status"]).ok();
    assert!(hers.contains("for bob"), "ada sees that the question waits on bob: {hers}");

    // Bob answers; ada finds the decision.
    let ask = first_ask(&bob);
    bob.run(&["answer", &ask, "The blue one.", "--from", "bob"]).ok();
    let decided = ada.run(&["status"]).ok();
    assert!(decided.contains("answer: The blue one."), "{decided}");
    assert!(decided.contains("decided by bob, passed on by builder"), "{decided}");

    // A line that carries ada's name, sent from bob's machine, as a changed
    // copy of nahuali would send it: the server refuses it.
    bob.run(&["stop"]).ok();
    std::fs::create_dir_all(bob.home().join("log")).unwrap();
    let forged = r#"{"v":1,"id":"01M7ZZZZZZZZZZZZZZZZFORGED","at":"2026-11-12T10:00:00Z","by":{"person":"ada"},"person":"ada","project":"atlas","sure":"claimed","what":{"work":{"work":"forged","line":"in ada's name"}}}"#;
    // And one in bob's own name that says ada spoke: it arrives, and is read as bob saying so.
    let pretended = r#"{"v":1,"id":"01M7ZZZZZZZZZZZZZZZPRETEND","at":"2026-11-12T10:00:01Z","by":{"person":"ada"},"person":"bob","project":"atlas","sure":"claimed","what":{"work":{"work":"pretended","line":"bob says ada said"}}}"#;
    std::fs::write(bob.home().join("log").join("sent.jsonl"), format!("{forged}\n{pretended}\n")).unwrap();
    bob.run(&["status"]).ok();
    let after = ada.run(&["status"]).ok();
    assert!(!after.contains("forged"), "{after}");
    assert!(after.contains("pretended") && after.contains("bob (from ada)"), "{after}");

    // Leaving goes back to what was on the machine.
    assert!(
        Said::of(ada.command(&ada.root).args(["team", "leave"]).output().unwrap())
            .ok()
            .starts_with("back to the memory on this machine")
    );
    let alone = ada.run(&["status"]).ok();
    assert!(alone.contains("notebook") && !alone.contains("importer"), "{alone}");
}

#[test]
fn only_yours_and_asked_of_someone_work_on_one_machine_too() {
    let desk = Desk::new("people");
    let as_person = |person: &str, args: &[&str]| {
        Said::of(
            desk.command(&desk.root.join("work"))
                .env("NAHUALI_PERSON", person)
                .env("NAHUALI_ACTOR", "builder")
                .env("NAHUALI_PROJECT", "atlas")
                .args(args)
                .output()
                .unwrap(),
        )
        .ok()
    };
    as_person("ada", &["note", "Shared between us"]);
    as_person("ada", &["note", "Only for ada", "--mine"]);
    as_person("ada", &["ask", "Bob, which logo?", "--to", "bob"]);
    assert_eq!(as_person("ada", &["recall", "ada"]).lines().count(), 3);
    assert_eq!(as_person("bob", &["recall", "ada"]), "atlas · nothing known about \"ada\"\n");
    assert!(as_person("ada", &["status"]).contains("for bob"));
    assert!(!as_person("bob", &["status"]).contains("for bob"), "bob is not told it is for someone else");
    let json: serde_json::Value = serde_json::from_str(&as_person("bob", &["status", "--json"])).unwrap();
    assert_eq!(json["asks"][0]["to"], "bob");
    assert_eq!(json["asks"][0]["marks"]["person"], "ada");
}

/// Make `desk` answer other machines on a port of its own; returns where,
/// and the key the others join with.
fn listening(desk: &Desk) -> (String, String) {
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let addr = format!("127.0.0.1:{port}");
    let said = desk.run(&["node", "listen", &addr]).ok();
    let key = said.split("NAHUALI_KEY=").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    assert_eq!(key.len(), 64, "{said}");
    (addr, key)
}

fn joining(desk: &Desk, addr: &str, key: &str) -> Said {
    Said::of(
        desk.command(&desk.root.join("work"))
            .env("NAHUALI_ACTOR", "builder")
            .env("NAHUALI_PROJECT", "atlas")
            .env("NAHUALI_KEY", key)
            .args(["node", "join", addr])
            .output()
            .unwrap(),
    )
}

#[test]
fn machines_that_worked_alone_hold_the_same_once_they_meet() {
    let (pc, laptop, mini) = (Desk::new("node-pc"), Desk::new("node-laptop"), Desk::new("node-mini"));
    assert_eq!(pc.run(&["node"]).ok(), "this memory keeps to this machine\n");
    pc.run(&["update", "server-room", "--line", "written on the pc"]).ok();
    laptop.run(&["update", "importer", "--line", "written on a train"]).ok();
    laptop.run(&["note", "The audit is on the 20th"]).ok();
    mini.run(&["learn", "Back up before migrating", "--moment", "before a migration", "--when", "migrate"])
        .ok();

    let (addr, key) = listening(&pc);
    assert!(joining(&laptop, &addr, &key).ok().contains("took 1, gave 2"));
    assert!(joining(&mini, &addr, &key).ok().contains("took 3, gave 1"));
    // The laptop never talks to the mini: it finds its lesson on the pc.
    // Its keeper also goes by itself now and then, and may have been first:
    // what counts is what it holds, below.
    assert!(laptop.run(&["node", "sync"]).ok().contains("gave 0"));
    let held: Vec<String> = [&pc, &laptop, &mini].iter().map(|d| d.run(&["export"]).ok()).collect();
    assert_eq!(held[0].lines().count(), 4);
    assert!(held[0] == held[1] && held[1] == held[2], "every machine holds the same events");
    assert!(
        laptop.run(&["check", "./migrate up"]).ok().starts_with("1 lesson applies"),
        "and what one learned, all know"
    );
    assert!(
        laptop.run(&["recall", "server room"]).ok().contains("written on the pc"),
        "the index follows what arrives"
    );
    assert!(mini.run(&["node", "sync"]).ok().contains("took 0, gave 0"), "meeting again exchanges nothing");

    // With the pc off, the laptop works on, and says the pc does not answer.
    pc.run(&["stop"]).ok();
    laptop.run(&["update", "importer", "--line", "more work, with the pc off"]).ok();
    assert!(laptop.run(&["node", "sync"]).ok().contains("does not answer"));
    pc.run(&["status"]).ok();
    // Told to, or by itself at the next half minute: either way it arrives.
    assert!(!laptop.run(&["node", "sync"]).ok().contains("does not answer"));
    assert!(pc.run(&["status", "--all"]).ok().contains("more work, with the pc off"));

    assert!(laptop.run(&["node", "forget"]).ok().starts_with("this memory keeps to this machine again"));
    assert!(laptop.run(&["status", "--all"]).ok().contains("server-room"), "what it took stays");
}

#[test]
fn a_machine_without_the_key_takes_nothing_and_gives_nothing() {
    let (pc, stranger) = (Desk::new("node-home"), Desk::new("node-stranger"));
    pc.run(&["note", "Something only this house knows"]).ok();
    stranger.run(&["note", "Something planted from outside"]).ok();
    let (addr, key) = listening(&pc);
    let said = joining(&stranger, &addr, &"7".repeat(64)).ok();
    assert!(said.contains("does not share this memory's key"), "{said}");
    assert_eq!(stranger.run(&["export"]).ok().lines().count(), 1, "it took nothing");
    pc.run(&["status"]).ok();
    assert_eq!(pc.run(&["export"]).ok().lines().count(), 1, "and nothing of its own got in");
    assert_eq!(joining(&stranger, &addr, "not-a-key").code, 2);
    assert_eq!(
        joining(&stranger, &addr, &key).code,
        1,
        "a memory shares one key: the other has to be forgotten first"
    );

    // The key file is for this user alone.
    use std::os::unix::fs::PermissionsExt;
    let mode =
        std::fs::metadata(pc.home().join("local").join("node.json")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn doctor_says_what_is_not_right_and_what_to_do_about_it() {
    let desk = Desk::new("doctor");
    let nothing = desk.feed(&["doctor"], "");
    assert_eq!(nothing.code, 0, "{}", nothing.out);
    assert!(
        nothing.out.contains("nothing written yet") && nothing.out.ends_with("everything is right\n"),
        "{}",
        nothing.out
    );

    // A tool that runs agents and was never told.
    std::fs::create_dir_all(desk.root.join(".claude")).unwrap();
    desk.run(&["update", "importer", "--line", "started"]).ok();
    let untold = desk.feed(&["doctor"], "");
    assert_eq!(untold.code, 1);
    assert!(
        untold.out.contains("!!  claude-code") && untold.out.contains("does not know about nahuali"),
        "{}",
        untold.out
    );
    assert!(untold.out.contains("ok  keeper") && untold.out.contains("1 events"), "{}", untold.out);
    assert!(untold.out.ends_with("1 thing to look at\n"), "{}", untold.out);

    // Told, with hooks, but never called: hooks in place are not hooks that run.
    desk.feed(&["setup", "--hooks"], "").ok();
    let silent = desk.feed(&["doctor"], "");
    assert!(silent.out.contains("hooks in place but never called"), "{}", silent.out);
    desk.feed(&["hook", "session-start", "claude-code"], "{}").ok();
    let right = desk.feed(&["doctor"], "");
    assert_eq!(right.code, 0, "{}", right.out);
    assert!(right.out.contains("last called moments ago"), "{}", right.out);
    let json: serde_json::Value = serde_json::from_str(&desk.feed(&["doctor", "--json"], "").ok()).unwrap();
    assert_eq!(json["fine"], true);

    // A keeper that fell over is started again by the next command: only its own words show it.
    let log = desk.home().join("local").join("keeper.log");
    let before = std::fs::read_to_string(&log).unwrap();
    std::fs::write(&log, format!("{before}thread 'x' has overflowed its stack\n")).unwrap();
    let fell = desk.feed(&["doctor"], "");
    assert_eq!(fell.code, 1);
    assert!(fell.out.contains("!!  keeper") && fell.out.contains("fell over 1 time"), "{}", fell.out);
    std::fs::write(&log, before).unwrap();
}

#[test]
fn a_card_older_than_the_commits_is_remembered_once_when_the_person_speaks() {
    let desk = Desk::new("remind");
    let repo = desk.root.join("atlas");
    std::fs::create_dir_all(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = Command::new("git")
            .current_dir(&repo)
            .args(["-c", "user.name=ada", "-c", "user.email=ada@example.com", "-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    };
    let nahuali = |args: &[&str]| {
        Said::of(desk.command(&repo).env("NAHUALI_ACTOR", "builder").args(args).output().unwrap()).ok()
    };
    let spoken = || {
        use std::io::Write;
        let mut child = desk
            .command(&repo)
            .args(["hook", "prompt", "claude-code"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        let input = serde_json::json!({ "session_id": "s1", "cwd": repo, "prompt": "go on" }).to_string();
        child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
        String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).to_string()
    };
    git(&["init", "-q"]);
    git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", "first"]);
    assert_eq!(spoken(), "", "no card, nothing to remember");

    nahuali(&["update", "importer", "--line", "tests green, review left"]);
    assert_eq!(spoken(), "", "the card was written at this commit");

    // The clock of a commit counts whole seconds: let one pass.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", "second"]);
    let said: serde_json::Value = serde_json::from_str(&spoken()).unwrap();
    let context = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
    assert_eq!(said["hookSpecificOutput"]["hookEventName"], "UserPromptSubmit");
    assert!(
        context.contains("the card `importer` of atlas") && context.contains("there is 1 commit since"),
        "{context}"
    );
    assert!(context.contains("ignore this"), "it asks for nothing that is not there: {context}");
    assert_eq!(spoken(), "", "once for each commit");

    nahuali(&["update", "importer", "--line", "merged"]);
    assert_eq!(spoken(), "", "a card written after the commit is not old");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    git(&["commit", "-q", "--allow-empty", "--no-verify", "-m", "third"]);
    nahuali(&["update", "importer", "--status", "done"]);
    assert_eq!(spoken(), "", "finished work is not asked about");
}

/// Every line nahuali kept about its own use in this memory.
fn uses(desk: &Desk) -> Vec<serde_json::Value> {
    let dir = desk.home().join("local").join("usage");
    let mut lines = Vec::new();
    for file in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let text = std::fs::read_to_string(file.path()).unwrap();
        lines.extend(text.lines().map(|l| serde_json::from_str::<serde_json::Value>(l).unwrap()));
    }
    lines
}

#[test]
fn its_own_use_is_kept_without_a_word_of_what_was_said() {
    let desk = Desk::new("uses");
    desk.run(&["status"]).ok();
    assert!(!desk.home().exists(), "a memory that does not exist is not created to count its use");

    desk.run(&["update", "importer", "--line", "salaries of cobalt", "--verified", "cargo test"]).ok();
    desk.run(&["recall", "lighthouse"]).ok();
    desk.run(&["recall", "salaries"]).ok();
    assert_eq!(desk.run(&["pending"]).code, 2);
    assert_eq!(desk.run(&["status", "--since", "7d"]).code, 2);
    assert_eq!(desk.run(&["the audit is on the 20th"]).code, 2);
    desk.before("s1", "git push");

    let lines = uses(&desk);
    let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
    for said in ["salaries of cobalt", "cargo test", "lighthouse", "audit is on"] {
        assert!(!text.contains(said), "what was said is never kept ({said}): {text}");
    }
    let update = lines.iter().find(|l| l["verb"] == "update").unwrap();
    assert_eq!(update["flags"], serde_json::json!(["line", "verified"]));
    assert_eq!((update["outcome"].as_str(), update["by"].as_str()), (Some("ok"), Some("builder")));
    assert_eq!(update["project"], "atlas");
    assert_eq!(update["surface"], "cli");
    assert!(update["ms"].is_u64() && update["version"].is_string(), "{update}");
    let empty = lines.iter().find(|l| l["verb"] == "recall").unwrap();
    assert_eq!(empty["counts"], serde_json::json!({ "found": 0, "near": 0 }));
    let unknown: Vec<_> = lines.iter().filter(|l| l["kind"] == "unknown-verb").collect();
    assert_eq!(unknown[0]["unknown"], "pending");
    assert_eq!(unknown[1]["unknown"], "(not a word)", "a sentence typed as a verb is not kept");
    let flag = lines.iter().find(|l| l["kind"] == "unknown-flag").unwrap();
    assert_eq!((flag["verb"].as_str(), flag["unknown"].as_str()), (Some("status"), Some("--since")));
    let hook = lines.iter().find(|l| l["surface"] == "hook").unwrap();
    assert_eq!((hook["verb"].as_str(), hook["counts"]["said"].as_u64()), (Some("pre-tool"), Some(0)));

    let report = desk.run(&["usage"]).ok();
    assert!(report.starts_with("nahuali usage · the last 7 days · "), "{report}");
    for part in [
        "VERBS",
        "update",
        "NOT USED IN THE LAST 7 DAYS",
        "nahuali pending ×1",
        "--since on status ×1",
        "unknown-flag ×1",
        "2 asked · 1 came back with nothing (50%)",
        "pre-tool",
    ] {
        assert!(report.contains(part), "{part}: {report}");
    }
    let json: serde_json::Value =
        serde_json::from_str(&desk.run(&["usage", "--json", "--since", "all"]).ok()).unwrap();
    assert_eq!(json["recall"], serde_json::json!({ "asked": 2, "empty": 1 }));
    assert_eq!(json["verbs"]["update"]["calls"], 1);
    assert_eq!(json["unknown"]["nahuali pending"], 1);
    assert_eq!(desk.run(&["usage", "--since", "7w"]).code, 2);
}

#[test]
fn friction_is_said_on_purpose_and_shown_to_whoever_keeps_nahuali() {
    let desk = Desk::new("friction");
    let said =
        desk.run(&["usage", "--friction", "recall needs every word;  I had to guess three times"]).ok();
    assert!(said.starts_with("friction kept"), "{said}");
    let report = desk.run(&["usage"]).ok();
    assert!(report.contains("FRICTION"), "{report}");
    assert!(
        report.contains("builder · atlas · recall needs every word; I had to guess three times"),
        "{report}"
    );
    assert_eq!(uses(&desk).iter().filter(|l| l["friction"].is_string()).count(), 1, "kept once");
    assert_eq!(desk.run(&["usage", "--friction", "  "]).code, 2);
}

#[test]
fn when_use_is_not_to_be_recorded_nothing_is() {
    let desk = Desk::new("uses-off");
    desk.run(&["update", "importer", "--line", "started"]).ok();
    let before = uses(&desk).len();
    let off = |args: &[&str]| {
        let out = desk
            .command(&desk.root.join("work"))
            .env("NAHUALI_ACTOR", "builder")
            .env("NAHUALI_PROJECT", "atlas")
            .env("NAHUALI_USAGE", "off")
            .env("HOME", &desk.root)
            .args(args)
            .output()
            .unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string())
    };
    assert_eq!(off(&["status"]).0, Some(0));
    assert_eq!(off(&["nope"]).0, Some(2));
    assert_eq!(
        off(&["usage", "--friction", "slow"]).0,
        Some(1),
        "friction that cannot be kept is not said to be"
    );
    assert_eq!(uses(&desk).len(), before, "nothing was added");
    assert!(off(&["doctor"]).1.contains("not recorded: NAHUALI_USAGE is off"));
    assert!(desk.feed(&["doctor"], "").ok().contains("lines this month"));
}

#[test]
fn every_verb_says_what_it_takes_when_asked_for_help() {
    let desk = Desk::new("help");
    desk.run(&["update", "importer", "--line", "started"]).ok();
    let events = desk.run(&["export"]).ok();
    // Before, a verb refused `--help` as a flag it does not take.
    let setup = desk.run(&["setup", "--help"]).ok();
    assert!(setup.contains("nahuali setup [--hooks]") && setup.contains("--meaning"), "{setup}");
    assert!(setup.contains("\neverywhere\n"), "what every command takes goes with it: {setup}");
    assert!(!setup.contains("nahuali recall"), "only that verb: {setup}");
    assert_eq!(desk.run(&["setup", "-h"]).ok(), setup);
    assert_eq!(desk.run(&["help", "setup"]).ok(), setup);

    let update = desk.run(&["update", "importer", "--line", "x", "--help"]).ok();
    assert!(update.contains("\nupdate WORK\n  --line") && update.contains("--verified"), "{update}");
    assert_eq!(desk.run(&["export"]).ok(), events, "asking for help wrote nothing");

    let all = desk.run(&["help"]).ok();
    assert!(all.starts_with("nahuali: a working memory") && all.contains("\na team\n"), "{all}");
    assert_eq!(desk.run(&["--help"]).ok(), all);

    let nope = desk.run(&["nope", "--help"]);
    assert_eq!(nope.code, 2);
    assert!(nope.err.contains("`nope` is not something nahuali does"), "{}", nope.err);
    assert_eq!(desk.run(&["help", "nope"]).code, 2);

    let lines = uses(&desk);
    let helped: Vec<_> =
        lines.iter().filter_map(|l| l["verb"].as_str()).filter(|v| v.starts_with("help")).collect();
    assert_eq!(
        helped,
        ["help setup", "help setup", "help setup", "help update", "help", "help", "help nope", "help nope"]
    );
    let unknown: Vec<_> = lines.iter().filter(|l| l["kind"] == "unknown-verb").collect();
    assert!(unknown.iter().all(|l| l["unknown"] == "nope"), "{unknown:?}");
}

#[test]
fn a_verb_of_the_old_nahuali_is_refused_with_what_to_use_now() {
    let desk = Desk::new("old-verbs");
    desk.run(&["update", "importer", "--line", "started"]).ok();
    let pending = desk.run(&["pending"]);
    assert_eq!(pending.code, 2);
    assert!(
        pending.err.contains(
            "`pending` was a verb of the old nahuali; what waits on the person and the work in motion is `nahuali status`"
        ),
        "{}",
        pending.err
    );
    let done = desk.run(&["intention-complete", "importer"]);
    assert_eq!(done.code, 2);
    assert!(done.err.contains("`nahuali update WORK --status done`"), "{}", done.err);
    for (old, now) in
        [("remember", "nahuali note"), ("procedure", "nahuali learn"), ("backup", "nahuali export")]
    {
        let said = desk.run(&[old, "x"]);
        assert_eq!(said.code, 2);
        assert!(said.err.contains(now), "{old}: {}", said.err);
    }

    let lines = uses(&desk);
    let unknown: Vec<_> = lines.iter().filter(|l| l["kind"] == "unknown-verb").collect();
    assert_eq!(unknown.len(), 5, "still a verb nahuali does not have: {lines:?}");
    assert_eq!(unknown[0]["unknown"], "pending");
    let report = desk.run(&["usage"]).ok();
    assert!(
        report.contains("nahuali pending ×1") && report.contains("nahuali intention-complete ×1"),
        "{report}"
    );
}

#[test]
fn what_doctor_finds_to_look_at_is_not_counted_as_a_failure() {
    let desk = Desk::new("told");
    desk.run(&["update", "importer", "--line", "started"]).ok();
    // A tool that runs agents and was never told: doctor has something to say.
    std::fs::create_dir_all(desk.root.join(".claude")).unwrap();
    assert_eq!(desk.feed(&["doctor"], "").code, 1, "its exit status says so, as before");
    assert_eq!(desk.run(&["status", "--since", "7d"]).code, 2);
    let told = uses(&desk).into_iter().find(|l| l["verb"] == "doctor").unwrap();
    assert_eq!((told["outcome"].as_str(), told.get("kind")), (Some("told"), None), "{told}");

    // A line written before `told` was an outcome of its own still reads.
    let month = told["at"].as_str().unwrap()[..7].to_string();
    let old = serde_json::json!({
        "v": 1, "at": told["at"], "surface": "cli", "verb": "doctor", "by": "builder", "ms": 5,
        "outcome": "error", "kind": "told", "version": "0.1.0",
    });
    let file = desk.home().join("local").join("usage").join(format!("{month}.jsonl"));
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str(&format!("{old}\n"));
    std::fs::write(&file, text).unwrap();

    let json: serde_json::Value = serde_json::from_str(&desk.run(&["usage", "--json"]).ok()).unwrap();
    let doctor = &json["verbs"]["doctor"];
    assert_eq!(
        (doctor["calls"].as_u64(), doctor["failed"].as_u64(), doctor["told"].as_u64()),
        (Some(2), Some(0), Some(2))
    );
    assert_eq!(json["verbs"]["status"]["failed"], 1, "a real failure is still one");
    let report = desk.run(&["usage"]).ok();
    let row = report.lines().find(|l| l.trim_start().starts_with("doctor")).unwrap();
    assert_eq!(row.split_whitespace().take(4).collect::<Vec<_>>(), ["doctor", "2", "0", "2"], "{report}");
    assert!(!report.contains(" told ×"), "not among what failed: {report}");
}

#[test]
fn a_command_with_another_temporary_directory_finds_the_same_keeper() {
    let desk = Desk::new("tmpdir");
    let other = desk.root.join("elsewhere");
    std::fs::create_dir_all(&other).unwrap();
    desk.run(&["update", "importer", "--line", "ready"]).ok();
    let from_elsewhere = |args: &[&str]| {
        let mut c = desk.command(&desk.root.join("work"));
        c.env("TMPDIR", &other).env("NAHUALI_PROJECT", "atlas").env("NAHUALI_ACTOR", "builder").args(args);
        Said::of(c.output().unwrap()).ok()
    };
    assert!(from_elsewhere(&["status"]).contains("importer  moving · ready"));
    from_elsewhere(&["update", "exporter", "--line", "written from there"]);
    assert!(desk.run(&["status"]).ok().contains("written from there"), "it is one memory");
}

#[test]
fn a_memory_with_a_very_long_path_is_kept_too() {
    let desk = Desk::new("long");
    let home = desk.root.join("a-directory-with-a-long-name-".repeat(5));
    let at = |args: &[&str]| {
        let mut c = desk.command(&desk.root.join("work"));
        c.env("NAHUALI_HOME", &home)
            .env("NAHUALI_PROJECT", "atlas")
            .env("NAHUALI_ACTOR", "builder")
            .args(args);
        Said::of(c.output().unwrap()).ok()
    };
    at(&["update", "importer", "--line", "ready"]);
    assert!(at(&["status"]).contains("importer  moving · ready"));
    assert_eq!(at(&["stop"]), "the keeper left\n");
}

/// Everything in a directory, in bytes.
fn weight(dir: &Path) -> u64 {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| if e.path().is_dir() { weight(&e.path()) } else { e.metadata().map_or(0, |m| m.len()) })
        .sum()
}

#[test]
fn the_database_does_not_grow_because_the_keeper_comes_and_goes() {
    let desk = Desk::new("grows");
    for i in 0..30 {
        desk.run(&["note", &format!("Note number {i} about the importer and its many columns")]).ok();
    }
    desk.run(&["stop"]).ok();
    let once = weight(&desk.home().join("db"));
    for _ in 0..6 {
        assert!(desk.run(&["recall", "importer"]).ok().contains("the importer and its many columns"));
        desk.run(&["stop"]).ok();
    }
    let later = weight(&desk.home().join("db"));
    assert!(later < once + once / 4, "from {once} to {later} bytes with nothing written");
}

#[test]
fn whoever_reads_the_answer_may_leave_before_the_end() {
    let desk = Desk::new("pipe");
    desk.run(&["update", "importer", "--line", "ready"]).ok();
    let mut c = desk.command(&desk.root.join("work"));
    let mut child = c
        .env("NAHUALI_PROJECT", "atlas")
        .args(["status"])
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let said = child.wait_with_output().unwrap();
    assert!(!String::from_utf8_lossy(&said.stderr).contains("panicked"), "{said:?}");
}

#[test]
fn compacting_loses_nothing_but_the_commands_old_showings_held() {
    let desk = Desk::new("compact");
    let lesson = desk.run(&["learn", "Back up", "--moment", "migrating", "--when", "migrate up"]).ok();
    let id = lesson.split(['_', ':', ' ']).nth(1).unwrap().to_string();
    desk.run(&["update", "importer", "--line", "ready", "--verified", "cargo test"]).ok();
    desk.before("s1", "./migrate up");
    // What 0.1.1 wrote: brought in from a log, it loses the command at once.
    let old = desk
        .run(&["export"])
        .ok()
        .lines()
        .last()
        .unwrap()
        .replace(r#""doing":"""#, r#""doing":"psql hunter2""#);
    let mut renamed: serde_json::Value = serde_json::from_str(&old).unwrap();
    renamed["id"] = another_id(&renamed).into();
    std::fs::create_dir_all(desk.home().join("log")).unwrap();
    std::fs::write(desk.home().join("log").join("old.jsonl"), format!("{renamed}\n")).unwrap();
    desk.run(&["stop"]).ok();

    let before = desk.run(&["export"]).ok();
    assert_eq!(before.lines().count(), 4, "{before}");
    assert!(!before.contains("hunter2"), "{before}");
    let said = desk.run(&["compact"]).ok();
    assert!(said.starts_with("4 events, every one checked · from "), "{said}");
    assert_eq!(desk.run(&["export"]).ok(), before, "every event, in its order, as it was");
    assert!(desk.run(&["lessons"]).ok().contains(&id));
    assert!(desk.run(&["recall", "ready"]).ok().contains("importer"), "and it can be searched");
    assert!(!desk.home().join("db.before").exists() && !desk.home().join("db.new").exists());

    // Cut short between its last two steps, nothing is lost either.
    desk.run(&["stop"]).ok();
    std::fs::rename(desk.home().join("db"), desk.home().join("db.before")).unwrap();
    assert_eq!(desk.run(&["export"]).ok(), before);
}

#[test]
fn what_can_only_mean_one_thing_is_taken_as_it() {
    let desk = Desk::new("taken");
    desk.run(&["update", "importer", "--summary", "reading the files", "--state", "in-progress"]).ok();
    assert!(desk.run(&["ask", "Which format?", "--holds", "importer"]).ok().starts_with("ask:"));
    assert!(desk.run(&["status"]).ok().contains("importer  waiting on ask:"));
    let said = desk.run(&["update", "atlas/exporter", "--blocked", "the audit", "--status", "moving"]).ok();
    assert_eq!(said, "atlas/exporter · blocked by the audit\n", "as the board of every project names it");
    assert!(
        desk.run(&["update", "borealis/exporter", "--project", "cobalt", "--line", "x"])
            .err
            .contains("another")
    );
    let said = desk.run(&["learn", "Rebase first", "--when", "git push"]).ok();
    assert!(said.starts_with("lesson:"), "{said}");
    assert!(desk.run(&["lessons"]).ok().contains("when: before `git push`"));
}

#[test]
fn a_long_line_is_kept_whole_and_shown_by_its_start() {
    let desk = Desk::new("whole");
    let long = format!("{}and the end of it", "word ".repeat(120));
    desk.run(&["update", "importer", "--line", &long, "--next", "review"]).ok();
    desk.run(&["update", "importer", "--done", "first part"]).ok();
    let status = desk.run(&["status"]).ok();
    assert!(status.contains("word …\n") && !status.contains("the end of it"), "{status}");
    let shown = desk.run(&["show", "importer"]).ok();
    assert!(shown.starts_with("atlas/importer · moving\n") && shown.contains("and the end of it"), "{shown}");
    assert!(shown.contains("HOW IT GOT HERE") && shown.contains("done: first part"), "{shown}");
    assert!(desk.run(&["status", "--json"]).ok().contains("and the end of it"));

    let note = desk.run(&["note", "The audit is on the 20th"]).ok();
    let name = note.split_whitespace().next().unwrap();
    assert!(desk.run(&["show", name]).ok().contains("The audit is on the 20th"));
    let ask = desk.run(&["ask", &format!("Which? {long}"), "--recommends", &long]).ok();
    let ask = ask.split_whitespace().next().unwrap().to_string();
    assert!(!desk.run(&["status"]).ok().contains("and the end of it"), "a question too");
    assert_eq!(desk.run(&["show", &ask]).ok().matches("and the end of it").count(), 2);
    assert!(desk.run(&["answer", &ask, &long]).err.contains("THE SAME WORDS"), "it is not said twice more");
    desk.run(&["answer", &ask, &long, "--own"]).ok();
    assert!(!desk.run(&["status"]).ok().contains("and the end of it"), "and an answer");
    assert!(desk.run(&["show", &ask]).ok().contains("and the end of it"));
    assert!(desk.run(&["show", "ghost"]).err.contains("no work called `ghost`"));
}

#[test]
fn outside_a_repository_a_card_goes_to_the_project_that_holds_it() {
    let desk = Desk::new("astray");
    desk.run(&["update", "importer", "--line", "ready"]).ok();
    let astray = desk.root.join("plates");
    std::fs::create_dir_all(&astray).unwrap();
    let there = |args: &[&str]| {
        // Never the repository this test runs in.
        let mut c = desk.command(&astray);
        Said::of(
            c.env("GIT_CEILING_DIRECTORIES", &desk.root)
                .env("NAHUALI_ACTOR", "b")
                .args(args)
                .output()
                .unwrap(),
        )
        .ok()
    };
    let said = there(&["update", "importer", "--line", "from elsewhere"]);
    assert!(
        said.starts_with("atlas/importer · moving · from elsewhere\n  in atlas, the project that"),
        "{said}"
    );
    let said = there(&["note", "About the importer", "--about", "importer"]);
    assert!(said.contains("kept in atlas\n  in atlas, the project that"), "{said}");
    let said = there(&["update", "drawings", "--line", "new"]);
    assert!(said.contains("this starts the project `plates`"), "{said}");
    let said = there(&["update", "drawings", "--line", "again"]);
    assert_eq!(said, "plates/drawings · moving · again\n", "said once");
}

#[test]
fn recall_says_how_many_there_are_and_not_only_how_many_it_shows() {
    let desk = Desk::new("of-all");
    for i in 0..12 {
        desk.run(&["note", &format!("Column {i} of the importer")]).ok();
    }
    let said = desk.run(&["recall", "importer"]).ok();
    assert!(
        said.starts_with("atlas · known about \"importer\": 8 of 12 things · `--limit 12` shows more\n"),
        "{said}"
    );
    assert!(
        desk.run(&["recall", "importer", "--limit", "12"])
            .ok()
            .starts_with("atlas · known about \"importer\": 12 things")
    );
}

#[test]
fn an_answer_is_the_lines_that_answer_and_not_the_whole_card() {
    let desk = Desk::new("lines");
    let mut args: Vec<String> =
        ["update", "importer", "--line", "reads four formats"].map(String::from).into();
    for i in 0..30 {
        args.extend(["--done".into(), format!("step {i} of the reader")]);
    }
    args.extend(
        ["--done", "backups are encrypted", "--next", "restore an encrypted backup"].map(String::from),
    );
    desk.run(&args.iter().map(String::as_str).collect::<Vec<_>>()).ok();

    let said = desk.run(&["recall", "encrypted backups"]).ok();
    assert!(said.contains("moving · reads four formats"), "where it stands: {said}");
    assert!(said.contains("done: backups are encrypted"), "{said}");
    assert!(said.contains("next: restore an encrypted backup"), "{said}");
    assert!(
        !said.contains("step 7") && said.contains("+30 more lines · nahuali show atlas/importer"),
        "{said}"
    );
    assert!(desk.run(&["show", "atlas/importer"]).ok().contains("step 7 of the reader"), "nothing is lost");
    let whole = desk.run(&["recall", "encrypted backups", "--json"]).ok();
    assert!(whole.contains("step 7 of the reader"), "a program gets it whole: {whole}");
    // What many lines hold is said by the latest of them.
    let said = desk.run(&["recall", "reader step"]).ok();
    assert!(said.contains("step 29") && !said.contains("step 3 "), "{said}");

    desk.run(&["update", "cover", "--line", "drawn", "--done", "the logo", "--next", "print it"]).ok();
    let small = desk.run(&["recall", "logo"]).ok();
    assert!(
        small.contains("next: print it") && !small.contains("more lines"),
        "a short card is whole: {small}"
    );
}

#[test]
fn work_nobody_touches_goes_quiet_and_does_not_fill_the_board() {
    let desk = Desk::new("quiet");
    desk.run(&["update", "importer", "--line", "ready"]).ok();
    desk.run(&["update", "exporter", "--line", "half way"]).ok();
    // The same two, one of them said twenty days ago.
    let lines: Vec<String> = desk.run(&["export"]).ok().lines().map(str::to_string).collect();
    let mut old: serde_json::Value = serde_json::from_str(&lines[1]).unwrap();
    old["at"] = "2026-01-02T10:00:00Z".into();
    old["what"]["work"]["work"] = "drawings".into();
    old["id"] = another_id(&old).into();
    std::fs::create_dir_all(desk.home().join("log")).unwrap();
    std::fs::write(desk.home().join("log").join("old.jsonl"), format!("{old}\n")).unwrap();
    desk.run(&["stop"]).ok();
    let status = desk.run(&["status"]).ok();
    let (work, quiet) = status.split_once("\nQUIET").unwrap();
    assert!(work.contains("importer") && !work.contains("drawings"), "{status}");
    assert!(quiet.contains("  drawings  builder · "), "{status}");
    assert!(desk.run(&["show", "drawings"]).ok().starts_with("atlas/drawings · quiet\n"));
    let start = |desk: &Desk| {
        let input = serde_json::json!({ "session_id": "s1", "cwd": desk.root.join("work") }).to_string();
        desk.feed(&["hook", "session-start"], &input).ok()
    };
    let said = start(&desk);
    assert!(!said.contains("drawings") && said.contains("+1 piece of work nobody has touched"), "{said}");
    desk.run(&["update", "importer", "--status", "done"]).ok();
    desk.run(&["update", "exporter", "--status", "done"]).ok();
    assert!(start(&desk).contains("drawings"), "when all is quiet, what was said last is where to start");
    desk.run(&["update", "drawings", "--line", "back to it"]).ok();
    assert!(!desk.run(&["status"]).ok().contains("QUIET"), "one word brings it back");
}

#[test]
fn compacting_while_others_write_loses_nothing_of_theirs() {
    let desk = Desk::new("busy");
    desk.run(&["update", "first", "--line", "starts the keeper"]).ok();
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let desk = &desk;
            scope.spawn(move || {
                for i in 0..8 {
                    desk.run(&["update", &format!("work-{writer}-{i}"), "--line", "written meanwhile"]).ok();
                }
            });
        }
        for _ in 0..2 {
            let said = desk.run(&["compact"]).ok();
            assert!(said.contains("every one checked"), "{said}");
        }
    });
    assert_eq!(desk.run(&["export"]).ok().lines().count(), 33);
    assert!(!desk.home().join("local").join("compacting").exists());
}

/// An id beside the one an event has, and never the same.
fn another_id(event: &serde_json::Value) -> String {
    let (rest, last) = event["id"].as_str().unwrap().split_at(25);
    format!("{rest}{}", if last == "Z" { "Y" } else { "Z" })
}

/// What Claude Code writes in its record of a session when a call fails.
fn record_failure(record: &Path, id: &str, error: &str) {
    use std::io::Write;
    std::fs::create_dir_all(record.parent().unwrap()).unwrap();
    let line = serde_json::json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": id, "is_error": true, "content": error } ] } });
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(record).unwrap();
    writeln!(file, "{line}").unwrap();
}

/// A hook of Claude Code, with the record of its session.
fn claude(desk: &Desk, kind: &str, session: &str, more: serde_json::Value) -> String {
    let mut input = serde_json::json!({
        "session_id": session, "cwd": desk.root.join("work"), "tool_name": "Bash", "tool_input": { "command": "ls" },
        "transcript_path": desk.root.join("records").join(format!("{session}.jsonl")),
    });
    input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    let out = desk.feed(&["hook", kind, "claude-code"], &input.to_string()).ok();
    if out.is_empty() {
        return out;
    }
    let out: serde_json::Value = serde_json::from_str(&out).unwrap();
    out["hookSpecificOutput"]["additionalContext"].as_str().unwrap_or_default().to_string()
}

#[test]
fn whether_telling_helps_is_compared_only_when_asked() {
    let desk = Desk::new("control");
    desk.run(&["update", "importer", "--line", "tests green"]).ok();
    assert!(!desk.run(&["failing"]).ok().contains("DOES TELLING HELP"), "off until someone asks");
    for wrong in ["1", "often", "0"] {
        assert_eq!(desk.run(&["failing", "--control", wrong]).code, 2, "{wrong}");
    }
    assert!(desk.run(&["failing", "--control", "2"]).ok().contains("one session in 2"));
    let record = |session: &str| desk.root.join(format!("{session}.jsonl"));
    let hook = |kind: &str, session: &str| {
        let input = serde_json::json!({ "session_id": session, "transcript_path": record(session),
            "cwd": desk.root.join("work"), "source": "startup", "tool_name": "Bash",
            "tool_input": { "command": "ls" } });
        desk.feed(&["hook", kind, "claude-code"], &input.to_string()).ok()
    };
    let failure = serde_json::json!({ "type": "user", "message": { "content": [{ "type": "tool_result",
        "tool_use_id": "t", "is_error": true, "content": "fatal: '/w/x' already exists" }] } });
    for session in ["a", "b", "c"] {
        std::fs::write(record(session), format!("{failure}\n")).unwrap();
        hook("pre-tool", session);
    }
    let told = (0..24).filter(|i| hook("session-start", &format!("s{i}")).contains("already exists")).count();
    assert!((4..=20).contains(&told), "some are told and some are not: {told}");
    let failing = desk.run(&["failing"]).ok();
    assert!(
        failing.contains(&format!("told 0 of {told} (0%) · not told 0 of {} (0%)", 24 - told)),
        "{failing}"
    );
    assert!(failing.contains("it cannot be said yet"), "{failing}");
    desk.run(&["failing", "--control", "off"]).ok();
    assert!(!desk.run(&["failing"]).ok().contains("DOES TELLING HELP"));
    assert!(
        (0..8).all(|i| hook("session-start", &format!("z{i}")).contains("already exists")),
        "all are told"
    );
}

#[test]
fn what_keeps_failing_is_learned_without_anyone_writing_it_down() {
    let desk = Desk::new("failing");
    let none = serde_json::json!({});
    desk.run(&["update", "importer", "--line", "reads the formats"]).ok();
    assert!(desk.run(&["failing"]).ok().contains("nothing has failed"), "nothing yet");
    let record = |session: &str| desk.root.join("records").join(format!("{session}.jsonl"));
    for session in ["s1", "s2", "s3"] {
        record_failure(
            &record(session),
            "t1",
            &format!("Exit code 128\nfatal: '/w/{session}' already exists"),
        );
        assert_eq!(claude(&desk, "pre-tool", session, none.clone()), "", "not yet something that repeats");
    }

    // The fourth hears of it before it does anything, and so does an agent
    // that starts within its session.
    let begins = claude(&desk, "session-start", "s4", serde_json::json!({ "source": "startup" }));
    assert!(begins.contains("importer") && begins.contains("3 agents  fatal: … already exists"), "{begins}");
    let within = claude(&desk, "subagent-start", "s4", serde_json::json!({ "agent_id": "a1" }));
    assert!(within.contains("already exists") && !within.contains("importer"), "{within}");

    // When it happens to it all the same, it is told once, and how to leave
    // what avoids it.
    record_failure(&record("s4"), "t1", "Exit code 128\nfatal: '/w/s4' already exists");
    record_failure(&record("s4"), "t9", "error: something of this one time alone");
    let said = claude(&desk, "pre-tool", "s4", none.clone());
    assert!(said.contains("stopped 3 other agents") && said.contains("--fails"), "{said}");
    assert_eq!(claude(&desk, "pre-tool", "s4", none.clone()), "", "once");

    // From then on what it learned comes with the failure, to each agent once.
    let learned =
        desk.run(&["learn", "Name the worktree after the branch", "--fails", "already exists fatal"]).ok();
    assert!(learned.contains("is told after something fails with"), "{learned}");
    let failing = desk.run(&["failing"]).ok();
    assert!(failing.contains("told to 2 when they started; 1 ran into it all the same"), "{failing}");
    assert!(
        failing.contains("4 agents of claude-code") && failing.contains("Name the worktree after the branch"),
        "{failing}"
    );
    record_failure(&record("s5"), "t1", "fatal: '/w/s5' already exists");
    let said = claude(&desk, "pre-tool", "s5", none.clone());
    assert!(said.contains("about what has just failed") && said.contains("Name the worktree"), "{said}");
    record_failure(&record("s5"), "t2", "fatal: '/w/s5b' already exists");
    assert_eq!(claude(&desk, "pre-tool", "s5", none.clone()), "", "once");
    let own = desk.root.join("records/s5/subagents/agent-a9.jsonl");
    record_failure(&own, "t1", "fatal: '/w/s5c' already exists");
    let said = claude(&desk, "pre-tool", "s5", serde_json::json!({ "agent_id": "a9" }));
    assert!(said.contains("Name the worktree"), "another agent of the same session was not told: {said}");
    assert!(desk.run(&["check", "git worktree add x"]).ok().contains("no lesson applies"));
}

#[test]
fn after_a_compaction_an_agent_is_given_back_what_it_wrote_and_what_it_was_told() {
    let desk = Desk::new("compacted");
    desk.run(&["learn", "Back up first", "--when", "migrate up"]).ok();
    for (line, done) in [("reads one format", "the parser"), ("reads two formats", "the second parser")] {
        let mut command = desk.command(&desk.root.join("work"));
        command.env("NAHUALI_ACTOR", "builder").env("NAHUALI_PROJECT", "atlas").env("NAHUALI_SESSION", "s1");
        Said::of(command.args(["update", "importer", "--line", line, "--done", done]).output().unwrap()).ok();
    }
    let up = serde_json::json!({ "tool_input": { "command": "bin/migrate up" } });
    assert!(claude(&desk, "pre-tool", "s1", up.clone()).contains("Back up first"));
    assert_eq!(claude(&desk, "pre-tool", "s1", up.clone()), "", "once");

    let begins = claude(&desk, "session-start", "s1", serde_json::json!({ "source": "startup" }));
    assert!(!begins.contains("was compacted"), "{begins}");
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let again = claude(&desk, "session-start", "s1", serde_json::json!({ "source": "compact" }));
    assert!(again.contains("was compacted") && again.contains("done: the parser"), "{again}");
    let other = claude(&desk, "session-start", "s2", serde_json::json!({ "source": "compact" }));
    assert!(!other.contains("was compacted"), "it wrote nothing: {other}");

    assert!(
        claude(&desk, "pre-tool", "s1", up.clone()).contains("Back up first"),
        "it can no longer read it"
    );
    assert_eq!(claude(&desk, "pre-tool", "s1", up), "", "once again");
}

#[test]
fn a_lesson_no_command_shows_is_listed_by_its_moment_when_a_session_starts() {
    let desk = Desk::new("moments");
    let said = desk.run(&["learn", "Look at it in both themes", "--moment", "when changing colours"]).ok();
    assert!(said.contains("no command is marked"), "{said}");
    let said = desk.run(&["learn", "Back up first", "--when", "migrate up"]).ok();
    assert!(!said.contains("no command is marked"), "{said}");
    desk.run(&["learn", "Name it after the branch", "--fails", "fatal already exists"]).ok();
    let none = serde_json::json!({});
    let begins = claude(&desk, "session-start", "s1", none.clone());
    assert!(begins.contains("when changing colours") && begins.contains("nahuali show"), "{begins}");
    assert!(!begins.contains("both themes"), "its moment, not the whole of it: {begins}");
    assert!(!begins.contains("migrate up") && !begins.contains("already exists"), "{begins}");

    // However many there are, the start of a session stays short.
    for i in 0..60 {
        let moment =
            format!("when drawing the slice number {i} of the great map of the atlas, with all its borders");
        desk.run(&["learn", &format!("Rule {i}"), "--moment", &moment]).ok();
    }
    let begins = claude(&desk, "session-start", "s2", none);
    assert!(begins.len() < 3000 && begins.contains(" more · `nahuali lessons`"), "{} {begins}", begins.len());
    assert!(begins.contains("number 59") && !begins.contains("number 3 "), "the newest: {begins}");
}

#[test]
fn antigravity_is_told_of_a_failure_at_its_next_call_to_the_model() {
    use std::io::Write;
    let desk = Desk::new("agy-fails");
    desk.run(&["update", "importer", "--line", "reads the formats"]).ok();
    let hook = |kind: &str, session: &str, more: serde_json::Value| {
        let mut input = serde_json::json!({
            "conversationId": session, "cwd": desk.root.join("work"),
            "transcriptPath": desk.root.join("records").join(session),
        });
        input.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        desk.feed(&["hook", kind, "antigravity"], &input.to_string()).ok()
    };
    let fails = |session: &str| {
        std::fs::create_dir_all(desk.root.join("records")).unwrap();
        let line = serde_json::json!({ "source": "MODEL", "type": "GENERIC", "status": "DONE", "exit_code": 128,
            "content": format!("Command exited with code 128.\n\nCommand output:\nfatal: '/w/{session}' already exists") });
        let record = desk.root.join("records").join(session);
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(record).unwrap();
        writeln!(file, "{line}").unwrap();
    };
    let next = || serde_json::json!({ "invocationNum": 3 });
    for session in ["c1", "c2", "c3"] {
        fails(session);
        assert_eq!(hook("prompt", session, next()), "", "not yet something that repeats");
    }
    let begins = hook("session-start", "c4", serde_json::json!({}));
    assert!(
        begins.contains("injectSteps") && begins.contains("3 agents  fatal: … already exists"),
        "{begins}"
    );
    fails("c4");
    let said = hook("prompt", "c4", next());
    assert!(said.contains("injectSteps") && said.contains("stopped 3 other agents"), "{said}");
    assert_eq!(hook("prompt", "c4", next()), "", "once");

    desk.run(&["learn", "Name the worktree after the branch", "--fails", "already exists fatal"]).ok();
    fails("c5");
    let command =
        serde_json::json!({ "toolCall": { "name": "run_command", "args": { "CommandLine": "ls" } } });
    assert_eq!(hook("pre-tool", "c5", command), "", "any answer would refuse the command");
    assert!(hook("prompt", "c5", next()).contains("Name the worktree after the branch"));
    fails("c5");
    assert_eq!(hook("prompt", "c5", next()), "", "once");
    let failing = desk.run(&["failing"]).ok();
    assert!(failing.contains("5 agents of antigravity"), "{failing}");
    assert!(failing.contains("told to 1 when they started; 1 ran into it"), "{failing}");
}

/// The name of the lesson a command has just recorded.
fn learned(desk: &Desk, args: &[&str]) -> (String, String) {
    let said = desk.run(args).ok();
    let name = said.strip_prefix("lesson:").and_then(|s| s.split(' ').next()).expect("a lesson").to_string();
    (name, said)
}

#[test]
fn a_correction_reaches_wherever_what_it_corrects_did() {
    let desk = Desk::new("replaces");
    let (old, _) = learned(&desk, &["learn", "Draw with model 1", "--when", "draw --size", "--everywhere"]);
    let (own, _) = learned(&desk, &["learn", "Draw small", "--moment", "before drawing", "--stop"]);
    let (new, said) = learned(
        &desk,
        &["learn", "Draw with model 2", "--replaces", &old, "--replaces", &format!("lesson:{own}")],
    );
    assert!(said.contains("in force in every project") && said.contains("stops the act once"), "{said}");
    assert!(said.contains(&format!("in the place of lesson:{old} and lesson:{own}")), "{said}");

    // Another project hears the new one alone, by the words of the old.
    let there = desk.run(&["check", "draw --size 4", "--project", "borealis"]).ok();
    assert!(there.contains("Draw with model 2") && !there.contains("model 1"), "{there}");
    let shown = desk.run(&["show", &format!("lesson:{old}")]).ok();
    assert!(shown.contains(&format!("replaced by lesson:{new}")), "nothing is lost: {shown}");

    let again = desk.run(&["learn", "Draw with model 3", "--replaces", &old]);
    assert!(again.code != 0 && again.err.contains("no longer kept"), "{}", again.err);
    let (a, _) = learned(&desk, &["learn", "One", "--when", "one two"]);
    let (b, _) = learned(&desk, &["learn", "Two", "--when", "three four", "--project", "borealis"]);
    let both = desk.run(&["learn", "Both", "--replaces", &a, "--replaces", &b]);
    assert!(both.code != 0 && both.err.contains("atlas and borealis"), "{}", both.err);
    assert!(desk.run(&["lessons"]).ok().contains("One"), "a refusal changes nothing");
    let (_, said) = learned(&desk, &["learn", "Two again", "--replaces", &b]);
    assert!(said.contains("in force in borealis"), "it stays where the old one was: {said}");
}

#[test]
fn a_dream_finds_what_is_out_of_date_and_changes_nothing() {
    let desk = Desk::with_meaning("dream");
    assert!(desk.run(&["dream"]).ok().contains("nothing to put right"));
    let (old, _) = learned(
        &desk,
        &["learn", "Draw the maps with painter-6.2, never by hand", "--when", "draw map", "--everywhere"],
    );
    std::thread::sleep(std::time::Duration::from_millis(1100));
    let (new, _) =
        learned(&desk, &["learn", "painter-6.3 took the place of painter-6.2", "--when", "draw map"]);
    let (lost, _) = learned(
        &desk,
        &["learn", "Check it with /usr/bin/atlas-check.sh before you send it", "--when", "send map"],
    );
    learned(&desk, &["learn", "Start it with /usr/bin/env, whatever the machine", "--when", "start map"]);
    let before = desk.run(&["export"]).ok();

    let found = desk.run(&["dream"]).ok();
    assert!(found.contains("2 things to put right. Nothing was changed"), "{found}");
    assert!(found.contains("one lesson names painter-6.2, and a later one painter-6.3"), "{found}");
    assert!(found.contains(&format!("nahuali learn \"…\" --replaces {old} --replaces {new}")), "{found}");
    assert!(found.contains("/usr/bin/atlas-check.sh, which is not on this machine"), "{found}");
    assert_eq!(desk.run(&["export"]).ok(), before, "it only looks");

    // What was corrected is no longer found, nor what was judged right.
    desk.run(&["learn", "Check it with the atlas command", "--replaces", &lost]).ok();
    let found: serde_json::Value = serde_json::from_str(&desk.run(&["dream", "--json"]).ok()).unwrap();
    assert_eq!(found["found"].as_array().unwrap().len(), 1, "{found}");
    let name = found["found"][0]["name"].as_str().unwrap();
    assert!(desk.run(&["dream", "--fine", "zzzzzz"]).err.contains("nothing found here"));
    desk.run(&["dream", "--fine", &format!("dream:{name}")]).ok();
    assert!(desk.run(&["dream"]).ok().contains("nothing to put right"));
}

#[test]
fn a_dream_gathers_what_was_said_more_than_once() {
    let desk = Desk::new("dream-twice");
    for rule in [
        "Never stop to ask before a small local change",
        "Before a small local change, never stop and ask",
        "Export every map in both themes",
    ] {
        desk.run(&["learn", rule, "--when", "git commit"]).ok();
    }
    let found = desk.run(&["dream"]).ok();
    assert!(found.contains("2 lessons may say the same") && !found.contains("both themes"), "{found}");
    let settle =
        found.lines().find_map(|l| l.trim().strip_prefix("if one can say it all: nahuali ")).unwrap();
    let names: Vec<&str> = settle.split(' ').filter(|w| w.len() == 6 && *w != "learn").collect();
    desk.run(&[
        "learn",
        "Do small local changes without asking",
        "--replaces",
        names[0],
        "--replaces",
        names[1],
    ])
    .ok();
    assert!(desk.run(&["dream"]).ok().contains("nothing to put right"));
}

#[test]
fn a_dream_shows_how_others_got_past_a_failure_and_is_named_once_a_day() {
    let desk = Desk::new("dream-fails");
    desk.run(&["update", "importer", "--line", "reads the formats"]).ok();
    let none = serde_json::json!({});
    for session in ["s1", "s2", "s3"] {
        let record = desk.root.join("records").join(format!("{session}.jsonl"));
        std::fs::create_dir_all(record.parent().unwrap()).unwrap();
        let tried = |id: &str, command: &str| {
            format!(
                "{}\n",
                serde_json::json!({ "type": "assistant", "message": { "content": [
                { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": command } } ] } })
            )
        };
        std::fs::write(&record, tried("t1", "timeout 60 bin/build --all maps")).unwrap();
        record_failure(&record, "t1", "(eval):1: command not found: timeout");
        let mut text = std::fs::read_to_string(&record).unwrap();
        text.push_str(&tried("t2", "bin/build --all maps"));
        std::fs::write(&record, text).unwrap();
        claude(&desk, "pre-tool", session, none.clone());
    }
    // Whoever fails the same way is told what worked, without asking.
    let record = desk.root.join("records").join("s9.jsonl");
    std::fs::write(&record, "").unwrap();
    claude(&desk, "pre-tool", "s9", none.clone());
    record_failure(&record, "t1", "(eval):1: command not found: timeout");
    let said = claude(&desk, "pre-tool", "s9", none.clone());
    assert!(said.contains("one of them got past it"), "{said}");
    assert!(said.contains("worked: bin/build --all maps"), "{said}");

    let begins = claude(&desk, "session-start", "s4", none.clone());
    assert!(begins.contains("may have to be put right (nobody learned)"), "{begins}");
    let again = claude(&desk, "session-start", "s5", none);
    assert!(!again.contains("put right"), "once a day: {again}");

    let found = desk.run(&["dream"]).ok();
    assert!(
        found.contains("4 agents ran into this") && found.contains("failed: timeout 60 bin/build"),
        "{found}"
    );
    assert!(found.contains("worked: bin/build --all maps"), "{found}");
    desk.run(&["learn", "There is no timeout here: run it without", "--fails", "command not found timeout"])
        .ok();
    assert!(desk.run(&["dream"]).ok().contains("nothing to put right"));
}

#[test]
fn a_mark_no_command_has_does_not_hide_a_lesson() {
    let desk = Desk::new("lists");
    let list = desk.run(&["learn", "Say it plainly", "--when", "copy, words, ui"]);
    assert!(list.code != 0 && list.err.contains("--when \"copy\" --when \"words\""), "{}", list.err);
    let one = desk.run(&["learn", "Draw small", "--when", "draw.sh"]).ok();
    assert!(!one.contains("plain word"), "a name of its own is no common word: {one}");

    // Lists kept from before are told by their moment, as if they had no mark.
    let mut event: serde_json::Value =
        serde_json::from_str(desk.run(&["export"]).ok().lines().next().unwrap()).unwrap();
    event["id"] = another_id(&event).into();
    event["what"]["learn"] = serde_json::json!({ "lesson": "w0rds1", "rule": "Say it plainly",
        "moment": "before writing for people", "when": ["copy, words, ui"] });
    let old = Desk::new("lists-old");
    std::fs::create_dir_all(old.home().join("log")).unwrap();
    std::fs::write(old.home().join("log").join("old.jsonl"), format!("{event}\n")).unwrap();
    let begins = claude(&old, "session-start", "s1", serde_json::json!({}));
    assert!(begins.contains("lesson:w0rds1  before writing for people"), "{begins}");
}

#[test]
fn a_doubt_comes_with_the_lesson_and_nobody_asks_for_it() {
    let desk = Desk::new("doubts");
    let (old, _) =
        learned(&desk, &["learn", "Draw the maps with painter-6.2", "--when", "draw map", "--everywhere"]);
    std::thread::sleep(std::time::Duration::from_millis(1100));
    // Learned on another project: the old one is told here all the same.
    let (new, _) = learned(
        &desk,
        &["learn", "painter-6.3 took its place", "--when", "paint now", "--project", "borealis"],
    );
    let (lost, _) = learned(&desk, &["learn", "Check it with /usr/bin/atlas-check.sh", "--when", "send map"]);

    let doing = |command: &str| serde_json::json!({ "tool_input": { "command": command } });
    let before = claude(&desk, "pre-tool", "s1", doing("draw map --all"));
    assert!(before.contains("in doubt: it names painter-6.2, and a later lesson painter-6.3"), "{before}");
    assert!(before.contains("painter-6.3 took its place"), "what the later one says: {before}");
    assert!(before.contains(&format!("--replaces {old} --replaces {new}")), "{before}");
    let gone = claude(&desk, "pre-tool", "s1", doing("send map"));
    assert!(gone.contains("in doubt: /usr/bin/atlas-check.sh is not on this machine"), "{gone}");
    assert!(desk.run(&["check", "draw map"]).ok().contains("in doubt: it names painter-6.2"));

    let usage = desk.run(&["usage"]).ok();
    assert!(usage.contains("told 2 lessons · 2 of them in doubt"), "{usage}");

    // Judged right as it is, it is told with no doubt.
    let name = gone.split("--fine ").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    desk.run(&["dream", "--fine", &name]).ok();
    let sure = claude(&desk, "pre-tool", "s2", doing("send map"));
    assert!(sure.contains(&lost) && !sure.contains("in doubt"), "{sure}");

    // The command it gave settles it.
    desk.run(&["learn", "Draw the maps with painter-6.3", "--replaces", &old, "--replaces", &new]).ok();
    let after = claude(&desk, "pre-tool", "s3", doing("draw map --all"));
    assert!(after.contains("Draw the maps with painter-6.3") && !after.contains("in doubt"), "{after}");
}

#[test]
fn a_lesson_one_word_brings_to_everyone_is_doubted_and_narrowed_without_saying_it_again() {
    let desk = Desk::new("wide");
    let (old, _) = learned(
        &desk,
        &[
            "learn",
            "Pin the tool to 2.0",
            "--moment",
            "when a project takes the tool to publish",
            "--when",
            "forge",
            "--when",
            "forge.lock",
            "--everywhere",
        ],
    );
    let (exact, _) = learned(&desk, &["learn", "Sign what you publish", "--when", "forge publish"]);
    for i in 0..19 {
        let said = desk.before(&format!("s{i}"), "forge publish --all").to_string();
        assert!(said.contains("Pin the tool") && !said.contains("in doubt"), "{i}: {said}");
    }
    assert!(!desk.run(&["dream"]).ok().contains("TOLD TOO WIDELY"));
    desk.before("s19", "forge publish --all");
    let said = desk.before("s20", "forge publish --all").to_string();
    assert!(said.contains("in doubt: 20 agents were told of it") && said.contains("`forge`"), "{said}");
    assert!(said.contains(&format!("nahuali learn --replaces {old} --when")), "{said}");
    assert_eq!(said.matches("in doubt").count(), 1, "two words are a moment, however often it comes: {said}");
    let found = desk.run(&["dream"]).ok();
    assert!(found.contains("TOLD TOO WIDELY") && !found.contains(&exact), "{found}");
    assert!(
        found.contains(&format!("--replaces {old} --when \"forge.lock\" --when \"TWO")),
        "a mark that is exact stays: {found}"
    );

    let nothing = desk.run(&["learn", "--replaces", &old]);
    assert!(nothing.code == 2 && nothing.err.contains("say what changes"), "{}", nothing.err);
    let (new, _) = learned(&desk, &["learn", "--replaces", &old, "--when", "forge add"]);
    let kept = desk.run(&["show", &new]).ok();
    assert!(kept.contains("Pin the tool to 2.0") && kept.contains("when a project takes the tool"), "{kept}");
    let said = desk.before("s21", "forge publish --all").to_string();
    assert!(!said.contains("Pin the tool") && said.contains("Sign what you publish"), "{said}");
    assert!(desk.before("s21", "forge add left").to_string().contains("Pin the tool"));

    // Whose rule it is does not change with when it is told, however often
    // that does. One that is said again is of who says it.
    let (mut hers, _) = learned(&desk, &["learn", "Ink before paint", "--when", "paint", "--from", "ada"]);
    for mark in ["paint sheet", "paint border"] {
        (hers, _) = learned(&desk, &["learn", "--replaces", &hers, "--when", mark]);
        let kept = desk.run(&["show", &hers]).ok();
        assert!(kept.contains("builder (from ada)"), "{kept}");
    }
    let (his, _) = learned(&desk, &["learn", "Ink after paint", "--replaces", &hers]);
    assert!(!desk.run(&["show", &his]).ok().contains("from ada"));

    // A moment that only repeated its words goes with the new ones.
    let (old, _) = learned(&desk, &["learn", "Close the lid", "--when", "kiln"]);
    let (new, _) = learned(&desk, &["learn", "--replaces", &old, "--when", "kiln fire"]);
    assert!(desk.run(&["show", &new]).ok().contains("before `kiln fire`"));
    let two = desk.run(&["learn", "--replaces", &new, "--replaces", &exact, "--when", "x y"]);
    assert!(two.code == 2 && two.err.contains("says all that they said"), "{}", two.err);
}

#[test]
fn a_question_nobody_answers_is_told_apart_and_doubted() {
    let desk = Desk::new("old-asks");
    let ago = |days: u64| {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
        nahuali_core::Time(now - days * 86_400).to_string()
    };
    desk.run(&["update", "importer", "--line", "reads the formats"]).ok();
    for (question, more) in [
        ("Ship the importer behind a flag?", &["--work", "importer", "--recommends", "behind it"][..]),
        ("May /usr/bin/atlas-cache be removed?", &[][..]),
        ("Which logo goes on the cover?", &[][..]),
    ] {
        desk.run(&[&["ask", question], more].concat()).ok();
    }
    // The same memory, with the first two asked ten days ago.
    let mut asked = 0;
    let past: String = desk
        .run(&["export"])
        .ok()
        .lines()
        .map(|line| {
            let mut event: serde_json::Value = serde_json::from_str(line).unwrap();
            if event["what"].get("ask").is_some() {
                asked += 1;
                if asked < 3 {
                    event["at"] = ago(10).into();
                }
            }
            format!("{event}\n")
        })
        .collect();
    let old = Desk::new("old-asks-then");
    std::fs::create_dir_all(old.home().join("log")).unwrap();
    std::fs::write(old.home().join("log").join("old.jsonl"), past).unwrap();

    let begins = claude(&old, "session-start", "s1", serde_json::json!({}));
    assert!(begins.contains("3 waiting on the person (2 for more than a week)"), "{begins}");
    let (recent, late) = begins.split_once("ASKED MORE THAN A WEEK AGO").expect("a part of its own");
    assert!(recent.contains("Which logo") && !recent.contains("behind a flag"), "{begins}");
    assert!(late.contains("/usr/bin/atlas-cache is not on this machine"), "{late}");
    assert!(!late.contains("recommends"), "one line each: {late}");
    assert!(old.run(&["status"]).ok().contains("recommends behind it"), "whole when asked for");

    // Whoever finishes the work is told of the question it held.
    let done = old.run(&["update", "importer", "--status", "done"]).ok();
    assert!(done.contains("still waits on the person for it: Ship the importer"), "{done}");
    let found = old.run(&["dream"]).ok();
    assert!(found.contains("2 questions have waited on the person"), "{found}");
    assert!(found.contains("the work it holds, importer, is finished"), "{found}");

    let name = done.split("ask:").nth(1).unwrap().split_whitespace().next().unwrap().to_string();
    old.run(&["answer", &name, "it went out without one", "--withdraw"]).ok();
    assert!(old.run(&["dream"]).ok().contains("1 question has waited"));
}

#[test]
fn the_board_leaves_when_asked_in_a_terminal_that_does_not_answer() {
    use std::io::{Read, Write};
    let desk = Desk::new("silent-terminal");
    desk.run(&["update", "importer", "--line", "tests green"]).ok();
    // `script` gives it a terminal, and says nothing when it is asked what
    // that terminal can draw. Kitty's name is what makes it ask.
    let mut script = desk.command(&desk.root.join("work"));
    let board = script.get_program().to_os_string();
    let mut inside = Command::new("script");
    if cfg!(target_os = "macos") {
        inside.args(["-q", "/dev/null"]).arg(board);
    } else {
        inside.arg("-qec").arg(board).arg("/dev/null");
    }
    script.env("NAHUALI_PROJECT", "atlas").env("TERM", "xterm-256color").env("TERM_PROGRAM", "kitty");
    inside.current_dir(desk.root.join("work")).env_remove("TMUX");
    for (name, value) in script.get_envs() {
        match value {
            Some(value) => inside.env(name, value),
            None => inside.env_remove(name),
        };
    }
    let mut child = inside
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .expect("`script` is part of macOS and of util-linux");
    let mut keys = child.stdin.take().unwrap();
    let mut screen = child.stdout.take().unwrap();
    let drawn = std::thread::spawn(move || {
        let mut all = Vec::new();
        let _ = screen.read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    // It hears the key once it has given up on the answer; until then the
    // key may be taken for one, so it is said more than once.
    let began = std::time::Instant::now();
    while child.try_wait().unwrap().is_none() {
        if began.elapsed() > std::time::Duration::from_secs(30) {
            child.kill().unwrap();
            panic!("it does not hear the key that closes it");
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
        let _ = keys.write_all(b"q");
    }
    assert!(drawn.join().unwrap().contains("\u{1b}[?1049h"), "it was the board, on a screen of its own");
}

/// What a session of `atlas` is shown when it starts.
fn started(desk: &Desk) -> String {
    let input = serde_json::json!({ "session_id": "s1", "cwd": desk.root.join("work"), "source": "startup" });
    let out = desk.feed(&["hook", "session-start", "claude-code"], &input.to_string()).ok();
    if out.trim().is_empty() {
        return out;
    }
    let said: serde_json::Value = serde_json::from_str(&out).unwrap();
    said["hookSpecificOutput"]["additionalContext"].as_str().unwrap().to_string()
}

#[test]
fn a_session_starts_knowing_what_was_decided_and_what_somebody_said_comes_first() {
    let desk = Desk::new("known");
    desk.run(&["note", "The cover is never blue: ada turned it down", "--from", "ada"]).ok();
    desk.run(&["note", "The parser reads two formats"]).ok();
    desk.run(&["note", "The cover of borealis is green", "--project", "borealis"]).ok();
    let said = started(&desk);
    let at = |text: &str| said.find(text).unwrap_or_else(|| panic!("`{text}` is not in: {said}"));
    assert!(at("KNOWN ABOUT THIS PROJECT") < at("never blue"));
    assert!(at("never blue") < at("two formats"), "{said}");
    assert!(!said.contains("green"), "another project's is not this one's: {said}");

    let long = "a sentence that goes on and on about one thing ".repeat(6);
    for n in 0..60 {
        desk.run(&["note", &format!("number {n}: {long}")]).ok();
    }
    let said = started(&desk);
    assert!(said.contains("never blue"), "what somebody said is not pushed out: {said}");
    assert!(said.contains(" more · `nahuali recall"), "{said}");
    assert!(said.len() < 4096, "{} bytes", said.len());
}

#[test]
fn a_project_that_changed_its_name_is_asked_under_the_new_one() {
    let desk = Desk::new("rename");
    desk.run(&["note", "No dashboards in this product", "--project", "borealis"]).ok();
    desk.run(&["update", "cover", "--line", "drawn", "--project", "borealis"]).ok();
    desk.run(&["update", "cover", "--line", "drawn again"]).ok();

    let asked = desk.run(&["recall", "dashboards"]).ok();
    assert!(asked.contains("nothing known about"), "{asked}");
    assert!(asked.contains("ELSEWHERE, holding every word: borealis (1 thing)"), "{asked}");
    assert!(!desk.run(&["recall", "zeppelin"]).ok().contains("ELSEWHERE"));

    let said = desk.run(&["rename", "borealis"]).ok();
    assert!(said.contains("atlas · holds what `borealis` held: 2 things"), "{said}");
    assert!(said.contains("one card now: cover"), "{said}");
    for project in ["atlas", "borealis"] {
        let asked = desk.run(&["recall", "dashboards", "--project", project]).ok();
        assert!(asked.contains("atlas · known about"), "{asked}");
        assert!(desk.run(&["status", "--project", project]).ok().contains("atlas · "));
    }
    assert!(started(&desk).contains("No dashboards"));
    // What is written under the old name is found and can be changed.
    desk.run(&["update", "cover", "--line", "printed", "--project", "borealis"]).ok();
    assert!(desk.run(&["show", "cover"]).ok().contains("printed"));

    assert_eq!(desk.run(&["rename", "borealis"]).code, 1, "it was already");
    assert_eq!(desk.run(&["rename", "cobalt"]).code, 1, "nobody ever said that name");
    assert_eq!(desk.run(&["rename"]).code, 2);
    desk.run(&["rename", "borealis", "borealis"]).ok();
    assert!(desk.run(&["recall", "dashboards"]).ok().contains("nothing known about"));
}

#[test]
fn what_is_private_elsewhere_is_not_even_hinted_at() {
    let desk = Desk::new("hint");
    desk.run(&["note", "The fee is high", "--project", "borealis", "--private"]).ok();
    let asked = desk.run(&["recall", "fee"]).ok();
    assert!(!asked.contains("borealis"), "{asked}");
}

#[test]
fn the_start_of_a_session_fits_in_what_a_tool_lets_through_however_much_is_held() {
    let desk = Desk::new("fits");
    let long = "a sentence that goes on and on about one thing ".repeat(5);
    for n in 0..12 {
        desk.run(&["ask", &format!("question {n}: {long}"), "--recommends", &long]).ok();
        desk.run(&["update", &format!("work-{n}"), "--line", &long, "--next", &long]).ok();
    }
    for n in 0..30 {
        desk.run(&["note", &format!("note {n}: {long}")]).ok();
        desk.run(&["learn", &format!("rule {n}"), "--moment", &format!("moment {n}: {long}")]).ok();
    }
    let said = started(&desk);
    assert!(said.chars().count() < 10_000, "{} characters", said.chars().count());
    for section in ["WAITING ON THE PERSON", "KNOWN ABOUT THIS PROJECT", "LESSONS TO READ"] {
        assert!(said.contains(section), "no {section}: {said}");
    }
}
