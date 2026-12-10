//! The real Card folder adapter: plain folders beside the project, made on demand and never
//! deleted by the board. See `ports::card_folder` for where they live.

use std::path::Path;

use factory_board_engine::ports::CardFolders;
use factory_board_engine::EngineError;

pub struct FsCardFolders;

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
