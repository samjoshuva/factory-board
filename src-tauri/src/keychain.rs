//! The founder's OAuth token, in the system's password store (the macOS Keychain, Windows
//! Credential Manager, or a Secret Service such as GNOME Keyring on Linux). This is the only place it is kept. The
//! entry is read once and cached in memory, so running `gh` does not hit the Keychain each time.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use factory_board_engine::ports::{StoredToken, TokenStore};
use factory_board_engine::EngineError;

const SERVICE: &str = "app.factoryboard.desktop";
const ACCOUNT: &str = "github-oauth";

/// What the person calls the store on this system.
const STORE: &str = if cfg!(target_os = "macos") {
    "the macOS Keychain"
} else if cfg!(windows) {
    "Windows Credential Manager"
} else {
    "the system's password store"
};

/// What to do when the store cannot be used.
const STORE_FIX: &str = if cfg!(target_os = "linux") {
    " Fix: install and unlock GNOME Keyring or another Secret Service password store."
} else {
    ""
};

/// How long a first read may take. macOS can put up a dialog that nobody is there to answer, and
/// the caller holds the engine, so the board must not wait for it.
const PATIENCE: Duration = Duration::from_secs(5);

#[derive(Default)]
struct Cache {
    /// `None` until known; then the answer (which may be "no token").
    token: Option<Option<StoredToken>>,
    reading: bool,
    /// A caller already waited this read out, so later ones do not wait again.
    given_up: bool,
    error: Option<String>,
}

/// The entry is read once, on its own thread, and cached.
#[derive(Default)]
struct Reader(Arc<(Mutex<Cache>, Condvar)>);

impl Reader {
    fn get(
        &self,
        patience: Duration,
        read: impl FnOnce() -> Result<Option<StoredToken>, EngineError> + Send + 'static,
    ) -> Result<Option<StoredToken>, EngineError> {
        let waiting = || EngineError::Store(format!("{STORE} has not answered; allow Factory in its dialog"));
        let (lock, done) = &*self.0;
        let mut cache = lock.lock().unwrap();
        if let Some(known) = &cache.token {
            return Ok(known.clone());
        }
        if !cache.reading {
            *cache = Cache { reading: true, ..Default::default() };
            let shared = self.0.clone();
            std::thread::spawn(move || {
                let found = read();
                let (lock, done) = &*shared;
                let mut cache = lock.lock().unwrap();
                cache.reading = false;
                match found {
                    // A sign-in or sign-out made meanwhile is newer than what was read.
                    Ok(token) => {
                        cache.token.get_or_insert(token);
                    }
                    Err(e) => cache.error = Some(e.to_string()),
                }
                done.notify_all();
            });
        } else if cache.given_up {
            return Err(waiting());
        }
        let (mut cache, _) = done.wait_timeout_while(cache, patience, |c| c.reading && c.token.is_none()).unwrap();
        if let Some(known) = &cache.token {
            return Ok(known.clone());
        }
        if cache.reading {
            cache.given_up = true;
            return Err(waiting());
        }
        Err(EngineError::Store(cache.error.clone().unwrap_or_default()))
    }

    fn put(&self, token: Option<StoredToken>) {
        let (lock, done) = &*self.0;
        lock.lock().unwrap().token = Some(token);
        done.notify_all();
    }
}

pub struct KeychainTokenStore {
    reader: Reader,
}

impl KeychainTokenStore {
    pub fn new() -> Self {
        Self { reader: Reader::default() }
    }

    fn entry() -> Result<keyring::Entry, EngineError> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(keychain_err)
    }
}

fn keychain_err(e: keyring::Error) -> EngineError {
    // keyring's errors describe the store, never the secret.
    EngineError::Store(format!("could not use {STORE} ({e}).{STORE_FIX}"))
}

impl TokenStore for KeychainTokenStore {
    fn get(&self) -> Result<Option<StoredToken>, EngineError> {
        self.reader.get(PATIENCE, || match Self::entry()?.get_password() {
            Ok(text) => Ok(serde_json::from_str::<StoredToken>(&text).ok()),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keychain_err(e)),
        })
    }

    fn set(&self, token: &StoredToken) -> Result<(), EngineError> {
        let text = serde_json::to_string(token).map_err(|_| EngineError::Store("could not save the token".into()))?;
        // Cache first: after a refresh the old token is spent, so the new one must be used even
        // if the Keychain write fails.
        self.reader.put(Some(token.clone()));
        Self::entry()?.set_password(&text).map_err(keychain_err)
    }

    fn clear(&self) -> Result<(), EngineError> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(keychain_err(e)),
        }
        self.reader.put(None);
        Ok(())
    }
}

/// The secrets a Blueprint's delivery commands need, one Keychain entry each. The engine reads a
/// value only to hand it to the approved delivery command.
pub struct KeychainSecretStore;

impl KeychainSecretStore {
    fn entry(name: &str) -> Result<keyring::Entry, EngineError> {
        keyring::Entry::new(SERVICE, &format!("secret:{name}")).map_err(keychain_err)
    }
}

impl factory_board_engine::ports::SecretStore for KeychainSecretStore {
    fn get(&self, name: &str) -> Result<Option<String>, EngineError> {
        match Self::entry(name)?.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(keychain_err(e)),
        }
    }

    fn set(&self, name: &str, value: &str) -> Result<(), EngineError> {
        Self::entry(name)?.set_password(value).map_err(keychain_err)
    }

    fn remove(&self, name: &str) -> Result<(), EngineError> {
        match Self::entry(name)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(keychain_err(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Instant;

    use super::*;

    #[test]
    fn an_unanswered_keychain_dialog_does_not_hold_the_caller_and_a_late_answer_counts() {
        let reader = Reader::default();
        let (answer, dialog) = mpsc::channel::<()>();
        let short = Duration::from_millis(50);
        assert!(reader
            .get(short, move || {
                dialog.recv().ok();
                Ok(None)
            })
            .is_err());
        // Later callers do not wait at all.
        let at = Instant::now();
        assert!(reader.get(Duration::from_secs(5), || unreachable!("one read at a time")).is_err());
        assert!(at.elapsed() < Duration::from_secs(1));
        answer.send(()).unwrap();
        let known = (0..100).find_map(|_| {
            std::thread::sleep(Duration::from_millis(10));
            reader.get(short, || unreachable!("already read")).ok()
        });
        assert_eq!(known, Some(None));
    }

    /// Writes to this machine's real password store, so it is run by hand, in two processes:
    /// `cargo test -p factory-board a_secret_is_still_there -- --ignored`, twice. The second run
    /// finds what the first one wrote, then removes it.
    #[test]
    #[ignore = "uses the real password store"]
    fn a_secret_is_still_there_after_a_restart() {
        use factory_board_engine::ports::SecretStore;
        let store = KeychainSecretStore;
        let name = "FACTORY_BOARD_STORE_TEST";
        // Longer than any token saved today, and within what Windows allows one entry (1280).
        let value = "x".repeat(1200);
        match store.get(name).unwrap() {
            None => {
                store.set(name, &value).unwrap();
                println!("written; run again");
            }
            Some(found) => {
                assert_eq!(found, value);
                store.remove(name).unwrap();
                println!("found after a restart");
            }
        }
    }
}
