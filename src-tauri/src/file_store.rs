//! The JSON file store, and the local issue numbers used before a repo is connected.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use factory_board_engine::ports::{FactoryStore, Store};
use factory_board_engine::{BoardState, CardId, EngineError, FactoryIndex};

/// Board state as one JSON file, written atomically (temp file then rename).
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: PathBuf) -> Self {
        Self { path }
    }
}

impl Store for FileStore {
    fn load(&self) -> Result<BoardState, EngineError> {
        match fs::read_to_string(&self.path) {
            Ok(text) => serde_json::from_str(&text)
                .map_err(|e| EngineError::Store(format!("{} is not readable: {e}", self.path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BoardState::default()),
            Err(e) => Err(EngineError::Store(e.to_string())),
        }
    }

    fn save(&self, state: &BoardState) -> Result<(), EngineError> {
        let err = |e: &dyn std::fmt::Display| EngineError::Store(e.to_string());
        if let Some(dir) = self.path.parent() {
            fs::create_dir_all(dir).map_err(|e| err(&e))?;
        }
        let tmp = self.path.with_extension("json.tmp");
        let text = serde_json::to_string_pretty(state).map_err(|e| err(&e))?;
        fs::write(&tmp, text).map_err(|e| err(&e))?;
        fs::rename(&tmp, &self.path).map_err(|e| err(&e))
    }
}

/// Factories on disk: `factories.json` (which exist, which is open) and one board per Factory
/// in `factories/<id>/board.json`. The `board.json` from before Factories is read once and left.
pub struct FileFactoryStore {
    dir: PathBuf,
}

impl FileFactoryStore {
    pub fn new(dir: PathBuf) -> Self {
        Self { dir }
    }
}

impl FactoryStore for FileFactoryStore {
    fn load_index(&self) -> Result<Option<FactoryIndex>, EngineError> {
        let path = self.dir.join("factories.json");
        match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .map_err(|e| EngineError::Store(format!("{} is not readable: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(EngineError::Store(e.to_string())),
        }
    }

    fn save_index(&self, index: &FactoryIndex) -> Result<(), EngineError> {
        let err = |e: &dyn std::fmt::Display| EngineError::Store(e.to_string());
        fs::create_dir_all(&self.dir).map_err(|e| err(&e))?;
        let path = self.dir.join("factories.json");
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, serde_json::to_string_pretty(index).map_err(|e| err(&e))?).map_err(|e| err(&e))?;
        fs::rename(&tmp, &path).map_err(|e| err(&e))
    }

    fn board(&self, id: &str) -> Arc<dyn Store> {
        Arc::new(FileStore::new(self.dir.join("factories").join(id).join("board.json")))
    }

    /// The first Factory keeps its proof where it always was (`proof/`, shared); every later one
    /// has a folder of its own, because Card numbers start again in each Factory.
    fn proof(&self, id: &str) -> Option<Arc<dyn factory_board_engine::ports::ProofFolder>> {
        (id != factory_board_engine::FIRST_FACTORY_ID).then(|| {
            Arc::new(crate::proof_folder::FsProofFolder::new(self.dir.join("factories").join(id).join("proof"))) as Arc<dyn factory_board_engine::ports::ProofFolder>
        })
    }

    /// The Factory's folder holds its board and its own proof. The first Factory's proof is
    /// shared (`proof/`) and stays, as does the board from before Factories.
    fn remove(&self, id: &str) -> Result<(), EngineError> {
        if id.is_empty() || id.contains(['/', '\\']) || id == ".." || id == "." {
            return Err(EngineError::Store("that is not a Factory id.".into()));
        }
        match fs::remove_dir_all(self.dir.join("factories").join(id)) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(EngineError::Store(e.to_string())),
        }
    }

    fn load_legacy(&self) -> Result<Option<BoardState>, EngineError> {
        let path = self.dir.join("board.json");
        if !path.exists() {
            return Ok(None);
        }
        FileStore::new(path).load().map(Some)
    }
}

/// Issue numbers for cards captured before a repo is connected, from a counter file so ids
/// stay unique across restarts.
pub struct LocalIssues {
    counter: PathBuf,
    lock: Mutex<()>,
}

impl LocalIssues {
    pub fn new(counter: PathBuf) -> Self {
        Self { counter, lock: Mutex::new(()) }
    }

    pub fn create_issue(&self, _title: &str) -> Result<CardId, EngineError> {
        let _guard = self.lock.lock().unwrap();
        let err = |e: &dyn std::fmt::Display| EngineError::GitHub(e.to_string());
        let last: CardId = fs::read_to_string(&self.counter)
            .ok()
            .and_then(|t| t.trim().parse().ok())
            .unwrap_or(0);
        let next = last + 1;
        if let Some(dir) = self.counter.parent() {
            fs::create_dir_all(dir).map_err(|e| err(&e))?;
        }
        fs::write(&self.counter, next.to_string()).map_err(|e| err(&e))?;
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use factory_board_engine::fakes::Fakes;
    use factory_board_engine::{Command, Engine, Factories};

    use super::*;

    #[test]
    fn a_board_file_from_before_factories_becomes_one_factory_and_stays_on_disk() {
        let dir = std::env::temp_dir().join(format!("fb-factories-{}-a", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let mut ports = Fakes::new().ports(7);
        ports.store = Arc::new(FileStore::new(dir.join("board.json")));
        let mut old = Engine::new(ports.clone()).unwrap();
        old.dispatch(Command::CaptureIdea { title: "kept".into() }).unwrap();
        drop(old);

        let store = Arc::new(FileFactoryStore::new(dir.clone()));
        let f = Factories::new(ports.clone(), store.clone()).unwrap();
        assert_eq!(f.list().len(), 1);
        assert_eq!(f.engine().state().cards[0].title, "kept");
        drop(f);
        assert!(dir.join("board.json").exists());
        assert!(dir.join("factories").join(factory_board_engine::FIRST_FACTORY_ID).join("board.json").exists());
        let again = Factories::new(ports, store).unwrap();
        assert_eq!(again.engine().state().cards.len(), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn cards_captured_through_the_file_store_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("fb-store-{}-b", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let ports = || {
            let mut p = Fakes::new().ports(7);
            p.store = Arc::new(FileStore::new(dir.join("board.json")));
            p.github = Arc::new(crate::gh_cli::GhCli::new(LocalIssues::new(dir.join("issue-counter")), Fakes::new().tokens));
            p
        };

        let mut first = Engine::new(ports()).unwrap();
        first.dispatch(Command::CaptureIdea { title: "one".into() }).unwrap();
        drop(first);
        let mut second = Engine::new(ports()).unwrap();
        second.dispatch(Command::CaptureIdea { title: "two".into() }).unwrap();

        let ids: Vec<_> = second.state().cards.iter().map(|c| (c.id, c.title.clone())).collect();
        // No repo is connected, so the counter's numbers go in the local id space.
        let base = factory_board_engine::LOCAL_ID_BASE;
        assert_eq!(ids, vec![(base + 1, "one".to_string()), (base + 2, "two".to_string())]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn removing_a_factory_deletes_its_folder_only_and_refuses_a_path() {
        let dir = std::env::temp_dir().join(format!("fb-store-{}-rm", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let store = FileFactoryStore::new(dir.clone());
        for id in ["factory-1", "factory-2"] {
            fs::create_dir_all(dir.join("factories").join(id).join("proof")).unwrap();
            fs::write(dir.join("factories").join(id).join("board.json"), "{}").unwrap();
        }
        fs::create_dir_all(dir.join("proof")).unwrap();
        store.remove("factory-2").unwrap();
        store.remove("factory-2").unwrap();
        assert!(!dir.join("factories").join("factory-2").exists());
        assert!(dir.join("factories").join("factory-1").join("board.json").exists());
        assert!(dir.join("proof").exists());
        assert!(store.remove("../factories").is_err());
        assert!(store.remove("").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
