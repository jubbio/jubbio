//! REST definitions ported from the web client, maintained by hand.
//! The request-site inventory checks coverage; it does not certify backend type compatibility.
//!
//! * the modules next to this file mirror `src/api` of the web client (`guilds`, `friends`, `message`...);
//! * `components`, `hooks`, `pages`, `services`, `stores` and `types` mirror the other web folders that
//!   make requests of their own or declare payload types; their functions take the screen state they
//!   read as arguments;
//! * `audit` compares selected responses with the live backend (an opt-in ignored test).
//!
//! A function takes the arguments of its web counterpart and runs the request through
//! `AppApi::execute_args_body`, which evaluates the route, query and body from the HTTP contract.
#![allow(
    dead_code,
    unused_imports,
    unused_mut,
    unused_variables,
    clippy::too_many_arguments,
    clippy::large_enum_variant
)]

pub(crate) mod defaults;
mod preludes;
mod support;
pub use preludes::prelude;
pub use support::{flatten, lenient, raw_bytes, take_uploads, to_json, Ack, Data, Multipart, Upload};

#[cfg(test)]
mod tests;

pub mod audit;
pub mod sites;

pub mod components;
pub mod hooks;
pub mod pages;
pub mod services;
pub mod stores;
pub mod types;

pub mod apps;
pub mod audit_log;
pub mod auth;
pub mod badge;
pub mod changelog;
pub mod channels;
pub mod companion;
pub mod connections;
pub mod contact;
pub mod creators;
pub mod developer;
pub mod devices;
pub mod direct_uploads;
pub mod discovery;
pub mod dm;
pub mod donations;
pub mod emojis;
pub mod favorite_gifs;
pub mod forum;
pub mod friends;
pub mod fuel;
pub mod game_activity;
pub mod guilds;
pub mod helpers;
pub mod inbox;
pub mod instance_api;
pub mod instance_message;
pub mod invites;
pub mod marketing;
pub mod message;
pub mod moderation;
pub mod name_style;
pub mod onboarding;
pub mod partnership;
pub mod payments;
pub mod polls;
pub mod presence;
pub mod reactions;
pub mod referrals;
pub mod report;
pub mod scheduled_messages;
pub mod search;
pub mod sessions;
pub mod settings;
pub mod settings_model;
pub mod soundboard;
pub mod startup;
pub mod stream_preview;
pub mod subscriptions;
pub mod templates;
pub mod tenor;
pub mod two_fa;
pub mod unread;
pub mod user;
pub mod version;
pub mod voice;
pub mod webhooks;
