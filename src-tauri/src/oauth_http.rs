//! The real sign-in service: GitHub's OAuth Device Flow over HTTPS (RFC 8628). Only the
//! founder's public client id is sent; there is no client secret. Every request has a 10 second
//! timeout. Error text is written here in plain words and never includes a token or a device
//! code. The unit tests cover only parsing of GitHub's replies; nothing here is called in tests.

use std::time::Duration;

use factory_board_engine::ports::{DeviceCode, GitHubAuth, TokenGrant, TokenPoll};
use factory_board_engine::EngineError;
use serde_json::Value;

const DEVICE_CODE_URL: &str = "https://github.com/login/device/code";
const TOKEN_URL: &str = "https://github.com/login/oauth/access_token";
const USER_URL: &str = "https://api.github.com/user";
const GRANT_TYPE: &str = "urn:ietf:params:oauth:grant-type:device_code";

pub struct HttpGitHubAuth {
    agent: ureq::Agent,
}

impl Default for HttpGitHubAuth {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(10))
                .user_agent("factory-board")
                .build(),
        }
    }
}

fn err(msg: &str) -> EngineError {
    EngineError::GitHub(msg.to_string())
}

/// Turn a transport failure into a plain sentence. The text never contains the request body.
fn transport(e: ureq::Error) -> EngineError {
    match e {
        ureq::Error::Status(code, _) => err(&format!("GitHub answered with an error (HTTP {code}). Try again in a moment.")),
        ureq::Error::Transport(t) if matches!(t.kind(), ureq::ErrorKind::Io | ureq::ErrorKind::Dns | ureq::ErrorKind::ConnectionFailed) => {
            err("Could not reach GitHub. Check your internet connection and try again.")
        }
        ureq::Error::Transport(_) => err("The request to GitHub failed. Try again in a moment."),
    }
}

impl HttpGitHubAuth {
    fn post_form(&self, url: &str, fields: &[(&str, &str)]) -> Result<Value, EngineError> {
        // GitHub answers 200 with an `error` field for the expected states, so a status error
        // here is a real fault.
        let resp = self.agent.post(url).set("Accept", "application/json").send_form(fields).map_err(transport)?;
        resp.into_json::<Value>().map_err(|_| err("GitHub sent a reply the board could not read."))
    }
}

impl GitHubAuth for HttpGitHubAuth {
    fn request_device_code(&self, client_id: &str, scope: &str) -> Result<DeviceCode, EngineError> {
        let json = self.post_form(DEVICE_CODE_URL, &[("client_id", client_id), ("scope", scope)])?;
        parse_device_code(&json)
    }

    fn poll_token(&self, client_id: &str, device_code: &str) -> Result<TokenPoll, EngineError> {
        let json = self
            .post_form(TOKEN_URL, &[("client_id", client_id), ("device_code", device_code), ("grant_type", GRANT_TYPE)])?;
        parse_poll(&json)
    }

    fn refresh_token(&self, client_id: &str, refresh_token: &str) -> Result<Option<TokenGrant>, EngineError> {
        let json = self.post_form(
            TOKEN_URL,
            &[("client_id", client_id), ("refresh_token", refresh_token), ("grant_type", "refresh_token")],
        )?;
        parse_refresh(&json)
    }

    fn user_login(&self, token: &str) -> Result<String, EngineError> {
        let resp = self
            .agent
            .get(USER_URL)
            .set("Accept", "application/vnd.github+json")
            .set("Authorization", &format!("Bearer {token}"))
            .call()
            .map_err(transport)?;
        let json: Value = resp.into_json().map_err(|_| err("GitHub sent a reply the board could not read."))?;
        json["login"].as_str().map(String::from).ok_or_else(|| err("GitHub did not say who signed in."))
    }
}

/// A reply to the device-code request: the code pair, or an explained refusal.
pub fn parse_device_code(json: &Value) -> Result<DeviceCode, EngineError> {
    if let Some(e) = json["error"].as_str() {
        return Err(describe_error(e, json));
    }
    let text = |k: &str| json[k].as_str().map(String::from);
    match (text("device_code"), text("user_code"), text("verification_uri")) {
        (Some(device_code), Some(user_code), Some(verification_uri)) => Ok(DeviceCode {
            device_code,
            user_code,
            verification_uri,
            interval: json["interval"].as_u64().unwrap_or(5),
            expires_in: json["expires_in"].as_u64().unwrap_or(900),
        }),
        _ => Err(err("GitHub's reply did not include a sign-in code.")),
    }
}

/// A reply to a token poll, by RFC 8628 section 3.5.
pub fn parse_poll(json: &Value) -> Result<TokenPoll, EngineError> {
    if let Some(grant) = parse_grant(json) {
        return Ok(TokenPoll::Token(grant));
    }
    match json["error"].as_str() {
        Some("authorization_pending") => Ok(TokenPoll::Pending),
        Some("slow_down") => Ok(TokenPoll::SlowDown { interval: json["interval"].as_u64() }),
        Some("expired_token") => Ok(TokenPoll::Expired),
        Some("access_denied") => Ok(TokenPoll::Denied),
        Some(other) => Err(describe_error(other, json)),
        None => Err(err("GitHub's reply did not include a token or an error.")),
    }
}

fn parse_grant(json: &Value) -> Option<TokenGrant> {
    Some(TokenGrant {
        token: json["access_token"].as_str()?.to_string(),
        expires_in: json["expires_in"].as_u64(),
        refresh_token: json["refresh_token"].as_str().map(String::from),
    })
}

/// A reply to a refresh. `None`: GitHub no longer accepts the refresh token.
pub fn parse_refresh(json: &Value) -> Result<Option<TokenGrant>, EngineError> {
    if let Some(grant) = parse_grant(json) {
        return Ok(Some(grant));
    }
    match json["error"].as_str() {
        Some("bad_refresh_token") => Ok(None),
        Some(other) => Err(describe_error(other, json)),
        None => Err(err("GitHub's reply did not include a token or an error.")),
    }
}

fn describe_error(code: &str, json: &Value) -> EngineError {
    match code {
        "device_flow_disabled" => err(
            "Device Flow is not turned on for this OAuth App. On GitHub, open the app's settings, tick \"Enable Device Flow\", save, and try again.",
        ),
        "incorrect_client_credentials" | "unauthorized_client" => {
            err("GitHub does not recognise this client id. Check it against the OAuth App's settings on GitHub.")
        }
        "incorrect_device_code" | "bad_verification_code" => err("The sign-in code was not accepted. Start again."),
        _ => match json["error_description"].as_str() {
            Some(d) => err(&format!("GitHub refused the sign-in: {d}")),
            None => err(&format!("GitHub refused the sign-in ({code}).")),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_device_code_reply() {
        let d = parse_device_code(&json!({
            "device_code": "dc", "user_code": "WDJB-MJHT", "verification_uri": "https://github.com/login/device",
            "expires_in": 899, "interval": 5
        }))
        .unwrap();
        assert_eq!((d.user_code.as_str(), d.interval, d.expires_in), ("WDJB-MJHT", 5, 899));
    }

    #[test]
    fn a_disabled_device_flow_is_explained_in_plain_words() {
        let e = parse_device_code(&json!({ "error": "device_flow_disabled" })).unwrap_err().to_string();
        assert!(e.contains("Enable Device Flow"), "{e}");
        assert!(parse_device_code(&json!({ "error": "incorrect_client_credentials" })).is_err());
    }

    #[test]
    fn maps_every_poll_answer() {
        assert_eq!(parse_poll(&json!({ "error": "authorization_pending" })).unwrap(), TokenPoll::Pending);
        assert_eq!(parse_poll(&json!({ "error": "slow_down", "interval": 10 })).unwrap(), TokenPoll::SlowDown { interval: Some(10) });
        assert_eq!(parse_poll(&json!({ "error": "slow_down" })).unwrap(), TokenPoll::SlowDown { interval: None });
        assert_eq!(parse_poll(&json!({ "error": "expired_token" })).unwrap(), TokenPoll::Expired);
        assert_eq!(parse_poll(&json!({ "error": "access_denied" })).unwrap(), TokenPoll::Denied);
        assert_eq!(parse_poll(&json!({ "access_token": "gho_x", "token_type": "bearer" })).unwrap(), TokenPoll::Token("gho_x".into()));
        assert!(parse_poll(&json!({ "error": "unsupported_grant_type" })).is_err());
        assert!(parse_poll(&json!({})).is_err());
    }

    #[test]
    fn keeps_the_refresh_token_of_an_expiring_grant() {
        let reply = json!({ "access_token": "gho_x", "expires_in": 28800, "refresh_token": "ghr_y" });
        let grant = TokenGrant { token: "gho_x".into(), expires_in: Some(28800), refresh_token: Some("ghr_y".into()) };
        assert!(parse_poll(&reply).unwrap() == TokenPoll::Token(grant.clone()));
        assert!(parse_refresh(&reply).unwrap() == Some(grant));
        assert!(parse_refresh(&json!({ "error": "bad_refresh_token" })).unwrap().is_none());
        assert!(parse_refresh(&json!({ "error": "incorrect_client_credentials" })).is_err());
    }

    #[test]
    fn an_error_never_repeats_the_token_or_the_device_code() {
        let e = parse_poll(&json!({ "error": "weird", "error_description": "nope", "device_code": "SECRET" })).unwrap_err();
        assert!(!e.to_string().contains("SECRET"));
    }
}
