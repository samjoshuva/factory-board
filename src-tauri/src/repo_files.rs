//! Real repo file access for the connect wizard: plain files under the repo's folder.

use std::fs;
use std::path::PathBuf;

use factory_board_engine::ports::RepoFiles;
use factory_board_engine::EngineError;

pub struct FsRepoFiles;

fn resolve(repo: &str, path: &str) -> Result<PathBuf, EngineError> {
    if path.starts_with('/') || path.split('/').any(|p| p == "..") {
        return Err(EngineError::Invalid(format!("{path} is outside the repo")));
    }
    Ok(PathBuf::from(repo).join(path))
}

fn io(e: std::io::Error) -> EngineError {
    if cfg!(target_os = "macos") && e.kind() == std::io::ErrorKind::PermissionDenied {
        return EngineError::Invalid(
            "macOS is not letting Factory into the project folder. Fix: open System Settings, Privacy & Security, Files & Folders, \
turn on the folder for Factory, then reopen Factory."
                .into(),
        );
    }
    EngineError::Invalid(format!("could not read or write the repo folder: {e}. Check the path and try again."))
}

impl RepoFiles for FsRepoFiles {
    fn exists(&self, repo: &str, path: &str) -> Result<bool, EngineError> {
        Ok(resolve(repo, path)?.exists())
    }

    fn read(&self, repo: &str, path: &str) -> Result<Option<String>, EngineError> {
        match fs::read_to_string(resolve(repo, path)?) {
            Ok(t) => Ok(Some(t)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    fn list(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        match fs::read_dir(resolve(repo, dir)?) {
            Ok(rd) => Ok(rd
                .filter_map(|e| e.ok())
                .filter(|e| e.path().is_file())
                .filter_map(|e| e.file_name().into_string().ok())
                .collect()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(io(e)),
        }
    }

    fn write(&self, repo: &str, path: &str, text: &str) -> Result<(), EngineError> {
        let target = resolve(repo, path)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        fs::write(target, text).map_err(io)
    }

    fn list_dirs(&self, repo: &str, dir: &str) -> Result<Vec<String>, EngineError> {
        match fs::read_dir(resolve(repo, dir)?) {
            Ok(rd) => {
                let mut out: Vec<String> = rd
                    .filter_map(|e| e.ok())
                    .filter(|e| e.path().is_dir())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .collect();
                out.sort();
                Ok(out)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
            Err(e) => Err(io(e)),
        }
    }

    fn remove_dir(&self, repo: &str, path: &str) -> Result<(), EngineError> {
        match fs::remove_dir_all(resolve(repo, path)?) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io(e)),
        }
    }
}
