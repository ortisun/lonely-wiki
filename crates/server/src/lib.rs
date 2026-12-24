//! The server of lonely-wiki, in Rust. It replaces the Node server of `apps/server` module by
//! module: the TypeScript there is the specification, and each file here says which file it
//! ports. `docs/server-in-rust.md` says what is built, how to run and test it, and the rules
//! that a module follows.
//!
//! The base that every module stands on: the configuration ([`config`]), the errors
//! ([`errors`]), the database and its migrations ([`db`], [`migrations`]), the passwords and
//! the second factor ([`passwords`], [`second_factor`]), the people and their rights with their
//! addresses ([`principals`]), the checks of what a request sends ([`input`]), who a request
//! comes from ([`auth`]), the answers ([`reply`]), the state ([`state`]), the application
//! ([`app`]) and the built screens ([`web`]).
//!
//! The other modules are the files of `apps/server/src`, one for one. Some are ported and
//! some are still empty: the top of each file says which, and the page keeps the list.

pub mod app;
pub mod auth;
pub mod config;
pub mod db;
pub mod engine;
pub mod errors;
pub mod events;
pub mod fetch;
pub mod input;
pub mod migrations;
pub mod passwords;
pub mod principals;
pub mod reply;
pub mod second_factor;
pub mod state;
pub mod web;

// The modules of the wiki, in the order of the alphabet. Each is ported by editing its own
// file.
pub mod comments;
pub mod example;
pub mod favorites;
pub mod files;
pub mod guides;
pub mod highlights;
pub mod mail;
pub mod markdown;
pub mod mcp;
pub mod meaning;
pub mod mentions;
pub mod merge;
pub mod mermaid;
pub mod mirror;
pub mod notices;
pub mod oidc;
pub mod public;
pub mod reads;
pub mod related;
pub mod settings;
pub mod shell;
pub mod sources;
pub mod store;
pub mod stories;
pub mod together;
pub mod view;
pub mod webhooks;
pub mod wiki;
