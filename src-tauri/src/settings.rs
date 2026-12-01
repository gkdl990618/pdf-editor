//! App settings (JSON file in the app config folder) and the Anthropic API key
//! (stored in Windows Credential Manager, never in plain files).

use std::path::PathBuf;
use std::sync::OnceLock;
use tauri::Manager;

static CONFIG_DIR: OnceLock<PathBuf> = OnceLock::new();

pub fn init(app: &tauri::AppHandle) {
    let dir = app.path().app_config_dir().unwrap_or_else(|_| std::env::temp_dir().join("pdf-editor"));
    let _ = std::fs::create_dir_all(&dir);
    let _ = CONFIG_DIR.set(dir);
}

fn settings_path() -> PathBuf {
    CONFIG_DIR.get().cloned().unwrap_or_else(std::env::temp_dir).join("settings.json")
}

#[tauri::command]
pub async fn get_settings() -> Result<serde_json::Value, String> {
    let p = settings_path();
    match std::fs::read(&p) {
        Ok(b) => serde_json::from_slice(&b).or_else(|_| Ok(serde_json::json!({}))),
        Err(_) => Ok(serde_json::json!({})),
    }
}

#[tauri::command]
pub async fn set_settings(value: serde_json::Value) -> Result<(), String> {
    let p = settings_path();
    let bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
    pdfcore::doc::write_atomic(&p, &bytes).map_err(|e| format!("{e:#}"))
}

const SERVICE: &str = "PDF editor";
const USER: &str = "anthropic_api_key";

fn entry() -> Result<keyring::Entry, String> {
    keyring::Entry::new(SERVICE, USER).map_err(|e| format!("자격 증명 저장소를 열 수 없음: {e}"))
}

pub fn api_key() -> Option<String> {
    if let Ok(k) = std::env::var("ANTHROPIC_API_KEY") {
        if !k.trim().is_empty() {
            return Some(k);
        }
    }
    entry().ok()?.get_password().ok().filter(|k| !k.trim().is_empty())
}

#[tauri::command]
pub async fn set_api_key(key: String) -> Result<(), String> {
    let k = key.trim().to_string();
    if !k.starts_with("sk-") {
        return Err("API 키 형식이 올바르지 않음 (sk-로 시작해야 함)".into());
    }
    entry()?.set_password(&k).map_err(|e| format!("API 키 저장 실패: {e}"))
}

#[tauri::command]
pub async fn has_api_key() -> Result<bool, String> {
    Ok(api_key().is_some())
}

#[tauri::command]
pub async fn delete_api_key() -> Result<(), String> {
    match entry()?.delete_credential() {
        Ok(_) => Ok(()),
        Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(format!("API 키 삭제 실패: {e}")),
    }
}

/// Copy a user file (stamp image, signature image) into the app folder so it stays available.
#[tauri::command]
pub async fn store_asset(path: String) -> Result<String, String> {
    let src = std::path::Path::new(&path);
    let dir = CONFIG_DIR.get().cloned().unwrap_or_else(std::env::temp_dir).join("assets");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let ext = src.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "png".into());
    let dst = dir.join(format!("{}.{}", uuid::Uuid::new_v4().simple(), ext));
    std::fs::copy(src, &dst).map_err(|e| format!("파일 복사 실패: {e}"))?;
    Ok(dst.to_string_lossy().into_owned())
}

#[tauri::command]
pub async fn write_text_file(path: String, text: String) -> Result<(), String> {
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.replace("\r\n", "\n").replace('\n', "\r\n").as_bytes());
    std::fs::write(&path, bytes).map_err(|e| format!("파일 저장 실패: {e}"))
}
