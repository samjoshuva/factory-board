//! What a change did that could make its checks pass without the work being right: tests deleted,
//! tests switched off, and edits to the files that say what GitHub runs. Read from the patch, so
//! it rests on no agent's word. It flags; a person decides.

use crate::review::is_test_file;

/// Files that decide what GitHub runs.
pub(crate) fn decides_ci(path: &str) -> bool {
    path.starts_with(".github/")
}

#[derive(Default)]
struct File {
    from: String,
    to: String,
    deleted: bool,
    added: Vec<String>,
    removed: Vec<String>,
}

fn files_of(patch: &str) -> Vec<File> {
    let mut files: Vec<File> = vec![];
    let mut in_hunk = false;
    for line in patch.lines() {
        if let Some(header) = line.strip_prefix("diff --git ") {
            let (from, to) = header.split_once(" b/").unwrap_or((header, header));
            let from = from.trim_matches('"').trim_start_matches("a/").to_string();
            files.push(File { from, to: to.trim_matches('"').to_string(), ..Default::default() });
            in_hunk = false;
            continue;
        }
        let Some(file) = files.last_mut() else { continue };
        if line.starts_with("@@") {
            in_hunk = true;
        } else if !in_hunk {
            file.deleted |= line.starts_with("deleted file mode");
        } else if let Some(text) = line.strip_prefix('+') {
            file.added.push(text.trim().to_string());
        } else if let Some(text) = line.strip_prefix('-') {
            file.removed.push(text.trim().to_string());
        }
    }
    files
}

/// `needle` in `line` as a call of its own: `xit(` is not found in `exit(`.
fn calls(line: &str, needle: &str) -> bool {
    line.match_indices(needle)
        .any(|(at, _)| !line[..at].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '.'))
}

/// Whether this line switches a test off, or all the others (`only`).
fn skips(ext: &str, line: &str, in_test_file: bool) -> bool {
    // Rust keeps tests beside the code; the attribute means one thing anywhere.
    if ext == "rs" {
        return line.starts_with("#[ignore");
    }
    if !in_test_file {
        return false;
    }
    let any = |needles: &[&str]| needles.iter().any(|n| calls(line, n));
    match ext {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte" => any(&[
            "it.skip(", "test.skip(", "describe.skip(", "it.only(", "test.only(", "describe.only(", "it.skipIf(",
            "test.skipIf(", "it.todo(", "test.todo(", "test.fixme(", "test.describe.skip(", "test.describe.only(",
            "xit(", "xtest(", "xdescribe(", "fit(", "fdescribe(",
        ]),
        "py" => any(&["@pytest.mark.skip", "@pytest.mark.skipif", "@pytest.mark.xfail", "pytest.skip(", "@unittest.skip", "self.skipTest("]),
        "go" => any(&["t.Skip(", "t.Skipf(", "t.SkipNow("]),
        "java" | "kt" => any(&["@Disabled", "@Ignore"]),
        "rb" => ["skip ", "skip(", "xit ", "xdescribe ", "pending "].iter().any(|n| line.starts_with(n)),
        "cs" => line.starts_with("[Ignore") || line.contains("Skip = "),
        "swift" => line.contains("XCTSkip"),
        "php" => line.contains("markTestSkipped"),
        _ => false,
    }
}

/// Whether this line declares a test, switched off or not.
fn declares(ext: &str, line: &str, in_test_file: bool) -> bool {
    if ext == "rs" {
        return line.starts_with("#[test") || line.starts_with("#[tokio::test");
    }
    if !in_test_file {
        return false;
    }
    match ext {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" | "vue" | "svelte" => {
            ["it(", "test(", "it.each(", "test.each("].iter().any(|n| calls(line, n)) || skips(ext, line, true)
        }
        "py" => line.starts_with("def test_") || line.starts_with("async def test_"),
        "go" => line.starts_with("func Test"),
        "java" | "kt" => line.starts_with("@Test") || line.starts_with("@ParameterizedTest"),
        "rb" => ["it ", "test ", "xit "].iter().any(|n| line.starts_with(n)),
        "swift" => line.starts_with("func test"),
        _ => false,
    }
}

/// Plain words on each way the change in `patch` weakens what checks it. Empty when it does not.
pub(crate) fn weakened(patch: &str, test_paths: &[String]) -> Vec<String> {
    let (mut deleted, mut switched_off, mut ci) = (vec![], vec![], vec![]);
    let (mut gained, mut lost, mut thinner) = (0usize, 0usize, vec![]);
    for file in files_of(patch) {
        if decides_ci(&file.from) || decides_ci(&file.to) {
            ci.push(file.to.clone());
        }
        let was_test = is_test_file(&file.from, test_paths);
        // Renamed out of the tests, it no longer runs.
        if was_test && (file.deleted || !is_test_file(&file.to, test_paths)) {
            deleted.push(file.from.clone());
            continue;
        }
        let ext = file.to.rsplit('.').next().unwrap_or_default();
        let test = is_test_file(&file.to, test_paths);
        // Net of what was taken out, so a line only moved or indented is not new.
        let count = |lines: &[String], f: fn(&str, &str, bool) -> bool| lines.iter().filter(|l| f(ext, l, test)).count();
        if count(&file.added, skips) > count(&file.removed, skips) {
            switched_off.push(file.to.clone());
        }
        let (new, old) = (count(&file.added, declares), count(&file.removed, declares));
        gained += new;
        lost += old;
        if old > new {
            thinner.push(file.to.clone());
        }
    }
    let mut found = vec![];
    if !deleted.is_empty() {
        found.push(format!("Test files were deleted: {}.", deleted.join(", ")));
    }
    // Counted over the whole change, so a test moved to another file is not lost.
    if lost > gained {
        let n = lost - gained;
        let noun = if n == 1 { "test" } else { "tests" };
        found.push(format!("The change removes {n} more {noun} than it adds ({}).", thinner.join(", ")));
    }
    if !switched_off.is_empty() {
        found.push(format!("Tests were switched off, or all but some, in {}.", switched_off.join(", ")));
    }
    if !ci.is_empty() {
        found.push(format!("The files that say what GitHub runs changed: {}.", ci.join(", ")));
    }
    found
}
