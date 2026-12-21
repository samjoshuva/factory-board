//! Signing in to a dpaperwork host over HTTPS (RFC 8628): ask for a code, then poll until the
//! person has decided in the browser. Only the host and the computer's name are sent. Redirects
//! are not followed, every request has a timeout, and no error text carries a token or a device
//! code. Parsing is tested here; nothing is called over a network in tests.

use std::time::Duration;

use factory_board_engine::ports::{SignInCode, SignInGrant, SignInPoll, SourceSignIn};
use factory_board_engine::EngineError;
use serde_json::{json, Value};

pub struct HttpSourceSignIn {
    agent: ureq::Agent,
}

impl Default for HttpSourceSignIn {
    fn default() -> Self {
        Self { agent: ureq::AgentBuilder::new().timeout(Duration::from_secs(10)).redirects(0).user_agent("factory-board").build() }
    }
}

fn err(msg: &str) -> EngineError {
    EngineError::Source(msg.to_string())
}

fn unreachable_host() -> EngineError {
    err("Could not reach dpaperwork at that address. Check the address and your connection, then try again.")
}

impl HttpSourceSignIn {
    /// A reply of any status that holds JSON: dpaperwork answers a poll that is not yet approved
    /// with 400 and a named error, as RFC 8628 asks.
    fn post(&self, url: &str, body: Value) -> Result<Value, EngineError> {
        let reply = match self.agent.post(url).set("Accept", "application/json").send_json(body) {
            Ok(r) => r,
            Err(ureq::Error::Status(400, r)) => r,
            Err(ureq::Error::Status(404, _)) => {
                return Err(err("That address is not a dpaperwork that can sign Factory in. Check it, or update dpaperwork."))
            }
            Err(ureq::Error::Status(429, _)) => return Err(err("dpaperwork is rate limiting sign-ins. Wait a few minutes, then try again.")),
            Err(ureq::Error::Status(code, _)) => return Err(err(&format!("dpaperwork answered with an error (HTTP {code}). Try again in a moment."))),
            Err(ureq::Error::Transport(_)) => return Err(unreachable_host()),
        };
        reply.into_json::<Value>().map_err(|_| err("dpaperwork sent a reply the board could not read."))
    }
}

impl SourceSignIn for HttpSourceSignIn {
    fn start(&self, host: &str, device: &str) -> Result<SignInCode, EngineError> {
        parse_code(host, &self.post(&format!("{host}/api/factory/device"), json!({ "device": device }))?)
    }

    fn poll(&self, host: &str, device_code: &str) -> Result<SignInPoll, EngineError> {
        parse_poll(&self.post(&format!("{host}/api/factory/device/token"), json!({ "device_code": device_code }))?)
    }
}

/// The reply that starts a sign-in. The page to approve on must be on the host that was asked.
pub fn parse_code(host: &str, json: &Value) -> Result<SignInCode, EngineError> {
    let text = |k: &str| json[k].as_str().map(String::from);
    let (Some(device_code), Some(user_code)) = (text("device_code"), text("user_code")) else {
        return Err(err("dpaperwork's reply did not include a sign-in code."));
    };
    let url = text("verification_uri_complete")
        .filter(|u| u.starts_with(&format!("{host}/")))
        .unwrap_or_else(|| format!("{host}/connect-factory?code={user_code}"));
    Ok(SignInCode {
        device_code,
        user_code,
        url,
        interval: json["interval"].as_u64().unwrap_or(3),
        expires_in: json["expires_in"].as_u64().unwrap_or(600),
    })
}

/// A reply to a poll, by RFC 8628 section 3.5.
pub fn parse_poll(json: &Value) -> Result<SignInPoll, EngineError> {
    if let Some(token) = json["access_token"].as_str() {
        let text = |k: &str| json[k].as_str().unwrap_or_default().to_string();
        let Some(address) = json["mcp_url"].as_str() else { return Err(err("dpaperwork approved the sign-in but did not say which workspace.")) };
        return Ok(SignInPoll::Approved(SignInGrant { token: token.into(), address: address.into(), workspace: text("workspace"), you: text("user") }));
    }
    match json["error"].as_str() {
        Some("authorization_pending") => Ok(SignInPoll::Pending),
        Some("slow_down") => Ok(SignInPoll::SlowDown { interval: json["interval"].as_u64() }),
        Some("expired_token") => Ok(SignInPoll::Expired),
        Some("access_denied") => Ok(SignInPoll::Denied),
        Some(_) => Err(err("dpaperwork refused the sign-in. Start again.")),
        None => Err(err("dpaperwork's reply did not include a token or an answer.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "https://app.work.example";

    #[test]
    fn reads_a_code_and_keeps_the_page_on_the_host_that_was_asked() {
        let ok = json!({ "device_code": "d", "user_code": "ABCD-2345", "verification_uri_complete": "https://app.work.example/connect-factory?code=ABCD-2345", "interval": 3, "expires_in": 600 });
        let c = parse_code(HOST, &ok).unwrap();
        assert_eq!((c.user_code.as_str(), c.interval, c.expires_in), ("ABCD-2345", 3, 600));
        assert_eq!(c.url, "https://app.work.example/connect-factory?code=ABCD-2345");
        let elsewhere = json!({ "device_code": "d", "user_code": "ABCD-2345", "verification_uri_complete": "https://evil.example/x" });
        assert_eq!(parse_code(HOST, &elsewhere).unwrap().url, "https://app.work.example/connect-factory?code=ABCD-2345");
        assert!(parse_code(HOST, &json!({})).is_err());
    }

    #[test]
    fn maps_every_poll_answer() {
        assert_eq!(parse_poll(&json!({ "error": "authorization_pending" })).unwrap(), SignInPoll::Pending);
        assert_eq!(parse_poll(&json!({ "error": "slow_down", "interval": 5 })).unwrap(), SignInPoll::SlowDown { interval: Some(5) });
        assert_eq!(parse_poll(&json!({ "error": "expired_token" })).unwrap(), SignInPoll::Expired);
        assert_eq!(parse_poll(&json!({ "error": "access_denied" })).unwrap(), SignInPoll::Denied);
        let approved = parse_poll(&json!({ "access_token": "dpw_mcp_x", "mcp_url": "https://app.work.example/api/workspaces/w/mcp", "workspace": "Studio", "user": "Sam" })).unwrap();
        assert_eq!(
            approved,
            SignInPoll::Approved(SignInGrant { token: "dpw_mcp_x".into(), address: "https://app.work.example/api/workspaces/w/mcp".into(), workspace: "Studio".into(), you: "Sam".into() })
        );
        assert!(parse_poll(&json!({ "error": "weird" })).is_err());
        assert!(parse_poll(&json!({})).is_err());
        assert!(parse_poll(&json!({ "access_token": "dpw_mcp_x" })).is_err());
    }

    #[test]
    fn an_error_never_repeats_the_token_or_the_device_code() {
        let e = parse_poll(&json!({ "error": "weird", "device_code": "SECRET", "access_token_hint": "dpw_mcp_SECRET" })).unwrap_err();
        assert!(!e.to_string().contains("SECRET"));
    }
}
