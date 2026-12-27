//! The documents and their history: the tests that the Node server had for them, one for
//! one, and then a test for each refusal and each statement of `wiki` that those tests left
//! out.
//!
//! "joins different lines, and refuses the same ones" asks `merge` alone: it is in
//! `tests/merge.rs`. The last two tests ask `wiki.check` of the example wiki and of the
//! example of each guide.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use kit::Kit;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::principals::{Kind, NewPrincipal, Principal, Role};
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::view::View;
use lonely_wiki_server::wiki::{Action, Does, EditInput, Saved, Submit, Wiki, everything, may_publish, walk};
use serde_json::{Value, json};

static MADE: AtomicU32 = AtomicU32::new(0);

/// A folder of its own, for the pages of the stories of one test.
fn fresh(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "wiki-{}-{name}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

/// What every test starts from: a wiki with no compiler of stories and no storage of files,
/// the owner "ana", and the agent "claude", who publishes under `drafts/`.
struct World {
    kit: Kit,
    wiki: Wiki,
    owner: Principal,
    agent: Principal,
}

async fn world() -> World {
    let kit = Kit::new().await;
    let wiki = Wiki::new(kit.db().clone(), Arc::new(Stories::new(None, fresh("cache"))), Arc::new(Files::new(None)));
    let (owner, _) = kit.create("ana", Kind::Person, Role::Owner, None).await;
    let agent = kit
        .principals()
        .create(&NewPrincipal {
            name: "claude".to_owned(),
            kind: Kind::Agent,
            role: Role::Proposer,
            publish_under: vec!["drafts".to_owned()],
            email: None,
        })
        .await
        .unwrap()
        .principal;
    World { kit, wiki, owner, agent }
}

fn change(message: &str, publish: bool, edits: Vec<EditInput>) -> Submit {
    Submit { message: message.to_owned(), publish, edits }
}

impl World {
    /// The owner publishes one document.
    async fn write(&self, path: &str, content: &str, base: Option<i32>) -> lonely_wiki_server::errors::Result<Saved> {
        self.write_as(&self.owner, path, content, base).await
    }

    async fn write_as(&self, by: &Principal, path: &str, content: &str, base: Option<i32>) -> lonely_wiki_server::errors::Result<Saved> {
        self.wiki.submit(by, change(&format!("Write {path}"), true, vec![EditInput::write(path, content, base)]), &everything).await
    }

    /// The agent sends one document.
    async fn propose(&self, path: &str, content: &str, publish: bool, base: Option<i32>) -> lonely_wiki_server::errors::Result<Saved> {
        self.wiki.submit(&self.agent, change("From the agent", publish, vec![EditInput::write(path, content, base)]), &everything).await
    }

    async fn read(&self, path: &str) -> Value {
        self.wiki.read(path).await.unwrap()
    }

    /// The number of the current revision of a document.
    async fn revision(&self, path: &str) -> i32 {
        number(&self.read(path).await["revision"])
    }

    async fn id(&self, path: &str) -> i32 {
        number(&self.read(path).await["id"])
    }
}

fn number(value: &Value) -> i32 {
    i32::try_from(value.as_i64().unwrap()).unwrap()
}

/// The words of a refusal, and its status.
fn refused<T: std::fmt::Debug>(result: lonely_wiki_server::errors::Result<T>) -> (u16, String) {
    let error = result.unwrap_err();
    (error.status(), error.to_string())
}

fn words<T: std::fmt::Debug>(result: lonely_wiki_server::errors::Result<T>) -> String {
    refused(result).1
}

fn paths(rows: &[Value]) -> Vec<&str> {
    rows.iter().map(|row| row["path"].as_str().unwrap()).collect()
}

// ---------------------------------------------------------------------------------------------
// versions
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn keeps_every_revision_restores_one_and_revives_a_deleted_page_with_its_history() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", "# One", None).await.unwrap();
    let first = world.revision("a.md").await;
    world.write("a.md", "# Two", Some(first)).await.unwrap();
    wiki.restore(owner, first, &everything).await.unwrap();
    let restored = world.read("a").await;
    assert_eq!(restored["content"], "# One");
    wiki.submit(owner, change("Remove", true, vec![EditInput::delete("a.md", Some(number(&restored["revision"])))]), &everything)
        .await
        .unwrap();
    assert_eq!(world.read("a.md").await["deleted"], true);
    assert_eq!(wiki.list().await.unwrap(), Vec::<Value>::new());
    wiki.restore(owner, first, &everything).await.unwrap();
    let history = wiki.history(world.id("a.md").await).await.unwrap();
    let actions: Vec<&str> = history.iter().map(|one| one["action"].as_str().unwrap()).collect();
    assert_eq!(actions, ["write", "delete", "write", "write", "write"]);
}

#[tokio::test]
async fn refuses_a_write_over_a_revision_the_author_did_not_read() {
    let world = world().await;
    world.write("a.md", "one", None).await.unwrap();
    let revision = world.revision("a.md").await;
    world.write("a.md", "two", Some(revision)).await.unwrap();
    assert!(words(world.write("a.md", "three", Some(revision)).await).contains("changed since"));
    assert!(words(world.write("a.md", "three", None).await).contains("exists"));
    assert_eq!(world.read("a.md").await["content"], "two");
}

#[tokio::test]
async fn publishes_all_the_edits_of_a_change_or_none() {
    let world = world().await;
    let both = vec![EditInput::write("ok.md", "fine", None), EditInput::write("bad.excalidraw", "{", None)];
    assert!(words(world.wiki.submit(&world.owner, change("Both", true, both), &everything).await).contains("not JSON"));
    assert_eq!(world.wiki.list().await.unwrap(), Vec::<Value>::new());
}

#[tokio::test]
async fn treats_two_spellings_of_one_path_as_one_document() {
    let world = world().await;
    world.write("Nota.md", "one", None).await.unwrap();
    assert!(words(world.write("nota.md", "two", None).await).contains("exists"));
}

// ---------------------------------------------------------------------------------------------
// two edits at once
// ---------------------------------------------------------------------------------------------

const BASE: &str = "one\ntwo\nthree\nfour\nfive\n";

#[tokio::test]
async fn publishes_a_proposal_over_what_a_person_changed_and_shows_what_it_would_do() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", BASE, None).await.unwrap();
    let revision = world.revision("a.md").await;
    let proposal = vec![EditInput::write("a.md", &BASE.replace("five", "[[FIVE]]"), Some(revision))];
    let id = wiki.submit(&world.agent, change("x", false, proposal), &everything).await.unwrap().id;
    world.write("a.md", &BASE.replace("one", "ONE"), Some(revision)).await.unwrap();
    let joined = "ONE\ntwo\nthree\nfour\n[[FIVE]]\n";
    let waiting = wiki.change(id, &everything).await.unwrap().edits.remove(0);
    assert!(waiting.merged);
    assert_eq!(waiting.problems, Vec::<String>::new());
    assert_eq!(waiting.before.as_deref(), Some(BASE.replace("one", "ONE").as_str()));
    assert_eq!(waiting.after.as_deref(), Some(joined));
    wiki.approve(owner, id, "", &everything).await.unwrap();
    assert_eq!(world.read("a.md").await["content"], joined);
    let published = wiki.change(id, &everything).await.unwrap().edits.remove(0);
    assert!(published.merged);
    assert_eq!(published.before.as_deref(), Some(BASE.replace("one", "ONE").as_str()));
    assert_eq!(published.after.as_deref(), Some(joined));
    assert_eq!(wiki.upkeep(&[]).await.unwrap().missing.len(), 1);
}

/// A drawing as `JSON.stringify(drawing, null, 1)` of JavaScript writes it.
fn drawing(text: &str) -> String {
    format!(
        "{{\n \"type\": \"excalidraw\",\n \"elements\": [\n  {{\n   \"id\": \"a\",\n   \"type\": \"text\",\n   \"text\": \"{text}\"\n  }}\n ]\n}}"
    )
}

#[tokio::test]
async fn never_joins_a_drawing_nor_a_deletion_and_moves_what_changed() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("d.excalidraw", &drawing("one"), None).await.unwrap();
    let revision = world.revision("d.excalidraw").await;
    world.write("d.excalidraw", &drawing("two"), Some(revision)).await.unwrap();
    let report =
        wiki.check(vec![EditInput::write("d.excalidraw", &drawing("three"), Some(revision))], &everything).await.unwrap().remove(0);
    assert_eq!(report.conflict, Some(world.revision("d.excalidraw").await));
    let gone = wiki.submit(owner, change("x", true, vec![EditInput::delete("d.excalidraw", Some(revision))]), &everything).await;
    assert!(words(gone).contains("changed since"));
    let moved = wiki
        .submit(owner, change("x", true, vec![EditInput::moves("d.excalidraw", "e.excalidraw", Some(revision))]), &everything)
        .await
        .unwrap();
    assert_eq!(moved.merged, ["e.excalidraw"]);
    assert_eq!(world.read("e.excalidraw").await["content"], drawing("two"));
}

#[tokio::test]
async fn keeps_the_page_whole_when_a_proposal_brings_what_is_already_there() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", "---\ntags: [x]\n---\none\n", None).await.unwrap();
    let revision = world.revision("a.md").await;
    let next = "---\ntags: [x]\n---\n[[two]]\n";
    let id =
        wiki.submit(&world.agent, change("x", false, vec![EditInput::write("a.md", next, Some(revision))]), &everything).await.unwrap().id;
    world.write("a.md", next, Some(revision)).await.unwrap();
    wiki.approve(owner, id, "", &everything).await.unwrap();
    let page = world.read("a.md").await;
    assert_eq!(page["content"], next);
    assert_eq!(page["tags"], json!(["x"]));
    assert_eq!(wiki.outgoing(number(&page["id"])).await.unwrap().len(), 1);
    assert_eq!(wiki.history(number(&page["id"])).await.unwrap().len(), 2);
}

// ---------------------------------------------------------------------------------------------
// links
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn finds_a_page_written_after_the_link_and_keeps_the_link_when_it_moves() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", "Goes to [[b]].\n", None).await.unwrap();
    let missing = wiki.upkeep(&[]).await.unwrap().missing;
    assert_eq!(missing.len(), 1);
    assert_eq!((&missing[0]["target"], &missing[0]["wanted_by"]), (&json!("b"), &json!(1)));
    world.write("b.md", "# The end", None).await.unwrap();
    let b = world.read("b.md").await;
    let backlinks = wiki.backlinks(number(&b["id"])).await.unwrap();
    assert_eq!(backlinks.len(), 1);
    assert_eq!((&backlinks[0]["path"], &backlinks[0]["relations"]), (&json!("a.md"), &json!(["links"])));
    wiki.submit(owner, change("Move", true, vec![EditInput::moves("b.md", "deep/c.md", Some(number(&b["revision"])))]), &everything)
        .await
        .unwrap();
    assert_eq!(wiki.backlinks(number(&b["id"])).await.unwrap().len(), 1);
    assert_eq!(world.read("b.md").await["path"], "deep/c.md");
}

#[tokio::test]
async fn exchanges_the_paths_of_two_documents_in_one_change() {
    let world = world().await;
    world.write("a.md", "A", None).await.unwrap();
    world.write("b.md", "B", None).await.unwrap();
    let (a, b) = (world.revision("a.md").await, world.revision("b.md").await);
    let swap = vec![EditInput::moves("a.md", "b.md", Some(a)), EditInput::moves("b.md", "a.md", Some(b))];
    world.wiki.submit(&world.owner, change("Swap", true, swap), &everything).await.unwrap();
    assert_eq!(world.read("a.md").await["content"], "B");
}

#[tokio::test]
async fn walks_the_links_in_both_directions() {
    let world = world().await;
    world.write("a.md", "---\ndepends-on: \"[[b]]\"\n---\n", None).await.unwrap();
    world.write("b.md", "[[c]]", None).await.unwrap();
    world.write("c.md", "end", None).await.unwrap();
    let view = View::new(world.wiki.clone(), world.owner.clone(), Vec::new());
    let near = view.neighbors("c", 1).await.unwrap();
    assert_eq!(near.documents.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["c.md", "b.md"]);
    let far = serde_json::to_value(view.neighbors("c", 2).await.unwrap()).unwrap();
    assert!(far["links"].as_array().unwrap().contains(&json!({ "from": "a.md", "relation": "depends-on", "to": "b.md" })));
    // The answer as the screens get it: each document with how far it is.
    assert_eq!(far["documents"][0], json!({ "path": "c.md", "title": "c", "kind": "page", "steps": 0 }));
    // A document that is not in the graph is the center of nothing but itself.
    let graph = world.wiki.graph().await.unwrap();
    assert_eq!(walk(&graph, 999, 3).documents.len(), 0);
}

// ---------------------------------------------------------------------------------------------
// search
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn finds_portuguese_words_in_another_form_without_accents_and_by_tag() {
    let world = world().await;
    let wiki = &world.wiki;
    world.write("liq.md", "---\ntags: [pagamentos]\n---\n# Compensação\nAs liquidações ocorrem à noite.", None).await.unwrap();
    for query in ["liquidação", "liquidacoes", "compensacao", "tag:pagamentos", "tag:pagamentos noite"] {
        assert_eq!(paths(&wiki.search(query, None, &[]).await.unwrap()), ["liq.md"], "{query}");
    }
    assert_eq!(wiki.search("tag:other noite", None, &[]).await.unwrap(), Vec::<Value>::new());
    assert_eq!(wiki.search("'; drop table documents; --", None, &[]).await.unwrap(), Vec::<Value>::new());
}

#[tokio::test]
async fn finds_a_title_from_the_first_letters_as_the_reader_types() {
    let world = world().await;
    let wiki = &world.wiki;
    for (path, content) in [
        ("concepts/Acquirer.md", "---\ntags: [cards]\n---\n# Acquirer\nRoutes a payment."),
        ("retry.md", "# A retry by the acquirer\nThe acquirer contacts the bank."),
        ("body.md", "# Bank\nAccount access. Account access."),
        ("another.md", "# Compensação\nAnother subject."),
    ] {
        world.write(path, content, None).await.unwrap();
    }
    for query in ["ac", " AC ", "acqui", "acquirer", "ac tag:cards", "tag:cards ac"] {
        assert_eq!(paths(&wiki.search(query, Some(1), &[]).await.unwrap()), ["concepts/Acquirer.md"], "{query}");
    }
    assert_eq!(paths(&wiki.search("compensa", None, &[]).await.unwrap()), ["another.md"]);
    assert_eq!(paths(&wiki.search("retry ac", None, &[]).await.unwrap()), ["retry.md"]);
    assert_eq!(paths(&wiki.search("acqui", None, &["concepts/".to_owned()]).await.unwrap()), ["retry.md"]);
    assert!(wiki.search("ac tag:other", None, &[]).await.unwrap().is_empty());
    assert!(wiki.search("ac:* & !missing", None, &[]).await.unwrap().is_empty());
    assert!(wiki.search("a", None, &[]).await.unwrap().iter().all(|hit| hit["path"] != "body.md"));
}

/// The statement of the search of the Node server, as it was there.
const SEARCH_OF_NODE: &str = r#"with q as (select plainto_tsquery('portuguese', $1) || plainto_tsquery('english', $1) || plainto_tsquery('simple', $2) as query)
       select d.path, d.title, d.kind, d.tags, d.current_revision_id as revision,
         case when $1 = '' or d.kind in ('image', 'file') then '' else ts_headline('portuguese', left(r.content, 100000), q.query,
           'StartSel=' || chr(1) || ', StopSel=' || chr(2) || ', MaxFragments=2, MaxWords=24, MinWords=8, FragmentDelimiter=" … "') end as snippet
       from documents d cross join q join revisions r on r.id = d.current_revision_id
       where not d.deleted and d.tags @> $3::text[] and ($1 = '' or d.search @@ q.query)
         and not exists (select 1 from unnest($5::text[]) h where starts_with(d.path_key, h))
       order by case when $1 = '' then 0 else ts_rank(d.search, q.query) end desc, d.title limit $4"#;

#[tokio::test]
async fn searches_as_the_statement_of_the_node_server_does_with_words_with_tags_and_with_neither() {
    // The Rust server writes the statement in two ways, with words and without, so that
    // PostgreSQL may read the index of the words. The answers are the ones of the one statement.
    let world = world().await;
    let wiki = &world.wiki;
    let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
    for (path, content) in [
        ("liq.md", "---\ntags: [pagamentos, noite]\n---\n# Compensação\nAs liquidações ocorrem à noite, the settlement of payments."),
        ("staff/Pay.md", "---\ntags: [pagamentos]\n---\n# Pay\nThe settlement of salaries is at night. Payments."),
        ("notes/The.md", "# The\nThe and of a."),
        ("notes/Payments.md", "# Payments\nPayments, payments and more payments settle."),
        ("notes/Other.md", "# Payments\nA second page with the same title: payment."),
        ("flow.mmd", "flowchart LR\n  payments --> settlement\n"),
        ("pictures/payments.png", pixel),
    ] {
        world.write(path, content, None).await.unwrap();
    }
    let gone = world.revision("notes/Other.md").await;
    world.write("notes/Gone.md", "# Gone\nPayments that were.", None).await.unwrap();
    let last = world.revision("notes/Gone.md").await;
    wiki.submit(&world.owner, change("Remove", true, vec![EditInput::delete("notes/Gone.md", Some(last))]), &everything).await.unwrap();
    assert!(gone > 0);
    // The old search for "payment" missed the image: its title has only the plural.
    // The prefix now finds it too, after full-word title hits and before body hits.
    assert_eq!(
        paths(&wiki.search("payment", None, &[]).await.unwrap()),
        ["notes/Payments.md", "notes/Other.md", "pictures/payments.png", "liq.md", "staff/Pay.md", "flow.mmd"]
    );
    let mut asked = 0;
    for query in [
        "payments",
        "settlement",
        "liquidação",
        "liquidacoes",
        "noite",
        "the",
        "the of a",
        "tag:pagamentos",
        "tag:pagamentos noite",
        "tag:pagamentos tag:noite",
        "tag:none",
        "tag:pagamentos the",
        "payments settlement",
        "PAYMENTS",
        "  payments  ",
        "flowchart",
        "gone",
        "nothing-like-this",
        "'; drop table documents; --",
        "pay:* & !x",
        "tag:",
        "ção",
        "🙂",
    ] {
        for hidden in [vec![], vec!["staff/".to_owned()], vec!["staff/".to_owned(), "notes/".to_owned(), "liq.md".to_owned()]] {
            for limit in [None, Some(1), Some(2), Some(50), Some(0), Some(500)] {
                // What `Wiki::search` reads of the words.
                let tags: Vec<&str> =
                    query.split_whitespace().filter_map(|word| word.strip_prefix("tag:")).filter(|tag| !tag.is_empty()).collect();
                let rest: Vec<&str> = query.split_whitespace().filter(|word| word.strip_prefix("tag:").is_none_or(str::is_empty)).collect();
                let words = rest.join(" ");
                let found = wiki.search(query, limit, &hidden).await.unwrap();
                if words.is_empty() && tags.is_empty() {
                    assert_eq!(found, Vec::<Value>::new(), "{query}");
                    continue;
                }
                let expected = world
                    .kit
                    .db()
                    .json(SEARCH_OF_NODE, &[&words, &lonely_wiki_core::fold(&words), &tags, &limit.unwrap_or(20).clamp(1, 50), &hidden])
                    .await
                    .unwrap();
                assert_eq!(found, expected, "{query:?} with {hidden:?} closed and at most {limit:?}");
                asked += 1;
            }
        }
    }
    assert!(asked > 300, "{asked}");
    // Some of them found something, in each of the two ways.
    assert_eq!(paths(&wiki.search("payments", None, &[]).await.unwrap()).len(), 6);
    assert_eq!(paths(&wiki.search("tag:pagamentos", None, &["staff/".to_owned()]).await.unwrap()), ["liq.md"]);
}

// ---------------------------------------------------------------------------------------------
// proposals
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn changes_nothing_until_a_person_approves() {
    let world = world().await;
    let (wiki, owner, agent) = (&world.wiki, &world.owner, &world.agent);
    let Saved { id, status, .. } = world.propose("new.md", "[[nowhere]]", false, None).await.unwrap();
    assert_eq!(status, "proposed");
    assert_eq!(wiki.list().await.unwrap(), Vec::<Value>::new());
    assert_eq!(wiki.change(id, &everything).await.unwrap().edits[0].warnings.len(), 1);
    assert!(words(wiki.approve(agent, id, "", &everything).await).contains("needs the role"));
    wiki.approve(owner, id, "Good", &everything).await.unwrap();
    let revision = wiki.history(world.id("new.md").await).await.unwrap().remove(0);
    assert_eq!(
        (&revision["author"], &revision["author_kind"], &revision["approved_by"]),
        (&json!("claude"), &json!("agent"), &json!("ana"))
    );
    assert!(words(wiki.approve(owner, id, "", &everything).await).contains("not waiting"));
}

#[tokio::test]
async fn lets_an_agent_publish_only_in_its_folders() {
    let world = world().await;
    assert!(words(world.propose("new.md", "x", true, None).await).contains("only under drafts/"));
    assert!(words(world.propose("draftsx/new.md", "x", true, None).await).contains("only under"));
    assert_eq!(world.propose("drafts/new.md", "x", true, None).await.unwrap().status, "published");
    let revision = world.revision("drafts/new.md").await;
    let out = vec![EditInput::moves("drafts/new.md", "home.md", Some(revision))];
    assert!(words(world.wiki.submit(&world.agent, change("Out", true, out), &everything).await).contains("only under"));
}

#[tokio::test]
async fn does_not_publish_a_proposal_whose_page_changed_meanwhile() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", "one", None).await.unwrap();
    let revision = world.revision("a.md").await;
    let id = world.propose("a.md", "agent", false, Some(revision)).await.unwrap().id;
    world.write("a.md", "person", Some(revision)).await.unwrap();
    assert!(words(wiki.approve(owner, id, "", &everything).await).contains("changed since"));
    assert_eq!(wiki.change(id, &everything).await.unwrap().change["status"], "proposed");
    wiki.reject(owner, id, "Too late").await.unwrap();
    let decided = wiki.change(id, &everything).await.unwrap().change;
    assert_eq!((&decided["status"], &decided["note"]), (&json!("rejected"), &json!("Too late")));
}

#[tokio::test]
async fn gives_no_agent_the_right_to_decide_and_refuses_a_revoked_token() {
    let world = world().await;
    let principals = world.kit.principals();
    let new =
        |name: &str, role: Role| NewPrincipal { name: name.to_owned(), kind: Kind::Agent, role, publish_under: Vec::new(), email: None };
    assert!(words(principals.create(&new("x", Role::Editor)).await).contains("reads or proposes"));
    let made = principals.create(&new("y", Role::Reader)).await.unwrap();
    assert_eq!(principals.by_token(&made.token).await.unwrap().map(|found| found.name).as_deref(), Some("y"));
    principals.revoke(made.principal.id).await.unwrap();
    assert!(principals.by_token(&made.token).await.unwrap().is_none());
}

// ---------------------------------------------------------------------------------------------
// What the tests of the Node server left out: each refusal, and each statement.
// ---------------------------------------------------------------------------------------------

#[tokio::test]
async fn refuses_a_change_that_is_not_one() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    let (reader, _) = world.kit.create("rui", Kind::Person, Role::Reader, None).await;
    let one = || vec![EditInput::write("a.md", "x", None)];

    // The role is asked before anything is read.
    assert_eq!(
        refused(wiki.submit(&reader, change("", true, Vec::new()), &everything).await),
        (403, "This needs the role proposer; rui has the role reader.".to_owned())
    );
    let message = (400, "A change needs a message of 1 to 2,000 characters.".to_owned());
    assert_eq!(refused(wiki.submit(owner, change(" \n\t ", true, one()), &everything).await), message);
    assert_eq!(refused(wiki.submit(owner, change(&"m".repeat(2001), true, one()), &everything).await), message);
    // The length is counted as JavaScript counts it, after the spaces around are dropped.
    wiki.submit(owner, change(&format!("  {}  ", "m".repeat(2000)), false, one()), &everything).await.unwrap();
    assert_eq!(refused(wiki.submit(owner, change(&"😀".repeat(1001), true, one()), &everything).await), message);

    let count = (400, "A change has 1 to 100 edits.".to_owned());
    assert_eq!(refused(wiki.submit(owner, change("x", true, Vec::new()), &everything).await), count);
    assert_eq!(refused(wiki.check(Vec::new(), &everything).await), count);
    let many = |most: usize| (0..most).map(|at| EditInput::write(&format!("p{at}.md"), "x", None)).collect::<Vec<_>>();
    assert_eq!(refused(wiki.check(many(101), &everything).await), count);
    assert_eq!(wiki.check(many(100), &everything).await.unwrap().len(), 100);

    for (path, problem) in [
        ("", "The path is empty."),
        ("  /  ", "The path is empty."),
        ("../x.md", "The path `../x.md` has an empty part, or one that starts or ends with a dot or a space."),
        ("a/b?.md", "The path `a/b?.md` has a character that is not allowed: \\ : * ? \" < > | [ ] # ^"),
        ("notes", "The path `notes` needs an extension of a known kind, such as .md, .lcl, .excalidraw, .drawio, .bpmn or .mmd."),
    ] {
        assert_eq!(refused(wiki.check(vec![EditInput::write(path, "x", None)], &everything).await), (400, problem.to_owned()), "{path}");
        assert_eq!(refused(wiki.check(vec![EditInput::moves("a.md", path, None)], &everything).await), (400, problem.to_owned()), "{path}");
    }
    let long = format!("{}.md", "a".repeat(400));
    assert!(words(wiki.check(vec![EditInput::write(&long, "x", None)], &everything).await).starts_with("The path is longer than"));

    // Two spellings of a path are one path, and the path is named as it was read.
    let twice = vec![EditInput::write("/Nota.md", "x", None), EditInput::delete(" nota.md ", None)];
    assert_eq!(refused(wiki.check(twice, &everything).await), (400, "The change edits `nota.md` twice.".to_owned()));
    let neither = EditInput { action: Action::Write, path: "a.md".to_owned(), new_path: None, content: None, base_revision: None };
    assert_eq!(
        refused(wiki.check(vec![neither], &everything).await),
        (400, "The edit of `a.md` has neither content nor a new path.".to_owned())
    );
    // A number that the database does not hold names no revision, and is refused after every path was read.
    let far = EditInput { base_revision: Some(99_999_999_999), ..EditInput::write("a.md", "x", None) };
    assert_eq!(
        refused(wiki.check(vec![far.clone()], &everything).await),
        (400, "A number of the request is outside what the wiki holds.".to_owned())
    );
    assert_eq!(refused(wiki.check(vec![far, EditInput::write("?.md", "x", None)], &everything).await).0, 400);
}

#[tokio::test]
async fn says_what_each_edit_does_and_what_stops_it() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", "one", None).await.unwrap();
    world.write("b.md", "two", None).await.unwrap();
    let (a, b) = (world.revision("a.md").await, world.revision("b.md").await);

    let reports = wiki
        .check(
            vec![
                EditInput::write("new.md", "[[a]] and [[nowhere]] and [[a]]", None),
                EditInput::write("a.md", "one", Some(a)),
                EditInput::write("A.md", "ONE", Some(a)),
                EditInput::moves("b.md", "deep/b.md", Some(b)),
            ],
            &everything,
        )
        .await;
    // Two edits of one document are refused before anything is looked at.
    assert_eq!(refused(reports), (400, "The change edits `A.md` twice.".to_owned()));

    let reports = wiki
        .check(
            vec![
                EditInput::write("new.md", "[[a]] and [[nowhere]]", None),
                EditInput::write("a.md", "one", Some(a)),
                EditInput::moves("b.md", "deep/b.md", Some(b)),
                EditInput::delete("gone.md", None),
                EditInput::moves("absent.md", "there.md", None),
                EditInput::write("late.md", "x", Some(a)),
            ],
            &everything,
        )
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&reports).unwrap(),
        json!([
            { "path": "new.md", "problems": [], "warnings": ["`[[nowhere]]` names no document, or more than one."], "does": "create" },
            { "path": "a.md", "problems": [], "warnings": [], "does": "nothing" },
            { "path": "deep/b.md", "problems": [], "warnings": [], "does": "move" },
            { "path": "gone.md", "problems": ["There is no document at `gone.md`."], "warnings": [], "does": "delete" },
            { "path": "there.md", "problems": ["There is no document at `absent.md`."], "warnings": [], "does": "create" },
            { "path": "late.md", "problems": ["There is no document at `late.md`."], "warnings": [], "does": "create" },
        ])
    );
    assert_eq!(reports[1].does, Does::Nothing);

    // A write with the content that the wiki has is nothing, also without the revision that was read.
    let same = wiki.check(vec![EditInput::write("a.md", "one", None)], &everything).await.unwrap();
    assert_eq!(same[0].does, Does::Nothing);
    assert_eq!(
        refused(wiki.submit(owner, change("Again", true, vec![EditInput::write("a.md", "one", Some(a))]), &everything).await),
        (409, "Nothing changes: the wiki already has this content.".to_owned())
    );
    // The same content under another spelling of the path renames the document.
    let renamed = wiki.check(vec![EditInput::write("A.md", "one", Some(a))], &everything).await.unwrap();
    assert_eq!((renamed[0].does, renamed[0].path.as_str()), (Does::Edit, "A.md"));

    // Two documents at one path, and a conflict with the number of the revision that is there now.
    world.write("a.md", "two", Some(a)).await.unwrap();
    let now = world.revision("a.md").await;
    let reports = wiki
        .check(
            vec![
                EditInput::write("a.md", "three", Some(a)),
                EditInput::moves("b.md", "a.md", Some(b)),
                EditInput::write("c.md", "x", None),
            ],
            &everything,
        )
        .await
        .unwrap();
    assert_eq!(
        serde_json::to_value(&reports).unwrap(),
        json!([
            {
                "path": "a.md",
                "problems": [
                    format!("`a.md` changed since the revision {a}; it is now at {now}, and the two versions change the same place. Read it again and redo the edit."),
                    "Another document is at `a.md`.",
                ],
                "warnings": [],
                "does": "edit",
                "conflict": now,
            },
            { "path": "a.md", "problems": ["Another document is at `a.md`."], "warnings": [], "does": "move" },
            { "path": "c.md", "problems": [], "warnings": [], "does": "create" },
        ])
    );
    assert_eq!(
        serde_json::to_value(wiki.check(vec![EditInput::write("a.md", "three", None)], &everything).await.unwrap()).unwrap(),
        json!([{ "path": "a.md", "problems": [format!("`a.md` exists. Read it, and send its revision {now} as the base.")], "warnings": [], "does": "edit" }])
    );
    // A base of another document, and a base that is a deletion, are not joined.
    let other = wiki.check(vec![EditInput::write("a.md", "three", Some(b))], &everything).await.unwrap();
    assert_eq!(other[0].conflict, Some(now));

    // What the wiki refuses is answered with the report of each edit that has a problem.
    let error = wiki
        .submit(
            owner,
            change("Both", true, vec![EditInput::write("ok.md", "fine", None), EditInput::write("a.md", "three", None)]),
            &everything,
        )
        .await
        .unwrap_err();
    assert_eq!(error.status(), 422);
    let problem = format!("`a.md` exists. Read it, and send its revision {now} as the base.");
    assert_eq!(
        error.body(),
        json!({ "error": format!("a.md: {problem}"), "details": [{ "path": "a.md", "problems": [problem], "warnings": [], "does": "edit" }] })
    );
}

#[tokio::test]
async fn joins_a_move_with_a_content_that_changed_and_says_which_paths_were_joined() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("a.md", BASE, None).await.unwrap();
    let first = world.revision("a.md").await;
    world.write("a.md", &BASE.replace("one", "ONE"), Some(first)).await.unwrap();
    // An edit that brings the content its author read keeps what is there now.
    let report = wiki.check(vec![EditInput::write("a.md", BASE, Some(first))], &everything).await.unwrap().remove(0);
    assert_eq!((report.does, report.merged, report.conflict), (Does::Nothing, true, None));
    assert_eq!(
        serde_json::to_value(&report).unwrap(),
        json!({ "path": "a.md", "problems": [], "warnings": [], "does": "nothing", "merged": true })
    );
    // Two texts that change other lines are joined, and the change says so.
    let saved = wiki
        .submit(owner, change("Join", true, vec![EditInput::write("a.md", &BASE.replace("five", "FIVE"), Some(first))]), &everything)
        .await
        .unwrap();
    assert_eq!(serde_json::to_value(&saved).unwrap(), json!({ "id": saved.id, "status": "published", "merged": ["a.md"] }));
    assert_eq!(world.read("a.md").await["content"], "ONE\ntwo\nthree\nfour\nFIVE\n");
    // The same lines are for a person to join.
    let both = wiki.check(vec![EditInput::write("a.md", &BASE.replace("one", "1"), Some(first))], &everything).await.unwrap().remove(0);
    assert_eq!(both.conflict, Some(world.revision("a.md").await));
    assert!(!both.merged);
}

#[tokio::test]
async fn lets_only_who_may_publish_and_only_a_person_decide() {
    let world = world().await;
    let (wiki, owner, agent) = (&world.wiki, &world.owner, &world.agent);
    let (proposer, _) = world.kit.create("rui", Kind::Person, Role::Proposer, None).await;
    let (editor, _) = world.kit.create("eva", Kind::Person, Role::Editor, None).await;
    let one = |path: &str| vec![EditInput::write(path, "x", None)];

    assert_eq!(
        refused(wiki.submit(&proposer, change("x", true, one("a.md")), &everything).await),
        (403, "rui may publish nowhere without a review. Propose the change instead.".to_owned())
    );
    assert_eq!(
        refused(wiki.submit(agent, change("x", true, one("a.md")), &everything).await),
        (403, "claude may publish only under drafts/. Propose the change instead.".to_owned())
    );
    // Where only some people change a document, the others propose, whatever their role.
    let mut kept = editor.clone();
    kept.protected = vec!["rules/".to_owned(), "home.md".to_owned()];
    assert_eq!(
        refused(
            wiki.submit(
                &kept,
                change("x", true, vec![EditInput::write("a.md", "x", None), EditInput::write("Rules/Pay.md", "x", None)]),
                &everything
            )
            .await
        ),
        (403, "Only some people change `Rules/Pay.md`. Propose the change instead.".to_owned())
    );
    assert_eq!(
        refused(wiki.submit(&kept, change("x", true, one("Home.md")), &everything).await),
        (403, "Only some people change `Home.md`. Propose the change instead.".to_owned())
    );
    // The right to publish is asked before the content is refused, and after an edit that does nothing is left out.
    assert_eq!(refused(wiki.submit(&proposer, change("x", true, one("bad.excalidraw")), &everything).await).0, 403);
    assert_eq!(refused(wiki.submit(&proposer, change("x", false, one("bad.excalidraw")), &everything).await).0, 422);

    assert!(may_publish(&editor, &["anything.md"]));
    assert!(may_publish(&editor, &[]));
    assert!(!may_publish(&kept, &["rules/x.md"]));
    assert!(may_publish(agent, &["drafts/a.md", "Drafts/deep/b.md"]));
    assert!(!may_publish(agent, &["drafts/a.md", "b.md"]));
    assert!(!may_publish(agent, &[]));
    assert!(!may_publish(&proposer, &["drafts/a.md"]));

    let id = wiki.submit(&kept, change("x", false, one("rules/pay.md")), &everything).await.unwrap().id;
    // An agent never decides, even one that a hand gave the role of an editor.
    let mut machine = agent.clone();
    machine.role = Role::Editor;
    let agent_decides = (403, "A person decides a proposal, not an agent.".to_owned());
    assert_eq!(refused(wiki.approve(&machine, id, "", &everything).await), agent_decides);
    assert_eq!(refused(wiki.reject(&machine, id, "").await), agent_decides);
    assert_eq!(refused(wiki.reject(&proposer, id, "").await), (403, "This needs the role editor; rui has the role proposer.".to_owned()));
    // Whoever approves is one of those who change every document of the change.
    assert_eq!(
        refused(wiki.approve(&kept, id, "", &everything).await),
        (403, "Only some people change `rules/pay.md`. One of them decides.".to_owned())
    );
    assert_eq!(wiki.change(id, &everything).await.unwrap().change["status"], "proposed", "a refusal publishes nothing");
    wiki.approve(owner, id, "  Fine  ", &everything).await.unwrap();
    assert_eq!(wiki.change(id, &everything).await.unwrap().change["note"], "Fine");
    let decided = (409, format!("The change {id} is not waiting for a decision."));
    assert_eq!(refused(wiki.reject(owner, id, "").await), decided);
    assert_eq!(refused(wiki.approve(owner, id, "", &everything).await), decided);
    assert_eq!(refused(wiki.approve(owner, 999, "", &everything).await), (409, "The change 999 is not waiting for a decision.".to_owned()));

    // A proposal that moves a document out of the folder is decided by who changes it where it is now.
    let rule = wiki.submit(owner, change("x", true, one("rules/old.md")), &everything).await.unwrap();
    assert_eq!(rule.status, "published");
    let old = world.revision("rules/old.md").await;
    let moved = wiki
        .submit(&kept, change("x", false, vec![EditInput::moves("rules/old.md", "open/old.md", Some(old))]), &everything)
        .await
        .unwrap();
    assert_eq!(
        refused(wiki.approve(&kept, moved.id, "", &everything).await),
        (403, "Only some people change `rules/old.md`. One of them decides.".to_owned())
    );
}

#[tokio::test]
async fn answers_what_is_not_there_as_what_does_not_exist() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    assert_eq!(refused(wiki.read("nothing.md").await), (404, "There is no document at `nothing.md`.".to_owned()));
    assert_eq!(refused(wiki.revision(7).await), (404, "There is no revision 7.".to_owned()));
    assert_eq!(refused(wiki.restore(owner, 7, &everything).await), (404, "There is no revision 7.".to_owned()));
    assert_eq!(refused(wiki.change(7, &everything).await), (404, "There is no change 7.".to_owned()));
    assert_eq!(
        refused(wiki.move_to_storage().await),
        (409, "The wiki has no storage of files. Set FILES_URL, FILES_KEY_ID and FILES_SECRET.".to_owned())
    );

    world.write("a.md", "one", None).await.unwrap();
    let first = world.revision("a.md").await;
    let removed = wiki.submit(owner, change("Remove", true, vec![EditInput::delete("a.md", Some(first))]), &everything).await.unwrap();
    let deletion = world.revision("a.md").await;
    assert_eq!(
        refused(wiki.restore(owner, deletion, &everything).await),
        (400, "This revision is a deletion. Restore the one before it.".to_owned())
    );
    // A change is not there for whoever may see none of its edits.
    assert_eq!(refused(wiki.change(removed.id, &|_| false).await), (404, format!("There is no change {}.", removed.id)));
    // A deletion keeps the title and the content that it removed.
    let gone = wiki.revision(deletion).await.unwrap();
    assert_eq!(
        (&gone["action"], &gone["content"], &gone["title"], &gone["current"]),
        (&json!("delete"), &json!("one"), &json!("a"), &json!(false))
    );
    let view = wiki.change(removed.id, &everything).await.unwrap();
    assert_eq!(
        serde_json::to_value(&view.edits).unwrap(),
        json!([{
            "id": view.edits[0].id, "action": "delete", "path": "a.md", "new_path": null, "base_revision_id": first, "kind": "page",
            "before": "one", "after": null, "merged": false, "problems": [], "warnings": [],
        }])
    );
    // A path that was deleted continues its history under the same document.
    let id = world.id("a.md").await;
    world.write("A.md", "again", None).await.unwrap();
    assert_eq!(world.id("a.md").await, id);
    assert_eq!(world.read("a.md").await["path"], "A.md");
}

#[tokio::test]
async fn reads_a_document_by_the_path_it_had_and_without_its_extension() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    world.write("notes/Plan.md", "# The plan\n", None).await.unwrap();
    world.write("notes/Plan", "x", None).await.unwrap_err();
    let plan = world.read("notes/plan").await;
    assert_eq!(
        plan,
        json!({
            "id": plan["id"], "path": "notes/Plan.md", "kind": "page", "title": "The plan", "tags": [], "deleted": false,
            "revision": plan["revision"], "review_on": null, "content": "# The plan\n", "updated_at": plan["updated_at"],
            "author": "ana", "message": "Write notes/Plan.md",
        })
    );
    wiki.submit(
        owner,
        change("Move", true, vec![EditInput::moves("notes/Plan.md", "Plan.md", Some(number(&plan["revision"])))]),
        &everything,
    )
    .await
    .unwrap();
    wiki.submit(
        owner,
        change("Move", true, vec![EditInput::moves("Plan.md", "old/Plan.md", Some(world.revision("Plan.md").await))]),
        &everything,
    )
    .await
    .unwrap();
    // The path it had first, and the one in the middle, find it where it is now.
    assert_eq!(world.read("notes/Plan.md").await["path"], "old/Plan.md");
    assert_eq!(world.read("Plan.md").await["path"], "old/Plan.md");
    // A path that it had is not found under another case.
    assert_eq!(refused(wiki.read("notes/plan.md").await).0, 404);
    // A new document at a path that another had answers there.
    world.write("notes/Plan.md", "# Another\n", None).await.unwrap();
    assert_eq!(world.read("notes/Plan.md").await["title"], "Another");

    let list = wiki.list().await.unwrap();
    assert_eq!(paths(&list), ["notes/Plan.md", "old/Plan.md"]);
    assert_eq!(
        list[1],
        json!({
            "id": plan["id"], "path": "old/Plan.md", "kind": "page", "title": "The plan", "tags": [],
            "current_revision_id": list[1]["current_revision_id"], "updated_at": list[1]["updated_at"], "author": "ana",
        })
    );
    let history = wiki.history(number(&plan["id"])).await.unwrap();
    assert_eq!(paths(&history), ["old/Plan.md", "Plan.md", "notes/Plan.md"]);
    assert_eq!(
        history[2],
        json!({
            "id": plan["revision"], "action": "write", "path": "notes/Plan.md", "title": "The plan", "created_at": history[2]["created_at"],
            "change": history[2]["change"], "message": "Write notes/Plan.md", "author": "ana", "author_kind": "person", "approved_by": null,
        })
    );
    let revision = wiki.revision(number(&plan["revision"])).await.unwrap();
    assert_eq!(
        revision,
        json!({
            "id": plan["revision"], "document_id": plan["id"], "document_path": "old/Plan.md", "action": "write", "path": "notes/Plan.md",
            "kind": "page", "title": "The plan", "content": "# The plan\n", "created_at": revision["created_at"],
            "message": "Write notes/Plan.md", "author": "ana", "current": false,
        })
    );
    let after = wiki.revisions_after(number(&plan["revision"])).await.unwrap();
    assert_eq!(after.len(), 3);
    assert_eq!(
        after[0],
        json!({
            "id": after[0]["id"], "action": "write", "path": "Plan.md", "kind": "page", "content": "# The plan\n", "created_at": after[0]["created_at"],
            "change": after[0]["change"], "message": "Move", "author": "ana", "approved_by": null, "before": "notes/Plan.md",
        })
    );
    assert_eq!(after[2]["before"], Value::Null, "the first version of a document has no path before");

    let contents = wiki.contents().await.unwrap();
    assert_eq!(
        contents.iter().map(|one| (one.path.as_str(), one.kind.as_str(), one.content.as_str())).collect::<Vec<_>>(),
        [("notes/Plan.md", "page", "# Another\n"), ("old/Plan.md", "page", "# The plan\n")]
    );
}

#[tokio::test]
async fn gives_the_links_of_the_graph_in_the_order_of_their_documents_and_their_relations() {
    let world = world().await;
    let wiki = &world.wiki;
    // The links are written in another order than the one they are told in: the last
    // document first, and the first document links last.
    world.write("c.md", "# C\n", None).await.unwrap();
    world.write("b.md", "[[c]]\n", None).await.unwrap();
    world.write("a.md", "---\nUses: \"[[c]]\"\ndepends-on: \"[[b]]\"\n---\n[[c]] and ![[c]] and [[b]]\n", None).await.unwrap();
    let c = world.read("c.md").await;
    world.write("c.md", "# C\n\n[[a]] and [[b]]\n", Some(number(&c["revision"]))).await.unwrap();
    let (a, b, c) = (number(&world.read("a.md").await["id"]), number(&world.read("b.md").await["id"]), number(&c["id"]));
    assert!(c < b && b < a);
    let told: Vec<(i32, i32, String)> =
        wiki.graph().await.unwrap().edges.into_iter().map(|edge| (edge.from, edge.to, edge.relation)).collect();
    let link = |from: i32, to: i32, relation: &str| (from, to, relation.to_owned());
    // By the number of the document that links, then of the one that is linked, then by the
    // relation, a capital before every small letter: the order of the bytes, which is the
    // same in every database.
    assert_eq!(
        told,
        [
            link(c, b, "links"),
            link(c, a, "links"),
            link(b, c, "links"),
            link(a, c, "Uses"),
            link(a, c, "embeds"),
            link(a, c, "links"),
            link(a, b, "depends-on"),
            link(a, b, "links"),
        ]
    );
    // The graph that the wiki of a server keeps has the same order.
    assert_eq!(wiki.live_graph().await.unwrap().edges, wiki.graph().await.unwrap().edges);
}

#[tokio::test]
async fn lists_the_links_the_graph_and_what_the_wiki_lacks() {
    let world = world().await;
    let wiki = &world.wiki;
    world
        .write(
            "a.md",
            "---\ndepends-on: \"[[b]]\"\nreview: 2020-01-31\n---\n[[b]] and [[b|again]] and [[nowhere]] and ![[d.excalidraw]]\n",
            None,
        )
        .await
        .unwrap();
    world.write("b.md", "[[a]] and [[b]]", None).await.unwrap();
    world.write("d.excalidraw", &drawing("one"), None).await.unwrap();
    world.write("templates/Note.md", "# A note\n", None).await.unwrap();
    world.write("secret/s.md", "[[nowhere]] and [[lost]] and [[b]]", None).await.unwrap();
    let (a, b) = (world.read("a.md").await, world.read("b.md").await);
    assert_eq!(a["review_on"], "2020-01-31");

    // The links of the text come first, then the relations of the front matter.
    let outgoing = wiki.outgoing(number(&a["id"])).await.unwrap();
    let d = world.read("d.excalidraw").await;
    assert_eq!(
        outgoing,
        [
            json!({ "target": "b", "relation": "links", "path": "b.md", "title": "b", "kind": "page", "revision": b["revision"] }),
            json!({ "target": "nowhere", "relation": "links", "path": null, "title": null, "kind": null, "revision": null }),
            json!({ "target": "d.excalidraw", "relation": "embeds", "path": "d.excalidraw", "title": "d", "kind": "excalidraw", "revision": d["revision"] }),
            json!({ "target": "b", "relation": "depends-on", "path": "b.md", "title": "b", "kind": "page", "revision": b["revision"] }),
        ]
    );
    // A document does not link itself back, and the relations of one source come together.
    assert_eq!(
        wiki.backlinks(number(&b["id"])).await.unwrap(),
        [
            json!({ "path": "a.md", "title": "a", "kind": "page", "relations": ["depends-on", "links"] }),
            json!({ "path": "secret/s.md", "title": "s", "kind": "page", "relations": ["links"] })
        ]
    );

    let graph = serde_json::to_value(wiki.graph().await.unwrap()).unwrap();
    assert_eq!(graph["nodes"].as_array().unwrap().len(), 5);
    assert_eq!(graph["nodes"][0], json!({ "id": a["id"], "path": "a.md", "title": "a", "kind": "page" }));
    // In the order of the documents, as they were written here, and then of the relation.
    let edge = |from: &Value, to: &Value, relation: &str| json!({ "from": from, "to": to, "relation": relation });
    let (d, s) = (d["id"].clone(), world.read("secret/s.md").await["id"].clone());
    assert_eq!(
        graph["edges"],
        json!([
            edge(&a["id"], &b["id"], "depends-on"),
            edge(&a["id"], &b["id"], "links"),
            edge(&a["id"], &d, "embeds"),
            edge(&b["id"], &a["id"], "links"),
            edge(&s, &b["id"], "links"),
        ])
    );

    let upkeep = serde_json::to_value(wiki.upkeep(&[]).await.unwrap()).unwrap();
    assert_eq!(
        upkeep["missing"],
        json!([
            { "target": "nowhere", "wanted_by": 2, "sources": ["a.md", "secret/s.md"] },
            { "target": "lost", "wanted_by": 1, "sources": ["secret/s.md"] },
        ])
    );
    // A template is copied, not read, so nobody is asked to link it.
    assert_eq!(upkeep["unlinked"], json!([{ "path": "secret/s.md", "title": "s", "kind": "page" }]));
    assert_eq!(upkeep["review"].as_array().unwrap().len(), 1);
    assert_eq!(
        (&upkeep["review"][0]["path"], &upkeep["review"][0]["title"], &upkeep["review"][0]["review_on"]),
        (&json!("a.md"), &json!("a"), &json!("2020-01-31"))
    );
    assert!(upkeep["review"][0]["days"].as_i64().unwrap() < -2000);
    assert_eq!(upkeep["old"], json!([]));
    assert_eq!(upkeep.as_object().unwrap().keys().collect::<Vec<_>>(), ["missing", "unlinked", "review", "old"]);

    // What is hidden from a reader is not counted, and is not named.
    let hidden = ["secret/".to_owned()];
    let upkeep = serde_json::to_value(wiki.upkeep(&hidden).await.unwrap()).unwrap();
    assert_eq!(upkeep["missing"], json!([{ "target": "nowhere", "wanted_by": 1, "sources": ["a.md"] }]));
    assert_eq!(upkeep["unlinked"], json!([]));
    let hidden = ["a.md".to_owned(), "secret/".to_owned()];
    let upkeep = serde_json::to_value(wiki.upkeep(&hidden).await.unwrap()).unwrap();
    assert_eq!(upkeep["review"], json!([]));
    assert_eq!(
        upkeep["unlinked"],
        json!([{ "path": "b.md", "title": "b", "kind": "page" }, { "path": "d.excalidraw", "title": "d", "kind": "excalidraw" }])
    );

    // What nobody changed in a year, and that no day of review covers.
    world
        .kit
        .db()
        .execute("update revisions set created_at = now() - interval '400 days' where path in ('b.md', 'a.md', 'templates/Note.md')", &[])
        .await
        .unwrap();
    let upkeep = serde_json::to_value(wiki.upkeep(&[]).await.unwrap()).unwrap();
    assert_eq!(upkeep["old"], json!([{ "path": "b.md", "title": "b", "kind": "page", "days": 400 }]));
}

#[tokio::test]
async fn searches_with_a_limit_a_passage_and_what_is_hidden() {
    let world = world().await;
    let wiki = &world.wiki;
    for at in 0..60 {
        world.write(&format!("many/p{at:02}.md"), &format!("# Page {at:02}\nThe settlement of cards.\n"), None).await.unwrap();
    }
    world.write("secret/s.md", "---\ntags: [money]\n---\nThe settlement of the secret.\n", None).await.unwrap();
    world.write("pic.png", "aGVsbG8=", None).await.unwrap_err();

    assert_eq!(wiki.search("settlement", None, &[]).await.unwrap().len(), 20);
    assert_eq!(wiki.search("settlement", Some(0), &[]).await.unwrap().len(), 1);
    assert_eq!(wiki.search("settlement", Some(-5), &[]).await.unwrap().len(), 1);
    assert_eq!(wiki.search("settlement", Some(500), &[]).await.unwrap().len(), 50);
    assert_eq!(wiki.search("   ", None, &[]).await.unwrap().len(), 0);
    assert_eq!(wiki.search("settlement tag:none", None, &[]).await.unwrap().len(), 0);

    let found = wiki.search("secret tag:money", None, &[]).await.unwrap();
    assert_eq!(
        found,
        [json!({
            "path": "secret/s.md", "title": "s", "kind": "page", "tags": ["money"], "revision": found[0]["revision"],
            "snippet": "tags: [money]\n---\nThe settlement of the \u{1}secret\u{2}",
        })]
    );
    // Only a tag: every document that has it, with no passage.
    assert_eq!(wiki.search("tag:money", None, &[]).await.unwrap()[0]["snippet"], "");
    assert_eq!(wiki.search("secret", None, &["secret/".to_owned()]).await.unwrap().len(), 0);
    assert_eq!(wiki.search("secret", None, &["other/".to_owned()]).await.unwrap().len(), 1);

    // The documents close to a text: not the one that is written, not a template, not what is hidden.
    world.write("templates/T.md", "The settlement of cards.\n", None).await.unwrap();
    let text = "The settlement of cards is final.";
    assert_eq!(wiki.related(text, "many/p00.md", None, &[]).await.unwrap().len(), 6);
    assert_eq!(wiki.related(text, "many/p00.md", Some(0), &[]).await.unwrap().len(), 1);
    assert_eq!(wiki.related(text, "many/p00.md", Some(99), &[]).await.unwrap().len(), 20);
    assert_eq!(wiki.related("the of and", "x.md", None, &[]).await.unwrap().len(), 0);
    let close = wiki.related("the secret", "x.md", None, &[]).await.unwrap();
    assert_eq!(paths(&close), ["secret/s.md"]);
    assert_eq!(close[0]["snippet"], "settlement of the \u{1}secret\u{2}", "the properties of the page are not a passage");
    assert_eq!(wiki.related("the secret", "Secret/S.md", None, &[]).await.unwrap().len(), 0);
    assert_eq!(wiki.related("the secret", "x.md", None, &["secret/".to_owned()]).await.unwrap().len(), 0);
    assert!(!paths(&wiki.related(text, "x.md", Some(20), &[]).await.unwrap()).iter().any(|path| path.starts_with("templates/")));
}

#[tokio::test]
async fn lists_the_changes_and_the_news_as_a_reader_may_see_them() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    let open = |path: &str| !path.starts_with("secret/");
    world.write("a.md", "# First title\n", None).await.unwrap();
    let both = vec![EditInput::write("b.md", "b", None), EditInput::write("secret/s.md", "s", None)];
    let mixed = wiki.submit(owner, change("Both, with a secret", true, both), &everything).await.unwrap().id;
    let hidden = wiki
        .submit(owner, change("Only the secret", true, vec![EditInput::write("secret/t.md", "t", None)]), &everything)
        .await
        .unwrap()
        .id;
    let waiting = world.propose("c.md", "c", false, None).await.unwrap().id;
    let refused_one = world.propose("d.md", "d", false, None).await.unwrap().id;
    wiki.reject(owner, refused_one, "No").await.unwrap();
    let a = world.revision("a.md").await;
    world.write("a.md", "# Second title\n", Some(a)).await.unwrap();
    wiki.submit(owner, change("Remove b", true, vec![EditInput::delete("b.md", Some(world.revision("b.md").await))]), &everything)
        .await
        .unwrap();

    let all = wiki.changes(None, &everything).await.unwrap();
    assert_eq!(all.len(), 7);
    assert_eq!(
        all[2],
        json!({
            "id": refused_one, "status": "rejected", "message": "From the agent", "created_at": all[2]["created_at"],
            "decided_at": all[2]["decided_at"], "note": "No", "author": "claude", "author_kind": "agent", "decided_by": "ana", "paths": ["d.md"],
        })
    );
    assert_eq!(all[3]["decided_by"], Value::Null);
    let ids = |changes: &[Value]| changes.iter().map(|one| number(&one["id"])).collect::<Vec<_>>();
    assert_eq!(ids(&wiki.changes(Some("proposed"), &everything).await.unwrap()), [waiting]);
    assert_eq!(ids(&wiki.changes(Some("rejected"), &everything).await.unwrap()), [refused_one]);
    assert_eq!(wiki.changes(Some(""), &everything).await.unwrap().len(), 0);
    // A change is listed with the paths that the reader may see, and not at all without one.
    let seen = wiki.changes(Some("published"), &open).await.unwrap();
    assert!(!ids(&seen).contains(&hidden));
    let one = seen.iter().find(|one| number(&one["id"]) == mixed).unwrap();
    assert_eq!(one["paths"], json!(["b.md"]));

    let news = wiki.news(&everything, None).await.unwrap();
    assert_eq!(
        news.iter().map(|one| one.message.as_deref().unwrap()).collect::<Vec<_>>(),
        ["Write a.md", "Only the secret", "Both, with a secret", "Write a.md"]
    );
    // A document comes under the title it has now, and one that was deleted does not come.
    let first = serde_json::to_value(&news[3]).unwrap();
    assert_eq!(
        first,
        json!({
            "id": news[3].id, "message": "Write a.md", "at": first["at"], "author": "ana",
            "documents": [{ "path": "a.md", "title": "Second title", "kind": "page", "created": true }],
        })
    );
    assert!(first["at"].as_str().unwrap().ends_with('Z'));
    assert!(!news[0].documents[0].created);
    assert_eq!(news[2].documents.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["secret/s.md"]);
    // A change that also touches what is hidden comes without its message, and with what is seen.
    world.write("e.md", "e", None).await.unwrap();
    let pair = vec![EditInput::write("f.md", "f", None), EditInput::write("secret/u.md", "u", None)];
    wiki.submit(owner, change("A pair", true, pair), &everything).await.unwrap();
    let seen = wiki.news(&open, None).await.unwrap();
    assert_eq!(
        seen.iter().map(|one| one.message.as_deref()).collect::<Vec<_>>(),
        [None, Some("Write e.md"), Some("Write a.md"), Some("Write a.md")]
    );
    assert_eq!(seen[0].documents.iter().map(|one| one.path.as_str()).collect::<Vec<_>>(), ["f.md"]);
    assert_eq!(wiki.news(&everything, Some(2)).await.unwrap().len(), 2);
    assert_eq!(wiki.news(&everything, Some(0)).await.unwrap().len(), 0);
    // A version written in a closed folder stays closed after its document moves out.
    let s = world.revision("secret/s.md").await;
    wiki.submit(owner, change("Out", true, vec![EditInput::moves("secret/s.md", "s.md", Some(s))]), &everything).await.unwrap();
    let seen = wiki.news(&open, None).await.unwrap();
    assert_eq!(seen[0].message.as_deref(), Some("Out"));
    assert!(!seen.iter().any(|one| one.id == mixed), "the version of the closed folder is not news");
}

#[tokio::test]
async fn shows_a_change_with_the_edits_that_a_reader_may_see() {
    let world = world().await;
    let (wiki, owner) = (&world.wiki, &world.owner);
    let open = |path: &str| !path.starts_with("secret/");
    world.write("a.md", "one\n", None).await.unwrap();
    let a = world.revision("a.md").await;
    let edits = vec![
        EditInput::write("a.md", "two\n", Some(a)),
        EditInput::write("secret/s.md", "[[a]]", None),
        EditInput::write("new.md", "[[nowhere]]", None),
    ];
    let id = wiki.submit(&world.agent, change("Three", false, edits), &everything).await.unwrap().id;

    let whole = serde_json::to_value(wiki.change(id, &everything).await.unwrap()).unwrap();
    assert_eq!(
        whole,
        json!({
            "id": id, "status": "proposed", "message": "Three", "created_at": whole["created_at"], "decided_at": null, "note": "",
            "author": "claude", "author_kind": "agent", "decided_by": null, "closed": 0,
            "edits": [
                { "id": whole["edits"][0]["id"], "action": "write", "path": "a.md", "new_path": null, "base_revision_id": a, "kind": "page",
                  "before": "one\n", "after": "two\n", "merged": false, "problems": [], "warnings": [] },
                { "id": whole["edits"][1]["id"], "action": "write", "path": "secret/s.md", "new_path": null, "base_revision_id": null, "kind": "page",
                  "before": null, "after": "[[a]]", "merged": false, "problems": [], "warnings": [] },
                { "id": whole["edits"][2]["id"], "action": "write", "path": "new.md", "new_path": null, "base_revision_id": null, "kind": "page",
                  "before": null, "after": "[[nowhere]]", "merged": false, "problems": [], "warnings": ["`[[nowhere]]` names no document, or more than one."] },
            ],
        })
    );
    let part = wiki.change(id, &open).await.unwrap();
    assert_eq!(part.closed, 1);
    assert_eq!(part.edits.iter().map(|edit| edit.path.as_str()).collect::<Vec<_>>(), ["a.md", "new.md"]);
    assert_eq!(part.edits[1].warnings.len(), 1, "each edit keeps what was said of it");

    // The wiki changes under the proposal: it shows what stops it now.
    world.write("a.md", "three\n", Some(a)).await.unwrap();
    let now = world.revision("a.md").await;
    let stopped = wiki.change(id, &everything).await.unwrap().edits.remove(0);
    assert_eq!((stopped.before.as_deref(), stopped.after.as_deref(), stopped.merged), (Some("one\n"), Some("two\n"), false));
    assert!(stopped.problems[0].contains(&format!("it is now at {now}")));
    assert_eq!(refused(wiki.approve(owner, id, "", &everything).await).0, 422);

    // A published change shows what it wrote over, and a move shows where to.
    let moved =
        wiki.submit(owner, change("Move", true, vec![EditInput::moves("a.md", "secret/a.md", Some(now))]), &everything).await.unwrap().id;
    let view = wiki.change(moved, &everything).await.unwrap().edits.remove(0);
    assert_eq!(
        (view.path.as_str(), view.new_path.as_deref(), view.before.as_deref(), view.after.as_deref()),
        ("a.md", Some("secret/a.md"), Some("three\n"), Some("three\n"))
    );
    // A document that moved into a closed folder takes its older versions with it.
    let first = wiki.changes(None, &everything).await.unwrap().pop().unwrap();
    assert_eq!(first["paths"], json!(["a.md"]));
    assert_eq!(refused(wiki.change(number(&first["id"]), &open).await).0, 404);
    assert_eq!(wiki.changes(None, &open).await.unwrap().iter().filter(|one| one["id"] == first["id"]).count(), 0);
}

#[tokio::test]
async fn keeps_an_image_and_a_file_and_what_a_document_says_to_the_search() {
    let world = world().await;
    let wiki = &world.wiki;
    // The smallest PNG, and a text that is a file.
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    world.write("img/dot.png", png, None).await.unwrap();
    world.write("data/sales.csv", "ZGF5LHNhbGVzCg==", None).await.unwrap();
    let dot = world.read("img/dot.png").await;
    assert_eq!((&dot["kind"], &dot["content"], &dot["title"]), (&json!("image"), &json!(png), &json!("dot")));
    assert_eq!(world.read("data/sales.csv").await["kind"], "file");
    // An image has no passage, and its name is found.
    let found = wiki.search("dot", None, &[]).await.unwrap();
    assert_eq!((paths(&found), &found[0]["snippet"]), (vec!["img/dot.png"], &json!("")));
    // The same bytes again are nothing, and other bytes over a version that was not read are a conflict.
    assert_eq!(wiki.check(vec![EditInput::write("img/dot.png", png, None)], &everything).await.unwrap()[0].does, Does::Nothing);
    // The words of a long text reach the index up to what PostgreSQL holds.
    let long = format!("# Long\n{}\nlastword\n", "word ".repeat(60_000));
    world.write("long.md", &long, None).await.unwrap();
    assert_eq!(paths(&wiki.search("Long", None, &[]).await.unwrap()), ["long.md"]);
    assert_eq!(wiki.search("lastword", None, &[]).await.unwrap().len(), 0, "past 200,000 characters nothing is read");
    assert_eq!(world.read("long.md").await["content"], long);
}

// ---------------------------------------------------------------------------------------------
// What `wiki.check` says of the example and of the guides
// ---------------------------------------------------------------------------------------------

/// The command line of lonely-chart, where the configuration of the server finds it.
fn compiler() -> Option<PathBuf> {
    if let Ok(named) = std::env::var("LONELY_CHART_BIN") {
        return Some(PathBuf::from(named));
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::env::var("WIKI_DATA").map_or_else(|_| root.join("data"), PathBuf::from);
    [data.join("bin/lonely-chart"), root.join("../lonely-chart/target/release/lonely-chart")].into_iter().find(|file| file.exists())
}

/// A wiki whose stories are checked by the command line, where the machine has one.
async fn checked() -> (Kit, Wiki) {
    let kit = Kit::new().await;
    let wiki = Wiki::new(kit.db().clone(), Arc::new(Stories::new(compiler(), fresh("cache"))), Arc::new(Files::new(None)));
    (kit, wiki)
}

/// Every file of `examples/payments`, in the order of its path, an image and a file as
/// base64.
fn example_edits() -> Vec<EditInput> {
    use base64::Engine as _;
    fn walk(folder: &std::path::Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() { walk(&path, found) } else { found.push(path) }
        }
    }
    let folder = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/payments");
    let mut files = Vec::new();
    walk(&folder, &mut files);
    files.sort();
    files
        .iter()
        .filter_map(|file| {
            let path = file.strip_prefix(&folder).unwrap().to_str().unwrap().to_owned();
            let kind = lonely_wiki_core::kind_of(&path)?;
            let bytes = std::fs::read(file).unwrap();
            let content = if lonely_wiki_core::is_bytes(Some(kind)) {
                base64::engine::general_purpose::STANDARD.encode(bytes)
            } else {
                String::from_utf8(bytes).unwrap()
            };
            Some(EditInput::write(&path, &content, None))
        })
        .collect()
}

/// The example has no problem and one page left to write. The Mermaid diagrams of the
/// example are checked as every other document of it.
#[tokio::test]
async fn ships_an_example_without_problems_with_one_page_left_to_write() {
    let (_kit, wiki) = checked().await;
    let reports = wiki.check(example_edits(), &everything).await.unwrap();
    assert!(reports.len() > 8);
    assert_eq!(reports.iter().flat_map(|one| one.problems.clone()).collect::<Vec<_>>(), Vec::<String>::new());
    let missing: Vec<&String> = reports.iter().flat_map(|one| &one.warnings).filter(|one| one.contains("[[")).collect();
    assert_eq!(missing, ["`[[Fraud score]]` names no document, or more than one."]);
}

/// The example of each guide is valid, through `wiki.check`: the type of the image and of
/// the file, and the story with the command line where the machine has one.
#[tokio::test]
async fn gives_a_valid_example_of_every_kind() {
    use lonely_wiki_core::Kind as Document;
    let (_kit, wiki) = checked().await;
    let paths = [
        (Document::Page, "g.md"),
        (Document::LonelyChart, "g.lcl"),
        (Document::Excalidraw, "g.excalidraw"),
        (Document::Drawio, "g.drawio"),
        (Document::Bpmn, "g.bpmn"),
        (Document::Mermaid, "g.mmd"),
        (Document::Image, "g.png"),
        (Document::File, "g.csv"),
    ];
    assert_eq!(lonely_wiki_server::guides::guides().count(), paths.len());
    let edits = paths.iter().map(|(kind, path)| EditInput::write(path, lonely_wiki_server::guides::guide(*kind).example, None)).collect();
    let reports = wiki.check(edits, &everything).await.unwrap();
    assert_eq!(reports.len(), paths.len());
    assert_eq!(reports.iter().flat_map(|one| one.problems.clone()).collect::<Vec<_>>(), Vec::<String>::new());
}
