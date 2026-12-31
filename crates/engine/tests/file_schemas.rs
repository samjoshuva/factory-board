//! The JSON Schemas for `blueprint.toml`, `project.toml` and `.factory/factory.toml`: the checked-in
//! copies are the engine's own, every shipped file passes them, and `x-` keys are the only
//! unknown keys let through.

use factory_board_engine::schema::{factory_schema, project_schema, blueprint_schema};
use factory_board_engine::{config, parse_factory_file, blueprint};
use serde_json::Value;

const SCHEMAS: [(&str, fn() -> Value); 3] = [
    ("blueprint.schema.json", blueprint_schema),
    ("project.schema.json", project_schema),
    ("factory.schema.json", factory_schema),
];

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas")
}

fn render(schema: &Value) -> String {
    format!("{}\n", serde_json::to_string_pretty(schema).unwrap())
}

fn violations(schema: &Value, toml_text: &str) -> Vec<String> {
    let instance: Value = toml::from_str(toml_text).expect("test text is TOML");
    let validator = jsonschema::validator_for(schema).expect("the schema compiles");
    validator.iter_errors(&instance).map(|e| format!("{e} at {}", e.instance_path)).collect()
}

/// `UPDATE_SCHEMAS=1 cargo test --test file_schemas` rewrites the copies in `schemas/`.
#[test]
fn the_checked_in_schemas_are_the_engines_own() {
    for (name, make) in SCHEMAS {
        let path = dir().join(name);
        let want = render(&make());
        if std::env::var_os("UPDATE_SCHEMAS").is_some() {
            std::fs::create_dir_all(dir()).unwrap();
            std::fs::write(&path, &want).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default();
        assert!(have == want, "schemas/{name} is out of date. Fix: run `UPDATE_SCHEMAS=1 cargo test --test file_schemas`.");
    }
}

#[test]
fn every_shipped_template_and_this_repos_own_files_pass_their_schema() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let blueprint = blueprint_schema();
    for file in ["default_blueprint.toml", "software.toml"] {
        let text = std::fs::read_to_string(root.join("src").join(file)).unwrap();
        assert_eq!(violations(&blueprint, &text), Vec::<String>::new(), "{file}");
    }
    let own = std::fs::read_to_string(root.join("../../factory.toml")).unwrap();
    assert_eq!(violations(&project_schema(), &own), Vec::<String>::new(), "factory.toml");
}

#[test]
fn the_schema_allows_x_keys_and_nothing_else_unknown() {
    let schema = project_schema();
    let base = "[repo]\nbase_branch = \"main\"\n";
    assert_eq!(violations(&schema, &format!("x-note = 1\n{base}x-more = \"a\"")), Vec::<String>::new());
    assert!(!violations(&schema, &format!("{base}colour = \"red\"")).is_empty());
    assert!(!violations(&schema, &format!("{base}y-note = 1")).is_empty());
}

#[test]
fn the_engine_keeps_reading_a_file_with_x_keys_and_still_refuses_other_unknown_keys() {
    let project = "x-top = 1\n[repo]\nbase_branch = \"main\"\nx-inside = true\n";
    assert!(config::parse(project).is_ok());
    let refused = config::parse("[repo]\nbase_branch = \"main\"\ncolour = \"red\"\n").unwrap_err();
    assert!(refused[0].to_string().contains("Fix:"), "{refused:?}");

    let flow = "version = 2\nx-future = 1\n[blueprints.w]\nx-more = \"a\"\nsteps = [{ name = \"Build\", x-note = 2 }]\n";
    assert!(blueprint::parse(flow).is_ok(), "{:?}", blueprint::parse(flow).err());
    let refused = blueprint::parse(&flow.replace("x-future", "future")).unwrap_err();
    assert!(refused[0].contains("Fix:"), "{refused:?}");

    let factory = "name = \"F\"\nx-future = 1\n";
    assert!(parse_factory_file(factory).is_ok());
    assert!(parse_factory_file("name = \"F\"\nfuture = 1\n").unwrap_err().contains("Fix:"));
}

/// Performance proof was removed: a Codebase file and a saved plan from before still open.
#[test]
fn a_file_and_a_plan_that_name_performance_proof_still_open() {
    let file = "[repo]\nbase_branch = \"main\"\n\n[proof.performance]\nbuild = \"pnpm build\"\nrun = \"node m.mjs\"\nruns = 5\ncriteria = [1]\n";
    let parsed = factory_board_engine::config::parse(file).expect("the file opens");
    assert!(parsed.proof.performance.is_some());
    let kind: factory_board_engine::ProofKind = serde_json::from_str("\"performance\"").unwrap();
    assert_eq!(kind, factory_board_engine::ProofKind::None);
}
