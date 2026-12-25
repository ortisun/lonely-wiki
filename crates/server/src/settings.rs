//! What makes a wiki its people's: the name and the logo that replace "lonely-wiki" on the
//! screens, and the menu that the owner writes for the sidebar. The sign-in page shows the name
//! and the logo to someone who is not signed in, so both are public by nature. The logo is a
//! document of the wiki, and it is public only as a visitor would see it: never from a closed
//! folder, never a deleted one, never a version before the current one.
//!
//! Ports `apps/server/src/settings.ts`, and its three addresses of `apps/server/src/app.ts`:
//!
//! | Address | Who | What |
//! |---|---|---|
//! | `GET /logo` | anyone, with or without a session | The bytes of the logo, or 404 when the wiki has none to show. |
//! | `GET /api/settings` | the owner | What the screen of the owner edits, with what is wrong with each choice. |
//! | `POST /api/settings` | the owner | Checks the name, the logo and the menu, and keeps all of them or none. |
//!
//! **The logo, and what keeps it safe.** The address names no document, so it gives this one
//! image and never another. The owner chooses a document that the owner reads, that is an
//! image, and that a visitor would see. Each time it is asked, the choice is checked again: a
//! document that was deleted or is no image any more is gone, one that is in a closed folder
//! now is closed, and the bytes are read through the view of a visitor, which refuses a closed
//! folder and any version but the current one. The bytes were checked when the document was
//! written, by `wiki`: at most 8 MiB as base64, and the first bytes of the type that the
//! extension names. The answer says that type and no other (`X-Content-Type-Options: nosniff`),
//! runs nothing (`Content-Security-Policy: default-src 'none'; sandbox`), and has the version
//! as its `ETag` with `Cache-Control: no-cache`, so a browser that has this version gets 304
//! and no bytes.
//!
//! **The menu.** A link to a document is kept by the number of the document, so it follows the
//! document when it moves, and is shown only to who reads the document. A link to an outside
//! address is kept only over HTTPS, with a host, and with nobody's password in it, as
//! [`url::Url`] writes it, which is how a browser reads it.
//!
//! [`Settings::brand`] is what `GET /api/sign-in` says of the wiki, and [`Settings::shown`]
//! what `GET /api/me` and the tools for agents say. Those belong to `shell` and to `mcp`.
//!
//! Its tests: `crates/server/tests/settings.rs`, which holds the name, the logo and the menu of
//! `apps/server/test/own.test.ts`.

use std::collections::HashMap;

use axum::Router;
use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, ETAG, IF_NONE_MATCH, X_CONTENT_TYPE_OPTIONS};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use lonely_wiki_core::js::{is_space, len16, stringify, trim};
use lonely_wiki_core::{IMAGE_TYPES, Kind, extension_of, image_type};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use unicode_normalization::UnicodeNormalization as _;

use crate::auth::User;
use crate::db::json_answer;
use crate::db::{Db, Queries};
use crate::errors::{Error, Result};
use crate::files::content_of;
use crate::input::{Input, array, object, string};
use crate::principals::{Principal, Role, require_role};
use crate::state::AppState;
use crate::view::{self, View};

/// The most characters of the name of the wiki.
pub const MAX_NAME: usize = 60;
/// The most links of the menu.
pub const MAX_LINKS: usize = 12;
/// The most characters of the label of a link.
pub const MAX_LABEL: usize = 40;
/// The most characters of an outside address.
const MAX_ADDRESS: usize = 500;

/// The addresses of this module.
pub fn routes() -> Router<AppState> {
    Router::new().route("/logo", get(logo)).route("/api/settings", get(for_owner).post(save))
}

/// The settings of this server.
#[must_use]
pub fn of(state: &AppState) -> Settings {
    Settings::new(state.db().clone())
}

/// The wiki as a visitor sees it, which is how the name and the logo are public: no closed
/// folder. It is `open()` of `app.ts`.
///
/// # Errors
/// When the database does not answer.
pub async fn open(state: &AppState) -> Result<View> {
    view::of(state, Principal::visitor()).await
}

/// What the shell shows to the reader of a view: [`Settings::shown`], with the wiki as a
/// visitor sees it and what the owner chose asked together. A visitor is that visitor, so
/// what is closed to one is not read a second time.
///
/// # Errors
/// When the database does not answer.
pub async fn shown_to(state: &AppState, view: &View) -> Result<Shown> {
    let settings = of(state);
    if view.user().is_visitor() {
        return settings.shown(view, view).await;
    }
    let (open, kept) = tokio::try_join!(open(state), settings.kept())?;
    settings.shown_of(kept, view, &open).await
}

/// The name and the address of the logo, for every screen: [`Settings::brand`], with the wiki
/// as a visitor sees it and what the owner chose asked together.
///
/// # Errors
/// When the database does not answer.
pub async fn brand_for_all(state: &AppState) -> Result<Brand> {
    let settings = of(state);
    let (open, Kept { name, logo, .. }) = tokio::try_join!(open(state), settings.kept())?;
    settings.brand_of(name, logo, &open).await
}

/// The logo, for anyone: the sign-in page shows it before a session exists. The address names
/// no document, so it gives this one image and never another.
async fn logo(State(state): State<AppState>, headers: HeaderMap) -> Result<Response> {
    let none = || Error::wiki(404, "This wiki has no logo.");
    let settings = of(&state);
    // What is closed to a visitor and what the owner chose are asked together.
    let (open, kept) = tokio::try_join!(open(&state), settings.kept())?;
    let Some((kind, revision)) = settings.version_of(kept.logo, &open).await? else { return Err(none()) };
    let tag = format!("\"{revision}\"");
    // Node gives the values of a header that came twice as one text, with a comma between.
    let has: Vec<&str> = headers.get_all(IF_NONE_MATCH).iter().filter_map(|value| value.to_str().ok()).collect();
    let same = !has.is_empty() && has.join(", ") == tag;
    // A browser that has this version is told so without the image being read: the view is
    // asked whether a visitor reads the version, and not for its bytes.
    let mut response = if same {
        if !open.reads_revision(revision).await? {
            return Err(none());
        }
        StatusCode::NOT_MODIFIED.into_response()
    } else {
        let Some(logo) = settings.logo_of(kind, revision, &open).await else { return Err(none()) };
        (StatusCode::OK, logo.bytes).into_response()
    };
    let headers = response.headers_mut();
    headers.insert(ETAG, HeaderValue::from_str(&tag).map_err(Error::internal)?);
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    if !same {
        headers.insert(CONTENT_TYPE, HeaderValue::from_static(kind));
        headers.insert(CONTENT_SECURITY_POLICY, HeaderValue::from_static("default-src 'none'; sandbox"));
        headers.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    }
    Ok(response)
}

/// The name, the logo and the menu of the wiki. Only the owner sets them.
async fn for_owner(State(state): State<AppState>, User(user): User) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let view = view::of(&state, user).await?;
    Ok(json_answer(&of(&state).for_owner(&view, &open(&state).await?).await?))
}

async fn save(State(state): State<AppState>, User(user): User, input: Input) -> Result<Response> {
    require_role(&user, Role::Owner)?;
    let input: Saved = input.read(&object([
        ("name", string().max(1000)),
        ("logo", string().max(1000).nullable()),
        ("menu", array(object([("label", string().max(1000)), ("to", string().max(4000))])).max(100)),
    ]))?;
    let view = view::of(&state, user).await?;
    of(&state).save(&input, &view, &open(&state).await?).await?;
    Ok(json_answer(&json!({})))
}

/// The name and the address of the logo, for every screen: the sign-in page too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Brand {
    /// The name of the wiki, or the empty text when the owner gave none.
    pub name: String,
    /// The address of the logo, with its version, or nothing when there is none to show.
    pub logo: Option<String>,
}

/// What the shell shows to one reader.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    /// The name of the wiki.
    pub name: String,
    /// The address of the logo.
    pub logo: Option<String>,
    /// The links of the menu that this reader may follow, each to a document
    /// (`label`, `path`, `kind`) or to an outside address (`label`, `url`).
    pub menu: Vec<Value>,
}

/// The bytes of the logo, as [`Settings::logo`] gives them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Logo {
    /// The type of the image, by the extension of its path.
    pub kind: &'static str,
    /// The image.
    pub bytes: Vec<u8>,
    /// The revision of the document, which is the version of the logo.
    pub revision: i32,
}

/// A link of the menu as the owner writes it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Link {
    /// What the sidebar shows.
    pub label: String,
    /// The path of a document, or an outside address that starts with `https://`.
    pub to: String,
}

/// What the owner saves: the `input` of `save` in the TypeScript.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Saved {
    /// The name of the wiki.
    pub name: String,
    /// The path of the image that is the logo, or nothing for no logo.
    pub logo: Option<String>,
    /// The menu, in its order.
    pub menu: Vec<Link>,
}

/// A document that the settings name, as it is now.
#[derive(Debug, Clone)]
struct Found {
    path: String,
    kind: String,
    deleted: bool,
    revision: Option<i32>,
}

/// What the table holds: the name, the number of the logo, and the links as they are kept. A
/// document is kept by its number (`label`, `document`), so the link follows it when it
/// moves, and an outside address as it is shown (`label`, `url`).
struct Kept {
    name: String,
    logo: Option<i32>,
    menu: Vec<Value>,
}

/// The image chosen as the logo, and why it is not shown when it is not: `closed` or `gone`.
struct Chosen {
    image: Found,
    problem: Option<&'static str>,
}

/// A number of the database that a value of JSON holds.
fn number_of(value: &Value) -> Option<i32> {
    value.as_i64().and_then(|id| i32::try_from(id).ok())
}

/// The number of the document that a kept link names, when it names one.
fn document_of(link: &Value) -> Option<i32> {
    number_of(&link["document"])
}

/// The documents that the kept links name.
fn linked(menu: &[Value]) -> Vec<i32> {
    menu.iter().filter(|link| link.get("url").is_none()).filter_map(document_of).collect()
}

/// A name or a label as it is kept: in the composed form of Unicode, with each run of white
/// space as one space, and none at its ends.
fn clean(text: &str) -> String {
    let mut joined = String::with_capacity(text.len());
    let mut space = false;
    for character in text.nfc() {
        if !is_space(character) {
            joined.push(character);
        } else if !space {
            joined.push(' ');
        }
        space = is_space(character);
    }
    trim(&joined).to_owned()
}

/// Whether a text starts with a scheme, as `javascript:` and `https:` do. A path of the wiki
/// has no colon, so anything with a scheme is an outside address.
fn has_scheme(to: &str) -> bool {
    let bytes = to.as_bytes();
    let after = bytes.iter().position(|byte| !(byte.is_ascii_alphanumeric() || b"+.-".contains(byte)));
    bytes.first().is_some_and(u8::is_ascii_alphabetic) && after.is_some_and(|after| bytes[after] == b':')
}

/// An outside address as the menu keeps it: over HTTPS, with a host, and with nobody's
/// password in it. It is kept as a browser reads it.
fn outside(input: &str, which: &str) -> Result<String> {
    if !input.get(..8).is_some_and(|start| start.eq_ignore_ascii_case("https://")) {
        return Err(Error::wiki(400, format!("{which}: an outside address starts with `https://`.")));
    }
    if len16(input) > MAX_ADDRESS {
        return Err(Error::wiki(400, format!("{which}: the address has at most {MAX_ADDRESS} characters.")));
    }
    let not_one = || Error::wiki(400, format!("{which}: `{input}` is not an address."));
    let address = url::Url::parse(input).map_err(|_| not_one())?;
    if address.scheme() != "https" || address.host_str().is_none_or(str::is_empty) {
        return Err(not_one());
    }
    if !address.username().is_empty() || address.password().is_some_and(|password| !password.is_empty()) {
        return Err(Error::wiki(
            400,
            format!("{which}: the address carries a user or a password, and the menu is shown to every reader. Take them out."),
        ));
    }
    Ok(address.into())
}

/// The name, the logo and the menu of a wiki: `Settings` of the TypeScript.
#[derive(Debug, Clone)]
pub struct Settings {
    db: Db,
}

impl Settings {
    /// The settings of a database.
    #[must_use]
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    async fn kept(&self) -> Result<Kept> {
        let rows = self.db.query("select key, value from settings where key in ('name', 'logo', 'menu')", &[]).await?;
        let mut values: HashMap<String, String> = HashMap::new();
        for row in &rows {
            values.insert(row.try_get("key")?, row.try_get("value")?);
        }
        let mut value = |key: &str| values.remove(key).unwrap_or_default();
        let (name, logo, menu) = (value("name"), value("logo"), value("menu"));
        Ok(Kept {
            name,
            // The wiki keeps the number of a document, or the empty text for no logo.
            logo: trim(&logo).parse::<i32>().ok().filter(|id| *id != 0),
            menu: if menu.is_empty() { Vec::new() } else { serde_json::from_str(&menu)? },
        })
    }

    async fn documents(&self, ids: &[i32]) -> Result<HashMap<i32, Found>> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let rows = self
            .db
            .query("select id, path, kind, deleted, current_revision_id as revision from documents where id = any($1)", &[&ids])
            .await?;
        let mut found = HashMap::with_capacity(rows.len());
        for row in &rows {
            found.insert(
                row.try_get("id")?,
                Found {
                    path: row.try_get("path")?,
                    kind: row.try_get("kind")?,
                    deleted: row.try_get("deleted")?,
                    revision: row.try_get("revision")?,
                },
            );
        }
        Ok(found)
    }

    /// The image chosen as the logo, and why it is not shown when it is not. `open` is the
    /// wiki as a visitor sees it.
    async fn chosen(&self, id: Option<i32>, open: &View) -> Result<Option<Chosen>> {
        let Some(id) = id else { return Ok(None) };
        let Some(image) = self.documents(&[id]).await?.remove(&id) else { return Ok(None) };
        let problem = if image.deleted || image.kind != "image" {
            Some("gone")
        } else if open.sees(&image.path) {
            None
        } else {
            Some("closed")
        };
        Ok(Some(Chosen { image, problem }))
    }

    /// The name and the address of the logo, for every screen: the sign-in page too. `open` is
    /// the wiki as a visitor sees it.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn brand(&self, open: &View) -> Result<Brand> {
        let Kept { name, logo, .. } = self.kept().await?;
        self.brand_of(name, logo, open).await
    }

    /// [`Settings::brand`], from the name and the choice of a logo that were read already.
    async fn brand_of(&self, name: String, logo: Option<i32>, open: &View) -> Result<Brand> {
        let chosen = self.chosen(logo, open).await?;
        // The version is in the address, so a browser asks again when the image changes.
        let logo = chosen.filter(|chosen| chosen.problem.is_none()).map(|chosen| match chosen.image.revision {
            Some(revision) => format!("/logo?v={revision}"),
            None => "/logo?v=null".to_owned(),
        });
        Ok(Brand { name, logo })
    }

    /// The bytes of the logo, for anyone. Nothing when there is none to show. `open` is the
    /// wiki as a visitor sees it.
    ///
    /// # Errors
    /// When the database does not answer while the choice is read.
    pub async fn logo(&self, open: &View) -> Result<Option<Logo>> {
        let Some((kind, revision)) = self.logo_version(open).await? else { return Ok(None) };
        Ok(self.logo_of(kind, revision, open).await)
    }

    /// The type of the logo and the revision of its document, which is its version: what a
    /// browser is told of the logo before its bytes are read. Nothing when the wiki has no
    /// logo to show. `open` is the wiki as a visitor sees it.
    ///
    /// # Errors
    /// When the database does not answer while the choice is read.
    pub async fn logo_version(&self, open: &View) -> Result<Option<(&'static str, i32)>> {
        self.version_of(self.kept().await?.logo, open).await
    }

    /// [`Settings::logo_version`], from the choice of a logo that was read already.
    async fn version_of(&self, logo: Option<i32>, open: &View) -> Result<Option<(&'static str, i32)>> {
        let Some(chosen) = self.chosen(logo, open).await? else { return Ok(None) };
        let (Some(kind), None, Some(revision)) = (image_type(&extension_of(&chosen.image.path)), chosen.problem, chosen.image.revision)
        else {
            return Ok(None);
        };
        Ok(Some((kind, revision)))
    }

    /// The logo of [`Settings::logo_version`], with its bytes.
    async fn logo_of(&self, kind: &'static str, revision: i32, open: &View) -> Option<Logo> {
        // Read as a visitor reads: the view refuses a closed folder and any version but the
        // current one. Whatever fails here, there is no logo to show, as in the TypeScript.
        let found = open.revision(revision).await.ok()?;
        let bytes = content_of(Some(Kind::Image), found["content"].as_str().unwrap_or_default());
        Some(Logo { kind, bytes, revision })
    }

    /// What the shell shows to one reader: a link to a document they do not read is left out.
    /// `open` is the wiki as a visitor sees it.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn shown(&self, view: &View, open: &View) -> Result<Shown> {
        self.shown_of(self.kept().await?, view, open).await
    }

    /// [`Settings::shown`], from what was read already. The TypeScript reads what is kept
    /// twice, once for the brand and once for the menu; it is read once here, and the logo and
    /// the documents of the menu are asked together.
    async fn shown_of(&self, kept: Kept, view: &View, open: &View) -> Result<Shown> {
        let Kept { name, logo, menu } = kept;
        let ids = linked(&menu);
        let (brand, documents) = tokio::try_join!(self.brand_of(name, logo, open), self.documents(&ids))?;
        let mut shown = Vec::new();
        for link in menu {
            if link.get("url").is_some() {
                shown.push(link);
                continue;
            }
            let Some(document) = document_of(&link).and_then(|id| documents.get(&id)) else { continue };
            if !document.deleted && view.sees(&document.path) {
                shown.push(json!({ "label": link["label"], "path": document.path, "kind": document.kind }));
            }
        }
        Ok(Shown { name: brand.name, logo: brand.logo, menu: shown })
    }

    /// What the screen of the owner edits, with what is wrong with each choice: the name, the
    /// logo with its `problem`, each link with whether its document is `missing`, the images
    /// that may be the logo, and the limits. `view` is the wiki as the owner sees it, and
    /// `open` as a visitor does.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn for_owner(&self, view: &View, open: &View) -> Result<Value> {
        let Kept { name, logo, menu } = self.kept().await?;
        let ids = linked(&menu);
        let (chosen, documents, list) = tokio::try_join!(self.chosen(logo, open), self.documents(&ids), view.list())?;
        let menu: Vec<Value> = menu
            .iter()
            .map(|link| {
                if let Some(url) = link.get("url") {
                    return json!({ "label": link["label"], "to": url, "missing": false });
                }
                let document = document_of(link).and_then(|id| documents.get(&id));
                json!({
                    "label": link["label"],
                    "to": document.map_or("", |document| document.path.as_str()),
                    "missing": document.is_none_or(|document| document.deleted),
                })
            })
            .collect();
        // The images that may be the logo, and the ones that may not because their folder is closed.
        let images: Vec<Value> = list
            .iter()
            .filter(|one| one["kind"] == "image")
            .map(|one| json!({ "path": one["path"], "closed": !one["path"].as_str().is_some_and(|path| open.sees(path)) }))
            .collect();
        Ok(json!({
            "name": name,
            "logo": chosen.map(|chosen| json!({ "path": chosen.image.path, "problem": chosen.problem })),
            "menu": menu,
            "images": images,
            "limits": { "name": MAX_NAME, "links": MAX_LINKS, "label": MAX_LABEL },
        }))
    }

    /// Check every value again, then keep all of them or none. `view` is the wiki as the owner
    /// sees it, and `open` as a visitor does.
    ///
    /// # Errors
    /// 400, with the reason, for a name of more than 60 characters, a logo that is no document
    /// that the owner reads, that is not an image or that is in a closed folder, a menu of more
    /// than 12 links, a link without a label or with one of more than 40 characters, a link
    /// to no document, and an outside address that is not over HTTPS, has more than 500
    /// characters, is not an address, or carries a user or a password.
    pub async fn save(&self, input: &Saved, view: &View, open: &View) -> Result<()> {
        let name = clean(&input.name);
        if len16(&name) > MAX_NAME {
            return Err(Error::wiki(
                400,
                format!("The name of the wiki has at most {MAX_NAME} characters. This one has {}.", len16(&name)),
            ));
        }

        let mut logo: Option<i32> = None;
        if let Some(asked) = input.logo.as_deref().filter(|asked| !trim(asked).is_empty()) {
            let image = view.read(trim(asked)).await.ok().filter(|image| image["deleted"] != true);
            let Some(image) = image else { return Err(Error::wiki(400, format!("There is no document at `{asked}` to be the logo."))) };
            let path = image["path"].as_str().unwrap_or_default();
            if image["kind"] != "image" {
                let endings: Vec<&str> = IMAGE_TYPES.iter().map(|(ending, _)| *ending).collect();
                return Err(Error::wiki(
                    400,
                    format!("`{path}` is not an image. The logo is a document that ends in {}.", endings.join(", ")),
                ));
            }
            if !open.sees(path) {
                return Err(Error::wiki(
                    400,
                    format!(
                        "`{path}` is in a closed folder, and the sign-in page shows the logo to everyone. Choose an image outside it, or open the folder in Access."
                    ),
                ));
            }
            logo = Some(number_of(&image["id"]).ok_or_else(|| Error::internal("A document has no number."))?);
        }

        if input.menu.len() > MAX_LINKS {
            return Err(Error::wiki(
                400,
                format!("The menu has at most {MAX_LINKS} links, so that the sidebar stays a sidebar. This one has {}.", input.menu.len()),
            ));
        }
        let mut menu: Vec<Value> = Vec::with_capacity(input.menu.len());
        for (index, link) in input.menu.iter().enumerate() {
            let number = index + 1;
            let label = clean(&link.label);
            if label.is_empty() {
                return Err(Error::wiki(400, format!("Link {number} needs a label.")));
            }
            if len16(&label) > MAX_LABEL {
                return Err(Error::wiki(
                    400,
                    format!("The label of link {number} has at most {MAX_LABEL} characters. This one has {}.", len16(&label)),
                ));
            }
            let which = format!("Link {number}, {label}");
            let to = trim(&link.to);
            if to.is_empty() {
                return Err(Error::wiki(400, format!("{which}: it needs a document or an outside address.")));
            }
            // A path of the wiki has no colon, so anything with a scheme is an outside address.
            if has_scheme(to) {
                menu.push(json!({ "label": label, "url": outside(to, &which)? }));
            } else {
                let document = view.read(to).await.ok().filter(|document| document["deleted"] != true);
                let Some(document) = document else {
                    return Err(Error::wiki(
                        400,
                        format!("{which}: there is no document at `{to}`. An outside address starts with `https://`."),
                    ));
                };
                menu.push(json!({ "label": label, "document": document["id"] }));
            }
        }

        let logo = logo.map(|id| id.to_string()).unwrap_or_default();
        // The menu as `JSON.stringify` writes it, so a wiki kept by one server opens with the other.
        let menu = stringify(&Value::Array(menu));
        let tx = self.db.begin().await?;
        for (key, value) in [("name", &name), ("logo", &logo), ("menu", &menu)] {
            tx.execute(
                "insert into settings (key, value) values ($1, $2) on conflict (key) do update set value = excluded.value",
                &[&key, value],
            )
            .await?;
        }
        tx.commit().await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_a_name_as_javascript_cleans_it() {
        // `text.normalize("NFC").replace(/\s+/g, " ").trim()` of Node 26 for the same texts.
        for (text, kept) in [
            ("  Payments   handbook ", "Payments handbook"),
            ("  A\u{a0}\u{a0}e\tb \u{2028} c\u{feff} ", "A e b c"),
            ("e\u{301}", "\u{e9}"),
            ("\n\t ", ""),
            ("a\u{85}b\u{200b}c", "a\u{85}b\u{200b}c"),
            ("<b>x</b>", "<b>x</b>"),
        ] {
            assert_eq!(clean(text), kept, "{text:?}");
        }
    }

    #[test]
    fn knows_a_scheme_as_the_pattern_of_the_node_server_does() {
        // `/^[a-z][a-z0-9+.-]*:/i.test(text)` of Node 26 for the same texts.
        for text in ["https://x", "HTTP://x", "javascript:alert(1)", "data:text/html,x", "a:", "a+b.c-d:x", "mailto:a@b", "C:\\x.md", "x1:"]
        {
            assert!(has_scheme(text), "{text}");
        }
        for text in
            ["", ":", "1a:x", "//example.com/x", "Home.md", "a b:c", "notes/a:b.md", "\u{17f}cheme:x", "\u{212a}:x", "é:x", "a/b:c", "-a:"]
        {
            assert!(!has_scheme(text), "{text}");
        }
    }

    #[test]
    fn keeps_an_outside_address_as_node_reads_it() {
        // `new URL(text).href` of Node 26 for the same texts.
        for (text, kept) in [
            (
                "HTTPS://Exämple.COM:443/a b/../ç?q=<x>&y=\"z\"#frag ment",
                "https://xn--exmple-cua.com/%C3%A7?q=%3Cx%3E&y=%22z%22#frag%20ment",
            ),
            ("https://example.com/%7Euser/%zz?a=%20", "https://example.com/%7Euser/%zz?a=%20"),
            ("https://xn--exmple-cua.com", "https://xn--exmple-cua.com/"),
            ("https://exa\tmple.com/pa\nth", "https://example.com/path"),
            ("https://example.com\\path\\to", "https://example.com/path/to"),
            ("https://@example.com/", "https://example.com/"),
            ("https://[::1]/x", "https://[::1]/x"),
            ("https://1.2.3/", "https://1.2.0.3/"),
            ("https://0x7f.1/", "https://127.0.0.1/"),
            ("https://EXAMPLE.com./", "https://example.com./"),
            ("https://例え.jp/パス?ク=エ#フ", "https://xn--r8jz45g.jp/%E3%83%91%E3%82%B9?%E3%82%AF=%E3%82%A8#%E3%83%95"),
            ("https://example.com/\u{0}", "https://example.com/"),
            ("https://exa%6dple.com/", "https://example.com/"),
            ("https://a..b/", "https://a..b/"),
            ("https://-a.com/", "https://-a.com/"),
            ("https://a_b.com/", "https://a_b.com/"),
            ("https://example.com:/x", "https://example.com/x"),
            ("https://example.com:080/x", "https://example.com:80/x"),
            ("https://💩.la/", "https://xn--ls8h.la/"),
            ("https://faß.de/", "https://xn--fa-hia.de/"),
            ("https://ǆ.com/", "https://xn--d-toa.com/"),
            ("https://a\u{ad}b.com/", "https://ab.com/"),
            ("https://example.com/a\u{202e}b", "https://example.com/a%E2%80%AEb"),
            ("https://exam\u{200b}ple.com/", "https://example.com/"),
        ] {
            assert_eq!(outside(text, "Link 1, x").map_err(|error| error.to_string()), Ok(kept.to_owned()), "{text:?}");
        }
        let words = |text: &str| outside(text, "Link 1, x").map_or_else(|error| (error.status(), error.to_string()), |kept| (200, kept));
        for text in [
            "https://",
            "https://example.com:99999/",
            "https://exa mple.com/",
            "https://%00/",
            "https://a%2fb/",
            "https://\u{202e}example.com/",
        ] {
            assert_eq!(words(text), (400, format!("Link 1, x: `{text}` is not an address.")), "{text:?}");
        }
        for text in [
            "http://example.com",
            "https:/example.com",
            "https:example.com",
            "https:\\\\example.com\\path",
            "javascript:alert(1)",
            "httpſ://example.com",
            "ftp://example.com/",
        ] {
            assert_eq!(words(text), (400, "Link 1, x: an outside address starts with `https://`.".to_owned()), "{text:?}");
        }
        for text in ["https://ana:pw@example.com/", "https://ana@example.com/", "https://:pw@example.com/", "https://user:@example.com/"] {
            assert_eq!(
                words(text),
                (
                    400,
                    "Link 1, x: the address carries a user or a password, and the menu is shown to every reader. Take them out.".to_owned()
                ),
                "{text:?}"
            );
        }
        // Where the two servers differ: a name of the host that starts with `xn--` and is not
        // the Punycode of a name that a host may have. Node 26 keeps these addresses as they
        // are written, and `url` refuses them. In 61,575 addresses with hostile hosts, ports,
        // paths and users, run through both on 2026-12-24, these were the only ones that the
        // two read differently (docs/server-in-rust.md, "Where the two servers differ today").
        for text in ["https://xn--a.com/", "https://xn--.com/", "https://a.xn--zz/x", "https://xn--abc-def.com:8443/"] {
            assert_eq!(words(text), (400, format!("Link 1, x: `{text}` is not an address.")), "{text:?}");
        }
        // Five hundred characters are taken, as JavaScript counts them, and one more is not.
        let long = format!("https://example.com/{}", "a".repeat(480));
        assert_eq!(words(&long), (200, long.clone()));
        assert_eq!(words(&format!("{long}a")), (400, "Link 1, x: the address has at most 500 characters.".to_owned()));
        let wide = format!("https://example.com/{}", "😀".repeat(241));
        assert_eq!(words(&wide), (400, "Link 1, x: the address has at most 500 characters.".to_owned()));
    }
}
