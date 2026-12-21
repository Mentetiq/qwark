//! Qwark desktop companion.
//!
//! At rest Qwark is its tray icon on the Windows taskbar (promoted out of the
//! overflow on Windows 11) and the window is hidden. Clicking the icon, pressing
//! Ctrl+Alt+Q or launching Qwark again opens a frameless, transparent flyout
//! directly above that icon: the chat panel, or a small notice bubble for a due
//! reminder. Settings and first-run onboarding open as centred RustonOS-style
//! windows. Nothing listens on a network port: API calls go straight to the
//! in-process axum router through Tauri IPC, chat streams and notifications are
//! forwarded as Tauri events.
//!
//! The tray icon/menu, a single-instance wake mutex, the system-wide Ctrl+Alt+Q
//! hotkey and the tray-rect lookup that anchors the flyout are wired here too.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode, header};
use serde_json::{Value, json};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State};
use tokio::sync::mpsc;
use tower::ServiceExt;

use qwark::assistant::{self, ChatEvent};
use qwark::config::{AppPaths, Endpoints};
use qwark::models::ChatRequest;
use qwark::settings::Settings;
use qwark::state::{AppState, ServerEvent};
use qwark::{scheduler, secrets};

const MAIN_WINDOW: &str = "main";
/// Gap between a flyout (panel/notice) and the top of the taskbar, logical pixels.
const TRAY_GAP: f64 = 6.0;
/// Margin from the work-area corner when the tray rect is unknown.
const FALLBACK_MARGIN: f64 = 10.0;

/// Whether the shell currently keeps the window on the taskbar (and therefore in
/// Alt+Tab). Mirrors the last `set_skip_taskbar` call for diagnostics.
static IN_TASKBAR: AtomicBool = AtomicBool::new(false);

struct TauriState {
    app: AppState,
    router: Router,
    /// Running chat streams by id; the flag asks the orchestrator to stop at the
    /// next delta while keeping the partial answer.
    chats: Arc<Mutex<HashMap<String, Arc<AtomicBool>>>>,
}

// --------------------------------------------------------------- window modes

/// Shape of the one application window.
///
/// `Corner` is the resting state: the mascot lives as the tray icon on the
/// taskbar and the window is hidden. `Panel` and `Notice` open as a flyout
/// directly above that tray icon; `Settings` and `Onboarding` are centred.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WindowMode {
    Onboarding,
    Corner,
    Panel,
    Notice,
    Settings,
}

impl WindowMode {
    fn parse(text: &str) -> Option<Self> {
        match text {
            "onboarding" => Some(Self::Onboarding),
            "corner" => Some(Self::Corner),
            "panel" => Some(Self::Panel),
            "notice" => Some(Self::Notice),
            "settings" => Some(Self::Settings),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Onboarding => "onboarding",
            Self::Corner => "corner",
            Self::Panel => "panel",
            Self::Notice => "notice",
            Self::Settings => "settings",
        }
    }

    /// Nominal logical `(width, height)` and whether the window is centred.
    fn spec(self) -> (f64, f64, bool) {
        match self {
            Self::Corner => (0.0, 0.0, false),
            Self::Notice => (420.0, 116.0, false),
            Self::Panel => (440.0, 668.0, false),
            Self::Settings => (1108.0, 724.0, true),
            Self::Onboarding => (1024.0, 716.0, true),
        }
    }

    /// Panel, settings and onboarding take keyboard focus; a notice bubble must not.
    fn wants_focus(self) -> bool {
        matches!(self, Self::Panel | Self::Settings | Self::Onboarding)
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ModeReply {
    mode: &'static str,
    width: f64,
    height: f64,
    /// Horizontal centre of the flyout tail, in logical pixels from the window's left edge.
    tail_x: f64,
    /// True when the flyout is anchored to the tray icon / tray area.
    anchored: bool,
}

/// Logical `(x, y, width, height)` of a monitor's work area.
fn work_area_logical(monitor: Option<&tauri::Monitor>) -> (f64, f64, f64, f64) {
    if let Some(monitor) = monitor {
        let scale = monitor.scale_factor();
        let area = monitor.work_area();
        (
            area.position.x as f64 / scale,
            area.position.y as f64 / scale,
            area.size.width as f64 / scale,
            area.size.height as f64 / scale,
        )
    } else {
        (0.0, 0.0, 1920.0, 1080.0)
    }
}

/// Position for a flyout (panel or notice) directly above the tray icon.
/// Returns `(width, height, x, y, tail_x, anchored)` in logical pixels. The
/// tray sits on the primary monitor's taskbar, so the flyout follows the
/// primary monitor; when the icon rect is unavailable (for example the icon is
/// hidden somewhere the shell cannot report) it falls back to the bottom-right
/// of the work area with the tail near the tray corner.
fn flyout_geometry(
    app: &AppHandle,
    mode: WindowMode,
) -> tauri::Result<(f64, f64, f64, f64, f64, bool)> {
    let monitor = app.primary_monitor()?.or_else(|| {
        app.get_webview_window(MAIN_WINDOW)
            .and_then(|w| w.primary_monitor().ok().flatten())
    });
    let scale = monitor
        .as_ref()
        .map(tauri::Monitor::scale_factor)
        .unwrap_or(1.0);
    let (area_x, area_y, area_w, area_h) = work_area_logical(monitor.as_ref());
    let (width, height, _) = mode.spec();
    let width = width.min((area_w - 12.0).max(200.0));
    let height = height.min((area_h - 8.0).max(80.0));
    let anchor = native::tray_anchor(scale);
    let (x, y, anchor_cx, anchored) = match anchor {
        Some(anchor) if anchor.cx >= area_x - 8.0 && anchor.cx <= area_x + area_w + 8.0 => {
            let min_x = area_x + 6.0;
            let max_x = (area_x + area_w - width - 6.0).max(min_x);
            let x = (anchor.cx - width / 2.0).clamp(min_x, max_x);
            let bottom = (anchor.top - TRAY_GAP).min(area_y + area_h);
            let y = (bottom - height).max(area_y + 4.0);
            (x.round(), y.round(), anchor.cx, true)
        }
        _ => {
            let x = area_x + area_w - width - FALLBACK_MARGIN;
            let y = area_y + area_h - height - FALLBACK_MARGIN;
            (x.round(), y.round(), x + width - 36.0, false)
        }
    };
    let tail_x = (anchor_cx - x).clamp(26.0, width - 26.0);
    Ok((width, height, x, y, tail_x, anchored))
}

/// Size, position, show or hide the one application window for a mode.
fn apply_window_mode(
    app: &AppHandle,
    window: &tauri::WebviewWindow,
    mode: WindowMode,
) -> tauri::Result<ModeReply> {
    if mode == WindowMode::Corner {
        // Resting state: the mascot is the tray icon, nothing floats on the desktop.
        let _ = window.hide();
        leave_taskbar(window);
        return Ok(ModeReply {
            mode: mode.as_str(),
            width: 0.0,
            height: 0.0,
            tail_x: 0.0,
            anchored: false,
        });
    }
    let (width, height, x, y, tail_x, anchored) =
        if matches!(mode, WindowMode::Panel | WindowMode::Notice) {
            flyout_geometry(app, mode)?
        } else {
            let monitor = window.current_monitor()?.or(window.primary_monitor()?);
            let (area_x, area_y, area_w, area_h) = work_area_logical(monitor.as_ref());
            let (width, height, _) = mode.spec();
            let width = width.min((area_w - 24.0).max(200.0));
            let height = height.min((area_h - 24.0).max(140.0));
            let x = area_x + (area_w - width) / 2.0;
            let y = area_y + (area_h - height) / 2.0;
            (width, height, x.round(), y.round(), 0.0, false)
        };
    // Position while still hidden/old first so the window never flashes at a stale spot.
    window.set_size(tauri::LogicalSize::new(width, height))?;
    window.set_position(tauri::LogicalPosition::new(x, y))?;
    window.set_always_on_top(true)?;
    // The notice bubble is a non-activating tool bubble; everything else that is
    // visible (panel, settings, onboarding) belongs on the taskbar and in Alt+Tab
    // while it is open, and leaves both again when the window hides or becomes a notice.
    if mode == WindowMode::Notice {
        leave_taskbar(window);
    } else {
        enter_taskbar(window);
    }
    window.show()?;
    let _ = window.unminimize();
    if mode.wants_focus() {
        let _ = window.set_focus();
    }
    Ok(ModeReply {
        mode: mode.as_str(),
        width,
        height,
        tail_x,
        anchored,
    })
}

/// Put the window on the taskbar, which is also what makes it reachable with
/// Alt+Tab on Windows (`ITaskbarList::AddTab`).
fn enter_taskbar(window: &tauri::WebviewWindow) {
    if !IN_TASKBAR.swap(true, Ordering::Relaxed) {
        let _ = window.set_skip_taskbar(false);
    }
}

/// Remove the taskbar button (and with it the Alt+Tab entry).
fn leave_taskbar(window: &tauri::WebviewWindow) {
    if IN_TASKBAR.swap(false, Ordering::Relaxed) {
        let _ = window.set_skip_taskbar(true);
    }
}

#[tauri::command]
fn qwark_set_mode(app: AppHandle, mode: String) -> Result<ModeReply, String> {
    let parsed = WindowMode::parse(&mode).ok_or_else(|| format!("unknown window mode: {mode}"))?;
    let window = app
        .get_webview_window(MAIN_WINDOW)
        .ok_or_else(|| "main window is missing".to_string())?;
    apply_window_mode(&app, &window, parsed).map_err(|err| err.to_string())
}

/// Native window state for diagnostics and the native smoke test.
#[tauri::command]
fn qwark_shell_state(app: AppHandle) -> Value {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return json!({ "visible": false });
    };
    let scale = window.scale_factor().unwrap_or(1.0);
    let size = window.inner_size().ok();
    let position = window.outer_position().ok();
    json!({
        "visible": window.is_visible().unwrap_or(false),
        "in_taskbar": IN_TASKBAR.load(Ordering::Relaxed),
        "width": size.map(|s| s.width as f64 / scale),
        "height": size.map(|s| s.height as f64 / scale),
        "x": position.map(|p| p.x as f64 / scale),
        "y": position.map(|p| p.y as f64 / scale),
        "scale": scale,
    })
}

#[tauri::command]
fn qwark_focus(app: AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn qwark_minimize(app: AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        let _ = window.minimize();
    }
}

#[tauri::command]
fn qwark_quit(app: AppHandle) {
    app.exit(0);
}

// -------------------------------------------------------------- in-process API

fn error_envelope(status: StatusCode, error: impl Into<String>, code: &str) -> Value {
    json!({
        "ok": false,
        "status": status.as_u16(),
        "error": error.into(),
        "code": code,
    })
}

/// Run one JSON API call through the same axum router the browser harness uses,
/// without opening a socket. Only `/api/*` routes are reachable from the webview.
async fn in_process_request(
    router: &Router,
    method: &str,
    path: &str,
    body: Option<Value>,
) -> Value {
    if !path.starts_with("/api/") {
        return error_envelope(StatusCode::NOT_FOUND, "Not an API route.", "not_found");
    }
    let Ok(http_method) = Method::from_bytes(method.to_uppercase().as_bytes()) else {
        return error_envelope(StatusCode::BAD_REQUEST, "Unsupported method.", "bad_method");
    };
    let mut builder = Request::builder()
        .method(http_method)
        .uri(format!("http://qwark.local{path}"));
    let request_body = match body {
        Some(value) => {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(value.to_string())
        }
        None => Body::empty(),
    };
    let request = match builder.body(request_body) {
        Ok(request) => request,
        Err(err) => {
            return error_envelope(
                StatusCode::BAD_REQUEST,
                format!("Invalid request: {err}"),
                "bad_request",
            );
        }
    };
    let response = match router.clone().oneshot(request).await {
        Ok(response) => response,
        Err(err) => {
            return error_envelope(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Request failed: {err}"),
                "internal_error",
            );
        }
    };
    let status = response.status();
    let bytes = match to_bytes(response.into_body(), 4 * 1024 * 1024).await {
        Ok(bytes) => bytes,
        Err(err) => {
            return error_envelope(
                StatusCode::INTERNAL_SERVER_ERROR,
                format!("Could not read the response: {err}"),
                "internal_error",
            );
        }
    };
    let parsed: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    if status.is_success() {
        json!({ "ok": true, "data": parsed })
    } else {
        let error = parsed
            .get("error")
            .and_then(Value::as_str)
            .map(str::to_string)
            .unwrap_or_else(|| format!("Request failed ({})", status.as_u16()));
        let code = parsed
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("http_error")
            .to_string();
        json!({
            "ok": false,
            "status": status.as_u16(),
            "error": error,
            "code": code,
        })
    }
}

#[tauri::command]
async fn qwark_api(
    state: State<'_, TauriState>,
    method: String,
    path: String,
    body: Option<Value>,
) -> Result<Value, String> {
    Ok(in_process_request(&state.router, &method, &path, body).await)
}

#[tauri::command]
async fn qwark_stream_chat(
    app: AppHandle,
    state: State<'_, TauriState>,
    stream_id: String,
    conversation_id: Option<String>,
    text: String,
    edit_message_id: Option<String>,
) -> Result<Value, String> {
    let trimmed = text.trim().to_string();
    if trimmed.is_empty() {
        return Ok(error_envelope(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Write a message first.",
            "validation_error",
        ));
    }
    if trimmed.chars().count() > 4000 {
        return Ok(error_envelope(
            StatusCode::UNPROCESSABLE_ENTITY,
            "That message is too long (4000 characters max).",
            "validation_error",
        ));
    }

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut chats = state
            .chats
            .lock()
            .map_err(|_| "chat registry lock poisoned".to_string())?;
        chats.insert(stream_id.clone(), cancel.clone());
    }

    let app_state = state.app.clone();
    let chats = state.chats.clone();
    let stream_for_done = stream_id.clone();
    let (tx, mut rx) = mpsc::channel::<ChatEvent>(64);

    tauri::async_runtime::spawn(async move {
        let forward_app = app.clone();
        let forward_stream = stream_id.clone();
        let forward = tauri::async_runtime::spawn(async move {
            while let Some(event) = rx.recv().await {
                let data = serde_json::from_str::<Value>(&event.data).unwrap_or(Value::Null);
                let _ = forward_app.emit(
                    "qwark:chat",
                    json!({
                        "streamId": forward_stream,
                        "event": event.name,
                        "data": data,
                    }),
                );
            }
        });

        assistant::handle_chat(
            app_state,
            ChatRequest {
                conversation_id,
                text: trimmed,
                edit_message_id,
            },
            tx,
            Some(cancel),
        )
        .await;
        // Dropping `tx` inside handle_chat closes the forwarder once all events are sent.
        let _ = forward.await;
        let _ = app.emit(
            "qwark:chat",
            json!({
                "streamId": stream_for_done,
                "event": "done",
                "data": Value::Null,
            }),
        );
        if let Ok(mut chats) = chats.lock() {
            chats.remove(&stream_for_done);
        }
    });

    Ok(json!({ "ok": true }))
}

/// Render a reply with the local Piper voice and return the WAV bytes.
#[tauri::command]
async fn qwark_tts_speak(
    state: State<'_, TauriState>,
    text: String,
    voice: Option<String>,
) -> Result<tauri::ipc::Response, String> {
    if text.trim().is_empty() {
        return Err("There is nothing to speak.".to_string());
    }
    let voice = voice
        .filter(|voice| !voice.trim().is_empty())
        .unwrap_or_else(|| {
            Settings::load(&state.app.db)
                .map(|settings| settings.str_value("speech.voice", "en-ryan").to_string())
                .unwrap_or_else(|_| "en-ryan".to_string())
        });
    let engine = state.app.tts.clone();
    match tokio::task::spawn_blocking(move || engine.synthesize(&voice, &text)).await {
        Ok(Ok(wav)) => Ok(tauri::ipc::Response::new(wav)),
        Ok(Err(err)) => Err(err.to_string()),
        Err(err) => Err(format!("voice task failed: {err}")),
    }
}

#[tauri::command]
fn qwark_stop_chat(state: State<'_, TauriState>, stream_id: String) -> Value {
    if let Ok(chats) = state.chats.lock()
        && let Some(flag) = chats.get(&stream_id)
    {
        flag.store(true, Ordering::Relaxed);
    }
    json!({ "ok": true })
}

// ------------------------------------------------------------- tray & hotkeys

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Открыть Кварк", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Настройки", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let autostart_on = app.state::<TauriState>().app.autostart.status().enabled;
    let autostart = CheckMenuItem::with_id(
        app,
        "autostart",
        "Автозапуск при входе в Windows",
        true,
        autostart_on,
        None::<&str>,
    )?;
    let separator2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, "quit", "Выход", true, None::<&str>)?;
    let menu = Menu::with_items(
        app,
        &[&open, &settings, &separator, &autostart, &separator2, &quit],
    )?;
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/32x32.png"))?;
    let autostart_item = autostart.clone();
    let tray = TrayIconBuilder::with_id("qwark-tray")
        .icon(icon)
        .tooltip("Qwark")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => {
                let _ = app.emit("qwark:tray", json!({ "action": "open" }));
            }
            "settings" => {
                let _ = app.emit("qwark:tray", json!({ "action": "settings" }));
            }
            "autostart" => {
                let state = app.state::<TauriState>();
                let target = !state.app.autostart.status().enabled;
                match state.app.autostart.set_enabled(target) {
                    Ok(info) => {
                        let _ = autostart_item.set_checked(info.enabled);
                        let _ = app.emit(
                            "qwark:tray",
                            json!({ "action": "autostart", "enabled": info.enabled }),
                        );
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "could not change autostart from the tray");
                    }
                }
            }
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
                let app = tray.app_handle();
                let _ = app.emit("qwark:tray", json!({ "action": "toggle" }));
            }
        })
        .build(app)?;
    // Keep the handle alive for the lifetime of the app.
    let _ = tray;
    Ok(())
}

/// Windows integration that needs raw WinAPI calls: single-instance mutex with
/// a wake event, and the system-wide Ctrl+Alt+Q hotkey.
#[cfg(windows)]
mod native {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateMutexW(attrs: *mut c_void, owner: i32, name: *const u16) -> *mut c_void;
        fn CreateEventW(
            attrs: *mut c_void,
            manual_reset: i32,
            initial_state: i32,
            name: *const u16,
        ) -> *mut c_void;
        fn OpenEventW(access: u32, inherit: i32, name: *const u16) -> *mut c_void;
        fn SetEvent(handle: *mut c_void) -> i32;
        fn WaitForSingleObject(handle: *mut c_void, millis: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
        fn GetCurrentProcessId() -> u32;
        fn GetLastError() -> u32;
        fn SetLastError(code: u32);
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterHotKey(hwnd: *mut c_void, id: i32, modifiers: u32, vk: u32) -> i32;
        fn UnregisterHotKey(hwnd: *mut c_void, id: i32) -> i32;
        fn GetMessageW(msg: *mut Msg, hwnd: *mut c_void, min: u32, max: u32) -> i32;
        fn EnumWindows(
            callback: unsafe extern "system" fn(*mut c_void, isize) -> i32,
            lparam: isize,
        ) -> i32;
        fn GetClassNameW(hwnd: *mut c_void, buffer: *mut u16, max_count: i32) -> i32;
        fn GetWindowThreadProcessId(hwnd: *mut c_void, pid: *mut u32) -> u32;
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconGetRect(
            identifier: *const NotifyIconIdentifier,
            rect: *mut WinRect,
        ) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: *mut c_void,
            attribute: u32,
            value: *const c_void,
            size: u32,
        ) -> i32;
    }

    /// `DWMWA_WINDOW_CORNER_PREFERENCE` (Windows 11 22000+).
    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    /// `DWMWA_BORDER_COLOR` (Windows 11 22000+).
    const DWMWA_BORDER_COLOR: u32 = 34;
    /// `DWMWCP_DONOTROUND`: no DWM corner rounding, the page rounds itself.
    const DWMWCP_DONOTROUND: u32 = 1;
    /// `DWMWA_COLOR_NONE`: do not draw the system window border.
    const DWMWA_COLOR_NONE: u32 = 0xFFFF_FFFE;

    /// Qwark draws its own rounded glass surface inside a transparent frameless
    /// window. Without this Windows 11 adds its own rounded frame and a 1px border
    /// (the accent colour when the window is active, grey when it is not) around
    /// the window rectangle, which reads as a purple/grey frame above and around
    /// the panel. Both attributes are Windows 11 features; older builds simply
    /// ignore the call.
    pub fn strip_window_frame(hwnd: *mut c_void) {
        let corner = DWMWCP_DONOTROUND;
        let border = DWMWA_COLOR_NONE;
        let corner_ptr = (&corner as *const u32).cast::<c_void>();
        let border_ptr = (&border as *const u32).cast::<c_void>();
        unsafe {
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE,
                corner_ptr,
                std::mem::size_of::<u32>() as u32,
            );
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_BORDER_COLOR,
                border_ptr,
                std::mem::size_of::<u32>() as u32,
            );
        }
    }

    #[repr(C)]
    struct NotifyIconIdentifier {
        cb_size: u32,
        hwnd: *mut c_void,
        uid: u32,
        guid_item: [u8; 16],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WinRect {
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    }

    struct TrayWindowSearch {
        pid: u32,
        hwnds: Vec<*mut c_void>,
    }

    /// Screen position of the tray icon (or of the overflow chevron when the
    /// icon is hidden in the overflow), in logical pixels.
    pub struct TrayAnchor {
        pub cx: f64,
        pub top: f64,
    }

    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct Msg {
        hwnd: *mut c_void,
        message: u32,
        w_param: usize,
        l_param: isize,
        time: u32,
        pt: Point,
        private: u32,
    }

    const ERROR_ALREADY_EXISTS: u32 = 183;
    const EVENT_MODIFY_STATE: u32 = 0x0002;
    const WAIT_OBJECT_0: u32 = 0;
    const WM_HOTKEY: u32 = 0x0312;
    const MOD_ALT: u32 = 0x0001;
    const MOD_CONTROL: u32 = 0x0002;
    const MOD_NOREPEAT: u32 = 0x4000;
    const HOTKEY_ID: i32 = 0x51;
    const VK_Q: u32 = 0x51;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Kernel handles kept for the lifetime of the process.
    pub struct InstanceHandles {
        _mutex: isize,
        wake_event: isize,
    }

    // Raw handles are only used by the dedicated listener thread.
    unsafe impl Send for InstanceHandles {}

    /// First instance gets handles; a later launch pokes the wake event of the
    /// running instance (so it can surface its panel) and returns `None`.
    pub fn claim_single_instance() -> Option<InstanceHandles> {
        let mutex_name = wide(r"Local\Qwark.Rust.Desktop.Mutex");
        let event_name = wide(r"Local\Qwark.Rust.Desktop.Wake");
        unsafe {
            SetLastError(0);
            let mutex = CreateMutexW(std::ptr::null_mut(), 0, mutex_name.as_ptr());
            let already_running = GetLastError() == ERROR_ALREADY_EXISTS;
            if already_running {
                let existing = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
                if !existing.is_null() {
                    SetEvent(existing);
                    CloseHandle(existing);
                }
                return None;
            }
            let event = CreateEventW(std::ptr::null_mut(), 0, 0, event_name.as_ptr());
            Some(InstanceHandles {
                _mutex: mutex as isize,
                wake_event: event as isize,
            })
        }
    }

    /// Blocks on a background thread until a later launch signals the wake event.
    pub fn spawn_wake_listener(handles: InstanceHandles, on_wake: impl Fn() + Send + 'static) {
        std::thread::spawn(move || {
            let event = handles.wake_event as *mut c_void;
            loop {
                let result = unsafe { WaitForSingleObject(event, u32::MAX) };
                if result != WAIT_OBJECT_0 {
                    break;
                }
                on_wake();
            }
        });
    }

    /// Registers Ctrl+Alt+Q system-wide and reports presses on a dedicated thread.
    pub fn spawn_hotkey_listener(on_press: impl Fn() + Send + 'static) {
        std::thread::spawn(move || unsafe {
            if RegisterHotKey(
                std::ptr::null_mut(),
                HOTKEY_ID,
                MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                VK_Q,
            ) == 0
            {
                tracing::warn!(
                    "Ctrl+Alt+Q is already taken by another program; the tray icon still works"
                );
                return;
            }
            let mut msg: Msg = std::mem::zeroed();
            while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_HOTKEY {
                    on_press();
                }
            }
            UnregisterHotKey(std::ptr::null_mut(), HOTKEY_ID);
        });
    }

    unsafe extern "system" fn collect_tray_windows(hwnd: *mut c_void, lparam: isize) -> i32 {
        let search = unsafe { &mut *(lparam as *mut TrayWindowSearch) };
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid != search.pid {
            return 1;
        }
        let mut buffer = [0u16; 64];
        let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
        if len > 0 && String::from_utf16_lossy(&buffer[..len as usize]) == "tray_icon_app" {
            search.hwnds.push(hwnd);
        }
        1
    }

    /// Ask the shell where our tray icon currently lives. Tauri's tray is built
    /// on `tray-icon`, whose hidden window (`tray_icon_app`) registers the icon
    /// with a small internal id; we find that window in our own process and try
    /// the ids until `Shell_NotifyIconGetRect` answers.
    fn tray_icon_rect() -> Option<WinRect> {
        let mut search = TrayWindowSearch {
            pid: unsafe { GetCurrentProcessId() },
            hwnds: Vec::new(),
        };
        unsafe {
            EnumWindows(
                collect_tray_windows,
                &mut search as *mut TrayWindowSearch as isize,
            );
        }
        for hwnd in search.hwnds {
            for uid in 0..8u32 {
                let identifier = NotifyIconIdentifier {
                    cb_size: std::mem::size_of::<NotifyIconIdentifier>() as u32,
                    hwnd,
                    uid,
                    guid_item: [0; 16],
                };
                let mut rect: WinRect = unsafe { std::mem::zeroed() };
                let hr = unsafe { Shell_NotifyIconGetRect(&identifier, &mut rect) };
                if hr == 0
                    && rect.right > rect.left
                    && rect.bottom > rect.top
                    && rect.bottom > 0
                    && rect.right > 0
                {
                    return Some(rect);
                }
            }
        }
        None
    }

    pub fn tray_anchor(scale: f64) -> Option<TrayAnchor> {
        let rect = tray_icon_rect()?;
        let scale = if scale > 0.0 { scale } else { 1.0 };
        Some(TrayAnchor {
            cx: (f64::from(rect.left) + f64::from(rect.right)) / 2.0 / scale,
            top: f64::from(rect.top) / scale,
        })
    }

    /// Windows 11 hides new tray icons in the overflow by default. The shell
    /// keeps one `HKCU\Control Panel\NotifyIconSettings\<hash>` entry per icon
    /// with an `IsPromoted` DWORD that controls whether it shows on the taskbar;
    /// set it for our own executable so the mascot icon is visible without the
    /// user digging through Settings. Best effort: older builds have no such
    /// key and the flyout still anchors to the tray area.
    pub fn promote_tray_icon() {
        std::thread::spawn(|| {
            let Ok(path) = std::env::current_exe() else {
                return;
            };
            let text = path.to_string_lossy().into_owned();
            let exe = text.strip_prefix(r"\\?\").unwrap_or(&text).to_string();
            // Explorer creates the settings entry shortly after the icon registers.
            for _ in 0..25 {
                match promote_once(&exe) {
                    Ok(true) => return,
                    Ok(false) => std::thread::sleep(std::time::Duration::from_millis(400)),
                    Err(_) => return,
                }
            }
        });
    }

    fn promote_once(exe: &str) -> std::io::Result<bool> {
        use winreg::RegKey;
        use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_WRITE};
        let settings = RegKey::predef(HKEY_CURRENT_USER)
            .open_subkey_with_flags(r"Control Panel\NotifyIconSettings", KEY_READ | KEY_WRITE)?;
        let mut matched = false;
        for name in settings.enum_keys().flatten() {
            let Ok(sub) = settings.open_subkey_with_flags(&name, KEY_READ | KEY_WRITE) else {
                continue;
            };
            let Ok(path) = sub.get_value::<String, _>("ExecutablePath") else {
                continue;
            };
            if !path.trim_matches('"').eq_ignore_ascii_case(exe) {
                continue;
            }
            matched = true;
            let already = sub
                .get_value::<u32, _>("IsPromoted")
                .is_ok_and(|value| value == 1);
            if !already {
                sub.set_value("IsPromoted", &1u32)?;
                tracing::info!("promoted the tray icon to the taskbar notification area");
            }
        }
        Ok(matched)
    }
}

#[cfg(not(windows))]
mod native {
    pub struct InstanceHandles;

    pub struct TrayAnchor {
        pub cx: f64,
        pub top: f64,
    }

    pub fn strip_window_frame(_hwnd: *mut std::ffi::c_void) {}

    pub fn claim_single_instance() -> Option<InstanceHandles> {
        Some(InstanceHandles)
    }

    pub fn spawn_wake_listener(_handles: InstanceHandles, _on_wake: impl Fn() + Send + 'static) {}

    pub fn spawn_hotkey_listener(_on_press: impl Fn() + Send + 'static) {}

    pub fn tray_anchor(_scale: f64) -> Option<TrayAnchor> {
        None
    }

    pub fn promote_tray_icon() {}
}

// ---------------------------------------------------------------------- logging

/// Append-only file in the data folder; the desktop exe has no console, so this
/// is where warnings (for example a taken Ctrl+Alt+Q hotkey) are recorded.
struct LogFile(std::sync::Mutex<std::fs::File>);

struct LogWriter<'a>(std::sync::MutexGuard<'a, std::fs::File>);

impl std::io::Write for LogWriter<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        std::io::Write::write(&mut *self.0, buf)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        std::io::Write::flush(&mut *self.0)
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogFile {
    type Writer = LogWriter<'a>;

    fn make_writer(&'a self) -> Self::Writer {
        LogWriter(
            self.0
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner()),
        )
    }
}

fn init_logging(data_dir: &std::path::Path) {
    let _ = std::fs::create_dir_all(data_dir);
    let Ok(file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(data_dir.join("qwark.log"))
    else {
        return;
    };
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("qwark=info,warn"));
    let _ = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(LogFile(std::sync::Mutex::new(file)))
        .try_init();
}

// ------------------------------------------------------------------------ main

fn main() {
    let Some(instance) = native::claim_single_instance() else {
        // Another Qwark is already running; it was asked to surface its panel.
        return;
    };

    let paths = AppPaths::resolve(None);
    init_logging(&paths.data_dir);
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        "Qwark desktop starting"
    );
    let endpoints = Endpoints::from_env();
    let secret_store = secrets::from_env();
    let app_state = match AppState::production(paths, secret_store, endpoints) {
        Ok(state) => state,
        Err(err) => {
            eprintln!("Qwark could not start: {err}");
            return;
        }
    };
    let onboarding_done = Settings::load(&app_state.db)
        .map(|settings| settings.onboarding_done())
        .unwrap_or(false);

    let state_for_setup = app_state.clone();
    let state_for_router = app_state.clone();
    let tauri_state = TauriState {
        app: app_state,
        router: qwark::router(state_for_router),
        chats: Arc::new(Mutex::new(HashMap::new())),
    };

    tauri::Builder::default()
        .manage(tauri_state)
        .invoke_handler(tauri::generate_handler![
            qwark_api,
            qwark_stream_chat,
            qwark_stop_chat,
            qwark_tts_speak,
            qwark_set_mode,
            qwark_shell_state,
            qwark_focus,
            qwark_minimize,
            qwark_quit
        ])
        .setup(move |app| {
            // At rest the mascot is the tray icon on the taskbar and the window stays
            // hidden; only a first run opens the centred onboarding window by itself.
            if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                // The glass surfaces draw their own rounded border; keep DWM from
                // adding a system frame, accent-coloured border or corner rounding
                // around the transparent window.
                #[cfg(windows)]
                if let Ok(hwnd) = window.hwnd() {
                    native::strip_window_frame(hwnd.0);
                }
                let _ = window.hide();
                leave_taskbar(&window);
                if !onboarding_done
                    && let Err(err) =
                        apply_window_mode(app.handle(), &window, WindowMode::Onboarding)
                {
                    tracing::warn!(error = %err, "could not place the onboarding window");
                }
            }

            if let Err(err) = setup_tray(app) {
                tracing::warn!(error = %err, "tray icon could not be created");
            } else {
                native::promote_tray_icon();
            }

            let wake_app = app.handle().clone();
            native::spawn_wake_listener(instance, move || {
                let _ = wake_app.emit("qwark:tray", json!({ "action": "open" }));
            });
            let hotkey_app = app.handle().clone();
            native::spawn_hotkey_listener(move || {
                let _ = hotkey_app.emit("qwark:hotkey", ());
            });

            // Due timers/alarms/reminders keep running while the app is alive.
            let scheduler_state = state_for_setup.clone();
            tauri::async_runtime::spawn(async move {
                let handle = scheduler::spawn(scheduler_state);
                let _ = handle.await;
            });

            // Forward due notifications to the webview as Tauri events.
            let mut notifications = state_for_setup.events.subscribe();
            let event_handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                loop {
                    match notifications.recv().await {
                        Ok(ServerEvent::Notification { schedule }) => {
                            let _ = event_handle
                                .emit("qwark:notification", json!({ "schedule": schedule }));
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => continue,
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Qwark");
}
