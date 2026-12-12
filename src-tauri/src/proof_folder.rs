//! The real proof folder: plain files under the app data folder, per card and per run:
//! `<root>/card-<n>/run-<r>/<name>`. It lives outside every project repo; nothing here is ever
//! committed. Names are relative and may not climb out of the run's folder.

use std::path::{Path, PathBuf};

use factory_board_engine::ports::ProofFolder;
use factory_board_engine::{CardId, EngineError};

pub struct FsProofFolder {
    root: PathBuf,
}

fn err(msg: impl Into<String>) -> EngineError {
    EngineError::Proof(msg.into())
}

impl FsProofFolder {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    fn run_dir(&self, card: CardId, run: u32) -> PathBuf {
        self.root.join(format!("card-{card}")).join(format!("run-{run}"))
    }

    fn file(&self, card: CardId, run: u32, name: &str) -> Result<PathBuf, EngineError> {
        let bad = name.is_empty()
            || name.starts_with('/')
            || name.contains('\\')
            || name.split('/').any(|p| p.is_empty() || p == "." || p == "..");
        if bad {
            return Err(err(format!("\"{name}\" is not a name inside the run's folder. Fix: use a relative name such as checks/01-build.log.")));
        }
        Ok(self.run_dir(card, run).join(name))
    }
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let path = e.path();
        if path.is_dir() {
            walk(&path, base, out);
        } else if let Ok(rel) = path.strip_prefix(base) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

impl ProofFolder for FsProofFolder {
    fn write(&self, card: CardId, run: u32, name: &str, bytes: &[u8]) -> Result<(), EngineError> {
        let path = self.file(card, run, name)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| err(format!("could not create {}: {e}", dir.display())))?;
        }
        std::fs::write(&path, bytes).map_err(|e| err(format!("could not write {}: {e}", path.display())))
    }

    fn read(&self, card: CardId, run: u32, name: &str) -> Result<Option<Vec<u8>>, EngineError> {
        match std::fs::read(self.file(card, run, name)?) {
            Ok(b) => Ok(Some(b)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(err(format!("could not read {name}: {e}"))),
        }
    }

    fn list(&self, card: CardId, run: u32) -> Result<Vec<String>, EngineError> {
        let dir = self.run_dir(card, run);
        let mut out = vec![];
        walk(&dir, &dir, &mut out);
        out.sort();
        Ok(out)
    }

    fn remove(&self, card: CardId) -> Result<(), EngineError> {
        match std::fs::remove_dir_all(self.root.join(format!("card-{card}"))) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(err(format!("could not remove the proof for card {card}: {e}"))),
        }
    }

    fn local_path(&self, card: CardId, run: u32, name: &str) -> Option<String> {
        let path = self.file(card, run, name).ok()?;
        path.is_file().then(|| path.to_string_lossy().into_owned())
    }

    fn local_root(&self) -> Option<String> {
        Some(self.root.to_string_lossy().into_owned())
    }

    fn runs(&self, card: CardId) -> Result<Vec<u32>, EngineError> {
        let dir = self.root.join(format!("card-{card}"));
        let mut runs: Vec<u32> = std::fs::read_dir(dir)
            .map(|it| {
                it.flatten()
                    .filter_map(|e| e.file_name().to_str()?.strip_prefix("run-")?.parse().ok())
                    .collect()
            })
            .unwrap_or_default();
        runs.sort();
        Ok(runs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder() -> FsProofFolder {
        let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        FsProofFolder::new(std::env::temp_dir().join(format!("fb-proof-test-{}-{nanos}", std::process::id())))
    }

    #[test]
    fn proof_is_stored_per_card_and_run() {
        let f = folder();
        f.write(3, 1, "checks/01-build.log", b"one").unwrap();
        f.write(3, 2, "checks/01-build.log", b"two").unwrap();
        assert_eq!(f.read(3, 1, "checks/01-build.log").unwrap().unwrap(), b"one");
        assert_eq!(f.read(3, 2, "checks/01-build.log").unwrap().unwrap(), b"two");
        assert_eq!(f.runs(3).unwrap(), vec![1, 2]);
        assert_eq!(f.list(3, 1).unwrap(), vec!["checks/01-build.log"]);
        assert_eq!(f.read(4, 1, "checks/01-build.log").unwrap(), None);
    }

    #[test]
    fn a_stored_file_has_a_path_on_disk_under_the_root_and_a_missing_or_escaping_name_has_none() {
        let f = folder();
        f.write(3, 1, "ui/a.png", b"png").unwrap();
        let path = f.local_path(3, 1, "ui/a.png").unwrap();
        assert!(path.starts_with(&f.local_root().unwrap()) && path.ends_with("card-3/run-1/ui/a.png"), "{path}");
        assert_eq!(std::fs::read(&path).unwrap(), b"png");
        assert_eq!(f.local_path(3, 1, "ui/missing.png"), None);
        assert_eq!(f.local_path(3, 1, "../run-2/x"), None);
    }

    #[test]
    fn a_name_cannot_climb_out_of_the_run_folder() {
        let f = folder();
        assert!(f.write(3, 1, "../escape", b"x").is_err());
        assert!(f.write(3, 1, "/etc/x", b"x").is_err());
    }
}
