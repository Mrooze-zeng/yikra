use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use image::{DynamicImage, ImageFormat, RgbaImage};
use std::io::Cursor;
use std::sync::atomic::{AtomicBool, AtomicU64};
use std::sync::Mutex;
use xcap::Monitor;

#[cfg(target_os = "macos")]
pub const MAC_SCREEN_CAPTURE_PERMISSION_ERROR: &str = "macos-screen-capture-permission-required";

#[cfg(target_os = "macos")]
mod mac_screen_capture {
    use std::sync::atomic::{AtomicBool, Ordering};

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGPreflightScreenCaptureAccess() -> bool;
        fn CGRequestScreenCaptureAccess() -> bool;
    }

    pub fn ensure_access() -> bool {
        if unsafe { CGPreflightScreenCaptureAccess() } {
            return true;
        }
        // Only prompt once per process launch; subsequent attempts still re-check preflight.
        static REQUESTED: AtomicBool = AtomicBool::new(false);
        if !REQUESTED.swap(true, Ordering::Relaxed) {
            return unsafe { CGRequestScreenCaptureAccess() };
        }
        false
    }
}

/// 缓存最近一次截取的全屏图像与尺寸，供框选窗口渲染与裁剪。
pub struct ScreenshotState {
    pub image: Mutex<Option<RgbaImage>>,
    /// 用户开始框选或进入编辑态后锁定当前显示器，避免拖动到屏幕边缘时误切屏
    pub locked: AtomicBool,
    /// 会话世代计数，确保每次新截图自动退出旧的跨屏跟随任务
    pub session_epoch: AtomicU64,
}

impl Default for ScreenshotState {
    fn default() -> Self {
        Self {
            image: Mutex::new(None),
            locked: AtomicBool::new(false),
            session_epoch: AtomicU64::new(0),
        }
    }
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapturedScreen {
    pub data_url: String,
    pub width: u32,
    pub height: u32,
}

fn encode_png_data_url(img: &DynamicImage) -> Result<String, String> {
    let mut buf = Vec::new();
    img.write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .map_err(|e| format!("PNG 编码失败: {e}"))?;
    Ok(format!("data:image/png;base64,{}", STANDARD.encode(buf)))
}

/// 截取光标所在显示器（多屏场景下自动匹配鼠标当前屏幕，失败时回退主显示器）。
pub fn capture_screen_at_cursor(
    state: &ScreenshotState,
    cursor: Option<(i32, i32)>,
) -> Result<CapturedScreen, String> {
    #[cfg(target_os = "macos")]
    if !mac_screen_capture::ensure_access() {
        return Err(MAC_SCREEN_CAPTURE_PERMISSION_ERROR.to_string());
    }

    let monitors = Monitor::all().map_err(|e| format!("枚举显示器失败: {e}"))?;
    let target_idx = if let Some((cx, cy)) = cursor {
        monitors
            .iter()
            .position(|m| {
                let mx = m.x();
                let my = m.y();
                let mw = m.width() as i32;
                let mh = m.height() as i32;
                cx >= mx && cx < mx + mw && cy >= my && cy < my + mh
            })
            .or_else(|| {
                // 若存在 DPI 舍入偏差，选择中心点距离光标最近的显示器
                monitors.iter().enumerate().min_by_key(|(_, m)| {
                    let mid_x = m.x() + m.width() as i32 / 2;
                    let mid_y = m.y() + m.height() as i32 / 2;
                    let dx = (cx - mid_x) as i64;
                    let dy = (cy - mid_y) as i64;
                    dx * dx + dy * dy
                }).map(|(i, _)| i)
            })
    } else {
        None
    };

    let monitor = match target_idx {
        Some(idx) => monitors.into_iter().nth(idx),
        None => monitors
            .into_iter()
            .find(|m| m.is_primary())
            .or_else(|| Monitor::all().ok().and_then(|mut list| list.pop())),
    }
    .ok_or_else(|| "未找到可用显示器".to_string())?;

    let rgba = monitor
        .capture_image()
        .map_err(|e| format!("截取屏幕失败: {e}"))?;
    let width = rgba.width();
    let height = rgba.height();

    let dynamic = DynamicImage::ImageRgba8(rgba.clone());
    let data_url = encode_png_data_url(&dynamic)?;

    let mut guard = state
        .image
        .lock()
        .map_err(|_| "截图缓存锁异常".to_string())?;
    *guard = Some(rgba);

    Ok(CapturedScreen {
        data_url,
        width,
        height,
    })
}

/// 根据前端传入的真实像素坐标裁剪图像，返回 PNG Base64 字符串（不含 data URL 前缀）。
pub fn crop_captured_base64(
    state: &ScreenshotState,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<String, String> {
    let guard = state
        .image
        .lock()
        .map_err(|_| "截图缓存锁异常".to_string())?;
    let rgba = guard
        .as_ref()
        .ok_or_else(|| "没有可用的截图缓存，请重新截图".to_string())?;

    if width < 8 || height < 8 {
        return Err("选区过小，请重新框选".to_string());
    }

    let safe_x = x.min(rgba.width().saturating_sub(1));
    let safe_y = y.min(rgba.height().saturating_sub(1));
    let safe_w = width.min(rgba.width() - safe_x);
    let safe_h = height.min(rgba.height() - safe_y);

    let cropped = image::imageops::crop_imm(rgba, safe_x, safe_y, safe_w, safe_h).to_image();
    let dynamic = DynamicImage::ImageRgba8(cropped);

    let mut buf = Vec::new();
    dynamic
        .write_to(&mut Cursor::new(&mut buf), ImageFormat::Png)
        .map_err(|e| format!("裁剪图片编码失败: {e}"))?;
    Ok(STANDARD.encode(buf))
}

pub fn clear_capture(state: &ScreenshotState) {
    if let Ok(mut guard) = state.image.lock() {
        *guard = None;
    }
}

/// 将前端编辑标注后的 PNG Base64 图像直接写入系统剪贴板。
pub fn copy_base64_png_to_clipboard(png_base64: &str) -> Result<(), String> {
    use arboard::{Clipboard, ImageData};
    use std::borrow::Cow;

    let clean = png_base64
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64);
    let bytes = STANDARD
        .decode(clean)
        .map_err(|e| format!("解码图片失败: {e}"))?;
    let rgba = image::load_from_memory(&bytes)
        .map_err(|e| format!("解析 PNG 失败: {e}"))?
        .to_rgba8();

    let (width, height) = (rgba.width() as usize, rgba.height() as usize);
    let img_data = ImageData {
        width,
        height,
        bytes: Cow::Owned(rgba.into_raw()),
    };

    let mut clipboard = Clipboard::new().map_err(|e| format!("访问剪贴板失败: {e}"))?;
    clipboard
        .set_image(img_data)
        .map_err(|e| format!("写入图片到剪贴板失败: {e}"))?;
    Ok(())
}

/// 将前端编辑标注后的 PNG Base64 图像保存到系统图片目录（或桌面）。
pub fn save_base64_png_to_dir(
    app: &tauri::AppHandle,
    png_base64: &str,
) -> Result<String, String> {
    use chrono::Local;
    use std::fs;
    use tauri::Manager;

    let clean = png_base64
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(png_base64);
    let bytes = STANDARD
        .decode(clean)
        .map_err(|e| format!("解码图片失败: {e}"))?;

    let base_dir = app
        .path()
        .picture_dir()
        .or_else(|_| app.path().desktop_dir())
        .map_err(|e| format!("无法获取保存目录: {e}"))?
        .join("LightTranslator");

    fs::create_dir_all(&base_dir).map_err(|e| format!("创建保存目录失败: {e}"))?;

    let filename = format!("LightTranslator_{}.png", Local::now().format("%Y%m%d_%H%M%S"));
    let full_path = base_dir.join(filename);
    fs::write(&full_path, bytes).map_err(|e| format!("保存图片失败: {e}"))?;

    Ok(full_path.to_string_lossy().to_string())
}
