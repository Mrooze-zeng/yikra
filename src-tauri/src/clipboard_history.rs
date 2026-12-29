use crate::selection::{has_visible_text, selection_lock};
use arboard::{Clipboard, ImageData};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use chrono::{Local, NaiveDateTime, TimeZone};
use image::{DynamicImage, ImageFormat};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::hash_map::DefaultHasher;
use std::ffi::OsStr;
use std::fs;
use std::hash::{Hash, Hasher};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

const MAX_CLIPBOARD_ITEMS: usize = 100;
const MAX_TEXT_BYTES: usize = 200 * 1024;
const MAX_RAW_RGBA_BYTES: usize = 64 * 1024 * 1024;
const MAX_IMAGE_PNG_BYTES: usize = 15 * 1024 * 1024;

/// 全局系统剪贴板监听状态控制器。
pub struct ClipboardWatchState {
    pub enabled: Arc<AtomicBool>,
    pub ttl_minutes: Arc<AtomicU64>,
}

impl Default for ClipboardWatchState {
    fn default() -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(true)),
            ttl_minutes: Arc::new(AtomicU64::new(10080)),
        }
    }
}

impl ClipboardWatchState {
    pub fn set_enabled(&self, val: bool) {
        self.enabled.store(val, Ordering::Relaxed);
    }

    pub fn set_ttl_minutes(&self, minutes: u64) {
        self.ttl_minutes.store(minutes, Ordering::Relaxed);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipboardHistoryItem {
    pub id: String,
    /// "text" | "image" | "video"
    pub kind: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub char_count: usize,
    #[serde(default)]
    pub image_file: String,
    #[serde(default)]
    pub width: u32,
    #[serde(default)]
    pub height: u32,
    #[serde(default)]
    pub file_size_bytes: u64,
    #[serde(default)]
    pub video_path: String,
    #[serde(default)]
    pub file_name: String,
    #[serde(default)]
    pub fingerprint: String,
    pub created_at: String,
}

const VIDEO_EXTENSIONS: &[&str] = &[
    "mp4", "mov", "mkv", "webm", "avi", "m4v", "flv", "wmv", "ts",
];

fn is_video_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| VIDEO_EXTENSIONS.contains(&ext.to_ascii_lowercase().as_str()))
        .unwrap_or(false)
}

#[cfg(target_os = "windows")]
fn read_clipboard_video_files() -> Vec<PathBuf> {
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
    };
    use windows_sys::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_HDROP: u32 = 15;
    // 无文件列表格式时直接返回，避免无谓 OpenClipboard 抢占锁
    if unsafe { IsClipboardFormatAvailable(CF_HDROP) == 0 } {
        return Vec::new();
    }
    let mut results = Vec::new();
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return results;
        }
        let handle = GetClipboardData(CF_HDROP);
        if !handle.is_null() {
            let total_bytes = GlobalSize(handle);
            let ptr = GlobalLock(handle) as *const u8;
            if !ptr.is_null() && total_bytes >= 20 {
                let p_files = u32::from_le_bytes([*ptr, *ptr.add(1), *ptr.add(2), *ptr.add(3)]) as usize;
                let f_wide = u32::from_le_bytes([
                    *ptr.add(16),
                    *ptr.add(17),
                    *ptr.add(18),
                    *ptr.add(19),
                ]) != 0;
                if p_files < total_bytes && f_wide {
                    let u16_count = (total_bytes - p_files) / 2;
                    let slice = std::slice::from_raw_parts(ptr.add(p_files) as *const u16, u16_count);
                    let mut start = 0usize;
                    while start < slice.len() {
                        if slice[start] == 0 {
                            break;
                        }
                        let mut end = start;
                        while end < slice.len() && slice[end] != 0 {
                            end += 1;
                        }
                        let s = String::from_utf16_lossy(&slice[start..end]);
                        let p = PathBuf::from(s);
                        if is_video_path(&p) && p.is_file() {
                            results.push(p);
                        }
                        start = end + 1;
                    }
                }
                let _ = GlobalUnlock(handle);
            }
        }
        let _ = CloseClipboard();
    }
    results
}

#[cfg(target_os = "macos")]
fn read_clipboard_video_files() -> Vec<PathBuf> {
    use std::process::Command;
    let output = Command::new("osascript")
        .args(["-e", "POSIX path of (the clipboard as «class furl»)"])
        .output();
    let Ok(out) = output else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if s.is_empty() {
        return Vec::new();
    }
    let p = PathBuf::from(s);
    if is_video_path(&p) && p.is_file() {
        vec![p]
    } else {
        Vec::new()
    }
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn read_clipboard_video_files() -> Vec<PathBuf> {
    Vec::new()
}

#[cfg(target_os = "windows")]
fn write_clipboard_video_file(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::GlobalFree;
    use windows_sys::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows_sys::Win32::System::Memory::{
        GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE, GMEM_ZEROINIT,
    };

    const CF_HDROP: u32 = 15;
    if !path.is_file() {
        return Err("视频文件已不存在或已被移动".to_string());
    }
    let mut wide: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide.push(0); // path terminator
    wide.push(0); // double-null list terminator

    let header_size = 20usize;
    let total_bytes = header_size + wide.len() * 2;
    unsafe {
        let hmem = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes);
        if hmem.is_null() {
            return Err("分配剪贴板内存失败".to_string());
        }
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            let _ = GlobalFree(hmem);
            return Err("锁定剪贴板内存失败".to_string());
        }
        // DROPFILES header: pFiles=20, pt=(0,0), fNC=0, fWide=1
        std::ptr::copy_nonoverlapping(&20u32.to_le_bytes()[0], ptr, 4);
        std::ptr::copy_nonoverlapping(&1u32.to_le_bytes()[0], ptr.add(16), 4);
        std::ptr::copy_nonoverlapping(
            wide.as_ptr() as *const u8,
            ptr.add(header_size),
            wide.len() * 2,
        );
        let _ = GlobalUnlock(hmem);

        if OpenClipboard(std::ptr::null_mut()) == 0 {
            let _ = GlobalFree(hmem);
            return Err("打开系统剪贴板失败".to_string());
        }
        let _ = EmptyClipboard();
        let res = SetClipboardData(CF_HDROP, hmem);
        let _ = CloseClipboard();
        if res.is_null() {
            let _ = GlobalFree(hmem);
            return Err("写入视频文件到剪贴板失败".to_string());
        }
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn write_clipboard_video_file(path: &Path) -> Result<(), String> {
    use std::process::Command;
    if !path.is_file() {
        return Err("视频文件已不存在或已被移动".to_string());
    }
    let path_str = path.to_string_lossy().to_string();
    let status = Command::new("osascript")
        .args([
            "-e",
            "on run argv",
            "-e",
            "set the clipboard to (POSIX file (item 1 of argv))",
            "-e",
            "end run",
            "--",
            &path_str,
        ])
        .status()
        .map_err(|e| format!("调用 osascript 失败: {e}"))?;
    if !status.success() {
        return Err("写入视频文件到剪贴板失败".to_string());
    }
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn write_clipboard_video_file(_path: &Path) -> Result<(), String> {
    Err("当前平台暂不支持恢复视频文件到剪贴板".to_string())
}

#[cfg(target_os = "windows")]
fn clipboard_seq() -> u64 {
    use windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber;
    unsafe { GetClipboardSequenceNumber() as u64 }
}

#[cfg(target_os = "macos")]
fn clipboard_seq() -> u64 {
    use objc2_app_kit::NSPasteboard;
    NSPasteboard::generalPasteboard().changeCount() as u64
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn clipboard_seq() -> u64 {
    0
}

fn data_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| format!("无法获取数据目录: {e}"))?;
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建数据目录: {e}"))?;
    Ok(dir)
}

fn history_file_path(app: &AppHandle) -> Result<PathBuf, String> {
    Ok(data_dir(app)?.join("clipboard_history.json"))
}

fn media_dir_path(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = data_dir(app)?.join("clipboard-media");
    fs::create_dir_all(&dir).map_err(|e| format!("无法创建媒体目录: {e}"))?;
    Ok(dir)
}

fn safe_media_path(app: &AppHandle, filename: &str) -> Result<PathBuf, String> {
    if filename.is_empty()
        || !filename.ends_with(".png")
        || filename.contains("..")
        || Path::new(filename).file_name() != Some(OsStr::new(filename))
    {
        return Err("非法的剪贴板图片文件名".to_string());
    }
    Ok(media_dir_path(app)?.join(filename))
}

fn remove_image_file_if_any(app: &AppHandle, item: &ClipboardHistoryItem) {
    if item.kind == "image" && !item.image_file.is_empty() {
        if let Ok(p) = safe_media_path(app, &item.image_file) {
            let _ = fs::remove_file(p);
        }
    }
}

pub fn load_clipboard_history(app: &AppHandle) -> Vec<ClipboardHistoryItem> {
    let Ok(path) = history_file_path(app) else {
        return Vec::new();
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str::<Vec<ClipboardHistoryItem>>(&raw).unwrap_or_default()
}

fn save_clipboard_history(app: &AppHandle, items: &[ClipboardHistoryItem]) -> Result<(), String> {
    let path = history_file_path(app)?;
    let content =
        serde_json::to_string(items).map_err(|e| format!("序列化剪贴板历史失败: {e}"))?;
    // 原子写入：先写入临时文件再重命名，避免异常退出导致历史 JSON 损坏
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, content).map_err(|e| format!("写入剪贴板历史临时文件失败: {e}"))?;
    fs::rename(&tmp_path, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        format!("替换剪贴板历史文件失败: {e}")
    })?;
    Ok(())
}

fn hash_bytes(bytes: &[u8]) -> String {
    let mut hasher = DefaultHasher::new();
    bytes.len().hash(&mut hasher);
    // 对大图片取前中后采样，兼顾去重准确性与性能
    if bytes.len() <= 64 * 1024 {
        bytes.hash(&mut hasher);
    } else {
        bytes[..16 * 1024].hash(&mut hasher);
        let mid = bytes.len() / 2;
        bytes[mid..mid + 16 * 1024].hash(&mut hasher);
        bytes[bytes.len() - 16 * 1024..].hash(&mut hasher);
    }
    format!("{:016x}", hasher.finish())
}

fn trim_and_save_history(app: &AppHandle, items: &mut Vec<ClipboardHistoryItem>) -> bool {
    while items.len() > MAX_CLIPBOARD_ITEMS {
        if let Some(removed) = items.pop() {
            remove_image_file_if_any(app, &removed);
        }
    }
    if save_clipboard_history(app, items).is_ok() {
        let _ = app.emit("clipboard-history-updated", &*items);
        return true;
    }
    false
}

fn record_text(app: &AppHandle, raw_text: String) -> bool {
    if !has_visible_text(&raw_text) || raw_text.len() > MAX_TEXT_BYTES {
        return false;
    }
    let fp = hash_bytes(raw_text.as_bytes());
    let mut items = load_clipboard_history(app);

    if let Some(pos) = items
        .iter()
        .position(|item| item.kind == "text" && item.fingerprint == fp)
    {
        if pos == 0 {
            return false;
        }
        let mut existing = items.remove(pos);
        existing.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        items.insert(0, existing);
    } else {
        let char_count = raw_text.chars().count();
        items.insert(
            0,
            ClipboardHistoryItem {
                id: Uuid::new_v4().to_string(),
                kind: "text".to_string(),
                text: raw_text,
                char_count,
                image_file: String::new(),
                width: 0,
                height: 0,
                file_size_bytes: 0,
                video_path: String::new(),
                file_name: String::new(),
                fingerprint: fp,
                created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            },
        );
    }

    trim_and_save_history(app, &mut items)
}

fn record_image(app: &AppHandle, img: ImageData<'_>) -> bool {
    let width = img.width as u32;
    let height = img.height as u32;
    if width < 2 || height < 2 {
        return false;
    }
    let raw_bytes = img.bytes.as_ref();
    if raw_bytes.len() > MAX_RAW_RGBA_BYTES {
        return false;
    }
    let fp = format!("img_{}x{}_{}", width, height, hash_bytes(raw_bytes));
    let mut items = load_clipboard_history(app);

    if let Some(pos) = items
        .iter()
        .position(|item| item.kind == "image" && item.fingerprint == fp)
    {
        if pos == 0 {
            return false;
        }
        let mut existing = items.remove(pos);
        existing.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        items.insert(0, existing);
        if save_clipboard_history(app, &items).is_ok() {
            let _ = app.emit("clipboard-history-updated", &items);
            return true;
        }
        return false;
    }

    let Some(rgba) = image::RgbaImage::from_raw(width, height, raw_bytes.to_vec()) else {
        return false;
    };
    let dynamic = DynamicImage::ImageRgba8(rgba);
    let mut png_buf = Vec::new();
    if dynamic
        .write_to(&mut Cursor::new(&mut png_buf), ImageFormat::Png)
        .is_err()
        || png_buf.len() > MAX_IMAGE_PNG_BYTES
    {
        return false;
    }

    let id = Uuid::new_v4().to_string();
    let filename = format!("{id}.png");
    let Ok(dir) = media_dir_path(app) else {
        return false;
    };
    let full_path = dir.join(&filename);
    if fs::write(&full_path, &png_buf).is_err() {
        return false;
    }

    items.insert(
        0,
        ClipboardHistoryItem {
            id,
            kind: "image".to_string(),
            text: String::new(),
            char_count: 0,
            image_file: filename,
            width,
            height,
            file_size_bytes: png_buf.len() as u64,
            video_path: String::new(),
            file_name: String::new(),
            fingerprint: fp,
            created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
        },
    );

    trim_and_save_history(app, &mut items)
}

pub fn record_video_path(app: &AppHandle, path: &Path) -> bool {
    let path_str = path.to_string_lossy().to_string();
    let file_name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| path_str.clone());
    let file_size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    let fp = format!("vid_{}_{}", file_size_bytes, hash_bytes(path_str.as_bytes()));

    let mut items = load_clipboard_history(app);
    if let Some(pos) = items
        .iter()
        .position(|item| item.kind == "video" && item.fingerprint == fp)
    {
        if pos == 0 {
            return false;
        }
        let mut existing = items.remove(pos);
        existing.created_at = Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
        existing.file_size_bytes = file_size_bytes;
        items.insert(0, existing);
    } else {
        items.insert(
            0,
            ClipboardHistoryItem {
                id: Uuid::new_v4().to_string(),
                kind: "video".to_string(),
                text: String::new(),
                char_count: 0,
                image_file: String::new(),
                width: 0,
                height: 0,
                file_size_bytes,
                video_path: path_str,
                file_name,
                fingerprint: fp,
                created_at: Local::now().format("%Y-%m-%d %H:%M:%S").to_string(),
            },
        );
    }

    trim_and_save_history(app, &mut items)
}

/// 按有效时长（分钟）清理过期剪贴板记录；`ttl_minutes == 0` 表示永久保留。
pub fn prune_expired_items(app: &AppHandle, ttl_minutes: u64) -> Vec<ClipboardHistoryItem> {
    let mut items = load_clipboard_history(app);
    if ttl_minutes == 0 || items.is_empty() {
        return items;
    }
    let now = Local::now();
    let max_age = chrono::Duration::minutes(ttl_minutes as i64);
    let mut changed = false;
    let mut kept = Vec::with_capacity(items.len());
    for item in items.drain(..) {
        let expired = NaiveDateTime::parse_from_str(&item.created_at, "%Y-%m-%d %H:%M:%S")
            .ok()
            .and_then(|ndt| Local.from_local_datetime(&ndt).single())
            .map(|dt| now.signed_duration_since(dt) > max_age)
            .unwrap_or(false);
        if expired {
            remove_image_file_if_any(app, &item);
            changed = true;
        } else {
            kept.push(item);
        }
    }
    if changed {
        let _ = save_clipboard_history(app, &kept);
        let _ = app.emit("clipboard-history-updated", &kept);
    }
    kept
}

pub fn get_item_image_data_url(app: &AppHandle, id: &str) -> Result<String, String> {
    let items = load_clipboard_history(app);
    let item = items
        .into_iter()
        .find(|i| i.id == id && i.kind == "image")
        .ok_or_else(|| "未找到对应的图片记录".to_string())?;
    let path = safe_media_path(app, &item.image_file)?;
    let bytes = fs::read(&path).map_err(|e| format!("读取图片缓存失败: {e}"))?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(bytes)))
}

pub fn restore_item_to_clipboard(app: &AppHandle, id: &str) -> Result<(), String> {
    let items = load_clipboard_history(app);
    let item = items
        .into_iter()
        .find(|i| i.id == id)
        .ok_or_else(|| "未找到对应的剪贴板记录".to_string())?;

    if item.kind == "video" {
        return write_clipboard_video_file(Path::new(&item.video_path));
    }

    let mut clipboard = Clipboard::new().map_err(|e| format!("访问剪贴板失败: {e}"))?;
    if item.kind == "text" {
        clipboard
            .set_text(item.text)
            .map_err(|e| format!("写入文本到剪贴板失败: {e}"))?;
    } else if item.kind == "image" {
        let path = safe_media_path(app, &item.image_file)?;
        let bytes = fs::read(&path).map_err(|e| format!("读取图片缓存失败: {e}"))?;
        let rgba = image::load_from_memory(&bytes)
            .map_err(|e| format!("解析 PNG 失败: {e}"))?
            .to_rgba8();
        let img_data = ImageData {
            width: rgba.width() as usize,
            height: rgba.height() as usize,
            bytes: Cow::Owned(rgba.into_raw()),
        };
        clipboard
            .set_image(img_data)
            .map_err(|e| format!("写入图片到剪贴板失败: {e}"))?;
    }
    Ok(())
}

pub fn delete_clipboard_item(
    app: &AppHandle,
    id: &str,
) -> Result<Vec<ClipboardHistoryItem>, String> {
    let mut items = load_clipboard_history(app);
    if let Some(pos) = items.iter().position(|i| i.id == id) {
        let removed = items.remove(pos);
        remove_image_file_if_any(app, &removed);
    }
    save_clipboard_history(app, &items)?;
    let _ = app.emit("clipboard-history-updated", &items);
    Ok(items)
}

pub fn clear_clipboard_history(app: &AppHandle) -> Result<(), String> {
    let items = load_clipboard_history(app);
    for item in &items {
        remove_image_file_if_any(app, item);
    }
    save_clipboard_history(app, &[])?;
    let _ = app.emit("clipboard-history-updated", Vec::<ClipboardHistoryItem>::new());
    Ok(())
}

/// 启动零写入系统剪贴板监听线程（与划词取词共享同一把剪贴板锁，避免并发冲突；定期清理过期记录）。
pub fn start_clipboard_watcher(
    app: AppHandle,
    enabled: Arc<AtomicBool>,
    ttl_minutes: Arc<AtomicU64>,
) {
    thread::spawn(move || {
        let mut last_seq = clipboard_seq();
        let mut tick_count: u64 = 0;

        loop {
            thread::sleep(Duration::from_millis(500));
            tick_count = tick_count.wrapping_add(1);

            // 每 15 秒自动清理一次过期剪贴板记录（内存中读取 TTL，永久保留时零磁盘 I/O）
            if tick_count % 30 == 0 {
                let ttl = ttl_minutes.load(Ordering::Relaxed);
                if ttl > 0 {
                    let _ = prune_expired_items(&app, ttl);
                }
            }

            if !enabled.load(Ordering::Relaxed) {
                last_seq = clipboard_seq();
                continue;
            }

            let cur_seq = clipboard_seq();
            if cur_seq == last_seq {
                continue;
            }

            let Ok(_guard) = selection_lock().try_lock() else {
                // 若划词取词正在持有锁，暂不更新 last_seq，下轮再检测
                continue;
            };
            last_seq = cur_seq;

            let videos = read_clipboard_video_files();
            if !videos.is_empty() {
                for v in videos {
                    let _ = record_video_path(&app, &v);
                }
                continue;
            }

            let Ok(mut clipboard) = Clipboard::new() else {
                continue;
            };

            if let Ok(text) = clipboard.get_text() {
                if has_visible_text(&text) {
                    let _ = record_text(&app, text);
                    continue;
                }
            }

            if let Ok(img) = clipboard.get_image() {
                let _ = record_image(&app, img);
            }
        }
    });
}
