//! Sign in with GitHub (OAuth Device Flow) through the engine interface, with the fake
//! sign-in service and token store. Nothing here talks to a network.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use factory_board_engine::auth::{AuthVia, LoginPoll, RefreshingTokenStore, NO_CLIENT_ID};
use factory_board_engine::fakes::{Fakes, ScriptedRun, FAKE_OAUTH_TOKEN};
use factory_board_engine::ports::{Clock, TokenGrant, TokenPoll, TokenStore};
use factory_board_engine::{Card, Command, Engine, EngineError, Event, Phase, Status};

fn engine_with_client_id(fakes: &Fakes) -> Engine {
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    engine.dispatch(Command::SetGithubClientId { client_id: "Iv1.public-client-id".into() }).unwrap();
    engine
}

fn start(engine: &mut Engine) -> factory_board_engine::auth::LoginStart {
    match engine.dispatch(Command::StartGithubLogin).unwrap().remove(0) {
        Event::GithubLoginStarted { login } => login,
        other => panic!("expected a started sign-in, got {other:?}"),
    }
}

fn poll(engine: &mut Engine) -> LoginPoll {
    match engine.dispatch(Command::PollGithubLogin).unwrap().remove(0) {
        Event::GithubLoginPolled { poll } => poll,
        other => panic!("expected a poll, got {other:?}"),
    }
}

#[test]
fn signing_in_gives_the_code_then_stores_the_token_and_reports_the_login() {
    let fakes = Fakes::new();
    let mut engine = engine_with_client_id(&fakes);
    assert_eq!(engine.github_auth_status().via, AuthVia::GhCli);

    let started = start(&mut engine);
    assert_eq!(started.user_code, "WDJB-MJHT");
    assert_eq!(started.verification_uri, "https://example.test/login/device");
    assert_eq!((started.interval, started.expires_in), (5, 900));
    // The board asked for the repo scope with the founder's own client id.
    assert_eq!(fakes.auth.requests(), vec![("Iv1.public-client-id".to_string(), "repo".to_string())]);
    assert!(fakes.tokens.peek().is_none(), "nothing is stored before approval");

    assert_eq!(poll(&mut engine), LoginPoll::SignedIn { login: "octocat".into() });
    assert_eq!(fakes.tokens.peek().unwrap().token, FAKE_OAUTH_TOKEN);
    let status = engine.github_auth_status();
    assert_eq!((status.via, status.login.as_deref()), (AuthVia::Oauth, Some("octocat")));
    assert_eq!(status.summary, "Signed in as @octocat via OAuth");
}

#[test]
fn pending_then_success() {
    let fakes = Fakes::new();
    fakes.auth.script(vec![TokenPoll::Pending, TokenPoll::Pending, TokenPoll::Token(FAKE_OAUTH_TOKEN.into())]);
    let mut engine = engine_with_client_id(&fakes);
    start(&mut engine);

    assert_eq!(poll(&mut engine), LoginPoll::Pending { interval: 5 });
    assert_eq!(poll(&mut engine), LoginPoll::Pending { interval: 5 });
    assert!(fakes.tokens.peek().is_none());
    assert_eq!(poll(&mut engine), LoginPoll::SignedIn { login: "octocat".into() });
    assert_eq!(fakes.auth.polls(), 3);
}

#[test]
fn slow_down_raises_the_interval_and_it_stays_raised() {
    let fakes = Fakes::new();
    fakes.auth.script(vec![
        TokenPoll::SlowDown { interval: None },
        TokenPoll::Pending,
        TokenPoll::SlowDown { interval: Some(30) },
        TokenPoll::Pending,
    ]);
    let mut engine = engine_with_client_id(&fakes);
    start(&mut engine);

    // No interval given: five seconds more, as RFC 8628 says.
    assert_eq!(poll(&mut engine), LoginPoll::SlowDown { interval: 10 });
    assert_eq!(poll(&mut engine), LoginPoll::Pending { interval: 10 });
    // GitHub names a longer one: use it.
    assert_eq!(poll(&mut engine), LoginPoll::SlowDown { interval: 30 });
    assert_eq!(poll(&mut engine), LoginPoll::Pending { interval: 30 });
}

#[test]
fn an_expired_code_says_so_and_ends_the_sign_in() {
    let fakes = Fakes::new();
    fakes.auth.script(vec![TokenPoll::Expired]);
    let mut engine = engine_with_client_id(&fakes);
    start(&mut engine);

    let LoginPoll::Expired { message } = poll(&mut engine) else { panic!("expected expired") };
    assert!(message.contains("Start again"), "{message}");
    // The sign-in is over: polling again is a plain error, not another request to GitHub.
    let err = engine.dispatch(Command::PollGithubLogin).unwrap_err().to_string();
    assert!(err.contains("no sign-in under way"), "{err}");
    assert!(fakes.tokens.peek().is_none());
}

struct TestClock(Arc<AtomicU64>);
impl Clock for TestClock {
    fn now_unix(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

#[test]
fn a_code_past_its_lifetime_expires_without_asking_github() {
    let fakes = Fakes::new();
    let now = Arc::new(AtomicU64::new(1_000));
    let mut ports = fakes.ports(0);
    ports.clock = Arc::new(TestClock(now.clone()));
    let mut engine = Engine::new(ports).unwrap();
    engine.dispatch(Command::SetGithubClientId { client_id: "id".into() }).unwrap();
    start(&mut engine);

    now.store(1_000 + 900, Ordering::SeqCst);
    assert!(matches!(poll(&mut engine), LoginPoll::Expired { .. }));
    assert_eq!(fakes.auth.polls(), 0);
}

#[test]
fn declining_on_github_is_denied_with_a_plain_message() {
    let fakes = Fakes::new();
    fakes.auth.script(vec![TokenPoll::Denied]);
    let mut engine = engine_with_client_id(&fakes);
    start(&mut engine);

    let LoginPoll::Denied { message } = poll(&mut engine) else { panic!("expected denied") };
    assert!(message.contains("declined"), "{message}");
    assert!(fakes.tokens.peek().is_none());
    assert_eq!(engine.github_auth_status().via, AuthVia::GhCli);
}

#[test]
fn signing_out_clears_the_token_store_and_falls_back_to_the_gh_login() {
    let fakes = Fakes::new();
    let mut engine = engine_with_client_id(&fakes);
    start(&mut engine);
    poll(&mut engine);
    assert!(fakes.tokens.peek().is_some());

    let events = engine.dispatch(Command::SignOutGithub).unwrap();
    assert_eq!(events, vec![Event::GithubSignedOut]);
    assert!(fakes.tokens.peek().is_none());
    let status = engine.github_auth_status();
    assert_eq!((status.via, status.login.as_deref()), (AuthVia::GhCli, Some("gh-user")));

    fakes.github.sign_out();
    let status = engine.github_auth_status();
    assert_eq!((status.via, status.login), (AuthVia::SignedOut, None));
    assert_eq!(status.summary, "Not signed in to GitHub");
}

#[test]
fn without_a_client_id_it_says_so_in_plain_words_and_asks_nothing_of_github() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(1)).unwrap();
    assert!(!engine.github_auth_status().client_id_set);

    let err = engine.dispatch(Command::StartGithubLogin).unwrap_err();
    assert!(matches!(&err, EngineError::Invalid(m) if m == NO_CLIENT_ID));
    assert!(err.to_string().contains("README"));
    assert!(err.to_string().contains("gh login still works"));
    assert!(fakes.auth.requests().is_empty());
    // The gh login path is untouched.
    assert!(engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).is_ok());
}

#[test]
fn the_client_id_can_come_from_the_environment_or_a_saved_setting_and_the_environment_wins() {
    let fakes = Fakes::new();
    let mut ports = fakes.ports(1);
    ports.env_client_id = Some("from-env".into());
    let mut engine = Engine::new(ports).unwrap();
    assert!(engine.github_auth_status().client_id_set);
    engine.dispatch(Command::SetGithubClientId { client_id: "saved".into() }).unwrap();
    start(&mut engine);
    assert_eq!(fakes.auth.requests()[0].0, "from-env");

    // A saved id survives a restart and a blank one clears it.
    let fakes = Fakes::new();
    let mut engine = engine_with_client_id(&fakes);
    let mut engine2 = Engine::new(fakes.ports(1)).unwrap();
    assert!(engine2.github_auth_status().client_id_set);
    engine.dispatch(Command::SetGithubClientId { client_id: "  ".into() }).unwrap();
    assert!(!engine.github_auth_status().client_id_set);
    let _ = engine2.dispatch(Command::StartGithubLogin);
}

#[test]
fn an_empty_client_id_from_the_environment_counts_as_not_set() {
    let fakes = Fakes::new();
    let mut ports = fakes.ports(1);
    ports.env_client_id = Some("  ".into());
    let mut engine = Engine::new(ports).unwrap();
    assert!(!engine.github_auth_status().client_id_set);
    let err = engine.dispatch(Command::StartGithubLogin).unwrap_err();
    assert!(matches!(&err, EngineError::Invalid(m) if m == NO_CLIENT_ID));
}

#[test]
fn a_failed_request_to_github_is_an_error_and_starts_nothing() {
    let fakes = Fakes::new();
    fakes.auth.fail_request("GitHub did not answer. Check your connection.");
    let mut engine = engine_with_client_id(&fakes);
    let err = engine.dispatch(Command::StartGithubLogin).unwrap_err().to_string();
    assert!(err.contains("did not answer"));
    assert!(engine.dispatch(Command::PollGithubLogin).is_err());
}

const FACTORY_TOML: &str = r#"
[repo]
base_branch = "main"

[agent]
agent = "claude"
allowed_env = ["PATH", "HOME", "GH_TOKEN", "GITHUB_TOKEN"]
"#;

#[test]
fn the_token_is_never_in_state_events_timelines_or_the_agents_environment() {
    let fakes = Fakes::new();
    fakes.store.saved.lock().unwrap().cards.push(Card {
        id: 7,
        title: "Add dark mode".into(),
        phase: Phase::new("Building"), waiting: true,
        status: Status::Idle,
        kind: Default::default(),
        created_at: 0, origin: Default::default(),
    });
    fakes.repo.put("factory.toml", FACTORY_TOML);
    fakes.agent.scripted.lock().unwrap().push(ScriptedRun::clean("s1", &["Working"], 0.1, 2));
    let mut engine = engine_with_client_id(&fakes);

    let mut events = engine.dispatch(Command::StartGithubLogin).unwrap();
    events.extend(engine.dispatch(Command::PollGithubLogin).unwrap());
    events.extend(engine.dispatch(Command::ConnectRepo { repo: "me/app".into() }).unwrap());
    events.extend(engine.dispatch(Command::StartRun { card: 7, repo: "/repo".into(), prompt: None }).unwrap());
    assert!(fakes.tokens.peek().is_some(), "the founder is signed in with OAuth");

    // Nothing the engine shows, saves or says holds the token.
    let all = serde_json::to_string(&(engine.state(), &events, engine.github_auth_status())).unwrap();
    assert!(!all.contains(FAKE_OAUTH_TOKEN), "token leaked into state or events");
    assert!(!all.contains("fake-device-code"), "device code leaked");
    let saved = serde_json::to_string(&*fakes.store.saved.lock().unwrap()).unwrap();
    assert!(!saved.contains(FAKE_OAUTH_TOKEN), "token leaked into the saved board");
    let timelines = serde_json::to_string(&engine.state().timelines).unwrap();
    assert!(!timelines.contains(FAKE_OAUTH_TOKEN));
    assert!(!format!("{:?}", fakes.tokens.peek()).contains(FAKE_OAUTH_TOKEN), "Debug redacts the token");

    // The agent's environment: no GitHub token variable, by name or by value, even though the
    // project file listed them.
    let requests = fakes.agent.requests.lock().unwrap().clone();
    assert!(!requests.is_empty());
    for request in &requests {
        for name in ["GH_TOKEN", "GITHUB_TOKEN", "GH_ENTERPRISE_TOKEN", "GITHUB_ENTERPRISE_TOKEN"] {
            assert!(!request.allowed_env.iter().any(|n| n == name), "{name} in allowed_env");
            assert!(!request.env.iter().any(|(n, _)| n == name), "{name} in env");
        }
        assert!(!request.env.iter().any(|(_, v)| v == FAKE_OAUTH_TOKEN), "token value in env");
        assert!(!format!("{request:?}").contains(FAKE_OAUTH_TOKEN));
    }
}

/// A board signed in with a token that lasts eight hours, and the store the adapters read.
fn expiring_sign_in() -> (Fakes, Arc<TestClock>, RefreshingTokenStore) {
    let fakes = Fakes::new();
    fakes.auth.script(vec![TokenPoll::Token(TokenGrant {
        token: FAKE_OAUTH_TOKEN.into(),
        expires_in: Some(28_800),
        refresh_token: Some("ghr_first".into()),
    })]);
    let clock = Arc::new(TestClock(Arc::new(AtomicU64::new(1_000))));
    let mut ports = fakes.ports(1);
    ports.clock = clock.clone();
    let mut engine = Engine::new(ports).unwrap();
    engine.dispatch(Command::SetGithubClientId { client_id: "Iv1.public-client-id".into() }).unwrap();
    start(&mut engine);
    poll(&mut engine);
    let store = RefreshingTokenStore::new(fakes.tokens.clone(), fakes.auth.clone(), clock.clone());
    (fakes, clock, store)
}

#[test]
fn an_expiring_token_is_refreshed_shortly_before_it_runs_out() {
    let (fakes, clock, store) = expiring_sign_in();
    assert_eq!(store.get().unwrap().unwrap().token, FAKE_OAUTH_TOKEN);
    assert!(fakes.auth.refreshes().is_empty(), "no refresh while the token is fresh");

    fakes.auth.answer_refresh(Ok(Some(TokenGrant {
        token: "gho_second".into(),
        expires_in: Some(28_800),
        refresh_token: Some("ghr_second".into()),
    })));
    clock.0.store(1_000 + 28_800 - 60, Ordering::SeqCst);
    let renewed = store.get().unwrap().unwrap();
    assert_eq!((renewed.token.as_str(), renewed.login.as_str()), ("gho_second", "octocat"));
    assert_eq!(fakes.tokens.peek().unwrap().refresh_token.as_deref(), Some("ghr_second"));
    store.get().unwrap();
    assert_eq!(fakes.auth.refreshes(), vec![("Iv1.public-client-id".to_string(), "ghr_first".to_string())]);
}

#[test]
fn a_failed_refresh_keeps_the_sign_in_and_a_refused_one_ends_it() {
    let (fakes, clock, store) = expiring_sign_in();
    clock.0.store(100_000, Ordering::SeqCst);

    fakes.auth.answer_refresh(Err("offline".into()));
    assert_eq!(store.get().unwrap().unwrap().token, FAKE_OAUTH_TOKEN);

    fakes.auth.answer_refresh(Ok(None));
    assert!(store.get().unwrap().is_none());
    assert!(fakes.tokens.peek().is_none());
}
