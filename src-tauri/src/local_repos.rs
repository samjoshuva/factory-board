//! Find clones of a GitHub repo already on this computer. Read-only and bounded: a fixed list
//! of roots, a depth limit, an entry cap and a time cap. It reads each repo's `.git/config` and
//! `.git/HEAD` as plain files, so no process is started, and it never follows symlinks.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LocalClone {
    pub path: String,
    /// The branch checked out, or `None` for a detached HEAD.
    pub branch: Option<String>,
}

/// Folders that are large and never hold the founder's projects.
const SKIP: &[&str] = &["node_modules", "target", "Library", "Applications", "Movies", "Music", "Pictures", "Public", "vendor", "dist", "build"];
const ROOTS: &[&str] = &["Desktop", "Documents", "Developer", "dev", "code", "src", "Projects"];
const MAX_DEPTH: usize = 3;
const MAX_ENTRIES: usize = 20_000;
const MAX_TIME: Duration = Duration::from_secs(6);

pub fn default_roots(home: &Path) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = ROOTS.iter().map(|r| home.join(r)).collect();
    // Where Clone puts repos, then the home folder itself (its subfolders, to the same depth).
    roots.insert(0, home.join("factory-board").join("repos"));
    roots.push(home.to_path_buf());
    roots
}

/// The `url` of `[remote "origin"]` in a git config file's text.
pub fn origin_url(config: &str) -> Option<String> {
    let mut in_origin = false;
    for line in config.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_origin = line.replace(' ', "") == "[remote\"origin\"]";
        } else if in_origin {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim() == "url" {
                    return Some(v.trim().to_string());
                }
            }
        }
    }
    None
}

/// The branch name in a `.git/HEAD` file's text.
pub fn head_branch(head: &str) -> Option<String> {
    head.trim().strip_prefix("ref: refs/heads/").map(String::from)
}

/// Clones in `roots` whose origin is `full_name` (`owner/name`, any letter case).
pub fn find_clones(full_name: &str, roots: &[PathBuf], slug_of: &dyn Fn(&str) -> Option<String>) -> Vec<LocalClone> {
    let want = full_name.to_lowercase();
    let start = Instant::now();
    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut found: Vec<LocalClone> = vec![];
    let mut entries = 0usize;
    for root in roots {
        let mut stack = vec![(root.clone(), 0usize)];
        while let Some((dir, depth)) = stack.pop() {
            if entries >= MAX_ENTRIES || start.elapsed() > MAX_TIME {
                return found;
            }
            if !seen.insert(dir.clone()) {
                continue;
            }
            let git = dir.join(".git");
            if git.is_dir() {
                if let Ok(cfg) = std::fs::read_to_string(git.join("config")) {
                    let matches = origin_url(&cfg).and_then(|u| slug_of(&u)).is_some_and(|s| s.to_lowercase() == want);
                    if matches {
                        let branch = std::fs::read_to_string(git.join("HEAD")).ok().and_then(|h| head_branch(&h));
                        found.push(LocalClone { path: dir.to_string_lossy().into_owned(), branch });
                    }
                }
                // A repo's own subfolders are not searched.
                continue;
            }
            if depth >= MAX_DEPTH {
                continue;
            }
            let Ok(read) = std::fs::read_dir(&dir) else { continue };
            let mut children: Vec<PathBuf> = vec![];
            for entry in read.flatten() {
                entries += 1;
                let name = entry.file_name();
                let name = name.to_string_lossy();
                // `file_type` does not follow symlinks, so a link (or a loop) is never entered.
                let Ok(kind) = entry.file_type() else { continue };
                if !kind.is_dir() || name.starts_with('.') || SKIP.contains(&&*name) {
                    continue;
                }
                children.push(entry.path());
            }
            // Pop order is last-in first-out: push in reverse so folders are visited alphabetically.
            children.sort();
            for child in children.into_iter().rev() {
                stack.push((child, depth + 1));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(url: &str) -> Option<String> {
        let rest = url.strip_prefix("https://github.com/")?.trim_end_matches(".git");
        Some(rest.to_string())
    }

    fn repo(at: &Path, url: &str, head: &str) {
        std::fs::create_dir_all(at.join(".git")).unwrap();
        std::fs::write(at.join(".git/config"), format!("[core]\n\tbare = false\n[remote \"origin\"]\n\turl = {url}\n\tfetch = +refs/heads/*:refs/remotes/origin/*\n")).unwrap();
        std::fs::write(at.join(".git/HEAD"), head).unwrap();
    }

    #[test]
    fn reads_origin_and_branch_from_plain_files() {
        let cfg = "[remote \"upstream\"]\n\turl = https://github.com/x/y.git\n[remote \"origin\"]\n\turl = git@github.com:a/b.git\n";
        assert_eq!(origin_url(cfg).as_deref(), Some("git@github.com:a/b.git"));
        assert_eq!(origin_url("[core]\n\tbare = false\n"), None);
        assert_eq!(head_branch("ref: refs/heads/feat/x\n").as_deref(), Some("feat/x"));
        assert_eq!(head_branch("49943f654a7649144078bbf2449c7e3cada1acd1\n"), None);
    }

    #[test]
    fn finds_matching_clones_within_depth_and_skips_the_rest() {
        let base = std::env::temp_dir().join(format!("fb-scan-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let root = base.join("dev");
        repo(&root.join("factory-board"), "https://github.com/Octo/Board.git", "ref: refs/heads/main\n");
        repo(&root.join("work/deep/board-copy"), "https://github.com/octo/board", "ref: refs/heads/feat\n");
        repo(&root.join("a/b/c/too-deep"), "https://github.com/octo/board", "ref: refs/heads/main\n");
        repo(&root.join("node_modules/pkg"), "https://github.com/octo/board", "ref: refs/heads/main\n");
        repo(&root.join(".hidden/board"), "https://github.com/octo/board", "ref: refs/heads/main\n");
        repo(&root.join("other"), "https://github.com/octo/other", "ref: refs/heads/main\n");
        // A repo nested inside a repo is not searched.
        repo(&root.join("factory-board/vendor-copy"), "https://github.com/octo/board", "ref: refs/heads/main\n");
        let found = find_clones("octo/board", &[root.clone(), root.clone()], &slug);
        let paths: Vec<_> = found.iter().map(|c| c.path.replace(&*root.to_string_lossy(), "").replace('\\', "/")).collect();
        assert_eq!(paths, vec!["/factory-board", "/work/deep/board-copy"]);
        assert_eq!(found[0].branch.as_deref(), Some("main"));
        assert_eq!(found[1].branch.as_deref(), Some("feat"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_a_symlink_loop() {
        let base = std::env::temp_dir().join(format!("fb-scan-loop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(base.join("a")).unwrap();
        std::os::unix::fs::symlink(&base, base.join("a/loop")).unwrap();
        repo(&base.join("a/real"), "https://github.com/octo/board", "ref: refs/heads/main\n");
        let found = find_clones("octo/board", std::slice::from_ref(&base), &slug);
        assert_eq!(found.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }
}
