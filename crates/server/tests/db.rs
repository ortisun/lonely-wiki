//! The pool of the database: statements that share connections, and transactions that do not.
//! `src/db.rs` says why. Each test asks a real PostgreSQL, with a pool of a size that the test
//! names, on the database of a kit.
#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test")]

mod kit;

use std::time::{Duration, Instant};

use futures_util::future::join_all;
use kit::Kit;
use lonely_wiki_core::js::stringify;
use lonely_wiki_server::db::{AsJson, Db, Queries, json_text, row_to_json};

/// A pool of `most` connections on the database of a kit.
async fn pool(kit: &Kit, most: usize) -> Db {
    let name: String = kit.db().one("select current_database() as name", &[]).await.unwrap().get("name");
    let mut config: tokio_postgres::Config = std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    config.dbname(&name);
    // Each pool says its own name, so that its connections are counted apart from the kit's.
    config.application_name(format!("pool-of-{most}"));
    Db::of(config, most).unwrap()
}

/// How many connections a pool named as [`pool`] names it has open.
async fn open(kit: &Kit, most: usize) -> i64 {
    kit.db()
        .one(
            "select count(*) as open from pg_stat_activity where datname = current_database() and application_name = $1",
            &[&format!("pool-of-{most}")],
        )
        .await
        .unwrap()
        .get("open")
}

#[tokio::test]
async fn more_statements_than_connections_are_each_answered_with_their_own_rows() {
    let kit = Kit::new().await;
    for most in [1, 2, 4] {
        let db = pool(&kit, most).await;
        let asked = (0..300_i32).map(|number| {
            let db = db.clone();
            async move {
                let text = format!("row {number}");
                let row =
                    db.one("select $1::int * 2 as twice, $2::text as said, pg_backend_pid() as pid", &[&number, &text]).await.unwrap();
                (row.get::<_, i32>("twice"), row.get::<_, String>("said"), row.get::<_, i32>("pid"))
            }
        });
        let answers = join_all(asked).await;
        for (number, (twice, said, _)) in answers.iter().enumerate() {
            assert_eq!((*twice, said.as_str()), (i32::try_from(number).unwrap() * 2, format!("row {number}").as_str()));
        }
        // The pool never opens more than it was given, however many are asked at once.
        let pids: std::collections::HashSet<i32> = answers.iter().map(|(_, _, pid)| *pid).collect();
        assert!(pids.len() <= most, "{} connections answered a pool of {most}", pids.len());
        assert!(open(&kit, most).await <= i64::try_from(most).unwrap());
        db.close();
    }
}

#[tokio::test]
async fn a_statement_that_fails_does_not_touch_the_others_on_its_connection() {
    let kit = Kit::new().await;
    // One connection, so that every statement is sent on it, before and after the one that fails.
    let db = pool(&kit, 1).await;
    let asked = (0..60_i32).map(|number| {
        let db = db.clone();
        async move {
            if number % 7 == 3 {
                db.one("select 1 / ($1::int - $1::int) as never", &[&number]).await.map(|_| -1)
            } else {
                db.one("select $1::int as same", &[&number]).await.map(|row| row.get::<_, i32>("same"))
            }
        }
    });
    for (number, answer) in join_all(asked).await.into_iter().enumerate() {
        let number = i32::try_from(number).unwrap();
        if number % 7 == 3 {
            assert!(answer.is_err(), "a division by zero is an error");
        } else {
            assert_eq!(answer.unwrap(), number);
        }
    }
    // Each statement was its own transaction: what one wrote stays when the next one fails.
    db.run("create table kept_rows (n int)").await.unwrap();
    let (kept, failed, counted) = tokio::join!(
        db.execute("insert into kept_rows values (1)", &[]),
        db.execute("insert into kept_rows values (1 / 0)", &[]),
        db.one("select 1 as one", &[]),
    );
    assert!(kept.is_ok() && failed.is_err() && counted.is_ok());
    assert_eq!(db.one("select count(*) as rows from kept_rows", &[]).await.unwrap().get::<_, i64>("rows"), 1);
    db.close();
}

#[tokio::test]
async fn a_transaction_has_a_connection_of_its_own_while_statements_are_asked() {
    let kit = Kit::new().await;
    // Five connections: the statements share four of them, and one is left for a transaction.
    let db = pool(&kit, 5).await;
    db.run("create table counted (n int)").await.unwrap();
    let busy = db.clone();
    let asking = tokio::spawn(async move {
        let until = Instant::now() + Duration::from_millis(1500);
        let mut asked = 0;
        while Instant::now() < until {
            join_all((0..40).map(|_| busy.one("select pg_sleep(0.002)::text as slept", &[]))).await;
            asked += 40;
        }
        asked
    });
    tokio::time::sleep(Duration::from_millis(200)).await;
    // The statements never stop, and the transaction begins all the same.
    let tx = tokio::time::timeout(Duration::from_millis(1000), db.begin()).await.expect("a transaction finds a connection").unwrap();
    tx.execute("insert into counted values (1)", &[]).await.unwrap();
    // What a transaction wrote is seen by nobody until it is committed: no statement of the
    // pool was sent on its connection.
    for _ in 0..50 {
        assert_eq!(db.one("select count(*) as rows from counted", &[]).await.unwrap().get::<_, i64>("rows"), 0);
    }
    tx.commit().await.unwrap();
    assert_eq!(db.one("select count(*) as rows from counted", &[]).await.unwrap().get::<_, i64>("rows"), 1);
    assert!(asking.await.unwrap() >= 40);
    db.close();
}

#[tokio::test]
async fn a_transaction_that_is_rolled_back_leaves_nothing_on_a_shared_connection() {
    let kit = Kit::new().await;
    let db = pool(&kit, 2).await;
    db.run("create table counted (n int)").await.unwrap();
    for _ in 0..20 {
        let tx = db.begin().await.unwrap();
        tx.execute("insert into counted values (1)", &[]).await.unwrap();
        // Statements of the pool at the same time: none is inside the transaction.
        let seen = join_all(
            (0..10).map(|_| db.one("select count(*) as rows, pg_current_xact_id_if_assigned()::text as inside from counted", &[])),
        )
        .await;
        for row in seen {
            let row = row.unwrap();
            assert_eq!((row.get::<_, i64>("rows"), row.get::<_, Option<String>>("inside")), (0, None));
        }
        tx.rollback().await.unwrap();
    }
    assert_eq!(db.one("select count(*) as rows from counted", &[]).await.unwrap().get::<_, i64>("rows"), 0);
    db.close();
}

#[tokio::test]
async fn a_slow_statement_does_not_hold_the_ones_that_come_after_it() {
    let kit = Kit::new().await;
    let db = pool(&kit, 4).await;
    let slow = db.clone();
    let sleeping = tokio::spawn(async move { slow.one("select pg_sleep(1.5)::text as slept", &[]).await.map(|_| ()) });
    tokio::time::sleep(Duration::from_millis(100)).await;
    let started = Instant::now();
    // A free connection is taken before a busy one is shared.
    for _ in 0..20 {
        db.one("select 1 as one", &[]).await.unwrap();
    }
    assert!(started.elapsed() < Duration::from_millis(1000), "the quick statements waited {:?}", started.elapsed());
    sleeping.await.unwrap().unwrap();
    db.close();
}

#[tokio::test]
async fn a_statement_that_nobody_waits_for_gives_its_connection_back() {
    let kit = Kit::new().await;
    let db = pool(&kit, 1).await;
    for _ in 0..30 {
        // The one who asked leaves before the answer, as a browser that closes a page does.
        let left = tokio::time::timeout(Duration::from_millis(5), db.one("select pg_sleep(0.05)::text as slept", &[])).await;
        assert!(left.is_err());
    }
    assert_eq!(db.one("select 7 as seven", &[]).await.unwrap().get::<_, i32>("seven"), 7);
    // And a transaction still finds the one connection.
    let tx = tokio::time::timeout(Duration::from_secs(5), db.begin()).await.expect("the connection came back").unwrap();
    tx.commit().await.unwrap();
    db.close();
}

#[tokio::test]
async fn a_closed_pool_answers_no_statement() {
    let kit = Kit::new().await;
    let db = pool(&kit, 2).await;
    let slow = db.clone();
    let sleeping = tokio::spawn(async move { slow.one("select pg_sleep(0.3)::text as slept", &[]).await.map(|_| ()) });
    tokio::time::sleep(Duration::from_millis(50)).await;
    db.close();
    // Not on a connection that is still answering either.
    assert!(db.one("select 1 as one", &[]).await.is_err());
    assert!(db.begin().await.is_err());
    let _ = sleeping.await.unwrap();
}

#[tokio::test]
async fn a_row_is_written_as_json_the_same_way_with_and_without_a_value_of_it() {
    let kit = Kit::new().await;
    let db = kit.db();
    // Every type that a row is read as, each with a value, with nothing, and in a list.
    let rows = db
        .query(
            r#"select * from (values
                (true, 7::int2, -8::int4, 9007199254740993::int8, 1.5::float4, 3::float8, 'text "quoted" é'::text, 'v'::varchar, 'ab'::char(3), 'n'::name,
                 '2026-12-25 10:11:12.3456+00'::timestamptz, '2026-12-25 10:11:12'::timestamp, '{"a":[1,2.0,null],"b":"é"}'::json, '{"z":1,"a":{"k":1e21}}'::jsonb,
                 array[true,null,false], array[1,null]::int2[], array[2,null]::int4[], array[9007199254740993,null]::int8[], array['a',null,'"']::text[],
                 array['x']::varchar[], array['2026-12-25 10:11:12+00'::timestamptz, null], 'documents'::regclass::oid, 'NaN'::float8, 'Infinity'::float4, 1e21::float8),
                (null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null, null),
                (false, 0::int2, 0, 0, 0, -0.0::float8, '', '', '', '', 'epoch'::timestamptz, 'epoch'::timestamp, 'null'::json, '[]'::jsonb,
                 '{}'::bool[], '{}'::int2[], '{}'::int4[], '{}'::int8[], '{}'::text[], '{}'::varchar[], '{}'::timestamptz[], 0::oid, 0.1::float8, 0.1::float4, 1e-7::float8)
            ) as t (truth, small, whole, big, single, double, words, shorter, padded, named, moment, plain_moment, object, packed,
                    truths, smalls, wholes, bigs, texts, shorts, moments, number, not_one, endless, large)"#,
            &[],
        )
        .await
        .unwrap();
    assert_eq!(rows.len(), 3);
    for row in &rows {
        let through = row_to_json(row).unwrap();
        assert_eq!(serde_json::to_value(AsJson(row)).unwrap(), through);
        assert_eq!(json_text(&AsJson(row)).unwrap(), stringify(&through));
    }
    let first = json_text(&AsJson(&rows[0])).unwrap();
    assert!(
        first.starts_with(
            r#"{"truth":true,"small":7,"whole":-8,"big":"9007199254740993","single":1.5,"double":3,"words":"text \"quoted\" é","#
        ),
        "{first}"
    );
    assert!(first.contains(r#""moment":"2026-12-25T10:11:12.345Z""#) && first.contains(r#""bigs":["9007199254740993",null]"#), "{first}");
    assert!(first.ends_with(r#""not_one":null,"endless":null,"large":1e+21}"#), "{first}");
    // A list of rows is the list of them.
    let all: Vec<AsJson<'_>> = rows.iter().map(AsJson).collect();
    let through: Vec<_> = rows.iter().map(|row| row_to_json(row).unwrap()).collect();
    assert_eq!(json_text(&all).unwrap(), stringify(&serde_json::Value::Array(through)));
    // A type that is not read as JSON is refused the same way.
    let odd = db.one("select '1 day'::interval as span", &[]).await.unwrap();
    assert!(row_to_json(&odd).is_err() && json_text(&AsJson(&odd)).is_err());
}
