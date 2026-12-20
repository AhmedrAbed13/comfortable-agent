use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use reqwest::blocking::{Client, Response};
use serde::Serialize;
use serde_json::{json, Value};
use std::{
    env,
    io::{BufReader, Read},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::Mutex,
    thread,
    time::Duration,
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
}

impl AppState {
    fn stop_screen_capture(&self) {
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
    let session_type = env::var("XDG_SESSION_TYPE").unwrap_or_else(|_| "unknown".to_owned());
    let wayland_available = env::var_os("WAYLAND_DISPLAY").is_some();
    let opencode_version = command_version("opencode");
    let opencode_server_owned = state.owned_server_is_running();
    let opencode_session_connected = state.opencode_session_id.lock().map(|session| session.is_some()).unwrap_or(false);

    Diagnostics {
        operating_system: env::consts::OS.to_owned(),
        desktop_environment: env::var("XDG_CURRENT_DESKTOP")
            .or_else(|_| env::var("DESKTOP_SESSION"))
            .unwrap_or_else(|_| "Unknown".to_owned()),
        session_type,
        wayland_available,
        xdg_portal_available: portal_is_available(),
        pipewire_available: executable_in_path("pipewire"),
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
    let mut guard = state
        .owned_opencode
        .lock()
        .map_err(|_| "The OpenCode process manager is unavailable.".to_owned())?;

    match guard.take() {
        Some(mut child) => {
            let _ = child.kill();
            let _ = child.wait();
            if let Ok(mut session) = state.opencode_session_id.lock() { session.take(); }
            Ok("Stopped the OpenCode process started by Comfortable Agent.".to_owned())
        }
        None => Ok(
            "Comfortable Agent did not start this OpenCode server, so it was left untouched."
                .to_owned(),
        ),
    }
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
fn stop_screen_capture(state: State<'_, AppState>) -> Result<String, String> {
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
            start_screen_capture,
            stop_screen_capture
        ])
        .build(tauri::generate_context!())
        .expect("error while building Comfortable Agent");

    app.run(|app_handle, event| {
        if matches!(event, RunEvent::Exit) {
            if let Some(state) = app_handle.try_state::<AppState>() {
                state.stop_screen_capture();
                state.stop_owned_server();
            }
        }
    });
}
