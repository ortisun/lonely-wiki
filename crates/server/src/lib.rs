//! The server of wiki++. `docs/server-in-rust.md` says what it is, how to run and test
//! it, and the rules that a module follows. It took the place of a server written for Node,
//! module by module, and answers what that one answered.
//!
//! The base that every module stands on: the configuration ([`config`]), the errors
//! ([`errors`]), the database and its migrations ([`db`], [`migrations`]), the passwords and
//! the second factor ([`passwords`], [`second_factor`]), the people and their rights with their
//! addresses ([`principals`]), the checks of what a request sends ([`input`]), who a request
//! comes from ([`auth`]), the answers ([`reply`]), the state ([`state`]), the application
//! ([`app`]) and the built screens ([`web`]).
//!
//! The other modules are the parts of the wiki, one file or folder for each. The top of each
//! file says what it does and which addresses it owns.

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
pub mod telemetry;
pub mod web;

// The modules of the wiki, in the order of the alphabet.
pub mod assistant;
pub mod comments;
pub mod example;
pub mod favorites;
pub mod files;
pub mod guides;
pub mod highlights;
pub mod iam;
pub mod mail;
pub mod markdown;
pub mod mcp;
pub mod meaning;
pub mod mentions;
pub mod merge;
pub mod mermaid;
pub mod mirror;
pub mod notes;
pub mod notices;
pub mod oidc;
pub mod public;
pub mod reads;
pub mod related;
mod rooms;
pub mod settings;
pub mod shell;
pub mod sources;
pub mod store;
pub mod stories;
pub mod study;
pub mod together;
pub mod view;
pub mod webhooks;
pub mod wiki;
