//! `lonely-wiki` starts the wiki.
//!
//! *   `--sign-in` also prints a new address for the owner to sign in, and forgets the
//!     password, the second factor and the sessions of before.
//! *   `--new-owner-address` does only that and ends, beside a wiki that runs.
//! *   `--files-to-storage` moves to the bucket of `FILES_URL` the images and files that the
//!     database still holds, says how many, and ends.
//! *   `--example` runs a wiki apart, filled with the documents of `examples/`: its data are
//!     in the folder `example` of the data, and it has no mirror.
//! *   `--health` asks the server that listens on this machine for `/health`, and ends with 0
//!     when it answers `ok` and with 1 when it does not. The image has no other program that
//!     could ask.
//!
//! The flags are read in that order: with `--new-owner-address` the program does only that,
//! whatever else it is given. `--health` is read before all of them, and opens no database.
//!
//! The database is always the PostgreSQL of `DATABASE_URL`. The program has no database
//! inside it, so whoever starts it with `--example` names in `DATABASE_URL` a database that is
//! only the example's, as `pnpm example` does. The program holds that rule itself:
//! with `--example` it starts only on a database that holds nothing yet or that holds the
//! example, and changes nothing of any other ([`the_example_may_use`]).
//! `docs/server-in-rust.md` says how.
//!
//! The address of the owner, which the program prints when it starts, holds a token: it goes
//! to the standard output once and to no log.
//!
//! It ends with 0 when it is asked to stop, by SIGINT or SIGTERM, and after a flag that does
//! one thing. It stops listening at once, lets the requests that it is answering end, and
//! ends after two seconds whatever is still open. It ends with 1, and says why in the standard
//! error, when it cannot start: no database, a port that is taken, a storage that is missing,
//! and when it is asked to stop before it listens, such as while its database does not answer.
//!
//! A statement that the database runs for longer than `STATEMENT_TIMEOUT_SECONDS`, 30 when it
//! is not set, is cut. The migrations and `--files-to-storage` have no such limit
//! ([`limit_of_a_statement`]).
//!
//! It holds its port before it makes the owner, gives the owner a new address or fills the
//! example. A start on a port that another program uses writes nothing, so the next start
//! still prints the address of the owner.

use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use lonely_wiki_server::app::observed;
use lonely_wiki_server::config::Config;
use lonely_wiki_server::db::{Db, Queries as _};
use lonely_wiki_server::errors::Result;
use lonely_wiki_server::state::AppState;
use lonely_wiki_server::telemetry::Telemetry;
use lonely_wiki_server::{events, example, store, wiki};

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
    let example = asked("--example");
    if let Some(port) = std::env::var("PORT").ok().filter(|port| !is_port(port)) {
        eprintln!("PORT is `{port}`, which is not a port. Choose a number from 1 to 65535, such as PORT=4790.");
        return Ok(ExitCode::FAILURE);
    }
    let mut config = Config::from_env();
    if asked("--health") {
        return Ok(health(&config).await);
    }
    if let Err(message) = config.iam.validate() {
        eprintln!("Invalid IAM configuration. {message}");
        return Ok(ExitCode::FAILURE);
    }
    // From here on a signal is waited for. The first process of a container gets no signal
    // that it does not wait for, so without this a `docker stop` of a wiki that still waits
    // for its database would do nothing until Docker kills it, ten seconds later.
    //
    // One place waits for the signal, from this line on, and says so to the server through
    // `stop`. Two that each waited lost a signal: the one that came after the server
    // answered and before the server had started to wait was heard by the first alone, which
    // by then leaves it to the server, and the wiki never ended.
    let listening = Arc::new(AtomicBool::new(false));
    let (stop, mut stopped) = tokio::sync::watch::channel(false);
    let signal = asked_to_stop();
    tokio::spawn({
        let listening = listening.clone();
        async move {
            signal.await;
            if !listening.load(Ordering::SeqCst) {
                eprintln!("The wiki was asked to stop before it listened.");
                std::process::exit(1);
            }
            let _ = stop.send(true);
        }
    });
    if example {
        // A wiki apart: its own folder, and nothing of it in the mirror of the installation.
        config.data = config.data.join("example");
        config.mirror = None;
    }
    let Some(url) = config.database_url.clone().filter(|url| !url.is_empty()) else {
        eprintln!(
            "DATABASE_URL is not set. The Rust server keeps the wiki in PostgreSQL: set it to an address such as postgres://wiki:password@localhost:5432/wiki."
        );
        return Ok(ExitCode::FAILURE);
    };
    let db = Db::open(&url, limit_of_a_statement(&flags, config.statement_timeout)).await?;
    let state = AppState::new(config.clone(), db.clone());
    if asked("--new-owner-address") {
        let token = state.principals().owner_token(true).await?.unwrap_or_default();
        println!("Sign in as the owner: {}/sign-in#{token}", config.address);
        db.close();
        return Ok(ExitCode::SUCCESS);
    }
    if asked("--files-to-storage") {
        let moved = to_storage(&state).await;
        db.close();
        return match moved {
            Ok(line) => {
                println!("{line}");
                Ok(ExitCode::SUCCESS)
            }
            Err(error) => Err(error),
        };
    }
    // The port is held before anything is written. A start that cannot listen then leaves the
    // wiki as it was: no owner whose address nobody read, no password forgotten by
    // `--sign-in`, no example filled. The address of the owner is made once and printed
    // once, so the start that makes it has to be one that goes on to print it.
    let listener = match tokio::net::TcpListener::bind((config.host.as_str(), config.port)).await {
        Ok(listener) => listener,
        Err(error) if error.kind() == std::io::ErrorKind::AddrInUse => {
            eprintln!("Another program uses the port {}. Choose one with PORT, such as PORT=4790.", config.port);
            db.close();
            return Ok(ExitCode::FAILURE);
        }
        Err(error) => {
            db.close();
            return Err(error.into());
        }
    };
    // Before the owner is made or given a new address: `--sign-in` forgets a password.
    if example && !the_example_may_use(&db).await? {
        eprintln!("{NOT_THE_EXAMPLE}");
        db.close();
        return Ok(ExitCode::FAILURE);
    }
    let telemetry = Telemetry::start().await.map_err(lonely_wiki_server::errors::Error::internal)?;
    let app = observed(state.clone(), telemetry.clone())?;
    let token = state.principals().owner_token(asked("--sign-in")).await?;
    if example {
        example::fill(&wiki::of(&state), state.principals()).await?;
    }
    // What a start says is written at once, so that whoever reads the first line finds the
    // address of the owner under it.
    let mut said = format!("lonely-wiki is at {}\n", config.address);
    if let Some(token) = token {
        said.push_str(&format!("Sign in as the owner: {}/sign-in#{token}\n", config.address));
    }
    for note in events::started(&state) {
        said.push_str(&note);
        said.push('\n');
    }
    {
        use std::io::Write;
        let mut out = std::io::stdout().lock();
        out.write_all(said.as_bytes())?;
        out.flush()?;
    }
    let stopping = state.clone();
    let closing = db.clone();
    // A signal now ends the server as it ends the requests that it is answering, below.
    listening.store(true, Ordering::SeqCst);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            // The value stays: a signal that came before this line is read here too.
            let _ = stopped.wait_for(|stopped| *stopped).await;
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
    if let Some(telemetry) = telemetry {
        telemetry.shutdown().await;
    }
    Ok(ExitCode::SUCCESS)
}

/// How long a statement of this start may take: the limit of the installation
/// (`STATEMENT_TIMEOUT_SECONDS`), and none for `--files-to-storage`, whose first statement
/// reads every version of every image and file that the database holds. That one is known to
/// be long, it runs once, and whoever asked for it waits for it. `--new-owner-address` is read
/// before that flag, and then nothing is moved.
fn limit_of_a_statement(flags: &[String], installed: Option<Duration>) -> Option<Duration> {
    let asked = |flag: &str| flags.iter().any(|one| one == flag);
    if asked("--files-to-storage") && !asked("--new-owner-address") { None } else { installed }
}

/// `--files-to-storage`: moves the images and files that the database still holds to the
/// bucket, and answers the line that says how many.
///
/// A `FILES_URL` that is not an address is said here, before anything is moved, in the words
/// that every reading and writing of a file says.
async fn to_storage(state: &AppState) -> Result<String> {
    let files = store::of(state);
    if let Some(named) = &state.config().files
        && url::Url::parse(named.url.trim_end_matches('/')).is_err()
    {
        return Err(lonely_wiki_server::errors::Error::internal("FILES_URL is not an address: the storage of files cannot be asked."));
    }
    let moved = wiki::of(state).move_to_storage().await?;
    let name = files.store().map(store::Store::name).unwrap_or_default();
    Ok(format!("Moved {moved} versions of images and files to {name}."))
}

/// What `--example` says of a database that holds another wiki.
const NOT_THE_EXAMPLE: &str = "The database of DATABASE_URL holds a wiki that is not the example, so --example changes nothing in it and does not start. Give the example a database of its own: `pnpm example` starts one, and docs/server-in-rust.md says how to name another.";

/// The message of the change that fills the example, as `example::fill` writes it. A test
/// fails when the example is filled under another one.
const FIRST_MESSAGE: &str = "Add the example about card payments";

/// Whether `--example` may use this database: it holds no wiki yet, or it holds the example.
///
/// With `--example` the program fills the wiki, and `--sign-in`, which `pnpm example` passes,
/// forgets the password, the second factor and the sessions of the owner. Neither may happen
/// to the wiki of an installation whose `DATABASE_URL` was still in the shell. So the database
/// of the example carries a mark, the row `example` of the table `settings`, which no address
/// reads or writes. The mark is written here, and only in two cases: the database has no
/// person and no agent, which is a database that nobody used, or its first change is the one
/// that the example makes and its agent is there, which is an example that was filled before
/// the mark existed, or by the Node server of before and then copied to PostgreSQL. A wiki
/// with an owner and no document yet is not the example: it is refused, where it would have
/// been filled.
async fn the_example_may_use(db: &Db) -> Result<bool> {
    if db.first("select 1 from settings where key = 'example'", &[]).await?.is_some() {
        return Ok(true);
    }
    let nobody = db.first("select 1 from principals limit 1", &[]).await?.is_none();
    let filled = db
        .first(
            "select 1 from changes where id = (select min(id) from changes) and message = $1 \
             and exists (select 1 from principals where name = 'example-agent' and kind = 'agent')",
            &[&FIRST_MESSAGE],
        )
        .await?
        .is_some();
    if nobody || filled {
        db.execute("insert into settings (key, value) values ('example', 'yes') on conflict (key) do nothing", &[]).await?;
    }
    Ok(nobody || filled)
}

/// `--health`: whether the server that listens on this machine answers `/health` with `ok`,
/// which it does only when its database answers. It is what the image asks every few seconds.
///
/// The server is asked at `HOST` and `PORT`, as the server reads them, and at this machine
/// itself when `HOST` is every address of the machine. Nothing is printed when it answers.
async fn health(config: &Config) -> ExitCode {
    let host = match config.host.as_str() {
        "" | "0.0.0.0" => "127.0.0.1",
        "::" | "[::]" => "::1",
        host => host,
    };
    let asked = tokio::time::timeout(Duration::from_secs(3), async {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        let mut stream = tokio::net::TcpStream::connect((host, config.port)).await?;
        stream.write_all(format!("GET /health HTTP/1.1\r\nhost: {host}\r\nconnection: close\r\n\r\n").as_bytes()).await?;
        let mut answer = Vec::new();
        // The answer is a status, a few headers and two letters.
        stream.take(4096).read_to_end(&mut answer).await?;
        Ok::<_, std::io::Error>(answer)
    })
    .await;
    let problem = match asked {
        Ok(Ok(answer)) if answer.starts_with(b"HTTP/1.1 200 ") => return ExitCode::SUCCESS,
        Ok(Ok(answer)) => {
            let first = String::from_utf8_lossy(answer.split(|byte| *byte == b'\r').next().unwrap_or_default()).into_owned();
            if first.is_empty() { "it closed the connection without an answer".to_owned() } else { format!("it answered `{first}`") }
        }
        Ok(Err(error)) => error.to_string(),
        Err(_) => "it did not answer in 3 seconds".to_owned(),
    };
    eprintln!("The wiki at {host}:{} is not well: {problem}.", config.port);
    ExitCode::FAILURE
}

/// Whether `PORT` names a port: a whole number from 0 to 65535, as `Number` of JavaScript reads
/// it, which is what the Node server took. With 0, and with an empty `PORT`, the server listens
/// on a port that the system chooses.
fn is_port(text: &str) -> bool {
    let text = text.trim();
    text.is_empty() || text.parse::<f64>().is_ok_and(|port| port.fract() == 0.0 && (0.0..=65535.0).contains(&port))
}

/// Waits for SIGINT or SIGTERM. The signals are listened for from the call, not from the
/// first time the answer is waited for: a signal in between would be lost, or would end a
/// program that is the first of a container without a word.
fn asked_to_stop() -> impl Future<Output = ()> {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let (interrupted, ended) = (signal(SignalKind::interrupt()), signal(SignalKind::terminate()));
        async move {
            match (interrupted, ended) {
                (Ok(mut interrupted), Ok(mut ended)) => {
                    tokio::select! {
                        _ = interrupted.recv() => {}
                        _ = ended.recv() => {}
                    }
                }
                (Ok(mut one), Err(_)) | (Err(_), Ok(mut one)) => {
                    one.recv().await;
                }
                // No signal can be listened for: the program ends as the system ends it.
                (Err(_), Err(_)) => std::future::pending().await,
            }
        }
    }
    #[cfg(not(unix))]
    {
        async {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::{is_port, limit_of_a_statement};

    #[test]
    fn gives_every_start_the_limit_of_the_installation_but_the_move_of_the_files() {
        let thirty = Some(Duration::from_secs(30));
        let flags = |flags: &[&str]| flags.iter().map(|flag| (*flag).to_owned()).collect::<Vec<_>>();
        for start in [&[][..], &["--sign-in"], &["--example", "--sign-in"], &["--new-owner-address"]] {
            assert_eq!(limit_of_a_statement(&flags(start), thirty), thirty, "{start:?}");
        }
        // The move reads every version of every image and file in one statement.
        assert_eq!(limit_of_a_statement(&flags(&["--files-to-storage"]), thirty), None);
        // `--new-owner-address` is read first, and then nothing is moved.
        assert_eq!(limit_of_a_statement(&flags(&["--files-to-storage", "--new-owner-address"]), thirty), thirty);
        assert_eq!(limit_of_a_statement(&flags(&[]), None), None);
    }

    #[test]
    fn takes_as_a_port_what_the_node_server_listens_on() {
        for port in ["4780", " 4790 ", "0", "", "65535", "1e3", "80.0"] {
            assert!(is_port(port), "{port}");
        }
        for port in ["abc", "65536", "-1", "80.5", "inf", "NaN", "4780 4781", "0x12ac"] {
            assert!(!is_port(port), "{port}");
        }
    }
}
