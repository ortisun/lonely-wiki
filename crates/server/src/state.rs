//! What every handler shares: the configuration, the database, the principals, and the parts
//! that the other modules keep. Each is made once and passed around.
//!
//! A module that keeps something between requests, such as a cache or a sender of email,
//! makes it a [`Part`] in its own file and reads it with [`AppState::part`]. Nothing is added
//! to this file for a new module, so two modules are written at the same time without
//! touching the same lines.
//!
//! ```no_run
//! use lonely_wiki_server::state::{AppState, Part};
//!
//! /// How many times something was asked, kept between requests.
//! struct Counted(std::sync::atomic::AtomicU64);
//!
//! impl Part for Counted {
//!     fn open(_state: &AppState) -> Self {
//!         Self(std::sync::atomic::AtomicU64::new(0))
//!     }
//! }
//!
//! fn count(state: &AppState) -> u64 {
//!     state.part::<Counted>().0.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
//! }
//! ```

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use crate::config::Config;
use crate::db::Db;
use crate::principals::Principals;

/// Something that a module keeps for as long as the server runs.
pub trait Part: Send + Sync + 'static {
    /// Makes the part, the first time that someone asks for it. It reads the configuration
    /// and other parts, and does no work that fails or waits: two requests that ask at the
    /// same moment may each make one, and one of the two is dropped.
    fn open(state: &AppState) -> Self;
}

struct Shared {
    config: Config,
    db: Db,
    principals: Principals,
    parts: Mutex<HashMap<TypeId, Arc<dyn Any + Send + Sync>>>,
}

/// What every handler shares. A copy is cheap: it is a pointer to the same things.
#[derive(Clone)]
pub struct AppState(Arc<Shared>);

impl std::fmt::Debug for AppState {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("AppState").field("address", &self.0.config.address).finish_non_exhaustive()
    }
}

impl AppState {
    /// The state of a server, with the principals of the database and the clock of the machine.
    #[must_use]
    pub fn new(config: Config, db: Db) -> Self {
        let principals = Principals::new(db.clone());
        Self::with_principals(config, db, principals)
    }

    /// The state of a server with principals made apart, as a test does to give them a clock.
    #[must_use]
    pub fn with_principals(config: Config, db: Db, principals: Principals) -> Self {
        let principals = principals.owner_named(&config.owner).with_anonymous_access(config.features.anonymous);
        Self(Arc::new(Shared { config, db, principals, parts: Mutex::new(HashMap::new()) }))
    }

    /// What the installation says.
    #[must_use]
    pub fn config(&self) -> &Config {
        &self.0.config
    }

    /// The database.
    #[must_use]
    pub fn db(&self) -> &Db {
        &self.0.db
    }

    /// The people and the agents, and what each may do.
    #[must_use]
    pub fn principals(&self) -> &Principals {
        &self.0.principals
    }

    /// The part of a type, made the first time that it is asked for.
    #[must_use]
    pub fn part<T: Part>(&self) -> Arc<T> {
        if let Some(part) = self.kept::<T>() {
            return part;
        }
        // Made outside the lock, since making it may ask for another part.
        let made: Arc<dyn Any + Send + Sync> = Arc::new(T::open(self));
        let mut parts = self.0.parts.lock().unwrap_or_else(PoisonError::into_inner);
        let part = Arc::clone(parts.entry(TypeId::of::<T>()).or_insert(made));
        drop(parts);
        // The entry of a type always holds that type.
        part.downcast::<T>().unwrap_or_else(|_| Arc::new(T::open(self)))
    }

    /// Puts a part that was made apart in the place of the one that [`Part::open`] would make.
    /// A test does it to give a module a clock, or a sender of email that sends nothing.
    pub fn put<T: Part>(&self, part: T) {
        self.0.parts.lock().unwrap_or_else(PoisonError::into_inner).insert(TypeId::of::<T>(), Arc::new(part));
    }

    fn kept<T: Part>(&self) -> Option<Arc<T>> {
        let part = self.0.parts.lock().unwrap_or_else(PoisonError::into_inner).get(&TypeId::of::<T>()).cloned()?;
        part.downcast::<T>().ok()
    }
}
