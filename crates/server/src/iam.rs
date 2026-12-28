//! Installation profiles. Select one identity authority and, independently, the
//! authority that may issue scoped access tokens for linked people.
use crate::{config::Oidc, principals::Role};
use url::Url;

/// Public profile name and non-public constraints. Secrets are omitted from debug output.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Iam {
    name: Option<&'static str>,
    error: Option<&'static str>,
    pub(crate) hodor: bool,
    pub(crate) domain_hint: Option<String>,
    pub(crate) required: Option<(String, String)>,
    pub(crate) firebase_key: Option<String>,
    pub(crate) api: Option<Authority>,
}

#[derive(Clone, PartialEq, Eq)]
pub(crate) struct Authority {
    pub issuer: String,
    pub audience: String,
    pub keys: Option<String>,
    pub subject: String,
    pub read: String,
    pub write: String,
}

impl std::fmt::Debug for Iam {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Iam").field("name", &self.name).field("error", &self.error).finish_non_exhaustive()
    }
}

fn domain(value: &str) -> bool {
    value.len() <= 253
        && value.contains('.')
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
        })
}

fn segment(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 128
        && !matches!(value, "." | "..")
        && value.bytes().all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
}

pub(crate) fn endpoint(value: &str) -> bool {
    Url::parse(value).is_ok_and(|u| {
        u.host_str().is_some()
            && u.username().is_empty()
            && u.password().is_none()
            && u.fragment().is_none()
            && (u.scheme() == "https" || (u.scheme() == "http" && matches!(u.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))))
    })
}

type Read<'a> = &'a dyn Fn(&str) -> Option<String>;

impl Iam {
    /// The sign-in page shows a brand only for an explicitly configured profile.
    #[must_use]
    pub fn label(&self) -> Option<&'static str> {
        self.name
    }

    /// Reject an incomplete identity boundary before listening for connections.
    ///
    /// # Errors
    /// The message names the setting, never its contents.
    pub fn validate(&self) -> Result<(), &'static str> {
        self.error.map_or(Ok(()), Err)
    }

    pub(crate) fn read(get: Read<'_>, wiki: &str) -> (Self, Option<Oidc>) {
        match Self::configured(get, wiki) {
            Ok(settings) => settings,
            Err(error) => (Self { error: Some(error), ..Self::default() }, None),
        }
    }

    fn configured(get: Read<'_>, wiki: &str) -> Result<(Self, Option<Oidc>), &'static str> {
        let chosen = get("IAM_PROVIDER");
        // A complete OIDC installation predating the profiles keeps its issuer.
        let legacy = chosen.is_none() && get("OIDC_ISSUER").is_some() && get("HODOR_ISSUER").or_else(|| get("HODOR_URL")).is_none();
        let profile = chosen.as_deref().unwrap_or(if legacy { "oidc" } else { "hodor" });
        let mut iam = Self::default();
        let default_client = || "lonely-wiki".to_owned();
        let named = |prefix: &str, suffix: &str| get(&format!("{prefix}_{suffix}"));
        let mut options = Oidc {
            issuer: String::new(),
            client_id: default_client(),
            client_secret: None,
            role: get("OIDC_ROLE").and_then(|s| s.parse::<Role>().ok()).filter(|role| *role != Role::Owner),
            trust_email: get("OIDC_TRUST_EMAIL").as_deref() == Some("1"),
            wiki: wiki.to_owned(),
        };
        match profile {
            "local" => return Ok((iam, None)),
            "hodor" | "holdor" | "saml2" | "ldap" | "keycloak" => {
                let hodor = profile != "keycloak";
                let (prefix, part, field, label) =
                    if hodor { ("HODOR", "t", "TENANT", "Hodor") } else { ("KEYCLOAK", "realms", "REALM", "Keycloak") };
                iam.hodor = hodor;
                iam.name = Some(match profile {
                    "saml2" | "ldap" => {
                        // Hodor routes this application to its upstream connector.
                        if get("HODOR_CLIENT_ID").is_none() {
                            return Err("Set HODOR_CLIENT_ID for the application routed to SAML 2.0 or LDAP.");
                        }
                        options.trust_email = false;
                        if profile == "saml2" { "SAML 2.0" } else { "LDAP" }
                    }
                    _ => label,
                });
                if hodor && let Some(hint) = get("HODOR_DOMAIN_HINT") {
                    if !domain(&hint) {
                        return Err("Set HODOR_DOMAIN_HINT to a verified DNS domain.");
                    }
                    iam.domain_hint = Some(hint.to_ascii_lowercase());
                }
                options.issuer = if let Some(url) = named(prefix, "ISSUER") {
                    url
                } else if let (Some(base), Some(tenant)) = (named(prefix, "URL"), named(prefix, field).filter(|id| segment(id))) {
                    format!("{}/{part}/{tenant}", base.trim_end_matches('/'))
                } else if chosen.is_none()
                    && iam.domain_hint.is_none()
                    && ["URL", "TENANT", "CLIENT_ID", "CLIENT_SECRET"].iter().all(|key| named(prefix, key).is_none())
                    && get("IAM_API_AUDIENCE").is_none()
                    && get("IAM_REQUIRED_CLAIM").is_none()
                    && get("IAM_REQUIRED_VALUE").is_none()
                {
                    // No tenant is trusted implicitly. A new local owner can still bootstrap.
                    return Ok((Self::default(), None));
                } else {
                    return Err("Set HODOR_ISSUER or KEYCLOAK_ISSUER, or the provider URL and tenant or realm.");
                };
                options.client_id = named(prefix, "CLIENT_ID").unwrap_or_else(default_client);
                options.client_secret = named(prefix, "CLIENT_SECRET");
            }
            "oidc" => {
                let (Some(issuer), Some(client)) = (get("OIDC_ISSUER"), get("OIDC_CLIENT_ID")) else {
                    if legacy {
                        return Ok((iam, None));
                    }
                    return Err("Set OIDC_ISSUER and OIDC_CLIENT_ID.");
                };
                options.issuer = issuer;
                options.client_id = client;
                options.client_secret = get("OIDC_CLIENT_SECRET");
            }
            "firebase" => {
                let project = get("FIREBASE_PROJECT_ID").filter(|id| segment(id)).ok_or("Set FIREBASE_PROJECT_ID.")?;
                options.issuer = format!("https://securetoken.google.com/{project}");
                options.client_id = project;
                options.trust_email = false;
                iam.name = Some("Firebase");
                iam.firebase_key = get("FIREBASE_API_KEY");
            }
            _ => return Err("IAM_PROVIDER must be hodor, saml2, ldap, keycloak, firebase, oidc or local."),
        }
        if !legacy && (!endpoint(&options.issuer) || options.issuer.contains('?')) {
            return Err("Use an HTTPS issuer without a query, or HTTP on loopback.");
        }
        iam.required = match (get("IAM_REQUIRED_CLAIM"), get("IAM_REQUIRED_VALUE")) {
            (Some(path), Some(value)) if path.starts_with('/') => Some((path, value)),
            (None, None) => None,
            _ => return Err("Set IAM_REQUIRED_CLAIM to a JSON pointer and set IAM_REQUIRED_VALUE."),
        };
        iam.api = authorization(get, &options)?;
        Ok((iam, Some(options)))
    }
}

fn authorization(get: Read<'_>, options: &Oidc) -> Result<Option<Authority>, &'static str> {
    let Some(audience) = get("IAM_API_AUDIENCE") else {
        if ["ISSUER", "JWKS_URI", "SUBJECT_CLAIM", "READ_SCOPE", "WRITE_SCOPE"].iter().any(|key| get(&format!("IAM_API_{key}")).is_some()) {
            return Err("Set IAM_API_AUDIENCE for the authorization server.");
        }
        return Ok(None);
    };
    let issuer = get("IAM_API_ISSUER").unwrap_or_else(|| options.issuer.clone());
    let keys = get("IAM_API_JWKS_URI");
    if !endpoint(&issuer) || issuer.contains('?') || keys.as_ref().is_some_and(|uri| !endpoint(uri)) || audience == options.client_id {
        return Err("Use trusted HTTPS API endpoints and an audience distinct from the browser client.");
    }
    let subject = get("IAM_API_SUBJECT_CLAIM")
        .or_else(|| (issuer == options.issuer).then(|| "/sub".to_owned()))
        .filter(|s| s.starts_with('/'))
        .ok_or("Map the separate authorization server to a stable identity with IAM_API_SUBJECT_CLAIM.")?;
    let read = get("IAM_API_READ_SCOPE").unwrap_or_else(|| "wiki.read".to_owned());
    let write = get("IAM_API_WRITE_SCOPE").unwrap_or_else(|| "wiki.write".to_owned());
    if read == write || [&read, &write].iter().any(|s| s.contains(char::is_whitespace)) {
        return Err("Choose two different API scopes.");
    }
    Ok(Some(Authority { issuer, audience, keys, subject, read, write }))
}
