use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Manager};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppConfig {
    pub selection_shortcut: String,
    pub screenshot_shortcut: String,
    #[serde(default = "default_clipboard_shortcut")]
    pub clipboard_shortcut: String,
    #[serde(default = "default_recording_shortcut")]
    pub recording_shortcut: String,
    #[serde(default = "default_open_window_shortcut")]
    pub open_window_shortcut: String,
    pub source_lang: String,
    pub target_lang: String,
    pub text_engine: String, // "google" | "mymemory" | "openai"
    pub ocr_base_url: String,
    pub ocr_api_key: String,
    pub ocr_model: String,
    #[serde(default)]
    pub reply_base_url: String,
    #[serde(default)]
    pub reply_api_key: String,
    #[serde(default)]
    pub reply_model: String,
    pub auto_copy_result: bool,
    pub hide_popup_on_blur: bool,
    #[serde(default = "default_selection_mode")]
    pub selection_mode: String, // "toolbar" | "popup"
    #[serde(default = "default_true")]
    pub auto_selection_toolbar: bool,
    #[serde(default = "default_theme")]
    pub theme: String, // "system" | "light" | "dark"
    #[serde(default)]
    pub autostart: bool,
    #[serde(default = "default_true")]
    pub auto_check_update: bool,
    #[serde(default = "default_ocr_engine")]
    pub ocr_engine: String, // "offline" | "vision"
    #[serde(default = "default_ocr_lang")]
    pub ocr_lang: String, // "auto" or Windows LanguageTag (e.g. "zh-Hans-CN", "en-US", "ja")
    #[serde(default = "default_ui_lang")]
    pub ui_lang: String, // "auto" | "zh-CN" | "en" | "ja" | "ko" | "es" | "fr"
    #[serde(default = "default_true")]
    pub enable_clipboard_history: bool,
    /// 剪贴板历史有效时长（分钟）；默认 7 天（10080），0 表示永久保留不自动清除
    #[serde(default = "default_clipboard_ttl")]
    pub clipboard_ttl_minutes: u64,
}

fn default_clipboard_ttl() -> u64 {
    10080
}

fn default_ui_lang() -> String {
    "auto".to_string()
}

fn default_clipboard_shortcut() -> String {
    "Alt+V".to_string()
}

fn default_recording_shortcut() -> String {
    "Alt+R".to_string()
}

fn default_open_window_shortcut() -> String {
    "Alt+M".to_string()
}

fn default_ocr_engine() -> String {
    "offline".to_string()
}

fn default_ocr_lang() -> String {
    "auto".to_string()
}

fn default_selection_mode() -> String {
    "toolbar".to_string()
}

fn default_true() -> bool {
    true
}

fn default_theme() -> String {
    "system".to_string()
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            selection_shortcut: "Alt+D".to_string(),
            screenshot_shortcut: "Alt+S".to_string(),
            clipboard_shortcut: default_clipboard_shortcut(),
            recording_shortcut: default_recording_shortcut(),
            open_window_shortcut: default_open_window_shortcut(),
            source_lang: "auto".to_string(),
            target_lang: "zh-CN".to_string(),
            text_engine: "google".to_string(),
            ocr_base_url: "https://api.openai.com/v1".to_string(),
            ocr_api_key: String::new(),
            ocr_model: "gpt-4o-mini".to_string(),
            reply_base_url: String::new(),
            reply_api_key: String::new(),
            reply_model: String::new(),
            auto_copy_result: false,
            hide_popup_on_blur: true,
            selection_mode: default_selection_mode(),
            auto_selection_toolbar: true,
            theme: default_theme(),
            autostart: false,
            auto_check_update: true,
            ocr_engine: default_ocr_engine(),
            ocr_lang: default_ocr_lang(),
            ui_lang: default_ui_lang(),
            enable_clipboard_history: true,
            clipboard_ttl_minutes: default_clipboard_ttl(),
        }
    }
}

fn config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_config_dir()
        .map_err(|e| format!("无法获取配置目录: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建配置目录: {e}"))?;
    Ok(dir.join("config.json"))
}

pub fn load_config(app: &AppHandle) -> AppConfig {
    let Ok(path) = config_path(app) else {
        return AppConfig::default();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return AppConfig::default();
    };
    serde_json::from_str::<AppConfig>(&raw).unwrap_or_else(|e| {
        log::warn!("解析 config.json 失败，使用默认配置: {e}");
        AppConfig::default()
    })
}

pub fn save_config(app: &AppHandle, cfg: &AppConfig) -> Result<(), String> {
    let path = config_path(app)?;
    let content =
        serde_json::to_string_pretty(cfg).map_err(|e| format!("序列化配置失败: {e}"))?;
    fs::write(&path, content).map_err(|e| format!("写入配置失败: {e}"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}
