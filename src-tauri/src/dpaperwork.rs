//! Tasks of a dpaperwork Project, read and written over its MCP endpoint with the person's own
//! token. The token is sent only to the address it was opened with: redirects are not followed.
//! Every request has a timeout, and no error text ever carries the token.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use factory_board_engine::ports::{
    Created, NewItem, Sent, Source, SourceAccount, SourceConnector, SourceItem, SourceList, SourceWrite,
};
use factory_board_engine::{Capabilities, EngineError, IssueState, SourceInfo, WorkStatus, TASKS_SOURCE};
use serde_json::{json, Value};

/// How the board names itself on a Task's Timeline.
const TOOL: &str = "Factory";
/// How long a listing of Projects stands for the connect that follows it.
const ACCOUNT_FRESH: Duration = Duration::from_secs(120);
/// Pages of 200 Tasks; a Project past this is refused rather than half read.
const PAGES: usize = 50;

fn err(msg: impl Into<String>) -> EngineError {
    EngineError::Source(msg.into())
}

/// One endpoint and the token that goes to it.
#[derive(Clone)]
struct Endpoint {
    agent: ureq::Agent,
    address: String,
    token: String,
}

impl Endpoint {
    fn call(&self, tool: &str, arguments: Value) -> Result<Value, EngineError> {
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": tool, "arguments": arguments}});
        let response = self
            .agent
            .post(&self.address)
            .set("authorization", &format!("Bearer {}", self.token))
            .set("accept", "application/json, text/event-stream")
            .send_json(request)
            .map_err(failed)?;
        if (300..400).contains(&response.status()) {
            return Err(err("That address sends requests elsewhere, so the token was not sent on. Fix: copy the address from dpaperwork's Settings, MCP page."));
        }
        let text = response.into_string().map_err(|_| err("dpaperwork's reply could not be read. Try again."))?;
        reply(&text)
    }
}

/// A failed request in plain words. Never the request, which holds the token.
fn failed(e: ureq::Error) -> EngineError {
    match e {
        ureq::Error::Status(401 | 403, _) => err(
            "dpaperwork did not accept the token: it may be wrong, expired or revoked. Fix: make a new one in dpaperwork's Settings, MCP page, and connect again.",
        ),
        ureq::Error::Status(404, _) => err("Nothing answers at that address. Fix: copy it from dpaperwork's Settings, MCP page."),
        ureq::Error::Status(429, _) => err("dpaperwork is rate limiting the board. Wait a few minutes, then retry."),
        ureq::Error::Status(code, _) => err(format!("dpaperwork answered with an error (HTTP {code}). Try again in a moment.")),
        ureq::Error::Transport(_) => err("Could not reach dpaperwork. Check your connection, then retry."),
    }
}

/// The tool's own answer, out of a JSON or event-stream reply.
fn reply(text: &str) -> Result<Value, EngineError> {
    let body = text.trim_start();
    let body = if body.starts_with('{') {
        body
    } else {
        body.lines().find_map(|l| l.strip_prefix("data: ")).ok_or_else(|| err("dpaperwork's reply could not be read."))?
    };
    let message: Value = serde_json::from_str(body).map_err(|_| err("dpaperwork's reply could not be read."))?;
    let missing = || err("This dpaperwork does not yet offer what Factory needs. Fix: update dpaperwork, then retry.");
    if message.get("error").is_some() {
        return Err(missing());
    }
    let result = &message["result"];
    let said = result["content"][0]["text"].as_str().ok_or_else(missing)?;
    if result["isError"].as_bool().unwrap_or(false) {
        let said: String = said.chars().take(300).collect();
        return Err(if said.contains("not found") && said.contains("Tool") { missing() } else { err(format!("dpaperwork: {said}")) });
    }
    serde_json::from_str(said).map_err(|_| err("dpaperwork's reply could not be read."))
}

fn text_of(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_string()
}

/// One Task as the board reads it. `present` are the Task ids of this Project.
fn item(t: &Value, present: &BTreeMap<String, Value>) -> SourceItem {
    let key = text_of(&t["id"]);
    let number = t["number"].as_str().map(str::to_string);
    let status = t["status"].as_str().and_then(WorkStatus::parse);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    SourceItem {
        label: number.unwrap_or_else(|| format!("T-{}", key.chars().take(6).collect::<String>())),
        url: t["link"].as_str().map(str::to_string),
        title: text_of(&t["title"]),
        body: text_of(&t["text"]),
        labels: list(&t["labels"]).iter().map(text_of).collect(),
        state: if status == Some(WorkStatus::Done) { IssueState::Closed } else { IssueState::Open },
        parent: t["parentId"].as_str().map(str::to_string),
        // A finished blocker outside this Project blocks nothing and would never be seen to finish.
        blocked_by: list(&t["blockers"])
            .iter()
            .filter(|b| !b["done"].as_bool().unwrap_or(false) || present.contains_key(b["id"].as_str().unwrap_or_default()))
            .map(|b| text_of(&b["id"]))
            .collect(),
        mine: t["mine"].as_bool().unwrap_or(false),
        automated: t["assignee"].as_str() == Some("automation"),
        others: t["assignee"].as_str() == Some("person") && !t["mine"].as_bool().unwrap_or(false),
        priority: match t["priority"].as_str() {
            Some("urgent") => 3,
            Some("high") => 2,
            Some("normal") => 1,
            _ => 0,
        },
        order: (t["order"].as_f64().unwrap_or(0.0) * 1000.0) as i64,
        status,
        checklist: list(&t["checklist"]).iter().map(|c| text_of(&c["text"])).filter(|c| !c.trim().is_empty()).collect(),
        key,
        ..Default::default()
    }
}

/// The Tasks already read, by id, kept so a pull only fetches what changed.
type Held = Arc<Mutex<BTreeMap<String, Value>>>;

struct Project {
    endpoint: Endpoint,
    id: String,
    held: Held,
}

impl Project {
    fn read(&self) -> Result<SourceList, EngineError> {
        let mut held = self.held.lock().unwrap().clone();
        let mut after: Option<String> = None;
        for page in 0.. {
            if page == PAGES {
                return Err(err("This dpaperwork Project has too many Tasks to read."));
            }
            let known: BTreeMap<&String, &Value> = held.iter().map(|(id, t)| (id, &t["version"])).collect();
            let mut args = json!({"projectId": self.id, "known": known, "limit": 200});
            if let Some(after) = &after {
                args["after"] = json!(after);
            }
            let out = self.endpoint.call("readProjectTasks", args)?;
            for id in out["gone"].as_array().into_iter().flatten() {
                held.remove(id.as_str().unwrap_or_default());
            }
            for t in out["tasks"].as_array().ok_or_else(|| err("dpaperwork's reply could not be read."))? {
                held.insert(text_of(&t["id"]), t.clone());
            }
            after = out["next"].as_str().map(str::to_string);
            if after.is_none() {
                break;
            }
        }
        *self.held.lock().unwrap() = held.clone();
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        held.iter().for_each(|(id, t)| (id, t["version"].as_str()).hash(&mut hash));
        let items = held.values().map(|t| item(t, &held)).collect();
        Ok(SourceList::Modified { cursor: Some(format!("{:x}", hash.finish())), items, pulls: vec![] })
    }

    fn set_status(&self, key: &str, status: WorkStatus, expected: Option<WorkStatus>) -> Result<Sent, EngineError> {
        let mut args = json!({"taskId": key, "status": status.key(), "tool": TOOL});
        if let Some(expected) = expected {
            args["expected"] = json!(expected.key());
        }
        let out = self.endpoint.call("setTaskStatus", args)?;
        match (out["applied"].as_bool(), out["status"].as_str().and_then(WorkStatus::parse)) {
            (Some(false), Some(theirs)) => Ok(Sent::Kept(theirs)),
            _ => Ok(Sent::Done),
        }
    }
}

impl Source for Project {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            kind: TASKS_SOURCE,
            name: "dpaperwork",
            noun: "Task",
            capabilities: Capabilities {
                parents: true,
                blockers: true,
                labels: false,
                statuses: true,
                results: true,
                text: true,
                create: true,
                links: false,
                nested: false,
            },
        }
    }

    fn list(&self, cursor: Option<&str>) -> Result<SourceList, EngineError> {
        let list = self.read()?;
        match &list {
            SourceList::Modified { cursor: now, .. } if cursor.is_some() && now.as_deref() == cursor => Ok(SourceList::Unchanged),
            _ => Ok(list),
        }
    }

    fn create(&self, new: &NewItem) -> Result<Created, EngineError> {
        let mut args = json!({
            "projectId": self.id, "title": new.title, "key": new.once, "tool": TOOL,
            "evenIfSameName": new.even_if_same_name,
        });
        if !new.text.is_empty() {
            args["text"] = json!(new.text);
        }
        if let Some(label) = &new.label {
            args["labels"] = json!([label]);
        }
        if let Some(parent) = &new.parent {
            args["parentId"] = json!(parent);
        }
        let out = self.endpoint.call("createTask", args)?;
        let present = self.held.lock().unwrap().clone();
        match (out.get("task"), out.get("duplicate")) {
            (Some(task), _) => Ok(Created::Made(item(task, &present))),
            (None, Some(same)) => Ok(Created::SameName(item(same, &present))),
            _ => Err(err("dpaperwork's reply could not be read.")),
        }
    }

    fn send(&self, write: &SourceWrite) -> Result<Sent, EngineError> {
        match write {
            SourceWrite::SetStatus { key, status, expected } => self.set_status(key, *status, *expected),
            SourceWrite::Close { key } => self.set_status(key, WorkStatus::Done, None),
            SourceWrite::Reopen { key } => self.set_status(key, WorkStatus::Todo, None),
            SourceWrite::SetText { key, text } => {
                self.endpoint.call("setTaskText", json!({"taskId": key, "text": text, "tool": TOOL}))?;
                Ok(Sent::Done)
            }
            SourceWrite::PostResult { key, text, link, once } => {
                let mut args = json!({"taskId": key, "text": text, "key": once, "tool": TOOL});
                if let Some(link) = link {
                    args["link"] = json!(link);
                }
                self.endpoint.call("postTaskResult", args)?;
                Ok(Sent::Done)
            }
            // A subtask gets its parent when it is made; labels and blockers are set in dpaperwork.
            SourceWrite::AddChild { .. }
            | SourceWrite::AddBlocker { .. }
            | SourceWrite::AddLabel { .. }
            | SourceWrite::RemoveLabel { .. } => Ok(Sent::Done),
        }
    }
}

#[derive(Default)]
pub struct Dpaperwork {
    held: Mutex<BTreeMap<(String, String), Held>>,
    /// The last listing, so connecting right after it does not wait for the network again.
    listed: Mutex<Option<(String, String, Instant, SourceAccount)>>,
}

impl Dpaperwork {
    fn endpoint(address: &str, token: &str) -> Endpoint {
        let agent = ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(15))
            .redirects(0)
            .user_agent("factory-board")
            .build();
        Endpoint { agent, address: address.to_string(), token: token.to_string() }
    }
}

impl SourceConnector for Dpaperwork {
    fn account(&self, address: &str, token: &str) -> Result<SourceAccount, EngineError> {
        if let Some((a, t, at, account)) = &*self.listed.lock().unwrap() {
            if a == address && t == token && at.elapsed() < ACCOUNT_FRESH {
                return Ok(account.clone());
            }
        }
        let out = Self::endpoint(address, token).call("listProjects", json!({}))?;
        let account: SourceAccount = serde_json::from_value(out).map_err(|_| err("dpaperwork's reply could not be read."))?;
        *self.listed.lock().unwrap() = Some((address.into(), token.into(), Instant::now(), account.clone()));
        Ok(account)
    }

    fn open(&self, address: &str, token: &str, project_id: &str) -> Arc<dyn Source> {
        let held = self.held.lock().unwrap().entry((address.into(), project_id.into())).or_default().clone();
        Arc::new(Project { endpoint: Self::endpoint(address, token), id: project_id.into(), held })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_json_or_event_stream_reply() {
        let message = r#"{"jsonrpc":"2.0","id":1,"result":{"content":[{"type":"text","text":"{\"posted\":true}"}]}}"#;
        assert_eq!(reply(message).unwrap()["posted"], true);
        assert_eq!(reply(&format!("event: message\ndata: {message}\n\n")).unwrap()["posted"], true);
    }

    #[test]
    fn a_tools_refusal_is_said_and_a_missing_tool_asks_for_an_update() {
        let refused = r#"{"result":{"isError":true,"content":[{"type":"text","text":"Project not found"}]}}"#;
        assert_eq!(reply(refused).unwrap_err().to_string(), "dpaperwork: Project not found");
        let unknown = r#"{"error":{"code":-32602,"message":"unknown tool"}}"#;
        assert!(reply(unknown).unwrap_err().to_string().contains("update dpaperwork"));
    }

    #[test]
    fn a_task_becomes_an_item() {
        let t = json!({
            "id": "abc", "number": "ACME-12", "link": "https://x/t", "title": "Export", "text": "Do it",
            "status": "done", "priority": "high", "order": 2.5, "labels": ["factory"], "parentId": null,
            "checklist": [{"id": "1", "text": "It works", "done": false}],
            "blockers": [{"id": "outside", "done": true}, {"id": "open", "done": false}],
            "assignee": "automation", "mine": false, "version": "v"
        });

        let item = item(&t, &BTreeMap::new());

        assert_eq!((item.label.as_str(), item.priority, item.order), ("ACME-12", 2, 2500));
        assert_eq!((item.state, item.automated), (IssueState::Closed, true));
        assert_eq!(item.blocked_by, ["open"]);
        assert_eq!(item.checklist, ["It works"]);
    }
}
