//! Whether `ssgg daemon` and SteelSeries GG are running, and starting the daemon from the OLED tab. Only a running
//! daemon applies `[oled]` from `config.toml`, so the tab shows its state and offers a start.

use std::process::{Command, Stdio};
use std::sync::Arc;

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use sysinfo::{ProcessesToUpdate, System};

use super::{GuiState, authorized, error_response, ssgg_exe};

/// The process is `ssgg daemon` (`ssgg`, `ssgg.exe` or a renamed release asset such as `ssgg-windows-x86_64-v3`),
/// not `ssgg-gui`. `args` starts with the program itself.
fn is_daemon_process(name: &str, args: &[String]) -> bool {
    let stem = name.strip_suffix(".exe").unwrap_or(name);
    stem.starts_with("ssgg") && !stem.starts_with("ssgg-gui") && args.iter().skip(1).any(|arg| arg == "daemon")
}

/// `sysinfo` may report an empty command line for a process of another session or an elevated one, so such a daemon
/// reads as not running and a second can be started; there is no lock in the daemon itself.
fn daemon_running() -> bool {
    let Ok(mut system) = System::new() else {
        return false;
    };
    system.refresh_processes(ProcessesToUpdate::All, true);
    system.processes().values().any(|process| {
        let args: Vec<String> = process.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect();
        is_daemon_process(&process.name().to_string_lossy(), &args)
    })
}

/// `(daemon_running, gg_running)` for `/api/status`.
pub(super) async fn running_flags() -> (bool, bool) {
    tokio::task::spawn_blocking(|| (daemon_running(), crate::gg_engine_running()))
        .await
        .unwrap_or_default()
}

/// Start `ssgg daemon` detached: it outlives the GUI and is not tracked here.
pub(super) async fn start(State(state): State<Arc<GuiState>>, headers: HeaderMap) -> Response {
    if !authorized(&state, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let outcome = tokio::task::spawn_blocking(|| {
        if daemon_running() {
            return Err("the daemon is already running".to_string());
        }
        let exe = ssgg_exe().ok_or_else(|| "could not find the ssgg program next to the editor".to_string())?;
        let mut command = Command::new(exe);
        command
            .arg("daemon")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt as _;
            // CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP: no console, and closing the editor's does not reach it.
            command.creation_flags(0x0800_0000 | 0x0000_0200);
        }
        let mut child = command
            .spawn()
            .map_err(|e| format!("could not start the daemon: {e}"))?;
        // Reaps the child if it exits while the editor runs; nothing else waits for it.
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    })
    .await;
    match outcome {
        Ok(Ok(())) => Json(serde_json::json!({ "started": true })).into_response(),
        Ok(Err(message)) => error_response(StatusCode::CONFLICT, message),
        Err(e) => error_response(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::is_daemon_process;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|a| (*a).to_string()).collect()
    }

    #[test]
    fn matches_the_daemon_under_any_release_name() {
        assert!(is_daemon_process("ssgg.exe", &args(&["ssgg.exe", "daemon"])));
        assert!(is_daemon_process("ssgg", &args(&["/usr/bin/ssgg", "daemon"])));
        assert!(is_daemon_process("ssgg-windows-x86_64-v3.exe", &args(&["x", "daemon"])));
    }

    #[test]
    fn ignores_the_editor_and_other_commands() {
        assert!(!is_daemon_process("ssgg-gui.exe", &args(&["ssgg-gui.exe", "daemon"])));
        assert!(!is_daemon_process("ssgg.exe", &args(&["ssgg.exe", "stats"])));
        assert!(!is_daemon_process("ssgg.exe", &args(&["daemon"])));
        assert!(!is_daemon_process("other.exe", &args(&["other.exe", "daemon"])));
    }
}
