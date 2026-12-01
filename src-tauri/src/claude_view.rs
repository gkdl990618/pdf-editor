//! claude.ai shown inside the app (right panel), like the Claude side pane in Office.
//!
//! It is the regular claude.ai website in a child webview: the user signs in with their own
//! account and types/pastes themselves. The app never injects scripts into the page or reads it;
//! it only places the view, opens a new chat and moves the keyboard focus there.

use std::sync::Mutex;
use tauri::webview::{NewWindowResponse, WebviewBuilder};
use tauri::window::Color;
use tauri::{AppHandle, LogicalPosition, LogicalSize, Manager, Rect, Url, WebviewUrl};

const LABEL: &str = "claude";
const NEW_CHAT: &str = "https://claude.ai/new";

static LOCK: Mutex<()> = Mutex::new(());

/// Sign-in pages that must open as real pop-ups (they talk back to claude.ai through window.opener).
fn is_sign_in(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    ["accounts.google.com", "appleid.apple.com", "login.microsoftonline.com"].iter().any(|h| host == *h || host.ends_with(&format!(".{h}")))
}

fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect { position: LogicalPosition::new(x, y).into(), size: LogicalSize::new(w.max(1.0), h.max(1.0)).into() }
}

/// Create (first time), move, show or hide the view. Coordinates are CSS pixels of the main window.
#[tauri::command]
pub async fn claude_view_set(app: AppHandle, visible: bool, x: f64, y: f64, w: f64, h: f64) -> Result<(), String> {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = app.get_webview(LABEL) {
        if visible {
            v.set_bounds(rect(x, y, w, h)).map_err(|e| e.to_string())?;
            v.show().map_err(|e| e.to_string())?;
        } else {
            v.hide().map_err(|e| e.to_string())?;
        }
        return Ok(());
    }
    if !visible {
        return Ok(());
    }
    let window = app.get_window("main").ok_or("메인 창을 찾을 수 없음")?;
    let builder = WebviewBuilder::new(LABEL, WebviewUrl::External(NEW_CHAT.parse().unwrap()))
        .background_color(Color(255, 255, 255, 255))
        // files dragged from Explorer go to claude.ai instead of opening in the editor
        .disable_drag_drop_handler()
        .on_new_window(|url, _features| {
            if is_sign_in(&url) {
                NewWindowResponse::Allow
            } else {
                // links in answers open in the normal browser
                let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
                NewWindowResponse::Deny
            }
        });
    window.add_child(builder, LogicalPosition::new(x, y), LogicalSize::new(w.max(1.0), h.max(1.0))).map_err(|e| format!("Claude 화면을 만들 수 없음: {e}"))?;
    Ok(())
}

/// Start a new chat and put the keyboard focus in the view (the message box is focused by claude.ai).
#[tauri::command]
pub async fn claude_view_new_chat(app: AppHandle) -> Result<(), String> {
    let v = app.get_webview(LABEL).ok_or("Claude 화면이 아직 열리지 않음")?;
    v.navigate(NEW_CHAT.parse().unwrap()).map_err(|e| e.to_string())?;
    v.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn claude_view_focus(app: AppHandle) -> Result<(), String> {
    let v = app.get_webview(LABEL).ok_or("Claude 화면이 아직 열리지 않음")?;
    v.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn claude_view_reload(app: AppHandle) -> Result<(), String> {
    let v = app.get_webview(LABEL).ok_or("Claude 화면이 아직 열리지 않음")?;
    v.reload().map_err(|e| e.to_string())
}

/// Open the current conversation in the default browser.
#[tauri::command]
pub async fn claude_view_open_external(app: AppHandle) -> Result<(), String> {
    let url = match app.get_webview(LABEL) {
        Some(v) => v.url().map(|u| u.to_string()).unwrap_or_else(|_| NEW_CHAT.into()),
        None => NEW_CHAT.into(),
    };
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|e| e.to_string())
}
