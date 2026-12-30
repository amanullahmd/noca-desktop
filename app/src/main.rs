#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
// NOCA desktop app: starts NVIDIA NOCA in Docker and gives it tasks.
// API keys are read here at run time and never sent to the window.
use base64::Engine;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpStream,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread::sleep,
    time::Duration,
};
use tauri::{AppHandle, Emitter, Manager, State};

const NO_WINDOW: u32 = 0x0800_0000;
const ENV: &str = "NOCA_AGENT_MODELS__DEFAULT__";
const LAPTOP_ONLY: &str = "They need the THM network, so choose \"Local desktop\" or \"My Windows\" for them.";
type Res<T> = Result<T, String>;

#[derive(Deserialize, Clone)]
struct Provider {
    id: String,
    name: String,
    #[serde(default)]
    note: String,
    base_url: Option<String>,
    #[serde(default)]
    models: Vec<String>,
    key_file: Option<String>,
    key_prefix: Option<String>,
    key_env: Option<String>,
    ssh_host: Option<String>,
    local_port: Option<u16>,
    remote_port: Option<u16>,
    max_output_tokens: Option<u32>,
    force_tool_calls: Option<bool>,
    #[serde(default)]
    laptop_only: bool,
    #[serde(default)]
    names: HashMap<String, String>,
}

/// Where NOCA works: "server" (its own computer, through SSH), "laptop" (its own computer in local Docker)
/// or "windows" (this real laptop).
#[derive(Serialize, Deserialize, Clone)]
struct Settings {
    r#where: String,
    ssh_host: String,
    folder: String,
}
impl Settings {
    fn on_server(&self) -> bool { self.r#where == "server" }
    fn on_windows(&self) -> bool { self.r#where == "windows" }
}

#[derive(Serialize, Deserialize, Clone)]
struct TaskInfo {
    provider: String,
    model: String,
}

#[derive(Default)]
struct App {
    tunnels: Mutex<HashMap<String, Child>>,
    tasks: Mutex<()>,
    voice: Mutex<Option<Child>>,
    server_secrets: Mutex<Option<(String, String)>>,
    controllers: Mutex<Vec<Child>>,
}

fn root() -> PathBuf {
    let dir = std::env::current_exe().ok().and_then(|p| p.parent().map(|p| p.to_path_buf())).unwrap_or_default();
    // The project folder is where compose.yaml is: next to NOCA.exe, or further up when started with "cargo run".
    dir.ancestors().find(|d| d.join("compose.yaml").exists()).map(|d| d.to_path_buf()).unwrap_or(dir)
}
fn command(program: &str) -> Command {
    let mut c = Command::new(program);
    c.current_dir(root()).creation_flags(NO_WINDOW).stdin(Stdio::null());
    c
}
fn secret(name: &str) -> Res<String> {
    fs::read_to_string(root().join("secrets").join(name)).map(|s| s.trim().to_string()).map_err(|e| format!("Cannot read secrets\\{name}: {e}"))
}
fn settings() -> Res<Settings> {
    let text = fs::read_to_string(root().join("settings.json")).map_err(|e| format!("Cannot read settings.json: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("settings.json has a mistake: {e}"))
}
fn load() -> Res<Vec<Provider>> {
    let text = fs::read_to_string(root().join("providers.json")).map_err(|e| format!("Cannot read providers.json: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("providers.json has a mistake: {e}"))
}
fn find(id: &str) -> Res<Provider> {
    load()?.into_iter().find(|p| p.id == id).ok_or_else(|| "Unknown AI service".into())
}
fn key(p: &Provider) -> Res<Option<String>> {
    if let Some(name) = &p.key_env {
        let hkcu = winreg::RegKey::predef(winreg::enums::HKEY_CURRENT_USER);
        let v: Option<String> = hkcu.open_subkey("Environment").ok().and_then(|k| k.get_value(name).ok());
        return v.map(Some).ok_or_else(|| format!("The Windows setting {name} is missing."));
    }
    let (Some(file), Some(prefix)) = (&p.key_file, &p.key_prefix) else { return Ok(None) };
    let text = fs::read(file).map_err(|_| format!("Key file not found: {file}"))?;
    let text = String::from_utf8_lossy(&text);
    let start = text.find(prefix.as_str()).ok_or_else(|| format!("No {} key in {file}", p.name))?;
    Ok(Some(text[start..].chars().take_while(|c| c.is_ascii_alphanumeric() || "-_".contains(*c)).collect()))
}
fn valid_id(id: &str) -> Res<()> {
    let ok = !id.is_empty() && id.len() < 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if ok { Ok(()) } else { Err("Bad task name".into()) }
}

fn ssh() -> Command {
    let mut c = command("ssh");
    c.args(["-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3"]);
    c
}
fn forward(app: &App, host: &str, local: u16, remote: u16) -> Res<()> {
    let name = format!("{host}:{remote}");
    let mut map = app.tunnels.lock().unwrap();
    if let Some(c) = map.get_mut(&name) {
        if matches!(c.try_wait(), Ok(None)) { return Ok(()); }
    }
    let child = ssh().args(["-N", "-o", "ExitOnForwardFailure=yes", "-L"])
        .arg(format!("127.0.0.1:{local}:127.0.0.1:{remote}")).arg(host)
        .stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    map.insert(name, child);
    for _ in 0..48 {
        if TcpStream::connect(("127.0.0.1", local)).is_ok() { return Ok(()); }
        sleep(Duration::from_millis(250));
    }
    Err(format!("No secure connection to {host}. Is the internet on?"))
}
fn tunnel(app: &App, p: &Provider) -> Res<()> {
    let (Some(host), Some(local), Some(remote)) = (&p.ssh_host, p.local_port, p.remote_port) else { return Ok(()) };
    forward(app, host, local, remote).map_err(|e| format!("{e} ki servers also need the THM VPN."))
}

/// Runs docker compose for NOCA, on the server or on this laptop.
fn compose(args: &[&str]) -> Res<String> {
    let s = settings()?;
    let out = if s.on_server() {
        let mut input = String::new();
        for a in args { input += &format!("{}\n", base64::engine::general_purpose::STANDARD.encode(a)); }
        let mut child = ssh().arg(&s.ssh_host).arg(format!("{}/noca.sh", s.folder)).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
        child.stdin.take().unwrap().write_all(input.as_bytes()).map_err(|e| e.to_string())?;
        child.wait_with_output().map_err(|e| e.to_string())?
    } else {
        command("docker").arg("compose").args(args).output().map_err(|e| format!("Docker did not start: {e}"))?
    };
    if out.status.success() { return Ok(String::from_utf8_lossy(&out.stdout).trim().to_string()); }
    if s.on_server() && out.status.code() == Some(255) { return Err("Cannot reach your server. Is the internet on?".into()); }
    let e = String::from_utf8_lossy(&out.stderr).to_string();
    Err(if e.contains("pipe") || e.contains("daemon") { "Docker is not running.".into() } else { e.chars().take(300).collect() })
}
/// Access token and viewer password from the server. Kept in memory only.
fn server_secrets(app: &App, s: &Settings) -> Res<(String, String)> {
    let mut saved = app.server_secrets.lock().unwrap();
    if let Some(x) = &*saved { return Ok(x.clone()); }
    let out = ssh().arg(&s.ssh_host).arg(format!("cd {}/secrets && cat service-token && echo && cat vnc-password", s.folder)).output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (token, password) = text.trim().split_once('\n').ok_or("Cannot reach your server. Is the internet on?")?;
    *saved = Some((token.trim().into(), password.trim().into()));
    Ok(saved.clone().unwrap())
}
/// Address and access token of the ready agent.
fn agent_address(app: &App) -> Res<(String, String)> {
    let s = settings()?;
    if s.on_server() {
        forward(app, &s.ssh_host, 16082, 6082)?;
        return Ok(("http://127.0.0.1:16082/".into(), server_secrets(app, &s)?.0));
    }
    if s.on_windows() { return Ok(("http://127.0.0.1:6083/".into(), secret("../windows/secrets/service-token")?)); }
    Ok(("http://127.0.0.1:6082/".into(), secret("service-token")?))
}

/// HTTPS call with curl. The key goes through stdin, so it is not visible in the process list.
fn http(url: &str, key: Option<&str>, body: Option<&Value>, seconds: u32) -> Res<(u16, String)> {
    let quote = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let mut cfg = format!("url = \"{}\"\nmax-time = {seconds}\nsilent\nwrite-out = \"\\n%{{http_code}}\"\n", quote(url));
    if let Some(k) = key { cfg += &format!("header = \"Authorization: Bearer {}\"\n", quote(k)); }
    if let Some(b) = body { cfg += &format!("header = \"Content-Type: application/json\"\ndata = \"{}\"\n", quote(&b.to_string())); }
    let mut child = command("curl.exe").args(["-K", "-"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e| e.to_string())?;
    child.stdin.take().unwrap().write_all(cfg.as_bytes()).map_err(|e| e.to_string())?;
    let out = child.wait_with_output().map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", "0"));
    match code.trim().parse().unwrap_or(0) {
        0 if out.status.code() == Some(28) => Err(format!("No answer after {seconds} seconds.")),
        0 => Err("Cannot reach the server.".into()),
        c => Ok((c, body.to_string())),
    }
}
fn api_url(p: &Provider) -> String {
    p.base_url.clone().unwrap_or_else(|| format!("http://127.0.0.1:{}/v1", p.local_port.unwrap_or(0)))
}
fn models(app: &App, p: &Provider) -> Res<Vec<String>> {
    if !p.models.is_empty() { return Ok(p.models.clone()); }
    tunnel(app, p)?;
    let none = || format!("{} is reachable, but no AI model is running there yet.", p.name);
    let (code, body) = http(&format!("{}/models", api_url(p)), None, None, 8).map_err(|_| none())?;
    let v: Value = serde_json::from_str(&body).unwrap_or_default();
    let list: Vec<String> = v["data"].as_array().into_iter().flatten().filter_map(|m| m["id"].as_str().map(String::from)).collect();
    if code != 200 || list.is_empty() { Err(none()) } else { Ok(list) }
}

fn agent(app: &App, info: Option<&TaskInfo>, args: &[String]) -> Res<Value> {
    let (mut env, mut hide) = (serde_json::Map::new(), None);
    if let Some(info) = info {
        let p = find(&info.provider)?;
        if p.laptop_only && settings()?.on_server() { return Err(LAPTOP_ONLY.into()); }
        tunnel(app, &p)?;
        let url = p.base_url.clone().unwrap_or_else(|| format!("http://host.docker.internal:{}/v1", p.local_port.unwrap_or(0)));
        let mut set = |k: &str, v: String| env.insert(format!("{ENV}{k}"), v.into());
        set("MODEL", info.model.clone());
        set("BASE_URL", url);
        hide = key(&p)?;
        if let Some(k) = &hide { set("API_KEY", k.clone()); }
        if let Some(n) = p.max_output_tokens { set("MAX_OUTPUT_TOKENS", n.to_string()); }
        if let Some(b) = p.force_tool_calls { set("FORCE_TOOL_CALLS", b.to_string()); }
    }
    let (url, token) = agent_address(app)?;
    let long = matches!(args[0].as_str(), "run" | "resume");
    let (_, mut text) = http(&url, Some(&token), Some(&json!({"args": args, "env": env})), if long { 7200 } else { 30 })
        .map_err(|_| "The connection to NOCA was lost.".to_string())?;
    if let Some(k) = hide { text = text.replace(&k, "***"); }
    match text.lines().rev().find(|l| l.starts_with('{')).and_then(|l| serde_json::from_str::<Value>(l).ok()) {
        Some(v) if v["ok"] == true => Ok(v["data"].clone()),
        Some(v) => Err(v["error"]["message"].as_str().or(v["error"].as_str()).map(String::from).unwrap_or_else(|| v["error"].to_string())),
        None => Err("NOCA gave no readable answer.".into()),
    }
}
fn task_file() -> PathBuf { root().join("app-tasks.json") }
fn task_info(id: &str) -> Res<TaskInfo> {
    valid_id(id)?;
    let map: HashMap<String, TaskInfo> = fs::read_to_string(task_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    map.get(id).cloned().ok_or_else(|| "Unknown task".into())
}
#[tauri::command(async)]
fn place() -> Res<String> { Ok(settings()?.r#where) }
#[tauri::command(async)]
fn set_place(place: String) -> Res<()> {
    if !["server", "laptop", "windows"].contains(&place.as_str()) { return Err("Unknown place".into()); }
    let s = Settings { r#where: place, ..settings()? };
    fs::write(root().join("settings.json"), serde_json::to_string_pretty(&s).unwrap()).map_err(|e| e.to_string())
}
#[tauri::command(async)]
fn providers() -> Res<Value> {
    let server = settings()?.on_server();
    Ok(load()?.iter().map(|p| json!({"id": p.id, "name": p.name, "note": p.note, "models": p.models, "names": p.names, "problem": if server && p.laptop_only { Some(LAPTOP_ONLY.to_string()) } else { key(p).err() }})).collect())
}
#[tauri::command(async)]
fn list_models(app: State<App>, provider: String) -> Res<Vec<String>> { models(&app, &find(&provider)?) }

/// Sends one tiny real question, so "works" means the AI really answered.
#[tauri::command(async)]
fn check_provider(app: State<App>, provider: String, model: String) -> Res<String> {
    let p = find(&provider)?;
    let list = models(&app, &p)?;
    let model = if list.contains(&model) { model } else { list[0].clone() };
    tunnel(&app, &p)?;
    let body = json!({"model": model, "max_tokens": 16, "messages": [{"role": "user", "content": "Say OK."}]});
    let (code, text) = http(&format!("{}/chat/completions", api_url(&p)), key(&p)?.as_deref(), Some(&body), 25)?;
    match code {
        200 => Ok(format!("{model} answered.")),
        401 | 403 => Err("The key was refused.".into()),
        402 => Err("No credit left.".into()),
        429 => Err("Too many requests. Wait a minute.".into()),
        c => {
            let v: Value = serde_json::from_str(&text).unwrap_or_default();
            Err(format!("Server error {c}: {}", v["error"]["message"].as_str().unwrap_or("no details").chars().take(160).collect::<String>()))
        }
    }
}
fn docker_up() -> bool {
    command("docker").args(["info", "--format", "{{.ServerVersion}}"]).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}
/// Opens Docker Desktop when it is not running and waits up to three minutes for it.
#[tauri::command(async)]
fn docker_start() -> Res<()> {
    if settings()?.on_server() || docker_up() { return Ok(()); }
    command(r"C:\Program Files\Docker\Docker\Docker Desktop.exe").stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|_| "Docker Desktop was not found.".to_string())?;
    for _ in 0..90 {
        sleep(Duration::from_secs(2));
        if docker_up() { return Ok(()); }
    }
    Err("Docker Desktop did not start. Open it yourself, then press Start desktop.".into())
}
#[tauri::command(async)]
fn desktop_start(app: State<App>) -> Res<()> {
    let s = settings()?;
    if s.on_windows() {
        compose(&["--profile", "windows", "up", "-d", "agent-windows"])?;
        return controllers_start(&app);
    }
    let mut args = vec!["up", "-d", "desktop", "agent"];
    if s.on_server() { args.push("speech"); }
    compose(&args).map(|_| ())
}
#[tauri::command(async)]
fn desktop_stop(app: State<App>) -> Res<()> {
    controllers_stop(&app);
    compose(if settings()?.on_windows() { &["--profile", "windows", "stop", "agent-windows"] } else { &["stop"] }).map(|_| ())
}
/// NVIDIA's three Windows controllers. They need the access token, and Windows Firewall keeps other devices out.
fn controllers_start(app: &App) -> Res<()> {
    let mut list = app.controllers.lock().unwrap();
    if list.len() == 3 && list.iter_mut().all(|c| matches!(c.try_wait(), Ok(None))) { return Ok(()); }
    drop(list);
    controllers_stop(app);
    let (dir, safe) = (root().join("windows").join("controllers"), root().join("windows").join("secrets"));
    let data = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("NOCA").join("browser");
    let _ = fs::create_dir_all(&data);
    for name in ["browser", "computer", "terminal"] {
        let child = command(&dir.join(format!("{name}_controller.exe")).to_string_lossy()).current_dir(&dir)
            .env("NOCA_SERVICE_AUTH_TOKEN_FILE", safe.join("service-token")).env("NOCA_SERVICE_TLS_CA_FILE", safe.join("ca.pem"))
            .env("NOCA_SERVICE_TLS_CERT_FILE", safe.join("server-cert.pem")).env("NOCA_SERVICE_TLS_KEY_FILE", safe.join("server-key.pem"))
            .env("NOCA_SERVICE_AUTH_PUBLIC_DOCS", "false").env("COMPUTER_INTERACTION_HOST", "127.0.0.1").env("COMPUTER_INTERACTION_PORT", "8000")
            .env("BROWSER_EXECUTABLE_PATH", r"C:\Program Files\Google\Chrome\Application\chrome.exe").env("BROWSER_USER_DATA_DIR", &data)
            .stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e| format!("The {name} controller did not start: {e}"))?;
        app.controllers.lock().unwrap().push(child);
    }
    Ok(())
}
fn controllers_stop(app: &App) {
    for mut c in app.controllers.lock().unwrap().drain(..) {
        let _ = command("taskkill").args(["/T", "/F", "/PID", &c.id().to_string()]).stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = c.wait();
    }
}
/// Quick check when everything should already run; a full check of the controllers right after a start.
#[tauri::command(async)]
fn desktop_ready(app: State<App>, fresh: bool) -> bool {
    let Ok(s) = settings() else { return false };
    let open = |port: u16| TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(400)).is_ok();
    if s.on_windows() && ![8000, 8001, 8002].iter().all(|p| open(*p)) { return false; }
    if !agent_address(&app).is_ok_and(|(url, _)| matches!(http(&url, None, None, 5), Ok((200, _)))) { return false; }
    if s.on_windows() { return true; }
    if !fresh { return viewer(&app).is_ok_and(|url| matches!(http(url.split('#').next().unwrap(), None, None, 5), Ok((200, _)))); }
    let test = "for p in 8000 8001 8002; do lsof -i :$p -sTCP:LISTEN -t >/dev/null || exit 1; done";
    compose(&["exec", "-T", "desktop", "bash", "-c", test]).is_ok()
}
/// "My Windows" mode uses a small window that stays on top and is left out of NOCA's screenshots.
#[tauri::command(async)]
fn compact(window: tauri::WebviewWindow, on: bool) {
    let size = |w: f64, h: f64| tauri::LogicalSize::new(w, h);
    let _ = window.set_min_size(Some(if on { size(360.0, 460.0) } else { size(900.0, 560.0) }));
    let _ = window.unmaximize();
    let _ = window.set_size(if on { size(400.0, 620.0) } else { size(1320.0, 800.0) });
    let _ = window.set_always_on_top(on);
    let _ = window.set_content_protected(on);
    if !on { let _ = window.center(); return; }
    if let (Ok(Some(m)), Ok(own)) = (window.current_monitor(), window.outer_size()) {
        let gap = (16.0 * m.scale_factor()) as i32;
        let (x, y) = (m.position().x + m.size().width as i32 - own.width as i32 - gap, m.position().y + m.size().height as i32 - own.height as i32 - 4 * gap);
        let _ = window.set_position(tauri::PhysicalPosition::new(x, y));
    }
}
/// Address of the live screen. For the server this opens (or repairs) the secure tunnel first.
#[tauri::command(async)]
fn viewer_url(app: State<App>) -> Res<String> { viewer(&app) }
fn viewer(app: &App) -> Res<String> {
    let s = settings()?;
    if !s.on_server() { return Ok(format!("http://127.0.0.1:6080/viewer.html#{}", secret("vnc-password")?)); }
    forward(app, &s.ssh_host, 16080, 6080)?;
    Ok(format!("http://127.0.0.1:16080/viewer.html#{}", server_secrets(app, &s)?.1))
}
#[tauri::command(async)]
fn run_task(app: State<App>, id: String, query: String, provider: String, model: String, bypass: bool) -> Res<Value> {
    valid_id(&id)?;
    if query.trim().is_empty() || model.is_empty() { return Err("Write a task and choose a model first.".into()); }
    let info = TaskInfo { provider, model };
    {
        let _lock = app.tasks.lock().unwrap();
        let mut map: HashMap<String, TaskInfo> = fs::read_to_string(task_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        map.insert(id.clone(), info.clone());
        fs::write(task_file(), serde_json::to_string_pretty(&map).unwrap()).map_err(|e| e.to_string())?;
    }
    let mut args: Vec<String> = vec!["run".into(), "--task-id".into(), id, "--mode".into(), "sequential".into(), format!("--query={query}")];
    if bypass { args.push("--approve-tools".into()); }
    agent(&app, Some(&info), &args)
}
#[tauri::command(async)]
fn task_events(app: State<App>, id: String, after: u64) -> Res<Value> {
    valid_id(&id)?;
    let v = agent(&app, None, &["events".into(), "--task-id".into(), id, "--after".into(), after.to_string()])?;
    let (mut last, mut steps) = (after, vec![]);
    for e in v["events"].as_array().into_iter().flatten() {
        last = last.max(e["seq"].as_u64().unwrap_or(0));
        if e["kind"] != "audit" || e["data"]["event"] != "model_response" { continue; }
        for part in e["data"]["response"]["parts"].as_array().into_iter().flatten() {
            let Some(tool) = part["tool_name"].as_str() else { continue };
            let args = part["args"].as_str().map(String::from).unwrap_or_else(|| part["args"].to_string());
            steps.push(json!({"tool": tool, "args": args.chars().take(400).collect::<String>()}));
        }
    }
    Ok(json!({"last": last, "steps": steps}))
}
/// Records the person's decision or answer, then continues the task.
#[tauri::command(async)]
fn reply(app: State<App>, id: String, request: String, approve: Option<bool>, answer: Option<String>) -> Res<Value> {
    let info = task_info(&id)?;
    valid_id(&request)?;
    let mut args: Vec<String> = vec!["respond".into(), "--task-id".into(), id.clone(), "--request-id".into(), request];
    match (approve, answer) {
        (Some(yes), None) => args.extend(["--decision".into(), if yes { "approve" } else { "deny" }.into()]),
        (None, Some(text)) => args.push(format!("--answer={text}")),
        _ => return Err("Choose yes or no, or write an answer.".into()),
    }
    agent(&app, None, &args)?;
    agent(&app, Some(&info), &["resume".into(), "--task-id".into(), id])
}
#[tauri::command(async)]
fn stop_task(app: State<App>, id: String) -> Res<Value> {
    valid_id(&id)?;
    agent(&app, None, &["stop".into(), "--task-id".into(), id])
}
/// Starts the speech helper. What it hears comes back to the window as "voice" events.
#[tauri::command(async)]
fn voice_start(handle: AppHandle, app: State<App>, lang: String) -> Res<()> {
    voice_stop(app.clone());
    let set = settings()?;
    let mut helper = command("python");
    helper.arg("voice.py").arg(lang);
    if set.on_server() && forward(&app, &set.ssh_host, 16081, 6081).is_ok() { helper.arg("http://127.0.0.1:16081/"); }
    let mut child = helper.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null())
        .spawn().map_err(|_| "Python was not found.".to_string())?;
    let (out, id) = (child.stdout.take().unwrap(), child.id());
    *app.voice.lock().unwrap() = Some(child);
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let Ok(v) = serde_json::from_str::<Value>(&line) { let _ = handle.emit("voice", v); }
        }
        let app = handle.state::<App>();
        let mut voice = app.voice.lock().unwrap();
        if voice.as_ref().is_some_and(|c| c.id() == id) {
            *voice = None;
            let _ = handle.emit("voice", json!({"type": "off"}));
        }
    });
    Ok(())
}
#[tauri::command(async)]
fn voice_send(app: State<App>, message: Value) -> Res<()> {
    match app.voice.lock().unwrap().as_mut().and_then(|c| c.stdin.as_mut()) {
        Some(input) => writeln!(input, "{message}").map_err(|e| e.to_string()),
        None => Ok(()),
    }
}
/// Shows the window when someone says "Hey Noca".
#[tauri::command(async)]
fn come_forward(window: tauri::WebviewWindow) { let _ = window.unminimize(); let _ = window.set_focus(); }
#[tauri::command(async)]
fn voice_stop(app: State<App>) {
    if let Some(mut c) = app.voice.lock().unwrap().take() { let _ = c.kill(); let _ = c.wait(); }
}

fn main() {
    tauri::Builder::default()
        .manage(App::default())
        .invoke_handler(tauri::generate_handler![place, set_place, providers, list_models, check_provider, docker_start, desktop_start, desktop_stop, desktop_ready, viewer_url, compact, run_task, task_events, reply, stop_task, voice_start, voice_send, voice_stop, come_forward])
        .build(tauri::generate_context!())
        .expect("NOCA could not start")
        .run(|handle, event| {
            if let tauri::RunEvent::Exit = event {
                voice_stop(handle.state());
                controllers_stop(&handle.state::<App>());
                for c in handle.state::<App>().tunnels.lock().unwrap().values_mut() { let _ = c.kill(); }
            }
        });
}
