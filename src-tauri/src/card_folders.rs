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
}
