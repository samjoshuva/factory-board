//! Signing the founder in to GitHub with OAuth (Device Flow), and saying who the board acts as.
//!
//! The service is shared (`Engine::github_auth`) so the shell can poll without holding the
//! engine, which would freeze the board during a network call. The token only ever moves
//! between the [`GitHubAuth`] adapter and the [`TokenStore`]: it is not part of any value this
//! module returns, so it cannot reach the board state, an event, a timeline or an error.

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::ports::{Clock, GitHub, GitHubAuth, StoredToken, TokenGrant, TokenPoll, TokenStore};
use crate::EngineError;

/// The OAuth scope the board asks for: read and write on the founder's repositories (issues,
/// pull requests, merges, pushes).
pub const SCOPE: &str = "repo";

/// Environment variable that supplies the OAuth App's public client id.
pub const CLIENT_ID_ENV: &str = "FACTORY_BOARD_GITHUB_CLIENT_ID";

/// Shown when no OAuth App client id is set.
pub const NO_CLIENT_ID: &str = "Sign in with GitHub needs an OAuth App client id, and none is set. \
Register an OAuth App with Device Flow enabled (steps in the README, \"Sign in with GitHub\"), then set \
FACTORY_BOARD_GITHUB_CLIENT_ID or paste the client id here. Connecting with your gh login still works.";

/// How the board is signed in to GitHub.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthVia {
    /// The OAuth token the board holds (Keychain). Wins over the gh login.
    Oauth,
    /// The `gh` CLI's own login.
    GhCli,
    SignedOut,
}

/// Who the board acts as, and whether Sign in with GitHub can be started.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GithubAuthStatus {
    pub via: AuthVia,
    pub login: Option<String>,
    /// Whether an OAuth App client id is known (env var or saved setting).
    pub client_id_set: bool,
    /// One plain line for a chip or tooltip, such as "Signed in as @octocat via OAuth".
    pub summary: String,
}

/// The answer to one poll of a sign-in that is under way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum LoginPoll {
    /// Not approved yet; poll again after `interval` seconds.
    Pending { interval: u64 },
    /// GitHub asked for slower polling; this is the new interval.
    SlowDown { interval: u64 },
    SignedIn { login: String },
    Denied { message: String },
    Expired { message: String },
}

/// The code the founder types on GitHub. The device code (the secret half) stays inside.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginStart {
    pub user_code: String,
    pub verification_uri: String,
    pub interval: u64,
    pub expires_in: u64,
}

struct Pending {
    client_id: String,
    device_code: String,
    interval: u64,
    expires_at: u64,
}

struct Inner {
    saved_client_id: Option<String>,
    pending: Option<Pending>,
}

pub struct GithubAuthService {
    auth: Arc<dyn GitHubAuth>,
    tokens: Arc<dyn TokenStore>,
    github: Arc<dyn GitHub>,
    clock: Arc<dyn Clock>,
    env_client_id: Option<String>,
    inner: Mutex<Inner>,
}

fn clean(id: Option<String>) -> Option<String> {
    id.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

impl GithubAuthService {
    pub(crate) fn new(
        auth: Arc<dyn GitHubAuth>,
        tokens: Arc<dyn TokenStore>,
        github: Arc<dyn GitHub>,
        clock: Arc<dyn Clock>,
        env_client_id: Option<String>,
        saved_client_id: Option<String>,
    ) -> Self {
        Self {
            auth,
            tokens,
            github,
            clock,
            env_client_id: clean(env_client_id),
            inner: Mutex::new(Inner { saved_client_id: clean(saved_client_id), pending: None }),
        }
    }

    /// The client id in use: the environment variable wins over the saved setting.
    pub fn client_id(&self) -> Option<String> {
        self.env_client_id.clone().or_else(|| self.inner.lock().unwrap().saved_client_id.clone())
    }

    pub(crate) fn set_saved_client_id(&self, id: Option<String>) {
        self.inner.lock().unwrap().saved_client_id = clean(id);
    }

    /// Ask GitHub for a one-time code. Replaces any sign-in already under way.
    pub fn start(&self) -> Result<LoginStart, EngineError> {
        let client_id = self.client_id().ok_or_else(|| EngineError::Invalid(NO_CLIENT_ID.into()))?;
        let code = self.auth.request_device_code(&client_id, SCOPE)?;
        let interval = code.interval.max(1);
        self.inner.lock().unwrap().pending = Some(Pending {
            client_id,
            device_code: code.device_code,
            interval,
            expires_at: self.clock.now_unix() + code.expires_in,
        });
        Ok(LoginStart {
            user_code: code.user_code,
            verification_uri: code.verification_uri,
            interval,
            expires_in: code.expires_in,
        })
    }

    /// Poll once. On approval the token goes straight into the token store and only the login
    /// comes back.
    pub fn poll(&self) -> Result<LoginPoll, EngineError> {
        let (client_id, device_code, interval, expires_at) = {
            let inner = self.inner.lock().unwrap();
            let p = inner.pending.as_ref().ok_or_else(|| {
                EngineError::Invalid("There is no sign-in under way. Start Sign in with GitHub first.".into())
            })?;
            (p.client_id.clone(), p.device_code.clone(), p.interval, p.expires_at)
        };
        if self.clock.now_unix() >= expires_at {
            self.inner.lock().unwrap().pending = None;
            return Ok(expired());
        }
        match self.auth.poll_token(&client_id, &device_code)? {
            TokenPoll::Pending => Ok(LoginPoll::Pending { interval }),
            TokenPoll::SlowDown { interval: given } => {
                // RFC 8628: add five seconds; honour a longer interval when GitHub names one.
                let next = given.unwrap_or(0).max(interval + 5);
                if let Some(p) = self.inner.lock().unwrap().pending.as_mut() {
                    p.interval = next;
                }
                Ok(LoginPoll::SlowDown { interval: next })
            }
            TokenPoll::Denied => {
                self.inner.lock().unwrap().pending = None;
                Ok(LoginPoll::Denied {
                    message: "You declined the sign-in on GitHub, so nothing was connected. Try again when you are ready."
                        .into(),
                })
            }
            TokenPoll::Expired => {
                self.inner.lock().unwrap().pending = None;
                Ok(expired())
            }
            TokenPoll::Token(grant) => {
                let login = self.auth.user_login(&grant.token)?;
                self.tokens.set(&stored(grant, login.clone(), client_id, self.clock.now_unix()))?;
                self.inner.lock().unwrap().pending = None;
                Ok(LoginPoll::SignedIn { login })
            }
        }
    }

    /// Forget a sign-in under way (the founder pressed Cancel).
    pub fn cancel(&self) {
        self.inner.lock().unwrap().pending = None;
    }

    /// Remove the OAuth token from the token store. The gh login, if any, is untouched.
    pub fn sign_out(&self) -> Result<(), EngineError> {
        self.cancel();
        self.tokens.clear()
    }

    /// Who the board acts as: the OAuth token when there is one, else the gh login.
    pub fn status(&self) -> GithubAuthStatus {
        let client_id_set = self.client_id().is_some();
        let (via, login) = match self.tokens.get() {
            Ok(Some(t)) => (AuthVia::Oauth, Some(t.login)),
            _ => match self.github.cli_login() {
                Some(login) => (AuthVia::GhCli, Some(login)),
                None => (AuthVia::SignedOut, None),
            },
        };
        let summary = match (via, &login) {
            (AuthVia::Oauth, Some(l)) => format!("Signed in as @{l} via OAuth"),
            (AuthVia::GhCli, Some(l)) => format!("Signed in as @{l} via the gh CLI"),
            _ => "Not signed in to GitHub".to_string(),
        };
        GithubAuthStatus { via, login, client_id_set, summary }
    }
}

fn stored(grant: TokenGrant, login: String, client_id: String, now: u64) -> StoredToken {
    StoredToken {
        token: grant.token,
        login,
        expires_at: grant.expires_in.map(|s| now + s),
        refresh_token: grant.refresh_token,
        client_id: Some(client_id),
    }
}

/// Refresh this long before the token runs out, so a command started now still finishes.
const REFRESH_EARLY_SECS: u64 = 300;

/// A [`TokenStore`] that renews an expiring token as it is read, so everything that uses the
/// token (the `gh` and `git` adapters, the sign-in status) gets a working one. A refresh token
/// works only once, so reads and writes take turns.
pub struct RefreshingTokenStore {
    inner: Arc<dyn TokenStore>,
    auth: Arc<dyn GitHubAuth>,
    clock: Arc<dyn Clock>,
    turn: Mutex<()>,
}

impl RefreshingTokenStore {
    pub fn new(inner: Arc<dyn TokenStore>, auth: Arc<dyn GitHubAuth>, clock: Arc<dyn Clock>) -> Self {
        Self { inner, auth, clock, turn: Mutex::new(()) }
    }
}

impl TokenStore for RefreshingTokenStore {
    fn get(&self) -> Result<Option<StoredToken>, EngineError> {
        let _turn = self.turn.lock().unwrap();
        let Some(old) = self.inner.get()? else { return Ok(None) };
        let now = self.clock.now_unix();
        if old.expires_at.is_none_or(|at| now + REFRESH_EARLY_SECS < at) {
            return Ok(Some(old));
        }
        let (Some(refresh), Some(client_id)) = (&old.refresh_token, &old.client_id) else {
            return Ok(Some(old));
        };
        match self.auth.refresh_token(client_id, refresh) {
            Ok(Some(grant)) => {
                let new = stored(grant, old.login.clone(), client_id.clone(), now);
                self.inner.set(&new)?;
                Ok(Some(new))
            }
            // The refresh token is dead: sign out, so the board says so and can fall back to gh.
            Ok(None) => {
                self.inner.clear()?;
                Ok(None)
            }
            // GitHub could not be reached. Keep what we have and try on the next read.
            Err(_) => Ok(Some(old)),
        }
    }

    fn set(&self, token: &StoredToken) -> Result<(), EngineError> {
        let _turn = self.turn.lock().unwrap();
        self.inner.set(token)
    }

    fn clear(&self) -> Result<(), EngineError> {
        let _turn = self.turn.lock().unwrap();
        self.inner.clear()
    }
}

fn expired() -> LoginPoll {
    LoginPoll::Expired { message: "The code ran out before it was approved. Start again to get a new one.".into() }
}
