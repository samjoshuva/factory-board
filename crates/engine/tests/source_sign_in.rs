//! Signing in to dpaperwork in the browser: a code, an approval, and a token nobody copies.

use std::sync::Arc;

use factory_board_engine::fakes::{FakeSourceSignIn, Fakes, FixedClock};
use factory_board_engine::ports::{SignInGrant, SignInPoll};
use factory_board_engine::sign_in::{SignInState, SourceSignInService};
use factory_board_engine::{Command, Engine, Secret};

const HOST: &str = "https://app.work.example";
const ADDRESS: &str = "https://app.work.example/api/workspaces/w1/mcp";
const TOKEN: &str = "dpw_mcp_a-token-that-must-not-leak";

fn grant(address: &str) -> SignInGrant {
    SignInGrant { token: TOKEN.into(), address: address.into(), workspace: "Studio".into(), you: "Founder".into() }
}

fn service(script: Vec<SignInPoll>, now: u64) -> (SourceSignInService, Arc<FakeSourceSignIn>, Fakes) {
    let fakes = Fakes::new();
    let adapter = Arc::new(FakeSourceSignIn::new(script));
    let svc = SourceSignInService::new(adapter.clone(), fakes.secrets.clone(), Arc::new(FixedClock(now)), "Sam's MacBook".into());
    (svc, adapter, fakes)
}

#[test]
fn waits_then_keeps_the_token_in_the_keychain_and_says_only_where_and_who() {
    let (svc, adapter, fakes) = service(vec![SignInPoll::Pending, SignInPoll::Approved(grant(ADDRESS))], 100);
    let start = svc.start(&format!("{HOST}/")).unwrap();
    assert_eq!((start.user_code.as_str(), start.interval), ("ABCD-2345", 3));
    assert!(start.url.starts_with(HOST) && start.url.contains("ABCD-2345"));
    assert_eq!(adapter.hosts.lock().unwrap().as_slice(), [HOST]);
    assert_eq!(adapter.devices.lock().unwrap().as_slice(), ["Sam's MacBook"]);

    assert_eq!(svc.poll().unwrap(), SignInState::Pending { interval: 3 });
    assert!(fakes.secrets.peek(&format!("source:{ADDRESS}")).is_none());

    let done = svc.poll().unwrap();
    assert_eq!(done, SignInState::SignedIn { address: ADDRESS.into(), workspace: "Studio".into(), you: "Founder".into() });
    assert_eq!(fakes.secrets.peek(&format!("source:{ADDRESS}")).as_deref(), Some(TOKEN));
    assert!(!format!("{done:?} {start:?}").contains(TOKEN));
    // The sign-in is over: another poll has nothing to ask.
    assert!(svc.poll().is_err());
}

#[test]
fn connecting_with_no_token_uses_the_one_signing_in_saved() {
    let (svc, _, fakes) = service(vec![SignInPoll::Approved(grant(ADDRESS))], 100);
    svc.start(HOST).unwrap();
    svc.poll().unwrap();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    engine
        .dispatch(Command::ConnectTasks {
            address: ADDRESS.into(),
            token: Secret(String::new()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
            more: vec![],
        })
        .unwrap();
    assert!(matches!(engine.state().github.source, factory_board_engine::SourceChoice::Dpaperwork { .. }));
}

#[test]
fn connecting_with_no_token_and_no_sign_in_says_to_sign_in() {
    let fakes = Fakes::new();
    let mut engine = Engine::new(fakes.ports(100)).unwrap();
    let e = engine
        .dispatch(Command::ConnectTasks {
            address: ADDRESS.into(),
            token: Secret(String::new()),
            project_id: "p1".into(),
            project_name: "Acme".into(),
            more: vec![],
        })
        .unwrap_err()
        .to_string();
    assert!(e.contains("Sign in with dpaperwork"), "{e}");
}

#[test]
fn asking_too_fast_slows_down_and_the_new_pace_sticks() {
    let (svc, _, _) = service(vec![SignInPoll::SlowDown { interval: None }, SignInPoll::Pending], 100);
    svc.start(HOST).unwrap();
    assert_eq!(svc.poll().unwrap(), SignInState::SlowDown { interval: 5 });
    assert_eq!(svc.poll().unwrap(), SignInState::Pending { interval: 5 });
}

#[test]
fn a_refusal_and_an_expired_code_end_the_sign_in_without_a_token() {
    for answer in [SignInPoll::Denied, SignInPoll::Expired] {
        let (svc, _, fakes) = service(vec![answer.clone()], 100);
        svc.start(HOST).unwrap();
        let state = svc.poll().unwrap();
        assert!(matches!(state, SignInState::Denied { .. } | SignInState::Expired { .. }), "{state:?}");
        assert!(fakes.secrets.peek(&format!("source:{ADDRESS}")).is_none());
        assert!(svc.poll().is_err(), "ended");
    }
}

#[test]
fn a_code_not_used_in_time_expires_by_the_clock_without_asking_the_host() {
    let fakes = Fakes::new();
    let adapter = Arc::new(FakeSourceSignIn::new(vec![SignInPoll::Pending]));
    let now = Arc::new(std::sync::atomic::AtomicU64::new(100));
    struct Moving(Arc<std::sync::atomic::AtomicU64>);
    impl factory_board_engine::ports::Clock for Moving {
        fn now_unix(&self) -> u64 {
            self.0.load(std::sync::atomic::Ordering::SeqCst)
        }
    }
    let svc = SourceSignInService::new(adapter, fakes.secrets.clone(), Arc::new(Moving(now.clone())), "x".into());
    svc.start(HOST).unwrap();
    now.store(100 + 601, std::sync::atomic::Ordering::SeqCst);
    assert!(matches!(svc.poll().unwrap(), SignInState::Expired { .. }));
}

#[test]
fn a_reply_naming_another_address_is_refused_and_the_token_is_not_kept() {
    for elsewhere in ["https://evil.example/api/workspaces/w1/mcp", "https://app.work.example.evil.example/api/workspaces/w1/mcp"] {
        let (svc, _, fakes) = service(vec![SignInPoll::Approved(grant(elsewhere))], 100);
        svc.start(HOST).unwrap();
        let e = svc.poll().unwrap_err().to_string();
        assert!(e.contains("different address"), "{e}");
        assert!(fakes.secrets.peek(&format!("source:{elsewhere}")).is_none());
        assert!(!e.contains(TOKEN));
    }
}

#[test]
fn only_a_secure_host_is_asked() {
    let (svc, adapter, _) = service(vec![SignInPoll::Pending], 100);
    assert!(svc.start("http://work.example").is_err());
    assert!(svc.start("not a host").is_err());
    assert!(adapter.hosts.lock().unwrap().is_empty());
    assert!(svc.start("http://localhost:3000").is_ok());
}
