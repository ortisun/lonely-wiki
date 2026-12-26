//! What a publication writes when it is not alone, and what it leaves in the tables.
//!
//! `tests/wiki.rs` asks what one change answers. These tests ask the rows: that the table of
//! the links is, after any change, what a reading of the whole wiki would write; that the
//! numbers that PostgreSQL gives come in the order of the edits; that two changes published at
//! the same moment refuse or join as two changes published one after the other; and that a
//! change that waited for another one is examined against the wiki as that one left it.
//!
//! The first test is of the key that a publication asks the database by: PostgreSQL gives,
//! for every character, the key that `fold` and `key` give here.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use kit::Kit;
use lonely_wiki_core::{Kind as Sort, extract, fold};
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::principals::{Kind, NewPrincipal, Principal, Role};
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::wiki::{EditInput, Saved, Submit, Wiki, everything, key, key_in_sql};

type Answer<T> = lonely_wiki_server::errors::Result<T>;

static MADE: AtomicU32 = AtomicU32::new(0);

fn fresh(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!(
        "writes-{}-{name}-{}",
        std::process::id(),
        MADE.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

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

/// An edit that writes a new document at a path and moves it to another in the same change.
fn written_at(path: &str, new_path: &str, content: &str) -> EditInput {
    EditInput { new_path: Some(new_path.to_owned()), ..EditInput::write(path, content, None) }
}

impl World {
    async fn publish(&self, edits: Vec<EditInput>) -> Answer<Saved> {
        self.wiki.submit(&self.owner, change("A change", true, edits), &everything).await
    }

    async fn write(&self, path: &str, content: &str, base: Option<i32>) -> Answer<Saved> {
        self.publish(vec![EditInput::write(path, content, base)]).await
    }

    /// The live document at a path, as its number and the number of its current revision.
    async fn at(&self, path: &str) -> Option<(i32, i32)> {
        let row = self
            .kit
            .db()
            .first("select id, current_revision_id from documents where path_key = $1 and not deleted", &[&fold(path)])
            .await
            .unwrap()?;
        Some((row.try_get("id").unwrap(), row.try_get("current_revision_id").unwrap()))
    }

    async fn revision(&self, path: &str) -> i32 {
        self.at(path).await.unwrap().1
    }

    async fn content(&self, path: &str) -> String {
        let row = self
            .kit
            .db()
            .one(
                "select r.content from documents d join revisions r on r.id = d.current_revision_id where d.path_key = $1 and not d.deleted",
                &[&fold(path)],
            )
            .await
            .unwrap();
        row.try_get("content").unwrap()
    }

    /// The rows of a table as text, in the order of their numbers.
    async fn rows(&self, sql: &str) -> Vec<String> {
        self.kit.db().json(sql, &[]).await.unwrap().iter().map(ToString::to_string).collect()
    }

    /// What every test of this file expects of the tables after any change.
    ///
    /// The links are what reading the whole wiki again would write: each one names what
    /// `Resolver`, built from every live document and every former path, finds for it. That is
    /// what the Node server wrote after each publication. The links of a document are the
    /// ones of its current content, in the order of the content. And each live document is at
    /// its last revision.
    async fn whole(&self) {
        let db = self.kit.db();
        let (resolver, by_id) = self.wiki.resolver(&everything).await.unwrap();
        let mut written: HashMap<i32, Vec<(String, String)>> = HashMap::new();
        for row in db.query("select id, from_id, target, relation, to_id from links order by id", &[]).await.unwrap() {
            let (id, from, target, relation, to): (i32, i32, String, String, Option<i32>) = (
                row.try_get("id").unwrap(),
                row.try_get("from_id").unwrap(),
                row.try_get("target").unwrap(),
                row.try_get("relation").unwrap(),
                row.try_get("to_id").unwrap(),
            );
            let source = by_id.get(&from).unwrap_or_else(|| panic!("the link {id} is of the document {from}, which is not live"));
            assert_eq!(to, resolver.resolve(&target, &source.path), "the link {id}, `{target}` in `{}`", source.path);
            written.entry(from).or_default().push((target, relation));
        }
        let rows = db
            .query(
                "select d.id, d.path, d.path_key, d.kind, d.title, d.current_revision_id, r.content, r.path as at, r.title as named, r.action,
           (select max(id) from revisions where document_id = d.id) as last
         from documents d join revisions r on r.id = d.current_revision_id where not d.deleted",
                &[],
            )
            .await
            .unwrap();
        for row in rows {
            let (id, path, kind, content): (i32, String, String, String) =
                (row.try_get("id").unwrap(), row.try_get("path").unwrap(), row.try_get("kind").unwrap(), row.try_get("content").unwrap());
            assert_eq!(
                row.try_get::<_, i32>("current_revision_id").unwrap(),
                row.try_get::<_, i32>("last").unwrap(),
                "`{path}` is at its last revision"
            );
            assert_eq!(row.try_get::<_, String>("path_key").unwrap(), fold(&path));
            assert_eq!(row.try_get::<_, String>("at").unwrap(), path);
            assert_eq!(row.try_get::<_, String>("action").unwrap(), "write");
            let found = extract(kind.parse::<Sort>().unwrap(), &path, &content);
            assert_eq!(row.try_get::<_, String>("title").unwrap(), found.title);
            assert_eq!(row.try_get::<_, String>("named").unwrap(), found.title);
            let links: Vec<(String, String)> = found.links.into_iter().map(|link| (link.target, link.relation)).collect();
            assert_eq!(written.remove(&id).unwrap_or_default(), links, "the links of `{path}`");
        }
        assert!(written.is_empty(), "links of documents that are not live: {written:?}");
        let loose: i64 = db
            .one(
                "select count(*) as loose from edits e join changes c on c.id = e.change_id
         where c.status = 'published' and (e.content is not null or e.revision_id is null)",
                &[],
            )
            .await
            .unwrap()
            .try_get("loose")
            .unwrap();
        assert_eq!(loose, 0, "an edit of a published change keeps no content and names its revision");
    }
}

#[tokio::test]
async fn postgresql_gives_every_text_the_key_of_its_folded_form() {
    let kit = Kit::new().await;
    // Every character that a text of PostgreSQL holds: all of Unicode but NUL and the halves of a pair.
    let rows = kit
        .db()
        .query(
            &format!(
                "select point, {} as key from (select point, chr(point) as letter from generate_series(1, 1114111) as point
           where point not between 55296 and 57343) as letters",
                key_in_sql("letter")
            ),
            &[],
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 0x0010_FFFF - 0x800);
    let mut with_a_key = 0;
    for row in &rows {
        let (point, in_sql): (i32, &str) = (row.try_get("point").unwrap(), row.try_get("key").unwrap());
        let letter = char::from_u32(u32::try_from(point).unwrap()).unwrap();
        assert_eq!(in_sql, key(&fold(&letter.to_string())), "U+{point:04X}");
        with_a_key += usize::from(!in_sql.is_empty());
    }
    assert!(with_a_key > 500, "{with_a_key} characters have a key");
    // A text is folded letter by letter where its key is concerned: marks that follow a letter, a sigma at the end of a
    // word, letters that fold to two, and the spaces and slashes that a link leaves out.
    let texts: Vec<String> = [
        "Liquidação İK K/x.md",
        "  /ΟΔΟΣ ΟΔΌΣ οδος/ǅemal ǆ Ǆ.MD  ",
        "e\u{301}\u{323}E\u{323}\u{301} ﬁn ﬀ ẞ ß ŉ ǰ 한글 かな Ａ１ ⅷ ㎏ ½ ª º",
        "a\u{300}/b\u{327}.md/C\u{30a}\u{301}",
        "",
        "///",
        "日本語 2 ページ",
        "Ꙃ Ⓐ ⒜ 🄰 ℌ ℝ ℻ № ™",
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    let rows =
        kit.db().query(&format!("select text, {} as key from unnest($1::text[]) as text", key_in_sql("text")), &[&texts]).await.unwrap();
    assert_eq!(rows.len(), texts.len());
    for row in &rows {
        let (text, in_sql): (&str, &str) = (row.try_get("text").unwrap(), row.try_get("key").unwrap());
        assert_eq!(in_sql, key(&fold(text)), "{text:?}");
    }
    assert_eq!(key(&fold(&texts[0])), "liquidacaoikkxmd");
}

fn status<T: std::fmt::Debug>(result: &Answer<T>) -> u16 {
    result.as_ref().map_or_else(lonely_wiki_server::errors::Error::status, |_| 200)
}

/// Numbers that are the same in every run: a test that fails can be run again.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        usize::try_from((self.0 >> 33) % u64::try_from(sides).unwrap()).unwrap()
    }

    fn pick<'a>(&mut self, among: &[&'a str]) -> &'a str {
        among[self.roll(among.len())]
    }
}

const FOLDERS: [&str; 5] = ["", "a/", "b/", "A/", "a/deep/"];
const NAMES: [&str; 8] = ["one.md", "two.md", "One.md", "três.md", "tres.md", "Shared.md", "note.md", "one.MD.md"];
const TITLES: [&str; 6] = ["One", "Shared", "Três", "A title of its own", "two", "note"];
const TARGETS: [&str; 22] = [
    "one",
    "One.md",
    "two",
    "TRES",
    "três.md",
    "Shared",
    "note",
    "a/one",
    "/a/one.md",
    "b/two",
    "A/Shared",
    "a/deep/note",
    "deep/note",
    "A title of its own",
    "a title of its own",
    "Três",
    "ghost",
    " one ",
    "one.md.md",
    "one.MD",
    "//two",
    "b/três",
];

fn page(dice: &mut Dice) -> String {
    let mut text = String::new();
    if dice.roll(3) == 0 {
        text.push_str(&format!("---\ntitle: {}\n---\n", dice.pick(&TITLES)));
    }
    text.push_str(&format!("words {}\n\n", dice.roll(1000)));
    for _ in 0..dice.roll(5) {
        let embed = if dice.roll(6) == 0 { "!" } else { "" };
        text.push_str(&format!("{embed}[[{}]] ", dice.pick(&TARGETS)));
    }
    text.push('\n');
    text
}

fn place(dice: &mut Dice) -> String {
    format!("{}{}", dice.pick(&FOLDERS), dice.pick(&NAMES))
}

/// A change of one to four edits over the documents that are live: pages written where there is
/// none, written again, moved with or without another content, and deleted.
async fn some_change(world: &World, dice: &mut Dice) -> Vec<EditInput> {
    let live: Vec<(String, i32)> = world
        .kit
        .db()
        .query("select path, current_revision_id from documents where not deleted order by id", &[])
        .await
        .unwrap()
        .iter()
        .map(|row| (row.try_get("path").unwrap(), row.try_get("current_revision_id").unwrap()))
        .collect();
    let mut edits: Vec<EditInput> = Vec::new();
    for _ in 0..=dice.roll(4) {
        let known = if live.is_empty() { None } else { Some(&live[dice.roll(live.len())]) };
        let edit = match (dice.roll(10), known) {
            (0..=2, _) | (_, None) => EditInput::write(&place(dice), &page(dice), None),
            (3, _) => written_at(&place(dice), &place(dice), &page(dice)),
            (4 | 5, Some((path, revision))) => EditInput::write(path, &page(dice), Some(*revision)),
            (6, Some((path, revision))) => EditInput::moves(path, &place(dice), Some(*revision)),
            (7, Some((path, revision))) => EditInput { content: Some(page(dice)), ..EditInput::moves(path, &place(dice), Some(*revision)) },
            (_, Some((path, revision))) => EditInput::delete(path, Some(*revision)),
        };
        if edits.iter().all(|other| fold(&other.path) != fold(&edit.path)) {
            edits.push(edit);
        }
    }
    edits
}

#[tokio::test]
async fn leaves_the_links_that_a_reading_of_the_whole_wiki_would_write_after_any_change() {
    let world = world().await;
    let mut dice = Dice(7);
    let mut answers: HashMap<u16, usize> = HashMap::new();
    for round in 0..450 {
        let edits = some_change(&world, &mut dice).await;
        let said = format!("{edits:?}");
        let result = world.publish(edits).await;
        *answers.entry(status(&result)).or_default() += 1;
        // A proposal now and then, approved after other changes, when the wiki moved on.
        if round % 9 == 4 {
            let edits = some_change(&world, &mut dice).await;
            if let Ok(saved) = world.wiki.submit(&world.agent, change("A proposal", false, edits), &everything).await {
                for _ in 0..dice.roll(3) {
                    let edits = some_change(&world, &mut dice).await;
                    let _ = world.publish(edits).await;
                }
                let decided = world.wiki.approve(&world.owner, saved.id, "", &everything).await;
                *answers.entry(1000 + status(&decided)).or_default() += 1;
            }
        }
        // A version of before, published again: it revives a document that was deleted.
        if round % 11 == 7 {
            let row =
                world.kit.db().first("select id from revisions where action = 'write' order by md5(id::text) limit 1", &[]).await.unwrap();
            if let Some(row) = row {
                let restored = world.wiki.restore(&world.owner, row.try_get("id").unwrap(), &everything).await;
                *answers.entry(2000 + status(&restored)).or_default() += 1;
            }
        }
        if let Err(error) = &result {
            assert!(matches!(error.status(), 409 | 422 | 500), "{said} was refused with {error}");
        }
        world.whole().await;
    }
    // The rounds reach what they are for: changes published, refused, joined, approved and restored.
    assert!(answers[&200] > 150, "{answers:?}");
    assert!(answers[&422] > 20, "{answers:?}");
    assert!(answers[&1200] > 10, "{answers:?}");
    assert!(answers[&2200] > 5, "{answers:?}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn leaves_the_same_links_when_eight_authors_publish_at_once() {
    let world = Arc::new(world().await);
    let mut tasks = Vec::new();
    for author in 0..8_u64 {
        let world = Arc::clone(&world);
        tasks.push(tokio::spawn(async move {
            let mut dice = Dice(100 + author);
            let mut published = 0;
            for _ in 0..25 {
                let edits = some_change(&world, &mut dice).await;
                let result = world.publish(edits).await;
                if let Err(error) = &result {
                    assert!(matches!(error.status(), 409 | 422 | 500), "refused with {error}");
                }
                published += usize::from(result.is_ok());
            }
            published
        }));
    }
    let mut published = 0;
    for task in tasks {
        published += task.await.unwrap();
    }
    assert!(published > 40, "{published} changes were published");
    world.whole().await;
    // Each change that was published wrote its revisions together, with nothing of another between them.
    let rows = world
        .rows("select change_id, min(id) as first, max(id) as last, count(*)::int as some from revisions group by change_id order by first")
        .await;
    let mut next = 1;
    for row in rows {
        let row: serde_json::Value = serde_json::from_str(&row).unwrap();
        // A change that the database refused took numbers and wrote nothing: the numbers may skip, and never mix.
        assert!(row["first"].as_i64().unwrap() >= next, "{row}");
        next = row["last"].as_i64().unwrap() + 1;
        assert_eq!(row["last"].as_i64().unwrap() - row["first"].as_i64().unwrap() + 1, row["some"].as_i64().unwrap(), "{row}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn publishes_one_of_two_changes_of_the_same_lines_and_joins_two_of_different_lines() {
    let world = Arc::new(world().await);
    world.write("page.md", "one\n\ntwo\n\nthree\n\nfour\n\nfive\n", None).await.unwrap();
    for round in 0..12 {
        let base = world.revision("page.md").await;
        let text = world.content("page.md").await;
        // The same line, by two authors who read the same version: one is published, the other is told of the conflict.
        let (first, second) = (text.replacen("one", &format!("ONE a{round}"), 1), text.replacen("one", &format!("ONE b{round}"), 1));
        let (a, b) = (Arc::clone(&world), Arc::clone(&world));
        let (a, b) = tokio::join!(
            tokio::spawn(async move { a.write("page.md", &first, Some(base)).await }),
            tokio::spawn(async move { b.write("page.md", &second, Some(base)).await })
        );
        let (a, b) = (a.unwrap(), b.unwrap());
        let mut answers = [status(&a), status(&b)];
        answers.sort_unstable();
        assert_eq!(answers, [200, 422], "{a:?} {b:?}");
        let refused = if a.is_err() { a.unwrap_err() } else { b.unwrap_err() };
        assert!(refused.to_string().contains(&format!("changed since the revision {base}; it is now at {}", base + 1)), "{refused}");
        assert_eq!(world.revision("page.md").await, base + 1);
        let now = world.content("page.md").await.replacen(&format!("ONE a{round}"), "one", 1).replacen(&format!("ONE b{round}"), "one", 1);
        world.write("page.md", &now, Some(base + 1)).await.unwrap();

        // Different lines: both are published, and the page has what both wrote.
        let base = world.revision("page.md").await;
        let text = world.content("page.md").await;
        let (first, second) =
            (text.replacen("one", &format!("one [[a{round}]]"), 1), text.replacen("five", &format!("five [[b{round}]]"), 1));
        let (a, b) = (Arc::clone(&world), Arc::clone(&world));
        let (a, b) = tokio::join!(
            tokio::spawn(async move { a.write("page.md", &first, Some(base)).await }),
            tokio::spawn(async move { b.write("page.md", &second, Some(base)).await })
        );
        a.unwrap().unwrap();
        b.unwrap().unwrap();
        assert_eq!(world.revision("page.md").await, base + 2);
        let joined = world.content("page.md").await;
        assert!(joined.contains(&format!("one [[a{round}]]")) && joined.contains(&format!("five [[b{round}]]")), "{joined}");
        world.whole().await;
        let clean = joined.replacen(&format!("one [[a{round}]]"), "one", 1).replacen(&format!("five [[b{round}]]"), "five", 1);
        world.write("page.md", &clean, Some(base + 2)).await.unwrap();
    }
    world.whole().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn finds_both_links_when_two_changes_at_once_each_write_the_page_that_the_other_names() {
    let world = Arc::new(world().await);
    for round in 0..15 {
        let (left, right) = (format!("pairs/left {round}.md"), format!("pairs/right {round}.md"));
        let (a, b) = (Arc::clone(&world), Arc::clone(&world));
        let (to_right, to_left) =
            (format!("[[right {round}]] [[later {round}]]\n"), format!("[[left {round}]] [[pairs/left {round}.md]]\n"));
        let (first, second) = (left.clone(), right.clone());
        let (a, b) = tokio::join!(
            tokio::spawn(async move { a.write(&first, &to_right, None).await }),
            tokio::spawn(async move { b.write(&second, &to_left, None).await })
        );
        a.unwrap().unwrap();
        b.unwrap().unwrap();
        let (left_id, right_id) = (world.at(&left).await.unwrap().0, world.at(&right).await.unwrap().0);
        let found = world.rows(&format!("select from_id, to_id from links where from_id in ({left_id}, {right_id}) order by id")).await;
        let mut expected = vec![
            format!(r#"{{"from_id":{left_id},"to_id":{right_id}}}"#),
            format!(r#"{{"from_id":{left_id},"to_id":null}}"#),
            format!(r#"{{"from_id":{right_id},"to_id":{left_id}}}"#),
            format!(r#"{{"from_id":{right_id},"to_id":{left_id}}}"#),
        ];
        let mut found_sorted = found.clone();
        found_sorted.sort();
        expected.sort();
        assert_eq!(found_sorted, expected, "round {round}");
    }
    world.whole().await;
}

/// Waits until a statement of another connection waits for the lock of the publications.
async fn waits_for_the_lock(world: &World) {
    for _ in 0..400 {
        let waiting: i64 = world
            .kit
            .db()
            .one("select count(*) as waiting from pg_locks where locktype = 'advisory' and not granted and database = (select oid from pg_database where datname = current_database())", &[])
            .await
            .unwrap()
            .try_get("waiting")
            .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("no publication came to wait for the lock");
}

/// What another server writes beside this one: a new version of a page, in a transaction that
/// holds the lock of the publications while a change of this server waits for it.
async fn written_beside(
    world: &Arc<World>,
    path: &str,
    content: &str,
    waiting: impl Future<Output = Answer<Saved>> + Send + 'static,
) -> Answer<Saved> {
    let (document, _) = world.at(path).await.unwrap();
    let tx = world.kit.db().begin().await.unwrap();
    tx.execute("select pg_advisory_xact_lock(727002)", &[]).await.unwrap();
    let waiting = tokio::spawn(waiting);
    waits_for_the_lock(world).await;
    let change: i32 = tx
        .one("insert into changes (status, author_id, message, decided_by, decided_at) values ('published', $1, 'Beside', $1, now()) returning id", &[&world.owner.id])
        .await
        .unwrap()
        .try_get("id")
        .unwrap();
    let title = extract(Sort::Page, path, content).title;
    let revision: i32 = tx
        .one(
            "insert into revisions (document_id, change_id, action, path, kind, title, content) values ($1, $2, 'write', $3, 'page', $4, $5) returning id",
            &[&document, &change, &path, &title, &content],
        )
        .await
        .unwrap()
        .try_get("id")
        .unwrap();
    tx.execute("update documents set current_revision_id = $2, title = $3 where id = $1", &[&document, &revision, &title]).await.unwrap();
    tx.execute("insert into edits (change_id, action, path, revision_id) values ($1, 'write', $2, $3)", &[&change, &path, &revision])
        .await
        .unwrap();
    tx.commit().await.unwrap();
    waiting.await.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn examines_a_change_again_when_the_wiki_moved_while_it_waited_for_the_lock() {
    let world = Arc::new(world().await);
    world.write("page.md", "one\n\ntwo\n\nthree\n\nfour\n\nfive\n", None).await.unwrap();
    world.write("other.md", "[[page]]\n", None).await.unwrap();
    let base = world.revision("page.md").await;

    // The same line was written beside: the change that waited is refused, and writes nothing.
    let before = world.rows("select id from revisions order by id").await.len();
    let waiting = Arc::clone(&world);
    let refused = written_beside(&world, "page.md", "ONE beside\n\ntwo\n\nthree\n\nfour\n\nfive\n", async move {
        waiting.write("page.md", "ONE here\n\ntwo\n\nthree\n\nfour\n\nfive\n", Some(base)).await
    })
    .await
    .unwrap_err();
    assert_eq!(refused.status(), 422);
    let beside = world.revision("page.md").await;
    assert!(refused.to_string().contains(&format!("changed since the revision {base}; it is now at {beside}")), "{refused}");
    assert_eq!(world.rows("select id from revisions order by id").await.len(), before + 1);
    assert_eq!(world.content("page.md").await, "ONE beside\n\ntwo\n\nthree\n\nfour\n\nfive\n");
    assert_eq!(world.rows("select id from changes where status = 'proposed'").await.len(), 0, "the change that was refused is not kept");

    // Another line was written beside: the change that waited is joined with it.
    let base = world.revision("page.md").await;
    let waiting = Arc::clone(&world);
    written_beside(&world, "page.md", "ONE beside\n\ntwo\n\nthree\n\nfour\n\nFIVE beside\n", async move {
        waiting.write("page.md", "ONE here\n\ntwo\n\nthree\n\nfour\n\nfive\n", Some(base)).await
    })
    .await
    .unwrap();
    assert_eq!(world.content("page.md").await, "ONE here\n\ntwo\n\nthree\n\nfour\n\nFIVE beside\n");
    assert_eq!(world.revision("page.md").await, base + 2);

    // The same content was written beside: the edit that waited does nothing, and the other edit of its change is published.
    let base = world.revision("page.md").await;
    let waiting = Arc::clone(&world);
    let saved = written_beside(&world, "page.md", "the same\n", async move {
        waiting
            .publish(vec![EditInput::write("page.md", "the same\n", Some(base)), EditInput::write("new.md", "[[page]] [[other]]\n", None)])
            .await
    })
    .await
    .unwrap();
    assert_eq!(world.revision("page.md").await, base + 1, "the edit that does nothing writes no revision");
    let edits = world.rows(&format!("select path, content, revision_id from edits where change_id = {} order by id", saved.id)).await;
    assert_eq!(
        edits,
        [
            format!(r#"{{"path":"page.md","content":null,"revision_id":{}}}"#, base + 1),
            format!(r#"{{"path":"new.md","content":null,"revision_id":{}}}"#, base + 2),
        ]
    );

    // A change of another page that waited is published as it was examined.
    let other = world.revision("other.md").await;
    let waiting = Arc::clone(&world);
    written_beside(&world, "page.md", "moved on\n", async move { waiting.write("other.md", "[[page]] [[new]]\n", Some(other)).await })
        .await
        .unwrap();
    assert_eq!(world.content("other.md").await, "[[page]] [[new]]\n");
    world.whole().await;
}

#[tokio::test]
async fn gives_the_numbers_of_a_change_in_the_order_of_its_edits() {
    let world = world().await;
    world.write("old/keep.md", "[[first]]\n", None).await.unwrap();
    world.write("old/gone.md", "gone\n", None).await.unwrap();
    world.publish(vec![EditInput::delete("old/gone.md", Some(world.revision("old/gone.md").await))]).await.unwrap();
    let keep = world.revision("old/keep.md").await;
    // New pages, a page that comes back at the path of a deleted one, a page written again, and a page that moves.
    let mut edits: Vec<EditInput> = (0..40)
        .map(|index| {
            EditInput::write(
                &format!("many/p{index:02}.md"),
                &format!("[[p{:02}]] [[keep]] ![[p{:02}]]\n", (index + 1) % 40, (index + 7) % 40),
                None,
            )
        })
        .collect();
    edits.insert(10, EditInput::write("old/Gone.md", "back [[p00]]\n", None));
    edits.insert(20, EditInput::write("old/keep.md", "[[first]] [[p39]]\n", Some(keep)));
    edits.push(written_at("draft.md", "many/last.md", "[[gone]]\n"));
    let order: Vec<String> = edits.iter().map(|edit| edit.new_path.clone().unwrap_or_else(|| edit.path.clone())).collect();
    let saved = world.publish(edits).await.unwrap();
    let change = saved.id;
    let asked = async |sql: &str| -> Vec<String> {
        world.kit.db().query(sql, &[&change]).await.unwrap().iter().map(|row| row.try_get::<_, String>(0).unwrap()).collect()
    };
    assert_eq!(asked("select coalesce(new_path, path) from edits where change_id = $1 order by id").await, order);
    assert_eq!(asked("select path from revisions where change_id = $1 order by id").await, order);
    assert_eq!(
        asked("select r.path from edits e join revisions r on r.id = e.revision_id where e.change_id = $1 order by e.id").await,
        order
    );
    // A document that is new has a number in the order of the edits. The one that came back keeps the number it had.
    let created: Vec<String> = order.iter().filter(|path| !path.starts_with("old/")).cloned().collect();
    assert_eq!(
        asked("select d.path from documents d where (select min(change_id) from revisions where document_id = d.id) = $1 order by d.id")
            .await,
        created
    );
    assert_eq!(world.rows("select count(*)::int as documents from documents where path_key = 'old/gone.md'").await, [r#"{"documents":1}"#]);
    // The links of each document are together, in the order of the edits, and each in the order of its text.
    let links = asked("select d.path || ' ' || l.target || ' ' || l.relation from links l join documents d on d.id = l.from_id join revisions r on r.id = d.current_revision_id where r.change_id = $1 order by l.id").await;
    let mut expected: Vec<String> = Vec::new();
    for path in &order {
        let content = world.content(path).await;
        for link in extract(Sort::Page, path, &content).links {
            expected.push(format!("{path} {} {}", link.target, link.relation));
        }
    }
    assert_eq!(links, expected);
    world.whole().await;
}

#[tokio::test]
async fn continues_a_page_that_the_same_change_deleted_only_when_the_deletion_comes_first() {
    let world = world().await;
    world.write("over/a.md", "# A\n", None).await.unwrap();
    world.write("over/b.md", "# B\n", None).await.unwrap();
    world.write("over/links.md", "[[a]] [[b]] [[over/a]] [[n]]\n", None).await.unwrap();
    let (a, _) = world.at("over/a.md").await.unwrap();
    // The deletion first: the new page continues the document that was deleted, with two revisions of one change.
    let saved = world
        .publish(vec![
            EditInput::delete("over/a.md", Some(world.revision("over/a.md").await)),
            written_at("over/n.md", "over/a.md", "# N at a\n"),
        ])
        .await
        .unwrap();
    assert_eq!(world.at("over/a.md").await.unwrap().0, a);
    assert_eq!(
        world.rows(&format!("select document_id, action, title from revisions where change_id = {} order by id", saved.id)).await,
        [
            format!(r#"{{"document_id":{a},"action":"delete","title":"A"}}"#),
            format!(r#"{{"document_id":{a},"action":"write","title":"N at a"}}"#)
        ]
    );
    world.whole().await;
    // The deletion last: the page is still there when the new one arrives, so the wiki refuses the edit and says what to do.
    let before = world.rows("select id, path, deleted, current_revision_id from documents order by id").await;
    let refused = world
        .publish(vec![
            written_at("over/m.md", "over/b.md", "# M at b\n"),
            EditInput::delete("over/b.md", Some(world.revision("over/b.md").await)),
        ])
        .await
        .unwrap_err();
    assert_eq!(
        (refused.status(), refused.to_string()),
        (422, "over/b.md: The change deletes the document at `over/b.md` after this edit. Put the deletion before it.".to_owned())
    );
    assert_eq!(world.rows("select id, path, deleted, current_revision_id from documents order by id").await, before);
    // The check of a change says the same, and writes nothing.
    let reports = world
        .wiki
        .check(
            vec![
                written_at("over/m.md", "over/b.md", "# M at b\n"),
                EditInput::delete("over/b.md", Some(world.revision("over/b.md").await)),
            ],
            &everything,
        )
        .await
        .unwrap();
    assert_eq!(reports[0].problems, ["The change deletes the document at `over/b.md` after this edit. Put the deletion before it."]);
    assert!(reports[1].problems.is_empty());
    world.write("over/after.md", "[[b]]\n", None).await.unwrap();
    world.whole().await;
}
