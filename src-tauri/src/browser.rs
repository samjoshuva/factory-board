//! The board's own headless browser: Chrome for Testing, downloaded once into the app data
//! folder and driven over the DevTools protocol (a WebSocket). It runs outside the sandbox and
//! opens only the localhost pages a recipe names. No behaviour of the board lives here.

use std::io::{BufRead, BufReader};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use base64::Engine as _;
use factory_board_engine::config::is_local_url;
use factory_board_engine::ports::{Browser, BrowserShot, BrowserStatus};
use factory_board_engine::EngineError;
use serde::Serialize;
use serde_json::{json, Value};
use tungstenite::stream::MaybeTlsStream;
use tungstenite::{Message, WebSocket};

const VERSIONS_URL: &str = "https://googlechromelabs.github.io/chrome-for-testing/last-known-good-versions-with-downloads.json";
const NOT_INSTALLED: &str = "The board's browser is not installed. Fix: Install the browser in Settings.";

fn invalid(msg: impl Into<String>) -> EngineError {
    EngineError::Invalid(msg.into())
}

/// What the Settings dialog shows.
#[derive(Debug, Clone, Serialize)]
pub struct BrowserInfo {
    #[serde(flatten)]
    pub status: BrowserStatus,
    pub installing: bool,
    pub error: Option<String>,
}

pub struct ChromeBrowser {
    dir: PathBuf,
    state: Mutex<(bool, Option<String>)>,
}

impl ChromeBrowser {
    pub fn new(app_data: &Path) -> Self {
        Self { dir: app_data.join("browser"), state: Mutex::new((false, None)) }
    }

    pub fn info(&self) -> BrowserInfo {
        let (installing, error) = self.state.lock().unwrap().clone();
        BrowserInfo { status: self.status(), installing, error }
    }

    /// Mark an install as started. `false` when one is already running.
    pub fn begin_install(&self) -> bool {
        let mut s = self.state.lock().unwrap();
        if s.0 {
            return false;
        }
        *s = (true, None);
        true
    }

    /// Download and unpack the browser (blocking). Records the outcome for [`ChromeBrowser::info`].
    pub fn install(&self) {
        let result = self.download();
        *self.state.lock().unwrap() = (false, result.err());
    }

    fn download(&self) -> Result<(), String> {
        let platform = if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
            "mac-arm64"
        } else if cfg!(target_os = "macos") {
            "mac-x64"
        } else if cfg!(target_os = "linux") {
            "linux64"
        } else if cfg!(windows) {
            "win64"
        } else {
            return Err("The managed browser is available on macOS, Linux and Windows only.".into());
        };
        let versions: Value = ureq::get(VERSIONS_URL)
            .call()
            .map_err(|e| format!("could not read the browser versions: {e}"))?
            .into_json()
            .map_err(|e| format!("could not read the browser versions: {e}"))?;
        let stable = &versions["channels"]["Stable"];
        let version = stable["version"].as_str().ok_or("the browser versions list has no Stable version")?.to_string();
        let url = stable["downloads"]["chrome"]
            .as_array()
            .and_then(|all| all.iter().find(|d| d["platform"] == platform))
            .and_then(|d| d["url"].as_str())
            .ok_or_else(|| format!("no browser download for {platform}"))?
            .to_string();
        let target = self.dir.join(&version);
        std::fs::create_dir_all(&target).map_err(|e| format!("could not make {}: {e}", target.display()))?;
        let zip = self.dir.join("download.zip");
        let mut body = ureq::get(&url).call().map_err(|e| format!("the download failed: {e}"))?.into_reader();
        let mut file = std::fs::File::create(&zip).map_err(|e| format!("could not write the download: {e}"))?;
        std::io::copy(&mut body, &mut file).map_err(|e| format!("the download failed: {e}"))?;
        // Windows has no `unzip`, but its `tar` reads zip files.
        let unzip = if cfg!(windows) {
            Command::new("tar").arg("-xf").arg(&zip).arg("-C").arg(&target).output()
        } else {
            Command::new("unzip").arg("-q").arg("-o").arg(&zip).arg("-d").arg(&target).output()
        };
        let _ = std::fs::remove_file(&zip);
        match unzip {
            Ok(o) if o.status.success() => {}
            Ok(o) => return Err(format!("could not unpack the browser: {}", String::from_utf8_lossy(&o.stderr).trim())),
            Err(e) => return Err(format!("could not unpack the browser (is `unzip` installed?): {e}")),
        }
        let binary = if platform.starts_with("mac") {
            target.join(format!("chrome-{platform}")).join("Google Chrome for Testing.app/Contents/MacOS/Google Chrome for Testing")
        } else if cfg!(windows) {
            target.join("chrome-win64").join("chrome.exe")
        } else {
            target.join("chrome-linux64/chrome")
        };
        if !binary.exists() {
            return Err(format!("the browser was not where expected: {}", binary.display()));
        }
        let record = json!({ "version": version, "path": binary });
        std::fs::write(self.dir.join("current.json"), record.to_string()).map_err(|e| format!("could not record the install: {e}"))
    }
}

impl Browser for ChromeBrowser {
    fn status(&self) -> BrowserStatus {
        let record: Option<Value> = std::fs::read_to_string(self.dir.join("current.json")).ok().and_then(|t| serde_json::from_str(&t).ok());
        let path = record.as_ref().and_then(|r| r["path"].as_str()).filter(|p| Path::new(p).exists()).map(String::from);
        BrowserStatus {
            installed: path.is_some(),
            version: path.as_ref().and(record.as_ref().and_then(|r| r["version"].as_str()).map(String::from)),
            path,
        }
    }

    fn capture(&self, shot: &BrowserShot) -> Result<Vec<u8>, EngineError> {
        let Some(path) = self.status().path else { return Err(EngineError::Environment(NOT_INSTALLED.into())) };
        for url in std::iter::once(&shot.url).chain(shot.login.iter().map(|l| &l.url)) {
            if !is_local_url(url) {
                return Err(invalid(format!("the browser only opens pages on this machine, not {url}")));
            }
        }
        let (w, h) = shot.viewport.split_once('x').and_then(|(w, h)| Some((w.parse::<u32>().ok()?, h.parse::<u32>().ok()?))).ok_or_else(|| invalid(format!("the viewport \"{}\" is not WIDTHxHEIGHT", shot.viewport)))?;
        let session = Session::start(&path, w, h)?;
        session.shoot(shot, w, h)
    }
}

/// A running Chrome. Dropping it kills its whole process group and removes its profile.
struct Session {
    child: std::process::Child,
    group: crate::platform::Group,
    profile: PathBuf,
    ws_url: String,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.group.kill();
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.profile);
    }
}

impl Session {
    fn start(binary: &str, w: u32, h: u32) -> Result<Self, EngineError> {
        let profile = std::env::temp_dir().join(format!("factory-board-chrome-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)));
        let mut command = Command::new(binary);
        let mut child = crate::platform::own_group(&mut command)
            .args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--disable-gpu", "--hide-scrollbars", "--mute-audio"])
            .arg(format!("--user-data-dir={}", profile.display()))
            .arg(format!("--window-size={w},{h}"))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| EngineError::Environment(format!("could not start the browser: {e}. Fix: reinstall the browser in Settings.")))?;
        let stderr = child.stderr.take().ok_or_else(|| invalid("no browser output"))?;
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut reader = BufReader::new(stderr);
            for line in (&mut reader).lines().map_while(Result::ok) {
                if let Some(url) = line.split("DevTools listening on ").nth(1) {
                    let _ = tx.send(url.trim().to_string());
                    break;
                }
            }
            // Keep draining so the browser never blocks on a full pipe.
            std::io::copy(&mut reader, &mut std::io::sink()).ok();
        });
        let group = crate::platform::Group::of(&child);
        let mut session = Self { child, group, profile, ws_url: String::new() };
        session.ws_url = rx.recv_timeout(Duration::from_secs(20)).map_err(|_| EngineError::Environment("the browser did not start. Fix: reinstall the browser in Settings.".into()))?;
        Ok(session)
    }

    fn shoot(&self, shot: &BrowserShot, w: u32, h: u32) -> Result<Vec<u8>, EngineError> {
        let mut cdp = Cdp::connect(&self.ws_url)?;
        let target = cdp.call("Target.createTarget", json!({ "url": "about:blank" }), None)?["targetId"].as_str().unwrap_or_default().to_string();
        let sid = cdp.call("Target.attachToTarget", json!({ "targetId": target, "flatten": true }), None)?["sessionId"].as_str().unwrap_or_default().to_string();
        let s = Some(sid.as_str());
        cdp.call("Page.enable", json!({}), s)?;
        cdp.call("Emulation.setDeviceMetricsOverride", json!({ "width": w, "height": h, "deviceScaleFactor": 1, "mobile": false }), s)?;
        cdp.call("Emulation.setEmulatedMedia", json!({ "features": [{ "name": "prefers-color-scheme", "value": shot.theme }] }), s)?;
        for r in &shot.login {
            let origin = r.url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/");
            cdp.navigate(&format!("{origin}/"), s)?;
            let mut init = json!({ "method": r.method, "credentials": "include" });
            if let Some(body) = &r.body {
                init["body"] = json!(body);
                init["headers"] = json!({ "content-type": "application/json" });
            }
            let expression = format!("fetch({}, {}).then(r => r.status)", json!(r.url), init);
            let out = cdp.call("Runtime.evaluate", json!({ "expression": expression, "awaitPromise": true, "returnByValue": true }), s)?;
            match out["result"]["value"].as_u64() {
                Some(status) if status < 400 => {}
                Some(status) => return Err(invalid(format!("the login request {} {} answered {status}", r.method, r.url))),
                None => return Err(invalid(format!("the login request {} {} failed: {}", r.method, r.url, out["exceptionDetails"]["exception"]["description"].as_str().unwrap_or("no answer")))),
            }
        }
        cdp.navigate(&shot.url, s)?;
        cdp.call("Runtime.evaluate", json!({ "expression": "document.fonts.ready.then(() => true)", "awaitPromise": true }), s)?;
        std::thread::sleep(Duration::from_millis(400));
        let png = cdp.call("Page.captureScreenshot", json!({ "format": "png" }), s)?;
        let data = png["data"].as_str().ok_or_else(|| invalid("the browser returned no picture"))?;
        base64::engine::general_purpose::STANDARD.decode(data).map_err(|e| invalid(format!("the browser's picture was unreadable: {e}")))
    }
}

/// The smallest DevTools client: numbered calls, answers matched by id, events kept for waiting.
struct Cdp {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    next: u64,
    events: Vec<(Option<String>, String)>,
}

impl Cdp {
    fn connect(url: &str) -> Result<Self, EngineError> {
        let (ws, _) = tungstenite::connect(url).map_err(|e| invalid(format!("could not reach the browser: {e}")))?;
        if let MaybeTlsStream::Plain(stream) = ws.get_ref() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
        }
        Ok(Self { ws, next: 0, events: vec![] })
    }

    fn read(&mut self) -> Result<Value, EngineError> {
        loop {
            match self.ws.read().map_err(|e| invalid(format!("the browser stopped answering: {e}")))? {
                Message::Text(t) => return serde_json::from_str(&t).map_err(|e| invalid(format!("unreadable browser message: {e}"))),
                Message::Close(_) => return Err(invalid("the browser closed the connection")),
                _ => {}
            }
        }
    }

    fn call(&mut self, method: &str, params: Value, session: Option<&str>) -> Result<Value, EngineError> {
        self.next += 1;
        let id = self.next;
        let mut msg = json!({ "id": id, "method": method, "params": params });
        if let Some(s) = session {
            msg["sessionId"] = json!(s);
        }
        self.ws.send(Message::text(msg.to_string())).map_err(|e| invalid(format!("could not talk to the browser: {e}")))?;
        loop {
            let m = self.read()?;
            if m["id"].as_u64() == Some(id) {
                if let Some(e) = m.get("error") {
                    return Err(invalid(format!("the browser refused {method}: {}", e["message"].as_str().unwrap_or("unknown"))));
                }
                return Ok(m["result"].clone());
            }
            if let Some(name) = m["method"].as_str() {
                self.events.push((m["sessionId"].as_str().map(String::from), name.to_string()));
            }
        }
    }

    /// Open `url` and wait for its load event.
    fn navigate(&mut self, url: &str, session: Option<&str>) -> Result<(), EngineError> {
        self.events.clear();
        let out = self.call("Page.navigate", json!({ "url": url }), session)?;
        if let Some(e) = out["errorText"].as_str() {
            return Err(invalid(format!("the browser could not open {url}: {e}")));
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        while !self.events.iter().any(|(_, n)| n == "Page.loadEventFired") {
            if Instant::now() > deadline {
                return Err(invalid(format!("{url} did not finish loading in 30 seconds")));
            }
            let m = self.read()?;
            if let Some(name) = m["method"].as_str() {
                self.events.push((m["sessionId"].as_str().map(String::from), name.to_string()));
            }
        }
        Ok(())
    }
}

