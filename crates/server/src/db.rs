//! The database: PostgreSQL, through a pool of connections. Ports `apps/server/src/db.ts`,
//! without PGlite: the address of a PostgreSQL always comes from `DATABASE_URL`.
//!
//! [`Db`] is the pool. [`Tx`] is one transaction, which holds one connection until it is
//! committed. Both are [`Queries`], so a function that asks the database takes
//! `&impl Queries` and runs inside a transaction or outside one, as `Queries` does in the
//! TypeScript.
//!
//! **Statements share connections.** A statement outside a transaction takes a free connection
//! of the pool when there is one. When there is none, it is sent on a connection that is
//! already answering other statements, behind them: PostgreSQL answers what one connection
//! sends in order, without waiting for the answer of one before it reads the next. So the
//! statements that a handler awaits together (`tokio::try_join!`) cost one wait and not one
//! each, and a server with more requests than connections does not make them stand in line for
//! a connection. Each statement is still its own transaction, and one that fails does not
//! touch the others. A transaction never shares: it has a connection of its own, and the
//! statements leave it room ([`Db::of`]).
//!
//! [`json_answer`] writes a value as the JSON of an answer, straight from the value.
//!
//! [`Kept`] is where a module keeps what it read or drew, bounded in bytes. What is kept is
//! named by what it depends on, and that is read from the database in the request that uses
//! it, so a change made by another server on the same database is seen at once.
//!
//! The statements are the ones of the TypeScript, with `$1`, `$2` for what is given. One thing
//! differs from the driver of Node: a value has the Rust type of what PostgreSQL expects. An
//! `int` takes an `i32`, an `int[]` a `Vec<i32>` or a `&[i32]`, a `text` a `&str` or a
//! `String`, a `timestamptz` a [`Moment`], a `date` a [`Day`], and what may be null an
//! `Option`. A value of another type is refused when the statement runs, with an error that
//! names both types.

use std::collections::HashMap;
use std::error::Error as StdError;
use std::future::Future;
use std::hash::Hash;
use std::ops::Deref;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use axum::http::header::CONTENT_TYPE;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use deadpool_postgres::{Manager, ManagerConfig, Object, Pool, PoolError, RecyclingMethod, TimeoutType, Timeouts};
use lonely_wiki_core::js;
use serde::Serialize;
use serde_json::{Map, Value, json};
use tokio_postgres::types::private::BytesMut;
use tokio_postgres::types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use tokio_postgres::{NoTls, Row};

use crate::errors::{Error, Result};
use crate::migrations::MIGRATIONS;

/// A value given to a statement.
pub type Param<'a> = &'a (dyn ToSql + Sync);

/// How many connections the pool opens at most: what the pool of the Node server opens.
const MOST_CONNECTIONS: usize = 10;

/// A connection that statements are being sent on, and how many still wait for their answer.
struct Going {
    held: Arc<Object>,
    riders: usize,
    /// Whether a statement that finds no free connection may be sent on this one. The others
    /// carry the one statement that took them, and go back to the pool after it.
    shared: bool,
}

/// The connections that statements are being sent on now.
struct Rides {
    /// How many of them statements share at most. The pool keeps the rest for transactions.
    most: usize,
    going: Mutex<Vec<Going>>,
    closed: AtomicBool,
}

impl Rides {
    /// One more statement on the shared connection that has the fewest. With `full`, only when
    /// the statements already share as many connections as they may.
    fn join(self: &Arc<Self>, full: bool) -> Option<Rider> {
        let mut going = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        if full && going.iter().filter(|one| one.shared).count() < self.most {
            return None;
        }
        let least = going.iter_mut().filter(|one| one.shared).min_by_key(|one| one.riders)?;
        least.riders += 1;
        Some(Rider { held: Arc::clone(&least.held), rides: Arc::clone(self) })
    }

    /// A connection that was just taken from the pool, with its first statement.
    fn start(self: &Arc<Self>, held: Object) -> Rider {
        let held = Arc::new(held);
        let mut going = self.going.lock().unwrap_or_else(PoisonError::into_inner);
        let shared = going.iter().filter(|one| one.shared).count() < self.most;
        going.push(Going { held: Arc::clone(&held), riders: 1, shared });
        Rider { held, rides: Arc::clone(self) }
    }
}

/// One statement on a connection that others may share. The connection goes back to the pool
/// when the last of them has its answer.
pub struct Rider {
    held: Arc<Object>,
    rides: Arc<Rides>,
}

impl std::fmt::Debug for Rider {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Rider").finish_non_exhaustive()
    }
}

impl Drop for Rider {
    fn drop(&mut self) {
        let mut going = self.rides.going.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(place) = going.iter().position(|one| Arc::ptr_eq(&one.held, &self.held)) {
            going[place].riders -= 1;
            if going[place].riders == 0 {
                going.swap_remove(place);
            }
        }
    }
}

/// The pool of connections to the database of the wiki.
#[derive(Clone)]
pub struct Db {
    pool: Pool,
    rides: Arc<Rides>,
}

/// A connection is taken only when one is free: a statement that finds none shares.
const AT_ONCE: Timeouts = Timeouts { wait: Some(Duration::ZERO), create: None, recycle: None };

impl std::fmt::Debug for Db {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The address has a password, so it is never written.
        formatter.debug_struct("Db").field("connections", &self.pool.status().size).finish()
    }
}

impl Db {
    /// A pool for the database at an address such as `postgres://wiki:secret@localhost/wiki`,
    /// with the tables of the wiki made or brought up to date: `openDb` of the TypeScript.
    ///
    /// # Errors
    /// When the address is not one, the database does not answer, or a migration fails.
    pub async fn open(url: &str) -> Result<Self> {
        let db = Self::connect(url, MOST_CONNECTIONS)?;
        db.migrate().await?;
        Ok(db)
    }

    /// A pool for the database at an address, with at most `most` connections. Nothing is
    /// asked of the database yet, and its tables are left as they are.
    ///
    /// # Errors
    /// When the address is not one of PostgreSQL.
    pub fn connect(url: &str, most: usize) -> Result<Self> {
        // The reason is not written with the address, which has a password.
        let config = tokio_postgres::Config::from_str(url)
            .map_err(|error| Error::internal(format!("DATABASE_URL is not the address of a PostgreSQL: {error}")))?;
        Self::of(config, most)
    }

    /// A pool for the database that a configuration of the driver names, with at most `most`
    /// connections. The tests use it to open the database that each one makes.
    ///
    /// The statements outside a transaction share at most four fifths of the connections, 8 of
    /// the 10 of a server, so that a transaction finds one however many statements are asked.
    ///
    /// # Errors
    /// When the pool is not built.
    pub fn of(config: tokio_postgres::Config, most: usize) -> Result<Self> {
        let most = most.max(1);
        let manager = Manager::from_config(config, NoTls, ManagerConfig { recycling_method: RecyclingMethod::Fast });
        let pool = Pool::builder(manager).max_size(most).build().map_err(Error::internal)?;
        let shared = (most - most.div_ceil(5)).max(1);
        Ok(Self { pool, rides: Arc::new(Rides { most: shared, going: Mutex::new(Vec::new()), closed: AtomicBool::new(false) }) })
    }

    /// Starts a transaction. It ends with [`Tx::commit`]. A transaction that is dropped
    /// before that, as when a `?` returns early, is rolled back.
    ///
    /// # Errors
    /// When the database gives no connection.
    pub async fn begin(&self) -> Result<Tx> {
        let held = self.pool.get().await?;
        held.batch_execute("begin").await?;
        Ok(Tx { held: Some(held) })
    }

    /// Closes the pool. A statement asked after this fails.
    pub fn close(&self) {
        self.rides.closed.store(true, Ordering::SeqCst);
        self.pool.close();
    }

    /// Makes the tables of the wiki, or brings them up to date: each entry of
    /// [`MIGRATIONS`] that the table `migrations` does not have yet, in order, in one
    /// transaction. Two servers that start at once wait for one another.
    ///
    /// # Errors
    /// When a statement fails. Nothing is kept then.
    pub async fn migrate(&self) -> Result<()> {
        let tx = self.begin().await?;
        tx.run("select pg_advisory_xact_lock(727001)").await?;
        tx.run("create table if not exists migrations (version int primary key)").await?;
        let row = tx.one("select coalesce(max(version), 0)::int as version from migrations", &[]).await?;
        let done: i32 = row.try_get("version")?;
        for (place, statements) in MIGRATIONS.iter().enumerate().skip(usize::try_from(done).unwrap_or(0)) {
            for statement in *statements {
                tx.run(statement).await?;
            }
            let version = i32::try_from(place + 1).map_err(Error::internal)?;
            tx.execute("insert into migrations (version) values ($1)", &[&version]).await?;
        }
        tx.commit().await
    }
}

/// One transaction. What it asks is kept only when [`Tx::commit`] answers.
#[must_use = "a transaction that is not committed is rolled back"]
pub struct Tx {
    held: Option<Object>,
}

impl std::fmt::Debug for Tx {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Tx").field("open", &self.held.is_some()).finish()
    }
}

impl Tx {
    /// Keeps what the transaction did.
    ///
    /// # Errors
    /// When the database refuses. Nothing is kept then.
    pub async fn commit(mut self) -> Result<()> {
        let Some(held) = self.held.take() else { return Ok(()) };
        match held.batch_execute("commit").await {
            Ok(()) => Ok(()),
            Err(error) => {
                // Nobody knows the state of this connection, so the pool does not get it back.
                drop(Object::take(held));
                Err(error.into())
            }
        }
    }

    /// Undoes what the transaction did, and waits for the database to say so.
    ///
    /// # Errors
    /// When the database does not answer.
    pub async fn rollback(mut self) -> Result<()> {
        let Some(held) = self.held.take() else { return Ok(()) };
        if let Err(error) = held.batch_execute("rollback").await {
            drop(Object::take(held));
            return Err(error.into());
        }
        Ok(())
    }
}

impl Drop for Tx {
    fn drop(&mut self) {
        let Some(held) = self.held.take() else { return };
        // The connection goes back to the pool only after the database undid the transaction.
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                runtime.spawn(async move {
                    if held.batch_execute("rollback").await.is_err() {
                        drop(Object::take(held));
                    }
                });
            }
            Err(_) => drop(Object::take(held)),
        }
    }
}

/// A connection for one statement: one of the pool, or the one of a transaction.
#[derive(Debug)]
pub enum Held<'a> {
    /// A connection of the pool, which other statements may be sent on at the same time.
    Shared(Rider),
    /// The connection of a transaction.
    Kept(&'a Object),
}

impl Deref for Held<'_> {
    type Target = Object;

    fn deref(&self) -> &Object {
        match self {
            Self::Shared(rider) => &rider.held,
            Self::Kept(held) => held,
        }
    }
}

/// What asks the database: the pool, or a transaction.
///
/// ```no_run
/// # async fn example(db: &lonely_wiki_server::db::Db) -> lonely_wiki_server::errors::Result<()> {
/// use lonely_wiki_server::db::Queries;
/// let rows = db.query("select id, name from principals where role = $1", &[&"owner"]).await?;
/// let id: i32 = rows[0].try_get("id")?;
/// let tx = db.begin().await?;
/// tx.execute("update principals set name = $2 where id = $1", &[&id, &"Ana"]).await?;
/// tx.commit().await?;
/// # Ok(()) }
/// ```
pub trait Queries: Sync {
    /// The connection that the next statement runs on.
    fn hold(&self) -> impl Future<Output = Result<Held<'_>>> + Send;

    /// The rows that a statement answers. A column is read with `row.try_get("name")?`.
    fn query(&self, sql: &str, params: &[Param<'_>]) -> impl Future<Output = Result<Vec<Row>>> + Send {
        async move {
            let held = self.hold().await?;
            let statement = held.prepare_cached(sql).await?;
            Ok(held.query(&statement, params).await?)
        }
    }

    /// The first row that a statement answers, when it answers any.
    fn first(&self, sql: &str, params: &[Param<'_>]) -> impl Future<Output = Result<Option<Row>>> + Send {
        async move { Ok(self.query(sql, params).await?.into_iter().next()) }
    }

    /// The first row of a statement that always answers one, such as a `count`.
    fn one(&self, sql: &str, params: &[Param<'_>]) -> impl Future<Output = Result<Row>> + Send {
        async move { self.first(sql, params).await?.ok_or_else(|| Error::internal(format!("No row came from: {sql}"))) }
    }

    /// Runs a statement, and answers how many rows it changed.
    fn execute(&self, sql: &str, params: &[Param<'_>]) -> impl Future<Output = Result<u64>> + Send {
        async move {
            let held = self.hold().await?;
            let statement = held.prepare_cached(sql).await?;
            Ok(held.execute(&statement, params).await?)
        }
    }

    /// Runs statements that take nothing and answer nothing, such as the ones of a migration.
    fn run(&self, sql: &str) -> impl Future<Output = Result<()>> + Send {
        async move { Ok(self.hold().await?.batch_execute(sql).await?) }
    }

    /// The rows of a statement as the driver of Node gives them, each an object of JSON with
    /// its columns in their order. See [`row_to_json`].
    fn json(&self, sql: &str, params: &[Param<'_>]) -> impl Future<Output = Result<Vec<Value>>> + Send {
        async move { self.query(sql, params).await?.iter().map(row_to_json).collect() }
    }

    /// The first row of a statement as JSON, when it answers any.
    fn json_first(&self, sql: &str, params: &[Param<'_>]) -> impl Future<Output = Result<Option<Value>>> + Send {
        async move { self.query(sql, params).await?.first().map(row_to_json).transpose() }
    }
}

impl Queries for Db {
    async fn hold(&self) -> Result<Held<'_>> {
        let rides = &self.rides;
        if rides.closed.load(Ordering::SeqCst) {
            return Ok(Held::Shared(rides.start(self.pool.get().await?)));
        }
        // The statements share as many connections as they may: this one goes behind the others.
        if let Some(rider) = rides.join(true) {
            return Ok(Held::Shared(rider));
        }
        match self.pool.timeout_get(&AT_ONCE).await {
            Ok(held) => Ok(Held::Shared(rides.start(held))),
            // Every connection is taken, some by transactions. A statement shares one that
            // carries statements, and waits in line only when there is none.
            Err(PoolError::Timeout(TimeoutType::Wait)) => match rides.join(false) {
                Some(rider) => Ok(Held::Shared(rider)),
                None => Ok(Held::Shared(rides.start(self.pool.get().await?))),
            },
            Err(error) => Err(error.into()),
        }
    }
}

impl Queries for Tx {
    async fn hold(&self) -> Result<Held<'_>> {
        self.held.as_ref().map(Held::Kept).ok_or_else(|| Error::internal("The transaction ended already."))
    }
}

/// A moment, in milliseconds since 1970 as JavaScript counts them: what a `timestamptz` is
/// read as and written from.
///
/// ```
/// use lonely_wiki_server::db::Moment;
/// assert_eq!(Moment(0).iso(), "1970-01-01T00:00:00.000Z");
/// assert_eq!(Moment(1_798_113_600_123).iso(), "2026-12-24T12:00:00.123Z");
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Moment(pub i64);

/// The microseconds between 1970 and 2000, where PostgreSQL starts to count.
const EPOCH_2000: i64 = 946_684_800_000_000;
/// The days between 1970 and 2000.
const DAYS_2000: i64 = 10_957;

/// The year, month and day of a count of days since 1970, in the calendar of today.
fn civil(days: i64) -> (i64, i64, i64) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted_month + 2) / 5 + 1;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

/// The count of days since 1970 of a day of the calendar.
fn days_of(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let day_of_year = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year - 719_468
}

impl Moment {
    /// Now, by the clock of the machine.
    #[must_use]
    pub fn now() -> Self {
        let passed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |passed| passed.as_millis());
        Self(i64::try_from(passed).unwrap_or(i64::MAX))
    }

    /// The moment as `toISOString` of JavaScript writes it, which is how a moment goes in JSON.
    #[must_use]
    pub fn iso(self) -> String {
        let (days, rest) = (self.0.div_euclid(86_400_000), self.0.rem_euclid(86_400_000));
        let (year, month, day) = civil(days);
        let (hours, minutes, seconds, millis) = (rest / 3_600_000, rest / 60_000 % 60, rest / 1000 % 60, rest % 1000);
        format!("{year:04}-{month:02}-{day:02}T{hours:02}:{minutes:02}:{seconds:02}.{millis:03}Z")
    }
}

impl<'a> FromSql<'a> for Moment {
    fn from_sql(_: &Type, raw: &'a [u8]) -> std::result::Result<Self, Box<dyn StdError + Sync + Send>> {
        let micros = i64::from_be_bytes(raw.try_into()?);
        // JavaScript keeps milliseconds, and drops what is finer.
        Ok(Self(micros.saturating_add(EPOCH_2000).div_euclid(1000)))
    }

    fn accepts(kind: &Type) -> bool {
        matches!(*kind, Type::TIMESTAMPTZ | Type::TIMESTAMP)
    }
}

impl ToSql for Moment {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> std::result::Result<IsNull, Box<dyn StdError + Sync + Send>> {
        out.extend_from_slice(&self.0.saturating_mul(1000).saturating_sub(EPOCH_2000).to_be_bytes());
        Ok(IsNull::No)
    }

    fn accepts(kind: &Type) -> bool {
        matches!(*kind, Type::TIMESTAMPTZ | Type::TIMESTAMP)
    }

    to_sql_checked!();
}

/// A day of the calendar, written `2026-12-24`: what a `date` is read as and written from.
///
/// ```
/// use lonely_wiki_server::db::Day;
/// assert_eq!(Day::of(lonely_wiki_server::db::Moment(1_798_113_600_123)).0, "2026-12-24");
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(pub String);

impl Day {
    /// The day of a moment, in UTC.
    #[must_use]
    pub fn of(moment: Moment) -> Self {
        let (year, month, day) = civil(moment.0.div_euclid(86_400_000));
        Self(format!("{year:04}-{month:02}-{day:02}"))
    }
}

impl<'a> FromSql<'a> for Day {
    fn from_sql(_: &Type, raw: &'a [u8]) -> std::result::Result<Self, Box<dyn StdError + Sync + Send>> {
        let (year, month, day) = civil(i64::from(i32::from_be_bytes(raw.try_into()?)) + DAYS_2000);
        Ok(Self(format!("{year:04}-{month:02}-{day:02}")))
    }

    fn accepts(kind: &Type) -> bool {
        *kind == Type::DATE
    }
}

impl ToSql for Day {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> std::result::Result<IsNull, Box<dyn StdError + Sync + Send>> {
        let mut parts = self.0.splitn(3, '-').map(str::parse::<i64>);
        let (Some(Ok(year)), Some(Ok(month)), Some(Ok(day))) = (parts.next(), parts.next(), parts.next()) else {
            return Err(format!("`{}` is not a day written as 2026-12-24", self.0).into());
        };
        let days = days_of(year, month, day);
        if !(1..=12).contains(&month) || civil(days) != (year, month, day) {
            return Err(format!("`{}` is not a day of the calendar", self.0).into());
        }
        out.extend_from_slice(&i32::try_from(days - DAYS_2000)?.to_be_bytes());
        Ok(IsNull::No)
    }

    fn accepts(kind: &Type) -> bool {
        *kind == Type::DATE
    }

    to_sql_checked!();
}

/// A list of a column as JSON, with a null for each null in it.
fn list<'a, T: FromSql<'a>>(row: &'a Row, place: usize, one: impl Fn(T) -> Value) -> Result<Value> {
    let values: Option<Vec<Option<T>>> = row.try_get(place)?;
    Ok(values.map_or(Value::Null, |values| Value::Array(values.into_iter().map(|value| value.map_or(Value::Null, &one)).collect())))
}

/// A number with a fraction as JSON. What JSON cannot write, such as `NaN`, is null there, as
/// in JavaScript.
fn float(value: f64) -> Value {
    serde_json::Number::from_f64(value).map_or(Value::Null, Value::Number)
}

/// A row as the driver of Node gives it, and as `JSON.stringify` then writes it: an object
/// with the columns in their order. An `int` is a number, a `bigint` a text, since JavaScript
/// does not hold all of it, a `timestamptz` the text of [`Moment::iso`], a `json` what it holds,
/// and an array a list.
///
/// # Errors
/// When a column has a type that this function does not know. The error names the column and
/// the type, and the statement then casts the column, or the code reads it with `try_get`.
pub fn row_to_json(row: &Row) -> Result<Value> {
    let mut object = Map::with_capacity(row.len());
    for (place, column) in row.columns().iter().enumerate() {
        let kind = column.type_();
        let value = match *kind {
            Type::BOOL => json!(row.try_get::<_, Option<bool>>(place)?),
            Type::INT2 => json!(row.try_get::<_, Option<i16>>(place)?),
            Type::INT4 => json!(row.try_get::<_, Option<i32>>(place)?),
            Type::OID => json!(row.try_get::<_, Option<u32>>(place)?),
            Type::INT8 => json!(row.try_get::<_, Option<i64>>(place)?.map(|value| value.to_string())),
            Type::FLOAT4 => row.try_get::<_, Option<f32>>(place)?.map_or(Value::Null, |value| float(f64::from(value))),
            Type::FLOAT8 => row.try_get::<_, Option<f64>>(place)?.map_or(Value::Null, float),
            Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => json!(row.try_get::<_, Option<String>>(place)?),
            Type::TIMESTAMPTZ | Type::TIMESTAMP => json!(row.try_get::<_, Option<Moment>>(place)?.map(Moment::iso)),
            Type::JSON | Type::JSONB => row.try_get::<_, Option<Value>>(place)?.unwrap_or(Value::Null),
            Type::BOOL_ARRAY => list(row, place, Value::Bool)?,
            Type::INT2_ARRAY => list(row, place, |value: i16| json!(value))?,
            Type::INT4_ARRAY => list(row, place, |value: i32| json!(value))?,
            Type::INT8_ARRAY => list(row, place, |value: i64| json!(value.to_string()))?,
            Type::TEXT_ARRAY | Type::VARCHAR_ARRAY => list(row, place, Value::String)?,
            Type::TIMESTAMPTZ_ARRAY => list(row, place, |value: Moment| json!(value.iso()))?,
            _ => {
                return Err(Error::internal(format!(
                    "The column `{}` has the type {kind}, which is not read as JSON. Cast it in the statement, or read it with `try_get`.",
                    column.name()
                )));
            }
        };
        object.insert(column.name().to_owned(), value);
    }
    Ok(Value::Object(object))
}

/// Numbers that came in a request as numbers of the database, which holds 32 bits. A number
/// that does not fit is an error of the server, as it is when PostgreSQL refuses it for Node.
///
/// # Errors
/// When a number is outside what an `int` of PostgreSQL holds.
pub fn ints(numbers: &[i64]) -> Result<Vec<i32>> {
    numbers.iter().map(|number| int(*number)).collect()
}

/// One number that came in a request as a number of the database. See [`ints`].
///
/// # Errors
/// When the number is outside what an `int` of PostgreSQL holds.
pub fn int(number: i64) -> Result<i32> {
    i32::try_from(number).map_err(|_| Error::internal(format!("value \"{number}\" is out of range for type integer")))
}

/// A row as [`row_to_json`] gives it, written as JSON without a value of JSON made of it: the
/// keys and the texts go from the row into the answer. A long list is written from its rows
/// with it ([`json_text`]).
///
/// A program built for tests also makes the value of [`row_to_json`] and stops if the two
/// differ.
#[derive(Debug, Clone, Copy)]
pub struct AsJson<'r>(pub &'r Row);

impl Serialize for AsJson<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        use serde::ser::{Error as _, SerializeMap as _};
        let row = self.0;
        let mut object = serializer.serialize_map(Some(row.len()))?;
        // What a column holds, read as the type that `row_to_json` reads it as.
        macro_rules! cell {
            ($place:expr, $kind:ty) => {
                row.try_get::<_, Option<$kind>>($place).map_err(S::Error::custom)?
            };
        }
        for (place, column) in row.columns().iter().enumerate() {
            object.serialize_key(column.name())?;
            match *column.type_() {
                Type::BOOL => object.serialize_value(&cell!(place, bool))?,
                Type::INT2 => object.serialize_value(&cell!(place, i16))?,
                Type::INT4 => object.serialize_value(&cell!(place, i32))?,
                Type::OID => object.serialize_value(&cell!(place, u32))?,
                Type::INT8 => object.serialize_value(&cell!(place, i64).map(|value| value.to_string()))?,
                Type::FLOAT4 => object.serialize_value(&cell!(place, f32).map(f64::from))?,
                Type::FLOAT8 => object.serialize_value(&cell!(place, f64))?,
                Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::NAME | Type::UNKNOWN => object.serialize_value(&cell!(place, &str))?,
                Type::TIMESTAMPTZ | Type::TIMESTAMP => object.serialize_value(&cell!(place, Moment).map(Moment::iso))?,
                Type::JSON | Type::JSONB => object.serialize_value(&cell!(place, Value))?,
                Type::BOOL_ARRAY => object.serialize_value(&cell!(place, Vec<Option<bool>>))?,
                Type::INT2_ARRAY => object.serialize_value(&cell!(place, Vec<Option<i16>>))?,
                Type::INT4_ARRAY => object.serialize_value(&cell!(place, Vec<Option<i32>>))?,
                Type::INT8_ARRAY => {
                    let texts = cell!(place, Vec<Option<i64>>)
                        .map(|values| values.into_iter().map(|value| value.map(|value| value.to_string())).collect::<Vec<_>>());
                    object.serialize_value(&texts)?;
                }
                Type::TEXT_ARRAY | Type::VARCHAR_ARRAY => object.serialize_value(&cell!(place, Vec<Option<&str>>))?,
                Type::TIMESTAMPTZ_ARRAY => {
                    let moments = cell!(place, Vec<Option<Moment>>)
                        .map(|values| values.into_iter().map(|value| value.map(Moment::iso)).collect::<Vec<_>>());
                    object.serialize_value(&moments)?;
                }
                ref other => {
                    return Err(S::Error::custom(format!(
                        "The column `{}` has the type {other}, which is not read as JSON. Cast it in the statement, or read it with `try_get`.",
                        column.name()
                    )));
                }
            }
        }
        object.end()
    }
}

/// Rows as the JSON of an answer: a list of [`AsJson`]. Each row is also read by
/// [`row_to_json`] in a program built for tests, which stops if the two differ.
///
/// # Errors
/// When a column has a type that [`row_to_json`] does not know.
pub fn rows_answer<'r>(rows: impl IntoIterator<Item = &'r Row>) -> Result<Response> {
    let rows: Vec<AsJson<'r>> = rows.into_iter().map(AsJson).collect();
    if cfg!(debug_assertions) {
        for row in &rows {
            assert_eq!(serde_json::to_value(row)?, row_to_json(row.0)?, "a row is written in two ways that differ");
        }
    }
    Ok(json_answer(&rows))
}

/// Writes a number with a fraction as JavaScript does, and everything else as `serde_json`.
struct AsJavaScript;

impl serde_json::ser::Formatter for AsJavaScript {
    fn write_f32<W: ?Sized + std::io::Write>(&mut self, writer: &mut W, value: f32) -> std::io::Result<()> {
        writer.write_all(js::number(f64::from(value)).as_bytes())
    }

    fn write_f64<W: ?Sized + std::io::Write>(&mut self, writer: &mut W, value: f64) -> std::io::Result<()> {
        writer.write_all(js::number(value).as_bytes())
    }
}

/// A value as the text that `JSON.stringify` writes: what [`lonely_wiki_core::js::stringify`]
/// writes for the value of JSON that `serde_json::to_value` makes of it, byte for byte, and
/// written straight from the value. Nothing is copied into a value of JSON first, and a text
/// is escaped into the answer and not into a text of its own, which is most of the work of a
/// long list.
///
/// A program built for tests writes the text both ways and stops if they differ, so every
/// test of an address, and the comparison with the Node server, checks that the two are one.
///
/// ```
/// use lonely_wiki_server::db::json_text;
/// let value = serde_json::json!({ "a": 1.0, "b": [null, 1e21, 0.5], "c": "q\"\n" });
/// assert_eq!(json_text(&value).unwrap(), r#"{"a":1,"b":[null,1e+21,0.5],"c":"q\"\n"}"#);
/// assert_eq!(json_text(&(3.0_f32, f64::NAN, Some("é"), None::<i32>)).unwrap(), r#"[3,null,"é",null]"#);
/// ```
///
/// # Errors
/// When the value cannot be written as JSON, as when a list of pairs has a key that is not a
/// text or a number.
pub fn json_text(value: &impl Serialize) -> Result<String> {
    let mut out = Vec::with_capacity(512);
    value.serialize(&mut serde_json::Serializer::with_formatter(&mut out, AsJavaScript))?;
    let text = String::from_utf8(out).map_err(Error::internal)?;
    debug_assert_eq!(text, js::stringify(&serde_json::to_value(value)?), "the two ways of writing an answer differ");
    Ok(text)
}

/// A value as the JSON of an answer, with the status 200: what [`crate::reply::json`]
/// answers, written by [`json_text`].
pub fn json_answer(value: &impl Serialize) -> Response {
    match json_text(value) {
        Ok(text) => (StatusCode::OK, [(CONTENT_TYPE, HeaderValue::from_static("application/json"))], text).into_response(),
        Err(error) => error.into_response(),
    }
}

/// What one entry of [`Kept`] costs beyond what it holds: its fields and its place in the map.
const ENTRY: usize = 128;

struct Entry<V> {
    value: V,
    bytes: usize,
    /// When it was last read, as a count of the reads and writes of the store.
    used: u64,
}

struct Shelf<K, V> {
    entries: HashMap<K, Entry<V>>,
    bytes: usize,
    turn: u64,
}

/// What a module keeps between two requests so that it is not read or drawn again, bounded in
/// bytes. When the store is full, what was read longest ago leaves, until a quarter of the
/// room is free. A value larger than a quarter of the room is not kept: it would push out
/// everything else.
///
/// The store knows nothing of when a value stops being true. **The key says it:** a value is
/// kept under everything that it was made from, such as the text of a page, or the number of
/// the last revision of the wiki, read from the database in the same request. Then a change
/// that this server did not see, made by another server on the same database, gives another
/// key, and the old value is never found again.
///
/// ```
/// use lonely_wiki_server::db::Kept;
/// let kept: Kept<(i32, &str), String> = Kept::new(4096);
/// kept.put((7, "en"), "drawn".to_owned(), 5);
/// assert_eq!(kept.get(&(7, "en")).as_deref(), Some("drawn"));
/// assert_eq!(kept.get(&(8, "en")), None);
/// assert_eq!(kept.size(), (133, 1));
/// ```
pub struct Kept<K, V> {
    most: usize,
    shelf: Mutex<Shelf<K, V>>,
}

impl<K, V> std::fmt::Debug for Kept<K, V> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Kept").field("most", &self.most).finish_non_exhaustive()
    }
}

impl<K: Eq + Hash + Clone, V: Clone> Kept<K, V> {
    /// A store that holds `most` bytes at most.
    #[must_use]
    pub fn new(most: usize) -> Self {
        Self { most, shelf: Mutex::new(Shelf { entries: HashMap::new(), bytes: 0, turn: 0 }) }
    }

    /// What was kept under a key.
    pub fn get(&self, key: &K) -> Option<V> {
        let mut shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
        shelf.turn += 1;
        let turn = shelf.turn;
        let entry = shelf.entries.get_mut(key)?;
        entry.used = turn;
        Some(entry.value.clone())
    }

    /// Keeps a value under a key, in the place of what was there. `bytes` is what the value
    /// and its key hold.
    pub fn put(&self, key: K, value: V, bytes: usize) {
        let bytes = bytes + ENTRY;
        let mut shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
        let shelf = &mut *shelf;
        if bytes > self.most / 4 {
            // What was there is no longer the value of this key.
            if let Some(old) = shelf.entries.remove(&key) {
                shelf.bytes -= old.bytes;
            }
            return;
        }
        shelf.turn += 1;
        if let Some(old) = shelf.entries.insert(key, Entry { value, bytes, used: shelf.turn }) {
            shelf.bytes -= old.bytes;
        }
        shelf.bytes += bytes;
        if shelf.bytes <= self.most {
            return;
        }
        let mut oldest: Vec<(u64, K)> = shelf.entries.iter().map(|(key, entry)| (entry.used, key.clone())).collect();
        oldest.sort_unstable_by_key(|(used, _)| *used);
        for (_, key) in oldest {
            if shelf.bytes <= self.most / 4 * 3 {
                break;
            }
            if let Some(entry) = shelf.entries.remove(&key) {
                shelf.bytes -= entry.bytes;
            }
        }
    }

    /// Forgets what was kept under a key.
    pub fn forget(&self, key: &K) {
        let mut shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(old) = shelf.entries.remove(key) {
            shelf.bytes -= old.bytes;
        }
    }

    /// Forgets every value whose key `keep` does not want: the ones that were made from
    /// something that is no longer so, and that no request will ask for again.
    pub fn keep_only(&self, keep: impl Fn(&K) -> bool) {
        let mut shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
        let shelf = &mut *shelf;
        shelf.entries.retain(|key, _| keep(key));
        shelf.bytes = shelf.entries.values().map(|entry| entry.bytes).sum();
    }

    /// How many bytes the store holds now, and how many values.
    pub fn size(&self) -> (usize, usize) {
        let shelf = self.shelf.lock().unwrap_or_else(PoisonError::into_inner);
        (shelf.bytes, shelf.entries.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_an_answer_as_json_stringify_writes_the_value_of_it() {
        #[derive(Serialize)]
        struct Inner {
            fraction: f64,
            nothing: Option<String>,
            small: f32,
        }
        #[derive(Serialize)]
        struct Outer {
            whole: i64,
            #[serde(flatten)]
            inner: Inner,
            list: Vec<f32>,
            by_number: std::collections::BTreeMap<i32, bool>,
            text: String,
            unit: (),
            large: u64,
            pair: (i8, Option<bool>),
        }
        let both = |value: &dyn erased::Written| {
            let (straight, through) = value.both();
            assert_eq!(straight, through);
            straight
        };
        // Every number that JavaScript writes in its own way, in every place a number can be.
        let numbers = [
            0.0,
            -0.0,
            1.0,
            -1.0,
            1.5,
            0.1,
            1e21,
            1e-7,
            123_456_789_012_345_680_000.0,
            5e-324,
            f64::MAX,
            f64::MIN,
            f64::NAN,
            f64::INFINITY,
            4_503_599_627_370_497.0,
        ];
        let written =
            both(&json!({ "numbers": numbers, "whole": [i64::MIN, -1, 0, 1], "large": u64::MAX, "nested": [[1.0], { "a": 2.0 }] }));
        assert!(written.starts_with(r#"{"numbers":[0,0,1,-1,1.5,0.1,1e+21,1e-7,123456789012345680000,5e-324,"#), "{written}");
        assert!(written.contains("null,null,4503599627370497]"), "{written}");
        // Every text that needs an escape, as a value and as a key.
        let texts =
            ["", "plain", "q\"uote", "back\\slash", "line\nfeed\ttab\r", "\u{0}\u{1}\u{1f}", "\u{7f}é\u{2028}\u{2029}𝄞", "</script>"];
        let keyed: Map<String, Value> = texts.iter().map(|text| ((*text).to_owned(), json!(text))).collect();
        assert_eq!(both(&json!({ "texts": texts, "keyed": keyed })), js::stringify(&json!({ "texts": texts, "keyed": keyed })));
        // A value that is not JSON yet: the fields in their order, the ones of an inner value in their place.
        let outer = Outer {
            whole: -7,
            inner: Inner { fraction: 3.0, nothing: None, small: 0.5 },
            list: vec![1.0, 2.5, f32::NAN],
            by_number: [(2, true), (-1, false)].into(),
            text: "é".to_owned(),
            unit: (),
            large: u64::MAX,
            pair: (-3, None),
        };
        assert_eq!(
            both(&outer),
            r#"{"whole":-7,"fraction":3,"nothing":null,"small":0.5,"list":[1,2.5,null],"by_number":{"-1":false,"2":true},"text":"é","unit":null,"large":18446744073709551615,"pair":[-3,null]}"#
        );
        assert_eq!(both(&Vec::<Value>::new()), "[]");
        assert_eq!(both(&json!({})), "{}");
        assert_eq!(both(&Value::Null), "null");
    }

    /// A value written both ways, for values of different types in one list.
    mod erased {
        use super::*;

        pub(super) trait Written {
            fn both(&self) -> (String, String);
        }

        impl<T: Serialize> Written for T {
            fn both(&self) -> (String, String) {
                (json_text(self).unwrap(), js::stringify(&serde_json::to_value(self).unwrap()))
            }
        }
    }

    #[test]
    fn keeps_within_its_bytes_and_drops_what_was_read_longest_ago() {
        let kept: Kept<usize, String> = Kept::new(10_000);
        for number in 0..200 {
            kept.put(number, "x".repeat(872), 872);
            // The first value is read at every turn, so it is never the oldest.
            assert_eq!(kept.get(&0).map(|text| text.len()), Some(872));
            assert!(kept.size().0 <= 10_000, "{:?}", kept.size());
        }
        assert!(kept.get(&1).is_none() && kept.get(&150).is_none());
        assert!(kept.get(&199).is_some());
        // When it is full, it makes room for a quarter, and not for one value at each write.
        let (bytes, values) = kept.size();
        assert!((7..=10).contains(&values) && bytes == values * 1000, "{bytes} {values}");
    }

    #[test]
    fn does_not_keep_a_value_that_would_push_out_the_others() {
        let kept: Kept<&str, String> = Kept::new(10_000);
        kept.put("a", "x".repeat(2_000), 2_000);
        assert_eq!(kept.size(), (2_128, 1));
        // The same key again counts once, and a value that is too large takes the old one away.
        kept.put("a", "x".repeat(1_000), 1_000);
        assert_eq!(kept.size(), (1_128, 1));
        kept.put("a", "x".repeat(2_500), 2_500);
        assert_eq!((kept.size(), kept.get(&"a")), ((0, 0), None));
        kept.put("b", "y".to_owned(), 1);
        kept.forget(&"b");
        assert_eq!((kept.size(), kept.get(&"b")), ((0, 0), None));
        kept.put("c", "z".to_owned(), 1);
        kept.put("d", "z".to_owned(), 2);
        kept.keep_only(|key| *key == "d");
        assert_eq!((kept.size(), kept.get(&"c"), kept.get(&"d").as_deref()), ((130, 1), None, Some("z")));
    }

    #[test]
    fn writes_a_moment_as_javascript_does() {
        assert_eq!(Moment(-1).iso(), "1969-12-31T23:59:59.999Z");
        assert_eq!(Moment(951_782_400_000).iso(), "2000-02-29T00:00:00.000Z");
        assert_eq!(Moment(1_709_251_199_999).iso(), "2024-02-29T23:59:59.999Z");
        assert_eq!(Moment(4_102_444_800_000).iso(), "2100-01-01T00:00:00.000Z");
    }

    #[test]
    fn counts_the_days_both_ways() {
        for days in (-800_000..800_000).step_by(37) {
            let (year, month, day) = civil(days);
            assert_eq!(days_of(year, month, day), days);
        }
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(DAYS_2000), (2000, 1, 1));
    }

    #[test]
    fn refuses_a_number_that_the_database_does_not_hold() {
        assert_eq!(ints(&[1, 2_147_483_647]).ok(), Some(vec![1, 2_147_483_647]));
        assert!(ints(&[2_147_483_648]).is_err());
    }
}
