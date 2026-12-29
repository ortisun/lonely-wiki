//! The tables of the wiki: that a published migration is never edited, that a database is
//! migrated once, and how the database is spoken to.
//!
//! `fixtures/server/migrations.json` holds every published version, statement by statement. It
//! was written from the list of the Node server on its last day, when the two servers had the
//! same 14 versions. A version that is in the file ran in the databases that exist, so
//! `migrations.rs` must still say it letter for letter.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use std::path::PathBuf;

use kit::Kit;
use serde::{Deserialize, Serialize};
use wiki_pp_server::db::Queries as _;
use wiki_pp_server::migrations::MIGRATIONS;

/// `fixtures/server/migrations.json`: what the file is, and the statements of each version.
#[derive(Deserialize, Serialize)]
struct Published {
    about: String,
    versions: Vec<Vec<String>>,
}

fn file() -> PathBuf {
    std::env::var("SERVER_FIXTURES")
        .map_or_else(|_| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/server"), PathBuf::from)
        .join("migrations.json")
}

#[test]
fn the_published_migrations_are_never_edited() {
    let mut published: Published = serde_json::from_str(&std::fs::read_to_string(file()).unwrap()).unwrap();
    assert!(published.versions.len() >= 14, "fixtures/server/migrations.json has {} versions", published.versions.len());
    let ours: Vec<Vec<String>> = MIGRATIONS.iter().map(|group| group.iter().map(|statement| (*statement).to_owned()).collect()).collect();
    assert!(
        ours.len() >= published.versions.len(),
        "{} versions are published and migrations.rs has {}: a published version is never taken away",
        published.versions.len(),
        ours.len()
    );
    for (version, (mine, theirs)) in ours.iter().zip(&published.versions).enumerate() {
        assert_eq!(
            mine,
            theirs,
            "version {} is published and migrations.rs says it differently. Leave it as it is in fixtures/server/migrations.json, and write the change as a new version",
            version + 1
        );
    }
    if ours.len() == published.versions.len() {
        return;
    }
    // A new version is published by the person who adds it, once: the file never changes a
    // version that it already holds.
    assert!(
        std::env::var("UPDATE_FIXTURES").as_deref() == Ok("1"),
        "migrations.rs has {} versions and fixtures/server/migrations.json has {}. Add the new ones to the file: UPDATE_FIXTURES=1 cargo test -p wiki-pp-server --test migrations the_published",
        ours.len(),
        published.versions.len()
    );
    published.versions.extend_from_slice(&ours[published.versions.len()..]);
    std::fs::write(file(), serde_json::to_string_pretty(&published).unwrap() + "\n").unwrap();
}

#[tokio::test]
async fn a_database_is_migrated_once_and_says_its_version() {
    let kit = Kit::new().await;
    let versions = kit.db().query("select version from migrations order by version", &[]).await.unwrap();
    let versions: Vec<i32> = versions.iter().map(|row| row.get("version")).collect();
    assert_eq!(versions, (1..=i32::try_from(MIGRATIONS.len()).unwrap()).collect::<Vec<_>>());
    // A second start changes nothing.
    kit.db().migrate().await.unwrap();
    let count: i64 = kit.db().one("select count(*) from migrations", &[]).await.unwrap().get(0);
    assert_eq!(count, i64::try_from(MIGRATIONS.len()).unwrap());
}

#[tokio::test]
async fn upgrading_a_wiki_from_version_17_keeps_data_and_rolls_back_on_failure() {
    let kit = Kit::new().await;
    let db = kit.db();
    db.run("drop table room_messages, room_members, author_rooms; delete from migrations where version > 17").await.unwrap();
    db.run("insert into settings (key, value) values ('upgrade-test', 'old')").await.unwrap();
    // A name collision must not leave a partial upgrade behind.
    db.run("create table room_messages (id int)").await.unwrap();
    assert!(db.migrate().await.is_err());
    let row = db.one("select max(version), to_regclass('author_rooms') is null as absent from migrations", &[]).await.unwrap();
    assert_eq!(row.get::<_, i32>(0), 17);
    assert!(row.get::<_, bool>("absent"));
    db.run("drop table room_messages").await.unwrap();
    db.migrate().await.unwrap();
    db.migrate().await.unwrap();
    db.query("select provider, prior_text, applied_by from room_messages limit 0", &[]).await.unwrap();
    let row = db.one("select value from settings where key = 'upgrade-test'", &[]).await.unwrap();
    assert_eq!(row.get::<_, String>(0), "old");
}

#[tokio::test]
async fn a_gap_or_a_newer_database_stops_the_upgrade() {
    let kit = Kit::new().await;
    let db = kit.db();
    db.run("delete from migrations where version = 2").await.unwrap();
    assert!(db.migrate().await.is_err());
    db.run("insert into migrations (version) values (2), (999999)").await.unwrap();
    assert!(db.migrate().await.is_err());
}

#[tokio::test]
async fn a_transaction_keeps_what_it_did_only_when_it_is_committed() {
    let kit = Kit::new().await;
    let tx = kit.db().begin().await.unwrap();
    tx.execute("insert into settings (key, value) values ('a', '1')", &[]).await.unwrap();
    tx.commit().await.unwrap();
    {
        let tx = kit.db().begin().await.unwrap();
        tx.execute("insert into settings (key, value) values ('b', '2')", &[]).await.unwrap();
        // Dropped without a commit, as when a `?` returns early.
    }
    let tx = kit.db().begin().await.unwrap();
    tx.execute("insert into settings (key, value) values ('c', '3')", &[]).await.unwrap();
    tx.rollback().await.unwrap();
    // A statement that fails ends its transaction, and the connection is still good afterwards.
    let tx = kit.db().begin().await.unwrap();
    assert!(tx.execute("insert into settings (key, value) values ('a', 'again')", &[]).await.is_err());
    drop(tx);
    for _ in 0..8 {
        let keys = kit.db().query("select key from settings order by key", &[]).await.unwrap();
        assert_eq!(keys.iter().map(|row| row.get::<_, String>("key")).collect::<Vec<_>>(), ["a"]);
    }
}

#[tokio::test]
async fn a_row_is_written_as_json_as_the_driver_of_node_writes_it() {
    let kit = Kit::new().await;
    let row = kit
        .db()
        .json_first(
            "select 7 as whole, 7::bigint as large, 1.5::float8 as part, 2::float4 as round, true as yes, 'x'::text as words, null::text as nothing,
               array[1, 2]::int[] as numbers, array['a', null]::text[] as texts, '{}'::int[] as none, '{\"a\": [1]}'::jsonb as held,
               timestamptz '2026-12-24 12:00:00.123456+00' as moment, $1::int as given",
            &[&5_i32],
        )
        .await
        .unwrap()
        .unwrap();
    // The text is what `JSON.stringify` writes for the row that `pg` of Node gives for the same statement.
    assert_eq!(
        wiki_pp_core::js::stringify(&row),
        r#"{"whole":7,"large":"7","part":1.5,"round":2,"yes":true,"words":"x","nothing":null,"numbers":[1,2],"texts":["a",null],"none":[],"held":{"a":[1]},"moment":"2026-12-24T12:00:00.123Z","given":5}"#
    );
    let refused = kit.db().json("select '1 day'::interval as waited", &[]).await.unwrap_err();
    assert!(refused.to_string().contains("`waited` has the type interval"), "{refused}");
}
