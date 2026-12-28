//! Who may do what. A person and an agent are both principals, each with its own token, so the
//! history always says which one wrote. The statements and the refusals are those of the Node
//! server, and tokens and sessions are kept by the same fingerprint, so a token that the Node
//! server gave opens this one.
//!
//! The addresses that a browser calls for all of this are in [`routes`].

pub mod routes;

use std::fmt;
use std::str::FromStr;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lonely_wiki_core::js::{len16, start16, stringify, trim};
use lonely_wiki_core::{check_path, fold, kind_of};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest as _, Sha256};
use tokio_postgres::Row;

use crate::db::{Db, Queries};
use crate::errors::{Error, Result};
use crate::passwords::{Brake, Clock, clock, fingerprint, matches};
use crate::second_factor::{Typed, base32, from_base32, new_recovery_codes, new_secret, otpauth, qr, step_of_code, typed};

/// What someone may do, from the least to the most.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// Reads.
    Reader,
    /// Reads, and proposes changes that someone else publishes.
    Proposer,
    /// Publishes.
    Editor,
    /// Publishes, and says who has access.
    Owner,
}

/// The roles, from the least to the most.
pub const ROLES: [Role; 4] = [Role::Reader, Role::Proposer, Role::Editor, Role::Owner];

impl Role {
    /// The role as the database and the answers write it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reader => "reader",
            Self::Proposer => "proposer",
            Self::Editor => "editor",
            Self::Owner => "owner",
        }
    }
}

impl fmt::Display for Role {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

impl FromStr for Role {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        ROLES.into_iter().find(|role| role.as_str() == text).ok_or_else(|| Error::internal(format!("`{text}` is not a role.")))
    }
}

/// Whether a principal is a person or a program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Someone who signs in with a browser.
    Person,
    /// A program that sends its token with each request.
    Agent,
}

impl Kind {
    /// The kind as the database and the answers write it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Agent => "agent",
        }
    }
}

/// A person or an agent with access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Principal {
    /// The number of the principal in the database. The visitor has 0.
    pub id: i32,
    /// The name, which the history shows and which is never reused.
    pub name: String,
    /// A person or an agent.
    pub kind: Kind,
    /// What they may do.
    pub role: Role,
    /// Folders where a proposer publishes without a review, such as `drafts/`.
    pub publish_under: Vec<String>,
    /// What only some people change, and this one is not among them: folders, which end in
    /// `/`, and documents, folded. There a change of theirs is a proposal, whatever their role.
    pub protected: Vec<String>,
}

impl Principal {
    /// Whoever opens a public wiki without signing in. It is nobody in the database, so it
    /// writes nothing.
    #[must_use]
    pub fn visitor() -> Self {
        Self { id: 0, name: "Visitor".to_owned(), kind: Kind::Person, role: Role::Reader, publish_under: Vec::new(), protected: Vec::new() }
    }

    /// Whether this is the visitor of a public wiki.
    #[must_use]
    pub fn is_visitor(&self) -> bool {
        self.id == 0
    }

    fn of(row: &Row) -> Result<Self> {
        let (kind, role): (String, String) = (row.try_get("kind")?, row.try_get("role")?);
        Ok(Self {
            id: row.try_get("id")?,
            name: row.try_get("name")?,
            kind: if kind == "agent" { Kind::Agent } else { Kind::Person },
            role: role.parse()?,
            publish_under: row.try_get("publish_under")?,
            protected: row.try_get("protected")?,
        })
    }
}

/// Whether a rule is about a path. A rule that ends in `/` is about a folder, another about one
/// document.
///
/// ```
/// use lonely_wiki_server::principals::covers;
/// assert!(covers("people/", "people/salaries.md"));
/// assert!(!covers("people/salaries.md", "people/salaries.md.md"));
/// ```
#[must_use]
pub fn covers(rule: &str, key: &str) -> bool {
    if rule.ends_with('/') { key.starts_with(rule) } else { key == rule }
}

/// The cookie that holds the session of a person.
pub const SESSION_COOKIE: &str = "lonely_wiki";

/// Whether a rule `f` names someone, by themselves or by a group that they are in.
fn named(id: &str) -> String {
    format!(
        "(exists (select 1 from folder_readers r where r.folder_id = f.id and r.principal_id = {id})
  or exists (select 1 from folder_groups fg join group_members m on m.group_id = fg.group_id where fg.folder_id = f.id and m.principal_id = {id}))"
    )
}

/// What a rule is about, folded: its folder, or where its document is now.
const ABOUT: &str = "coalesce(d.path_key, f.folder_key)";
const RULES: &str = "closed_folders f left join documents d on d.id = f.document_id";

fn columns(table: &str) -> String {
    format!(
        "{table}.id, {table}.name, {table}.kind, {table}.role, {table}.publish_under,
  case when {table}.role = 'owner' then '{{}}'::text[] else array(select {ABOUT} from {RULES} where f.mode = 'write' and not {}) end as protected",
        named(&format!("{table}.id"))
    )
}

/// The fingerprint of a token, which is what the database keeps of it.
fn hash(token: &str) -> String {
    Sha256::digest(token.as_bytes()).iter().map(|byte| format!("{byte:02x}")).collect()
}

fn random_token(prefix: &str) -> Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(Error::internal)?;
    Ok(format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes)))
}

fn new_token() -> Result<String> {
    random_token("lw_")
}

/// What a sign-in gives: a session, or, for someone with a second factor, a ticket that only
/// the code turns into one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    /// The token of a session.
    Session(String),
    /// The ticket that waits for the code.
    Ticket(String),
}

const WRONG_CODE: &str = "This code is wrong. Type the six digits that the app shows now, or one of your recovery codes.";
const TOO_LATE: &str = "The sign-in took too long. Start again with your email and password.";
const NO_KEY: &str = "No key waits for a code, or it waited for more than an hour. Start turning the second factor on again.";

/// Whether a principal has a role, or a higher one.
#[must_use]
pub fn at_least(principal: &Principal, role: Role) -> bool {
    principal.role >= role
}

/// Refuses whoever does not have a role, or a higher one.
///
/// # Errors
/// 403, with both roles.
pub fn require_role(principal: &Principal, role: Role) -> Result<()> {
    if at_least(principal, role) {
        return Ok(());
    }
    Err(Error::wiki(403, format!("This needs the role {role}; {} has the role {}.", principal.name, principal.role)))
}

/// Someone that the identity provider named.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// What the provider calls them, which never changes.
    pub subject: String,
    /// The email that the provider confirmed, or the empty text.
    pub email: String,
    /// Their name at the provider.
    pub name: String,
    /// The role of someone whom the owner did not name, when the installation gives one.
    pub role: Option<Role>,
}

/// A new access, as the owner asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct NewPrincipal {
    /// The name, 1 to 80 characters.
    pub name: String,
    /// A person or an agent.
    pub kind: Kind,
    /// What they may do.
    pub role: Role,
    /// Folders where a proposer publishes without a review.
    #[serde(default)]
    pub publish_under: Vec<String>,
    /// The email with which a person signs in.
    #[serde(default)]
    pub email: Option<String>,
}

/// A new access, with the token that is shown once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Created {
    /// Who was made.
    pub principal: Principal,
    /// The token, which the database keeps only the fingerprint of.
    pub token: String,
}

/// A rule of access: who reads, or who changes, a folder or one page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Rule {
    /// The number of the rule.
    pub id: i32,
    /// The folder, which ends in `/`, or the path of the page as it is now.
    pub path: String,
    /// Whether the rule is about one page, which it follows when the page moves.
    pub page: bool,
    /// `read`: only the named read it. `write`: everyone reads it, and only the named change it.
    pub mode: Mode,
    /// The principals that the rule names.
    pub readers: Vec<i32>,
    /// The groups that the rule names.
    pub groups: Vec<i32>,
}

/// What a rule limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Only the named read there.
    #[default]
    Read,
    /// Everyone reads there, and only the named change it.
    Write,
}

impl Mode {
    /// The mode as the database and the answers write it.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Read => "read",
            Self::Write => "write",
        }
    }
}

/// Whether a rule closes a path to some readers, and whether one lets only some change it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Limits {
    /// Only some read it.
    pub read: bool,
    /// Only some change it.
    pub write: bool,
}

/// A group of people and agents, which a rule names as it names one of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Group {
    /// The number of the group.
    pub id: i32,
    /// Its name, which is of one group.
    pub name: String,
    /// The principals in it.
    pub members: Vec<i32>,
}

/// What a person sees of their own account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Account {
    /// The email with which they sign in.
    pub email: Option<String>,
    /// Whether they chose a password.
    pub has_password: bool,
    /// `each` or `off`: whether the wiki writes to them about what they follow.
    pub mail: String,
    /// `en` or `pt`: the language of their screens.
    pub language: String,
    /// Whether the wiki asks for a code after the password.
    pub second_factor: bool,
    /// How many recovery codes were not used.
    pub recovery_codes: i32,
}

/// A person with access and an email, for a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reachable {
    /// Their name.
    pub name: String,
    /// Their email.
    pub email: String,
    /// `en` or `pt`.
    pub language: String,
}

/// An address that signs in once, for the person of an email.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reset {
    /// The token of the address.
    pub token: String,
    /// The name of the person.
    pub name: String,
    /// Their email.
    pub email: String,
    /// `en` or `pt`.
    pub language: String,
}

/// The key of a second factor that waits for its first code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StartedFactor {
    /// The key, as base32, for someone who types it into the app.
    pub secret: String,
    /// The address that the app reads.
    pub uri: String,
    /// The address as a QR code: rows of `1` and `0`.
    pub qr: Vec<String>,
}

/// Whether a row of `principals` has a second factor that a code confirmed.
const HAS_FACTOR: &str = "exists (select 1 from second_factors f where f.principal_id = principals.id and f.confirmed_at is not null)";

/// The people and the agents of a wiki, and what each may do.
pub struct Principals {
    db: Db,
    now: Clock,
    brake: Brake,
    /// Three addresses by email in a quarter of an hour, for one email.
    asked: Brake,
    /// Wrong codes of the second factor, counted for each person as wrong passwords are.
    codes: Brake,
    /// Default when the owner has no stored visitor preference.
    anonymous: Option<bool>,
    /// The name of the owner that the first run makes.
    owner: String,
}

impl fmt::Debug for Principals {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("Principals").field("db", &self.db).field("owner", &self.owner).finish_non_exhaustive()
    }
}

impl Principals {
    /// The principals of a database, with the clock of the machine.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self::with_clock(db, clock())
    }

    /// The principals of a database. `now` is the clock that the codes of the second factor
    /// and the brakes read. A test gives its own.
    #[must_use]
    pub fn with_clock(db: Db, now: Clock) -> Self {
        Self {
            db,
            brake: Brake::new(10, now.clone()),
            asked: Brake::new(3, now.clone()),
            codes: Brake::saying(10, now.clone(), "Too many wrong codes for this account."),
            now,
            anonymous: None,
            owner: "owner".to_owned(),
        }
    }

    pub(crate) fn with_anonymous_access(mut self, anonymous: Option<bool>) -> Self {
        self.anonymous = anonymous;
        self
    }

    /// The same principals, with the name that the first run gives the owner: `WIKI_OWNER`.
    #[must_use]
    pub fn owner_named(mut self, name: &str) -> Self {
        name.clone_into(&mut self.owner);
        self
    }

    /// Whose token or session this is, when it is of someone with access.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn by_token(&self, token: &str) -> Result<Option<Principal>> {
        let sql = format!(
            "select {} from principals p where revoked_at is null and (token_hash = $1
         or exists (select 1 from sessions s where s.principal_id = p.id and s.token_hash = $1 and s.expires_at > now()))",
            columns("p")
        );
        self.db.first(&sql, &[&hash(token)]).await?.as_ref().map(Principal::of).transpose()
    }

    /// A session for someone that the identity provider named. The first time, a person is
    /// found by the email that the owner gave them; after it by the identity itself, so a new
    /// email changes nothing and an email that passes to someone else opens nothing.
    ///
    /// # Errors
    /// 403 when the identity has no access.
    pub async fn sign_in(&self, who: &Identity) -> Result<String> {
        let tx = self.db.begin().await?;
        let read = |row: Row| -> Result<(i32, bool)> { Ok((row.try_get("id")?, row.try_get("revoked")?)) };
        let mut person = tx
            .first("select id, revoked_at is not null as revoked from principals where subject = $1", &[&who.subject])
            .await?
            .map(read)
            .transpose()?;
        if person.is_none() && !who.email.is_empty() {
            person = tx
                .first(
                    "update principals set subject = $1 where email = $2 and subject is null and kind = 'person' and revoked_at is null
           returning id, false as revoked",
                    &[&who.subject, &who.email],
                )
                .await?
                .map(read)
                .transpose()?;
        }
        if let (None, Some(role), false) = (person, who.role, who.email.is_empty()) {
            // A name is never reused, so the second person with one gets the email beside it.
            let beside = start16(trim(&format!("{} ({})", start16(&who.name, 40), who.email)), 80);
            for name in [start16(&who.name, 80), beside].into_iter().filter(|name| !name.is_empty()) {
                person = tx
                    .first(
                        "insert into principals (name, kind, role, token_hash, email, subject) values ($1, 'person', $2, $3, $4, $5)
             on conflict do nothing returning id, false as revoked",
                        &[&name, &role.as_str(), &hash(&new_token()?), &who.email, &who.subject],
                    )
                    .await?
                    .map(read)
                    .transpose()?;
                if person.is_some() {
                    break;
                }
            }
        }
        let Some((id, false)) = person else {
            let whom =
                [who.email.as_str(), who.name.as_str(), "This identity"].into_iter().find(|text| !text.is_empty()).unwrap_or_default();
            let advice = if who.email.is_empty() { ", and check that the provider confirms your email" } else { "" };
            return Err(Error::wiki(403, format!("{whom} has no access to this wiki. Ask its owner{advice}.")));
        };
        let token = session(&tx, id).await?;
        tx.commit().await?;
        Ok(token)
    }

    // An access token cannot link an account, issue a session or create an owner.
    pub(crate) async fn linked(&self, subject: &str) -> Result<Option<Principal>> {
        let sql = format!("select {} from principals p where subject = $1 and kind = 'person' and revoked_at is null", columns("p"));
        self.db.first(&sql, &[&subject]).await?.as_ref().map(Principal::of).transpose()
    }

    /// The first step for someone with a second factor, and the whole sign-in for anyone else.
    ///
    /// # Errors
    /// 401 when the email or the password is wrong, and 429 after too many wrong ones.
    pub async fn sign_in_with_password(&self, email: &str, password: &str) -> Result<Entry> {
        let address = trim(email).to_lowercase();
        self.brake.take(&address)?;
        let person = self
            .db
            .first("select id, password_hash from principals where email = $1 and kind = 'person' and revoked_at is null and password_hash is not null", &[&address])
            .await?;
        let kept: Option<String> = person.as_ref().map(|row| row.try_get("password_hash")).transpose()?;
        let (true, Some(person)) = (matches(password, kept.as_deref()).await?, person) else {
            return Err(Error::wiki(401, "The email or the password is wrong."));
        };
        self.brake.forget(&address);
        enter(&self.db, person.try_get("id")?, false).await
    }

    /// The second step of a sign-in: the code of the app, or a recovery code, for the ticket
    /// that the first step gave. The ticket is spent with the code, so it makes one session.
    ///
    /// # Errors
    /// 401 when the ticket is not one that waits, or the code is wrong.
    pub async fn sign_in_with_code(&self, ticket: &str, code: &str) -> Result<String> {
        let waiting = self
            .db
            .first(
                "select t.principal_id, t.forgets_password from tickets t join principals p on p.id = t.principal_id
       where t.token_hash = $1 and t.expires_at > now() and p.revoked_at is null",
                &[&hash(ticket)],
            )
            .await?
            .ok_or_else(|| Error::wiki(401, TOO_LATE))?;
        let (id, forgets_password): (i32, bool) = (waiting.try_get("principal_id")?, waiting.try_get("forgets_password")?);
        self.check_code(id, code, 401).await?;
        let tx = self.db.begin().await?;
        let spent = tx.query("delete from tickets where token_hash = $1 returning principal_id", &[&hash(ticket)]).await?;
        if spent.is_empty() {
            return Err(Error::wiki(401, TOO_LATE));
        }
        // The ticket came from the address for a forgotten password, and now it is the person.
        if forgets_password {
            forget_password(&tx, id, "").await?;
        }
        let token = session(&tx, id).await?;
        tx.commit().await?;
        Ok(token)
    }

    /// Whether this is the code that the app shows now, or a recovery code that was not used. A
    /// wrong one counts for the person as a wrong password does, wherever it is typed, so six
    /// digits are not guessed. A right one is spent: the step of a code is remembered, and a
    /// recovery code is deleted.
    async fn check_code(&self, id: i32, code: &str, status: u16) -> Result<()> {
        let factor =
            self.db.first("select secret from second_factors where principal_id = $1 and confirmed_at is not null", &[&id]).await?;
        let Some(factor) = factor else { return Err(Error::wiki(409, "The second factor is not on.")) };
        let secret: String = factor.try_get("secret")?;
        let key = id.to_string();
        self.codes.take(&key)?;
        match typed(code) {
            Typed::App(app) => {
                let Some(step) = step_of_code(&from_base32(&secret)?, &app, (self.now)()) else {
                    return Err(Error::wiki(status, WRONG_CODE));
                };
                let step = i32::try_from(step).map_err(Error::internal)?;
                // Written only when the step is later than the last one, so one code never passes twice, even at the same moment.
                let later = self
                    .db
                    .query(
                        "update second_factors set last_step = $2 where principal_id = $1 and confirmed_at is not null and coalesce(last_step, 0) < $2 returning principal_id",
                        &[&id, &step],
                    )
                    .await?;
                if later.is_empty() {
                    return Err(Error::wiki(status, "This code was used already. Wait for the app to show the next one."));
                }
            }
            Typed::Recovery(recovery) => {
                let used = self
                    .db
                    .query(
                        "delete from recovery_codes where principal_id = $1 and code_hash = $2 returning principal_id",
                        &[&id, &hash(&recovery)],
                    )
                    .await?;
                if used.is_empty() {
                    return Err(Error::wiki(status, WRONG_CODE));
                }
            }
        }
        self.codes.forget(&key);
        Ok(())
    }

    /// A person who typed their password again: an open session is not enough to change how the
    /// account is protected. Answers their email.
    async fn with_password(&self, user: &Principal, current: &str, needed: bool) -> Result<Option<String>> {
        let row = self.db.first("select email, password_hash from principals where id = $1 and kind = 'person'", &[&user.id]).await?;
        let Some(row) = row else { return Err(Error::wiki(403, "Only a person has a second factor.")) };
        let (email, kept): (Option<String>, Option<String>) = (row.try_get("email")?, row.try_get("password_hash")?);
        match kept {
            None if needed => return Err(Error::wiki(409, "Choose a password first. The second factor is asked after it.")),
            None => {}
            Some(kept) => {
                let key = format!("account {}", user.id);
                self.brake.take(&key)?;
                if !matches(current, Some(&kept)).await? {
                    return Err(Error::wiki(403, "The current password is wrong."));
                }
                self.brake.forget(&key);
            }
        }
        Ok(email)
    }

    /// Start turning the second factor on: a new key, as text and as the QR code that an app
    /// reads. Nothing is on until [`Principals::confirm_second_factor`] gets a code, since the
    /// app may never have read it. The key waits an hour for that code, so one that was left
    /// behind confirms nothing later. `issuer` is the name of the wiki in the app, its address.
    ///
    /// # Errors
    /// 403 when the password is wrong, and 409 when there is no password or the factor is on.
    pub async fn start_second_factor(&self, user: &Principal, current: &str, issuer: &str) -> Result<StartedFactor> {
        let email = self.with_password(user, current, true).await?;
        let secret = new_secret()?;
        let kept = self
            .db
            .query(
                "insert into second_factors (principal_id, secret) values ($1, $2)
       on conflict (principal_id) do update set secret = excluded.secret, started_at = now(), last_step = null where second_factors.confirmed_at is null
       returning principal_id",
                &[&user.id, &base32(&secret)],
            )
            .await?;
        if kept.is_empty() {
            return Err(Error::wiki(409, "The second factor is already on. To use another app, turn it off first."));
        }
        let uri = otpauth(&secret, email.as_deref().unwrap_or(&user.name), issuer);
        Ok(StartedFactor { secret: base32(&secret), qr: qr(&uri)?, uri })
    }

    /// Turn the second factor on with a code of the app, and get the recovery codes, which are
    /// shown once.
    ///
    /// # Errors
    /// 409 when no key waits for a code, and 403 when the code is wrong.
    pub async fn confirm_second_factor(&self, user: &Principal, code: &str) -> Result<Vec<String>> {
        let pending = self
            .db
            .first("select secret from second_factors where principal_id = $1 and confirmed_at is null and started_at > now() - interval '1 hour'", &[&user.id])
            .await?;
        let Some(pending) = pending else { return Err(Error::wiki(409, NO_KEY)) };
        let secret: String = pending.try_get("secret")?;
        let key = user.id.to_string();
        self.codes.take(&key)?;
        let step = match typed(code) {
            Typed::App(app) => step_of_code(&from_base32(&secret)?, &app, (self.now)()),
            Typed::Recovery(_) => None,
        };
        let Some(step) = step else {
            return Err(Error::wiki(
                403,
                "This code is wrong. Type the six digits that the app shows now. If it fails again, check that the clock of the phone is right.",
            ));
        };
        let step = i32::try_from(step).map_err(Error::internal)?;
        self.codes.forget(&key);
        let codes = new_recovery_codes()?;
        let tx = self.db.begin().await?;
        // The step of this code is the last one used, so it does not sign in afterwards.
        let on = tx
            .query(
                "update second_factors set confirmed_at = now(), last_step = $2 where principal_id = $1 and confirmed_at is null and secret = $3 returning principal_id",
                &[&user.id, &step, &secret],
            )
            .await?;
        if on.is_empty() {
            return Err(Error::wiki(409, NO_KEY));
        }
        keep_recovery_codes(&tx, user.id, &codes).await?;
        tx.commit().await?;
        Ok(codes)
    }

    /// Turn the second factor off: the password, when there is one, and a code.
    ///
    /// # Errors
    /// 403 when the password or the code is wrong, and 409 when the factor is not on.
    pub async fn turn_off_second_factor(&self, user: &Principal, current: Option<&str>, code: &str) -> Result<()> {
        self.with_password(user, current.unwrap_or(""), false).await?;
        self.check_code(user.id, code, 403).await?;
        let tx = self.db.begin().await?;
        drop_second_factor(&tx, user.id).await?;
        tx.commit().await
    }

    /// Ten new recovery codes, for a code. The ones of before stop working.
    ///
    /// # Errors
    /// 403 when the code is wrong, and 409 when the factor is not on.
    pub async fn renew_recovery_codes(&self, user: &Principal, code: &str) -> Result<Vec<String>> {
        self.check_code(user.id, code, 403).await?;
        let codes = new_recovery_codes()?;
        let tx = self.db.begin().await?;
        keep_recovery_codes(&tx, user.id, &codes).await?;
        tx.commit().await?;
        Ok(codes)
    }

    /// What a person sees of their own account. Nobody in the database, such as the visitor,
    /// has an account with nothing in it.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn account(&self, id: i32) -> Result<Account> {
        let sql = format!(
            "select email, password_hash is not null as has_password, mail, language, {HAS_FACTOR} as second_factor,
        (select count(*)::int from recovery_codes r where r.principal_id = principals.id) as recovery_codes
       from principals where id = $1"
        );
        let Some(row) = self.db.first(&sql, &[&id]).await? else {
            return Ok(Account {
                email: None,
                has_password: false,
                mail: "off".to_owned(),
                language: "en".to_owned(),
                second_factor: false,
                recovery_codes: 0,
            });
        };
        Ok(Account {
            email: row.try_get("email")?,
            has_password: row.try_get("has_password")?,
            mail: row.try_get("mail")?,
            language: row.try_get("language")?,
            second_factor: row.try_get("second_factor")?,
            recovery_codes: row.try_get("recovery_codes")?,
        })
    }

    /// Whether the wiki writes to a person about what they follow: `each` or `off`. Turning it
    /// on starts from now.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn set_mail(&self, user: &Principal, mail: &str) -> Result<()> {
        let tx = self.db.begin().await?;
        tx.execute("update principals set mail = $2 where id = $1", &[&user.id, &mail]).await?;
        tx.execute("update notices set mailed_at = now() where principal_id = $1 and mailed_at is null", &[&user.id]).await?;
        tx.commit().await
    }

    /// The language of the screens of a person, `en` or `pt`, so that a message comes in the
    /// same one.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn set_language(&self, user: &Principal, language: &str) -> Result<()> {
        self.db.execute("update principals set language = $2 where id = $1", &[&user.id, &language]).await?;
        Ok(())
    }

    /// The names of the people with access, in their order. A comment mentions them.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn people(&self) -> Result<Vec<String>> {
        let rows =
            self.db.query("select name from principals where kind = 'person' and revoked_at is null order by lower(name)", &[]).await?;
        rows.iter().map(|row| Ok(row.try_get("name")?)).collect()
    }

    /// A person with access and an email, for a message.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn reachable(&self, id: i32) -> Result<Option<Reachable>> {
        let row = self.db.first("select name, email, language from principals where id = $1 and kind = 'person' and revoked_at is null and email is not null", &[&id]).await?;
        row.map(|row| Ok(Reachable { name: row.try_get("name")?, email: row.try_get("email")?, language: row.try_get("language")? }))
            .transpose()
    }

    /// An address that signs in once, within half an hour, for the person of an email. Asking
    /// for it changes nothing, or anyone could close the access of another by typing their
    /// email. Nothing when nobody has the email, or it asked too often.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn reset(&self, input: &str) -> Result<Option<Reset>> {
        let address = trim(input).to_lowercase();
        if self.asked.take(&address).is_err() {
            return Ok(None);
        }
        let person = self
            .db
            .first(
                "select id, name, email, language from principals where email = $1 and kind = 'person' and revoked_at is null",
                &[&address],
            )
            .await?;
        let Some(person) = person else { return Ok(None) };
        let token = new_token()?;
        let id: i32 = person.try_get("id")?;
        self.db.execute("delete from resets where expires_at < now()", &[]).await?;
        self.db
            .execute(
                "insert into resets (token_hash, principal_id, expires_at) values ($1, $2, now() + interval '30 minutes')",
                &[&hash(&token), &id],
            )
            .await?;
        Ok(Some(Reset { token, name: person.try_get("name")?, email: person.try_get("email")?, language: person.try_get("language")? }))
    }

    /// Sign in with an address that came by email. It works once. The password is forgotten
    /// here, and every other session ends: whoever reads the email of the person is the person.
    /// With a second factor that is not enough, so the address gives a ticket and nothing
    /// changes before the code is right.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn use_reset(&self, token: &str) -> Result<Option<Entry>> {
        let tx = self.db.begin().await?;
        let row = tx
            .first(
                "delete from resets r using principals p where r.token_hash = $1 and r.expires_at > now()
         and p.id = r.principal_id and p.revoked_at is null returning r.principal_id",
                &[&hash(token)],
            )
            .await?;
        let Some(row) = row else {
            tx.commit().await?;
            return Ok(None);
        };
        let id: i32 = row.try_get("principal_id")?;
        let entry = enter(&tx, id, true).await?;
        if let Entry::Session(session) = &entry {
            forget_password(&tx, id, session).await?;
        }
        tx.commit().await?;
        Ok(Some(entry))
    }

    /// Choose a password, and get a new session. Every other session ends, and so does the
    /// address or token that opened the first one: from here on the person signs in with the
    /// password. Only the owner gives emails, the owner's own too, since an email says who
    /// someone is.
    ///
    /// # Errors
    /// 403 when the current password is wrong, 409 when the access has no email or another
    /// person has it, and 400 when the password is too short or too long.
    pub async fn set_password(&self, user: &Principal, email: Option<&str>, current: Option<&str>, password: &str) -> Result<String> {
        let row = self.db.first("select email, password_hash from principals where id = $1 and kind = 'person'", &[&user.id]).await?;
        let Some(row) = row else { return Err(Error::wiki(403, "Only a person has a password.")) };
        let (kept_email, kept): (Option<String>, Option<String>) = (row.try_get("email")?, row.try_get("password_hash")?);
        let key = format!("account {}", user.id);
        if let Some(kept) = &kept {
            self.brake.take(&key)?;
            if !matches(current.unwrap_or(""), Some(kept)).await? {
                return Err(Error::wiki(403, "The current password is wrong."));
            }
            self.brake.forget(&key);
        }
        let owner = user.role == Role::Owner;
        let address = if owner {
            checked_email(email.or(kept_email.as_deref()).unwrap_or(""))?
        } else {
            kept_email.filter(|address| !address.is_empty())
        };
        let Some(address) = address else {
            return Err(Error::wiki(
                409,
                if owner {
                    "Give the email that you will sign in with."
                } else {
                    "Your access has no email yet. Ask the owner of the wiki to give it one."
                },
            ));
        };
        let kept = fingerprint(password).await?;
        self.release(Some(&address)).await?;
        let tx = self.db.begin().await?;
        let rows = tx
            .query(
                "update principals set password_hash = $2, token_hash = $3, subject = case when email = $4 then subject end, email = $4 where id = $1
         and not exists (select 1 from principals o where o.email = $4 and o.id <> $1) returning id",
                &[&user.id, &kept, &hash(&new_token()?), &address],
            )
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(409, "Another person has this email."));
        }
        sign_out(&tx, user.id).await?;
        let token = session(&tx, user.id).await?;
        tx.commit().await?;
        Ok(token)
    }

    /// A new address to sign in, for someone who lost the first, forgot the password or lost
    /// the phone. The second factor goes off with the password: the owner vouches for the
    /// person.
    ///
    /// # Errors
    /// 404 when the number is not of a person with access, or is of the owner.
    pub async fn renew(&self, id: i32) -> Result<String> {
        let token = new_token()?;
        let rows = self
            .db
            .query(
                "update principals set token_hash = $2, password_hash = null where id = $1 and kind = 'person' and role <> 'owner' and revoked_at is null returning id",
                &[&id, &hash(&token)],
            )
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(404, "There is no such person with access."));
        }
        drop_second_factor(&self.db, id).await?;
        sign_out(&self.db, id).await?;
        Ok(token)
    }

    /// Whether anyone who opens the address reads the wiki, as a visitor.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn is_public(&self) -> Result<bool> {
        match self.db.first("select value from settings where key = 'public'", &[]).await? {
            Some(row) => Ok(row.try_get::<_, String>(0)? == "yes"),
            None => Ok(self.anonymous.unwrap_or(false)),
        }
    }

    /// Opens the wiki to visitors, or closes it to them.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn set_public(&self, on: bool) -> Result<()> {
        let value = if on { "yes" } else { "no" };
        self.db
            .execute(
                "insert into settings (key, value) values ('public', $1) on conflict (key) do update set value = excluded.value",
                &[&value],
            )
            .await?;
        Ok(())
    }

    /// A revoked access keeps its email and identity, which stay refused until the owner gives
    /// them to someone.
    async fn release(&self, address: Option<&str>) -> Result<()> {
        if let Some(address) = address.filter(|address| !address.is_empty()) {
            self.db
                .execute("update principals set email = null, subject = null where email = $1 and revoked_at is not null", &[&address])
                .await?;
        }
        Ok(())
    }

    /// Ends the session of a token.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn sign_out(&self, token: &str) -> Result<()> {
        self.db.execute("delete from sessions where token_hash = $1", &[&hash(token)]).await?;
        Ok(())
    }

    /// The email with which a person signs in. A new one also forgets the identity of the old.
    ///
    /// # Errors
    /// 400 when the text is not an email, and 409 when another person has it or the access is
    /// not an active person.
    pub async fn set_email(&self, id: i32, input: &str) -> Result<()> {
        let address = checked_email(input)?;
        self.release(address.as_deref()).await?;
        let rows = self
            .db
            .query(
                "update principals set email = $2, subject = null where id = $1 and kind = 'person' and revoked_at is null
       and not exists (select 1 from principals o where o.email = $2 and o.id <> $1) returning id",
                &[&id, &address],
            )
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(409, "Another person has this email, or this access is not an active person."));
        }
        sign_out(&self.db, id).await
    }

    /// Everyone who has or had access, for the owner: each as an object of JSON with what
    /// [`Principal`] has and `email`, `has_password`, `second_factor`, `created_at`,
    /// `revoked_at` and `last_call`.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn list(&self) -> Result<Vec<Value>> {
        let sql = format!(
            "select {}, email, password_hash is not null as has_password, {HAS_FACTOR} as second_factor, created_at, revoked_at,
        (select max(created_at) from tool_calls where principal_id = principals.id) as last_call
       from principals order by revoked_at nulls first, id",
            columns("principals")
        );
        self.db.json(&sql, &[]).await
    }

    /// A new access, and its token, which is shown once.
    ///
    /// # Errors
    /// 400 when the name, the role of an agent, a folder or the email is not accepted, and 409
    /// when the name or the email is taken.
    pub async fn create(&self, input: &NewPrincipal) -> Result<Created> {
        let name = trim(&input.name);
        if name.is_empty() || len16(name) > 80 {
            return Err(Error::wiki(400, "The name needs 1 to 80 characters."));
        }
        if input.kind == Kind::Agent && matches!(input.role, Role::Owner | Role::Editor) {
            return Err(Error::wiki(400, "An agent reads or proposes. To let it publish, name the folders where it may."));
        }
        let folders = input.publish_under.iter().map(|one| folder(one)).collect::<Result<Vec<String>>>()?;
        let address = if input.kind == Kind::Person { checked_email(input.email.as_deref().unwrap_or(""))? } else { None };
        self.release(address.as_deref()).await?;
        let token = new_token()?;
        let sql = format!(
            "insert into principals (name, kind, role, publish_under, token_hash, email) values ($1, $2, $3, $4, $5, $6)
       on conflict do nothing returning {}",
            columns("principals")
        );
        let row = self.db.first(&sql, &[&name, &input.kind.as_str(), &input.role.as_str(), &folders, &hash(&token), &address]).await?;
        let Some(row) = row else {
            return Err(Error::wiki(
                409,
                format!("The name {name} is taken, or the email is. A name is never reused, because the history shows it."),
            ));
        };
        Ok(Created { principal: Principal::of(&row)?, token })
    }

    /// Ends an access. Its name stays in the history.
    ///
    /// # Errors
    /// 404 when the number is not of an active access, or is of the owner.
    pub async fn revoke(&self, id: i32) -> Result<()> {
        let rows = self
            .db
            .query("update principals set revoked_at = now() where id = $1 and role <> 'owner' and revoked_at is null returning id", &[&id])
            .await?;
        if rows.is_empty() {
            return Err(Error::wiki(404, "There is no such active access, or it is the owner's."));
        }
        Ok(())
    }

    /// The closed folders and the closed pages that someone does not read, folded: a folder
    /// ends in `/`, and a page is where it is now. The owner reads everything. Someone reads
    /// what a rule closes when it names them or a group that they are in.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn hidden(&self, principal: &Principal) -> Result<Vec<String>> {
        if principal.role == Role::Owner {
            return Ok(Vec::new());
        }
        let sql = format!("select {ABOUT} as key from {RULES} where f.mode = 'read' and not {}", named("$1"));
        self.db.query(&sql, &[&principal.id]).await?.iter().map(|row| Ok(row.try_get("key")?)).collect()
    }

    /// The rules: each folder or page that only some read (`read`) or only some change
    /// (`write`).
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn closed(&self) -> Result<Vec<Rule>> {
        let sql = format!(
            "select f.id, coalesce(d.path, f.folder) as path, f.document_id is not null as page, f.mode,
        array(select principal_id from folder_readers where folder_id = f.id order by 1) as readers,
        array(select group_id from folder_groups where folder_id = f.id order by 1) as groups
       from {RULES} order by {ABOUT}"
        );
        let rows = self.db.query(&sql, &[]).await?;
        rows.iter()
            .map(|row| {
                let mode: String = row.try_get("mode")?;
                Ok(Rule {
                    id: row.try_get("id")?,
                    path: row.try_get("path")?,
                    page: row.try_get("page")?,
                    mode: if mode == "write" { Mode::Write } else { Mode::Read },
                    readers: row.try_get("readers")?,
                    groups: row.try_get("groups")?,
                })
            })
            .collect()
    }

    /// Close a folder or one page to everyone but the owner and whom the rule names, or let
    /// only them change it, or change who they are. A path that names a document of the wiki
    /// is a rule for that page, which follows it when it moves. A path has one rule.
    ///
    /// # Errors
    /// 404 when the path is of a document that the wiki does not have, and 400 when it is not
    /// a folder of the wiki.
    pub async fn close(&self, input: &str, readers: &[i32], groups: &[i32], mode: Mode) -> Result<()> {
        let about = self.about(input).await?;
        let tx = self.db.begin().await?;
        let row = match &about {
            About::Document(document) => {
                tx.one("insert into closed_folders (document_id, mode) values ($1, $2) on conflict (document_id) do update set mode = excluded.mode returning id", &[
                    document,
                    &mode.as_str(),
                ])
                .await?
            }
            About::Folder(folder) => {
                tx.one(
                    "insert into closed_folders (folder, folder_key, mode) values ($1, $2, $3) on conflict (folder_key) do update set mode = excluded.mode returning id",
                    &[folder, &fold(folder), &mode.as_str()],
                )
                .await?
            }
        };
        let id: i32 = row.try_get("id")?;
        tx.execute("delete from folder_readers where folder_id = $1", &[&id]).await?;
        tx.execute(
            "insert into folder_readers (folder_id, principal_id) select $1, id from principals where id = any($2) and revoked_at is null",
            &[&id, &readers],
        )
        .await?;
        tx.execute("delete from folder_groups where folder_id = $1", &[&id]).await?;
        tx.execute("insert into folder_groups (folder_id, group_id) select $1, id from groups where id = any($2)", &[&id, &groups]).await?;
        tx.commit().await
    }

    /// What a path names for a rule: a document that the wiki has, or a folder.
    async fn about(&self, input: &str) -> Result<About> {
        let path = trim(input).trim_start_matches('/');
        let document = self.db.first("select id from documents where path_key = $1 and not deleted", &[&fold(path)]).await?;
        if let Some(document) = document {
            return Ok(About::Document(document.try_get("id")?));
        }
        if kind_of(path).is_some() {
            return Err(Error::wiki(
                404,
                format!("The wiki has no document `{path}`. A rule is for a document that exists, or for a folder."),
            ));
        }
        Ok(About::Folder(folder(input)?))
    }

    /// Removes a rule, so that everyone reads and changes there again.
    ///
    /// # Errors
    /// 404 when there is no such rule.
    pub async fn open(&self, id: i32) -> Result<()> {
        if self.db.query("delete from closed_folders where id = $1 returning id", &[&id]).await?.is_empty() {
            return Err(Error::wiki(404, "There is no such rule."));
        }
        Ok(())
    }

    /// Whether a rule closes a path to some readers, and whether one lets only some change it.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn limits(&self, path: &str) -> Result<Limits> {
        let rows = self.db.query(&format!("select f.mode, {ABOUT} as key from {RULES}"), &[]).await?;
        let key = fold(path);
        let mut limits = Limits { read: false, write: false };
        for row in &rows {
            let (mode, rule): (String, String) = (row.try_get("mode")?, row.try_get("key")?);
            if covers(&rule, &key) {
                limits.read |= mode == "read";
                limits.write |= mode == "write";
            }
        }
        Ok(limits)
    }

    /// The groups, each with its members.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn groups(&self) -> Result<Vec<Group>> {
        let rows = self
            .db
            .query("select g.id, g.name, array(select principal_id from group_members where group_id = g.id order by 1) as members from groups g order by g.name_key", &[])
            .await?;
        rows.iter().map(|row| Ok(Group { id: row.try_get("id")?, name: row.try_get("name")?, members: row.try_get("members")? })).collect()
    }

    /// A new group, or with an `id` another name and other members for one. A name is of one
    /// group. Answers the number of the group.
    ///
    /// # Errors
    /// 400 when the name is empty or long, 404 when there is no such group, and 409 when
    /// another group has the name.
    pub async fn keep_group(&self, id: Option<i32>, name: &str, members: &[i32]) -> Result<i32> {
        let name = trim(name);
        if name.is_empty() || len16(name) > 80 {
            return Err(Error::wiki(400, "The name of a group needs 1 to 80 characters."));
        }
        let tx = self.db.begin().await?;
        let row = match id {
            None => tx.first("insert into groups (name, name_key) values ($1, $2) on conflict do nothing returning id", &[&name, &fold(name)]).await?,
            Some(id) => {
                tx.first(
                    "update groups set name = $2, name_key = $3 where id = $1 and not exists (select 1 from groups o where o.name_key = $3 and o.id <> $1) returning id",
                    &[&id, &name, &fold(name)],
                )
                .await?
            }
        };
        let Some(row) = row else {
            if let Some(id) = id
                && tx.query("select 1 from groups where id = $1", &[&id]).await?.is_empty()
            {
                return Err(Error::wiki(404, "There is no such group."));
            }
            return Err(Error::wiki(409, format!("Another group is named {name}.")));
        };
        let group: i32 = row.try_get("id")?;
        tx.execute("delete from group_members where group_id = $1", &[&group]).await?;
        tx.execute(
            "insert into group_members (group_id, principal_id) select $1, id from principals where id = any($2) and revoked_at is null",
            &[&group, &members],
        )
        .await?;
        tx.commit().await?;
        Ok(group)
    }

    /// Remove a group. The rules that named it stay, without it, so nothing opens.
    ///
    /// # Errors
    /// 404 when there is no such group.
    pub async fn remove_group(&self, id: i32) -> Result<()> {
        if self.db.query("delete from groups where id = $1 returning id", &[&id]).await?.is_empty() {
            return Err(Error::wiki(404, "There is no such group."));
        }
        Ok(())
    }

    /// The owner on the first run, or a new token for one who lost the password or the phone:
    /// the second factor goes off too, since whoever runs the server is the owner. Nothing
    /// when nothing was asked.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn owner_token(&self, renew: bool) -> Result<Option<String>> {
        let owner = self.db.first("select id from principals where role = 'owner' order by id limit 1", &[]).await?;
        let Some(owner) = owner else {
            let made = self
                .create(&NewPrincipal {
                    name: self.owner.clone(),
                    kind: Kind::Person,
                    role: Role::Owner,
                    publish_under: Vec::new(),
                    email: None,
                })
                .await?;
            return Ok(Some(made.token));
        };
        if !renew {
            return Ok(None);
        }
        let id: i32 = owner.try_get("id")?;
        let token = new_token()?;
        self.db.execute("update principals set token_hash = $1, password_hash = null where id = $2", &[&hash(&token), &id]).await?;
        drop_second_factor(&self.db, id).await?;
        sign_out(&self.db, id).await?;
        Ok(Some(token))
    }

    /// Writes down that an agent called a tool, with the first 500 characters of what it sent.
    ///
    /// # Errors
    /// When the database refuses.
    pub async fn log(&self, principal: &Principal, tool: &str, input: &Value, failed: bool) -> Result<()> {
        let input = if input.is_null() { "{}".to_owned() } else { stringify(input) };
        self.db
            .execute(
                "insert into tool_calls (principal_id, tool, input, failed) values ($1, $2, $3, $4)",
                &[&principal.id, &tool, &start16(&input, 500), &failed],
            )
            .await?;
        Ok(())
    }

    /// The last hundred calls of tools, for the owner: each as an object of JSON with `id`,
    /// `name`, `tool`, `input`, `failed` and `created_at`.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn calls(&self) -> Result<Vec<Value>> {
        self.db
            .json(
                "select c.id, p.name, c.tool, c.input, c.failed, c.created_at
       from tool_calls c join principals p on p.id = c.principal_id order by c.id desc limit 100",
                &[],
            )
            .await
    }
}

enum About {
    Document(i32),
    Folder(String),
}

/// What someone gets once the first proof is right: a session, or with a second factor a ticket
/// for the code. The ticket lasts five minutes, the database keeps its fingerprint, and it is
/// in a table that no other question reads, so it opens nothing but the step of the code.
async fn enter(db: &impl Queries, id: i32, forgets_password: bool) -> Result<Entry> {
    let factor = db.first("select 1 from second_factors where principal_id = $1 and confirmed_at is not null", &[&id]).await?;
    if factor.is_none() {
        return Ok(Entry::Session(session(db, id).await?));
    }
    let ticket = random_token("lwt_")?;
    db.execute("delete from tickets where expires_at < now()", &[]).await?;
    db.execute(
        "insert into tickets (token_hash, principal_id, expires_at, forgets_password) values ($1, $2, now() + interval '5 minutes', $3)",
        &[&hash(&ticket), &id, &forgets_password],
    )
    .await?;
    Ok(Entry::Ticket(ticket))
}

/// End every session of someone, and every sign-in of theirs that waits for a code.
async fn sign_out(db: &impl Queries, id: i32) -> Result<()> {
    db.execute("delete from sessions where principal_id = $1", &[&id]).await?;
    db.execute("delete from tickets where principal_id = $1", &[&id]).await?;
    Ok(())
}

/// What the address for a forgotten password does: no password, no other session, no other
/// such address. `keep` is the session that goes on.
async fn forget_password(db: &impl Queries, id: i32, keep: &str) -> Result<()> {
    db.execute("update principals set password_hash = null where id = $1", &[&id]).await?;
    db.execute("delete from sessions where principal_id = $1 and token_hash <> $2", &[&id, &hash(keep)]).await?;
    db.execute("delete from tickets where principal_id = $1", &[&id]).await?;
    db.execute("delete from resets where principal_id = $1", &[&id]).await?;
    Ok(())
}

async fn drop_second_factor(db: &impl Queries, id: i32) -> Result<()> {
    db.execute("delete from recovery_codes where principal_id = $1", &[&id]).await?;
    db.execute("delete from second_factors where principal_id = $1", &[&id]).await?;
    db.execute("delete from tickets where principal_id = $1", &[&id]).await?;
    Ok(())
}

/// Only the fingerprints of the recovery codes are kept. The ones of before are gone.
async fn keep_recovery_codes(db: &impl Queries, id: i32, codes: &[String]) -> Result<()> {
    db.execute("delete from recovery_codes where principal_id = $1", &[&id]).await?;
    let hashes: Vec<String> = codes.iter().map(|code| hash(&code.replace('-', ""))).collect();
    db.execute("insert into recovery_codes (code_hash, principal_id) select unnest($2::text[]), $1", &[&id, &hashes]).await?;
    Ok(())
}

async fn session(db: &impl Queries, id: i32) -> Result<String> {
    let token = new_token()?;
    db.execute("delete from sessions where expires_at < now()", &[]).await?;
    db.execute(
        "insert into sessions (principal_id, token_hash, expires_at) values ($1, $2, now() + interval '30 days')",
        &[&id, &hash(&token)],
    )
    .await?;
    Ok(token)
}

/// An email as the wiki keeps it: trimmed, in small letters. Nothing for the empty text.
fn checked_email(input: &str) -> Result<Option<String>> {
    let address = trim(input).to_lowercase();
    if address.is_empty() {
        return Ok(None);
    }
    let mut parts = address.split('@');
    let two =
        matches!((parts.next(), parts.next(), parts.next()), (Some(name), Some(place), None) if !name.is_empty() && !place.is_empty());
    if len16(&address) > 254 || !two || address.chars().any(lonely_wiki_core::js::is_space) {
        return Err(Error::wiki(400, format!("`{input}` is not an email.")));
    }
    Ok(Some(address))
}

/// A folder as the wiki keeps it: checked as a path, with one `/` at its end.
fn folder(input: &str) -> Result<String> {
    let checked = check_path(&format!("{}/x.md", trim(input).trim_end_matches('/')));
    match checked {
        Ok(path) if !trim(input).is_empty() => Ok(path[..path.len() - "x.md".len()].to_owned()),
        _ => Err(Error::wiki(400, format!("`{input}` is not a folder of the wiki."))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_fingerprint_of_a_token_as_the_node_server_does() {
        // `createHash("sha256").update("lw_example").digest("hex")` of Node.
        assert_eq!(hash("lw_example"), "fc7b2ce547768678f5115e675364927f2bf26201ef34018fae40ee6a24a9f7a4");
        assert_eq!(hash(""), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
        assert_eq!(hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }

    #[test]
    fn checks_an_email_and_a_folder() {
        assert_eq!(checked_email("  Bia@X.test ").unwrap().as_deref(), Some("bia@x.test"));
        assert_eq!(checked_email("   ").unwrap(), None);
        for wrong in ["bia", "bia@", "@x.test", "bia@x@test", "bia reis@x.test"] {
            let refused = checked_email(wrong).unwrap_err();
            assert_eq!((refused.status(), refused.to_string()), (400, format!("`{wrong}` is not an email.")));
        }
        assert_eq!(folder(" Drafts// ").unwrap(), "Drafts/");
        assert_eq!(folder("a/b").unwrap(), "a/b/");
        assert_eq!(folder("  ").unwrap_err().to_string(), "`  ` is not a folder of the wiki.");
        assert!(folder("../x").is_err());
    }

    #[test]
    fn orders_the_roles() {
        let reader = Principal::visitor();
        assert!(at_least(&reader, Role::Reader) && !at_least(&reader, Role::Proposer));
        assert_eq!(require_role(&reader, Role::Owner).unwrap_err().to_string(), "This needs the role owner; Visitor has the role reader.");
        assert_eq!("editor".parse::<Role>().unwrap(), Role::Editor);
        assert_eq!(
            serde_json::to_string(&reader).unwrap(),
            r#"{"id":0,"name":"Visitor","kind":"person","role":"reader","publish_under":[],"protected":[]}"#
        );
    }
}
