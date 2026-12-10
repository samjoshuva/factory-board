//! The real Card folder adapter: plain folders beside the project, made on demand and never
//! deleted by the board. See `ports::card_folder` for where they live.
//!
//! Earlier versions of a Card's work are plain copies of the folder under
//! `<cards root>/.versions/<card folder name>/v<n>/`, with `v<n>.meta` (time, then label) beside
//! each. A version is never deleted or changed once made.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

use factory_board_engine::ports::CardFolders;
use factory_board_engine::{EngineError, FolderVersion};

pub struct FsCardFolders;

fn fail(what: &str, e: impl std::fmt::Display) -> EngineError {
    EngineError::Invalid(format!("{what}: {e}"))
}

/// Where the versions of `folder` live: beside the Card folders, under `.versions`.
fn store_of(folder: &str) -> PathBuf {
    let path = Path::new(folder.trim_end_matches('/'));
    let parent = path.parent().unwrap_or(Path::new("."));
    parent.join(".versions").join(path.file_name().unwrap_or_default())
}

/// Every file under `dir` as (relative path, bytes hash), sorted, with its folders.
fn digest(dir: &Path) -> Result<u64, EngineError> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Option<Vec<u8>>)>) -> Result<(), EngineError> {
        let mut entries: Vec<_> = fs::read_dir(dir).map_err(|e| fail("could not read the folder", e))?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let p = e.path();
            let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().into_owned();
            if p.is_dir() {
                out.push((rel, None));
                walk(base, &p, out)?;
            } else {
                out.push((rel, Some(fs::read(&p).map_err(|e| fail("could not read a file", e))?)));
            }
        }
        Ok(())
    }
    let mut items = vec![];
    walk(dir, dir, &mut items)?;
    let mut h = DefaultHasher::new();
    items.hash(&mut h);
    Ok(h.finish())
}

fn copy_tree(from: &Path, to: &Path) -> Result<(), EngineError> {
    fs::create_dir_all(to).map_err(|e| fail("could not make a folder", e))?;
    for e in fs::read_dir(from).map_err(|e| fail("could not read the folder", e))?.flatten() {
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if src.is_dir() {
            copy_tree(&src, &dst)?;
        } else {
            fs::copy(&src, &dst).map_err(|e| fail("could not copy a file", e))?;
        }
    }
    Ok(())
}

fn read_versions(store: &Path) -> Vec<(u32, FolderVersion)> {
    let mut out: Vec<(u32, FolderVersion)> = fs::read_dir(store)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let n: u32 = name.strip_prefix('v')?.strip_suffix(".meta")?.parse().ok()?;
            let text = fs::read_to_string(e.path()).ok()?;
            let (at, label) = text.split_once('\n').unwrap_or((&text, ""));
            Some((n, FolderVersion { id: format!("v{n}"), at: at.trim().parse().unwrap_or(0), label: label.trim().into() }))
        })
        .collect();
    out.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    out
}

impl CardFolders for FsCardFolders {
    fn is_git_repo(&self, project: &str) -> Result<bool, EngineError> {
        let path = Path::new(project);
        if !path.is_dir() {
            return Err(EngineError::Invalid(format!(
                "{project} is not a folder on this computer. Fix: choose a folder that exists."
            )));
        }
        // A `.git` folder, or a `.git` file (a worktree or submodule).
        Ok(path.join(".git").exists())
    }

    fn create(&self, folder: &str) -> Result<(), EngineError> {
        std::fs::create_dir_all(folder)
            .map_err(|e| EngineError::Invalid(format!("could not make the folder {folder}: {e}")))
    }

    fn list_files(&self, folder: &str) -> Result<Vec<String>, EngineError> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) -> std::io::Result<()> {
            for entry in std::fs::read_dir(dir)? {
                let entry = entry?;
                if entry.file_name() == ".git" {
                    continue;
                }
                let path = entry.path();
                // A link is not followed: the board copies the Card's own files only.
                let kind = entry.file_type()?;
                if kind.is_dir() {
                    walk(root, &path, out)?;
                } else if kind.is_file() {
                    let rel = path.strip_prefix(root).unwrap_or(&path);
                    out.push(rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/"));
                }
            }
            Ok(())
        }
        let root = Path::new(folder);
        let mut out = vec![];
        if root.is_dir() {
            walk(root, root, &mut out).map_err(|e| EngineError::Invalid(format!("could not read the folder {folder}: {e}")))?;
        }
        out.sort();
        Ok(out)
    }

    fn has_file(&self, folder: &str, file: &str) -> Result<bool, EngineError> {
        Ok(Path::new(folder).join(file).symlink_metadata().is_ok())
    }

    fn copy_file(&self, from: &str, to: &str, file: &str) -> Result<(), EngineError> {
        let target = Path::new(to).join(file);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| EngineError::Invalid(format!("could not make the folder {}: {e}", parent.display())))?;
        }
        std::fs::copy(Path::new(from).join(file), &target)
            .map_err(|e| EngineError::Invalid(format!("could not save {file} to {to}: {e}")))?;
        Ok(())
    }

    fn read_file(&self, folder: &str, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        // Only a path that stays inside the folder is read, links included.
        let Ok(root) = Path::new(folder).canonicalize() else { return Ok(None) };
        let Ok(file) = root.join(name).canonicalize() else { return Ok(None) };
        if !file.starts_with(&root) || !file.is_file() {
            return Ok(None);
        }
        Ok(std::fs::read(file).ok())
    }

    fn snapshot(&self, folder: &str, at: u64, label: &str) -> Result<Option<FolderVersion>, EngineError> {
        let src = Path::new(folder);
        if !src.is_dir() {
            return Ok(None);
        }
        let store = store_of(folder);
        let known = read_versions(&store);
        let same = match known.first() {
            Some((n, _)) => digest(&store.join(format!("v{n}")))? == digest(src)?,
            None => fs::read_dir(src).map_err(|e| fail("could not read the folder", e))?.next().is_none(),
        };
        if same {
            return Ok(None);
        }
        let n = known.first().map_or(1, |(n, _)| n + 1);
        copy_tree(src, &store.join(format!("v{n}")))?;
        fs::write(store.join(format!("v{n}.meta")), format!("{at}\n{label}\n")).map_err(|e| fail("could not note the version", e))?;
        Ok(Some(FolderVersion { id: format!("v{n}"), at, label: label.into() }))
    }

    fn versions(&self, folder: &str) -> Result<Vec<FolderVersion>, EngineError> {
        Ok(read_versions(&store_of(folder)).into_iter().map(|(_, v)| v).collect())
    }

    fn restore(&self, folder: &str, id: &str) -> Result<(), EngineError> {
        let from = store_of(folder).join(id);
        // The id is a name we made (`v<n>`); anything else never reaches the file system.
        if !id.starts_with('v') || id[1..].parse::<u32>().is_err() || !from.is_dir() {
            return Err(EngineError::Invalid(format!("there is no version {id}")));
        }
        let dest = Path::new(folder);
        for e in fs::read_dir(dest).map_err(|e| fail("could not read the folder", e))?.flatten() {
            let p = e.path();
            let r = if p.is_dir() { fs::remove_dir_all(&p) } else { fs::remove_file(&p) };
            r.map_err(|e| fail("could not clear the folder", e))?;
        }
        copy_tree(&from, dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plain_folder_is_not_a_git_repo_and_a_missing_one_is_an_error() {
        let dir = std::env::temp_dir().join(format!("fb-folders-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.to_str().unwrap();
        assert_eq!(FsCardFolders.is_git_repo(p), Ok(false));
        std::fs::create_dir(dir.join(".git")).unwrap();
        assert_eq!(FsCardFolders.is_git_repo(p), Ok(true));
        assert!(FsCardFolders.is_git_repo(&format!("{p}/missing")).is_err());
        let card = format!("{p}-cards/card-1");
        FsCardFolders.create(&card).unwrap();
        FsCardFolders.create(&card).unwrap();
        assert!(Path::new(&card).is_dir());
        std::fs::remove_dir_all(&dir).unwrap();
        std::fs::remove_dir_all(format!("{p}-cards")).unwrap();
    }

    #[test]
    fn versions_are_kept_on_change_and_restoring_loses_none() {
        let root = std::env::temp_dir().join(format!("fb-versions-{}", std::process::id()));
        let card = root.join("notes-cards/card-1");
        let f = card.to_str().unwrap();
        FsCardFolders.create(f).unwrap();
        assert_eq!(FsCardFolders.snapshot(f, 1, "empty").unwrap(), None);
        fs::write(card.join("post.md"), "one").unwrap();
        fs::create_dir(card.join("img")).unwrap();
        fs::write(card.join("img/a.txt"), "a").unwrap();
        assert_eq!(FsCardFolders.snapshot(f, 2, "first").unwrap().unwrap().id, "v1");
        assert_eq!(FsCardFolders.snapshot(f, 3, "same").unwrap(), None);
        fs::write(card.join("post.md"), "two").unwrap();
        assert_eq!(FsCardFolders.snapshot(f, 4, "second").unwrap().unwrap().id, "v2");

        fs::write(card.join("post.md"), "hand").unwrap();
        FsCardFolders.snapshot(f, 5, "before").unwrap();
        FsCardFolders.restore(f, "v1").unwrap();
        assert_eq!(fs::read_to_string(card.join("post.md")).unwrap(), "one");
        assert_eq!(fs::read_to_string(card.join("img/a.txt")).unwrap(), "a");
        let ids: Vec<_> = FsCardFolders.versions(f).unwrap().into_iter().map(|v| v.id).collect();
        assert_eq!(ids, vec!["v3", "v2", "v1"]);
        assert!(FsCardFolders.restore(f, "../v1").is_err());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn files_are_listed_relative_and_copied_with_their_folders() {
        let dir = std::env::temp_dir().join(format!("fb-save-{}", std::process::id()));
        let (from, to) = (dir.join("from"), dir.join("to"));
        std::fs::create_dir_all(from.join("img")).unwrap();
        std::fs::create_dir_all(from.join(".git")).unwrap();
        std::fs::write(from.join("post.md"), "hi").unwrap();
        std::fs::write(from.join("img/a.png"), "png").unwrap();
        std::fs::write(from.join(".git/HEAD"), "x").unwrap();
        let (f, t) = (from.to_str().unwrap(), to.to_str().unwrap());
        assert_eq!(FsCardFolders.list_files(f).unwrap(), ["img/a.png", "post.md"]);
        assert_eq!(FsCardFolders.list_files(t).unwrap(), Vec::<String>::new());
        FsCardFolders.copy_file(f, t, "img/a.png").unwrap();
        assert!(FsCardFolders.has_file(t, "img/a.png").unwrap());
        assert!(!FsCardFolders.has_file(t, "post.md").unwrap());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
