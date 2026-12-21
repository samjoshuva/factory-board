//! No credential-shaped text in a Blueprint.

use factory_board_engine::blueprint::parse;

fn file(rest: &str, step: &str) -> String {
    format!("version = 2\n\n[blueprints.w]\n{rest}\n\n[[blueprints.w.steps]]\nname = \"Make\"\n{step}\n")
}

#[test]
fn words_or_a_command_that_look_like_a_key_are_refused_without_repeating_it() {
    let key = "sk-abcdefghijklmnopqrstuvwx";
    let step = |line: String| file("", &line);
    for text in [
        step(format!("do = \"use {key} to log in\"")),
        step(format!("check = [\"{key} works\"]")),
        step(format!("when = \"{key} is set\"")),
        step(format!("end_when = \"{key} is set\"")),
        file(&format!("deliver = {{ commands = [\"curl -H 'Authorization: {key}' x\"] }}"), ""),
    ] {
        let err = format!("{:?}", parse(&text).err().expect("refused"));
        assert!(err.contains("password or key"), "{err}");
        assert!(!err.contains(key), "{err}");
    }
}

#[test]
fn ordinary_words_and_commands_are_not_mistaken_for_keys() {
    let text = file("deliver = { commands = [\"pnpm ship --task-runner=sk-short\", \"cargo publish\"] }", "do = \"Write task-by-task notes\"");
    assert!(parse(&text).is_ok(), "{:?}", parse(&text).err());
}
