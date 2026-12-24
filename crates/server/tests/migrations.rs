//! The tables of the Rust server are the tables of the Node server: the same statements, in
//! the same order, kept in the same table `migrations`. This test lives while the Node server
//! exists, and fails when one list changes without the other.

#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test, as the test itself does")]

mod kit;

use kit::Kit;
use lonely_wiki_server::db::Queries as _;
use lonely_wiki_server::migrations::MIGRATIONS;

/// The statements of `const MIGRATIONS` in `apps/server/src/db.ts`, group by group: each is a
/// text between backticks, with nothing put into it.
fn of_the_typescript() -> Vec<Vec<String>> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../apps/server/src/db.ts");
    let source = std::fs::read_to_string(path).expect("apps/server/src/db.ts is read");
    let start = source.find("const MIGRATIONS").expect("db.ts has the list MIGRATIONS");
    let list = &source[start + source[start..].find("= [").expect("the list starts with `= [`") + 2..];
    let (mut groups, mut depth) = (Vec::<Vec<String>>::new(), 0);
    let mut rest = list.char_indices().peekable();
    while let Some((place, character)) = rest.next() {
        match character {
            '/' if list[place..].starts_with("//") => {
                // A comment runs to the end of its line.
                while rest.next_if(|(_, next)| *next != '\n').is_some() {}
            }
            '[' => {
                depth += 1;
                if depth == 2 {
                    groups.push(Vec::new());
                }
            }
            ']' => {
                depth -= 1;
                if depth == 0 {
                    return groups;
                }
            }
            '`' => {
                let end = place + 1 + list[place + 1..].find('`').expect("a statement ends with a backtick");
                let statement = &list[place + 1..end];
                assert!(
                    !statement.contains("${") && !statement.contains('\\'),
                    "a migration is plain text, and this one is not: {statement}"
                );
                groups.last_mut().expect("a statement is inside a group").push(statement.to_owned());
                while rest.next_if(|(next, _)| *next <= end).is_some() {}
            }
            _ => {}
        }
    }
    panic!("the list MIGRATIONS of db.ts does not end");
}

#[test]
fn the_migrations_are_the_ones_of_the_node_server() {
    let node = of_the_typescript();
    assert!(node.len() >= 13, "db.ts has {} groups of migrations", node.len());
    let rust: Vec<Vec<String>> = MIGRATIONS.iter().map(|group| group.iter().map(|statement| (*statement).to_owned()).collect()).collect();
    assert_eq!(rust.len(), node.len(), "the Rust server has {} versions and apps/server/src/db.ts has {}", rust.len(), node.len());
    for (version, (ours, theirs)) in rust.iter().zip(&node).enumerate() {
        assert_eq!(ours, theirs, "version {} differs from apps/server/src/db.ts", version + 1);
    }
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
        lonely_wiki_core::js::stringify(&row),
        r#"{"whole":7,"large":"7","part":1.5,"round":2,"yes":true,"words":"x","nothing":null,"numbers":[1,2],"texts":["a",null],"none":[],"held":{"a":[1]},"moment":"2026-12-24T12:00:00.123Z","given":5}"#
    );
    let refused = kit.db().json("select '1 day'::interval as waited", &[]).await.unwrap_err();
    assert!(refused.to_string().contains("`waited` has the type interval"), "{refused}");
}
