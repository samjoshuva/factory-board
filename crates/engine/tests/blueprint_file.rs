//! The blueprint file: what a team may write, what is refused, and where a card goes.

use factory_board_engine::blueprint::{holds_floor, parse, Blueprint, PathTo, StepType, CHECKS, DEFAULT_BLUEPRINT, REVIEW};

/// Work with no repo: an article, from brief to published.
const ARTICLE: &str = r#"
version = 2

[blueprints.article]
deliver = { commands = ["./publish.sh draft.md"], secrets = ["SITE_TOKEN"] }

[[blueprints.article.steps]]
name = "Research"
do = "Find sources."
tools = ["analytics"]
when = "the brief names no sources"

[[blueprints.article.steps]]
name = "Draft"
do = "Write the article."
skills = ["write"]
check = ["Every claim has a source", "Under 800 words"]
end_when = "the site already says this"

[[blueprints.article.steps]]
name = "Pictures"
who = "you"
do = "Add the photos."
"#;

fn refused(from: &str, to: &str) -> String {
    assert!(ARTICLE.contains(from), "{from}");
    parse(&ARTICLE.replacen(from, to, 1)).unwrap_err().join("\n")
}

/// A Blueprint of agent steps with these names and extra lines.
fn flow(deliver: &str, steps: &[(&str, &str)]) -> Blueprint {
    let steps: String = steps.iter().map(|(n, more)| format!("[[blueprints.w.steps]]\nname = \"{n}\"\n{more}\n")).collect();
    let text = format!("version = 2\n[blueprints.w]\n{deliver}\n{steps}");
    parse(&text).unwrap_or_else(|p| panic!("{p:?}\n{text}")).blueprints.remove("w").unwrap()
}

fn places(b: &Blueprint) -> Vec<(&str, StepType)> {
    b.places().into_iter().map(|p| (p.name, p.kind)).collect()
}

/// Where a card goes on to from `from`, in words.
fn onward(b: &Blueprint, from: Option<&str>) -> Vec<String> {
    let places = b.places();
    let to = |p: PathTo| match p {
        PathTo::Place(at) => places[at].name.to_string(),
        PathTo::Done => "Done".into(),
        PathTo::Finished => "ends".into(),
    };
    b.onward(from.map(|n| b.index_of(n).unwrap())).into_iter().map(|p| to(p.to) + if p.when.is_some() { "?" } else { "" }).collect()
}

#[test]
fn the_shipped_blueprints_are_ones_the_board_can_run() {
    for text in [DEFAULT_BLUEPRINT, include_str!("../src/software.toml"), include_str!("../src/seo_article.toml")] {
        parse(text).unwrap();
    }
    let file = parse(DEFAULT_BLUEPRINT).unwrap();
    let (name, software) = file.for_labels(&[]).unwrap();
    assert_eq!(name, "software");
    assert!(software.pull_request());
    assert_eq!(places(software).iter().map(|p| p.0).collect::<Vec<_>>(), ["Plan", "Build", "Checks", "Review"]);
}

#[test]
fn work_without_a_repo_is_written_the_same_way() {
    let file = parse(ARTICLE).unwrap();
    assert_eq!(file.default, "article", "the only blueprint is the default without saying so");
    assert_eq!(
        places(&file.blueprints["article"]),
        [("Research", StepType::Agent), ("Draft", StepType::Agent), ("Pictures", StepType::Task), (REVIEW, StepType::Approval)]
    );
}

#[test]
fn a_person_reviews_every_blueprint_whatever_it_says() {
    for deliver in ["", "deliver = \"folder\"", "deliver = \"pull request\"", "deliver = { commands = [\"./x.sh\"] }"] {
        let b = flow(deliver, &[("Make", ""), ("Tidy", "when = \"it is untidy\"")]);
        let all = b.places();
        let last = all.last().unwrap();
        assert!(last.name == REVIEW && last.waits(), "{deliver}");
        // No condition skips it, and no step leads past it.
        for at in 0..all.len() - 1 {
            assert!(b.onward(Some(at)).iter().all(|p| p.to != PathTo::Done), "{deliver}: {}", all[at].name);
        }
    }
}

#[test]
fn the_checks_come_after_the_last_step_that_builds_and_no_condition_skips_them() {
    let b = flow("deliver = \"pull request\"", &[("Plan", "approve = true"), ("Build", ""), ("Docs", "when = \"words change\""), ("Call", "who = \"you\"")]);
    assert_eq!(places(&b).iter().map(|p| p.0).collect::<Vec<_>>(), ["Plan", "Build", "Docs", CHECKS, "Call", REVIEW]);
    assert_eq!(onward(&b, Some("Build")), ["Docs?", CHECKS]);
    assert_eq!(onward(&b, Some("Docs")), [CHECKS]);
    // Only a pull request is tried by the board; other work is checked in its own step.
    assert!(!flow("deliver = \"folder\"", &[("Make", "")]).has_checks());
}

#[test]
fn a_step_with_a_condition_may_be_skipped_and_one_may_end_the_card() {
    let article = parse(ARTICLE).unwrap().blueprints.remove("article").unwrap();
    assert_eq!(onward(&article, None), ["Research?", "Draft"]);
    assert_eq!(onward(&article, Some("Draft")), ["ends?", "Pictures"]);
    assert_eq!(onward(&article, Some("Pictures")), [REVIEW]);
    assert_eq!(onward(&article, Some(REVIEW)), ["Done"]);
}

#[test]
fn an_approved_first_step_with_work_after_it_is_the_plan() {
    assert_eq!(flow("", &[("Think", "approve = true"), ("Make", "")]).plan_step().unwrap().name, "Think");
    assert!(flow("", &[("Think", ""), ("Make", "")]).plan_step().is_none(), "nobody approves it");
    assert!(flow("", &[("Write", "approve = true")]).plan_step().is_none(), "nothing comes of it");
    assert!(flow("", &[("Write", "approve = true"), ("Call", "who = \"you\"")]).plan_step().is_none());
}

#[test]
fn no_file_can_deliver_without_a_person_or_switch_off_the_guard() {
    for line in ["guard = false", "review = false", "approve = false", "checks = false", "wait = false"] {
        let why = refused("[blueprints.article]\n", &format!("[blueprints.article]\n{line}\n"));
        assert!(why.contains("unknown field"), "{line}: {why}");
    }
    assert!(refused("version = 2\n", "version = 2\nguard = false\n").contains("unknown field"));
    // A step has no way to deliver.
    assert!(refused("name = \"Draft\"", "name = \"Draft\"\ndeliver = \"folder\"").contains("unknown field"));
    assert!(refused("name = \"Draft\"", "name = \"Draft\"\ncommands = [\"./x.sh\"]").contains("unknown field"));
}

#[test]
fn the_boards_own_places_cannot_be_steps() {
    for name in ["Inbox", "Checks", "review", "DONE"] {
        let why = refused("name = \"Draft\"", &format!("name = \"{name}\""));
        assert!(why.contains("places the board adds"), "{name}: {why}");
    }
}

#[test]
fn mistakes_are_named() {
    for (from, to, expect) in [
        ("version = 2", "version = 9", "version 9 is not known"),
        ("version = 2", "version = 2\ndefault = \"poem\"", "\"poem\", which is not a blueprint"),
        ("name = \"Draft\"", "name = \"Research\"", "two steps called \"Research\""),
        ("name = \"Draft\"", "name = \"research\"", "two steps called \"research\""),
        ("name = \"Draft\"", "name = \"Draft \"", "starts or ends with a space"),
        ("name = \"Draft\"", "name = \"\"", "the name is empty"),
        ("skills = [\"write\"]", "skills = [\"../write\"]", "not a usable skill name"),
        ("\"Under 800 words\"", "\" \"", "a line in check is empty"),
        ("when = \"the brief names no sources\"", "when = \"\"", "when is empty"),
        ("end_when = \"the site already says this\"", "end_when = \"\"", "end_when is empty"),
        ("end_when = \"the site already says this\"", "end_when = \"x\"\napprove = true", "end_when is not needed where you approve"),
        ("who = \"you\"", "who = \"you\"\ncheck = [\"they look good\"]", "are for an agent's step"),
        ("who = \"you\"", "who = \"me\"", "Fix:"),
        ("deliver = {", "deliver = \"email\"\nx-was = {", "deliver is \"pull request\", \"folder\" or"),
        ("[\"./publish.sh draft.md\"]", "[]", "no command to run"),
        ("[\"SITE_TOKEN\"]", "[\"site token\"]", "environment variable"),
        ("when = \"the brief names no sources\"", "approve = true\ncheck = [\"It is short\"]", "a plan has no check"),
    ] {
        let why = refused(from, to);
        assert!(why.contains(expect), "{to}: {why}");
    }
    let empty = parse("version = 2\n[blueprints.w]\n").unwrap_err().join("\n");
    assert!(empty.contains("has no steps"), "{empty}");
    let nobody_builds = parse("version = 2\n[blueprints.w]\ndeliver = \"pull request\"\n[[blueprints.w.steps]]\nname = \"Call\"\nwho = \"you\"\n").unwrap_err().join("\n");
    assert!(nobody_builds.contains("an agent builds something"), "{nobody_builds}");
}

#[test]
fn a_file_with_several_blueprints_says_which_one_a_card_without_labels_takes() {
    let two = |labels: &str| format!("{}\n[blueprints.poem]\n{labels}\n[[blueprints.poem.steps]]\nname = \"Write\"\n", ARTICLE.trim());
    assert!(parse(&two("")).unwrap_err().join("\n").contains("add default ="));
    // Only one of them can be for a card without labels, so it needs no saying.
    assert_eq!(parse(&two("labels = [\"poem\"]")).unwrap().default, "article");
}

#[test]
fn a_kept_version_that_breaks_a_rule_is_never_followed() {
    let mut b = flow("deliver = \"pull request\"", &[("Build", "")]);
    assert!(holds_floor("w", &b));
    b.steps[0].name = "Review".into();
    assert!(!holds_floor("w", &b));
}
