use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Key, Keyboard, Mouse, Settings};
use reqwest::blocking::{Client, Response};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::{
    env,
    io::{BufReader, Read},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};

mod screen_capture;

const OPENCODE_HOST: &str = "127.0.0.1";
const OPENCODE_PORT: u16 = 4096;

#[derive(Default)]
struct AppState {
    owned_opencode: Mutex<Option<Child>>,
    screen_capture: Mutex<Option<Child>>,
    opencode_session_id: Mutex<Option<String>>,
    latest_screen_frame: Mutex<Option<Vec<u8>>>,
    screen_frame_sequence: AtomicU64,
    live_observer: Mutex<Option<Arc<AtomicBool>>>,
    desktop_controller: Mutex<Option<Enigo>>,
    desktop_control_epoch: AtomicU64,
}

impl AppState {
    fn stop_desktop_control(&self) {
        self.desktop_control_epoch.fetch_add(1, Ordering::SeqCst);
        if let Ok(mut guard) = self.desktop_controller.lock() {
            guard.take();
        }
    }

    fn stop_live_observer(&self) {
        if let Ok(mut guard) = self.live_observer.lock() {
            if let Some(running) = guard.take() {
                running.store(false, Ordering::SeqCst);
            }
        }
    }

    fn stop_live_observer_if_current(&self, current: &Arc<AtomicBool>) {
        if let Ok(mut guard) = self.live_observer.lock() {
            let is_current = guard
                .as_ref()
                .is_some_and(|stored| Arc::ptr_eq(stored, current));
            if is_current {
                if let Some(running) = guard.take() {
                    running.store(false, Ordering::SeqCst);
                }
            }
        }
    }

    fn stop_screen_capture(&self) {
        self.stop_live_observer();
        if let Ok(mut frame) = self.latest_screen_frame.lock() {
            frame.take();
        }
        let Ok(mut guard) = self.screen_capture.lock() else {
            return;
        };

        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn stop_owned_server(&self) {
        let Ok(mut guard) = self.owned_opencode.lock() else {
            return;
        };

        if let Some(mut child) = guard.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn owned_server_is_running(&self) -> bool {
        let Ok(mut guard) = self.owned_opencode.lock() else {
            return false;
        };

        let mut finished = false;
        let running = if let Some(child) = guard.as_mut() {
            match child.try_wait() {
                Ok(Some(_)) => {
                    finished = true;
                    false
                }
                Ok(None) | Err(_) => true,
            }
        } else {
            false
        };

        if finished {
            guard.take();
        }

        running
    }
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum ApprovedDesktopAction {
    OpenApp { app: String },
    RunCommand { command: String },
    Move { x: i32, y: i32 },
    Click { button: String },
    Scroll { direction: String, amount: i32 },
    Type { text: String },
    Key { key: String },
}


fn open_allowed_app(app: &str) -> Result<(), String> {
    match app {
        "files" => {
            let home = env::var_os("HOME")
                .ok_or_else(|| "The home directory could not be determined.".to_owned())?;
            Command::new("xdg-open")
                .arg(home)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(|_| ())
                .map_err(|error| format!("Could not open the file manager: {error}"))
        }
        "browser" => Command::new("xdg-open")
            .arg("https://www.google.com/")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("Could not open the default browser: {error}")),
        "terminal" => {
            let terminal = [
                "x-terminal-emulator",
                "gnome-terminal",
                "kgx",
                "konsole",
                "xfce4-terminal",
            ]
            .into_iter()
            .find(|candidate| executable_in_path(candidate))
            .ok_or_else(|| "No supported terminal emulator was found.".to_owned())?;
            Command::new(terminal)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .map(|_| ())
                .map_err(|error| format!("Could not open the terminal: {error}"))
        }
        _ => Err("Only Files, the default browser, and the terminal can be opened.".to_owned()),
    }
}

fn safe_command_parts(command: &str) -> Option<(&'static str, &'static [&'static str])> {
    match command {
        "pwd" => Some(("pwd", &[])),
        "ls" => Some(("ls", &[])),
        "ls -la" => Some(("ls", &["-la"])),
        "whoami" => Some(("whoami", &[])),
        "uname -a" => Some(("uname", &["-a"])),
        "df -h" => Some(("df", &["-h"])),
        "free -h" => Some(("free", &["-h"])),
        "date" => Some(("date", &[])),
        "git --version" => Some(("git", &["--version"])),
        "cargo --version" => Some(("cargo", &["--version"])),
        "rustc --version" => Some(("rustc", &["--version"])),
        "node --version" => Some(("node", &["--version"])),
        "npm --version" => Some(("npm", &["--version"])),
        "python3 --version" => Some(("python3", &["--version"])),
        "opencode --version" => Some(("opencode", &["--version"])),
        _ => None,
    }
}

fn run_safe_command(command: &str) -> Result<String, String> {
    let (program, args) = safe_command_parts(command).ok_or_else(|| {
        "That command is not on the built-in safe-command list. Arbitrary shell commands, scripts, sudo, and command chaining are disabled."
            .to_owned()
    })?;
    let mut process = Command::new(program);
    process.args(args).stdin(Stdio::null());
    if let Some(home) = env::var_os("HOME") {
        process.current_dir(home);
    }
    let output = process
        .output()
        .map_err(|error| format!("Could not run '{command}': {error}"))?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let combined = format!("{stdout}{stderr}");
    let shown: String = combined.chars().take(3500).collect();
    if !output.status.success() {
        return Err(format!("Command '{command}' exited with {}.\n{}", output.status, shown));
    }
    Ok(format!("$ {command}\n{}", if shown.trim().is_empty() {
        "(completed with no output)".to_owned()
    } else {
        shown
    }))
}

fn enigo_key(name: &str) -> Result<Key, String> {
    match name.to_ascii_lowercase().as_str() {
        "enter" | "return" => Ok(Key::Return),
        "tab" => Ok(Key::Tab),
        "escape" | "esc" => Ok(Key::Escape),
        "backspace" => Ok(Key::Backspace),
        "delete" => Ok(Key::Delete),
        "space" => Ok(Key::Space),
        "up" => Ok(Key::UpArrow),
        "down" => Ok(Key::DownArrow),
        "left" => Ok(Key::LeftArrow),
        "right" => Ok(Key::RightArrow),
        "home" => Ok(Key::Home),
        "end" => Ok(Key::End),
        "pageup" => Ok(Key::PageUp),
        "pagedown" => Ok(Key::PageDown),
        _ => Err(format!("Unsupported key: {name}")),
    }
}

#[tauri::command]
fn start_desktop_control(state: State<'_, AppState>) -> Result<String, String> {
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        return Err("Desktop input control currently requires a supported Wayland session. It is disabled on X11.".to_owned());
    }
    let mut guard = state
        .desktop_controller
        .lock()
        .map_err(|_| "The desktop-control manager is unavailable.".to_owned())?;
    if guard.is_some() {
        return Ok("Desktop control is already enabled.".to_owned());
    }

    let controller = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Enigo::new(&Settings::default())
    }))
    .map_err(|_| {
        "The desktop permission dialog or EIS connection failed. Check your desktop portal and try again."
            .to_owned()
    })?
    .map_err(|error| format!("Could not initialize permissioned desktop control: {error:?}"))?;

    *guard = Some(controller);
    state.desktop_control_epoch.fetch_add(1, Ordering::SeqCst);
    Ok(
        "Desktop control is enabled for this session. Every proposed action still requires your approval."
            .to_owned(),
    )
}

#[tauri::command]
fn stop_desktop_control(state: State<'_, AppState>) -> Result<String, String> {
    state.desktop_control_epoch.fetch_add(1, Ordering::SeqCst);
    let mut guard = state
        .desktop_controller
        .lock()
        .map_err(|_| "The desktop-control manager is unavailable.".to_owned())?;
    guard.take();
    Ok("Desktop control has been disabled.".to_owned())
}

#[tauri::command]
fn execute_approved_actions(
    actions: Vec<ApprovedDesktopAction>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    if actions.is_empty() || actions.len() > 20 {
        return Err("An approved action plan must contain between 1 and 20 actions.".to_owned());
    }

    let epoch = state.desktop_control_epoch.load(Ordering::SeqCst);
    let mut action_notes = Vec::new();
    for (index, action) in actions.iter().enumerate() {
        if state.desktop_control_epoch.load(Ordering::SeqCst) != epoch {
            return Err("The action plan was stopped by the emergency stop.".to_owned());
        }

        let mut guard = state
            .desktop_controller
            .lock()
            .map_err(|_| "The desktop-control manager is unavailable.".to_owned())?;
        if state.desktop_control_epoch.load(Ordering::SeqCst) != epoch {
            return Err("The action plan was stopped by the emergency stop.".to_owned());
        }
        if guard.is_none() {
            return Err(
                "Enable desktop control and approve the Linux permission dialog first.".to_owned(),
            );
        }
        match action {
            ApprovedDesktopAction::OpenApp { app } => {
                drop(guard);
                open_allowed_app(app)?;
                action_notes.push(format!("Opened app: {app}"));
                continue;
            }
            ApprovedDesktopAction::RunCommand { command } => {
                drop(guard);
                action_notes.push(run_safe_command(command)?);
                continue;
            }
            _ => {}
        }

        let controller = guard.as_mut().ok_or_else(|| {
            "Enable desktop control and approve the Linux permission dialog first.".to_owned()
        })?;

        let result = match action {
            ApprovedDesktopAction::OpenApp { .. }
            | ApprovedDesktopAction::RunCommand { .. } => unreachable!(),
            ApprovedDesktopAction::Move { x, y } => {
                if !(0..=20000).contains(x) || !(0..=20000).contains(y) {
                    return Err(format!(
                        "Action {} has out-of-range pointer coordinates.",
                        index + 1
                    ));
                }
                controller.move_mouse(*x, *y, Coordinate::Abs)
            }
            ApprovedDesktopAction::Click { button } => {
                let button = match button.to_ascii_lowercase().as_str() {
                    "left" => Button::Left,
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => {
                        return Err(format!(
                            "Action {} uses an unsupported mouse button.",
                            index + 1
                        ))
                    }
                };
                controller.button(button, Direction::Click)
            }
            ApprovedDesktopAction::Scroll { direction, amount } => {
                if !(1..=12).contains(amount) {
                    return Err(format!(
                        "Action {} has an invalid scroll amount.",
                        index + 1
                    ));
                }
                let magnitude = amount.abs();
                let (distance, axis) = match direction.to_ascii_lowercase().as_str() {
                    "up" => (-magnitude, Axis::Vertical),
                    "down" => (magnitude, Axis::Vertical),
                    "left" => (-magnitude, Axis::Horizontal),
                    "right" => (magnitude, Axis::Horizontal),
                    _ => {
                        return Err(format!(
                            "Action {} has an unsupported scroll direction.",
                            index + 1
                        ))
                    }
                };
                controller.scroll(distance, axis)
            }
            ApprovedDesktopAction::Type { text } => {
                if text.chars().count() > 160 || text.contains('\0') {
                    return Err(format!(
                        "Action {} contains text that is too long or invalid (maximum 160 characters).",
                        index + 1
                    ));
                }
                controller.text(text)
            }
            ApprovedDesktopAction::Key { key } => {
                let key = enigo_key(key)?;
                controller.key(key, Direction::Click)
            }
        };

        result.map_err(|error| format!("Action {} failed: {error:?}", index + 1))?;
        drop(guard);

        // Yield between actions so an emergency stop can invalidate the remaining plan.
        if index + 1 < actions.len() {
            thread::sleep(Duration::from_millis(35));
        }
    }

    let summary = format!("Executed {} user-approved desktop actions.", actions.len());
    if action_notes.is_empty() {
        Ok(summary)
    } else {
        Ok(format!(
            "{summary}\n\n{}",
            action_notes.join("\n\n")
        ))
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Diagnostics {
    operating_system: String,
    desktop_environment: String,
    session_type: String,
    wayland_available: bool,
    xdg_portal_available: bool,
    pipewire_available: bool,
    opencode_installed: bool,
    opencode_version: Option<String>,
    opencode_server_reachable: bool,
    opencode_server_owned: bool,
    opencode_session_connected: bool,
}

fn executable_in_path(executable: &str) -> bool {
    let Some(path_value) = env::var_os("PATH") else {
        return false;
    };

    env::split_paths(&path_value)
        .map(|directory| directory.join(executable))
        .any(|candidate: PathBuf| candidate.is_file())
}

fn command_version(executable: &str) -> Option<String> {
    if !executable_in_path(executable) {
        return None;
    }

    let output = Command::new(executable).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }

    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let version = if stdout.is_empty() { stderr } else { stdout };

    if version.is_empty() {
        Some("Installed (version unavailable)".to_owned())
    } else {
        Some(version.chars().take(120).collect())
    }
}

fn opencode_server_is_reachable() -> bool {
    let address = SocketAddr::from(([127, 0, 0, 1], OPENCODE_PORT));
    TcpStream::connect_timeout(&address, Duration::from_millis(180)).is_ok()
}

fn portal_is_available() -> bool {
    Command::new("busctl")
        .args(["--user", "status", "org.freedesktop.portal.Desktop"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|status| status.success())
        .unwrap_or(false)
}

#[tauri::command]
fn get_diagnostics(state: State<'_, AppState>) -> Diagnostics {
    let session_type = if env::var_os("WAYLAND_DISPLAY").is_some() {
        "wayland".to_owned()
    } else if env::var_os("DISPLAY").is_some() {
        "x11".to_owned()
    } else {
        env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_owned())
    };
    let wayland_available = env::var_os("WAYLAND_DISPLAY").is_some();
    let opencode_version = command_version("opencode");
    let opencode_server_owned = state.owned_server_is_running();
    let opencode_session_connected = state
        .opencode_session_id
        .lock()
        .map(|session| session.is_some())
        .unwrap_or(false);

    Diagnostics {
        operating_system: env::consts::OS.to_owned(),
        desktop_environment: env::var("XDG_CURRENT_DESKTOP")
            .or_else(|_| env::var("DESKTOP_SESSION"))
            .unwrap_or_else(|_| "Unknown".to_owned()),
        session_type,
        wayland_available,
        xdg_portal_available: portal_is_available(),
        pipewire_available: env::var_os("XDG_RUNTIME_DIR")
            .map(|runtime| PathBuf::from(runtime).join("pipewire-0").exists())
            .unwrap_or(false),
        opencode_installed: opencode_version.is_some(),
        opencode_version,
        opencode_server_reachable: opencode_server_is_reachable(),
        opencode_server_owned,
        opencode_session_connected,
    }
}

#[tauri::command]
fn start_opencode_server(state: State<'_, AppState>) -> Result<String, String> {
    if opencode_server_is_reachable() {
        return Ok(format!(
            "An OpenCode server is already reachable at http://{OPENCODE_HOST}:{OPENCODE_PORT}. It was not started by this app, so Comfortable Agent will not stop it."
        ));
    }

    let version = command_version("opencode").ok_or_else(|| {
        "OpenCode was not found in PATH. Install OpenCode first, then refresh diagnostics."
            .to_owned()
    })?;

    let port = OPENCODE_PORT.to_string();
    let child = Command::new("opencode")
        .args([
            "serve",
            "--hostname",
            OPENCODE_HOST,
            "--port",
            port.as_str(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|error| format!("Could not start OpenCode: {error}"))?;

    let child_id = child.id();
    {
        let mut guard = state
            .owned_opencode
            .lock()
            .map_err(|_| "The OpenCode process manager is unavailable.".to_owned())?;

        if let Some(mut previous) = guard.take() {
            let _ = previous.kill();
            let _ = previous.wait();
        }
        *guard = Some(child);
    }

    for _ in 0..30 {
        if opencode_server_is_reachable() {
            return Ok(format!(
                "OpenCode {version} is reachable at http://{OPENCODE_HOST}:{OPENCODE_PORT} (process {child_id})."
            ));
        }
        thread::sleep(Duration::from_millis(100));
    }

    state.stop_owned_server();
    Err("OpenCode did not become reachable on 127.0.0.1:4096. Check that it starts correctly from a terminal.".to_owned())
}

#[tauri::command]
fn stop_opencode_server(state: State<'_, AppState>) -> Result<String, String> {
    state.stop_live_observer();
    let mut guard = state
        .owned_opencode
        .lock()
        .map_err(|_| "The OpenCode process manager is unavailable.".to_owned())?;

    match guard.take() {
        Some(mut child) => {
            let _ = child.kill();
            let _ = child.wait();
            if let Ok(mut session) = state.opencode_session_id.lock() {
                session.take();
            }
            Ok("Stopped the OpenCode process started by Comfortable Agent.".to_owned())
        }
        None => Ok(
            "Comfortable Agent did not start this OpenCode server, so it was left untouched."
                .to_owned(),
        ),
    }
}

fn opencode_base_url() -> String {
    format!("http://{OPENCODE_HOST}:{OPENCODE_PORT}/api")
}

fn build_opencode_client(timeout: Duration) -> Result<Client, String> {
    Client::builder()
        .connect_timeout(Duration::from_secs(3))
        .timeout(timeout)
        .build()
        .map_err(|error| format!("Could not create the OpenCode HTTP client: {error}"))
}

fn describe_api_error(response: Response) -> String {
    let status = response.status();
    let body = response.text().unwrap_or_default();
    if body.trim().is_empty() {
        format!("OpenCode API returned HTTP {status}.")
    } else {
        format!(
            "OpenCode API returned HTTP {status}: {}",
            body.chars().take(900).collect::<String>()
        )
    }
}

fn latest_assistant_text(messages: &Value) -> Option<String> {
    let items = messages
        .as_array()
        .or_else(|| messages.get("data").and_then(Value::as_array))
        .or_else(|| messages.get("items").and_then(Value::as_array))
        .or_else(|| messages.get("messages").and_then(Value::as_array))?;

    for item in items {
        let info = item.get("info").unwrap_or(item);
        if info.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }

        if let Some(error) = info
            .get("error")
            .and_then(|value| value.get("message"))
            .and_then(Value::as_str)
        {
            return Some(format!("The agent reported an error: {error}"));
        }

        let parts = item
            .get("parts")
            .or_else(|| info.get("content"))
            .and_then(Value::as_array);

        if let Some(parts) = parts {
            let text = parts
                .iter()
                .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<Vec<_>>()
                .join("\n\n");

            if !text.trim().is_empty() {
                return Some(text);
            }
        }

        if let Some(text) = info.get("text").and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return Some(text.to_owned());
            }
        }
    }

    None
}

#[tauri::command]
fn connect_agent_session(state: State<'_, AppState>) -> Result<String, String> {
    if !opencode_server_is_reachable() {
        return Err("OpenCode is not reachable yet. Start or connect the server first.".to_owned());
    }

    let client = build_opencode_client(Duration::from_secs(10))?;
    let info_response = client
        .get(format!("{}/info", opencode_base_url()))
        .send()
        .map_err(|error| format!("Could not reach the OpenCode API: {error}"))?;

    if !info_response.status().is_success() {
        return Err(describe_api_error(info_response));
    }

    let mut session_guard = state
        .opencode_session_id
        .lock()
        .map_err(|_| "The OpenCode session manager is unavailable.".to_owned())?;

    if let Some(existing_id) = session_guard.clone() {
        if let Ok(response) = client
            .get(format!("{}/session/{}", opencode_base_url(), existing_id))
            .send()
        {
            if response.status().is_success() {
                return Ok(format!("Connected to OpenCode session {existing_id}."));
            }
        }
        session_guard.take();
    }

    let response = client
        .post(format!("{}/session", opencode_base_url()))
        .json(&json!({ "title": "Comfortable Agent" }))
        .send()
        .map_err(|error| format!("Could not create an OpenCode session: {error}"))?;

    if !response.status().is_success() {
        return Err(describe_api_error(response));
    }

    let payload: Value = response
        .json()
        .map_err(|error| format!("OpenCode returned an unreadable session response: {error}"))?;

    let session_data = payload.get("data").unwrap_or(&payload);
    let session_id = session_data
        .get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| "OpenCode did not return a session ID.".to_owned())?
        .to_owned();

    *session_guard = Some(session_id.clone());
    Ok(format!("Connected to OpenCode. Session: {session_id}"))
}

#[tauri::command]
fn send_agent_message(
    prompt: String,
    screenshot_data_url: Option<String>,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let prompt = prompt.trim();
    if prompt.is_empty() {
        return Err("Write a task before sending it.".to_owned());
    }
    if prompt.chars().count() > 12_000 {
        return Err("The task is too long. Keep it under 12,000 characters.".to_owned());
    }

    let session_id = state
        .opencode_session_id
        .lock()
        .map_err(|_| "The OpenCode session manager is unavailable.".to_owned())?
        .clone()
        .ok_or_else(|| "Connect OpenCode before sending a task.".to_owned())?;

    let client = build_opencode_client(Duration::from_secs(600))?;
    let action_protocol = "Safety boundary: Do not help locate, access, compare, or use weapons, drugs, dangerous substances, intoxicants, gambling or betting services, or dangerous challenges/stunts. Do not help bypass age limits, safety rules, identity checks, laws, or adult supervision. If asked, refuse briefly and offer safe, general information. Never enter passwords or sensitive credentials. Desktop interaction protocol: Propose one <COMFORTABLE_ACTIONS> JSON block of at most 20 actions for user review. Supported: open_app (files, browser, terminal); run_command using only these exact commands: pwd, ls, ls -la, whoami, uname -a, df -h, free -h, date, git --version, cargo --version, rustc --version, node --version, npm --version, python3 --version, opencode --version; move; click (left/right/middle); type (maximum 160 characters); key (enter, tab, escape, backspace, delete, space, up, down, left, right, home, end, pageup, pagedown); scroll (up/down/left/right, amount 1-12). Use run_command for commands; never type shell commands into a terminal. Never propose arbitrary shell commands, scripts, sudo, command chaining, password entry, payment, purchases, account changes, or destructive actions. The user must approve the exact plan before any input is sent. Never claim an action has happened before approval.";
    let mut payload = json!({
        "text": format!("{prompt}\n\n{action_protocol}")
    });

    if let Some(image) = screenshot_data_url {
        if image.len() > 14 * 1024 * 1024 {
            return Err("The captured screen image is too large to attach.".to_owned());
        }
        if !(image.starts_with("data:image/jpeg;base64,")
            || image.starts_with("data:image/png;base64,"))
        {
            return Err("The screen attachment must be a JPEG or PNG data URL.".to_owned());
        }

        payload["files"] = json!([{
            "uri": image,
            "name": "current-desktop-view.jpg",
            "description": "A current desktop frame captured after the user approved screen sharing."
        }]);
    }

    let prompt_response = client
        .post(format!(
            "{}/session/{}/prompt",
            opencode_base_url(),
            session_id
        ))
        .json(&payload)
        .send()
        .map_err(|error| format!("Could not send the task to OpenCode: {error}"))?;

    if !prompt_response.status().is_success() {
        return Err(describe_api_error(prompt_response));
    }

    let wait_response = client
        .post(format!(
            "{}/experimental/session/{}/wait",
            opencode_base_url(),
            session_id
        ))
        .send()
        .map_err(|error| {
            format!("The task was queued, but waiting for the agent failed: {error}")
        })?;

    if !wait_response.status().is_success() {
        return Err(describe_api_error(wait_response));
    }

    let messages_response = client
        .get(format!(
            "{}/session/{}/message?limit=30&order=desc",
            opencode_base_url(),
            session_id
        ))
        .send()
        .map_err(|error| {
            format!("The agent finished, but its reply could not be loaded: {error}")
        })?;

    if !messages_response.status().is_success() {
        return Err(describe_api_error(messages_response));
    }

    let messages: Value = messages_response
        .json()
        .map_err(|error| format!("OpenCode returned an unreadable message list: {error}"))?;

    latest_assistant_text(&messages).ok_or_else(|| {
        "The agent finished, but no text reply was returned. Check the OpenCode session for details."
            .to_owned()
    })
}

#[tauri::command]
fn start_screen_capture(app: AppHandle, state: State<'_, AppState>) -> Result<String, String> {
    let mut guard = state
        .screen_capture
        .lock()
        .map_err(|_| "The screen capture process manager is unavailable.".to_owned())?;

    if let Some(mut previous) = guard.take() {
        match previous.try_wait() {
            Ok(None) => {
                *guard = Some(previous);
                return Err("Screen sharing is already active.".to_owned());
            }
            Ok(Some(_)) => {}
            Err(error) => {
                return Err(format!(
                    "Could not inspect the previous capture process: {error}"
                ));
            }
        }
    }

    let executable = env::current_exe()
        .map_err(|error| format!("Could not locate the application executable: {error}"))?;

    let mut child = Command::new(executable)
        .arg("--screen-capture-worker")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("Could not start the screen capture worker: {error}"))?;

    let stdout = match child.stdout.take() {
        Some(stdout) => stdout,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            return Err("The capture worker did not provide a frame stream.".to_owned());
        }
    };
    let stderr = child.stderr.take();
    let process_id = child.id();
    *guard = Some(child);
    drop(guard);

    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut length_bytes = [0_u8; 4];
            if reader.read_exact(&mut length_bytes).is_err() {
                break;
            }

            let frame_length = u32::from_le_bytes(length_bytes) as usize;
            if frame_length == 0 || frame_length > 24 * 1024 * 1024 {
                let _ = app.emit(
                    "screen-error",
                    "The screen capture worker sent an invalid frame.",
                );
                break;
            }

            let mut jpeg = vec![0_u8; frame_length];
            if reader.read_exact(&mut jpeg).is_err() {
                break;
            }

            if let Some(state) = app.try_state::<AppState>() {
                if let Ok(mut latest) = state.latest_screen_frame.lock() {
                    *latest = Some(jpeg.clone());
                    state.screen_frame_sequence.fetch_add(1, Ordering::SeqCst);
                }
            }

            let data_url = format!("data:image/jpeg;base64,{}", BASE64.encode(jpeg));
            if app.emit("screen-frame", data_url).is_err() {
                break;
            }
        }

        if let Some(stderr) = stderr {
            let mut error_output = String::new();
            let mut error_reader = BufReader::new(stderr);
            let _ = error_reader.read_to_string(&mut error_output);
            let message = error_output
                .lines()
                .filter(|line| !line.trim().is_empty())
                .last()
                .unwrap_or_default()
                .to_owned();
            if !message.is_empty() {
                let _ = app.emit("screen-error", message);
            }
        }

        let _ = app.emit("screen-ended", ());
    });

    Ok(format!(
        "Screen sharing requested. Approve the source in the system dialog (worker {process_id})."
    ))
}

#[tauri::command]
fn start_live_observation(
    app: AppHandle,
    objective: String,
    state: State<'_, AppState>,
) -> Result<String, String> {
    let objective = objective.trim().to_owned();
    if objective.is_empty() {
        return Err(
            "Describe what the agent should observe before starting the live feed.".to_owned(),
        );
    }
    if objective.chars().count() > 2_000 {
        return Err("The observation goal must be 2,000 characters or fewer.".to_owned());
    }

    let capture_running = state
        .screen_capture
        .lock()
        .map_err(|_| "The screen capture process manager is unavailable.".to_owned())?
        .as_mut()
        .map(|child| matches!(child.try_wait(), Ok(None)))
        .unwrap_or(false);
    if !capture_running {
        return Err(
            "Start screen sharing and approve it before sending a live feed to the agent."
                .to_owned(),
        );
    }

    let session_id = state
        .opencode_session_id
        .lock()
        .map_err(|_| "The OpenCode session manager is unavailable.".to_owned())?
        .clone()
        .ok_or_else(|| "Connect OpenCode before starting live observation.".to_owned())?;

    let mut observer_guard = state
        .live_observer
        .lock()
        .map_err(|_| "The live observation manager is unavailable.".to_owned())?;
    if observer_guard
        .as_ref()
        .is_some_and(|running| running.load(Ordering::SeqCst))
    {
        return Err("The live feed is already connected to the agent.".to_owned());
    }

    let running = Arc::new(AtomicBool::new(true));
    *observer_guard = Some(running.clone());
    drop(observer_guard);

    let worker_app = app.clone();
    thread::spawn(move || {
        let client = match build_opencode_client(Duration::from_secs(120)) {
            Ok(client) => client,
            Err(error) => {
                let _ = worker_app.emit("observation-error", error);
                if let Some(state) = worker_app.try_state::<AppState>() {
                    state.stop_live_observer_if_current(&running);
                }
                return;
            }
        };

        let mut last_sequence = 0_u64;
        let mut last_forwarded_at: Option<Instant> = None;
        while running.load(Ordering::SeqCst) {
            let (sequence, frame) = match worker_app.try_state::<AppState>() {
                Some(state) => {
                    let sequence = state.screen_frame_sequence.load(Ordering::SeqCst);
                    let frame = state
                        .latest_screen_frame
                        .lock()
                        .ok()
                        .and_then(|value| value.clone());
                    (sequence, frame)
                }
                None => break,
            };

            let Some(frame) = frame.filter(|_| sequence > last_sequence) else {
                thread::sleep(Duration::from_millis(100));
                continue;
            };

            if last_forwarded_at.is_some_and(|last| last.elapsed() < Duration::from_millis(500)) {
                thread::sleep(Duration::from_millis(100));
                continue;
            }

            last_sequence = sequence;
            last_forwarded_at = Some(Instant::now());
            let data_url = format!("data:image/jpeg;base64,{}", BASE64.encode(frame));
            let prompt_text = format!(
                "You are receiving a continuing live desktop observation feed from the user's actively shared PipeWire stream.\n\nObservation goal: {objective}\n\nCompare this frame with earlier frames and report meaningful changes. Safety boundary: Do not help locate, access, compare, or use weapons, drugs, dangerous substances, intoxicants, gambling, or dangerous challenges. Do not bypass age limits, safety rules, identity checks, laws, or adult supervision. Never enter passwords or sensitive credentials. If desktop interaction is explicitly requested, propose one <COMFORTABLE_ACTIONS> JSON block (maximum 20 items). Supported actions: open_app (files, browser, terminal); run_command limited to exact built-in commands (pwd, ls, ls -la, whoami, uname -a, df -h, free -h, date, git --version, cargo --version, rustc --version, node --version, npm --version, python3 --version, opencode --version); move; click; type (max 160 characters); key; scroll (max 12 steps). Do not type shell commands into a terminal. Do not propose arbitrary shell commands, scripts, sudo, command chaining, password entry, payments, purchases, account changes, or destructive actions. The user must approve the exact plan before execution. Never claim an action was performed. If nothing relevant changed, reply with exactly [NO_CHANGE]."
            );
                "You are receiving a continuing live desktop observation feed. This is the newest frame from the user's actively shared PipeWire stream; intermediate frames may be skipped so you always receive the freshest available view.\n\nObservation goal: {objective}\n\nUse the conversation history to compare this frame with earlier frames. Report only meaningful changes or important findings. Safety boundary: Do not help locate, access, compare, or use weapons, drugs, dangerous substances, intoxicants, gambling or betting services, or dangerous challenges/stunts. Do not help bypass age limits, safety rules, identity checks, laws, or adult supervision. If asked, refuse briefly and offer safe, general information. Never enter passwords or sensitive credentials. If nothing relevant changed, reply with exactly [NO_CHANGE]. If the observation goal explicitly asks for a desktop interaction, propose a short action plan using exactly one <COMFORTABLE_ACTIONS>[{{\"type\":\"move\",\"x\":500,\"y\":300}},{{\"type\":\"click\",\"button\":\"left\"}}]</COMFORTABLE_ACTIONS> marker block, with at most 20 actions. Supported types: move, click (left/right/middle), type (max 160 characters), key (enter, tab, escape, backspace, delete, space, up, down, left, right, home, end, pageup, pagedown), scroll (up/down/left/right, amount 1-12). Never claim actions were performed. The app requires the user to approve each plan before sending input. Never propose password entry, payments, purchases, account changes, or destructive actions."
            );
            let payload = json!({
                "text": prompt_text,
                "files": [{
                    "uri": data_url,
                    "name": format!("live-desktop-frame-{sequence}.jpg"),
                    "description": "Latest frame sampled from the continuously running, user-approved PipeWire screen stream."
                }]
            });

            let result = (|| -> Result<Option<String>, String> {
                let response = client
                    .post(format!(
                        "{}/session/{}/prompt",
                        opencode_base_url(),
                        session_id
                    ))
                    .json(&payload)
                    .send()
                    .map_err(|error| {
                        format!("Could not forward a live frame to OpenCode: {error}")
                    })?;
                if !response.status().is_success() {
                    return Err(describe_api_error(response));
                }

                let wait = client
                    .post(format!(
                        "{}/experimental/session/{}/wait",
                        opencode_base_url(),
                        session_id
                    ))
                    .send()
                    .map_err(|error| format!("Could not wait for the live observation: {error}"))?;
                if !wait.status().is_success() {
                    return Err(describe_api_error(wait));
                }

                let messages = client
                    .get(format!(
                        "{}/session/{}/message?limit=10&order=desc",
                        opencode_base_url(),
                        session_id
                    ))
                    .send()
                    .map_err(|error| {
                        format!("Could not read the live observation result: {error}")
                    })?;
                if !messages.status().is_success() {
                    return Err(describe_api_error(messages));
                }
                let value: Value = messages.json().map_err(|error| {
                    format!("OpenCode returned unreadable observation data: {error}")
                })?;
                Ok(latest_assistant_text(&value))
            })();

            if !running.load(Ordering::SeqCst) {
                break;
            }

            match result {
                Ok(Some(text)) if !text.trim().is_empty() && text.trim() != "[NO_CHANGE]" => {
                    let _ = worker_app.emit("agent-observation", text);
                }
                Ok(_) => {}
                Err(error) => {
                    let _ = worker_app.emit("observation-error", error);
                    break;
                }
            }
        }

        if let Some(state) = worker_app.try_state::<AppState>() {
            state.stop_live_observer_if_current(&running);
        }
        let _ = worker_app.emit("observation-ended", ());
    });

    Ok("The live PipeWire feed is now being forwarded to the connected OpenCode agent. The agent receives the newest available frames as fast as its model can process them.".to_owned())
}

#[tauri::command]
fn stop_live_observation(state: State<'_, AppState>) -> Result<String, String> {
    state.stop_live_observer();
    Ok("Live observation has been stopped. Screen sharing remains active.".to_owned())
}

#[tauri::command]
fn stop_screen_capture(state: State<'_, AppState>) -> Result<String, String> {
    state.stop_live_observer();
    let mut guard = state
        .screen_capture
        .lock()
        .map_err(|_| "The screen capture process manager is unavailable.".to_owned())?;

    match guard.take() {
        Some(mut child) => {
            let _ = child.kill();
            let _ = child.wait();
            Ok("Screen sharing has been stopped.".to_owned())
        }
        None => Ok("No screen-sharing process is active.".to_owned()),
    }
}

pub fn run_screen_capture_worker() {
    screen_capture::run_worker();
}

pub fn run() {
    let app = tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            get_diagnostics,
            start_opencode_server,
            stop_opencode_server,
            connect_agent_session,
            send_agent_message,
            start_screen_capture,
            start_live_observation,
            stop_live_observation,
            stop_screen_capture,
            start_desktop_control,
            stop_desktop_control,
            execute_approved_actions
        ])
        .build(tauri::generate_context!())
        .expect("error while building Comfortable Agent");

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.stop_screen_capture();
                state.stop_desktop_control();
                state.stop_owned_server();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_assistant_text_from_wrapped_session_response() {
        let response = json!({
            "data": [
                {
                    "info": { "type": "assistant" },
                    "parts": [
                        { "type": "text", "text": "Desktop task completed." }
                    ]
                }
            ],
            "cursor": { "previous": null, "next": null }
        });

        assert_eq!(
            latest_assistant_text(&response).as_deref(),
            Some("Desktop task completed.")
        );
    }

    #[test]
    fn safe_command_allowlist_rejects_shell_syntax_and_unlisted_commands() {
        assert!(safe_command_parts("pwd").is_some());
        assert!(safe_command_parts("ls -la").is_some());
        assert!(safe_command_parts("sudo apt install anything").is_none());
        assert!(safe_command_parts("rm -rf /").is_none());
        assert!(safe_command_parts("ls; whoami").is_none());
        assert!(safe_command_parts("bash -c id").is_none());
    }

    #[test]
    fn ignores_user_messages_when_extracting_assistant_text() {
        let response = json!({
            "data": [
                {
                    "info": { "type": "user" },
                    "parts": [{ "type": "text", "text": "Open the browser." }]
                }
            ],
            "cursor": { "previous": null, "next": null }
        });

        assert_eq!(latest_assistant_text(&response), None);
    }
}
