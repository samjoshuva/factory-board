//! Tasks of a dpaperwork Project, read and written over its MCP endpoint with the person's own
//! token. The token is sent only to the address it was opened with: redirects are not followed.
//! Every request has a timeout, and no error text ever carries the token.

use std::collections::BTreeMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use factory_board_engine::ports::{
    CardReport, Created, NewItem, ReplyKind, Sent, Source, SourceAccount, SourceConnector, SourceContext, SourceItem,
    SourceList, SourceNote, SourceReply, SourceWrite,
};
use factory_board_engine::{Capabilities, EngineError, IssueState, SourceInfo, WorkStatus, TASKS_SOURCE};
use base64::Engine as _;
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
            return Err(err("That address sends requests elsewhere, so the token was not sent on. Fix: press Sign in with dpaperwork again."));
        }
        let text = response.into_string().map_err(|_| err("dpaperwork's reply could not be read. Try again."))?;
        reply(&text)
    }
}

/// A failed request in plain words. Never the request, which holds the token.
fn failed(e: ureq::Error) -> EngineError {
    match e {
        ureq::Error::Status(401 | 403, _) => err(
            "dpaperwork did not accept the token: it may have expired or been revoked in dpaperwork. Fix: press Sign in with dpaperwork again.",
        ),
        ureq::Error::Status(404, _) => err("Nothing answers at that address. Fix: press Sign in with dpaperwork again."),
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

struct Projects {
    endpoint: Endpoint,
    /// Each Project's id with its Tasks already read. New Tasks are made in the first.
    projects: Vec<(String, Held)>,
}

/// The computer's name, so dpaperwork can say which one to open.
pub(crate) fn device() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let out = std::process::Command::new("hostname").output();
        let name = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        name.trim_end_matches(".local").chars().take(80).collect()
    })
}

/// Cards sent in one call; dpaperwork takes this many.
const CARDS_PER_CALL: usize = 200;

/// A card as dpaperwork reads it: the item's key is the Task's id.
fn card_json(card: &CardReport) -> Result<Value, EngineError> {
    let mut v = serde_json::to_value(card).map_err(|_| err("A card could not be written."))?;
    if let Some(o) = v.as_object_mut() {
        o.remove("key");
        o.insert("taskId".into(), json!(card.key));
    }
    Ok(v)
}

fn reply_of(r: &Value) -> Option<SourceReply> {
    let kind = match r["kind"].as_str()? {
        "answer" => ReplyKind::Answer,
        "send" => ReplyKind::Send,
        "rework" => ReplyKind::Rework,
        // A kind a newer dpaperwork has: left for a newer Factory.
        _ => return None,
    };
    Some(SourceReply {
        id: r["id"].as_str()?.to_string(),
        key: r["taskId"].as_str()?.to_string(),
        kind,
        ask_key: r["askKey"].as_str().map(str::to_string),
        choice: r["choice"].as_str().map(str::to_string),
        note: r["note"].as_str().map(str::to_string),
    })
}

/// `readProjectContext`'s answer. `None` when it is unchanged.
fn context_of(out: &Value) -> Result<Option<SourceContext>, EngineError> {
    if out["unchanged"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let unreadable = || err("dpaperwork's reply could not be read.");
    // Canon that could not be read now is asked for again, not remembered as empty.
    if out["canonUnavailable"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let project = &out["project"];
    let list = |v: &Value| serde_json::from_value(v.clone()).map_err(|_| unreadable());
    Ok(Some(SourceContext {
        version: out["version"].as_str().ok_or_else(unreadable)?.to_string(),
        project: text_of(&project["name"]),
        client: project["client"].as_str().map(str::to_string),
        description: text_of(&project["description"]),
        facts: serde_json::from_value(out["facts"].clone()).map_err(|_| unreadable())?,
        pages: serde_json::from_value(out["pages"].clone()).map_err(|_| unreadable())?,
        skills: list(&out["skills"])?,
    }))
}

impl Projects {
    fn read(&self) -> Result<SourceList, EngineError> {
        let mut read = vec![];
        for (id, held) in &self.projects {
            read.push((id, self.read_one(id, held)?));
        }
        let mut hash = std::collections::hash_map::DefaultHasher::new();
        let present: BTreeMap<String, Value> = read.iter().flat_map(|(_, held)| held.clone()).collect();
        let mut items = vec![];
        for (project, held) in &read {
            project.hash(&mut hash);
            held.iter().for_each(|(id, t)| (id, t["version"].as_str()).hash(&mut hash));
            items.extend(held.values().map(|t| SourceItem { project: (*project).clone(), ..item(t, &present) }));
        }
        Ok(SourceList::Modified { cursor: Some(format!("{:x}", hash.finish())), items, pulls: vec![] })
    }

    fn read_one(&self, project: &str, kept: &Held) -> Result<BTreeMap<String, Value>, EngineError> {
        let mut held = kept.lock().unwrap().clone();
        let mut after: Option<String> = None;
        for page in 0.. {
            if page == PAGES {
                return Err(err("This dpaperwork Project has too many Tasks to read."));
            }
            let known: BTreeMap<&String, &Value> = held.iter().map(|(id, t)| (id, &t["version"])).collect();
            let mut args = json!({"projectId": project, "known": known, "limit": 200});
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
        *kept.lock().unwrap() = held.clone();
        Ok(held)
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

impl Source for Projects {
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
                exchange: true,
            },
        }
    }

    fn projects(&self) -> Vec<String> {
        self.projects.iter().map(|(id, _)| id.clone()).collect()
    }

    fn exchange(&self, cards: &[CardReport], removed: &[String]) -> Result<Vec<SourceReply>, EngineError> {
        let cards = cards.iter().map(card_json).collect::<Result<Vec<_>, _>>()?;
        let mut replies = vec![];
        let calls = cards.len().div_ceil(CARDS_PER_CALL).max(1);
        for call in 0..calls {
            let mut args = json!({
                "device": device(),
                "projectIds": self.projects(),
                "cards": cards.iter().skip(call * CARDS_PER_CALL).take(CARDS_PER_CALL).collect::<Vec<_>>(),
            });
            if call == 0 {
                args["removed"] = json!(removed.iter().take(CARDS_PER_CALL).collect::<Vec<_>>());
            }
            let out = self.endpoint.call("syncFactory", args)?;
            replies = out["replies"].as_array().into_iter().flatten().filter_map(reply_of).collect();
        }
        Ok(replies)
    }

    fn reply_outcome(&self, id: &str, done: bool, note: Option<&str>) -> Result<(), EngineError> {
        let mut args = json!({"replyId": id, "outcome": if done { "done" } else { "refused" }});
        if let Some(note) = note {
            args["note"] = json!(note);
        }
        self.endpoint.call("replyOutcome", args).map(|_| ())
    }

    fn context(&self, project: &str, known: Option<&str>) -> Result<Option<SourceContext>, EngineError> {
        let mut args = json!({"projectId": project});
        if let Some(known) = known {
            args["known"] = json!(known);
        }
        context_of(&self.endpoint.call("readProjectContext", args)?)
    }

    fn attach_image(&self, key: &str, name: &str, bytes: &[u8]) -> Result<(), EngineError> {
        let data = base64::engine::general_purpose::STANDARD.encode(bytes);
        self.endpoint.call("attachProofImage", json!({"taskId": key, "name": name, "base64": data})).map(|_| ())
    }

    fn save_document(&self, key: &str, title: &str, markdown: &str, once: &str) -> Result<(), EngineError> {
        self.endpoint.call("saveResultDocument", json!({"taskId": key, "title": title, "markdown": markdown, "key": once})).map(|_| ())
    }

    fn suggest_rule(&self, key: &str, statement: &str) -> Result<(), EngineError> {
        let out = self.endpoint.call("suggestRule", json!({"taskId": key, "statement": statement}))?;
        match out["error"].as_str() {
            Some(why) => Err(err(format!("dpaperwork: {why}"))),
            None => Ok(()),
        }
    }

    fn notes(&self, key: &str) -> Result<Vec<SourceNote>, EngineError> {
        let out = self.endpoint.call("readTaskContext", json!({"taskId": key}))?;
        serde_json::from_value(out["notes"].clone()).map_err(|_| err("dpaperwork's reply could not be read."))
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
            "projectId": self.projects.first().map(|(id, _)| id), "title": new.title, "key": new.once, "tool": TOOL,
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
        let present = self.projects.first().map(|(_, held)| held.lock().unwrap().clone()).unwrap_or_default();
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

    fn open(&self, address: &str, token: &str, projects: &[String]) -> Arc<dyn Source> {
        let mut all = self.held.lock().unwrap();
        let projects = projects.iter().map(|p| (p.clone(), all.entry((address.into(), p.clone())).or_default().clone())).collect();
        Arc::new(Projects { endpoint: Self::endpoint(address, token), projects })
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
    fn a_card_is_written_as_dpaperwork_reads_it() {
        use factory_board_engine::ports::{AskChoice, AskKind, CardAsk, ProofLine, ProofVerdict, ReportState};
        let card = CardReport {
            key: "t1".into(),
            state: ReportState::NeedsYou,
            stage: "Planning".into(),
            summary: String::new(),
            ask: Some(CardAsk {
                key: "plan-1".into(),
                kind: AskKind::Plan,
                title: "Approve the plan".into(),
                body: "b".into(),
                choices: vec![AskChoice { id: "changes".into(), label: "Ask for changes".into(), primary: false, needs_note: true }],
            }),
            proof: vec![ProofLine { criterion: "c".into(), verdict: ProofVerdict::NotProved, note: String::new() }],
            link: None,
        };

        let v = card_json(&card).unwrap();

        assert_eq!((v["taskId"].as_str(), v["state"].as_str()), (Some("t1"), Some("needs_you")));
        assert_eq!(v["ask"]["choices"][0]["needsNote"], true);
        assert_eq!(v["proof"][0]["verdict"], "not_proved");
        assert!(v.get("key").is_none());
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

    /// The whole exchange against a running dpaperwork, with the real adapter and engine and a
    /// pretend agent. It needs a local server and a throwaway account:
    /// `DPW_E2E=seed.json cargo test -p factory-board dpaperwork -- --ignored`, where the file
    /// holds `base`, `workspace`, `project`, `task`, `token` and the signed-in `cookie`.
    #[test]
    #[ignore = "needs a running dpaperwork"]
    fn end_to_end_against_a_real_dpaperwork() {
        use factory_board_engine::fakes::{Fakes, ScriptedRun};
        use factory_board_engine::{Command, Engine, PlanDraft, PlanState, ProofKind, Secret};

        let seed: Value = serde_json::from_str(&std::fs::read_to_string(std::env::var("DPW_E2E").unwrap()).unwrap()).unwrap();
        let s = |k: &str| seed[k].as_str().unwrap().to_string();
        let person = format!("{}/api/workspaces/{}/tasks/{}/factory", s("base"), s("workspace"), s("task"));
        // What the person sees on the Task, and what they press there.
        let sees = || -> Value { ureq::get(&person).set("cookie", &s("cookie")).call().unwrap().into_json().unwrap() };
        let press = |body: Value| {
            let sent = ureq::post(&person).set("cookie", &s("cookie")).set("origin", &s("base")).send_json(body);
            assert!(sent.is_ok(), "{:?}", sent.map_err(|e| e.to_string()));
        };

        let fakes = Fakes::new();
        let mut ports = fakes.ports(100);
        ports.sources = Arc::new(Dpaperwork::default());
        let mut engine = Engine::new(ports).unwrap();
        let address = format!("{}/api/workspaces/{}/mcp", s("base"), s("workspace"));
        let run = |engine: &mut Engine, c: Command| engine.dispatch(c).unwrap();
        run(&mut engine, Command::ConnectTasks {
            address,
            token: Secret(s("token")),
            project_id: s("project"),
            project_name: "Website".into(),
            more: vec![],
        });
        run(&mut engine, Command::Sync);
        assert!(engine.state().cards.is_empty(), "the Task has no factory label");
        run(&mut engine, Command::Exchange);
        assert_eq!(sees()["following"], true);

        // Send to Factory.
        press(json!({"kind": "send"}));
        run(&mut engine, Command::Exchange);
        run(&mut engine, Command::Sync);
        run(&mut engine, Command::Exchange);
        assert_eq!(engine.state().cards.len(), 1, "sent from dpaperwork");
        assert_eq!(sees()["reply"]["outcome"], "done");
        assert_eq!(sees()["card"]["state"], "queued", "{} {:?}", sees()["card"], engine.state().cards);
        let card = engine.state().cards[0].id;

        // Context reaches the planner once it is turned on.
        run(&mut engine, Command::SetSourceContext { on: true });
        run(&mut engine, Command::Exchange);
        assert_eq!(engine.source_knowledge().projects[0].client.as_deref(), Some("Acme"));
        fakes.repo.put("factory.toml", "[repo]\nbase_branch = \"main\"\n[worktree]\nsetup = []\n[[checks]]\nname = \"tests\"\ncommand = \"cargo test\"\n[limits]\nretries = 2\n");
        let draft = PlanDraft { summary: "Add an export button.".into(), proof_kinds: vec![ProofKind::None], ..Default::default() };
        fakes.agent.scripted.lock().unwrap().push(ScriptedRun::planning("p", draft));
        run(&mut engine, Command::PlanCard { card, repo: "/repo".into() });
        assert!(fakes.agent.requests.lock().unwrap().last().unwrap().prompt.contains("client: Acme"));

        // The plan is read and approved in dpaperwork.
        run(&mut engine, Command::Exchange);
        let ask = sees()["card"]["ask"].clone();
        assert_eq!(ask["title"], "Approve the plan");
        assert!(ask["body"].as_str().unwrap().contains("Add an export button."));
        press(json!({"kind": "answer", "askKey": ask["key"], "choice": "approve"}));
        run(&mut engine, Command::Exchange);
        run(&mut engine, Command::Exchange);
        assert_eq!(engine.state().plans[&card].state, PlanState::Approved);
        assert_eq!(sees()["reply"]["outcome"], "done");
        assert!(sees()["card"]["ask"].is_null());

        run(&mut engine, Command::SuggestRule { card, statement: "Exports are CSV".into() });
        run(&mut engine, Command::Exchange);
        assert!(engine.state().github.exchange.suggestions.is_empty(), "the rule was taken");
    }
}
