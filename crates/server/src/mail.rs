//! The messages of the wiki, by email: what gathered for who follows something, the address of
//! a new person, and an address for who forgot the password. The installation names the server
//! that sends them, and without one the wiki sends nothing.
//!
//! Ports `apps/server/src/mail.ts`. The words of every message, in both languages, are the
//! ones of the TypeScript, byte for byte: `fixtures/server/mail.json` holds what Node wrote.
//!
//! The address that this module owns, as `apps/server/src/app.ts` declares it:
//!
//! *   `POST /api/forgot`, open without a sign-in
//!
//! # The seam
//!
//! The TypeScript takes the function that sends a message, `Send`, when a `Mail` is made, and a
//! test gives its own. Here that function is a [`Sender`], and it lives in the [`Outbox`], which
//! is a [`Part`]: the server makes it from `SMTP_URL` and `MAIL_FROM` the first time that it is
//! asked for, and a test puts its own before, with [`AppState::put`], and reads what would be
//! sent.
//!
//! # A message that leaves
//!
//! The TypeScript gives `SMTP_URL` to `nodemailer`. This module reads the same address and
//! speaks to the server as `nodemailer` does, with `lettre` underneath:
//!
//! *   `smtps://` is TLS from the start, on port 465 unless the address names one.
//! *   `smtp://` starts plain, on port 587 unless the address names one, and changes to TLS
//!     with `STARTTLS` when the server offers it. `?requireTLS=true` refuses a server that
//!     does not, and `?ignoreTLS=true` never changes. So, as with `nodemailer`, a server that
//!     offers no `STARTTLS`, or someone between the wiki and the server who hides the offer,
//!     gets the password and the message in the clear, unless the address says `requireTLS`.
//! *   The certificate of the server is checked against the authorities of Mozilla, which the
//!     program carries. `?tls.rejectUnauthorized=false` takes any certificate.
//! *   A user and a password in the address sign in, with `AUTH PLAIN` or `AUTH LOGIN`, when
//!     the server says that it takes one of the two. A server that says neither gets the
//!     message without a sign-in.
//! *   An option after the `?` that this module does not know makes every message fail, with
//!     a sentence that says which options it knows: an address that asks for what is not
//!     done here must not look as if it worked.
//! *   A message is text alone, never HTML, from `MAIL_FROM` to one person, written as ASCII.
//!     Each message has a connection of its own.
//! *   The limits of time follow `nodemailer`: two minutes and a half to connect and be
//!     greeted, and ten minutes for all that is said after that.
//!
//! # What stays secret
//!
//! `SMTP_URL` holds a password, and a message may carry a token that signs someone in. Neither
//! is ever in a sentence that this module makes: the reason of a failure names the step that
//! failed and what the server answered, and anything in it that is the password, in any of the
//! forms in which it travels, is taken out before the sentence leaves this file. An address
//! that cannot be used is described without one letter of it. This module writes nothing to
//! the log but one line when the server starts with an address that it cannot use. The types
//! that hold the password show nothing of it to `{:?}`.

use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lettre::Address;
use lettre::address::Envelope;
use lettre::transport::smtp::authentication::{Credentials, Mechanism};
use lettre::transport::smtp::client::{AsyncSmtpConnection, CertificateStore, TlsParameters};
use lettre::transport::smtp::extension::ClientId;
use lonely_wiki_core::js::{decode_uri_component, encode_uri_component};
use serde::{Deserialize, Serialize};
use serde_json::json;
use url::Url;

use crate::db::{Moment, Queries as _};
use crate::errors::{Error, Result};
use crate::input::{Input, object, string};
use crate::notices::{self, Notice, Only};
use crate::principals::{Kind, Principal};
use crate::reply;
use crate::state::{AppState, Part};

/// One message to one person: `Message` of the TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    /// The email of the person.
    pub to: String,
    /// The subject.
    pub subject: String,
    /// The text. A message of the wiki has no HTML.
    pub text: String,
}

/// A message on its way. It ends with nothing, or with why the message was not sent, in words
/// that a person reads and that hold no secret.
pub type Sending<'a> = Pin<Box<dyn Future<Output = std::result::Result<(), String>> + Send + 'a>>;

/// What sends a message: `Send` of the TypeScript. A function that takes a [`Message`] is one,
/// which is how a test writes its own.
pub trait Sender: Send + Sync + 'static {
    /// Sends one message.
    fn send(&self, message: Message) -> Sending<'_>;
}

impl<F, Sent> Sender for F
where
    F: Fn(Message) -> Sent + Send + Sync + 'static,
    Sent: Future<Output = std::result::Result<(), String>> + Send + 'static,
{
    fn send(&self, message: Message) -> Sending<'_> {
        Box::pin(self(message))
    }
}

/// Whether a turn of the email is going on, and whether someone asked for another meanwhile.
#[derive(Default)]
struct Turn {
    working: bool,
    asked: bool,
}

/// What the email keeps while the server runs: the sender, the address of the wiki that the
/// messages name, how long a notice waits for others, and why the last message was not sent.
/// It is the options and the fields of `Mail` in the TypeScript.
pub struct Outbox {
    sender: Option<Arc<dyn Sender>>,
    address: String,
    wait: u64,
    problem: Mutex<String>,
    turn: Mutex<Turn>,
    /// Why `SMTP_URL` or `MAIL_FROM` cannot be used, for the line that the server writes when
    /// it starts.
    unusable: Option<String>,
}

impl Outbox {
    /// An outbox with a sender of its own. `address` is the address of the wiki, and `wait` is
    /// how long a notice waits for others, in milliseconds, so that ten saves are one message.
    ///
    /// ```
    /// use lonely_wiki_server::mail::{Message, Outbox};
    ///
    /// // A test keeps what would be sent, and sends nothing.
    /// let sent = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    /// let kept = std::sync::Arc::clone(&sent);
    /// let outbox = Outbox::with(
    ///     move |message: Message| {
    ///         kept.lock().unwrap().push(message);
    ///         async { Ok(()) }
    ///     },
    ///     "https://wiki.example.com",
    ///     0,
    /// );
    /// # let _ = outbox;
    /// ```
    #[must_use]
    pub fn with(sender: impl Sender, address: &str, wait: u64) -> Self {
        Self {
            sender: Some(Arc::new(sender)),
            address: address.to_owned(),
            wait,
            problem: Mutex::new(String::new()),
            turn: Mutex::new(Turn::default()),
            unusable: None,
        }
    }
}

impl Part for Outbox {
    fn open(state: &AppState) -> Self {
        let config = state.config();
        match &config.mail {
            Some(mail) => {
                let smtp = Smtp::new(&mail.url, &mail.from);
                let unusable = smtp.unusable().map(str::to_owned);
                Self { unusable, ..Self::with(smtp, &config.address, mail.wait) }
            }
            None => Self { sender: None, ..Self::with(|_: Message| async { Ok(()) }, &config.address, 0) },
        }
    }
}

impl fmt::Debug for Outbox {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Outbox")
            .field("sends", &self.sender.is_some())
            .field("address", &self.address)
            .field("wait", &self.wait)
            .finish_non_exhaustive()
    }
}

/// The email of a wiki that sends some: `Mail` of the TypeScript.
pub struct Mail {
    state: AppState,
    outbox: Arc<Outbox>,
}

impl fmt::Debug for Mail {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Mail").field("outbox", &self.outbox).finish_non_exhaustive()
    }
}

/// The sender of email, when the installation named a server for it: `mail` of `app.ts`, which
/// is `undefined` when `SMTP_URL` and `MAIL_FROM` are not both set.
#[must_use]
pub fn of(state: &AppState) -> Option<Arc<Mail>> {
    let outbox = state.part::<Outbox>();
    outbox.sender.is_some().then(|| Arc::new(Mail { state: state.clone(), outbox }))
}

/// Send what gathered for who follows something, beside what the caller does:
/// `void mail?.sync()` of the TypeScript.
pub fn sync(state: &AppState) {
    if let Some(mail) = of(state) {
        tokio::spawn(async move {
            mail.sync().await;
        });
    }
}

/// Start looking at the email every minute: the `setInterval` of `apps/server/src/main.ts`. A
/// notice waits some minutes for others, so the email is looked at every minute.
pub fn start(state: &AppState) {
    const MINUTE: Duration = Duration::from_secs(60);
    let Some(mail) = of(state) else { return };
    if let Some(unusable) = &mail.outbox.unusable {
        eprintln!("The wiki will send no email: {unusable}");
    }
    tokio::spawn(async move {
        let mut every = tokio::time::interval_at(tokio::time::Instant::now() + MINUTE, MINUTE);
        loop {
            every.tick().await;
            let mail = Arc::clone(&mail);
            // A turn that takes more than a minute does not hold the next one: it is asked to look again.
            tokio::spawn(async move {
                mail.sync().await;
            });
        }
    });
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/api/forgot", post(forgot))
}

#[derive(Deserialize)]
struct Forgot {
    email: String,
}

async fn forgot(State(state): State<AppState>, input: Input) -> Result<Response> {
    let Some(mail) = of(&state) else {
        return Err(Error::wiki(404, "This wiki sends no email. Ask its owner for a new address to sign in."));
    };
    let Forgot { email } = input.read(&object([("email", string().max(254))]))?;
    mail.forgot(&email).await?;
    Ok(reply::json(&json!({})))
}

/// Ends the turn when the turn is over, and when its future is dropped before that.
struct Working<'a>(&'a Outbox);

impl Drop for Working<'_> {
    fn drop(&mut self) {
        self.0.turn.lock().unwrap_or_else(PoisonError::into_inner).working = false;
    }
}

impl Mail {
    /// Why the last message was not sent, or the empty text. The upkeep shows it.
    #[must_use]
    pub fn problem(&self) -> String {
        self.outbox.problem.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    fn set_problem(&self, reason: &str) {
        let mut problem = self.outbox.problem.lock().unwrap_or_else(PoisonError::into_inner);
        *problem = if reason.is_empty() { String::new() } else { format!("The email was not sent: {reason}") };
    }

    async fn send(&self, message: Message) -> std::result::Result<(), String> {
        match &self.outbox.sender {
            Some(sender) => sender.send(message).await,
            None => Ok(()),
        }
    }

    /// Send to each person what gathered and was not read. The number of messages sent.
    ///
    /// One turn goes at a time. A call that arrives while one is going asks for another turn
    /// when it is over, and answers 0 at once.
    pub async fn sync(&self) -> usize {
        let mut sent = 0;
        loop {
            {
                let mut turn = self.outbox.turn.lock().unwrap_or_else(PoisonError::into_inner);
                // Something happened while the messages were going out: look again when they are gone.
                if turn.working {
                    turn.asked = true;
                    return sent;
                }
                turn.working = true;
            }
            let working = Working(&self.outbox);
            match self.turn(&mut sent).await {
                Ok(()) => self.set_problem(""),
                Err(reason) => self.set_problem(&reason),
            }
            drop(working);
            let asked = std::mem::take(&mut self.outbox.turn.lock().unwrap_or_else(PoisonError::into_inner).asked);
            if !asked {
                return sent;
            }
        }
    }

    /// One turn: a message for each person with something that waited long enough.
    async fn turn(&self, sent: &mut usize) -> std::result::Result<(), String> {
        let (db, principals, notices) = (self.state.db(), self.state.principals(), notices::of(&self.state));
        let failed = |error: Error| error.to_string();
        #[allow(clippy::cast_precision_loss, reason = "a wait in milliseconds is far below what a float holds whole")]
        let wait = self.outbox.wait as f64;
        let people = db
            .query(
                "select p.id, p.name, p.kind, p.role, p.publish_under, '{}'::text[] as protected, p.email, p.language from principals p
         where p.kind = 'person' and p.revoked_at is null and p.mail = 'each' and p.email is not null
         and (select min(n.created_at) from notices n where n.principal_id = p.id and n.read_at is null and n.mailed_at is null) <= now() - $1 * interval '1 millisecond'",
                &[&wait],
            )
            .await
            .map_err(failed)?;
        for row in &people {
            let read = |error: tokio_postgres::Error| Error::from(error).to_string();
            let person = Principal {
                id: row.try_get("id").map_err(read)?,
                name: row.try_get("name").map_err(read)?,
                kind: Kind::Person,
                role: row.try_get::<_, String>("role").map_err(read)?.parse().map_err(failed)?,
                publish_under: row.try_get("publish_under").map_err(read)?,
                protected: Vec::new(),
            };
            let (email, language): (String, String) = (row.try_get("email").map_err(read)?, row.try_get("language").map_err(read)?);
            // What is told after this moment waits for the next message, even if it arrives while this one leaves.
            let last: i32 = db
                .one("select coalesce(max(id), 0) as last from notices where principal_id = $1", &[&person.id])
                .await
                .map_err(failed)?
                .try_get("last")
                .map_err(read)?;
            let hidden = principals.hidden(&person).await.map_err(failed)?;
            let mut told = notices.of(&person, &hidden, Only::ToMail).await.map_err(failed)?;
            told.retain(|one| one.id <= last);
            if !told.is_empty() {
                told.reverse();
                let (subject, text) = digest(&told, &language, &self.outbox.address);
                self.send(Message { to: email, subject, text }).await?;
            }
            // What the person no longer reads is marked too, or it would be looked at for ever.
            db.execute(
                "update notices set mailed_at = now() where principal_id = $1 and read_at is null and mailed_at is null and id <= $2",
                &[&person.id, &last],
            )
            .await
            .map_err(failed)?;
            if !told.is_empty() {
                *sent += 1;
            }
        }
        Ok(())
    }

    /// The address of a new person, or a new one for someone who lost theirs: `mail.invite` of
    /// the TypeScript. Someone who is not a person with an email gets nothing, and that is not
    /// a failure.
    ///
    /// # Errors
    /// When the message is not sent, with the reason, which the owner reads.
    pub async fn invite(&self, id: i32, token: &str, by: &Principal) -> Result<()> {
        let Some(person) = self.state.principals().reachable(id).await? else { return Ok(()) };
        let (subject, text) = invitation(&person.name, &person.language, &by.name, &self.outbox.address, token);
        self.send(Message { to: person.email, subject, text }).await.map_err(Error::Internal)
    }

    /// An address that signs in once, for the person of an email. The answer is the same
    /// whether the email is of someone or not, so nobody learns who has access: a message that
    /// is not sent is kept as the problem of the email, and is not an error.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn forgot(&self, email: &str) -> Result<()> {
        let Some(reset) = self.state.principals().reset(email).await? else { return Ok(()) };
        let (subject, text) = forgotten(&reset.name, &reset.language, &self.outbox.address, &reset.token);
        if let Err(reason) = self.send(Message { to: reset.email, subject, text }).await {
            self.set_problem(&reason);
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------
// The words

/// The sentences of a message, in the two languages of the screens. `{name}` is filled in.
const WORDS: [(&str, &str, &str); 16] = [
    ("change", "{by} changed {title}", "{by} mudou {title}"),
    ("review", "{by} proposes a change to {title}", "{by} propõe uma mudança em {title}"),
    ("reviewNew", "{by} proposes a change", "{by} propõe uma mudança"),
    ("approved", "{by} published your proposal", "{by} publicou a sua proposta"),
    ("rejected", "{by} refused your proposal", "{by} recusou a sua proposta"),
    ("comment", "{by} commented on {title}", "{by} comentou em {title}"),
    ("reply", "{by} answered your comment on {title}", "{by} respondeu ao seu comentário em {title}"),
    ("mention", "{by} mentioned you in a comment on {title}", "{by} mencionou você em um comentário em {title}"),
    ("more1", " and 1 other document", " e mais 1 documento"),
    ("more", " and {count} other documents", " e mais {count} documentos"),
    ("many", "{count} notices from the wiki", "{count} avisos da wiki"),
    (
        "why",
        "You get this message because you follow these documents in the wiki at {address}. To stop these messages, open {address}/notices.",
        "Você recebe esta mensagem porque segue estes documentos na wiki em {address}. Para não receber mais, abra {address}/notices.",
    ),
    ("inviteSubject", "{by} gave you access to the wiki", "{by} deu a você acesso à wiki"),
    (
        "invite",
        "{name}, this address signs you in to the wiki at {address}. It is yours alone: whoever has it enters as you. After you sign in, choose a password in \"Your account\".\n\n{link}",
        "{name}, este endereço abre a wiki em {address} para você. Ele é só seu: quem o tiver entra como você. Depois de entrar, escolha uma senha em \"Sua conta\".\n\n{link}",
    ),
    ("forgotSubject", "An address to sign in to the wiki", "Um endereço para entrar na wiki"),
    (
        "forgot",
        "{name}, someone asked for a way to sign in to the wiki at {address} with your email. This address signs you in once, within half an hour, and then you choose a new password. If it was not you, do nothing: your password still works.\n\n{link}",
        "{name}, alguém pediu um jeito de entrar na wiki em {address} com o seu e-mail. Este endereço abre a wiki uma vez, dentro de meia hora, e depois você escolhe uma senha nova. Se não foi você, não faça nada: a sua senha continua valendo.\n\n{link}",
    ),
];

/// A sentence in a language, with its `{names}` filled in: `say` of the TypeScript. A key that
/// has no sentence, or none in the language, is its own sentence. A name with no value is the
/// empty text. A value is not read again, so braces in it stay as they are.
fn say(key: &str, language: &str, values: &[(&str, &str)]) -> String {
    let sentence = WORDS
        .iter()
        .find(|(name, _, _)| *name == key)
        .and_then(|(_, en, pt)| match language {
            "en" => Some(*en),
            "pt" => Some(*pt),
            _ => None,
        })
        .unwrap_or(key);
    let (mut said, mut rest) = (String::with_capacity(sentence.len()), sentence);
    // `/\{(\w+)\}/g`: a brace, letters of ASCII, digits or `_`, at least one, and a brace.
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let length = after.bytes().take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_').count();
        if length > 0 && after.as_bytes().get(length) == Some(&b'}') {
            said.push_str(&rest[..open]);
            let name = &after[..length];
            said.push_str(values.iter().find(|(one, _)| *one == name).map_or("", |(_, value)| value));
            rest = &after[length + 1..];
        } else {
            said.push_str(&rest[..=open]);
            rest = after;
        }
    }
    said.push_str(rest);
    said
}

/// The address of a page: each part of its path as `encodeURIComponent` writes it.
fn page_url(address: &str, path: &str) -> String {
    format!("{address}/w/{}", path.split('/').map(encode_uri_component).collect::<Vec<_>>().join("/"))
}

/// The subject and the text of the message that gathers some notices, the oldest first, for a
/// person of a language, in a wiki at `address`: `digest` of the TypeScript.
///
/// What JavaScript writes for a value that is missing is written here too: a refusal with a
/// note and no message says `null. ` before the note, and a notice with neither a document nor
/// a change points at `/changes/null`. The wiki writes no such notice.
///
/// ```
/// use lonely_wiki_server::mail::digest;
/// use lonely_wiki_server::notices::Notice;
///
/// let notice: Notice = serde_json::from_value(serde_json::json!({
///     "id": 1, "kind": "change", "created_at": "2026-01-01T00:00:00.000Z", "read": false, "more": 2, "change_id": 7,
///     "comment_id": null, "path": "concepts/Clearing house.md", "title": "Clearing house", "message": "Say more", "note": "",
///     "text": null, "by": "Bia Reis",
/// }))
/// .unwrap();
/// let (subject, text) = digest(&[notice], "en", "https://wiki.example.com");
/// assert_eq!(subject, "Bia Reis changed Clearing house and 2 other documents");
/// assert!(text.starts_with("Bia Reis changed Clearing house and 2 other documents: Say more\nhttps://wiki.example.com/w/concepts/Clearing%20house.md\n\n"));
/// ```
#[must_use]
pub fn digest(notices: &[Notice], language: &str, address: &str) -> (String, String) {
    let lines: Vec<(String, String)> = notices
        .iter()
        .map(|notice| {
            let more = match notice.more {
                0 => String::new(),
                1 => say("more1", language, &[]),
                count => say("more", language, &[("count", &count.to_string())]),
            };
            let title = format!("{}{more}", notice.title.as_deref().unwrap_or(""));
            let key = if notice.kind == "review" && notice.title.as_deref().unwrap_or("").is_empty() {
                "reviewNew"
            } else {
                notice.kind.as_str()
            };
            let head = say(key, language, &[("by", notice.by.as_deref().unwrap_or("")), ("title", &title)]);
            let note = notice.note.as_deref().filter(|note| !note.is_empty());
            let said = match (&notice.text, note) {
                (Some(text), _) => Some(text.clone()),
                (None, Some(note)) if notice.kind == "rejected" => Some(format!("{}. {note}", notice.message.as_deref().unwrap_or("null"))),
                (None, _) => notice.message.clone(),
            };
            let said = said.filter(|said| !said.is_empty()).map(|said| format!(": {said}")).unwrap_or_default();
            let link = match notice.path.as_deref().filter(|path| !path.is_empty()) {
                Some(path) if notice.kind != "review" => page_url(address, path),
                _ => format!("{address}/changes/{}", notice.change_id.map_or_else(|| "null".to_owned(), |id| id.to_string())),
            };
            let text = format!("{head}{said}\n{link}");
            (head, text)
        })
        .collect();
    let subject = match lines.as_slice() {
        [(head, _)] => head.clone(),
        _ => say("many", language, &[("count", &lines.len().to_string())]),
    };
    let text = format!(
        "{}\n\n{}\n",
        lines.iter().map(|(_, text)| text.as_str()).collect::<Vec<_>>().join("\n\n"),
        say("why", language, &[("address", address)])
    );
    (subject, text)
}

/// The subject and the text of the message that gives a new person the address that signs
/// them in: the message of `mail.invite` of the TypeScript.
///
/// ```
/// use lonely_wiki_server::mail::invitation;
/// let (subject, text) = invitation("Davi Luz", "en", "Ana Lima", "https://wiki.example.com", "lw_a_token_that_was_made_up");
/// assert_eq!(subject, "Ana Lima gave you access to the wiki");
/// assert!(text.ends_with("\n\nhttps://wiki.example.com/sign-in#lw_a_token_that_was_made_up"));
/// ```
#[must_use]
pub fn invitation(name: &str, language: &str, by: &str, address: &str, token: &str) -> (String, String) {
    let link = format!("{address}/sign-in#{token}");
    (say("inviteSubject", language, &[("by", by)]), say("invite", language, &[("name", name), ("address", address), ("link", &link)]))
}

/// The subject and the text of the message for who forgot the password: the message of
/// `mail.forgot` of the TypeScript.
///
/// ```
/// use lonely_wiki_server::mail::forgotten;
/// let (subject, text) = forgotten("Bia Reis", "pt", "https://wiki.example.com", "lw_a_token_that_was_made_up");
/// assert_eq!(subject, "Um endereço para entrar na wiki");
/// assert!(text.starts_with("Bia Reis, alguém pediu um jeito de entrar na wiki em https://wiki.example.com"));
/// ```
#[must_use]
pub fn forgotten(name: &str, language: &str, address: &str, token: &str) -> (String, String) {
    let link = format!("{address}/sign-in#{token}");
    (say("forgotSubject", language, &[]), say("forgot", language, &[("name", name), ("address", address), ("link", &link)]))
}

// ---------------------------------------------------------------------------------------------
// A message that leaves: `smtp` of the TypeScript, which is `nodemailer`

/// How long the connection may take to be made, and then the server to greet: `connectionTimeout`
/// and `greetingTimeout` of `nodemailer`.
const CONNECT: Duration = Duration::from_secs(120 + 30);
/// How long everything after that may take: `socketTimeout` of `nodemailer`, which there is the
/// longest silence and here the whole of the sign-in and the message.
const ANSWER: Duration = Duration::from_secs(600);

const NOT_AN_ADDRESS: &str = "SMTP_URL is not an address that the wiki sends email through. It is such as smtps://user:password@mail.example.com, or smtp:// for a server that starts without TLS.";
const UNKNOWN_OPTION: &str = "SMTP_URL has an option that the wiki does not know. After the `?` it takes requireTLS, ignoreTLS, name, servername, authMethod and tls.rejectUnauthorized.";
const NOT_A_SENDER: &str = "MAIL_FROM is not an address of email, such as wiki@example.com or The wiki <wiki@example.com>.";
const NOT_A_PERSON: &str = "The email of this person is not an address that a server of email takes.";
const TOO_LONG: &str = "The server of email took too long to answer.";

/// A step of a message, or that the server took too long over it.
async fn within<T>(limit: Duration, step: impl Future<Output = T>) -> std::result::Result<T, String> {
    tokio::time::timeout(limit, step).await.map_err(|_| TOO_LONG.to_owned())
}

/// The server of an `SMTP_URL`, as `nodemailer` reads the address.
struct Server {
    host: String,
    port: u16,
    /// `smtps://`: TLS from the start.
    secure: bool,
    require_tls: bool,
    ignore_tls: bool,
    /// The name that the certificate of the server must have.
    servername: String,
    /// `tls.rejectUnauthorized=false`: a certificate that nobody signed is taken.
    any_certificate: bool,
    /// What the wiki calls itself in `EHLO`.
    name: ClientId,
    user: String,
    password: String,
    mechanisms: Vec<Mechanism>,
    /// Every form in which the password travels or is written, to take out of a sentence.
    secrets: Vec<String>,
}

/// A value of an option as JavaScript takes it for true: not `false`, not empty, not zero.
fn truthy(value: &str) -> bool {
    let value = value.trim();
    !(value.is_empty() || value == "false" || value.parse::<f64>().is_ok_and(|number| number == 0.0))
}

impl Server {
    /// Reads `SMTP_URL`. What is wrong with it is said without one letter of it.
    fn read(address: &str) -> std::result::Result<Self, &'static str> {
        let url = Url::parse(address.trim()).map_err(|_| NOT_AN_ADDRESS)?;
        let secure = match url.scheme() {
            "smtp" => false,
            "smtps" => true,
            _ => return Err(NOT_AN_ADDRESS),
        };
        let host = url
            .host_str()
            .filter(|host| !host.is_empty())
            .map_or_else(|| "localhost".to_owned(), |host| host.trim_matches(['[', ']']).to_owned());
        let port = url.port().filter(|port| *port != 0).unwrap_or(if secure { 465 } else { 587 });
        let user = decode_uri_component(url.username()).ok_or(NOT_AN_ADDRESS)?;
        let password = decode_uri_component(url.password().unwrap_or("")).ok_or(NOT_AN_ADDRESS)?;
        let (mut require_tls, mut ignore_tls, mut any_certificate) = (false, false, false);
        let (mut servername, mut name, mut mechanisms) = (None, None, vec![Mechanism::Plain, Mechanism::Login]);
        for (key, value) in url.query_pairs() {
            match key.as_ref() {
                "requireTLS" => require_tls = truthy(&value),
                "ignoreTLS" => ignore_tls = truthy(&value),
                "name" if truthy(&value) => name = Some(ClientId::Domain(value.into_owned())),
                "servername" | "tls.servername" if truthy(&value) => servername = Some(value.into_owned()),
                "authMethod" => {
                    mechanisms = match value.trim().to_uppercase().as_str() {
                        "PLAIN" => vec![Mechanism::Plain],
                        "LOGIN" => vec![Mechanism::Login],
                        _ => return Err(UNKNOWN_OPTION),
                    };
                }
                "tls.rejectUnauthorized" => any_certificate = value == "false",
                // What the address already said, and what changes nothing here: each message has its own connection.
                "name" | "servername" | "tls.servername" | "secure" | "port" | "host" | "pool" | "maxConnections" | "maxMessages" => {}
                _ => return Err(UNKNOWN_OPTION),
            }
        }
        // `requireTLS` wins: an address that says both must not fall back to no TLS.
        let ignore_tls = ignore_tls && !require_tls;
        // The name of this machine when it is a whole name, as `nodemailer` says it, or else the address of this machine.
        let name = name.unwrap_or_else(|| match ClientId::default() {
            ClientId::Domain(name) if name.contains('.') => ClientId::Domain(name),
            _ => ClientId::Ipv4(std::net::Ipv4Addr::LOCALHOST),
        });
        let mut secrets = vec![address.trim().to_owned()];
        if !password.is_empty() {
            secrets.extend([
                STANDARD.encode(format!("\0{user}\0{password}")),
                STANDARD.encode(&password),
                url.password().unwrap_or("").to_owned(),
                encode_uri_component(&password),
                password.clone(),
            ]);
        }
        Ok(Self {
            servername: servername.unwrap_or_else(|| host.clone()),
            host,
            port,
            secure,
            require_tls,
            ignore_tls,
            any_certificate,
            name,
            user,
            password,
            mechanisms,
            secrets,
        })
    }

    fn tls(&self) -> std::result::Result<TlsParameters, lettre::transport::smtp::Error> {
        TlsParameters::builder(self.servername.clone())
            .certificate_store(CertificateStore::WebpkiRoots)
            .dangerous_accept_invalid_certs(self.any_certificate)
            .build_rustls()
    }

    /// A sentence with nothing of the password in it, whatever the server or a library wrote.
    fn without_secrets(&self, sentence: &str) -> String {
        self.secrets
            .iter()
            .filter(|secret| !secret.is_empty())
            .fold(sentence.to_owned(), |sentence, secret| sentence.replace(secret.as_str(), "…"))
    }

    /// One message, on a connection of its own.
    async fn deliver(&self, envelope: &Envelope, letter: &[u8]) -> std::result::Result<(), String> {
        let because = |step: &str, error: &lettre::transport::smtp::Error| self.without_secrets(&format!("{step}: {error}"));
        let tls = if self.secure {
            Some(self.tls().map_err(|error| because("The connection to the server of email could not be made secure", &error))?)
        } else {
            None
        };
        let connecting = AsyncSmtpConnection::connect_tokio1((self.host.as_str(), self.port), Some(CONNECT), &self.name, tls, None);
        let mut connection =
            within(CONNECT, connecting).await?.map_err(|error| because("The server of email could not be reached", &error))?;
        let sent = within(ANSWER, self.speak(&mut connection, envelope, letter)).await;
        match sent {
            Ok(Ok(())) => {
                // `nodemailer` hangs up here. Saying goodbye first is polite, and a goodbye that fails changes nothing.
                let _ = tokio::time::timeout(Duration::from_secs(5), connection.quit()).await;
                Ok(())
            }
            Ok(Err(reason)) | Err(reason) => {
                let _ = tokio::time::timeout(Duration::from_secs(5), connection.abort()).await;
                Err(reason)
            }
        }
    }

    /// What is said on the connection: TLS when it is due, the sign-in, and the message.
    async fn speak(&self, connection: &mut AsyncSmtpConnection, envelope: &Envelope, letter: &[u8]) -> std::result::Result<(), String> {
        let because = |step: &str, error: &lettre::transport::smtp::Error| self.without_secrets(&format!("{step}: {error}"));
        if !self.secure && (self.require_tls || (!self.ignore_tls && connection.can_starttls())) {
            // With `requireTLS` and a server that has no STARTTLS, this fails before anything else is said.
            let tls = self.tls().map_err(|error| because("The connection to the server of email could not be made secure", &error))?;
            connection
                .starttls(tls, &self.name)
                .await
                .map_err(|error| because("The connection to the server of email could not be made secure", &error))?;
        }
        // As `nodemailer`: a server that takes no sign-in gets the message without one.
        let signs_in = !(self.user.is_empty() && self.password.is_empty());
        if signs_in && connection.server_info().get_auth_mechanism(&self.mechanisms).is_some() {
            if self.user.is_empty() || self.password.is_empty() {
                return Err("SMTP_URL names a user without a password, or a password without a user.".to_owned());
            }
            let credentials = Credentials::new(self.user.clone(), self.password.clone());
            connection
                .auth(&self.mechanisms, &credentials)
                .await
                .map_err(|error| because("The server of email refused the user or the password", &error))?;
        }
        connection.send(envelope, letter).await.map_err(|error| because("The server of email refused the message", &error))?;
        Ok(())
    }
}

/// Who the messages come from: `MAIL_FROM`, an address, or a name and an address between `<>`.
struct Origin {
    name: Option<String>,
    address: Address,
}

impl Origin {
    fn read(text: &str) -> std::result::Result<Self, &'static str> {
        let text = text.trim();
        let (name, address) = match text.strip_suffix('>').and_then(|start| start.rsplit_once('<')) {
            Some((name, address)) => (Some(name.trim().trim_matches('"').trim()).filter(|name| !name.is_empty()), address.trim()),
            None => (None, text),
        };
        let address: Address = address.parse().map_err(|_| NOT_A_SENDER)?;
        if !address.to_string().is_ascii() {
            return Err(NOT_A_SENDER);
        }
        Ok(Self { name: name.map(str::to_owned), address })
    }

    /// The header: the address, or the name and the address.
    fn header(&self) -> String {
        match &self.name {
            None => self.address.to_string(),
            // Letters, digits and spaces go as they are, anything else of ASCII between quotes.
            Some(name) if name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b' ') => format!("{name} <{}>", self.address),
            Some(name) if name.bytes().all(|byte| (0x20..0x7f).contains(&byte)) => {
                format!("\"{}\" <{}>", name.replace('\\', "\\\\").replace('"', "\\\""), self.address)
            }
            Some(name) => format!("{} <{}>", encoded_words(name), self.address),
        }
    }
}

/// The most bytes of a text in one encoded word of a header, so that the word is no longer
/// than the 75 letters that RFC 2047 allows.
const MOST_IN_A_WORD: usize = 45;
/// The longest line of a text that goes as it is.
const LONGEST_LINE: usize = 76;

/// A text of a header as words of RFC 2047, `=?utf-8?b?...?=`, each on its own line. No byte
/// of the text goes as it is, so a text with the end of a line in it starts no other header.
fn encoded_words(text: &str) -> String {
    let (mut words, mut start) = (Vec::new(), 0);
    while start < text.len() {
        let mut end = (start + MOST_IN_A_WORD).min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        words.push(format!("=?utf-8?b?{}?=", STANDARD.encode(&text[start..end])));
        start = end;
    }
    words.join("\r\n ")
}

/// A subject as a header takes it: as it is when it is short and plain, or else encoded.
fn subject(text: &str) -> String {
    let plain = text.len() <= LONGEST_LINE - "Subject: ".len()
        && text.bytes().all(|byte| (0x20..0x7f).contains(&byte))
        && !text.contains("=?")
        && !text.starts_with(' ')
        && !text.ends_with(' ');
    if plain { text.to_owned() } else { encoded_words(text) }
}

/// The text of a message as it travels, with the name of its encoding. As `nodemailer`
/// chooses: as it is when it is ASCII in short lines, quoted-printable when most of it is
/// ASCII, and base64 when it is not. Every line ends with CR LF, and so does the text.
fn body(text: &str) -> (&'static str, String) {
    let mut text = text.replace("\r\n", "\n").replace('\r', "\n").replace('\n', "\r\n");
    if !text.ends_with("\r\n") {
        text.push_str("\r\n");
    }
    let plain = text.bytes().all(|byte| matches!(byte, b'\t' | b'\r' | b'\n' | 0x20..=0x7e));
    if plain && text.split("\r\n").all(|line| line.len() <= LONGEST_LINE) {
        return ("7bit", text);
    }
    let other = text.bytes().filter(|byte| !matches!(byte, b'\t' | b'\r' | b'\n' | 0x20..=0x7e)).count();
    if other * 3 > text.len() {
        let encoded = STANDARD.encode(&text);
        let lines: Vec<&str> = encoded.as_bytes().chunks(LONGEST_LINE).filter_map(|line| std::str::from_utf8(line).ok()).collect();
        return ("base64", format!("{}\r\n", lines.join("\r\n")));
    }
    let mut encoded = String::with_capacity(text.len() + text.len() / 8);
    for line in text.trim_end_matches("\r\n").split("\r\n") {
        let (bytes, mut length) = (line.as_bytes(), 0);
        for (at, byte) in bytes.iter().enumerate() {
            // A space at the end of a line would be lost on the way, so it is written as a number.
            let as_it_is = matches!(byte, 0x21..=0x3c | 0x3e..=0x7e) || (matches!(byte, b' ' | b'\t') && at + 1 < bytes.len());
            let piece = if as_it_is { char::from(*byte).to_string() } else { format!("={byte:02X}") };
            // A line is at most 76 letters with the `=` that says that it goes on.
            if length + piece.len() > LONGEST_LINE - 1 {
                encoded.push_str("=\r\n");
                length = 0;
            }
            length += piece.len();
            encoded.push_str(&piece);
        }
        encoded.push_str("\r\n");
    }
    ("quoted-printable", encoded)
}

/// A moment as a header writes it, such as `Thu, 24 Dec 2026 15:28:47 +0000`.
fn date(milliseconds: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    // `2026-12-24T15:28:47.000Z`: the year, the month, the day and the time are at fixed places.
    let iso = Moment(milliseconds).iso();
    let day = usize::try_from(milliseconds.div_euclid(86_400_000).rem_euclid(7)).unwrap_or(0);
    let month = iso[5..7].parse::<usize>().map_or(0, |month| month.saturating_sub(1)).min(11);
    format!("{}, {} {} {} {} +0000", DAYS[day], &iso[8..10], MONTHS[month], &iso[..4], &iso[11..19])
}

/// The sender of an installation: the server of `SMTP_URL`, and who the messages come from.
/// What cannot be used is kept as the sentence that every message then fails with.
struct Smtp {
    server: std::result::Result<Server, &'static str>,
    from: std::result::Result<Origin, &'static str>,
}

impl Smtp {
    fn new(url: &str, from: &str) -> Self {
        Self { server: Server::read(url), from: Origin::read(from) }
    }

    fn unusable(&self) -> Option<&str> {
        self.server.as_ref().err().or(self.from.as_ref().err()).copied()
    }

    /// The message as it travels, with whom it goes from and to: the headers that `nodemailer`
    /// writes, in its order, and the text in an encoding that every server takes. The whole of
    /// it is ASCII.
    fn letter(from: &Origin, message: &Message) -> std::result::Result<(Envelope, String), String> {
        let to: Address = message.to.trim().parse().map_err(|_| NOT_A_PERSON.to_owned())?;
        if !to.to_string().is_ascii() {
            return Err(NOT_A_PERSON.to_owned());
        }
        let mut random = [0_u8; 16];
        getrandom::fill(&mut random).map_err(|_| "This machine gave no random bytes for the number of the message.".to_owned())?;
        let hex: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(0));
        let (encoding, text) = body(&message.text);
        let letter = [
            format!("From: {}", from.header()),
            format!("To: {to}"),
            format!("Subject: {}", subject(&message.subject)),
            // A number that nobody else has, at the domain of the sender.
            format!(
                "Message-ID: <{}-{}-{}-{}-{}@{}>",
                &hex[..8],
                &hex[8..12],
                &hex[12..16],
                &hex[16..20],
                &hex[20..],
                from.address.domain()
            ),
            format!("Content-Transfer-Encoding: {encoding}"),
            format!("Date: {}", date(now)),
            "MIME-Version: 1.0".to_owned(),
            "Content-Type: text/plain; charset=utf-8".to_owned(),
            String::new(),
            text,
        ]
        .join("\r\n");
        let envelope = Envelope::new(Some(from.address.clone()), vec![to]).map_err(|_| NOT_A_PERSON.to_owned())?;
        Ok((envelope, letter))
    }
}

impl Sender for Smtp {
    fn send(&self, message: Message) -> Sending<'_> {
        Box::pin(async move {
            let server = self.server.as_ref().map_err(|reason| (*reason).to_owned())?;
            let from = self.from.as_ref().map_err(|reason| (*reason).to_owned())?;
            let (envelope, letter) = Self::letter(from, &message)?;
            server.deliver(&envelope, letter.as_bytes()).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_a_sentence_once_as_javascript_does() {
        assert_eq!(say("change", "en", &[("by", "{title}"), ("title", "{by}")]), "{title} changed {by}");
        assert_eq!(say("change", "pt", &[("by", "Ana")]), "Ana mudou ");
        assert_eq!(say("change", "fr", &[("by", "Ana")]), "change");
        assert_eq!(say("{by} did {it} {} {a b} {é} {x_1}", "en", &[("by", "Ana"), ("x_1", "!")]), "Ana did  {} {a b} {é} !");
        assert_eq!(say("{{by}} {by", "en", &[("by", "Ana")]), "{Ana} {by");
    }

    #[test]
    fn reads_the_address_of_the_server_as_nodemailer_does() {
        let read = |address: &str| Server::read(address).map_err(|reason| reason.to_owned());
        let plain = read("smtp://mail.example.com").unwrap();
        assert_eq!(
            (plain.host.as_str(), plain.port, plain.secure, plain.require_tls, plain.ignore_tls),
            ("mail.example.com", 587, false, false, false)
        );
        assert!(plain.user.is_empty() && plain.password.is_empty() && !plain.any_certificate);
        let secure = read("smtps://wiki%40example.com:p%40ss%20word@mail.example.com").unwrap();
        assert_eq!(
            (secure.port, secure.secure, secure.user.as_str(), secure.password.as_str()),
            (465, true, "wiki@example.com", "p@ss word")
        );
        // The port of TLS does not make `smtp://` start with TLS: the address said how it starts.
        let named = read("smtp://127.0.0.1:465?requireTLS=true&ignoreTLS=true&name=wiki.example.com&tls.rejectUnauthorized=false&servername=mail.example.com&pool=true").unwrap();
        assert_eq!((named.port, named.secure, named.require_tls, named.ignore_tls, named.any_certificate), (465, false, true, false, true));
        assert_eq!((named.servername.as_str(), named.name.to_string().as_str()), ("mail.example.com", "wiki.example.com"));
        assert!(
            read("smtp://[::1]:2525?ignoreTLS=1&requireTLS=0&tls.rejectUnauthorized=0")
                .is_ok_and(|one| one.host == "::1" && one.ignore_tls && !one.any_certificate)
        );
        assert_eq!(read("smtp://").unwrap().host, "localhost");
        for address in [
            "",
            "mail.example.com",
            "http://user:secret@mail.example.com",
            "direct://mail.example.com",
            "smtp://mail.example.com:99999",
            "smtp://user:100%@mail.example.com",
        ] {
            assert_eq!(read(address).err().as_deref(), Some(NOT_AN_ADDRESS), "{}", address.len());
        }
        for address in
            ["smtp://mail.example.com?sendmail=true", "smtps://mail.example.com?logger=true", "smtp://mail.example.com?authMethod=CRAM-MD5"]
        {
            assert_eq!(read(address).err().as_deref(), Some(UNKNOWN_OPTION), "{}", address.len());
        }
    }

    #[test]
    fn writes_a_message_as_ascii_that_every_server_takes() {
        assert_eq!(date(1_798_126_127_000), "Thu, 24 Dec 2026 15:28:47 +0000");
        assert_eq!(date(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(date(951_782_400_000), "Tue, 29 Feb 2000 00:00:00 +0000");
        assert_eq!(subject("Ana Lima changed Home"), "Ana Lima changed Home");
        assert_eq!(subject("Um endereço"), "=?utf-8?b?VW0gZW5kZXJlw6dv?=");
        // The end of a line in a title starts no header.
        assert_eq!(subject("Home\r\nBcc: x@example.com"), "=?utf-8?b?SG9tZQ0KQmNjOiB4QGV4YW1wbGUuY29t?=");
        let long = subject(&"ç".repeat(60));
        assert!(long.split("\r\n ").count() == 3 && long.split("\r\n ").all(|word| word.len() <= 75), "{long}");
        assert_eq!(body("One line.\n\nAnother."), ("7bit", "One line.\r\n\r\nAnother.\r\n".to_owned()));
        let (encoding, text) = body(&format!("{} é = \nend \n", "word ".repeat(20)));
        assert_eq!(encoding, "quoted-printable");
        assert_eq!(text, format!("{}=\r\n{} =C3=A9 =3D=20\r\nend=20\r\n", "word ".repeat(15), "word ".repeat(5)));
        assert!(text.split("\r\n").all(|line| line.len() <= 76));
        let (encoding, text) = body(&"😀".repeat(30));
        assert_eq!(encoding, "base64");
        assert!(text.ends_with("\r\n") && text.split("\r\n").all(|line| line.len() <= 76));
        let read = |text: &str| Origin::read(text).map(|from| from.header()).map_err(str::to_owned);
        assert_eq!(read(" wiki@example.com ").as_deref(), Ok("wiki@example.com"));
        assert_eq!(read("The wiki <wiki@example.com>").as_deref(), Ok("The wiki <wiki@example.com>"));
        assert_eq!(read("\"Wiki, the\" <wiki@example.com>").as_deref(), Ok("\"Wiki, the\" <wiki@example.com>"));
        assert_eq!(read("Ação <wiki@example.com>").as_deref(), Ok("=?utf-8?b?QcOnw6Nv?= <wiki@example.com>"));
        for text in ["", "the wiki", "The wiki <wiki>", "wiki@exämple.com"] {
            assert_eq!(read(text).err().as_deref(), Some(NOT_A_SENDER), "{text}");
        }
    }

    #[test]
    fn takes_the_password_out_of_a_sentence_in_every_form_it_travels_in() {
        let address = "smtps://wiki%40example.com:p%40ss%20word%2F1@mail.example.com";
        let server = Server::read(address).unwrap_or_else(|reason| panic!("{reason}"));
        let plain = STANDARD.encode("\0wiki@example.com\0p@ss word/1");
        let said = format!("failed with {address} or p@ss word/1 or p%40ss%20word%2F1 or {plain} or {}", STANDARD.encode("p@ss word/1"));
        assert_eq!(server.without_secrets(&said), "failed with … or … or … or … or …");
        // A server with no password takes nothing out but its own address.
        let open = Server::read("smtp://mail.example.com").unwrap_or_else(|reason| panic!("{reason}"));
        assert_eq!(open.without_secrets("the server at mail.example.com said no"), "the server at mail.example.com said no");
    }
}
