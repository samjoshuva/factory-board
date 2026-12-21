//! Signing in to dpaperwork the way Sign in with GitHub works: a short code, an approval in the
//! browser, and a token that arrives without anyone copying it.
//!
//! The service is shared (`Engine::source_sign_in` in the shell) so polling never holds the engine.
//! The token goes from the [`SourceSignIn`] adapter straight into the secret store, under the name
//! the Source reads it from. It is not part of any value this module returns, so it cannot reach
//! the board state, an event, a timeline or an error.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::ports::{Clock, SecretStore, SignInPoll, SourceSignIn};
use crate::source::{check_address, token_name};
use crate::EngineError;

/// What to show while the person approves in the browser.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInStart {
    pub user_code: String,
    /// The page to approve on, with the code filled in. The shell opens it.
    pub url: String,
    pub interval: u64,
    pub expires_in: u64,
}

/// The answer to one poll.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum SignInState {
    Pending { interval: u64 },
    SlowDown { interval: u64 },
    /// Approved. The token is saved; `address` is what to connect with an empty token.
    SignedIn { address: String, workspace: String, you: String },
    Denied { message: String },
    Expired { message: String },
}

struct Pending {
    host: String,
    device_code: String,
    interval: u64,
    expires_at: u64,
}

pub struct SourceSignInService {
    adapter: Arc<dyn SourceSignIn>,
    secrets: Arc<dyn SecretStore>,
    clock: Arc<dyn Clock>,
    device: String,
    pending: Mutex<Option<Pending>>,
}

/// The default host people sign in to. Self-hosted installs type their own.
pub const DEFAULT_HOST: &str = "https://app.dpaperwork.in";

impl SourceSignInService {
    pub fn new(adapter: Arc<dyn SourceSignIn>, secrets: Arc<dyn SecretStore>, clock: Arc<dyn Clock>, device: String) -> Self {
        Self { adapter, secrets, clock, device, pending: Mutex::new(None) }
    }

    /// Ask the host for a code. Replaces any sign-in already under way.
    pub fn start(&self, host: &str) -> Result<SignInStart, EngineError> {
        let host = check_address(host)?;
        let code = self.adapter.start(&host, &self.device)?;
        let interval = code.interval.max(1);
        *self.pending.lock().unwrap() = Some(Pending {
            host,
            device_code: code.device_code,
            interval,
            expires_at: self.clock.now_unix() + code.expires_in,
        });
        Ok(SignInStart { user_code: code.user_code, url: code.url, interval, expires_in: code.expires_in })
    }

    /// Poll once.
    pub fn poll(&self) -> Result<SignInState, EngineError> {
        let (host, device_code, interval, expires_at) = {
            let p = self.pending.lock().unwrap();
            let p = p.as_ref().ok_or_else(|| EngineError::Invalid("There is no sign-in under way. Press Sign in with dpaperwork first.".into()))?;
            (p.host.clone(), p.device_code.clone(), p.interval, p.expires_at)
        };
        if self.clock.now_unix() >= expires_at {
            self.cancel();
            return Ok(expired());
        }
        match self.adapter.poll(&host, &device_code)? {
            SignInPoll::Pending => Ok(SignInState::Pending { interval }),
            SignInPoll::SlowDown { interval: given } => {
                let next = given.unwrap_or(0).max(interval + 2);
                if let Some(p) = self.pending.lock().unwrap().as_mut() {
                    p.interval = next;
                }
                Ok(SignInState::SlowDown { interval: next })
            }
            SignInPoll::Denied => {
                self.cancel();
                Ok(SignInState::Denied { message: "You did not let Factory in, so nothing was connected. Try again when you are ready.".into() })
            }
            SignInPoll::Expired => {
                self.cancel();
                Ok(expired())
            }
            SignInPoll::Approved(grant) => {
                // The token is only ever sent to the host it was asked from: a reply naming another
                // address is refused, not followed.
                let address = check_address(&grant.address)?;
                if !address.starts_with(&format!("{host}/")) {
                    self.cancel();
                    return Err(EngineError::Source("dpaperwork named a different address than the one you signed in to, so the sign-in was dropped.".into()));
                }
                self.secrets.set(&token_name(&address), &grant.token)?;
                self.cancel();
                Ok(SignInState::SignedIn { address, workspace: grant.workspace, you: grant.you })
            }
        }
    }

    /// Forget a sign-in under way (the person pressed Cancel).
    pub fn cancel(&self) {
        *self.pending.lock().unwrap() = None;
    }
}

fn expired() -> SignInState {
    SignInState::Expired { message: "The code ran out before it was approved. Start again to get a new one.".into() }
}
