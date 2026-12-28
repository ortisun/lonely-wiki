//! What the installation says, read from the environment once. The variables are the ones
//! that the Node server read, with the same meaning, so an installation of that time keeps its
//! `.env`. The one difference is `DATABASE_URL`, which this server always needs: it keeps no
//! database inside itself.

use std::path::PathBuf;
use std::time::Duration;

use crate::principals::Role;

/// An identity provider for people to sign in with.
#[derive(Clone, PartialEq, Eq)]
pub struct Oidc {
    /// `OIDC_ISSUER`.
    pub issuer: String,
    /// `OIDC_CLIENT_ID`.
    pub client_id: String,
    /// `OIDC_CLIENT_SECRET`.
    pub client_secret: Option<String>,
    /// `OIDC_ROLE`: the role of someone that the provider names and the owner did not, when it
    /// is `reader`, `proposer` or `editor`.
    pub role: Option<Role>,
    /// `OIDC_TRUST_EMAIL=1`.
    pub trust_email: bool,
    /// The address of the wiki, where the provider sends the person back.
    pub wiki: String,
}

/// The model for the search by meaning.
#[derive(Clone, PartialEq, Eq)]
pub struct Embeddings {
    /// `EMBEDDINGS_URL`.
    pub url: String,
    /// `EMBEDDINGS_MODEL`.
    pub model: String,
    /// `EMBEDDINGS_KEY`.
    pub key: Option<String>,
}

/// The server that sends the email of the wiki.
#[derive(Clone, PartialEq, Eq)]
pub struct Mail {
    /// `SMTP_URL`, such as `smtps://user:password@mail.example.com`.
    pub url: String,
    /// `MAIL_FROM`: who the messages come from.
    pub from: String,
    /// `MAIL_WAIT_MINUTES`, in milliseconds: a notice waits for others, so that ten saves are
    /// one message. Five minutes when it is not set.
    pub wait: u64,
}

/// A bucket for the bytes of images and files, of S3 or of a service that speaks its language.
#[derive(Clone, PartialEq, Eq)]
pub struct Files {
    /// `FILES_URL`: the address that reaches the bucket.
    pub url: String,
    /// `FILES_REGION`, or `auto`.
    pub region: String,
    /// `FILES_KEY_ID`.
    pub key_id: String,
    /// `FILES_SECRET`.
    pub secret: String,
}

/// Installation switches for public reading, external agents and the in-browser assistant.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features {
    /// Default for public reading until the owner chooses a setting.
    pub anonymous: Option<bool>,
    /// Serve the authenticated MCP transport.
    pub mcp: bool,
    /// Allow authors to use the assistant and its conversation history.
    pub chat: bool,
}

fn feature(name: &str, value: Option<String>) -> Option<bool> {
    match value?.trim().to_ascii_lowercase().as_str() {
        "" => None,
        "1" | "on" | "true" => Some(true),
        "0" | "off" | "false" => Some(false),
        _ => {
            eprintln!("Invalid {name}. Expected 1 or 0. Disabling this feature.");
            Some(false)
        }
    }
}

/// Everything the installation says.
#[derive(Clone, PartialEq, Eq)]
pub struct Config {
    /// Which optional interfaces this server exposes.
    pub features: Features,
    /// Models explicitly enabled for the assistant. Their keys stay on this server.
    pub assistant: Vec<crate::assistant::Provider>,
    pub(crate) ai: crate::assistant::admin::Installation,
    /// `PORT`, or 4780.
    pub port: u16,
    /// `HOST`, or `127.0.0.1`: only this machine, unless the installation says otherwise.
    pub host: String,
    /// `WIKI_URL` without a `/` at its end, or `http://<host>:<port>`: the address of the wiki
    /// as a browser opens it.
    pub address: String,
    /// The identity and authorization profiles.
    pub iam: crate::iam::Iam,
    /// The configured identity provider.
    pub oidc: Option<Oidc>,
    /// `DATABASE_URL`. The server does not start without it.
    pub database_url: Option<String>,
    /// `STATEMENT_TIMEOUT_SECONDS`: how long PostgreSQL runs one statement of the server
    /// before it cuts it. 30 seconds when it is not set or is not a number, and no limit with
    /// `0`. PostgreSQL counts it in milliseconds: at least one, and at most 2,147,483,647.
    pub statement_timeout: Option<Duration>,
    /// `WIKI_DATA`, or `data` in the folder that the server is started in.
    pub data: PathBuf,
    /// `LONELY_CHART_BIN`, or a command line of chart++ put beside the data, or the one
    /// built in a sibling checkout.
    pub lonely_chart: Option<PathBuf>,
    /// `SOURCES=crossref`: whether a person who writes may ask Crossref for papers to cite.
    pub sources: bool,
    /// `WIKI_MIRROR`: a folder of its own, where each change becomes a commit of git.
    pub mirror: Option<PathBuf>,
    /// `WIKI_MIRROR_PUSH=1`: whether each commit also goes to the remote `origin` of that folder.
    pub mirror_push: bool,
    /// The model for the search by meaning, when `EMBEDDINGS_URL` and `EMBEDDINGS_MODEL` are set.
    pub embeddings: Option<Embeddings>,
    /// `DRAWIO_URL`: the address of the draw.io that this installation runs.
    pub drawio: Option<String>,
    /// The sender of email, when `SMTP_URL` and `MAIL_FROM` are both set.
    pub mail: Option<Mail>,
    /// The bucket, when `FILES_URL`, `FILES_KEY_ID` and `FILES_SECRET` are all set.
    pub files: Option<Files>,
    /// `POPULAR_HIGHLIGHTS`: how many people make a passage one that everyone sees underlined.
    /// Never fewer than two, and three when it is not set.
    pub popular: u32,
    /// The built screens: `WIKI_WEB`, or `apps/web/dist` in the folder that the server is
    /// started in.
    pub web: PathBuf,
    /// `WIKI_OWNER`: the name of the owner that the first run makes, or `owner`.
    pub owner: String,
}

/// What stands for a secret wherever the configuration is written out, so that a log or the
/// message of an error never holds a password.
const HIDDEN: &str = "<hidden>";

/// A secret that may be absent, as it is written out: that it is there, never what it is.
fn hidden(secret: Option<&String>) -> Option<&'static str> {
    secret.map(|_| HIDDEN)
}

impl std::fmt::Debug for Oidc {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Oidc")
            .field("issuer", &self.issuer)
            .field("client_id", &self.client_id)
            .field("client_secret", &hidden(self.client_secret.as_ref()))
            .field("role", &self.role)
            .field("trust_email", &self.trust_email)
            .field("wiki", &self.wiki)
            .finish()
    }
}

impl std::fmt::Debug for Embeddings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Embeddings")
            .field("url", &self.url)
            .field("model", &self.model)
            .field("key", &hidden(self.key.as_ref()))
            .finish()
    }
}

impl std::fmt::Debug for Mail {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The address of the server of email holds its password.
        formatter.debug_struct("Mail").field("url", &HIDDEN).field("from", &self.from).field("wait", &self.wait).finish()
    }
}

impl std::fmt::Debug for Files {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Files")
            .field("url", &self.url)
            .field("region", &self.region)
            .field("key_id", &self.key_id)
            .field("secret", &HIDDEN)
            .finish()
    }
}

impl std::fmt::Debug for Config {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Config")
            .field("port", &self.port)
            .field("host", &self.host)
            .field("address", &self.address)
            .field("iam", &self.iam)
            .field("oidc", &self.oidc)
            // The address of the database holds its password.
            .field("database_url", &hidden(self.database_url.as_ref()))
            .field("statement_timeout", &self.statement_timeout)
            .field("data", &self.data)
            .field("lonely_chart", &self.lonely_chart)
            .field("sources", &self.sources)
            .field("mirror", &self.mirror)
            .field("mirror_push", &self.mirror_push)
            .field("embeddings", &self.embeddings)
            .field("drawio", &self.drawio)
            .field("mail", &self.mail)
            .field("files", &self.files)
            .field("popular", &self.popular)
            .field("web", &self.web)
            .field("owner", &self.owner)
            .finish()
    }
}

/// The folder that the server is started in, which is the root of the repository when it is
/// started with `pnpm`. A program that was compiled has no file of its source beside it, and
/// the folder where it was built means nothing on the machine that runs it.
fn root() -> PathBuf {
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

/// `Number(text)` of JavaScript for what an installation writes: a number, or nothing.
fn number(text: &str) -> Option<f64> {
    let text = text.trim();
    if text.is_empty() { Some(0.0) } else { text.parse::<f64>().ok().filter(|value| !value.is_nan()) }
}

/// The limit of time of a statement when the installation names none.
const STATEMENT_TIMEOUT: Duration = Duration::from_secs(30);

/// The longest limit that PostgreSQL takes, in milliseconds: it keeps the limit in a number
/// of 32 bits.
const MOST_STATEMENT_MILLIS: f64 = 2_147_483_647.0;

/// `STATEMENT_TIMEOUT_SECONDS` as a limit of time: 30 seconds when it is not set, is empty
/// or is not a number of seconds, no limit when it is 0, and otherwise that many seconds,
/// which may have a fraction, as whole milliseconds from 1 to the most that PostgreSQL takes.
fn statement_timeout(written: Option<String>) -> Option<Duration> {
    let seconds = written.and_then(|written| written.trim().parse::<f64>().ok()).filter(|seconds| seconds.is_finite() && *seconds >= 0.0);
    let Some(seconds) = seconds else { return Some(STATEMENT_TIMEOUT) };
    if seconds == 0.0 {
        return None;
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let millis = (seconds * 1000.0).ceil().clamp(1.0, MOST_STATEMENT_MILLIS) as u64;
    Some(Duration::from_millis(millis))
}

impl Config {
    /// Reads the environment of the process.
    #[must_use]
    pub fn from_env() -> Self {
        Self::read(|name| std::env::var(name).ok())
    }

    /// Reads what `get` answers for each variable. A test gives its own.
    ///
    /// ```
    /// use wiki_pp_server::config::Config;
    /// let config = Config::read(|name| (name == "WIKI_URL").then(|| "https://wiki.example.com/".to_owned()));
    /// assert_eq!(config.address, "https://wiki.example.com");
    /// assert_eq!((config.port, config.host.as_str(), config.popular), (4780, "127.0.0.1", 3));
    /// assert_eq!(config.statement_timeout, Some(std::time::Duration::from_secs(30)));
    /// ```
    #[must_use]
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Self {
        // An empty variable is not set.
        let set = |name: &str| get(name).filter(|value| !value.is_empty());
        let chat = feature("WIKI_CHAT_ENABLED", set("WIKI_CHAT_ENABLED"));
        let assistant = if chat == Some(false) { Vec::new() } else { crate::assistant::providers(set) };
        let features = Features {
            anonymous: feature("WIKI_ANONYMOUS_ENABLED", set("WIKI_ANONYMOUS_ENABLED")),
            mcp: feature("WIKI_MCP_ENABLED", set("WIKI_MCP_ENABLED")).unwrap_or(true),
            chat: chat.unwrap_or(!assistant.is_empty()),
        };
        let root = root();
        let data = get("WIKI_DATA").map_or_else(|| root.join("data"), PathBuf::from);
        let found = [
            data.join("bin/chart-pp"),
            root.join("../chart-pp/target/release/chart-pp"),
            // Keep existing installations working until their compiler is upgraded.
            data.join("bin/lonely-chart"),
            root.join("../lonely-chart/target/release/lonely-chart"),
        ]
        .into_iter()
        .find(|file| file.exists());
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let port = get("PORT").map_or(4780, |port| number(&port).map_or(0, |port| port as u16));
        let host = get("HOST").unwrap_or_else(|| "127.0.0.1".to_owned());
        let address = set("WIKI_URL").unwrap_or_else(|| format!("http://{host}:{port}")).trim_end_matches('/').to_owned();
        let (iam, oidc) = crate::iam::Iam::read(&set, &address);
        let embeddings = match (set("EMBEDDINGS_URL"), set("EMBEDDINGS_MODEL")) {
            (Some(url), Some(model)) => Some(Embeddings { url, model, key: get("EMBEDDINGS_KEY") }),
            _ => None,
        };
        let mail = match (set("SMTP_URL"), set("MAIL_FROM")) {
            (Some(url), Some(from)) => {
                let minutes = get("MAIL_WAIT_MINUTES").map_or(Some(5.0), |minutes| number(&minutes)).unwrap_or(0.0).max(0.0);
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let wait = (minutes * 60_000.0) as u64;
                Some(Mail { url, from, wait })
            }
            _ => None,
        };
        let files = match (set("FILES_URL"), set("FILES_KEY_ID"), set("FILES_SECRET")) {
            (Some(url), Some(key_id), Some(secret)) => {
                Some(Files { url, region: set("FILES_REGION").unwrap_or_else(|| "auto".to_owned()), key_id, secret })
            }
            _ => None,
        };
        let popular = get("POPULAR_HIGHLIGHTS").and_then(|popular| number(&popular)).map_or(0.0, f64::floor);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let popular = if popular == 0.0 { 3 } else { popular.max(2.0).min(f64::from(u32::MAX)) as u32 };
        Self {
            port,
            host,
            address,
            iam,
            oidc,
            database_url: get("DATABASE_URL"),
            statement_timeout: statement_timeout(get("STATEMENT_TIMEOUT_SECONDS")),
            lonely_chart: get("LONELY_CHART_BIN").map(PathBuf::from).or(found),
            features,
            ai: crate::assistant::admin::Installation::read(set),
            assistant,
            sources: get("SOURCES").as_deref() == Some("crossref"),
            mirror: get("WIKI_MIRROR").map(PathBuf::from),
            mirror_push: get("WIKI_MIRROR_PUSH").as_deref() == Some("1"),
            embeddings,
            drawio: get("DRAWIO_URL"),
            mail,
            files,
            popular,
            web: get("WIKI_WEB").map_or_else(|| root.join("apps/web/dist"), PathBuf::from),
            owner: get("WIKI_OWNER").unwrap_or_else(|| "owner".to_owned()),
            data,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(pairs: &[(&str, &str)]) -> Config {
        Config::read(|name| pairs.iter().find(|(one, _)| *one == name).map(|(_, value)| (*value).to_owned()))
    }

    #[test]
    fn reads_the_defaults_of_the_node_server() {
        let config = config(&[]);
        assert_eq!((config.port, config.host.as_str(), config.address.as_str()), (4780, "127.0.0.1", "http://127.0.0.1:4780"));
        assert_eq!((config.oidc, config.mail, config.files, config.embeddings), (None, None, None, None));
        assert_eq!((config.sources, config.mirror_push, config.popular, config.owner.as_str()), (false, false, 3, "owner"));
        assert!(config.web.ends_with("apps/web/dist"));
        assert!(config.data.ends_with("data"));
    }

    #[test]
    fn reads_the_limit_of_time_of_a_statement_in_seconds() {
        use std::time::Duration;
        // 30 seconds when the installation says nothing, or says what is no number.
        for written in [None, Some(""), Some("soon"), Some("-1"), Some("NaN"), Some("inf")] {
            let pairs: Vec<(&str, &str)> = written.map(|value| ("STATEMENT_TIMEOUT_SECONDS", value)).into_iter().collect();
            assert_eq!(config(&pairs).statement_timeout, Some(Duration::from_secs(30)), "{written:?}");
        }
        // 0 is no limit.
        assert_eq!(config(&[("STATEMENT_TIMEOUT_SECONDS", "0")]).statement_timeout, None);
        assert_eq!(config(&[("STATEMENT_TIMEOUT_SECONDS", " 120 ")]).statement_timeout, Some(Duration::from_secs(120)));
        assert_eq!(config(&[("STATEMENT_TIMEOUT_SECONDS", "0.25")]).statement_timeout, Some(Duration::from_millis(250)));
        // Less than a millisecond is a millisecond, and not no limit.
        assert_eq!(config(&[("STATEMENT_TIMEOUT_SECONDS", "0.0001")]).statement_timeout, Some(Duration::from_millis(1)));
        // PostgreSQL counts the limit in milliseconds, in a number of 32 bits.
        assert_eq!(config(&[("STATEMENT_TIMEOUT_SECONDS", "1e12")]).statement_timeout, Some(Duration::from_millis(2_147_483_647)));
    }

    #[test]
    fn writes_no_secret_when_it_is_written_out() {
        let all = config(&[
            ("DATABASE_URL", "postgres://wiki:database-password@db/wiki"),
            ("OIDC_ISSUER", "https://id.test"),
            ("OIDC_CLIENT_ID", "wiki"),
            ("OIDC_CLIENT_SECRET", "provider-secret"),
            ("SMTP_URL", "smtps://user:mail-password@mail.test"),
            ("MAIL_FROM", "wiki@x.test"),
            ("FILES_URL", "https://s3.test"),
            ("FILES_KEY_ID", "k"),
            ("FILES_SECRET", "bucket-secret"),
            ("EMBEDDINGS_URL", "https://e.test"),
            ("EMBEDDINGS_MODEL", "m"),
            ("EMBEDDINGS_KEY", "model-key"),
        ]);
        assert!(all.oidc.is_some() && all.mail.is_some() && all.files.is_some() && all.embeddings.is_some());
        let written = format!("{all:?} {all:#?} {:?} {:?} {:?} {:?}", all.oidc, all.mail, all.files, all.embeddings);
        for secret in ["database-password", "provider-secret", "mail-password", "bucket-secret", "model-key"] {
            assert!(!written.contains(secret), "{secret} is written out");
        }
        // What is not a secret is still there to read.
        assert!(written.contains("https://id.test") && written.contains("wiki@x.test") && written.contains(HIDDEN));
    }

    #[test]
    fn reads_each_service_only_when_all_its_variables_are_set() {
        let one = config(&[
            ("OIDC_ISSUER", "https://id.test"),
            ("SMTP_URL", "smtp://x"),
            ("FILES_URL", "https://s3.test"),
            ("EMBEDDINGS_URL", "https://e.test"),
        ]);
        assert_eq!((one.oidc, one.mail, one.files, one.embeddings), (None, None, None, None));
        let all = config(&[
            ("PORT", "4790"),
            ("HOST", "0.0.0.0"),
            ("OIDC_ISSUER", "https://id.test"),
            ("OIDC_CLIENT_ID", "wiki"),
            ("OIDC_ROLE", "owner"),
            ("OIDC_TRUST_EMAIL", "1"),
            ("SMTP_URL", "smtp://x"),
            ("MAIL_FROM", "wiki@x.test"),
            ("MAIL_WAIT_MINUTES", "0.5"),
            ("FILES_URL", "https://s3.test"),
            ("FILES_KEY_ID", "k"),
            ("FILES_SECRET", "s"),
            ("POPULAR_HIGHLIGHTS", "1"),
            ("SOURCES", "crossref"),
        ]);
        assert_eq!(all.address, "http://0.0.0.0:4790");
        let oidc = all.oidc.expect("the provider is read");
        assert_eq!((oidc.role, oidc.trust_email, oidc.wiki.as_str()), (None, true, "http://0.0.0.0:4790"));
        assert_eq!(all.mail.expect("the mail is read").wait, 30_000);
        assert_eq!(all.files.expect("the bucket is read").region, "auto");
        assert_eq!((all.popular, all.sources), (2, true));
        assert_eq!(
            config(&[("OIDC_ISSUER", "i"), ("OIDC_CLIENT_ID", "c"), ("OIDC_ROLE", "editor")]).oidc.and_then(|oidc| oidc.role),
            Some(Role::Editor)
        );
        assert_eq!(config(&[("POPULAR_HIGHLIGHTS", "5.9")]).popular, 5);
        assert_eq!(config(&[("POPULAR_HIGHLIGHTS", "many")]).popular, 3);
    }
}
