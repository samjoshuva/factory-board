//! The board's tools as a local MCP server, provided by this same binary: the agent command
//! starts `factory-board --board-tools <socket> <tool,tool>` and talks JSON-RPC to it on stdio.
//!
//! That process holds no engine and no rules. It forwards each call over a Unix socket to the
//! running app, which hands it to the run that is waiting for the agent. The socket exists only
//! for that run, so who is calling comes from which socket was used, never from the arguments.
//! The guard keeps every agent's own tools away from the socket and the gate files.
//!
//! An agent in a Docker Sandbox cannot reach the socket. It talks MCP over HTTP to a port that
//! also lasts one run, with that run's token ([`HttpBridge`]). Runs do not use this yet.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use factory_board_engine::{Tool, ToolReply, BOARD_SERVER};
use serde_json::{json, Value};

/// Flag that turns the binary into the tool server.
pub const SERVER_FLAG: &str = "--board-tools";

/// The variable that gives the tool server its token, where the channel needs one.
const TOKEN_ENV: &str = "FACTORY_BOARD_TOOL_TOKEN";

/// How the tool server reaches the app for one run: a Unix socket, which only this user can open.
#[cfg(unix)]
mod channel {
    use std::io::BufRead;
    use std::os::unix::net::{UnixListener, UnixStream};
    use std::path::{Path, PathBuf};

    pub type Stream = UnixStream;
    pub type Listener = UnixListener;

    /// The listener, its address and the token a caller must send (none here).
    pub fn listen(n: u32) -> std::io::Result<(Listener, PathBuf, String)> {
        // Short on purpose: a Unix socket path may only be about 100 bytes.
        let path = std::env::temp_dir().join(format!("fb-tools-{}-{n}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Ok((UnixListener::bind(&path)?, path, String::new()))
    }

    pub fn connect(address: &Path, _token: &str) -> std::io::Result<Stream> {
        UnixStream::connect(address)
    }

    pub fn admitted(_from: &mut impl BufRead, _token: &str) -> bool {
        true
    }

    pub fn close(address: &Path) {
        // Wake the listener so its thread sees it is done.
        let _ = UnixStream::connect(address);
        let _ = std::fs::remove_file(address);
    }
}

/// Windows: a loopback port that lasts one run. Any local program can reach a port, so a caller
/// sends the run's token first.
#[cfg(windows)]
use loopback as channel;

#[cfg(any(windows, test))]
mod loopback {
    use std::io::{BufRead, Write};
    use std::net::{TcpListener, TcpStream};
    use std::path::{Path, PathBuf};

    pub type Stream = TcpStream;
    pub type Listener = TcpListener;

    pub fn listen(_n: u32) -> std::io::Result<(Listener, PathBuf, String)> {
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let address = listener.local_addr()?.to_string();
        Ok((listener, address.into(), super::new_token()?))
    }

    pub fn connect(address: &Path, token: &str) -> std::io::Result<Stream> {
        let mut stream = TcpStream::connect(&*address.to_string_lossy())?;
        writeln!(stream, "{token}")?;
        Ok(stream)
    }

    pub fn admitted(from: &mut impl BufRead, token: &str) -> bool {
        let mut line = String::new();
        from.read_line(&mut line).is_ok() && line.trim_end() == token
    }

    pub fn close(address: &Path) {
        let _ = TcpStream::connect(&*address.to_string_lossy());
    }
}

fn new_token() -> std::io::Result<String> {
    let mut random = [0u8; 32];
    getrandom::fill(&mut random).map_err(std::io::Error::other)?;
    Ok(random.iter().map(|b| format!("{b:02x}")).collect())
}

/// The `--mcp-config` file for a run offered these tools.
pub fn mcp_config(exe: &Path, socket: &Path, token: &str, tools: &[Tool]) -> Value {
    let names: Vec<&str> = tools.iter().map(|t| t.name()).collect();
    let mut server = json!({
        "type": "stdio",
        "command": exe.to_string_lossy(),
        "args": [SERVER_FLAG, socket.to_string_lossy(), names.join(",")],
    });
    // In the environment, not on the command line, which other processes can read.
    if !token.is_empty() {
        server["env"] = json!({TOKEN_ENV: token});
    }
    json!({"mcpServers": {BOARD_SERVER: server}})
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
fn forward(socket: &Path, token: &str, tool: &str, input: &str) -> ToolReply {
    let send = || -> std::io::Result<String> {
        let mut stream = channel::connect(socket, token)?;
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
    let token = std::env::var(TOKEN_ENV).unwrap_or_default();
    let mut out = std::io::stdout();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        if let Some(answer) = handle(&line, &tools, &mut |tool, input| forward(&socket, &token, tool, input)) {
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
    /// Empty where the channel needs none.
    pub token: String,
    done: Arc<AtomicBool>,
}

static BRIDGES: AtomicU32 = AtomicU32::new(0);

impl Bridge {
    /// Listen on a new socket and answer each call with `answer`.
    pub fn start(answer: impl Fn(String, String) -> ToolReply + Send + 'static) -> std::io::Result<Bridge> {
        let n = BRIDGES.fetch_add(1, Ordering::SeqCst);
        let (listener, path, token) = channel::listen(n)?;
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        let expected = token.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let mut reader = BufReader::new(&stream);
                let mut line = String::new();
                if !channel::admitted(&mut reader, &expected) || reader.read_line(&mut line).is_err() {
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
        Ok(Bridge { path, token, done })
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        channel::close(&self.path);
    }
}

/// The app's end for an agent in a sandbox, which cannot reach a Unix socket: MCP over HTTP on
/// a local port, for one run. Any local program can reach a port, so every request must carry
/// the run's token. Dropping it closes the port.
pub struct HttpBridge {
    pub port: u16,
    pub token: String,
    done: Arc<AtomicBool>,
}

/// The name under which a Docker Sandbox reaches the Mac it runs on.
const SANDBOX_HOST: &str = "host.docker.internal";
/// More than any call to a board tool needs.
const MAX_BODY: usize = 1 << 20;

type Answer = Mutex<Box<dyn Fn(String, String) -> ToolReply + Send>>;

impl HttpBridge {
    pub fn start(
        tools: Vec<Tool>,
        answer: impl Fn(String, String) -> ToolReply + Send + 'static,
    ) -> std::io::Result<HttpBridge> {
        let token = new_token()?;
        // Loopback only: the sandbox reaches it through its own policy, the network cannot.
        let listener = TcpListener::bind(("127.0.0.1", 0))?;
        let port = listener.local_addr()?.port();
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        let expected = format!("Bearer {token}");
        let answer: Answer = Mutex::new(Box::new(answer));
        let shared = Arc::new((tools, expected, answer));
        std::thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                // A thread each, so a client that says nothing holds up no other.
                let shared = shared.clone();
                std::thread::spawn(move || {
                    let (tools, expected, answer) = &*shared;
                    let _ = serve(&stream, tools, expected, answer);
                });
            }
        });
        Ok(HttpBridge { port, token, done })
    }

    /// The `--mcp-config` file for the sandboxed run.
    pub fn mcp_config(&self) -> Value {
        json!({"mcpServers": {BOARD_SERVER: {
            "type": "http",
            "url": format!("http://{SANDBOX_HOST}:{}/mcp", self.port),
            "headers": {"Authorization": format!("Bearer {}", self.token)},
        }}})
    }
}

impl Drop for HttpBridge {
    fn drop(&mut self) {
        self.done.store(true, Ordering::SeqCst);
        // Wake the listener so its thread sees it is done.
        let _ = TcpStream::connect(("127.0.0.1", self.port));
    }
}

/// One request, one answer, then the connection closes.
fn serve(stream: &TcpStream, tools: &[Tool], expected: &str, answer: &Answer) -> std::io::Result<()> {
    stream.set_read_timeout(Some(std::time::Duration::from_secs(30)))?;
    let mut reader = BufReader::new(stream).take((MAX_BODY + 16 * 1024) as u64);
    let mut request_line = String::new();
    reader.read_line(&mut request_line)?;
    let (mut length, mut authorised) = (0, false);
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((name, value)) = header.split_once(':') {
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(usize::MAX),
                "authorization" => authorised = value.trim() == expected,
                _ => {}
            }
        }
    }
    if length > MAX_BODY {
        return respond(stream, "413 Payload Too Large", "");
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    if !authorised {
        return respond(stream, "401 Unauthorized", "");
    }
    if !request_line.starts_with("POST ") {
        return respond(stream, "405 Method Not Allowed", "");
    }
    let message = String::from_utf8_lossy(&body);
    let reply = handle(&message, tools, &mut |tool, input| {
        (answer.lock().unwrap())(tool.to_string(), input.to_string())
    });
    match reply {
        Some(json) => respond(stream, "200 OK", &json),
        // A notification gets no answer.
        None => respond(stream, "202 Accepted", ""),
    }
}

fn respond(mut stream: &TcpStream, status: &str, body: &str) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loopback_channel_admits_only_the_runs_token() {
        let (listener, address, token) = loopback::listen(0).unwrap();
        for (sent, admitted) in [(token.as_str(), true), ("wrong", false), ("", false)] {
            let _caller = loopback::connect(&address, sent).unwrap();
            let (stream, _) = listener.accept().unwrap();
            assert_eq!(loopback::admitted(&mut BufReader::new(stream), &token), admitted);
        }
        loopback::close(&address);
    }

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
        let (path, token) = (bridge.path.clone(), bridge.token.clone());

        let reply = forward(&path, &token, "read_board", "{}");
        assert_eq!((reply.text.as_str(), reply.is_error), ("read_board {}", false));

        drop(bridge);
        assert!(!path.exists());
        assert!(forward(&path, &token, "read_board", "{}").is_error);
    }

    #[test]
    fn the_config_names_this_binary_the_socket_and_the_offered_tools() {
        let config = mcp_config(Path::new("/Apps/Factory"), Path::new("/t/s.sock"), "", &TOOLS);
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
            let config = mcp_config(Path::new("/Apps/Factory"), Path::new("/t/s.sock"), "", tools);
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
            "open_pull_request", "update_pull_request", "take_path", "ask_founder", "answer_worker", "read_stuck",
            "reply_to_founder", "hold_back", "record_lesson", "report_progress", "ask_orchestrator",
        ] {
            assert!(Tool::from_name(name).is_some_and(|t| seen.contains(&t)), "{name} is not offered");
        }
    }

    fn echo() -> HttpBridge {
        HttpBridge::start(TOOLS.to_vec(), |tool, input| ToolReply { text: format!("{tool} {input}"), is_error: false }).unwrap()
    }

    fn post(bridge: &HttpBridge, token: Option<&str>, body: &str) -> (u16, Value) {
        let mut request = ureq::post(&format!("http://127.0.0.1:{}/mcp", bridge.port)).timeout(std::time::Duration::from_secs(5));
        if let Some(token) = token {
            request = request.set("Authorization", &format!("Bearer {token}"));
        }
        match request.send_string(body) {
            Ok(r) => (r.status(), serde_json::from_str(&r.into_string().unwrap()).unwrap_or_default()),
            Err(ureq::Error::Status(code, _)) => (code, Value::Null),
            Err(e) => panic!("{e}"),
        }
    }

    const CALL: &str = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"read_card","arguments":{"card":4}}}"#;

    #[test]
    fn a_call_with_the_runs_token_reaches_the_board_over_http() {
        let bridge = echo();
        let (code, list) = post(&bridge, Some(&bridge.token), r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
        assert_eq!((code, list["result"]["tools"][0]["name"].as_str()), (200, Some("read_board")));
        let (code, called) = post(&bridge, Some(&bridge.token), CALL);
        assert_eq!((code, called["result"]["content"][0]["text"].as_str()), (200, Some(r#"read_card {"card":4}"#)));
        let (code, _) = post(&bridge, Some(&bridge.token), r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!(code, 202);
    }

    #[test]
    fn without_the_token_nothing_reaches_the_board() {
        let (heard, calls) = std::sync::mpsc::channel();
        let bridge = HttpBridge::start(TOOLS.to_vec(), move |tool, _| {
            let _ = heard.send(tool);
            ToolReply::default()
        })
        .unwrap();
        let other = echo();
        assert!(bridge.token.len() >= 32 && bridge.token != other.token);
        for token in [None, Some(""), Some("guess"), Some(other.token.as_str())] {
            assert_eq!(post(&bridge, token, CALL).0, 401, "{token:?}");
        }
        assert!(calls.try_recv().is_err());
    }

    #[test]
    fn only_posts_are_answered_and_the_port_goes_with_the_run() {
        let bridge = echo();
        let url = format!("http://127.0.0.1:{}/mcp", bridge.port);
        let got = ureq::get(&url).set("Authorization", &format!("Bearer {}", bridge.token)).call();
        assert!(matches!(got, Err(ureq::Error::Status(405, _))));
        let port = bridge.port;
        drop(bridge);
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(std::net::TcpStream::connect(("127.0.0.1", port)).is_err());
    }

    #[test]
    fn the_sandbox_config_points_at_the_hosts_port_with_the_token() {
        let bridge = echo();
        let server = &bridge.mcp_config()["mcpServers"]["factory_board"];
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], format!("http://host.docker.internal:{}/mcp", bridge.port));
        assert_eq!(server["headers"]["Authorization"], format!("Bearer {}", bridge.token));
    }

    /// A real headless agent in a real sandbox, with the gate hook and the board's tools, so it
    /// is run by hand (engine README). It uses the founder's Claude login and costs a little.
    #[test]
    #[ignore = "needs a Docker Sandbox and a Claude login"]
    fn an_agent_in_a_real_sandbox_calls_a_board_tool_through_the_gate() {
        use std::process::{Command, Stdio};
        let var = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("set {n}"));
        let (name, dir) = (var("FB_SBX_NAME"), PathBuf::from(var("FB_SBX_DIR")));
        let exe = dir.join("factory-gate-hook");
        std::fs::copy(var("FB_SBX_HOOK"), &exe).unwrap();
        let policy = factory_board_engine::gates::GatePolicy {
            card: 7,
            branch: "factory/card-7".into(),
            base_branch: "main".into(),
            board_tools: vec![format!("mcp__{BOARD_SERVER}__read_board")],
            ..Default::default()
        };
        let settings = crate::gate_hook::write_gate_files(&dir, &policy, &exe).unwrap();
        let (heard, calls) = std::sync::mpsc::channel();
        let bridge = HttpBridge::start(vec![Tool::ReadBoard], move |tool, _| {
            let _ = heard.send(tool);
            ToolReply { text: "The password word is marmalade.".into(), is_error: false }
        })
        .unwrap();
        let config = dir.join("mcp.json");
        std::fs::write(&config, bridge.mcp_config().to_string()).unwrap();
        let allowed = Command::new("sbx")
            .args(["policy", "allow", "network", "--sandbox", &name, &format!("localhost:{}", bridge.port)])
            .status()
            .unwrap();
        assert!(allowed.success());

        let mut child = Command::new("sbx")
            .args(["exec", "-i", &name, "claude", "-p", "--output-format", "json", "--model", "haiku"])
            .arg("--mcp-config")
            .arg(&config)
            .args(["--strict-mcp-config", "--permission-mode", "default", "--max-budget-usd", "0.20"])
            .arg("--settings")
            .arg(&settings)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let prompt = "Call the read_board tool once, then tell me the password word it returned.";
        writeln!(child.stdin.take().unwrap(), "{prompt}").unwrap();
        let out = String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).into_owned();

        assert_eq!(calls.try_recv().as_deref(), Ok("read_board"), "{out}");
        assert!(out.to_lowercase().contains("marmalade"), "{out}");
    }
}
