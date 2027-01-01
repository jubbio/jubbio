//! Desktop interactions for cross-DM search, timed pins and poll options.
mod pictures;
mod policy;
pub(super) mod poll_wire;
mod polls;
mod search;
mod timed;
pub(crate) use polls::{answer_picture, create_poll, end_poll, voters, PollPictures};
pub(crate) use search::MessageSearch;
pub(crate) use timed::{active_pin, Pins};
type Scope = (Option<String>, String);
