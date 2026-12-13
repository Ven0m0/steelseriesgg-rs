//! `ssgg-gui`: the profile editor in a native window (feature `desktop`).
//!
//! The editor and its lighting API come from `steelseries_gg::gui`; this binary runs that server on an ephemeral
//! loopback port and points a Tauri window at it: WebView2 on Windows, WebKitGTK on Linux (GTK picks Wayland
//! itself). Closing the window hides it to the tray icon; "Quit" in the tray menu ends the program. With `--tray`
//! (what autostart passes) the window starts hidden and the tray icon opens it.

// A console window would sit next to the app when launched from a shortcut.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::{Context, Result};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tracing::{error, info};

use steelseries_gg::config::Config;
use steelseries_gg::devices::DeviceManager;
use steelseries_gg::gui::{open_first_headset, open_first_keyboard, open_first_mouse, serve_until};

/// The page, or a `blob:` URL the page made itself (the "Save a copy" download). Anything else stays out of a
/// window that holds the live-lighting token.
fn is_own_origin(uri: &str, origin: &str) -> bool {
    let uri = uri.strip_prefix("blob:").unwrap_or(uri);
    uri.strip_prefix(origin)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '?', '#']))
}

/// The editor server: the sender that stops it and its task.
type RunningServer = (tokio::sync::oneshot::Sender<()>, tokio::task::JoinHandle<()>);

/// How long closing the window waits for the server to stop a running effect and close its connections.
const SERVER_STOP: Duration = Duration::from_secs(3);

/// Show the editor window again and give it focus; a window that is already open just gets focus.
fn show_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Err(e) = window
            .show()
            .and_then(|()| window.unminimize())
            .and_then(|()| window.set_focus())
        {
            error!("could not show the editor window: {e}");
        }
    }
}

/// The tray icon: a left click or "Open window" shows the editor again, "Quit" ends the program. Closing the window
/// only hides it, so a running lighting effect keeps going until "Quit".
fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open window", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::new()
        .tooltip("ssgg (effects keep running while the window is hidden)")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => show_window(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

fn main() -> Result<()> {
    // shortcut: a windowed Windows build has no console, so start-up failures reach only this subscriber's
    // output, which nobody sees; add a native error dialog if that proves a problem.
    tracing::subscriber::set_global_default(tracing_subscriber::FmtSubscriber::new())
        .context("could not install the log subscriber")?;

    // Tauri owns the main thread (GTK requires it), so no `#[tokio::main]`.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .context("could not start the async runtime")?;

    let mut manager = DeviceManager::new().context("could not enumerate devices")?;
    if let Ok(config) = Config::load() {
        manager.set_device_override(config.device);
    }

    let listener = runtime
        .block_on(tokio::net::TcpListener::bind(("127.0.0.1", 0)))
        .context("could not bind a loopback port")?;
    let port = listener.local_addr()?.port();
    // The stop signal and the server task, set once `setup` has started the server (first instance only).
    let running: Arc<Mutex<Option<RunningServer>>> = Arc::new(Mutex::new(None));
    let running_setup = running.clone();
    let handle = runtime.handle().clone();
    let origin = format!("http://127.0.0.1:{port}");
    info!("editor at {origin}");

    let start_hidden = std::env::args().any(|arg| arg == "--tray");
    let tray_ready = Arc::new(AtomicBool::new(false));
    let tray_ready_close = tray_ready.clone();
    let page = origin.parse().context("the editor address is not a URL")?;
    let app = tauri::Builder::default()
        // Registered first, as the plugin requires: a second launch ends here, before `setup` opens any device, and
        // brings the first instance's window back.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| show_window(app)))
        .setup(move |app| {
            // The devices are opened here, not before the builder: `open_first_keyboard` writes to the keyboard, and a
            // second instance must not get that far.
            let keyboard = open_first_keyboard(&manager);
            let headset = open_first_headset(&manager);
            let mouse = open_first_mouse(&manager);
            let (close, closed) = tokio::sync::oneshot::channel::<()>();
            let server = handle.spawn(async move {
                // A dropped sender also means the window is gone.
                let shutdown = async move { closed.await.unwrap_or_default() };
                if let Err(e) = serve_until(listener, keyboard, headset, mouse, shutdown).await {
                    error!("editor server stopped: {e}");
                }
            });
            *running_setup.lock().unwrap_or_else(PoisonError::into_inner) = Some((close, server));
            // The page gets no Tauri IPC (see `capabilities/default.json`); it talks to the server over HTTP.
            WebviewWindowBuilder::new(app, "main", WebviewUrl::External(page))
                .title("ssgg")
                .visible(!start_hidden)
                .inner_size(1400.0, 900.0)
                .on_navigation(move |url| is_own_origin(url.as_str(), &origin))
                .on_new_window(|_, _| NewWindowResponse::Deny)
                // Devtools are on in debug builds; they would show the token.
                .devtools(false)
                .build()?;

            // A missing tray (the appindicator library panics inside its loader; a desktop without a tray area shows
            // nothing) must not leave a window that cannot be reopened, so then closing the window quits.
            match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build_tray(app))) {
                Ok(Ok(())) => tray_ready.store(true, Ordering::SeqCst),
                Ok(Err(e)) => error!("no tray icon, closing the window will quit: {e}"),
                Err(_) => error!("no tray icon (the appindicator library did not load), closing the window will quit"),
            }
            // Without a tray nothing could open a hidden window.
            if start_hidden && !tray_ready.load(Ordering::SeqCst) {
                show_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && tray_ready_close.load(Ordering::SeqCst)
            {
                api.prevent_close();
                if let Err(e) = window.hide() {
                    error!("could not hide the editor window: {e}");
                }
            }
        })
        .build(tauri::generate_context!())
        .context("could not start the window toolkit")?;

    app.run_return(|_, _| {});

    // Stop the server: it stops a running effect and saves its last frame. Then drop the keyboard handle with the
    // remaining tasks; the HID writes in flight are short.
    let started = running.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some((close, server)) = started {
        if close.send(()).is_err() {
            error!("the editor server had already stopped");
        }
        match runtime.block_on(tokio::time::timeout(SERVER_STOP, server)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => error!("the editor server task failed: {e}"),
            Err(_) => error!("the editor server did not stop within {SERVER_STOP:?}"),
        }
    }
    runtime.shutdown_timeout(Duration::from_secs(2));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::is_own_origin;

    const ORIGIN: &str = "http://127.0.0.1:8765";

    #[test]
    fn only_the_own_origin_and_its_blobs_are_allowed() {
        assert!(is_own_origin("http://127.0.0.1:8765/", ORIGIN));
        assert!(is_own_origin("http://127.0.0.1:8765", ORIGIN));
        assert!(is_own_origin("http://127.0.0.1:8765/api/status?x=1", ORIGIN));
        assert!(is_own_origin("blob:http://127.0.0.1:8765/1b2c", ORIGIN));

        assert!(!is_own_origin("http://127.0.0.1:87650/", ORIGIN));
        assert!(!is_own_origin("http://127.0.0.1:8765.evil.example/", ORIGIN));
        assert!(!is_own_origin("http://127.0.0.1:8765@evil.example/", ORIGIN));
        assert!(!is_own_origin("https://example.com/", ORIGIN));
        assert!(!is_own_origin("blob:https://example.com/1b2c", ORIGIN));
        assert!(!is_own_origin("file:///etc/passwd", ORIGIN));
    }
}
