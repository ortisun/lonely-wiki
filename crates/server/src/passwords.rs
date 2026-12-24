//! Passwords, kept as scrypt fingerprints, and the brake on guessing them. Ports
//! `apps/server/src/passwords.ts`: the fingerprint has the same format, so a password that the
//! Node server kept still signs in here, and the reverse.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use lonely_wiki_core::js::{len16, start16};
use subtle::ConstantTimeEq;
use unicode_normalization::UnicodeNormalization;

use crate::db::Moment;
use crate::errors::{Error, Result};

/// One of the settings that OWASP recommends for scrypt: 16 MiB of memory for each try.
const COST: (u32, u32, u32) = (16_384, 8, 5);
const LENGTH: usize = 32;
/// The fewest characters of a password.
pub const SHORTEST: usize = 12;
/// More than this at once is nobody signing in, and each one costs the server real work.
const MOST_AT_ONCE: usize = 16;
static RUNNING: AtomicUsize = AtomicUsize::new(0);

/// The clock that the brakes and the codes of the second factor read: the milliseconds since
/// 1970. A test gives its own.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The clock of the machine.
#[must_use]
pub fn clock() -> Clock {
    Arc::new(|| Moment::now().0)
}

/// Counts one derivation less when it ends, however it ends.
struct Running;

impl Drop for Running {
    fn drop(&mut self) {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
    }
}

async fn derive(password: &str, salt: Vec<u8>, (n, r, p): (u32, u32, u32)) -> Result<Vec<u8>> {
    if RUNNING.fetch_add(1, Ordering::SeqCst) >= MOST_AT_ONCE {
        RUNNING.fetch_sub(1, Ordering::SeqCst);
        return Err(Error::wiki(429, "Too many people are signing in. Try again in a moment."));
    }
    let running = Running;
    let password: String = password.nfkc().collect();
    // The work takes a tenth of a second of a processor, so it does not hold the ones that answer.
    let key = tokio::task::spawn_blocking(move || {
        let _running = running;
        let log_n = u8::try_from(n.trailing_zeros()).map_err(Error::internal)?;
        if !n.is_power_of_two() || n < 2 {
            return Err(Error::internal(format!("A fingerprint of a password has the cost {n}, which scrypt does not take.")));
        }
        let params = scrypt::Params::new(log_n, r, p)
            .map_err(|error| Error::internal(format!("A fingerprint of a password has settings that scrypt does not take: {error}")))?;
        let mut key = vec![0_u8; LENGTH];
        scrypt::scrypt(password.as_bytes(), &salt, &params, &mut key).map_err(Error::internal)?;
        Ok(key)
    })
    .await??;
    Ok(key)
}

fn written(salt: &[u8], key: &[u8]) -> String {
    format!("scrypt${}${}${}${}${}", COST.0, COST.1, COST.2, URL_SAFE_NO_PAD.encode(salt), URL_SAFE_NO_PAD.encode(key))
}

/// The fingerprint of a new password: `scrypt$16384$8$5$<salt>$<key>`. The settings travel with
/// it, so a later version can raise them.
///
/// # Errors
/// 400 when the password does not have 12 to 200 characters, and 429 when too many are being
/// derived at once.
pub async fn fingerprint(password: &str) -> Result<String> {
    let length = len16(password);
    if !(SHORTEST..=200).contains(&length) {
        return Err(Error::wiki(
            400,
            format!("The password needs {SHORTEST} to 200 characters. A few words in a row are easy to remember."),
        ));
    }
    let mut salt = [0_u8; 16];
    getrandom::fill(&mut salt).map_err(Error::internal)?;
    let key = derive(password, salt.to_vec(), COST).await?;
    Ok(written(&salt, &key))
}

/// Whether a password is the one of a fingerprint. Without a fingerprint it works as long and
/// says no, so the time does not tell who has an access.
///
/// # Errors
/// 429 when too many are being derived at once, and an error of the server when the
/// fingerprint is not one.
pub async fn matches(password: &str, kept: Option<&str>) -> Result<bool> {
    let nobody = written(&[0; 16], &[0; LENGTH]);
    let mut parts = kept.unwrap_or(&nobody).split('$').skip(1);
    let mut cost = || {
        parts
            .next()
            .and_then(|part| part.parse::<u32>().ok())
            .ok_or_else(|| Error::internal("A fingerprint of a password does not say its settings."))
    };
    let cost = (cost()?, cost()?, cost()?);
    let bytes = |part: Option<&str>| {
        URL_SAFE_NO_PAD
            .decode(part.unwrap_or(""))
            .map_err(|error| Error::internal(format!("A fingerprint of a password is not base64: {error}")))
    };
    let (salt, key) = (bytes(parts.next())?, bytes(parts.next())?);
    let found = derive(&start16(password, 200), salt, cost).await?;
    if found.len() != key.len() {
        return Err(Error::internal("A fingerprint of a password has a key of another length."));
    }
    Ok(bool::from(found.ct_eq(&key)) && kept.is_some())
}

/// After ten wrong passwords for an email, the next ones wait for the quarter of an hour to
/// end. It counts by email, which works behind any proxy. An open session and an access token
/// keep working, so nobody locks another person out of the wiki.
pub struct Brake {
    wrong: Mutex<HashMap<String, (u32, i64)>>,
    most: u32,
    now: Clock,
    said: String,
}

impl std::fmt::Debug for Brake {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("Brake").field("most", &self.most).field("said", &self.said).finish_non_exhaustive()
    }
}

impl Brake {
    /// A brake on wrong passwords, which stops after `most` tries.
    #[must_use]
    pub fn new(most: u32, now: Clock) -> Self {
        Self::saying(most, now, "Too many wrong passwords for this email.")
    }

    /// A brake that is not on passwords: `said` is what the refusal says was tried too often.
    #[must_use]
    pub fn saying(most: u32, now: Clock, said: &str) -> Self {
        Self { wrong: Mutex::new(HashMap::new()), most, now, said: said.to_owned() }
    }

    /// Count a try before it is checked, so that many at the same time count too.
    ///
    /// # Errors
    /// 429 when the key had its tries of this quarter of an hour.
    pub fn take(&self, key: &str) -> Result<()> {
        let time = (self.now)();
        let mut wrong = self.wrong.lock().unwrap_or_else(PoisonError::into_inner);
        if wrong.len() > 10_000 {
            wrong.retain(|_, (_, until)| *until >= time);
        }
        let (count, until) = wrong.get(key).copied().filter(|(_, until)| *until > time).unwrap_or((0, time + 15 * 60_000));
        if count >= self.most {
            // The minutes that are left, rounded up.
            let minutes = (until - time + 59_999).div_euclid(60_000);
            return Err(Error::wiki(429, format!("{} Try again in {minutes} minutes.", self.said)));
        }
        wrong.insert(key.to_owned(), (count + 1, until));
        Ok(())
    }

    /// Forget the tries of a key, once one of them was right.
    pub fn forget(&self, key: &str) {
        self.wrong.lock().unwrap_or_else(PoisonError::into_inner).remove(key);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicI64;

    use super::*;

    // The tests of `passwords` in `apps/server/test/accounts.test.ts`.

    #[tokio::test]
    async fn keeps_a_fingerprint_with_a_salt_and_matches_only_the_same_password() {
        let kept = fingerprint("correct horse battery").await.unwrap();
        assert!(kept.starts_with("scrypt$16384$8$5$"), "{kept}");
        assert_ne!(fingerprint("correct horse battery").await.unwrap(), kept);
        assert!(matches("correct horse battery", Some(&kept)).await.unwrap());
        assert!(!matches("correct horse batterx", Some(&kept)).await.unwrap());
        assert!(!matches("correct horse battery", None).await.unwrap());
        let refused = fingerprint("short").await.unwrap_err();
        assert_eq!(refused.status(), 400);
        assert!(refused.to_string().contains("12 to 200 characters"));
    }

    #[tokio::test]
    async fn matches_a_fingerprint_that_the_node_server_made() {
        // Made by `fingerprint("correct horse battery staple")` of `apps/server/src/passwords.ts`.
        let kept = include_str!("../tests/fingerprints/fingerprint-of-node.txt").trim();
        assert!(matches("correct horse battery staple", Some(kept)).await.unwrap());
        assert!(!matches("correct horse battery stapl", Some(kept)).await.unwrap());
        // The password is compared after NFKC, so the same letters typed another way match.
        let composed = include_str!("../tests/fingerprints/fingerprint-of-node-nfkc.txt").trim();
        assert!(matches("ｐａｓｓｗｏｒｄ de cafe\u{301} 12", Some(composed)).await.unwrap());
    }

    #[test]
    fn stops_guessing_and_lets_the_person_try_again_later() {
        let time = Arc::new(AtomicI64::new(0));
        let read = Arc::clone(&time);
        let brake = Brake::new(3, Arc::new(move || read.load(Ordering::SeqCst)));
        for _ in 0..3 {
            brake.take("ana@example.com").unwrap();
        }
        let refused = brake.take("ana@example.com").unwrap_err();
        assert_eq!(
            (refused.status(), refused.to_string().as_str()),
            (429, "Too many wrong passwords for this email. Try again in 15 minutes.")
        );
        brake.take("bia@example.com").unwrap();
        time.store(16 * 60_000, Ordering::SeqCst);
        brake.take("ana@example.com").unwrap();
        brake.forget("ana@example.com");
        for _ in 0..3 {
            brake.take("ana@example.com").unwrap();
        }
        time.store(16 * 60_000 + 14 * 60_000 + 1, Ordering::SeqCst);
        assert!(brake.take("ana@example.com").unwrap_err().to_string().ends_with("Try again in 1 minutes."));
    }
}
