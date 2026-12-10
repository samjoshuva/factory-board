//! The founder's OAuth token, in the macOS Keychain. This is the only place it is kept. The
//! entry is read once and cached in memory, so running `gh` does not hit the Keychain each time.

use std::sync::Mutex;

use factory_board_engine::ports::{StoredToken, TokenStore};
use factory_board_engine::EngineError;

const SERVICE: &str = "app.factoryboard.desktop";
const ACCOUNT: &str = "github-oauth";

pub struct KeychainTokenStore {
    /// `None` until first read; then the answer (which may be "no token").
    cache: Mutex<Option<Option<StoredToken>>>,
}

impl KeychainTokenStore {
    pub fn new() -> Self {
        Self { cache: Mutex::new(None) }
    }

    fn entry() -> Result<keyring::Entry, EngineError> {
        keyring::Entry::new(SERVICE, ACCOUNT).map_err(keychain_err)
    }
}

fn keychain_err(e: keyring::Error) -> EngineError {
    // keyring's errors describe the Keychain, never the secret.
    EngineError::Store(format!("could not use the macOS Keychain ({e})"))
}

impl TokenStore for KeychainTokenStore {
    fn get(&self) -> Result<Option<StoredToken>, EngineError> {
        let mut cache = self.cache.lock().unwrap();
        if let Some(known) = cache.as_ref() {
            return Ok(known.clone());
        }
        let found = match Self::entry()?.get_password() {
            Ok(text) => serde_json::from_str::<StoredToken>(&text).ok(),
            Err(keyring::Error::NoEntry) => None,
            Err(e) => return Err(keychain_err(e)),
        };
        *cache = Some(found.clone());
        Ok(found)
    }

    fn set(&self, token: &StoredToken) -> Result<(), EngineError> {
        let text = serde_json::to_string(token).map_err(|_| EngineError::Store("could not save the token".into()))?;
        Self::entry()?.set_password(&text).map_err(keychain_err)?;
        *self.cache.lock().unwrap() = Some(Some(token.clone()));
        Ok(())
    }

    fn clear(&self) -> Result<(), EngineError> {
        match Self::entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => {}
            Err(e) => return Err(keychain_err(e)),
        }
        *self.cache.lock().unwrap() = Some(None);
        Ok(())
    }
}

/// The secrets a Workflow's delivery commands need, one Keychain entry each. The engine reads a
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
