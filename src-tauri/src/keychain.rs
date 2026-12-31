//! Secrets kept in the system's password store: the macOS Keychain, Windows Credential Manager, or
//! a Secret Service such as GNOME Keyring on Linux.

use factory_board_engine::EngineError;

const SERVICE: &str = "app.factoryboard.desktop";
/// Where versions up to 0.1.0-beta.15 kept a GitHub token.
const OLD_GITHUB_TOKEN: &str = "github-oauth";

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

fn keychain_err(e: keyring::Error) -> EngineError {
    // keyring's errors describe the store, never the secret.
    EngineError::Store(format!("could not use {STORE} ({e}).{STORE_FIX}"))
}

/// Removes the GitHub token an earlier version saved: nothing reads it now, and it can write to the
/// person's repos. Best effort, on its own thread, because the store may put up a dialog.
pub fn forget_github_token() {
    if let Ok(entry) = keyring::Entry::new(SERVICE, OLD_GITHUB_TOKEN) {
        let _ = entry.delete_credential();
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
    use super::*;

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
