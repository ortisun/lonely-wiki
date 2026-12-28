//! Sign-in with an identity provider, by `OpenID` Connect: the authorization code flow with PKCE.
//! The provider says who someone is. The wiki says what they may do, in Access, as before.
//!
//! The addresses that this module owns, both open without a sign-in:
//!
//! | Address | What |
//! |---|---|
//! | `GET /api/oidc/start` | Sends the browser to the provider, with a cookie that holds what the wiki made for this sign-in. |
//! | `GET /api/oidc/callback` | Takes the person back from the provider: a session and `/`, or the reason and `/sign-in`. |
//!
//! # The token of the provider
//!
//! The Node server gave the token to `jwtVerify` of the package `jose`, with the keys that the
//! provider publishes. Here the same rules are written out, in [`verified`], and the signature
//! is checked by `aws-lc-rs`, which the connections of the wiki already use:
//!
//! *   **Algorithms.** `RS256`, `RS384`, `RS512`, `PS256`, `PS384`, `PS512` with a key of RSA of
//!     2048 bits or more, `ES256`, `ES384`, `ES512` with a key of their curve, `EdDSA` and
//!     `Ed25519` with a key of Ed25519, and `ML-DSA-44`, `ML-DSA-65`, `ML-DSA-87`. Never `none`,
//!     and never an HMAC, which a set of public keys cannot verify.
//! *   **The key.** The one key of the set that fits the token: its type and its curve are
//!     those of the algorithm, its `kid` is the one of the token when the token names one, its
//!     `alg` is absent or the one of the token, its `use` is absent or `sig`, and its `key_ops`
//!     are absent or `verify`. No key, or more than one, refuses the token.
//! *   **The claims.** `iss` is the issuer of the provider, letter for letter. `aud` is the
//!     client of the wiki, or a list that has it. `sub`, `exp` and `iat` are there, `exp` and
//!     `iat` are numbers, and so is `nbf` when it is there. The token has not ended, and has
//!     started, with thirty seconds of tolerance for a clock that is not exact.
//! *   **The set of keys.** Asked at `jwks_uri` when a token first needs it, kept ten minutes,
//!     and asked again, at most once every thirty seconds, when no key fits a token: a
//!     provider that changes its keys is followed without a restart. A text that is not a
//!     token asks the provider nothing.
//!
//! `crates/server/tests/oidc.rs` gives [`verified`] 164 tokens that `jose` judged, and expects
//! the same answer for each. Where `jose` refuses, the reason here has its words, except that
//! no part of the token is written in it.
//!
//! # What the wiki asks the provider
//!
//! Its description at `<issuer>/.well-known/openid-configuration` (15 seconds, kept once it is
//! read), its keys (5 seconds, no answer that sends elsewhere), and the token for a code (15
//! seconds, no answer that sends elsewhere). At most [`MOST_ANSWER`] bytes of each answer are
//! read, where the Node server read without a limit.
//!
//! The secret of the client goes to the provider and nowhere else: no error and no line of the
//! log has it, nor the code, the token, or what the cookie of a sign-in holds.
//!
//! Its tests: `crates/server/tests/oidc.rs`.

mod grants;
pub(crate) use grants::bearer;
use std::sync::{Arc, Mutex, PoisonError};

use aws_lc_rs::signature::{self, RsaParameters, RsaPublicKeyComponents, UnparsedPublicKey, VerificationAlgorithm};
use axum::Router;
use axum::extract::{RawQuery, State};
use axum::http::header::LOCATION;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse as _, Response};
use axum::routing::get;
use base64::Engine as _;
use base64::alphabet::URL_SAFE;
use base64::engine::DecodePaddingMode;
use base64::engine::general_purpose::{GeneralPurpose, GeneralPurposeConfig, STANDARD, URL_SAFE_NO_PAD};
use lonely_wiki_core::js::{encode_uri_component, start16, trim};
use serde_json::{Map, Value};
use sha2::{Digest as _, Sha256};
use url::Url;

use crate::auth::{add_cookie, cookie, delete_cookie, over_https, session_cookie, set_cookie};
use crate::config;
use crate::errors::{Error, Result};
use crate::fetch::{self, Keep, Redirect, Request, Sender};
use crate::passwords::{Clock, clock};
use crate::principals::{Identity, Principals};
use crate::state::{AppState, Part};

/// The cookie that holds what the wiki made for a sign-in, until the person comes back.
const COMING_BACK: &str = "lonely_wiki_sign_in";
/// The cookie that tells the sign-in page why the provider did not sign someone in.
const REFUSED: &str = "lonely_wiki_refused";
/// The most that is read of an answer of the provider. Its description, its keys and a token
/// are some thousands of bytes each.
pub const MOST_ANSWER: usize = 1024 * 1024;
/// How far the clock of the provider may be from the one of the wiki, in seconds.
const TOLERANCE: f64 = 30.0;
/// How long the keys of the provider are kept, in milliseconds: `cacheMaxAge` of `jose`.
const KEYS_KEPT: i64 = 600_000;
/// How long the wiki waits before it asks for the keys again because no key fits a token:
/// `cooldownDuration` of `jose`.
const KEYS_COOL: i64 = 30_000;

/// What the provider says of itself, and its keys.
struct Provider {
    /// The issuer as the provider writes it, which is what its tokens say.
    issuer: String,
    authorization_endpoint: Option<String>,
    token_endpoint: Option<String>,
    methods: Option<Value>,
    /// The address of the keys.
    keys: String,
    /// The keys as they were last read, and when, in milliseconds.
    read: tokio::sync::Mutex<Option<(Value, i64)>>,
}

/// The sign-in with the identity provider of an installation.
pub struct Oidc {
    hodor: bool,
    domain_hint: Option<String>,
    required: Option<(String, String)>,
    options: config::Oidc,
    send: Sender,
    now: Clock,
    found: Mutex<Option<Arc<Provider>>>,
}

impl std::fmt::Debug for Oidc {
    /// Without the secret of the client.
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Oidc")
            .field("issuer", &self.options.issuer)
            .field("client_id", &self.options.client_id)
            .finish_non_exhaustive()
    }
}

/// Why a token is not believed.
enum Refusal {
    /// No key of the set fits the token: the set may be an old one.
    NoKey,
    /// Anything else, in the words of `jose` where it has words for it.
    Other(String),
}

impl Refusal {
    fn reason(self) -> String {
        match self {
            Self::NoKey => "no applicable key found in the JSON Web Key Set".to_owned(),
            Self::Other(reason) => reason,
        }
    }
}

fn refused<T>(reason: &str) -> std::result::Result<T, Refusal> {
    Err(Refusal::Other(reason.to_owned()))
}

/// 43 letters made by chance: `randomBytes(32).toString("base64url")`.
fn random() -> Result<String> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes).map_err(Error::internal)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}

/// The bytes of a part of a token, as `Uint8Array.fromBase64(part, { alphabet: "base64url" })`
/// reads it, which is what `jose` calls: spaces and line breaks are passed over, and the
/// padding may be there or not.
fn part(text: &str) -> Option<Vec<u8>> {
    const LOOSE: GeneralPurpose = GeneralPurpose::new(
        &URL_SAFE,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent).with_decode_allow_trailing_bits(true),
    );
    let written: String = text.chars().filter(|one| !matches!(one, '\t' | '\n' | '\x0c' | '\r' | ' ')).collect();
    LOOSE.decode(written).ok()
}

/// An object of JSON in some bytes, read as `JSON.parse(strictDecoder.decode(bytes))`: the
/// bytes are UTF-8, a byte order mark is passed over, and the value is an object.
fn object(bytes: &[u8]) -> Option<Map<String, Value>> {
    let text = std::str::from_utf8(bytes).ok()?;
    match serde_json::from_str(text.strip_prefix('\u{feff}').unwrap_or(text)).ok()? {
        Value::Object(object) => Some(object),
        _ => None,
    }
}

/// What verifies a signature of an algorithm, and the keys that it takes.
enum Algorithm {
    Rsa(&'static RsaParameters),
    Ecdsa(&'static dyn VerificationAlgorithm, &'static str, usize),
    Ed25519,
    MlDsa(&'static dyn VerificationAlgorithm),
}

impl Algorithm {
    /// The algorithms that `jose` verifies with a set of public keys.
    fn of(alg: &str) -> Option<Self> {
        Some(match alg {
            "RS256" => Self::Rsa(&signature::RSA_PKCS1_2048_8192_SHA256),
            "RS384" => Self::Rsa(&signature::RSA_PKCS1_2048_8192_SHA384),
            "RS512" => Self::Rsa(&signature::RSA_PKCS1_2048_8192_SHA512),
            "PS256" => Self::Rsa(&signature::RSA_PSS_2048_8192_SHA256),
            "PS384" => Self::Rsa(&signature::RSA_PSS_2048_8192_SHA384),
            "PS512" => Self::Rsa(&signature::RSA_PSS_2048_8192_SHA512),
            "ES256" => Self::Ecdsa(&signature::ECDSA_P256_SHA256_FIXED, "P-256", 32),
            "ES384" => Self::Ecdsa(&signature::ECDSA_P384_SHA384_FIXED, "P-384", 48),
            "ES512" => Self::Ecdsa(&signature::ECDSA_P521_SHA512_FIXED, "P-521", 66),
            "EdDSA" | "Ed25519" => Self::Ed25519,
            "ML-DSA-44" => Self::MlDsa(&signature::ML_DSA_44),
            "ML-DSA-65" => Self::MlDsa(&signature::ML_DSA_65),
            "ML-DSA-87" => Self::MlDsa(&signature::ML_DSA_87),
            _ => return None,
        })
    }

    fn kty(&self) -> &'static str {
        match self {
            Self::Rsa(_) => "RSA",
            Self::Ecdsa(..) => "EC",
            Self::Ed25519 => "OKP",
            Self::MlDsa(_) => "AKP",
        }
    }

    fn crv(&self) -> Option<&'static str> {
        match self {
            Self::Ecdsa(_, crv, _) => Some(crv),
            Self::Ed25519 => Some("Ed25519"),
            Self::Rsa(_) | Self::MlDsa(_) => None,
        }
    }

    /// Whether a key of the set may verify a token of this algorithm: `isUsableJWK` of `jose`.
    fn takes(&self, jwk: &Map<String, Value>, alg: &str, kid: Option<&Value>) -> bool {
        let text = |name: &str| jwk.get(name).and_then(Value::as_str);
        let operations = |operations: &Value| {
            operations.as_array().is_some_and(|all| {
                all.iter().enumerate().all(|(at, one)| one.is_string() && all.iter().position(|other| other == one) == Some(at))
                    && all.iter().any(|one| one == "verify")
            })
        };
        jwk.get("ext").is_none_or(Value::is_boolean)
            && jwk.get("key_ops").is_none_or(operations)
            && text("kty") == Some(self.kty())
            && kid.is_none_or(|kid| kid.is_string() && jwk.get("kid") == Some(kid))
            && jwk.get("alg").map_or(self.kty() != "AKP", |named| named == alg)
            && jwk.get("use").is_none_or(|named| named == "sig")
            && self.crv().is_none_or(|crv| text("crv") == Some(crv))
    }

    /// Whether a signature is the one of a key for some bytes. A key that is not whole, or not
    /// of this algorithm, verifies nothing.
    fn verifies(&self, jwk: &Map<String, Value>, message: &[u8], signature: &[u8]) -> std::result::Result<(), Refusal> {
        // A number of a key, as Node reads it: base64 in either alphabet, and no zero before it.
        let number = |name: &str| -> std::result::Result<Vec<u8>, Refusal> {
            let Some(Value::String(written)) = jwk.get(name) else { return refused("Invalid keyData") };
            let bytes = fetch::base64(written);
            Ok(bytes[bytes.iter().take_while(|byte| **byte == 0).count()..].to_vec())
        };
        // A set of keys holds public keys, and a key that says it also signs is not taken.
        if jwk.contains_key("d") || jwk.contains_key("priv") {
            return refused("JSON Web Key Set members must be public keys");
        }
        if jwk.get("key_ops").and_then(Value::as_array).is_some_and(|all| all.iter().any(|one| one != "verify")) {
            return refused("Unsupported key usage for this key");
        }
        let verified = match self {
            Self::Rsa(parameters) => {
                let (n, e) = (number("n")?, number("e")?);
                let bits = n.len() * 8 - n.first().map_or(0, |first| first.leading_zeros() as usize);
                if bits < 2048 {
                    return refused("the key of RSA has less than 2048 bits");
                }
                RsaPublicKeyComponents { n, e }.verify(parameters, message, signature)
            }
            Self::Ecdsa(algorithm, _, size) => {
                let (x, y) = (number("x")?, number("y")?);
                if x.len() > *size || y.len() > *size {
                    return refused("Invalid keyData");
                }
                // The point as the two numbers, each as long as the curve.
                let mut point = vec![0_u8; 1 + 2 * size];
                point[0] = 4;
                point[1 + size - x.len()..=*size].copy_from_slice(&x);
                point[1 + 2 * size - y.len()..].copy_from_slice(&y);
                UnparsedPublicKey::new(*algorithm, point).verify(message, signature)
            }
            Self::Ed25519 => {
                let Some(Value::String(written)) = jwk.get("x") else { return refused("Invalid keyData") };
                UnparsedPublicKey::new(&signature::ED25519, fetch::base64(written)).verify(message, signature)
            }
            Self::MlDsa(algorithm) => {
                let Some(Value::String(written)) = jwk.get("pub") else { return refused("Invalid keyData") };
                UnparsedPublicKey::new(*algorithm, fetch::base64(written)).verify(message, signature)
            }
        };
        verified.map_err(|_| Refusal::Other("signature verification failed".to_owned()))
    }
}

/// The claims of a token of an identity provider, when the token is one that the provider
/// signed for this wiki and that holds now: what `jwtVerify` of `jose` 6 answers for
///
/// ```text
/// jwtVerify(token, createLocalJWKSet(keys), { issuer, audience, requiredClaims: ["sub", "exp", "iat"], clockTolerance: 30 })
/// ```
///
/// `keys` is the set of keys of the provider, as JSON, and `now` the moment in seconds since
/// 1970. The rules are in the documentation of [this module](self).
///
/// # Errors
/// Why the token is not believed, for the log, in the words of `jose` where it has words for
/// it. The text never has the token or a part of it.
///
/// ```
/// use lonely_wiki_server::oidc::verified;
/// let keys = serde_json::json!({ "keys": [] });
/// // A token that nobody signed is not believed, whatever it says.
/// let unsigned = "eyJhbGciOiJub25lIn0.eyJzdWIiOiIxIn0.";
/// assert_eq!(verified(unsigned, &keys, "https://id.test", "wiki", 0).unwrap_err(), "Unsupported \"alg\" value for a JSON Web Key Set");
/// ```
pub fn verified(token: &str, keys: &Value, issuer: &str, audience: &str, now: i64) -> std::result::Result<Map<String, Value>, String> {
    check(token, keys, issuer, audience, now).map_err(Refusal::reason)
}

/// What a token says of itself, read before any key is asked for.
struct Opened<'a> {
    protected: &'a str,
    payload: &'a str,
    mark: &'a str,
    header: Map<String, Value>,
    alg: String,
    /// The header says that the payload is not in base64url, which a token of a person never is.
    unencoded: bool,
}

/// The three parts of a token and its header. A text that is not a token is refused here, so
/// the provider is not asked for its keys because of it: the order of `jose`.
fn open(token: &str) -> std::result::Result<Opened<'_>, Refusal> {
    let parts: Vec<&str> = token.split('.').collect();
    let [protected, payload, mark] = parts[..] else { return refused("Invalid Compact JWS") };
    let Some(header) = part(protected).and_then(|bytes| object(&bytes)) else { return refused("JWS Protected Header is invalid") };
    // What the header says must be understood: only `b64`.
    let mut unencoded = false;
    if let Some(critical) = header.get("crit") {
        let names: Vec<&str> = critical.as_array().map(|names| names.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        if names.is_empty() || names.len() != critical.as_array().map_or(0, Vec::len) || names.iter().any(|name| name.is_empty()) {
            return refused("\"crit\" (Critical) Header Parameter MUST be an array of non-empty strings when present");
        }
        // jose names the parameter here. Its name is a part of the token, so the log does not get it.
        if names.iter().any(|name| *name != "b64") {
            return refused("Extension Header Parameter is not recognized");
        }
        match header.get("b64") {
            None => return refused("Extension Header Parameter \"b64\" is missing"),
            Some(Value::Bool(encoded)) => unencoded = !encoded,
            Some(_) => return refused("The \"b64\" (base64url-encode payload) Header Parameter must be a boolean"),
        }
    }
    let Some(alg) = header.get("alg").and_then(Value::as_str).filter(|alg| !alg.is_empty()).map(str::to_owned) else {
        return refused("JWS \"alg\" (Algorithm) Header Parameter missing or invalid");
    };
    Ok(Opened { protected, payload, mark, header, alg, unencoded })
}

fn check(token: &str, keys: &Value, issuer: &str, audience: &str, now: i64) -> std::result::Result<Map<String, Value>, Refusal> {
    judge(&open(token)?, keys, issuer, audience, now)
}

/// The claims of a token that was opened, when a key of the set signed it and it holds now.
fn judge(token: &Opened<'_>, keys: &Value, issuer: &str, audience: &str, now: i64) -> std::result::Result<Map<String, Value>, Refusal> {
    let Opened { protected, payload, mark, header, alg, unencoded } = token;

    // The one key of the set that fits.
    let all = keys.as_object().and_then(|set| set.get("keys")).and_then(Value::as_array);
    let Some(all) = all.filter(|all| all.iter().all(Value::is_object)) else { return refused("JSON Web Key Set malformed") };
    let Some(algorithm) = Algorithm::of(alg) else { return refused("Unsupported \"alg\" value for a JSON Web Key Set") };
    let mut fitting = all.iter().filter_map(Value::as_object).filter(|jwk| algorithm.takes(jwk, alg, header.get("kid")));
    let Some(jwk) = fitting.next() else { return Err(Refusal::NoKey) };
    if fitting.next().is_some() {
        return refused("multiple matching keys found in the JSON Web Key Set");
    }
    if *unencoded {
        return refused("JWTs MUST NOT use unencoded payload");
    }

    // What was signed is the two first parts as they are written.
    if !protected.is_ascii() || !payload.is_ascii() {
        return refused("The payload is not a valid base64url string");
    }
    let Some(mark) = part(mark) else { return refused("Failed to base64url decode the signature") };
    algorithm.verifies(jwk, format!("{protected}.{payload}").as_bytes(), &mark)?;
    let Some(payload) = part(payload) else { return refused("Failed to base64url decode the payload") };

    let Some(claims) = object(&payload) else { return refused("JWT Claims Set must be a top-level JSON object") };
    for claim in ["iss", "aud", "iat", "exp", "sub"] {
        if !claims.contains_key(claim) {
            return Err(Refusal::Other(format!("missing required \"{claim}\" claim")));
        }
    }
    if claims.get("iss").and_then(Value::as_str) != Some(issuer) {
        return refused("unexpected \"iss\" claim value");
    }
    let for_the_wiki = match claims.get("aud") {
        Some(Value::String(one)) => one == audience,
        Some(Value::Array(all)) => all.iter().any(|one| one == audience),
        _ => false,
    };
    if !for_the_wiki {
        return refused("unexpected \"aud\" claim value");
    }
    let moment = |claim: &str| -> std::result::Result<Option<f64>, Refusal> {
        match claims.get(claim) {
            None => Ok(None),
            Some(Value::Number(moment)) => Ok(moment.as_f64()),
            Some(_) => Err(Refusal::Other(format!("\"{claim}\" claim must be a number"))),
        }
    };
    #[allow(clippy::cast_precision_loss)]
    let now = now as f64;
    moment("iat")?;
    if moment("nbf")?.is_some_and(|start| start > now + TOLERANCE) {
        return refused("\"nbf\" claim timestamp check failed");
    }
    if moment("exp")?.is_some_and(|end| end <= now - TOLERANCE) {
        return refused("\"exp\" claim timestamp check failed");
    }
    Ok(claims)
}

/// A text of a claim, without the spaces around it, or nothing for what is not a text.
fn text(value: Option<&Value>) -> &str {
    value.and_then(Value::as_str).map(trim).unwrap_or_default()
}

/// The first value of a name in what the provider sent back: `URLSearchParams.get`.
fn returned<'a>(pairs: &'a [(String, String)], name: &str) -> Option<&'a str> {
    pairs.iter().find(|(key, _)| key == name).map(|(_, value)| value.as_str())
}

impl Oidc {
    /// The sign-in with a provider, asked through a sender. A test gives a sender that asks no
    /// network.
    #[must_use]
    pub fn new(options: config::Oidc, send: Sender) -> Self {
        Self { hodor: false, domain_hint: None, required: None, options, send, now: clock(), found: Mutex::new(None) }
    }

    /// The clock that says whether a token holds and whether the keys are fresh. A test gives
    /// its own.
    #[must_use]
    pub fn with_clock(mut self, now: Clock) -> Self {
        self.now = now;
        self
    }

    fn callback(&self) -> String {
        format!("{}/api/oidc/callback", self.options.wiki)
    }

    /// Where to send the browser, and what it keeps until it returns: the state, the nonce and
    /// the verifier of PKCE, each made by chance for this sign-in.
    ///
    /// # Errors
    /// When the provider does not describe itself: the reason goes to the log. A description
    /// that is not JSON is [`Error::NotJson`].
    pub async fn start(&self) -> Result<(String, String)> {
        let provider = self.provider().await?;
        let (state, nonce, verifier) = (random()?, random()?, random()?);
        let mut address = provider
            .authorization_endpoint
            .as_deref()
            .and_then(|address| Url::parse(address).ok())
            .ok_or_else(|| Error::internal("Invalid URL"))?;
        // `searchParams.set`: the first of a name takes the value, the others of it go away.
        let mut pairs: Vec<(String, String)> = address.query_pairs().into_owned().collect();
        for (name, value) in [
            ("response_type", "code"),
            ("client_id", self.options.client_id.as_str()),
            ("redirect_uri", self.callback().as_str()),
            ("scope", "openid email profile"),
            ("state", state.as_str()),
            ("nonce", nonce.as_str()),
            ("code_challenge", URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())).as_str()),
            ("code_challenge_method", "S256"),
        ] {
            match pairs.iter().position(|(key, _)| key == name) {
                Some(first) => {
                    value.clone_into(&mut pairs[first].1);
                    let mut at = 0;
                    pairs.retain(|(key, _)| {
                        at += 1;
                        at - 1 <= first || key != name
                    });
                }
                None => pairs.push((name.to_owned(), value.to_owned())),
            }
        }
        // Hodor returns the scoped profile at UserInfo. Ask for the signed claims
        // here too, so the first sign-in can bind only a confirmed address.
        if self.hodor {
            if let Some(domain) = &self.domain_hint {
                pairs.retain(|(key, _)| key != "domain_hint");
                pairs.push(("domain_hint".to_owned(), domain.clone()));
            }
            pairs.retain(|(key, _)| key != "claims");
            let claims = r#"{"id_token":{"email":null,"email_verified":null,"name":null}}"#;
            pairs.push(("claims".to_owned(), claims.to_owned()));
        }
        address.query_pairs_mut().clear().extend_pairs(&pairs);
        Ok((address.into(), format!("{state}.{nonce}.{verifier}")))
    }

    /// The token of a new session for whoever comes back from the provider. `back` is what
    /// the provider wrote in the address, and `kept` what the browser held since the start.
    ///
    /// # Errors
    /// 400 when the sign-in is not the one that this browser started, 401 when the provider
    /// did not sign the person in or its answer is of another sign-in, what
    /// [`Principals::sign_in`] refuses, and anything else as a reason for the log.
    pub async fn finish(&self, principals: &Principals, back: &[(String, String)], kept: &str) -> Result<String> {
        let mut parts = kept.split('.');
        let (state, nonce, verifier) =
            (parts.next().unwrap_or_default(), parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        if state.is_empty() || nonce.is_empty() || verifier.is_empty() || returned(back, "state") != Some(state) {
            return Err(Error::wiki(400, "The sign-in took too long, or started in another browser. Start again."));
        }
        let Some(code) = returned(back, "code").filter(|code| !code.is_empty()) else {
            let reason = returned(back, "error_description").or_else(|| returned(back, "error")).unwrap_or("no reason given");
            return Err(Error::wiki(401, format!("The identity provider did not sign you in: {reason}.")));
        };
        let provider = self.provider().await?;
        if returned(back, "iss").is_some_and(|issuer| issuer != provider.issuer) {
            return Err(Error::wiki(401, "The answer belongs to a different issuer."));
        }
        let token = self.exchange(&provider, code, verifier).await?;
        let claims = self.verify(&provider, &token).await?;
        if claims.get("nonce").and_then(Value::as_str) != Some(nonce) {
            return Err(Error::wiki(401, "The answer of the identity provider belongs to another sign-in. Start again."));
        }
        if claims.get("azp").is_some_and(|azp| azp != &self.options.client_id)
            || (claims.get("aud").and_then(Value::as_array).is_some_and(|a| a.len() > 1) && !claims.contains_key("azp"))
        {
            return Err(Error::wiki(401, "The answer belongs to a different issuer or client."));
        }
        self.bind(principals, &provider.issuer, &claims).await
    }

    async fn bind(&self, principals: &Principals, issuer: &str, claims: &Map<String, Value>) -> Result<String> {
        let subject = claims
            .get("sub")
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty() && !s.contains('\0'))
            .ok_or_else(|| Error::wiki(401, "The provider did not identify this account."))?;
        if let Some((path, expected)) = &self.required {
            let object = Value::Object(claims.clone());
            if !object
                .pointer(path)
                .is_some_and(|value| value == expected || value.as_array().is_some_and(|items| items.iter().any(|v| v == expected)))
            {
                return Err(Error::wiki(403, "The identity provider did not grant access to this wiki."));
            }
        }
        let confirmed = claims.get("email_verified");
        let verified = confirmed == Some(&Value::Bool(true)) || (self.options.trust_email && confirmed != Some(&Value::Bool(false)));
        let name = Some(text(claims.get("name"))).filter(|name| !name.is_empty()).unwrap_or_else(|| text(claims.get("preferred_username")));
        principals
            .sign_in(&Identity {
                subject: format!("{issuer} {subject}"),
                email: if verified { text(claims.get("email")).to_lowercase() } else { String::new() },
                name: name.to_owned(),
                role: self.options.role,
            })
            .await
    }

    /// The token that the provider gives for a code.
    async fn exchange(&self, provider: &Provider, code: &str, verifier: &str) -> Result<String> {
        let (client, secret) = (&self.options.client_id, self.options.client_secret.as_deref().filter(|secret| !secret.is_empty()));
        // Whether the provider takes the secret in a header: it does when it does not say.
        let basic = match (secret, &provider.methods) {
            (None, _) => false,
            (Some(_), None | Some(Value::Null | Value::Bool(false))) => true,
            (Some(_), Some(Value::Array(methods))) => methods.iter().any(|method| method == "client_secret_basic"),
            (Some(_), Some(Value::String(methods))) => methods.is_empty() || methods.contains("client_secret_basic"),
            (Some(_), Some(Value::Number(methods))) if methods.as_f64() == Some(0.0) => true,
            (Some(_), Some(_)) => return Err(Error::internal("methods.includes is not a function")),
        };
        let authorization = secret.filter(|_| basic).map(|secret| {
            format!("Basic {}", STANDARD.encode(format!("{}:{}", encode_uri_component(client), encode_uri_component(secret))))
        });
        let form = {
            let mut form = url::form_urlencoded::Serializer::new(String::new());
            form.append_pair("grant_type", "authorization_code")
                .append_pair("code", code)
                .append_pair("redirect_uri", &self.callback())
                .append_pair("code_verifier", verifier);
            if authorization.is_none() {
                form.append_pair("client_id", client);
                if let Some(secret) = secret {
                    form.append_pair("client_secret", secret);
                }
            }
            form.finish()
        };
        let address = provider.token_endpoint.clone().ok_or_else(|| Error::internal("Failed to parse URL from undefined"))?;
        let mut request = Request::post(address, form).header("accept", "application/json");
        if let Some(authorization) = authorization {
            request = request.header("authorization", authorization);
        }
        let request = request
            .header("content-type", "application/x-www-form-urlencoded;charset=UTF-8")
            .redirect(Redirect::Refuse)
            .wait(15_000)
            .keep(Keep::AtMost(MOST_ANSWER));
        let response = (self.send)(request).await.map_err(Error::internal)?;
        // What is not JSON is an answer that says nothing.
        let answer = response.json().unwrap_or_else(|| Value::Object(Map::new()));
        if answer.is_null() {
            return Err(Error::internal("Cannot read properties of null (reading 'id_token')"));
        }
        // What JavaScript takes for a token: anything but nothing, zero, an empty text and false.
        let given = answer.get("id_token").filter(|token| match token {
            Value::Null => false,
            Value::Bool(given) => *given,
            Value::Number(given) => given.as_f64().is_some_and(|given| given != 0.0),
            Value::String(given) => !given.is_empty(),
            Value::Array(_) | Value::Object(_) => true,
        });
        match given {
            Some(Value::String(token)) if response.ok() => Ok(token.clone()),
            Some(_) if response.ok() => Err(Error::internal("Compact JWS must be a string or Uint8Array")),
            _ => {
                let said = answer.get("error").filter(|said| !said.is_null()).map(fetch::string).unwrap_or_default();
                Err(Error::internal(format!("The identity provider refused the code: {} {said}", response.status)))
            }
        }
    }

    /// The claims of a token that the provider signed, with the keys that it publishes: the
    /// function that `createRemoteJWKSet` of `jose` gives to `jwtVerify`.
    async fn verify(&self, provider: &Provider, token: &str) -> Result<Map<String, Value>> {
        let seconds = |now: i64| now.div_euclid(1000);
        // A text that is not a token asks the provider nothing.
        let token = open(token).map_err(|refusal| Error::internal(refusal.reason()))?;
        let mut read = provider.read.lock().await;
        let fresh = |read: &Option<(Value, i64)>, during: i64| read.as_ref().is_some_and(|(_, at)| (self.now)() < at + during);
        if !fresh(&read, KEYS_KEPT) {
            *read = Some((self.keys(provider).await?, (self.now)()));
        }
        let check = |read: &Option<(Value, i64)>| match read {
            Some((keys, _)) => judge(&token, keys, &provider.issuer, &self.options.client_id, seconds((self.now)())),
            None => Err(Refusal::NoKey),
        };
        match check(&read) {
            Ok(claims) => Ok(claims),
            // The provider may have changed its keys since they were read.
            Err(Refusal::NoKey) if !fresh(&read, KEYS_COOL) => {
                *read = Some((self.keys(provider).await?, (self.now)()));
                check(&read).map_err(|refusal| Error::internal(refusal.reason()))
            }
            Err(refusal) => Err(Error::internal(refusal.reason())),
        }
    }

    /// The keys of the provider, asked now.
    async fn keys(&self, provider: &Provider) -> Result<Value> {
        let request = Request::get(provider.keys.clone())
            .header("accept", "application/json, application/jwk-set+json")
            .redirect(Redirect::Leave)
            .wait(5000)
            .keep(Keep::AtMost(MOST_ANSWER));
        let response = (self.send)(request).await.map_err(Error::internal)?;
        if response.status != 200 {
            return Err(Error::internal("Expected 200 OK from the JSON Web Key Set HTTP response"));
        }
        let keys = response.json().ok_or_else(|| Error::internal("Failed to parse the JSON Web Key Set HTTP response as JSON"))?;
        let whole =
            keys.as_object().and_then(|set| set.get("keys")).and_then(Value::as_array).is_some_and(|all| all.iter().all(Value::is_object));
        if whole { Ok(keys) } else { Err(Error::internal("JSON Web Key Set malformed")) }
    }

    /// What the provider says of itself, asked once.
    async fn provider(&self) -> Result<Arc<Provider>> {
        if let Some(found) = self.found.lock().unwrap_or_else(PoisonError::into_inner).clone() {
            return Ok(found);
        }
        let issuer = self.options.issuer.strip_suffix('/').unwrap_or(&self.options.issuer);
        let request = Request::get(format!("{issuer}/.well-known/openid-configuration")).wait(15_000).keep(Keep::AtMost(MOST_ANSWER));
        let response = (self.send)(request).await.map_err(Error::internal)?;
        if !response.ok() {
            return Err(Error::internal(format!("The identity provider {issuer} answered {}.", response.status)));
        }
        // An answer that is not JSON fails as a request that is not JSON does:
        // `/api/oidc/start` then answers 400 with those words.
        let found = response.json().ok_or(Error::NotJson)?;
        let says = match &found {
            Value::Null => return Err(Error::internal("Cannot read properties of null (reading 'issuer')")),
            other => match other.as_object().and_then(|found| found.get("issuer")) {
                None => "undefined".to_owned(),
                Some(Value::Null) => "null".to_owned(),
                Some(Value::String(says)) => says.clone(),
                Some(_) => return Err(Error::internal("found.issuer?.replace is not a function")),
            },
        };
        if says.strip_suffix('/').unwrap_or(&says) != issuer || !found.get("issuer").is_some_and(Value::is_string) {
            return Err(Error::internal(format!("The identity provider says it is {says}, not {issuer}.")));
        }
        let address = |name: &str| found.get(name).and_then(Value::as_str).map(str::to_owned);
        let keys = address("jwks_uri").and_then(|keys| Url::parse(&keys).ok()).ok_or_else(|| Error::internal("Invalid URL"))?;
        let provider = Arc::new(Provider {
            issuer: says,
            authorization_endpoint: address("authorization_endpoint"),
            token_endpoint: address("token_endpoint"),
            methods: found.get("token_endpoint_auth_methods_supported").cloned(),
            keys: keys.into(),
            read: tokio::sync::Mutex::new(None),
        });
        *self.found.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&provider));
        Ok(provider)
    }
}

/// The identity provider of an installation, when it names one.
#[derive(Debug)]
pub struct Installed(Option<Arc<Oidc>>);

impl Installed {
    /// An identity provider in the place of the one of the installation. A test does it, to
    /// give the wiki a provider of this machine or other options.
    #[must_use]
    pub fn with(oidc: Oidc) -> Self {
        Self(Some(Arc::new(oidc)))
    }
}

impl Part for Installed {
    fn open(state: &AppState) -> Self {
        if state.config().iam.label() == Some("Firebase") {
            return Self(None);
        }
        Self(state.config().oidc.clone().map(|options| {
            let mut oidc = Oidc::new(options, fetch::of(state));
            oidc.hodor = state.config().iam.hodor;
            oidc.domain_hint.clone_from(&state.config().iam.domain_hint);
            oidc.required.clone_from(&state.config().iam.required);
            Arc::new(oidc)
        }))
    }
}

/// The sign-in with an identity provider, when the installation names one with `OIDC_ISSUER`
/// and `OIDC_CLIENT_ID`. The sign-in page shows its button only then.
#[must_use]
pub fn of(state: &AppState) -> Option<Arc<Oidc>> {
    state.part::<Installed>().0.clone()
}

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/api/session/firebase", axum::routing::post(grants::firebase))
        .route("/api/oidc/start", get(start))
        .route("/api/oidc/callback", get(callback))
}

/// An answer that sends the browser to another address: `c.redirect` of Hono.
fn sent_to(address: &str) -> Result<Response> {
    let address = address.parse::<axum::http::HeaderValue>().map_err(Error::internal)?;
    Ok((StatusCode::FOUND, [(LOCATION, address)]).into_response())
}

fn installed(state: &AppState) -> Result<Arc<Oidc>> {
    of(state).ok_or_else(|| Error::wiki(404, "This wiki has no identity provider."))
}

async fn start(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let (address, kept) = installed(&state)?.start().await?;
    let mut response = sent_to(&address)?;
    // Lax, because the browser comes back from another site, which a strict cookie does not follow.
    add_cookie(&mut response, set_cookie(COMING_BACK, &kept, "Lax", "/api/oidc", 600, over_https(&headers)));
    Ok(response)
}

async fn callback(State(state): State<AppState>, headers: HeaderMap, RawQuery(raw): RawQuery) -> Result<Response> {
    let oidc = installed(&state)?;
    let kept = cookie(&headers, COMING_BACK).unwrap_or_default();
    let back: Vec<(String, String)> = url::form_urlencoded::parse(raw.unwrap_or_default().as_bytes()).into_owned().collect();
    let result = oidc.finish(state.principals(), &back, &kept).await;
    crate::telemetry::sign_in(state.config().iam.label().unwrap_or("OIDC"), result.is_ok());
    let (mut response, set) = match result {
        Ok(token) => (sent_to("/")?, session_cookie(&token, 30, &headers)),
        Err(error) => {
            let reason = match &error {
                Error::Wiki { message, .. } => message.clone(),
                other => {
                    eprintln!("{other}");
                    "The identity provider did not answer as expected. The reason is in the log of the wiki.".to_owned()
                }
            };
            (sent_to("/sign-in")?, set_cookie(REFUSED, &start16(&reason, 500), "Strict", "/api/sign-in", 60, over_https(&headers)))
        }
    };
    add_cookie(&mut response, delete_cookie(COMING_BACK, "/api/oidc"));
    add_cookie(&mut response, set);
    Ok(response)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_part_of_a_token_as_jose_does() {
        // What `Uint8Array.fromBase64(text, { alphabet: "base64url" })` gives in Node 26.
        assert_eq!(part("aGVsbG8").as_deref(), Some(b"hello".as_slice()));
        assert_eq!(part("aGVsbG8=").as_deref(), Some(b"hello".as_slice()));
        assert_eq!(part("aGVs bG8\n").as_deref(), Some(b"hello".as_slice()));
        assert_eq!(part("_-8").as_deref(), Some([0xff, 0xef].as_slice()));
        assert_eq!(part("").as_deref(), Some([].as_slice()));
        for wrong in ["/+8", "aGVsbG8==", "aGVsbG8!", "a", "aGVsbG8=x", "aGVsé"] {
            assert_eq!(part(wrong), None, "{wrong}");
        }
        assert_eq!(random().map(|made| made.len()).ok(), Some(43));
    }
}
