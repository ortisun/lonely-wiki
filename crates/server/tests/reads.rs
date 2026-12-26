//! How many times each document was opened, and the day a page is reviewed by: the tests
//! that the Node server had for the readings, one for one, and then a test for each refusal
//! of the module and of `POST /api/read` that those tests left out, and for what the wiki
//! keeps of a reading and what it does not.
//!
//! The first tests ask `Reads` with a clock of their own: the clock starts at noon of
//! 2026-12-23, and a test moves it. A test of what nobody opened also says when each
//! document was written by that clock, and never by the clock of the machine, so that it
//! answers the same on whatever day it runs. The last of them asks `POST /api/read`,
//! `/api/document` and `/api/upkeep`.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use kit::{Answer, BASE, Kit};
use lonely_wiki_server::db::{Day, Moment, Queries as _};
use lonely_wiki_server::principals::{Kind, Mode, Principal, Role};
use lonely_wiki_server::reads::Reads;
use lonely_wiki_server::store::Files;
use lonely_wiki_server::stories::Stories;
use lonely_wiki_server::view::View;
use lonely_wiki_server::wiki::{Action, EditInput, Submit, Wiki, everything};
use serde_json::{Value, json};

/// Noon of 2026-12-23 in UTC.
const NOON: i64 = 1_798_027_200_000;
const MINUTE: i64 = 60_000;
const DAY: i64 = 24 * 60 * MINUTE;

/// What every test starts from: the owner "Ana", the reader "Bia", the agent "claude", and
/// the readings with a clock that the test moves.
struct World {
    kit: Kit,
    wiki: Wiki,
    reads: Reads,
    now: Arc<AtomicI64>,
    ana: Principal,
    bia: Principal,
    agent: Principal,
    ana_token: String,
}

async fn world() -> World {
    let kit = Kit::new().await;
    let stories = Stories::new(None, kit.state.config().data.join("stories"));
    let wiki = Wiki::new(kit.db().clone(), Arc::new(stories), Arc::new(Files::new(None)));
    let now = Arc::new(AtomicI64::new(NOON));
    let read = Arc::clone(&now);
    let reads = Reads::new(kit.db().clone(), Arc::new(move || read.load(Ordering::SeqCst)));
    let (ana, ana_token) = kit.create("Ana", Kind::Person, Role::Owner, None).await;
    let (bia, _) = kit.create("Bia", Kind::Person, Role::Reader, None).await;
    let (agent, _) = kit.create("claude", Kind::Agent, Role::Proposer, None).await;
    World { kit, wiki, reads, now, ana, bia, agent, ana_token }
}

/// The edit that writes a page.
fn page(path: &str, content: &str) -> EditInput {
    EditInput::write(path, content, None)
}

/// The day that is some days from today, by the clock of the machine, which is the one the
/// database reads.
fn day(offset: i64) -> String {
    Day::of(Moment(Moment::now().0 + offset * DAY)).0
}

fn number(value: &Value) -> i32 {
    i32::try_from(value.as_i64().unwrap()).unwrap()
}

impl World {
    /// The owner publishes some edits.
    async fn write(&self, message: &str, edits: Vec<EditInput>) {
        self.wiki.submit(&self.ana, Submit { message: message.to_owned(), publish: true, edits }, &everything).await.unwrap();
    }

    /// What a person sees of the wiki.
    async fn view(&self, person: &Principal) -> View {
        View::new(self.wiki.clone(), person.clone(), self.kit.principals().hidden(person).await.unwrap())
    }

    /// A visitor who reads everything.
    fn visitor(&self) -> View {
        View::new(self.wiki.clone(), Principal::visitor(), Vec::new())
    }

    /// Moves the clock of the readings some minutes ahead.
    fn later(&self, minutes: i64) {
        self.now.fetch_add(minutes * MINUTE, Ordering::SeqCst);
    }

    /// The versions of a document were written some days ago, by the clock of the database:
    /// for what the wiki asks the database's own clock, such as what nobody changed in a year.
    async fn aged(&self, path: &str, days: i32) {
        self.kit
            .db()
            .execute(
                "update revisions set created_at = now() - make_interval(days => $2) where document_id = (select id from documents where path = $1)",
                &[&path, &days],
            )
            .await
            .unwrap();
    }

    /// The versions of a document were written some days before the moment that the clock
    /// of the readings shows now. What nobody opened is counted by that clock, so a test of it
    /// answers the same on whatever day it runs.
    async fn written_before(&self, path: &str, days: i32) {
        let at = Moment(self.now.load(Ordering::SeqCst));
        self.kit
            .db()
            .execute(
                "update revisions set created_at = $3::timestamptz - make_interval(days => $2) where document_id = (select id from documents where path = $1)",
                &[&path, &days, &at],
            )
            .await
            .unwrap();
    }

    async fn opened(&self, person: &Principal, path: &str) {
        self.reads.opened(&self.view(person).await, path).await.unwrap();
    }

    async fn id(&self, path: &str) -> i32 {
        number(&self.wiki.read(path).await.unwrap()["id"])
    }

    /// How many times `Fees.md` was opened.
    async fn fees(&self) -> i32 {
        self.reads.of(self.id("Fees.md").await).await.unwrap()
    }

    /// The rows of `reads`, each as a document, a day and a number.
    async fn rows(&self) -> Vec<(i32, String, i32)> {
        let rows = self.kit.db().query("select document_id, day, views from reads order by document_id, day", &[]).await.unwrap();
        rows.iter().map(|row| (row.get("document_id"), row.get::<_, Day>("day").0, row.get("views"))).collect()
    }

    /// How many rows each table of the wiki has.
    async fn counts(&self) -> Vec<(String, i64)> {
        let db = self.kit.db();
        let tables = db
            .query("select table_name::text as name from information_schema.tables where table_schema = 'public' order by 1", &[])
            .await
            .unwrap();
        let mut counts = Vec::new();
        for table in tables.iter().map(|row| row.get::<_, String>("name")) {
            let rows: i64 = db.one(&format!("select count(*) as rows from \"{table}\""), &[]).await.unwrap().get("rows");
            counts.push((table, rows));
        }
        counts
    }

    /// What the tests of "how many times a document was opened" start from.
    async fn filled(self) -> Self {
        self.write("Start", vec![page("Fees.md", "text"), page("Rates.md", "text"), page("board/Plan.md", "text")]).await;
        self
    }

    /// `ask` of "the addresses of reading": with a body it is a POST that says where it comes
    /// from, and without one a GET.
    async fn ask(&self, path: &str, token: &str, body: Option<Value>) -> Answer {
        let authorization = format!("Bearer {token}");
        let mut headers = Vec::new();
        if !token.is_empty() {
            headers.push(("authorization", authorization.as_str()));
        }
        if body.is_some() {
            headers.extend([("content-type", "application/json"), ("origin", BASE)]);
        }
        self.kit.send(if body.is_some() { "POST" } else { "GET" }, path, &headers, body.map(|body| body.to_string())).await
    }

    async fn read(&self, token: &str, path: &str) -> Answer {
        self.ask("/api/read", token, Some(json!({ "path": path }))).await
    }
}

fn paths(rows: &[impl serde::Serialize]) -> Vec<String> {
    rows.iter().map(|row| serde_json::to_value(row).unwrap()["path"].as_str().unwrap().to_owned()).collect()
}

// ---------------------------------------------------------------------------------------------
// the day a page is reviewed by

#[tokio::test]
async fn is_kept_with_the_document_and_leaves_with_the_key() {
    let world = world().await;
    world.write("Start", vec![page("Fees.md", "---\nreview: 2027-03-01\n---\nFees")]).await;
    let fees = world.wiki.read("Fees.md").await.unwrap();
    assert_eq!(fees["review_on"], "2027-03-01");
    world.write("No review", vec![EditInput::write("Fees.md", "Fees", Some(number(&fees["revision"])))]).await;
    assert_eq!(world.wiki.read("Fees.md").await.unwrap()["review_on"], Value::Null);
}

#[tokio::test]
async fn puts_in_the_upkeep_the_pages_whose_day_passed_or_comes_within_two_weeks_the_latest_first() {
    let world = world().await;
    let review = |offset: i64| format!("---\nreview: {}\n---\nx", day(offset));
    world
        .write(
            "Start",
            vec![
                page("Late.md", &review(-40)),
                page("Soon.md", &review(10)),
                page("Far.md", &review(90)),
                page("Gone.md", &review(-5)),
                page("board/Plan.md", &review(-1)),
            ],
        )
        .await;
    let gone = world.wiki.read("Gone.md").await.unwrap();
    let remove = EditInput {
        action: Action::Delete,
        path: "Gone.md".to_owned(),
        new_path: None,
        content: None,
        base_revision: gone["revision"].as_i64(),
    };
    world.write("Remove", vec![remove]).await;
    assert_eq!(
        json!(world.wiki.upkeep(&[]).await.unwrap().review),
        json!([
            { "path": "Late.md", "title": "Late", "review_on": day(-40), "days": -40 },
            { "path": "board/Plan.md", "title": "Plan", "review_on": day(-1), "days": -1 },
            { "path": "Soon.md", "title": "Soon", "review_on": day(10), "days": 10 },
        ])
    );
    assert_eq!(paths(&world.wiki.upkeep(&["board/".to_owned()]).await.unwrap().review), ["Late.md", "Soon.md"]);
}

#[tokio::test]
async fn puts_in_the_upkeep_what_nobody_changed_in_a_year_and_has_no_day_of_review() {
    let world = world().await;
    world
        .write(
            "Start",
            vec![
                page("Old.md", "text"),
                page("Older.mmd", "flowchart LR\n  a --> b\n"),
                page("Kept.md", &format!("---\nreview: {}\n---\nx", day(200))),
                page("New.md", "text"),
                page("board/Old.md", "text"),
                page("templates/Decision.md", "text"),
            ],
        )
        .await;
    for (path, days) in
        [("Old.md", 400), ("Older.mmd", 500), ("Kept.md", 600), ("New.md", 300), ("board/Old.md", 700), ("templates/Decision.md", 800)]
    {
        world.aged(path, days).await;
    }
    let old = world.wiki.upkeep(&["board/".to_owned()]).await.unwrap().old;
    let found: Vec<(&str, i64)> = old.iter().map(|one| (one["path"].as_str().unwrap(), one["days"].as_i64().unwrap())).collect();
    assert_eq!(found, [("Older.mmd", 500), ("Old.md", 400)]);
}

// ---------------------------------------------------------------------------------------------
// how many times a document was opened

#[tokio::test]
async fn counts_each_person_once_in_half_an_hour_and_never_an_agent() {
    let world = world().await.filled().await;
    world.opened(&world.ana, "Fees.md").await;
    world.opened(&world.ana, "Fees.md").await;
    world.opened(&world.bia, "Fees.md").await;
    world.opened(&world.agent, "Fees.md").await;
    assert_eq!(world.fees().await, 2);
    world.later(31);
    world.opened(&world.ana, "Fees.md").await;
    assert_eq!(world.fees().await, 3);
}

#[tokio::test]
async fn counts_every_visitor_since_one_is_not_told_from_another() {
    let world = world().await.filled().await;
    world.reads.opened(&world.visitor(), "Fees.md").await.unwrap();
    world.reads.opened(&world.visitor(), "Fees.md").await.unwrap();
    assert_eq!(world.fees().await, 2);
}

#[tokio::test]
async fn counts_the_last_thirty_days_and_forgets_what_is_older_than_four_hundred() {
    let world = world().await.filled().await;
    world.opened(&world.ana, "Fees.md").await;
    world.later(29 * 24 * 60);
    world.opened(&world.ana, "Fees.md").await;
    assert_eq!(world.fees().await, 2);
    world.later(2 * 24 * 60);
    assert_eq!(world.fees().await, 1);
    world.later(400 * 24 * 60);
    world.opened(&world.ana, "Rates.md").await;
    let rows = world.kit.db().one("select count(*)::int as rows from reads", &[]).await.unwrap();
    assert_eq!(rows.get::<_, i32>("rows"), 1);
}

#[tokio::test]
async fn does_not_count_a_document_that_the_reader_does_not_read_or_one_that_was_deleted() {
    let world = world().await.filled().await;
    world.kit.principals().close("board", &[], &[], Mode::Read).await.unwrap();
    let closed = world.reads.opened(&world.view(&world.bia).await, "board/Plan.md").await.unwrap_err();
    assert_eq!(closed.to_string(), "There is no document at `board/Plan.md`.");
    let nothing = world.reads.opened(&world.view(&world.bia).await, "Nothing.md").await.unwrap_err();
    assert!(nothing.to_string().contains("There is no document"));
    // The test of the Node server stopped here. The rest is what its name says, and what its
    // lines imply.
    assert_eq!((closed.status(), nothing.status()), (404, 404));
    let rates = world.wiki.read("Rates.md").await.unwrap();
    let remove = EditInput {
        action: Action::Delete,
        path: "Rates.md".to_owned(),
        new_path: None,
        content: None,
        base_revision: rates["revision"].as_i64(),
    };
    world.write("Remove", vec![remove]).await;
    // A person reads what was deleted, and that is not a reading. A visitor does not read it.
    world.opened(&world.ana, "Rates.md").await;
    assert_eq!(world.reads.opened(&world.visitor(), "Rates.md").await.unwrap_err().status(), 404);
    assert_eq!(world.rows().await, []);
}

#[tokio::test]
async fn gives_the_upkeep_the_most_opened_in_thirty_days_without_the_folders_that_the_reader_does_not_read() {
    let world = world().await.filled().await;
    for (person, path) in [(&world.ana, "Fees.md"), (&world.bia, "Fees.md"), (&world.ana, "Rates.md"), (&world.ana, "board/Plan.md")] {
        world.opened(person, path).await;
    }
    world.later(60);
    world.opened(&world.ana, "board/Plan.md").await;
    world.opened(&world.bia, "board/Plan.md").await;
    assert_eq!(
        json!(world.reads.summary(&world.view(&world.ana).await).await.unwrap().most),
        json!([
            { "path": "board/Plan.md", "title": "Plan", "views": 3 },
            { "path": "Fees.md", "title": "Fees", "views": 2 },
            { "path": "Rates.md", "title": "Rates", "views": 1 },
        ])
    );
    world.kit.principals().close("board", &[], &[], Mode::Read).await.unwrap();
    assert_eq!(paths(&world.reads.summary(&world.view(&world.bia).await).await.unwrap().most), ["Fees.md", "Rates.md"]);
}

#[tokio::test]
async fn lists_what_nobody_opened_in_ninety_days_only_after_counting_for_ninety_days() {
    let world = world().await.filled().await;
    for path in ["Fees.md", "Rates.md", "board/Plan.md"] {
        world.written_before(path, 120).await;
    }
    world.opened(&world.ana, "Fees.md").await;
    let summary = world.reads.summary(&world.view(&world.ana).await).await.unwrap();
    assert_eq!((summary.since.as_deref(), &summary.unopened), (Some("2026-12-23"), &None));
    world.later(91 * 24 * 60);
    world.opened(&world.ana, "Rates.md").await;
    let summary = world.reads.summary(&world.view(&world.ana).await).await.unwrap();
    assert_eq!(paths(&summary.unopened.unwrap()), ["board/Plan.md", "Fees.md"]);
}

// ---------------------------------------------------------------------------------------------
// the addresses of reading

#[tokio::test]
async fn count_a_visitor_of_a_public_wiki_and_nobody_who_did_not_sign_in_to_a_private_one() {
    let world = world().await;
    world.write("Start", vec![page("Fees.md", &format!("---\nreview: {}\n---\nFees", day(-3)))]).await;
    assert_eq!(world.read("", "Fees.md").await.status, 401);
    world.kit.principals().set_public(true).await.unwrap();
    assert_eq!(world.read("", "Fees.md").await.status, 200);
    assert_eq!(world.read(&world.ana_token, "Fees.md").await.status, 200);
    // A visitor is not told how many people read a page.
    let visitor = world.kit.bearer("", "/api/document?path=Fees.md", None).await.json();
    assert_eq!((&visitor["views"], &visitor["review_on"]), (&Value::Null, &json!(day(-3))));
    let ana = world.kit.bearer(&world.ana_token, "/api/document?path=Fees.md", None).await.json();
    assert_eq!((&ana["views"], &ana["review_on"]), (&json!(2), &json!(day(-3))));
    let upkeep = world.kit.bearer(&world.ana_token, "/api/upkeep", None).await.json();
    assert_eq!(upkeep["review"], json!([{ "path": "Fees.md", "title": "Fees", "review_on": day(-3), "days": -3 }]));
    assert_eq!(upkeep["reading"]["most"], json!([{ "path": "Fees.md", "title": "Fees", "views": 2 }]));
}

// ---------------------------------------------------------------------------------------------
// What the tests of the Node server left out.

#[tokio::test]
async fn keeps_a_number_for_a_document_and_a_day_and_never_who_opened_it() {
    let world = world().await.filled().await;
    let (fees, plan) = (world.id("Fees.md").await, world.id("board/Plan.md").await);
    let before = world.counts().await;
    world.opened(&world.ana, "Fees.md").await;
    world.opened(&world.bia, "Fees.md").await;
    world.opened(&world.agent, "Fees.md").await;
    world.reads.opened(&world.visitor(), "board/Plan.md").await.unwrap();
    world.later(24 * 60);
    world.opened(&world.bia, "Fees.md").await;
    assert_eq!(
        world.rows().await,
        [(fees, "2026-12-23".to_owned(), 2), (fees, "2026-12-24".to_owned(), 1), (plan, "2026-12-23".to_owned(), 1)]
    );
    // The table has a document, a day and a number, and no column for a person.
    let columns = world
        .kit
        .db()
        .query("select column_name::text as name from information_schema.columns where table_name = 'reads' order by ordinal_position", &[])
        .await
        .unwrap();
    assert_eq!(columns.iter().map(|row| row.get::<_, String>("name")).collect::<Vec<_>>(), ["document_id", "day", "views"]);
    // No other table learned of it: every table of the wiki has the rows that it had.
    let after = world.counts().await;
    let changed: Vec<&str> =
        before.iter().zip(&after).filter(|(before, after)| before != after).map(|(before, _)| before.0.as_str()).collect();
    assert_eq!(changed, ["reads"]);
    // What the upkeep says of it names documents and numbers only.
    let summary = json!(world.reads.summary(&world.view(&world.ana).await).await.unwrap());
    assert_eq!(
        summary,
        json!({ "since": "2026-12-23", "most": [{ "path": "Fees.md", "title": "Fees", "views": 3 }, { "path": "board/Plan.md", "title": "Plan", "views": 1 }], "unopened": null })
    );
    assert_eq!(summary.as_object().unwrap().keys().collect::<Vec<_>>(), ["since", "most", "unopened"]);
}

#[tokio::test]
async fn counts_a_person_again_only_after_half_an_hour_document_by_document() {
    let world = world().await.filled().await;
    world.opened(&world.ana, "Fees.md").await;
    world.later(29);
    // One minute short of half an hour, and another document in between.
    world.opened(&world.ana, "Fees.md").await;
    world.opened(&world.ana, "Rates.md").await;
    assert_eq!(world.fees().await, 1);
    world.later(1);
    world.opened(&world.ana, "Fees.md").await;
    assert_eq!(world.fees().await, 2);
    // The half hour is counted from the reading that was counted, not from the last try.
    world.later(29);
    world.opened(&world.ana, "Fees.md").await;
    assert_eq!(world.fees().await, 2);
    // By another spelling of its path it is the same document.
    world.opened(&world.ana, "fees").await;
    assert_eq!(world.fees().await, 2);
    assert_eq!(world.reads.of(world.id("Rates.md").await).await.unwrap(), 1);
    // A document that nobody opened, and a number that is no document.
    assert_eq!(world.reads.of(world.id("board/Plan.md").await).await.unwrap(), 0);
    assert_eq!(world.reads.of(99_999).await.unwrap(), 0);
}

#[tokio::test]
async fn keeps_out_of_the_upkeep_what_is_deleted_what_is_a_file_what_is_a_template_and_what_is_new() {
    let world = world().await.filled().await;
    world
        .write(
            "More",
            vec![
                page("templates/Decision.md", "text"),
                page(
                    "pictures/dot.png",
                    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==",
                ),
                page("New.md", "text"),
                page("Gone.md", "text"),
            ],
        )
        .await;
    for path in ["Fees.md", "Rates.md", "board/Plan.md", "templates/Decision.md", "pictures/dot.png", "Gone.md"] {
        world.written_before(path, 120).await;
    }
    // Written thirty days from now: sixty-one days old when the clock is ninety-one days ahead.
    world.written_before("New.md", -30).await;
    world.opened(&world.ana, "Gone.md").await;
    world.opened(&world.ana, "Rates.md").await;
    let gone = world.wiki.read("Gone.md").await.unwrap();
    let remove = EditInput {
        action: Action::Delete,
        path: "Gone.md".to_owned(),
        new_path: None,
        content: None,
        base_revision: gone["revision"].as_i64(),
    };
    world.write("Remove", vec![remove]).await;
    // Nothing is listed until the first count is ninety days old.
    world.later(89 * 24 * 60);
    assert_eq!(world.reads.summary(&world.view(&world.ana).await).await.unwrap().unopened, None);
    world.later(2 * 24 * 60);
    world.opened(&world.ana, "Fees.md").await;
    let summary = world.reads.summary(&world.view(&world.ana).await).await.unwrap();
    assert_eq!(json!(summary.most), json!([{ "path": "Fees.md", "title": "Fees", "views": 1 }]));
    // Rates was opened ninety-one days ago, which is not within ninety.
    assert_eq!(json!(summary.unopened), json!([{ "path": "board/Plan.md", "title": "Plan" }, { "path": "Rates.md", "title": "Rates" }]));
    // Bia does not read the board.
    world.kit.principals().close("board", &[], &[], Mode::Read).await.unwrap();
    let summary = world.reads.summary(&world.view(&world.bia).await).await.unwrap();
    assert_eq!(paths(&summary.unopened.unwrap()), ["Rates.md"]);
}

#[tokio::test]
async fn refuses_a_reading_of_what_is_not_read_and_a_body_that_is_not_a_path() {
    let world = world().await.filled().await;
    let (_, bia) = world.kit.create("Bia again", Kind::Person, Role::Reader, None).await;
    let (_, agent) = world.kit.create("bot", Kind::Agent, Role::Reader, None).await;
    world.kit.principals().close("board", &[], &[], Mode::Read).await.unwrap();
    let nobody = json!({ "error": "Sign in first." });

    // A wiki that is not public: nobody who did not sign in, whatever the body.
    for body in [json!({ "path": "Fees.md" }), json!({}), json!({ "path": "board/Plan.md" })] {
        let refused = world.ask("/api/read", "", Some(body)).await;
        assert_eq!((refused.status, refused.json()), (401, nobody.clone()));
    }
    let invented = world.read("lw_invented_invented_invented", "Fees.md").await;
    assert_eq!((invented.status, invented.json()), (401, nobody.clone()));

    world.kit.principals().set_public(true).await.unwrap();
    for token in ["", bia.as_str(), agent.as_str()] {
        // A closed folder and a path with nothing answer as one another.
        for path in ["board/Plan.md", "board/plan", "Nothing.md", "", "../Fees.md"] {
            let refused = world.read(token, path).await;
            assert_eq!(
                (refused.status, refused.json()),
                (404, json!({ "error": format!("There is no document at `{path}`.") })),
                "{token} {path}"
            );
        }
        for (body, words) in [
            (json!({}), "The request is not valid: Invalid input: expected string, received undefined"),
            (json!({ "path": 5 }), "The request is not valid: Invalid input: expected string, received number"),
            (json!({ "path": null }), "The request is not valid: Invalid input: expected string, received null"),
            (json!({ "path": ["Fees.md"] }), "The request is not valid: Invalid input: expected string, received array"),
            (json!(["Fees.md"]), "The request is not valid: Invalid input: expected object, received array"),
            (json!("Fees.md"), "The request is not valid: Invalid input: expected object, received string"),
            (Value::Null, "The request is not valid: Invalid input: expected object, received null"),
        ] {
            let refused = world.ask("/api/read", token, Some(body.clone())).await;
            assert_eq!((refused.status, refused.error().as_str()), (400, words), "{token} {body}");
        }
    }
    // A request that writes comes from the screens, for a visitor as for anyone.
    let elsewhere = world
        .kit
        .send(
            "POST",
            "/api/read",
            &[("content-type", "application/json"), ("origin", "http://evil.test")],
            Some(json!({ "path": "Fees.md" }).to_string()),
        )
        .await;
    assert_eq!((elsewhere.status, elsewhere.error().as_str()), (403, "The request does not come from the wiki."));
    let plain =
        world.kit.send("POST", "/api/read", &[("content-type", "text/plain")], Some(json!({ "path": "Fees.md" }).to_string())).await;
    assert_eq!(plain.status, 403);
    // The address is told, and tells nothing: a visitor may not ask it for a number.
    assert_eq!(world.ask("/api/read", "", None).await.status, 401);
    assert_eq!(world.ask("/api/read", &bia, None).await.status, 404);
    // Nothing of the above was counted.
    assert_eq!(world.rows().await, []);

    // What is counted: the visitor each time, the person once, the agent never, and the
    // answer says nothing.
    for token in ["", "", bia.as_str(), bia.as_str(), agent.as_str()] {
        let counted = world.read(token, "Fees.md").await;
        assert_eq!((counted.status, counted.json()), (200, json!({})), "{token}");
    }
    assert_eq!(world.rows().await.iter().map(|(_, _, views)| *views).collect::<Vec<_>>(), [3]);
    // A key that the address does not know is dropped.
    assert_eq!(world.ask("/api/read", "", Some(json!({ "path": "Rates.md", "who": "Bia" }))).await.status, 200);
}
