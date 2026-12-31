//! A secret in flight, such as a Source's token. Values live in the operating system's keychain
//! behind the `SecretStore` port, never in a file, the saved board, an event or an agent run.

use serde::{Deserialize, Serialize};

/// Its `Debug` hides it, so a logged command or event cannot leak it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(..)")
    }
}
