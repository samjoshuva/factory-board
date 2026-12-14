//! Tasks of a dpaperwork Project, read and written over its MCP endpoint. Not built yet: every
//! call says so.

use std::sync::Arc;

use factory_board_engine::ports::{Source, SourceConnector, SourceItem, SourceList, SourceWrite};
use factory_board_engine::{Capabilities, EngineError, SourceInfo, TASKS_SOURCE};

pub struct Dpaperwork;

impl SourceConnector for Dpaperwork {
    fn open(&self, _address: &str, _token: &str, _project_id: &str) -> Arc<dyn Source> {
        Arc::new(Unbuilt)
    }
}

struct Unbuilt;

fn unbuilt<T>() -> Result<T, EngineError> {
    Err(EngineError::Source("Connecting to dpaperwork is not available in this build.".into()))
}

impl Source for Unbuilt {
    fn info(&self) -> SourceInfo {
        SourceInfo { kind: TASKS_SOURCE, name: "dpaperwork", noun: "Task", capabilities: Capabilities::default() }
    }
    fn list(&self, _cursor: Option<&str>) -> Result<SourceList, EngineError> {
        unbuilt()
    }
    fn create(&self, _title: &str) -> Result<SourceItem, EngineError> {
        unbuilt()
    }
    fn send(&self, _write: &SourceWrite) -> Result<(), EngineError> {
        unbuilt()
    }
}
