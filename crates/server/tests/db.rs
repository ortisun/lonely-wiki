//! The pool of the database: statements that share connections, and transactions that do not.
//! `src/db.rs` says why. Each test asks a real PostgreSQL, with a pool of a size that the test
//! names, on the database of a kit.
#![allow(clippy::unwrap_used, reason = "a helper of a test fails the test")]

mod kit;

use std::time::{Duration, Instant};

use futures_util::future::join_all;
use kit::Kit;
use lonely_wiki_server::db::{Db, Queries};

/// A pool of `most` connections on the database of a kit, whose statements have no limit of time.
async fn pool(kit: &Kit, most: usize) -> Db {
    limited(kit, most, None).await
}

/// A pool of `most` connections on the database of a kit, whose statements have this limit of time.
async fn limited(kit: &Kit, most: usize, limit: Option<Duration>) -> Db {
    let name: String = kit.db().one("select current_database() as name", &[]).await.unwrap().get("name");
    let mut config: tokio_postgres::Config = std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    config.dbname(&name);
    // Each pool says its own name, so that its connections are counted apart from the kit's.
    config.application_name(format!("pool-of-{most}"));
    Db::of(config, most, limit).unwrap()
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

// ---------------------------------------------------------------------------------------------
// The limit of time of a statement

/// What a connection of a pool says of its limit, as PostgreSQL writes it.
async fn shown(db: &Db) -> String {
    db.one("show statement_timeout", &[]).await.unwrap().get(0)
}

#[tokio::test]
async fn a_statement_over_the_limit_is_cut_and_the_pool_answers_the_next_one() {
    let kit = Kit::new().await;
    let db = limited(&kit, 2, Some(Duration::from_millis(300))).await;
    assert_eq!(shown(&db).await, "300ms");
    let started = Instant::now();
    let cut = db.query("select pg_sleep(20)", &[]).await.unwrap_err();
    assert!(started.elapsed() >= Duration::from_millis(300) && started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    // The log says which limit, and the answer says nothing of the inside of the server.
    assert_eq!(cut.status(), 500);
    assert!(cut.to_string().contains("STATEMENT_TIMEOUT_SECONDS") && cut.to_string().contains("statement timeout"), "{cut}");
    assert_eq!(cut.body(), serde_json::json!({ "error": "The wiki failed to answer. The error is in its log." }));
    // The connection that was cut answers the next statement, and so does every other of the pool.
    for number in 0..6_i32 {
        assert_eq!(db.one("select $1::int + 1 as next", &[&number]).await.unwrap().get::<_, i32>("next"), number + 1);
    }
    // A statement under the limit is not cut, and the ones beside a statement that is cut are answered.
    let (slow, quick, under) =
        tokio::join!(db.query("select pg_sleep(20)", &[]), db.one("select 7 as seven", &[]), db.query("select pg_sleep(0.1)", &[]));
    assert!(slow.is_err() && under.is_ok());
    assert_eq!(quick.unwrap().get::<_, i32>("seven"), 7);

    // In a transaction, the statement that is cut ends the transaction, and nothing of it is kept.
    db.run("create table cut (id int)").await.unwrap();
    let tx = db.begin().await.unwrap();
    tx.execute("insert into cut values (1)", &[]).await.unwrap();
    assert!(tx.query("select pg_sleep(20)", &[]).await.is_err());
    assert!(tx.commit().await.is_ok());
    assert_eq!(db.one("select count(*) as rows from cut", &[]).await.unwrap().get::<_, i64>("rows"), 0);
    // The limit is of the connection: the transaction that comes next on it has it too.
    let tx = db.begin().await.unwrap();
    assert!(tx.query("select pg_sleep(20)", &[]).await.is_err());
    drop(tx);
    assert_eq!(shown(&db).await, "300ms");
    db.close();
}

#[tokio::test]
async fn a_pool_without_a_limit_cuts_nothing_and_a_limit_is_added_to_what_the_address_asks() {
    let kit = Kit::new().await;
    // No limit: the statement runs for as long as it takes.
    let free = pool(&kit, 1).await;
    assert_eq!(shown(&free).await, "0");
    assert!(free.query("select pg_sleep(0.5)", &[]).await.is_ok());
    free.close();
    // No time at all is no limit, and not a limit that cuts everything.
    let none = limited(&kit, 1, Some(Duration::ZERO)).await;
    assert_eq!(shown(&none).await, "0");
    none.close();
    // An address that asks PostgreSQL for options of its own keeps them, and gets the limit too.
    let name: String = kit.db().one("select current_database() as name", &[]).await.unwrap().get("name");
    let mut config: tokio_postgres::Config = std::env::var("TEST_DATABASE_URL").unwrap().parse().unwrap();
    config.dbname(&name);
    config.options("-c lock_timeout=4321 -c statement_timeout=9");
    let both = Db::of(config, 1, Some(Duration::from_secs(30))).unwrap();
    assert_eq!(shown(&both).await, "30s");
    assert_eq!(both.one("show lock_timeout", &[]).await.unwrap().get::<_, String>(0), "4321ms");
    both.close();
}

#[tokio::test]
async fn the_migrations_have_no_limit_of_time() {
    let kit = Kit::new().await;
    let db = limited(&kit, 2, Some(Duration::from_millis(200))).await;
    // Another server that migrates holds the lock of the migrations for longer than the limit.
    let other = pool(&kit, 1).await;
    let holding = other.begin().await.unwrap();
    holding.run("select pg_advisory_xact_lock(727001)").await.unwrap();
    let started = Instant::now();
    let (migrated, ()) = tokio::join!(db.migrate(), async {
        tokio::time::sleep(Duration::from_millis(900)).await;
        holding.commit().await.unwrap();
    });
    // The migration waited for the other one, past the limit, and was not cut.
    migrated.unwrap();
    assert!(started.elapsed() >= Duration::from_millis(900), "{:?}", started.elapsed());
    // The limit is back on the connection that migrated: it was lifted for that transaction only.
    for _ in 0..4 {
        assert_eq!(shown(&db).await, "200ms");
    }
    assert!(db.query("select pg_sleep(20)", &[]).await.is_err());
    other.close();
    db.close();
}

#[tokio::test]
async fn a_request_whose_statement_is_cut_answers_an_error_and_the_next_request_is_answered() {
    // The wiki of the test cuts a statement after 300 ms.
    let kit = Kit::with(|config| config.statement_timeout = Some(Duration::from_millis(300))).await;
    assert_eq!(shown(kit.db()).await, "300ms");
    let owner = kit.owner_token().await;
    assert_eq!(kit.bearer(&owner, "/api/webhooks", None).await.status, 200);
    // Someone else holds the table of the webhooks: every statement that reads it waits.
    let other = pool(&kit, 1).await;
    let holding = other.begin().await.unwrap();
    holding.run("lock table webhooks in access exclusive mode").await.unwrap();
    let started = Instant::now();
    let cut = kit.bearer(&owner, "/api/webhooks", None).await;
    assert!(started.elapsed() >= Duration::from_millis(300) && started.elapsed() < Duration::from_secs(10), "{:?}", started.elapsed());
    assert_eq!((cut.status, cut.error().as_str()), (500, "The wiki failed to answer. The error is in its log."));
    // What does not read that table is answered meanwhile, on the same pool.
    assert_eq!(kit.send("GET", "/health", &[], None).await.status, 200);
    assert_eq!(kit.bearer(&owner, "/api/documents", None).await.text(), "[]");
    // Several requests that are cut at once, more than the pool has connections, beside one that is not.
    let (cut, beside) =
        tokio::join!(join_all((0..8).map(|_| kit.bearer(&owner, "/api/webhooks", None))), kit.bearer(&owner, "/api/documents", None));
    assert!(cut.iter().all(|answer| answer.status == 500));
    assert_eq!(beside.status, 200);
    holding.rollback().await.unwrap();
    // The table is free again, and the pool answers as before.
    let answers = join_all((0..8).map(|_| kit.bearer(&owner, "/api/webhooks", None))).await;
    assert!(answers.iter().all(|answer| answer.status == 200 && answer.json()["webhooks"] == serde_json::json!([])));
    other.close();
}

#[tokio::test]
async fn a_wiki_has_a_limit_of_thirty_seconds_unless_the_installation_names_another() {
    let kit = Kit::new().await;
    assert_eq!(kit.state.config().statement_timeout, Some(Duration::from_secs(30)));
    assert_eq!(shown(kit.db()).await, "30s");
}
