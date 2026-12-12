//! The skills installed on this machine, read from the places Claude Code installs to: the user
//! folder `~/.claude/skills`, the folder other agents' installers share (`~/.agents/skills`) and
//! each plugin's own `skills` (newest version of each plugin only). Read only.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use factory_board_engine::ports::{InstalledEntry, InstalledSkills};
use factory_board_engine::EngineError;

pub struct FsInstalledSkills {
    home: Option<PathBuf>,
}

impl FsInstalledSkills {
    pub fn new() -> Self {
        Self { home: std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from) }
    }
}

const MAX_FILES: usize = 500;
const MAX_BYTES: u64 = 1_000_000;

fn dirs_of(path: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(path).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    out.sort();
    out
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Folders holding a SKILL.md, directly under `root` or (for plugins) a few levels down.
fn skill_dirs(root: &Path, depth: u8) -> Vec<PathBuf> {
    let mut out = vec![];
    for d in dirs_of(root) {
        if d.join("SKILL.md").is_file() {
            out.push(d);
        } else if depth > 0 {
            out.extend(skill_dirs(&d, depth - 1));
        }
    }
    out
}

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let n = name_of(&p);
        if n == ".git" || n == "node_modules" || n == ".DS_Store" || out.len() >= MAX_FILES {
            continue;
        }
        if p.is_dir() {
            walk(root, &p, out);
        } else if let Ok(rel) = p.strip_prefix(root) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

impl InstalledSkills for FsInstalledSkills {
    fn list(&self) -> Result<Vec<InstalledEntry>, EngineError> {
        let Some(home) = &self.home else { return Ok(vec![]) };
        let mut out = vec![];
        let mut seen: BTreeSet<PathBuf> = BTreeSet::new();
        let mut add = |dir: PathBuf, source: String, invoked_as: String| {
            let real = fs::canonicalize(&dir).unwrap_or_else(|_| dir.clone());
            if seen.insert(real) {
                out.push(InstalledEntry { id: dir.to_string_lossy().into_owned(), source, name: name_of(&dir), invoked_as });
            }
        };
        for (rel, label) in [(".claude/skills", "~/.claude/skills"), (".agents/skills", "~/.agents/skills")] {
            for d in skill_dirs(&home.join(rel), 0) {
                let n = name_of(&d);
                add(d, label.to_string(), n);
            }
        }
        let cache = home.join(".claude/plugins/cache");
        for market in dirs_of(&cache) {
            for plugin in dirs_of(&market) {
                // Folder names sort as text; the last is the newest in practice, and an older
                // copy of the same plugin is not offered twice.
                let Some(version) = dirs_of(&plugin).pop() else { continue };
                let pname = name_of(&plugin);
                for d in skill_dirs(&version.join("skills"), 3) {
                    let n = name_of(&d);
                    add(d, format!("plugin {pname}"), format!("{pname}:{n}"));
                }
            }
        }
        Ok(out)
    }

    fn files(&self, id: &str) -> Result<Vec<String>, EngineError> {
        let root = PathBuf::from(id);
        let mut out = vec![];
        walk(&root, &root, &mut out);
        out.sort();
        Ok(out)
    }

    fn read(&self, id: &str, path: &str) -> Result<Option<String>, EngineError> {
        if path.starts_with('/') || path.split('/').any(|p| p == "..") {
            return Ok(None);
        }
        let file = Path::new(id).join(path);
        match fs::metadata(&file) {
            Ok(m) if m.is_file() && m.len() <= MAX_BYTES => Ok(fs::read_to_string(file).ok()),
            _ => Ok(None),
        }
    }
}
