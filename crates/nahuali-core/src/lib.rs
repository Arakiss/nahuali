//! What Nahuali holds and how it is kept.
//!
//! Everything that happens is one line appended to a log. What is true now
//! (the cards, the open asks, the decisions) is that log folded in order.
//! Nothing else is stored.
//!
//! This crate has no clock, no randomness, no network and no process of its
//! own. The caller says what time it is and who is speaking ([`Signature`]),
//! and where lines are kept ([`Journal`]). The same code therefore runs
//! behind a command line, inside a long-lived program, or on a machine with
//! no terminal at all.
//!
//! - [`event`]: the lines.
//! - [`state`]: the fold, and what can be read from it.
//! - [`journal`]: where lines are kept.
//! - [`words`]: how a lesson's moment is recognised in what is about to be done.
//! - [`fails`]: what a failure says, without what is only of that one time.
//! - [`shell`]: a command line read as the commands it is.
//! - [`rank`]: which of the things held answer a question, best first.
//! - [`dream`]: what of what is held may be out of date or said twice.
//! - [`mind`]: the verbs.

pub mod dream;
pub mod event;
pub mod fails;
pub mod id;
pub mod journal;
pub mod mind;
pub mod rank;
pub mod shell;
pub mod state;
pub mod time;
pub mod words;

pub use event::{Actor, Event, Status, Sure, What};
pub use journal::{FileJournal, Journal, MemJournal};
pub use mind::{Error, Mind, NewAsk, NewLesson, NewNote, Signature, Update};
pub use state::{
    Answer, Applies, Ask, Change, Closed, Lesson, Marks, Note, Scope, Standing, State, Thing, Work,
};
pub use time::Time;
pub use words::Doing;
