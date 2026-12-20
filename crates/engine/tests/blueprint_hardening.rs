//! Blueprint file rules: a prompt on an approval, and no credential-shaped text in a Blueprint.

use factory_board_engine::blueprint::parse;

fn file(phase: &str) -> String {
    format!(
        "version = 1\ndefault = \"w\"\n\n[blueprints.w]\n\n[[blueprints.w.phases]]\nname = \"Make\"\nstep = \"agent\"\n\n[[blueprints.w.phases]]\n{phase}\n"
    )
}

#[test]
fn an_approval_may_carry_a_prompt_for_the_person() {
    let text = file("name = \"Sign off\"\nstep = \"approval\"\nprompt = \"Does the headline match the brief?\"");
    assert!(parse(&text).is_ok(), "{:?}", parse(&text).err());
}

#[test]
fn a_checks_step_still_refuses_a_prompt() {
    let text = file("name = \"Verify\"\nstep = \"checks\"\nprompt = \"hi\"\ncommands = [\"cargo test\"]");
    assert!(parse(&text).is_err());
}

#[test]
fn a_prompt_or_command_that_looks_like_a_key_is_refused_without_repeating_it() {
    let key = "sk-abcdefghijklmnopqrstuvwx";
    let prompt = file(&format!("name = \"Sign off\"\nstep = \"approval\"\nprompt = \"use {key} to log in\""));
    let command = file(&format!("name = \"Verify\"\nstep = \"checks\"\ncommands = [\"curl -H 'Authorization: {key}' x\"]"));
    for text in [prompt, command] {
        let err = format!("{:?}", parse(&text).err().expect("refused"));
        assert!(err.contains("password or key"), "{err}");
        assert!(!err.contains(key), "{err}");
    }
}

#[test]
fn ordinary_words_and_commands_are_not_mistaken_for_keys() {
    let text = file("name = \"Verify\"\nstep = \"checks\"\ncommands = [\"pnpm test --task-runner=sk-short\", \"cargo test\"]");
    assert!(parse(&text).is_ok(), "{:?}", parse(&text).err());
}
