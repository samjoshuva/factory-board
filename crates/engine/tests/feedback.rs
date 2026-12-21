//! Feedback about Factory, filed as an issue on its repo.

use factory_board_engine::fakes::Fakes;
use factory_board_engine::feedback::{compose, file, FeedbackKind, FEEDBACK_REPO};

#[test]
fn composes_a_titled_issue_with_the_version_and_nothing_else() {
    let issue = compose(FeedbackKind::Bug, "  The board freezes when I switch Factory.\nIt happens twice a day.  ", "0.1.0-beta.9").unwrap();
    assert_eq!(issue.repo, FEEDBACK_REPO);
    assert_eq!(issue.title, "[Bug] The board freezes when I switch Factory.");
    assert!(issue.body.starts_with("The board freezes when I switch Factory.\nIt happens twice a day."));
    assert!(issue.body.ends_with("Filed from Factory 0.1.0-beta.9."));
    assert_eq!(compose(FeedbackKind::Idea, "Let me sort cards by age please", "").unwrap().title, "[Idea] Let me sort cards by age please");
}

#[test]
fn a_long_first_line_is_cut_in_the_title_but_not_the_body() {
    let long = format!("{} end", "word ".repeat(30));
    let issue = compose(FeedbackKind::Other, &long, "").unwrap();
    assert!(issue.title.chars().count() <= "[Feedback] ".len() + 60);
    assert!(issue.body.contains("end"));
}

#[test]
fn too_short_and_too_long_are_refused_in_plain_words() {
    assert!(compose(FeedbackKind::Bug, "bad", "").unwrap_err().to_string().contains("at least 10"));
    assert!(compose(FeedbackKind::Bug, &"x".repeat(2001), "").unwrap_err().to_string().contains("2000"));
}

#[test]
fn a_key_in_the_text_is_removed_before_it_leaves() {
    let issue = compose(FeedbackKind::Bug, "It fails with ghp_abcdefghijklmnopqrstuvwxyz0123456789 set and sk-abcdefghijklmnopqrstu too", "").unwrap();
    assert!(!issue.body.contains("ghp_") && !issue.body.contains("sk-abc"));
    assert!(issue.body.contains("[removed]"));
    // A short word that only begins like one is left alone.
    assert!(compose(FeedbackKind::Idea, "Support sk-learn style names in cards", "").unwrap().body.contains("sk-learn"));
}

#[test]
fn files_the_issue_on_the_factory_repo_with_its_text_and_returns_the_address() {
    let fakes = Fakes::new();
    let url = file(fakes.github.as_ref(), FeedbackKind::Bug, "The board freezes when I switch Factory.", "0.1.0").unwrap();
    let issue = fakes.github.repo(FEEDBACK_REPO).issue(1);
    assert_eq!(issue.title, "[Bug] The board freezes when I switch Factory.");
    assert!(issue.body.contains("freezes") && issue.body.contains("Filed from Factory 0.1.0."));
    assert_eq!(url, format!("https://github.com/{FEEDBACK_REPO}/issues/{}", issue.number));
}

#[test]
fn signed_out_files_nothing_and_says_so() {
    let fakes = Fakes::new();
    fakes.github.sign_out();
    let e = file(fakes.github.as_ref(), FeedbackKind::Idea, "Add a dark launch splash screen", "").unwrap_err().to_string();
    assert!(e.to_lowercase().contains("sign"), "{e}");
}
