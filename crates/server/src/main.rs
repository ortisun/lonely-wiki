//! `lonely-wiki` starts the wiki. Ports `apps/server/src/main.ts`.
//!
//! *   `--sign-in` also prints a new address for the owner to sign in, and forgets the
//!     password, the second factor and the sessions of before.
//! *   `--new-owner-address` does only that and ends, beside a wiki that runs.
//! *   `--example` and `--files-to-storage` wait for the modules that they need, and say so.

use std::process::ExitCode;
use std::time::Duration;

use lonely_wiki_server::app::app;
use lonely_wiki_server::config::Config;
use lonely_wiki_server::db::Db;
use lonely_wiki_server::errors::Result;
use lonely_wiki_server::events;
use lonely_wiki_server::state::AppState;

/// The flags of `main.ts` that need a module that is not ported yet, and the module.
const LATER: [(&str, &str); 2] = [
    ("--example", "the documents (`wiki`) and the example"),
    ("--files-to-storage", "the documents (`wiki`) and the storage of files (`store`)"),
];

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

async fn run() -> Result<ExitCode> {
    let flags: Vec<String> = std::env::args().skip(1).collect();
    let asked = |flag: &str| flags.iter().any(|one| one == flag);
    for (flag, needs) in LATER {
        if asked(flag) {
            eprintln!("{flag} is not built in the Rust server yet: it needs {needs}. Use the Node server for it: `pnpm start`.");
            return Ok(ExitCode::FAILURE);
        }
    }
    let config = Config::from_env();
    let Some(url) = config.database_url.clone().filter(|url| !url.is_empty()) else {
        eprintln!(
            "DATABASE_URL is not set. The Rust server keeps the wiki in PostgreSQL: set it to an address such as postgres://wiki:password@localhost:5432/wiki."
        );
        return Ok(ExitCode::FAILURE);
    };
    let db = Db::open(&url).await?;
    let state = AppState::new(config.clone(), db.clone());
    if asked("--new-owner-address") {
        let token = state.principals().owner_token(true).await?.unwrap_or_default();
        println!("Sign in as the owner: {}/sign-in#{token}", config.address);
        db.close();
        return Ok(ExitCode::SUCCESS);
    }
    let app = app(state.clone())?;
    let token = state.principals().owner_token(asked("--sign-in")).await?;
    let listener = match tokio::net::TcpListener::bind((config.host.as_str(), config.port)).await {
        Ok(listener) => listener,
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            eprintln!("Another program uses the port {}. Choose one with PORT, such as PORT=4790.", config.port);
            return Ok(ExitCode::FAILURE);
        }
        Err(error) => return Err(error.into()),
    };
    println!("lonely-wiki is at {}", config.address);
    let notes = events::started(&state);
    if let Some(token) = token {
        println!("Sign in as the owner: {}/sign-in#{token}", config.address);
    }
    for note in notes {
        println!("{note}");
    }
    let stopping = state.clone();
    let closing = db.clone();
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            asked_to_stop().await;
            events::stopped(&stopping);
            // An open connection would hold the close for ever.
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(2)).await;
                closing.close();
                std::process::exit(0);
            });
        })
        .await?;
    db.close();
    Ok(ExitCode::SUCCESS)
}

/// Waits for SIGINT or SIGTERM.
async fn asked_to_stop() {
    let interrupted = tokio::signal::ctrl_c();
    #[cfg(unix)]
    {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut ended) => {
                tokio::select! {
                    _ = interrupted => {}
                    _ = ended.recv() => {}
                }
            }
            Err(_) => {
                let _ = interrupted.await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = interrupted.await;
    }
}
