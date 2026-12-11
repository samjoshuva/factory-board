//! The board's tools as a local MCP server, provided by this same binary: the agent command
//! starts `factory-board --board-tools <socket> <tool,tool>` and talks JSON-RPC to it on stdio.
//!
//! That process holds no engine and no rules. It forwards each call over a Unix socket to the
//! running app, which hands it to the run that is waiting for the agent. The socket exists only
//! for that run, so who is calling comes from which socket was used, never from the arguments.
//! The guard keeps every agent's own tools away from the socket and the gate files.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

use factory_board_engine::{Tool, ToolReply, BOARD_SERVER};
use serde_json::{json, Value};

/// Flag that turns the binary into the tool server.
pub const SERVER_FLAG: &str = "--board-tools";

/// The `--mcp-config` file for a run offered these tools.
pub fn mcp_config(exe: &Path, socket: &Path, tools: &[Tool]) -> Value {
    let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    json!({"mcpServers": {BOARD_SERVER: {
        "type": "stdio",
        "command": exe.to_string_lossy(),
        "args": [SERVER_FLAG, socket.to_string_lossy(), names.join(",")],
    }}})
}

/// Answer one JSON-RPC message; `None` for a notification, which gets no answer.
pub fn handle(line: &str, tools: &[Tool], call: &mut dyn FnMut(&str, &str) -> ToolReply) -> Option<String> {
    let Ok(message) = serde_json::from_str::<Value>(line) else {
        return Some(error(Value::Null, -32700, "not JSON"));
    };
    let id = message.get("id")?.clone();
    let params = &message["params"];
    let result = match message["method"].as_str() {
        Some("initialize") => json!({
            "protocolVersion": params["protocolVersion"].as_str().unwrap_or("2025-06-18"),
            "capabilities": {"tools": {}},
            "serverInfo": {"name": BOARD_SERVER, "version": env!("CARGO_PKG_VERSION")},
        }),
        Some("ping") => json!({}),
        Some("tools/list") => json!({"tools": tools
            .iter()
            .map(|t| json!({"name": t.name(), "description": t.description(), "inputSchema": t.input_schema()}))
            .collect::<Vec<_>>()}),
        Some("tools/call") => {
            let name = params["name"].as_str().unwrap_or("");
            let input = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
            let reply = call(name, &input.to_string());
            json!({"content": [{"type": "text", "text": reply.text}], "isError": reply.is_error})
        }
        _ => return Some(error(id, -32601, "unknown method")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}).to_string())
}

fn error(id: Value, code: i32, message: &str) -> String {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}).to_string()
}

fn unreachable_board(why: impl std::fmt::Display) -> ToolReply {
    ToolReply { text: format!("The board could not be reached ({why}). Stop now."), is_error: true }
}

/// Send one call to the app and wait for its answer.
fn forward(socket: &Path, tool: &str, input: &str) -> ToolReply {
    let send = || -> std::io::Result<String> {
        let mut stream = UnixStream::connect(socket)?;
        writeln!(stream, "{}", json!({"tool": tool, "input": input}))?;
        let mut answer = String::new();
        BufReader::new(stream).read_line(&mut answer)?;
        Ok(answer)
    };
    match send() {
        Ok(answer) => match serde_json::from_str::<Value>(&answer) {
            Ok(v) => ToolReply {
                text: v["text"].as_str().unwrap_or("").to_string(),
                is_error: v["is_error"].as_bool().unwrap_or(true),
            },
            Err(e) => unreachable_board(e),
        },
        Err(e) => unreachable_board(e),
    }
}

/// Entry point when the binary is started as the tool server. `None` means a normal start.
pub fn maybe_run_as_server(args: &[String]) -> Option<i32> {
    if args.get(1).map(String::as_str) != Some(SERVER_FLAG) {
        return None;
    }
    let (Some(socket), Some(names)) = (args.get(2), args.get(3)) else { return Some(1) };
    let tools: Vec<Tool> = names.split(',').filter_map(Tool::from_name).collect();
    let socket = PathBuf::from(socket);
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Some(answer) = handle(&line, &tools, &mut |tool, input| forward(&socket, tool, input)) {
            if writeln!(out, "{answer}").and_then(|()| out.flush()).is_err() {
                break;
            }
        }
    }
    Some(0)
}

/// Check the server as the agent command would start it lists exactly these tools.
pub fn server_lists_tools(exe: &Path, tools: &[Tool]) -> std::io::Result<bool> {
    use std::process::{Command, Stdio};
    let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    let mut child = Command::new(exe)
        .args([SERVER_FLAG, "/nonexistent", &names.join(",")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // Closing stdin afterwards ends the server.
        writeln!(stdin, r#"{{"jsonrpc":"2.0","id":1,"method":"tools/list"}}"#)?;
    }
    let output = child.wait_with_output()?;
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
    let listed: Vec<&str> =
        answer["result"]["tools"].as_array().into_iter().flatten().filter_map(|t| t["name"].as_str()).collect();
    Ok(listed == names)
}

/// The app's end of the socket, for one run. Dropping it closes and removes the socket.
pub struct Bridge {
    pub path: PathBuf,
    done: Arc<AtomicBool>,
}

static BRIDGES: AtomicU32 = AtomicU32::new(0);

impl Bridge {
    /// Listen on a new socket and answer each call with `answer`.
    pub fn start(answer: impl Fn(String, String) -> ToolReply + Send + 'static) -> std::io::Result<Bridge> {
        // Short on purpose: a Unix socket path may only be about 100 bytes.
        let n = BRIDGES.fetch_add(1, Ordering::SeqCst);
        let path = std::env::temp_dir().join(format!("fb-tools-{}-{n}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path)?;
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let mut line = String::new();
                if BufReader::new(&stream).read_line(&mut line).is_err() {
                    continue;
                }
                let v: Value = serde_json::from_str(&line).unwrap_or_default();
                let reply = answer(
                    v["tool"].as_str().unwrap_or("").to_string(),
                    v["input"].as_str().unwrap_or("").to_string(),
                );
                let _ = writeln!(&stream, "{}", json!({"text": reply.text, "is_error": reply.is_error}));
            }
        });
        Ok(Bridge { path, done })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        // Wake the listener so its thread sees it is done.
        let _ = UnixStream::connect(&self.path);
        let _ = std::fs::remove_file(&self.path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOOLS: [Tool; 2] = [Tool::ReadBoard, Tool::ReadCard];

    fn ask(line: &str) -> Value {
        let answer = handle(line, &TOOLS, &mut |tool, input| ToolReply { text: format!("{tool} {input}"), is_error: false });
        serde_json::from_str(&answer.expect("an answer")).unwrap()
    }

    #[test]
    fn it_speaks_enough_mcp_to_offer_and_run_its_tools() {
        let hello = ask(r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#);
        assert_eq!(hello["result"]["protocolVersion"], "2025-03-26");
        assert!(hello["result"]["capabilities"]["tools"].is_object());

        let list = ask(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
        assert_eq!(list["result"]["tools"][1]["name"], "read_card");
        assert_eq!(list["result"]["tools"][1]["inputSchema"]["required"][0], "card");

        let called = ask(r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_card","arguments":{"card":4}}}"#);
        assert_eq!(called["result"]["content"][0]["text"], r#"read_card {"card":4}"#);
        assert_eq!(called["result"]["isError"], false);

        assert!(ask(r#"{"jsonrpc":"2.0","id":3,"method":"resources/list"}"#)["error"].is_object());
        let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
        assert!(handle(note, &TOOLS, &mut |_, _| ToolReply::default()).is_none());
    }

    #[test]
    fn a_call_crosses_the_socket_and_the_socket_goes_with_the_run() {
        let bridge = Bridge::start(|tool, input| ToolReply { text: format!("{tool} {input}"), is_error: false }).unwrap();
        let path = bridge.path.clone();

        let reply = forward(&path, "read_board", "{}");
        assert_eq!((reply.text.as_str(), reply.is_error), ("read_board {}", false));

        drop(bridge);
        assert!(!path.exists());
        assert!(forward(&path, "read_board", "{}").is_error);
    }

    #[test]
    fn the_config_names_this_binary_the_socket_and_the_offered_tools() {
        let config = mcp_config(Path::new("/Apps/Factory"), Path::new("/t/s.sock"), &TOOLS);
        let server = &config["mcpServers"]["factory_board"];
        assert_eq!(server["command"], "/Apps/Factory");
        assert_eq!(server["args"], json!(["--board-tools", "/t/s.sock", "read_board,read_card"]));
    }

    /// Every tool the engine gives an actor is offered by the server exactly as the agent command
    /// starts it (names from the config's args, parsed with `Tool::from_name`), and a call to each
    /// one reaches the board. A tool the engine adds but the server drops would silently vanish.
    #[test]
    fn every_engine_tool_round_trips_through_the_servers_tool_list() {
        use factory_board_engine::Actor;

        let held: Vec<(&str, &[Tool])> = vec![
            ("orchestrator", Actor::Orchestrator.tools()),
            ("worker", Actor::Worker { card: 1 }.tools()),
        ];
        let mut seen: Vec<Tool> = vec![];
        for (who, tools) in held {
            let config = mcp_config(Path::new("/Apps/Factory"), Path::new("/t/s.sock"), tools);
            let names = config["mcpServers"]["factory_board"]["args"][2].as_str().unwrap().to_string();
            let parsed: Vec<Tool> = names.split(',').filter_map(Tool::from_name).collect();
            assert_eq!(parsed, tools, "{who}: a tool name did not parse back");

            let list = handle(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, &parsed, &mut |_, _| ToolReply::default());
            let list: Value = serde_json::from_str(&list.unwrap()).unwrap();
            let listed: Vec<&str> = list["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
            assert_eq!(listed, tools.iter().map(|t| t.name()).collect::<Vec<_>>(), "{who}");
            for t in list["result"]["tools"].as_array().unwrap() {
                assert!(!t["description"].as_str().unwrap().is_empty());
                assert_eq!(t["inputSchema"]["type"], "object");
            }

            for tool in tools {
                let line = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":tool.name(),"arguments":{}}}).to_string();
                let answer = handle(&line, &parsed, &mut |name, _| ToolReply { text: name.to_string(), is_error: false });
                let answer: Value = serde_json::from_str(&answer.unwrap()).unwrap();
                assert_eq!(answer["result"]["content"][0]["text"], tool.name(), "{who}");
                assert_eq!(Tool::from_name(tool.name()), Some(*tool));
            }
            seen.extend(tools);
        }
        // Every tool the engine defines is held by someone, so none is left unoffered.
        for tool in Tool::all() {
            assert!(seen.contains(tool), "{} is held by no actor", tool.name());
        }
        for name in [
            "read_board", "read_card", "record_decision", "start_worker", "draft_plan", "run_proving", "resume_worker",
            "open_pull_request", "update_pull_request", "advance_card", "ask_founder", "answer_worker", "read_stuck",
            "reply_to_founder", "hold_back", "record_lesson", "report_progress", "ask_orchestrator",
        ] {
            assert!(Tool::from_name(name).is_some_and(|t| seen.contains(&t)), "{name} is not offered");
        }
    }
}
