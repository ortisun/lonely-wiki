//! The server of lonely-wiki, in Rust. It replaces the Node server of `apps/server` module by
//! module: the TypeScript there is the specification, and each file here says which file it
//! ports.

pub mod config;
pub mod db;
pub mod errors;
pub mod migrations;
pub mod passwords;
pub mod principals;
pub mod second_factor;
