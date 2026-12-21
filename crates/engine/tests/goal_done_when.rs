//! A step's `do` and `check` are text for the agent, and no key may be in them.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::Engine;

const FLOW: &str = "version = 2\n\n[blueprints.w]\n\n[[blueprints.w.steps]]\nname = \"Write\"\ndo = \"Write it\"\ncheck = [\"It reads well\"]\n";

#[test]
fn an_outline_shows_what_to_do_and_what_must_be_true() {
    let e = Engine::new(Fakes::new().ports(100)).unwrap();
    let out = e.blueprint_outline_of(FLOW);
    let step = &out.blueprints[0].steps[0].step;
    assert_eq!((step.work.as_str(), step.check.as_slice()), ("Write it", ["It reads well".to_string()].as_slice()));
}
