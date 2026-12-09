//! Real adapters for the shell: a JSON file store, and a stand-in for GitHub that numbers
//! issues locally until the real GitHub adapter lands.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use factory_board_engine::ports::Store;
use factory_board_engine::{BoardState, CardId, EngineError};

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

/// Stand-in until the real GitHub adapter exists: issue numbers from a counter file, so ids
/// stay unique across restarts.
pub struct LocalIssues {
    counter: PathBuf,
    lock: Mutex<()>,
}

impl LocalIssues {
    pub fn new(counter: PathBuf) -> Self {
        Self { counter, lock: Mutex::new(()) }
    }
}

impl LocalIssues {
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
    use factory_board_engine::{Command, Engine};

    use super::*;

    #[test]
    fn cards_captured_through_the_file_store_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("fb-store-{}", std::process::id()));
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
}
