//! The documents of `examples/`, which fill a wiki that someone starts with `--example`.
//!
//! Ports `apps/server/src/example.ts`. [`example_edits`] and [`fill`] are built. The flag
//! `--example` of `main.rs` is not: it waits for the decision on where the example wiki lives
//! now that PGlite is gone (`docs/server-in-rust.md`). When it is decided, `main.rs` calls
//! `fill(&wiki::of(&state), state.principals())` after the owner has a token and before the
//! server listens, on a wiki that has a database and a folder of data of its own and no
//! mirror, as `main.ts` does.
//!
//! The TypeScript reads the folder `examples/payments` beside its own file each time. A
//! compiled program has no such file, so the files of the example are part of the program:
//! they are named below, in the order in which `exampleEdits()` gives them, and a test fails
//! when the list is not the folder. The example is 15 files and 17 KiB.
//!
//! It has no address of its own.

use axum::Router;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lonely_wiki_core::{is_bytes, js, kind_of};

use crate::db::Queries as _;
use crate::errors::{Error, Result};
use crate::principals::{Kind, NewPrincipal, Principal, Principals, Role};
use crate::state::AppState;
use crate::wiki::{EditInput, Submit, Wiki, everything};

/// The addresses of this module: none.
pub fn routes() -> Router<AppState> {
    Router::new()
}

/// A file of `examples/payments`, by its path in the wiki.
macro_rules! file {
    ($path:literal) => {
        ($path, include_bytes!(concat!("../../../examples/payments/", $path)).as_slice())
    };
}

/// Every file of `examples/payments` whose name is of a known kind, in the order in which
/// JavaScript sorts their paths: a capital letter before a small one.
const FILES: [(&str, &[u8]); 15] = [
    file!("Home.md"),
    file!("concepts/Acquirer.md"),
    file!("concepts/Authorization.md"),
    file!("concepts/Clearing.md"),
    file!("concepts/Issuer.md"),
    file!("concepts/Settlement.md"),
    file!("decisions/One retry, by the acquirer.md"),
    file!("decisions/Retries in the first week.csv"),
    file!("diagrams/The states of a payment.mmd"),
    file!("diagrams/Who talks to whom.excalidraw"),
    file!("diagrams/authorization-told.lcl"),
    file!("diagrams/authorization.bpmn"),
    file!("diagrams/payment-story.lcl"),
    file!("diagrams/systems.drawio"),
    file!("templates/Decision.md"),
];

/// The example as edits that write each of its files: `exampleEdits()`.
///
/// ```
/// use lonely_wiki_server::example::example_edits;
/// let edits = example_edits();
/// assert_eq!(edits.len(), 15);
/// assert_eq!(edits[0].path, "Home.md");
/// assert!(edits[0].content.as_deref().is_some_and(|content| content.starts_with("# Card payments\n")));
/// ```
#[must_use]
pub fn example_edits() -> Vec<EditInput> {
    FILES
        .iter()
        .map(|(path, bytes)| {
            // An image or a file goes as its bytes, as the screens send it.
            let content = if is_bytes(kind_of(path)) { STANDARD.encode(bytes) } else { String::from_utf8_lossy(bytes).into_owned() };
            EditInput::write(path, &content, None)
        })
        .collect()
}

/// Fill an empty wiki with the example, and leave one proposal of an agent to review. A wiki
/// that has a change already is left as it is.
///
/// # Errors
/// When the wiki has no owner, when the name `example-agent` is taken, and when the wiki
/// refuses the example.
pub async fn fill(wiki: &Wiki, principals: &Principals) -> Result<()> {
    if !wiki.changes(None, &everything).await?.is_empty() {
        return Ok(());
    }
    let owner = wiki
        .db()
        .first("select id, name, kind, role, publish_under, '{}'::text[] as protected from principals where role = 'owner' limit 1", &[])
        .await?;
    let agent = principals
        .create(&NewPrincipal {
            name: "example-agent".to_owned(),
            kind: Kind::Agent,
            role: Role::Proposer,
            publish_under: Vec::new(),
            email: None,
        })
        .await?
        .principal;
    // `main.ts` gives the owner a token before it fills the wiki, which makes the owner.
    let Some(owner) = owner else { return Err(Error::internal("The example needs the owner of the wiki, and the wiki has none.")) };
    let (kind, role): (String, String) = (owner.try_get("kind")?, owner.try_get("role")?);
    let owner = Principal {
        id: owner.try_get("id")?,
        name: owner.try_get("name")?,
        kind: if kind == "agent" { Kind::Agent } else { Kind::Person },
        role: role.parse()?,
        publish_under: owner.try_get("publish_under")?,
        protected: owner.try_get("protected")?,
    };
    wiki.submit(
        &owner,
        Submit { message: "Add the example about card payments".to_owned(), publish: true, edits: example_edits() },
        &everything,
    )
    .await?;
    let page = wiki.read("concepts/Authorization.md").await?;
    let path = page["path"].as_str().unwrap_or_default();
    let revision = page["revision"].as_i64().and_then(|revision| i32::try_from(revision).ok());
    let content = format!(
        "{}\n\n## When the issuer does not answer\n\nThe network can decide in its place, within limits the issuer set before. The decision is sent to the issuer later, so the [[Settlement]] still matches.\n",
        page["content"].as_str().unwrap_or_default().trim_end_matches(js::is_space)
    );
    wiki.submit(
        &agent,
        Submit {
            message: "Explain what happens when the issuer does not answer".to_owned(),
            publish: false,
            edits: vec![EditInput::write(path, &content, revision)],
        },
        &everything,
    )
    .await?;
    Ok(())
}
