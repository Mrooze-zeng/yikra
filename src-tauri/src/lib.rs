mod clipboard_history;
mod config;
mod history;
mod mouse_watch;
mod offline_ocr;
mod screen_recorder;
mod screenshot;
mod selection;
mod translator;

use arboard::Clipboard;
use clipboard_history::{
    clear_clipboard_history, delete_clipboard_item, get_item_image_data_url, prune_expired_items,
    restore_item_to_clipboard, start_clipboard_watcher, ClipboardHistoryItem, ClipboardWatchState,
};
use config::{load_config, save_config, AppConfig};
use history::{append_history, clear_history, delete_history_item, load_history, HistoryItem};
use mouse_watch::{start_mouse_watcher, MouseWatchState};
use screen_recorder::{
    cancel_recording as cancel_screen_recording, get_status as get_recording_status,
    start_recording as start_screen_recording, stop_recording as stop_screen_recording,
    RecordingStatus, ScreenRecorderState,
};
use screenshot::{
    capture_screen_at_cursor, clear_capture, copy_base64_png_to_clipboard, crop_captured_base64,
    save_base64_png_to_dir, ScreenshotState,
};
use selection::{get_selected_text, has_visible_text, trigger_paste};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WindowEvent};
use tauri_plugin_autostart::{MacosLauncher, ManagerExt};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use translator::{
    generate_reply_suggestions, ocr_and_translate_image, translate_text, ReplyResult,
    TranslationResult,
};

/// 缓存最近一次划词捕获的文本，供动作条「翻译 / 复制」按钮直接消费。
#[derive(Default)]
struct SelectionState {
    text: Mutex<String>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct PopupPayload {
    mode: String, // "selection" | "screenshot"
    source_text: String,
    translated_text: String,
    detected_lang: String,
    target_lang: String,
    engine: String,
    loading: bool,
    error: Option<String>,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ReplyPayload {
    source_text: String,
    loading: bool,
    error: Option<String>,
    result: Option<ReplyResult>,
}

fn show_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let _ = win.show();
        let _ = win.unminimize();
        let _ = win.set_focus();
    }
}

fn toggle_main_window(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("main") {
        let is_visible = win.is_visible().unwrap_or(false);
        let is_minimized = win.is_minimized().unwrap_or(false);
        if is_visible && !is_minimized {
            let _ = win.hide();
        } else {
            let _ = win.show();
            let _ = win.unminimize();
            let _ = win.set_focus();
        }
    }
}

fn monitor_bounds_at_cursor(
    app: &AppHandle,
    win: &tauri::WebviewWindow,
    pos: PhysicalPosition<f64>,
) -> Option<(f64, f64, f64, f64, f64)> {
    let mon = app
        .monitor_from_point(pos.x, pos.y)
        .ok()
        .flatten()
        .or_else(|| {
            app.available_monitors().ok()?.into_iter().find(|m| {
                let mp = m.position();
                let ms = m.size();
                pos.x >= mp.x as f64
                    && pos.x < mp.x as f64 + ms.width as f64
                    && pos.y >= mp.y as f64
                    && pos.y < mp.y as f64 + ms.height as f64
            })
        })
        .or_else(|| win.current_monitor().ok().flatten())?;
    let mp = mon.position();
    let ms = mon.size();
    Some((
        mp.x as f64,
        mp.y as f64,
        ms.width as f64,
        ms.height as f64,
        mon.scale_factor(),
    ))
}

fn show_popup_near_cursor(app: &AppHandle) {
    if let Some(popup) = app.get_webview_window("popup") {
        if let Ok(pos) = app.cursor_position() {
            let mut x = pos.x + 14.0;
            let mut y = pos.y + 14.0;

            if let Some((mx, my, mw, mh, scale)) = monitor_bounds_at_cursor(app, &popup, pos) {
                let (w, h) = (440.0 * scale, 340.0 * scale);
                if x > mx + mw - w - 16.0 {
                    x = (pos.x - w - 14.0).max(mx + 12.0);
                }
                if y > my + mh - h - 48.0 {
                    y = (pos.y - h - 14.0).max(my + 12.0);
                }
            }

            let _ = popup.set_position(PhysicalPosition::new(x as i32, y as i32));
        }
        let _ = popup.show();
        let _ = popup.set_focus();
    }
}

static EFFECTIVE_DARK: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static EFFECTIVE_DARK_SET: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

fn is_effective_dark(app: &AppHandle, theme_mode: &str) -> bool {
    match theme_mode {
        "dark" => true,
        "light" => false,
        _ => {
            if EFFECTIVE_DARK_SET.load(Ordering::Relaxed) {
                EFFECTIVE_DARK.load(Ordering::Relaxed)
            } else {
                app.get_webview_window("main")
                    .and_then(|w| w.theme().ok())
                    .map(|t| matches!(t, tauri::Theme::Dark))
                    .unwrap_or(false)
            }
        }
    }
}

#[tauri::command]
fn set_effective_dark_cmd(app: AppHandle, is_dark: bool) {
    EFFECTIVE_DARK.store(is_dark, Ordering::Relaxed);
    EFFECTIVE_DARK_SET.store(true, Ordering::Relaxed);
    let theme_mode = load_config(&app).theme;
    sync_main_window_native_theme(&app, is_dark, &theme_mode);
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.emit("toolbar-theme-sync", is_dark);
    }
}

fn theme_inject_js(is_dark: bool) -> &'static str {
    if is_dark {
        "document.documentElement.classList.add('dark');document.documentElement.style.colorScheme='dark';"
    } else {
        "document.documentElement.classList.remove('dark');document.documentElement.style.colorScheme='light';"
    }
}

fn sync_main_window_native_theme(app: &AppHandle, is_dark: bool, theme_mode: &str) {
    if let Some(main_win) = app.get_webview_window("main") {
        let native_theme = match theme_mode {
            "dark" => Some(tauri::Theme::Dark),
            "light" => Some(tauri::Theme::Light),
            _ => Some(if is_dark {
                tauri::Theme::Dark
            } else {
                tauri::Theme::Light
            }),
        };
        let _ = main_win.set_theme(native_theme);
    }
}

fn sync_aux_windows_theme(app: &AppHandle, theme_mode: &str) {
    let is_dark = is_effective_dark(app, theme_mode);
    sync_main_window_native_theme(app, is_dark, theme_mode);
    let js = theme_inject_js(is_dark);
    for label in ["screenshot", "popup", "toolbar", "clipboard_popup"] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.eval(js);
        }
    }
}

fn reveal_toolbar_window(app: &AppHandle) {
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
        let _ = toolbar.set_always_on_top(true);
        let _ = toolbar.show();
        #[cfg(target_os = "windows")]
        if let Ok(hwnd) = toolbar.hwnd() {
            use windows_sys::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
            };
            unsafe {
                SetWindowPos(
                    hwnd.0 as *mut core::ffi::c_void,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

fn show_toolbar_near_cursor(app: &AppHandle) {
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        // 优先定位到选中文本的锚点（拖拽取选区顶部中点，双击取词语位置），而非异步结束后的鼠标停留处
        let anchor_opt = mouse_watch::take_last_selection_anchor();
        let target_pos = if let Some((ax, ay, is_logical)) = anchor_opt {
            if is_logical {
                let scale = app
                    .cursor_position()
                    .ok()
                    .and_then(|cp| monitor_bounds_at_cursor(app, &toolbar, cp))
                    .map(|(_, _, _, _, s)| s)
                    .or_else(|| toolbar.scale_factor().ok())
                    .unwrap_or(1.0);
                Some(PhysicalPosition::new(ax * scale, ay * scale))
            } else {
                Some(PhysicalPosition::new(ax, ay))
            }
        } else {
            app.cursor_position().ok()
        };

        if let Some(pos) = target_pos {
            let (x, y) = if let Some((mx, my, mw, _mh, scale)) =
                monitor_bounds_at_cursor(app, &toolbar, pos)
            {
                let (bar_w, bar_h) = (116.0 * scale, 42.0 * scale);
                let x =
                    (pos.x - bar_w / 2.0).clamp(mx + 8.0, (mx + mw - bar_w - 8.0).max(mx + 8.0));
                let mut y = pos.y - bar_h - 8.0 * scale;
                if y < my + 8.0 {
                    y = pos.y + 12.0 * scale;
                }
                (x, y)
            } else {
                (pos.x - 58.0, pos.y - 50.0)
            };

            let _ = toolbar.set_position(PhysicalPosition::new(x as i32, y as i32));
            mouse_watch::capture_toolbar_anchor(x as i32, y as i32);
        }
        // 先让前端在隐藏状态下按真实主题完成绘制，再由前端回调 reveal_toolbar_cmd 显示，彻底杜绝闪烁与黑白交替
        let is_dark = is_effective_dark(app, &load_config(app).theme);
        let _ = toolbar.emit("toolbar-prepare", is_dark);
    }
}

#[tauri::command]
fn reveal_toolbar_cmd(app: AppHandle) {
    reveal_toolbar_window(&app);
}

fn toggle_clipboard_popup(app: AppHandle) {
    let Some(win) = app.get_webview_window("clipboard_popup") else {
        return;
    };
    if win.is_visible().unwrap_or(false) {
        let _ = win.hide();
        return;
    }

    if let Ok(pos) = app.cursor_position() {
        let (x, y) =
            if let Some((mx, my, mw, mh, scale)) = monitor_bounds_at_cursor(&app, &win, pos) {
                let (w, h) = (360.0 * scale, 440.0 * scale);
                let min_x = mx + 10.0;
                let max_x = (mx + mw - w - 10.0).max(min_x);
                let min_y = my + 10.0;
                let max_y = (my + mh - h - 48.0).max(min_y);
                (
                    (pos.x - w / 2.0).clamp(min_x, max_x),
                    (pos.y + 12.0).clamp(min_y, max_y),
                )
            } else {
                (pos.x, pos.y)
            };
        let _ = win.set_position(PhysicalPosition::new(x as i32, y as i32));
    }

    let items = prune_expired_items(&app, load_config(&app).clipboard_ttl_minutes);
    let _ = app.emit("clipboard-history-updated", &items);
    let _ = win.show();
    let _ = win.set_focus();
}

fn translate_text_into_popup(app: AppHandle, selected: String) {
    tauri::async_runtime::spawn(async move {
        let cfg = load_config(&app);
        show_popup_near_cursor(&app);

        let _ = app.emit(
            "popup-update",
            PopupPayload {
                mode: "selection".into(),
                source_text: selected.clone(),
                translated_text: String::new(),
                detected_lang: cfg.source_lang.clone(),
                target_lang: cfg.target_lang.clone(),
                engine: cfg.text_engine.clone(),
                loading: true,
                error: None,
            },
        );

        match translate_text(&cfg, &selected, &cfg.source_lang, &cfg.target_lang, None).await {
            Ok(res) => {
                if cfg.auto_copy_result {
                    if let Ok(mut cb) = Clipboard::new() {
                        let _ = cb.set_text(res.translated_text.clone());
                    }
                }
                let _ = append_history(
                    &app,
                    res.source_text.clone(),
                    res.translated_text.clone(),
                    res.detected_lang.clone(),
                    res.target_lang.clone(),
                    res.engine.clone(),
                    "selection",
                );
                let _ = app.emit("history-updated", ());
                let _ = app.emit(
                    "popup-update",
                    PopupPayload {
                        mode: "selection".into(),
                        source_text: res.source_text,
                        translated_text: res.translated_text,
                        detected_lang: res.detected_lang,
                        target_lang: res.target_lang,
                        engine: res.engine,
                        loading: false,
                        error: None,
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "popup-update",
                    PopupPayload {
                        mode: "selection".into(),
                        source_text: selected,
                        translated_text: String::new(),
                        detected_lang: cfg.source_lang,
                        target_lang: cfg.target_lang,
                        engine: cfg.text_engine,
                        loading: false,
                        error: Some(err),
                    },
                );
            }
        }
    });
}

fn trigger_selection_translate(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let selected = match tokio::task::spawn_blocking(get_selected_text).await {
            Ok(Ok(text)) => text,
            Ok(Err(err)) => {
                show_popup_near_cursor(&app);
                let _ = app.emit(
                    "popup-update",
                    PopupPayload {
                        mode: "selection".into(),
                        source_text: String::new(),
                        translated_text: String::new(),
                        detected_lang: "auto".into(),
                        target_lang: load_config(&app).target_lang,
                        engine: "google".into(),
                        loading: false,
                        error: Some(err),
                    },
                );
                return;
            }
            Err(e) => {
                log::error!("划词任务异常: {e}");
                return;
            }
        };

        let cfg = load_config(&app);
        if cfg.selection_mode == "toolbar" {
            let state = app.state::<SelectionState>();
            if let Ok(mut guard) = state.text.lock() {
                *guard = selected;
            }
            if let Some(popup) = app.get_webview_window("popup") {
                let _ = popup.hide();
            }
            show_toolbar_near_cursor(&app);
        } else {
            translate_text_into_popup(app, selected);
        }
    });
}

fn trigger_selection_silent(app: AppHandle) {
    static PERMISSION_NOTICE_SHOWN: AtomicBool = AtomicBool::new(false);
    tauri::async_runtime::spawn(async move {
        // 如果悬浮动作条当前正显示，跳过新的静默取词，避免覆盖已选中的文本
        if let Some(toolbar) = app.get_webview_window("toolbar") {
            if toolbar.is_visible().unwrap_or(false) {
                return;
            }
        }
        // 给浏览器/编辑器留一点时间完成选区状态更新
        tokio::time::sleep(std::time::Duration::from_millis(70)).await;
        let selected = match tokio::task::spawn_blocking(get_selected_text).await {
            Ok(Ok(text)) => {
                PERMISSION_NOTICE_SHOWN.store(false, Ordering::Relaxed);
                text
            }
            Ok(Err(err)) if err == selection::MAC_ACCESSIBILITY_PERMISSION_ERROR => {
                if !PERMISSION_NOTICE_SHOWN.swap(true, Ordering::Relaxed) {
                    show_popup_near_cursor(&app);
                    let _ = app.emit(
                        "popup-update",
                        PopupPayload {
                            mode: "selection".into(),
                            source_text: String::new(),
                            translated_text: String::new(),
                            detected_lang: "auto".into(),
                            target_lang: load_config(&app).target_lang,
                            engine: "google".into(),
                            loading: false,
                            error: Some(err),
                        },
                    );
                }
                return;
            }
            _ => return,
        };
        if !has_visible_text(&selected) {
            return;
        }
        let cfg = load_config(&app);
        if cfg.selection_mode == "toolbar" {
            let state = app.state::<SelectionState>();
            if let Ok(mut guard) = state.text.lock() {
                *guard = selected;
            }
            if let Some(popup) = app.get_webview_window("popup") {
                if popup.is_visible().unwrap_or(false) {
                    return;
                }
            }
            show_toolbar_near_cursor(&app);
        } else {
            translate_text_into_popup(app, selected);
        }
    });
}

fn xcap_cursor_for_bounds(
    pos: PhysicalPosition<f64>,
    bounds: Option<(f64, f64, f64, f64, f64)>,
) -> (i32, i32) {
    // macOS 下 xcap Monitor::x/y/width/height 为逻辑点坐标，Windows 下为物理像素坐标
    #[cfg(target_os = "macos")]
    {
        let scale = bounds.map(|(_, _, _, _, s)| s).unwrap_or(1.0);
        return (
            (pos.x / scale).round() as i32,
            (pos.y / scale).round() as i32,
        );
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bounds;
        (pos.x.round() as i32, pos.y.round() as i32)
    }
}

fn trigger_screenshot(app: AppHandle) {
    trigger_screenshot_with_mode(app, "screenshot");
}

fn trigger_screenshot_with_mode(app: AppHandle, mode: &'static str) {
    let state = app.state::<ScreenshotState>();
    let epoch = state.session_epoch.fetch_add(1, Ordering::Relaxed) + 1;
    state.locked.store(false, Ordering::Relaxed);

    // 先隐藏悬浮窗，避免遮挡截图
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.hide();
    }

    let cursor_pos = app.cursor_position().ok();
    let target_bounds = cursor_pos.and_then(|pos| {
        app.get_webview_window("screenshot")
            .and_then(|w| monitor_bounds_at_cursor(&app, &w, pos))
    });
    let xcap_cursor = cursor_pos.map(|pos| xcap_cursor_for_bounds(pos, target_bounds));

    match capture_screen_at_cursor(&state, xcap_cursor) {
        Ok(captured) => {
            if let Some(win) = app.get_webview_window("screenshot") {
                let _ = win.set_decorations(false);
                let _ = win.set_always_on_top(true);
                if let Some((mx, my, mw, mh, _scale)) = target_bounds {
                    let _ = win.set_position(PhysicalPosition::new(mx as i32, my as i32));
                    let _ = win.set_size(tauri::PhysicalSize::new(mw as u32, mh as u32));
                } else if let Ok(Some(monitor)) =
                    win.primary_monitor().or_else(|_| win.current_monitor())
                {
                    let _ = win.set_position(*monitor.position());
                    let _ = win.set_size(*monitor.size());
                }
                let _ = win.show();
                let _ = win.set_focus();
                let (origin_x, origin_y, scale_factor) = target_bounds
                    .map(|(mx, my, _, _, s)| (mx as i32, my as i32, s))
                    .unwrap_or((0, 0, 1.0));
                let _ = win.emit(
                    "screenshot-captured",
                    serde_json::json!({
                        "dataUrl": captured.data_url,
                        "width": captured.width,
                        "height": captured.height,
                        "mode": mode,
                        "originX": origin_x,
                        "originY": origin_y,
                        "scaleFactor": scale_factor,
                    }),
                );

                // 未开始框选前，随鼠标跨屏自动切换并重截目标显示器
                let initial_key = target_bounds
                    .map(|(mx, my, mw, mh, _)| (mx as i32, my as i32, mw as u32, mh as u32));
                let app_follow = app.clone();
                tauri::async_runtime::spawn(async move {
                    let mut active_key = initial_key;
                    loop {
                        tokio::time::sleep(std::time::Duration::from_millis(90)).await;
                        let st = app_follow.state::<ScreenshotState>();
                        if st.session_epoch.load(Ordering::Relaxed) != epoch {
                            break;
                        }
                        let Some(sw) = app_follow.get_webview_window("screenshot") else {
                            break;
                        };
                        if !sw.is_visible().unwrap_or(false) {
                            break;
                        }
                        if st.locked.load(Ordering::Relaxed) {
                            continue;
                        }
                        let Ok(pos) = app_follow.cursor_position() else {
                            continue;
                        };
                        let Some(bounds) = monitor_bounds_at_cursor(&app_follow, &sw, pos) else {
                            continue;
                        };
                        let key = (
                            bounds.0 as i32,
                            bounds.1 as i32,
                            bounds.2 as u32,
                            bounds.3 as u32,
                        );
                        if active_key == Some(key) {
                            continue;
                        }
                        // 新屏幕此时无遮罩覆盖，先截图再切窗避免闪烁
                        let next_cursor = Some(xcap_cursor_for_bounds(pos, Some(bounds)));
                        let app_cap = app_follow.clone();
                        let cap_res = tokio::task::spawn_blocking(move || {
                            let s = app_cap.state::<ScreenshotState>();
                            capture_screen_at_cursor(&s, next_cursor)
                        })
                        .await;
                        let Ok(Ok(next_captured)) = cap_res else {
                            continue;
                        };
                        let st_after = app_follow.state::<ScreenshotState>();
                        if st_after.session_epoch.load(Ordering::Relaxed) != epoch
                            || st_after.locked.load(Ordering::Relaxed)
                            || !sw.is_visible().unwrap_or(false)
                        {
                            break;
                        }
                        let _ = sw.emit(
                            "screenshot-captured",
                            serde_json::json!({
                                "dataUrl": next_captured.data_url,
                                "width": next_captured.width,
                                "height": next_captured.height,
                                "mode": mode,
                                "originX": key.0,
                                "originY": key.1,
                                "scaleFactor": bounds.4,
                                "isSwitch": true,
                                "targetX": key.0,
                                "targetY": key.1,
                                "targetW": key.2,
                                "targetH": key.3,
                            }),
                        );
                        active_key = Some(key);
                    }
                });
            }
        }
        Err(err) => {
            show_popup_near_cursor(&app);
            let _ = app.emit(
                "popup-update",
                PopupPayload {
                    mode: "screenshot".into(),
                    source_text: String::new(),
                    translated_text: String::new(),
                    detected_lang: "auto".into(),
                    target_lang: load_config(&app).target_lang,
                    engine: "vision".into(),
                    loading: false,
                    error: Some(err),
                },
            );
        }
    }
}

fn register_shortcuts(app: &AppHandle, cfg: &AppConfig) -> Result<(), String> {
    let gs = app.global_shortcut();
    let _ = gs.unregister_all();
    let mut errors = Vec::new();

    if !cfg.selection_shortcut.trim().is_empty() {
        match cfg.selection_shortcut.parse::<Shortcut>() {
            Ok(sc) => {
                let app_clone = app.clone();
                if let Err(e) = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        trigger_selection_translate(app_clone.clone());
                    }
                }) {
                    errors.push(format!("划词快捷键 ({}) 冲突或注册失败: {e}", cfg.selection_shortcut));
                }
            }
            Err(e) => errors.push(format!("划词快捷键格式无效 ({}): {e}", cfg.selection_shortcut)),
        }
    }

    if !cfg.screenshot_shortcut.trim().is_empty() {
        match cfg.screenshot_shortcut.parse::<Shortcut>() {
            Ok(sc) => {
                let app_clone = app.clone();
                if let Err(e) = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        trigger_screenshot(app_clone.clone());
                    }
                }) {
                    errors.push(format!("截图快捷键 ({}) 冲突或注册失败: {e}", cfg.screenshot_shortcut));
                }
            }
            Err(e) => errors.push(format!("截图快捷键格式无效 ({}): {e}", cfg.screenshot_shortcut)),
        }
    }

    if !cfg.clipboard_shortcut.trim().is_empty() {
        match cfg.clipboard_shortcut.parse::<Shortcut>() {
            Ok(sc) => {
                let app_clone = app.clone();
                if let Err(e) = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_clipboard_popup(app_clone.clone());
                    }
                }) {
                    errors.push(format!("剪贴板快捷键 ({}) 冲突或注册失败: {e}", cfg.clipboard_shortcut));
                }
            }
            Err(e) => errors.push(format!("剪贴板快捷键格式无效 ({}): {e}", cfg.clipboard_shortcut)),
        }
    }

    if !cfg.recording_shortcut.trim().is_empty() {
        match cfg.recording_shortcut.parse::<Shortcut>() {
            Ok(sc) => {
                let app_clone = app.clone();
                if let Err(e) = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_screen_recording(app_clone.clone());
                    }
                }) {
                    errors.push(format!("录屏快捷键 ({}) 冲突或注册失败: {e}", cfg.recording_shortcut));
                }
            }
            Err(e) => errors.push(format!("录屏快捷键格式无效 ({}): {e}", cfg.recording_shortcut)),
        }
    }

    if !cfg.open_window_shortcut.trim().is_empty() {
        match cfg.open_window_shortcut.parse::<Shortcut>() {
            Ok(sc) => {
                let app_clone = app.clone();
                if let Err(e) = gs.on_shortcut(sc, move |_app, _shortcut, event| {
                    if event.state == ShortcutState::Pressed {
                        toggle_main_window(&app_clone);
                    }
                }) {
                    errors.push(format!(
                        "打开主界面快捷键 ({}) 冲突或注册失败: {e}",
                        cfg.open_window_shortcut
                    ));
                }
            }
            Err(e) => errors.push(format!(
                "打开主界面快捷键格式无效 ({}): {e}",
                cfg.open_window_shortcut
            )),
        }
    }

    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join("；"))
    }
}

#[cfg(target_os = "windows")]
fn show_window_topmost_noactivate_at(win: &tauri::WebviewWindow, x: i32, y: i32, w: i32, h: i32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE, SWP_SHOWWINDOW,
    };
    if let Ok(hwnd) = win.hwnd() {
        unsafe {
            SetWindowPos(
                hwnd.0 as *mut core::ffi::c_void,
                HWND_TOPMOST,
                x,
                y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

fn show_recording_bar(app: &AppHandle) {
    let Some(win) = app.get_webview_window("recording_bar") else {
        return;
    };
    let _ = win.set_decorations(false);
    let _ = win.set_always_on_top(true);
    let (x, y, w, h) = if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let pos = monitor.position();
        let bar_w = (248.0 * scale).round() as i32;
        let bar_h = (52.0 * scale).round() as i32;
        let x = pos.x + ((monitor.size().width as i32 - bar_w) / 2).max(0);
        let y = pos.y + (20.0 * scale).round() as i32;
        (x, y, bar_w, bar_h)
    } else {
        (400, 20, 248, 52)
    };
    #[cfg(target_os = "windows")]
    show_window_topmost_noactivate_at(&win, x, y, w, h);
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win.set_size(tauri::PhysicalSize::new(w as u32, h as u32));
        let _ = win.set_position(PhysicalPosition::new(x, y));
        let _ = win.show();
        let _ = win.set_always_on_top(true);
    }
}

#[cfg(target_os = "windows")]
fn hide_window_win32(win: &tauri::WebviewWindow) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_NOTOPMOST, SWP_HIDEWINDOW, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SW_HIDE,
    };
    if let Ok(hwnd) = win.hwnd() {
        let h = hwnd.0 as *mut core::ffi::c_void;
        unsafe {
            SetWindowPos(
                h,
                HWND_NOTOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_HIDEWINDOW,
            );
            ShowWindow(h, SW_HIDE);
        }
    }
}

fn hide_recording_bar(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("recording_bar") {
        #[cfg(target_os = "windows")]
        hide_window_win32(&win);
        let _ = win.hide();
    }
}

fn show_recording_frame(app: &AppHandle, region: Option<(i32, i32, u32, u32)>) {
    let Some((x, y, w, h)) = region else {
        hide_recording_frame(app);
        return;
    };
    let Some(win) = app.get_webview_window("recording_frame") else {
        return;
    };
    const PAD: i32 = 2;
    let fx = x - PAD;
    let fy = y - PAD;
    let fw = w.saturating_add((PAD * 2) as u32);
    let fh = h.saturating_add((PAD * 2) as u32);
    let _ = win.set_decorations(false);
    let _ = win.set_always_on_top(true);
    let _ = win.set_ignore_cursor_events(true);
    #[cfg(target_os = "windows")]
    show_window_topmost_noactivate_at(&win, fx, fy, fw as i32, fh as i32);
    #[cfg(not(target_os = "windows"))]
    {
        let _ = win.set_position(PhysicalPosition::new(fx, fy));
        let _ = win.set_size(tauri::PhysicalSize::new(fw, fh));
        let _ = win.show();
        let _ = win.set_always_on_top(true);
    }
}

fn hide_recording_frame(app: &AppHandle) {
    if let Some(win) = app.get_webview_window("recording_frame") {
        #[cfg(target_os = "windows")]
        hide_window_win32(&win);
        let _ = win.hide();
    }
}

fn toggle_screen_recording(app: AppHandle) {
    let state = app.state::<ScreenRecorderState>();
    let is_active = get_recording_status(&state).recording;
    if is_active {
        let app_stop = app.clone();
        std::thread::spawn(move || {
            let st = app_stop.state::<ScreenRecorderState>();
            match stop_screen_recording(&app_stop, &st) {
                Ok(path) => {
                    hide_recording_bar(&app_stop);
                    hide_recording_frame(&app_stop);
                    let _ = app_stop.emit("recording-saved", path);
                }
                Err(err) => {
                    hide_recording_bar(&app_stop);
                    hide_recording_frame(&app_stop);
                    show_main_window(&app_stop);
                    let _ = app_stop.emit("recording-error", err);
                }
            }
        });
    } else {
        trigger_screenshot_with_mode(app, "record");
    }
}

fn format_shortcut_for_menu(shortcut: &str) -> String {
    #[cfg(target_os = "macos")]
    {
        let mut modifiers = Vec::new();
        let mut key = String::new();
        for part in shortcut
            .split('+')
            .map(str::trim)
            .filter(|part| !part.is_empty())
        {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => modifiers.push("⌃"),
                "alt" | "option" => modifiers.push("⌥"),
                "shift" => modifiers.push("⇧"),
                "super" | "meta" | "cmd" | "command" => modifiers.push("⌘"),
                _ => key = part.to_string(),
            }
        }
        modifiers.sort_by_key(|symbol| match *symbol {
            "⌃" => 0,
            "⌥" => 1,
            "⇧" => 2,
            "⌘" => 3,
            _ => 4,
        });
        return modifiers
            .into_iter()
            .chain((!key.is_empty()).then_some(key.as_str()))
            .collect::<Vec<_>>()
            .join(" + ");
    }
    #[cfg(not(target_os = "macos"))]
    {
        shortcut.to_string()
    }
}

// ---------------- Tauri Commands ----------------

#[tauri::command]
fn get_config(app: AppHandle) -> AppConfig {
    // 以 config.json 中用户保存的偏好为准，避免更新重装后注册表瞬时重置导致界面误显示为未选中
    load_config(&app)
}

#[cfg(target_os = "windows")]
fn read_windows_apps_use_dark() -> Option<bool> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("reg")
        .args([
            "query",
            r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            "/v",
            "AppsUseLightTheme",
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    if stdout.contains("0x0") {
        Some(true)
    } else if stdout.contains("0x1") {
        Some(false)
    } else {
        None
    }
}

#[tauri::command]
fn set_theme_cmd(app: AppHandle, theme: String) -> Result<AppConfig, String> {
    let mut cfg = load_config(&app);
    cfg.theme = match theme.as_str() {
        "dark" => "dark".to_string(),
        "light" => "light".to_string(),
        _ => "system".to_string(),
    };
    save_config(&app, &cfg)?;

    let effective = match cfg.theme.as_str() {
        "dark" => true,
        "light" => false,
        _ => {
            #[cfg(target_os = "windows")]
            {
                read_windows_apps_use_dark().unwrap_or_else(|| is_effective_dark(&app, "system"))
            }
            #[cfg(not(target_os = "windows"))]
            {
                is_effective_dark(&app, "system")
            }
        }
    };
    EFFECTIVE_DARK.store(effective, Ordering::Relaxed);
    EFFECTIVE_DARK_SET.store(true, Ordering::Relaxed);
    // 用真实计算出的 effective 同步主窗口原生标题栏与所有辅助窗口
    sync_main_window_native_theme(&app, effective, &cfg.theme);
    let js = theme_inject_js(effective);
    for label in ["screenshot", "popup", "toolbar", "clipboard_popup"] {
        if let Some(w) = app.get_webview_window(label) {
            let _ = w.eval(js);
        }
    }
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.emit("toolbar-theme-sync", effective);
    }
    let _ = app.emit("config-updated", cfg.clone());
    let _ = app.emit("theme-effective-sync", effective);
    Ok(cfg)
}

#[tauri::command]
fn update_config(
    app: AppHandle,
    watch: State<'_, MouseWatchState>,
    clip_watch: State<'_, ClipboardWatchState>,
    config: AppConfig,
) -> Result<AppConfig, String> {
    // 优先落盘保存配置，避免单个快捷键冲突或开机启动注册表异常导致所有设置丢失
    save_config(&app, &config)?;
    watch.set_enabled(config.auto_selection_toolbar);
    clip_watch.set_enabled(config.enable_clipboard_history);
    clip_watch.set_ttl_minutes(config.clipboard_ttl_minutes);

    let mut warnings = Vec::new();
    if let Err(err) = register_shortcuts(&app, &config) {
        warnings.push(err);
    }

    let autolaunch = app.autolaunch();
    if config.autostart {
        if let Err(err) = autolaunch.enable() {
            warnings.push(format!("开启开机启动失败: {err}"));
        }
    } else {
        let _ = autolaunch.disable();
    }

    let _ = prune_expired_items(&app, config.clipboard_ttl_minutes);
    sync_aux_windows_theme(&app, &config.theme);
    let _ = app.emit("config-updated", config.clone());

    if !warnings.is_empty() {
        return Err(warnings.join("；"));
    }
    Ok(config)
}

#[tauri::command]
async fn translate_cmd(
    app: AppHandle,
    text: String,
    source_lang: String,
    target_lang: String,
    engine: Option<String>,
    mode: Option<String>,
) -> Result<TranslationResult, String> {
    let cfg = load_config(&app);
    let res = translate_text(&cfg, &text, &source_lang, &target_lang, engine.as_deref()).await?;
    let record_mode = mode.unwrap_or_else(|| "manual".to_string());
    let _ = append_history(
        &app,
        res.source_text.clone(),
        res.translated_text.clone(),
        res.detected_lang.clone(),
        res.target_lang.clone(),
        res.engine.clone(),
        &record_mode,
    );
    let _ = app.emit("history-updated", ());
    Ok(res)
}

#[tauri::command]
fn get_history(app: AppHandle) -> Vec<HistoryItem> {
    load_history(&app)
}

#[tauri::command]
fn remove_history_item(app: AppHandle, id: String) -> Result<Vec<HistoryItem>, String> {
    delete_history_item(&app, &id)
}

#[tauri::command]
fn clear_all_history(app: AppHandle) -> Result<(), String> {
    clear_history(&app)
}

#[tauri::command]
fn get_clipboard_history_cmd(app: AppHandle) -> Vec<ClipboardHistoryItem> {
    let ttl = load_config(&app).clipboard_ttl_minutes;
    prune_expired_items(&app, ttl)
}

#[tauri::command]
fn get_clipboard_item_image_cmd(app: AppHandle, id: String) -> Result<String, String> {
    get_item_image_data_url(&app, &id)
}

#[tauri::command]
fn restore_clipboard_item_cmd(app: AppHandle, id: String) -> Result<(), String> {
    restore_item_to_clipboard(&app, &id)
}

#[tauri::command]
fn remove_clipboard_item_cmd(
    app: AppHandle,
    id: String,
) -> Result<Vec<ClipboardHistoryItem>, String> {
    delete_clipboard_item(&app, &id)
}

#[tauri::command]
fn clear_all_clipboard_history_cmd(app: AppHandle) -> Result<(), String> {
    clear_clipboard_history(&app)
}

#[tauri::command]
fn set_clipboard_watch_enabled_cmd(
    app: AppHandle,
    clip_watch: State<'_, ClipboardWatchState>,
    enabled: bool,
) -> Result<AppConfig, String> {
    clip_watch.set_enabled(enabled);
    let mut cfg = load_config(&app);
    cfg.enable_clipboard_history = enabled;
    save_config(&app, &cfg)?;
    let _ = app.emit("config-updated", cfg.clone());
    Ok(cfg)
}

#[tauri::command]
fn suspend_shortcuts_cmd(app: AppHandle) {
    let _ = app.global_shortcut().unregister_all();
}

#[tauri::command]
fn resume_shortcuts_cmd(app: AppHandle) {
    let cfg = load_config(&app);
    if let Err(err) = register_shortcuts(&app, &cfg) {
        log::warn!("恢复全局快捷键失败: {err}");
    }
}

#[tauri::command]
fn hide_clipboard_popup_cmd(app: AppHandle) {
    if let Some(win) = app.get_webview_window("clipboard_popup") {
        let _ = win.hide();
    }
}

#[tauri::command]
fn paste_clipboard_item_cmd(app: AppHandle, id: String) -> Result<(), String> {
    restore_item_to_clipboard(&app, &id)?;
    if let Some(win) = app.get_webview_window("clipboard_popup") {
        let _ = win.hide();
    }
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(80)).await;
        let _ = tokio::task::spawn_blocking(trigger_paste).await;
    });
    Ok(())
}

#[tauri::command]
fn start_screenshot_cmd(app: AppHandle) -> Result<(), String> {
    trigger_screenshot(app);
    Ok(())
}

#[tauri::command]
fn apply_screenshot_bounds_cmd(
    app: AppHandle,
    state: State<'_, ScreenshotState>,
    x: i32,
    y: i32,
    w: u32,
    h: u32,
) {
    if state.locked.load(Ordering::Relaxed) {
        return;
    }
    if let Some(win) = app.get_webview_window("screenshot") {
        if win.is_visible().unwrap_or(false) {
            let _ = win.set_position(PhysicalPosition::new(x, y));
            let _ = win.set_size(tauri::PhysicalSize::new(w, h));
            let _ = win.set_focus();
        }
    }
}

#[tauri::command]
fn set_screenshot_locked_cmd(state: State<'_, ScreenshotState>, locked: bool) {
    state.locked.store(locked, Ordering::Relaxed);
}

#[tauri::command]
fn cancel_screenshot_cmd(app: AppHandle, state: State<'_, ScreenshotState>) {
    state.locked.store(false, Ordering::Relaxed);
    state.session_epoch.fetch_add(1, Ordering::Relaxed);
    clear_capture(&state);
    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.hide();
    }
}

async fn run_screenshot_ocr_and_popup(app: AppHandle, base64_img: String) {
    let cfg = load_config(&app);
    let use_offline = cfg.ocr_engine != "vision";
    let engine_label = if use_offline {
        format!("offline-ocr+{}", cfg.text_engine)
    } else {
        format!("vision:{}", cfg.ocr_model)
    };

    show_popup_near_cursor(&app);
    let _ = app.emit(
        "popup-update",
        PopupPayload {
            mode: "screenshot".into(),
            source_text: if use_offline {
                "正在本地离线识别截图文字…".into()
            } else {
                "正在识别截图文字…".into()
            },
            translated_text: String::new(),
            detected_lang: "auto".into(),
            target_lang: cfg.target_lang.clone(),
            engine: engine_label.clone(),
            loading: true,
            error: None,
        },
    );

    let ocr_result: Result<TranslationResult, String> = if use_offline {
        let img_clone = base64_img.clone();
        let preferred_lang = if cfg.ocr_lang != "auto" && !cfg.ocr_lang.trim().is_empty() {
            cfg.ocr_lang.clone()
        } else {
            cfg.source_lang.clone()
        };
        match tokio::task::spawn_blocking(move || {
            offline_ocr::recognize_image_offline(&img_clone, &preferred_lang)
        })
        .await
        {
            Ok(Ok(recognized_text)) => {
                translate_text(&cfg, &recognized_text, "auto", &cfg.target_lang, None)
                    .await
                    .map(|mut res| {
                        res.engine = format!("offline-ocr+{}", res.engine);
                        res
                    })
            }
            Ok(Err(err)) => Err(err),
            Err(e) => Err(format!("离线 OCR 任务异常: {e}")),
        }
    } else {
        ocr_and_translate_image(&cfg, &base64_img, &cfg.target_lang).await
    };

    match ocr_result {
        Ok(res) => {
            if cfg.auto_copy_result {
                if let Ok(mut cb) = Clipboard::new() {
                    let _ = cb.set_text(res.translated_text.clone());
                }
            }
            let _ = append_history(
                &app,
                res.source_text.clone(),
                res.translated_text.clone(),
                res.detected_lang.clone(),
                res.target_lang.clone(),
                res.engine.clone(),
                "screenshot",
            );
            let _ = app.emit("history-updated", ());
            let _ = app.emit(
                "popup-update",
                PopupPayload {
                    mode: "screenshot".into(),
                    source_text: res.source_text,
                    translated_text: res.translated_text,
                    detected_lang: res.detected_lang,
                    target_lang: res.target_lang,
                    engine: res.engine,
                    loading: false,
                    error: None,
                },
            );
        }
        Err(err) => {
            let _ = app.emit(
                "popup-update",
                PopupPayload {
                    mode: "screenshot".into(),
                    source_text: String::new(),
                    translated_text: String::new(),
                    detected_lang: "auto".into(),
                    target_lang: cfg.target_lang,
                    engine: engine_label,
                    loading: false,
                    error: Some(err),
                },
            );
        }
    }
}

#[tauri::command]
async fn submit_screenshot_region(
    app: AppHandle,
    x: u32,
    y: u32,
    width: u32,
    height: u32,
) -> Result<(), String> {
    let state = app.state::<ScreenshotState>();
    let base64_img = crop_captured_base64(&state, x, y, width, height)?;
    clear_capture(&state);

    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.hide();
    }

    run_screenshot_ocr_and_popup(app, base64_img).await;
    Ok(())
}

#[tauri::command]
async fn submit_screenshot_image_cmd(app: AppHandle, image_base64: String) -> Result<(), String> {
    let state = app.state::<ScreenshotState>();
    clear_capture(&state);

    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.hide();
    }

    let clean_base64 = image_base64
        .strip_prefix("data:image/png;base64,")
        .unwrap_or(&image_base64)
        .to_string();

    run_screenshot_ocr_and_popup(app, clean_base64).await;
    Ok(())
}

#[tauri::command]
fn copy_edited_screenshot_cmd(app: AppHandle, image_base64: String) -> Result<(), String> {
    let state = app.state::<ScreenshotState>();
    copy_base64_png_to_clipboard(&image_base64)?;
    clear_capture(&state);
    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.hide();
    }
    Ok(())
}

#[tauri::command]
fn save_edited_screenshot_cmd(app: AppHandle, image_base64: String) -> Result<String, String> {
    let state = app.state::<ScreenshotState>();
    let saved_path = save_base64_png_to_dir(&app, &image_base64)?;
    clear_capture(&state);
    if let Some(win) = app.get_webview_window("screenshot") {
        let _ = win.hide();
    }
    Ok(saved_path)
}

#[tauri::command]
fn hide_toolbar_cmd(app: AppHandle) {
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.hide();
    }
}

#[tauri::command]
fn toolbar_translate_cmd(app: AppHandle, state: State<'_, SelectionState>) {
    let text = state.text.lock().map(|g| g.clone()).unwrap_or_default();
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.hide();
    }
    if !text.trim().is_empty() {
        translate_text_into_popup(app, text);
    }
}

fn reply_text_into_popup(app: AppHandle, selected: String) {
    let cfg = load_config(&app);
    show_popup_near_cursor(&app);
    let _ = app.emit(
        "popup-reply-update",
        ReplyPayload {
            source_text: selected.clone(),
            loading: true,
            error: None,
            result: None,
        },
    );
    tauri::async_runtime::spawn(async move {
        match generate_reply_suggestions(&selected, &cfg).await {
            Ok(result) => {
                let _ = app.emit(
                    "popup-reply-update",
                    ReplyPayload {
                        source_text: selected,
                        loading: false,
                        error: None,
                        result: Some(result),
                    },
                );
            }
            Err(err) => {
                let _ = app.emit(
                    "popup-reply-update",
                    ReplyPayload {
                        source_text: selected,
                        loading: false,
                        error: Some(err),
                        result: None,
                    },
                );
            }
        }
    });
}

#[tauri::command]
fn toolbar_reply_cmd(app: AppHandle, state: State<'_, SelectionState>) {
    let text = state.text.lock().map(|g| g.clone()).unwrap_or_default();
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.hide();
    }
    if !text.trim().is_empty() {
        reply_text_into_popup(app, text);
    }
}

#[tauri::command]
fn toolbar_copy_cmd(state: State<'_, SelectionState>) -> Result<(), String> {
    let text = state
        .text
        .lock()
        .map(|g| g.clone())
        .map_err(|_| "划词缓存锁异常".to_string())?;
    let cleaned = selection::sanitize_captured_text(&text);
    if cleaned.is_empty() {
        return Err("没有可复制的文本".to_string());
    }
    let mut clipboard = Clipboard::new().map_err(|e| format!("访问剪贴板失败: {e}"))?;
    // 使用纯文本写入，避免携带网页 HTML 富文本标签与隐藏样式
    clipboard
        .set_text(cleaned)
        .map_err(|e| format!("写入剪贴板失败: {e}"))?;
    Ok(())
}

#[tauri::command]
fn toolbar_paste_cmd(app: AppHandle) -> Result<(), String> {
    if let Some(toolbar) = app.get_webview_window("toolbar") {
        let _ = toolbar.hide();
    }
    trigger_paste()
}

#[tauri::command]
fn open_settings_cmd(app: AppHandle) {
    show_main_window(&app);
    let _ = app.emit("open-settings", ());
}

#[tauri::command]
fn hide_popup_cmd(app: AppHandle) {
    if let Some(popup) = app.get_webview_window("popup") {
        let _ = popup.hide();
    }
}

#[tauri::command]
async fn get_ocr_languages_cmd() -> Vec<offline_ocr::OcrLanguage> {
    tokio::task::spawn_blocking(offline_ocr::list_installed_ocr_languages)
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn open_windows_lang_settings_cmd() {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // 直接调用 Shell URL 处理程序打开系统语言设置，避免拉起 cmd.exe
        let _ = std::process::Command::new("rundll32.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["url.dll,FileProtocolHandler", "ms-settings:regionlanguage"])
            .spawn();
    }

    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open")
            .arg("x-apple.systempreferences:com.apple.Localization-Settings.extension")
            .spawn();
    }
}

#[tauri::command]
fn open_macos_permission_settings_cmd(permission: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        let pane = match permission.as_str() {
            "screen_capture" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture"
            }
            "accessibility" => {
                "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"
            }
            _ => return Err("未知的 macOS 权限类型".to_string()),
        };
        std::process::Command::new("open")
            .arg(pane)
            .spawn()
            .map_err(|e| format!("打开系统设置失败: {e}"))?;
        Ok(())
    }

    #[cfg(not(target_os = "macos"))]
    {
        let _ = permission;
        Err("此入口仅适用于 macOS".to_string())
    }
}

#[tauri::command]
fn open_external_url_cmd(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if (!trimmed.starts_with("https://") && !trimmed.starts_with("http://"))
        || trimmed
            .chars()
            .any(|c| c.is_control() || c.is_whitespace() || c == '"')
    {
        return Err("仅允许打开安全的 http/https 链接".to_string());
    }

    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        // 直接调用 Shell URL 处理程序，彻底避免经过 cmd.exe 解析元字符
        std::process::Command::new("rundll32.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["url.dll,FileProtocolHandler", trimmed])
            .spawn()
            .map_err(|e| format!("打开链接失败: {e}"))?;
    }

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开链接失败: {e}"))?;
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开链接失败: {e}"))?;
    }

    Ok(())
}

#[tauri::command]
fn open_local_file_cmd(path: String) -> Result<(), String> {
    const ALLOWED_VIDEO_EXTS: &[&str] = &[
        "mp4", "mov", "mkv", "webm", "avi", "m4v", "flv", "wmv", "ts",
    ];
    let trimmed = path.trim();
    let p = std::path::Path::new(trimmed);
    if trimmed.is_empty() || !p.is_file() {
        return Err("文件不存在或已被移动".to_string());
    }
    let ext = p
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();
    if !ALLOWED_VIDEO_EXTS.contains(&ext.as_str()) {
        return Err("出于安全考虑，仅支持打开视频文件".to_string());
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("explorer")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开文件失败: {e}"))?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开文件失败: {e}"))?;
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        std::process::Command::new("xdg-open")
            .arg(trimmed)
            .spawn()
            .map_err(|e| format!("打开文件失败: {e}"))?;
    }
    Ok(())
}

#[tauri::command]
fn get_recording_status_cmd(state: State<'_, ScreenRecorderState>) -> RecordingStatus {
    get_recording_status(&state)
}

#[tauri::command]
fn start_record_overlay_cmd(app: AppHandle) {
    trigger_screenshot_with_mode(app, "record");
}

#[tauri::command]
fn start_recording_cmd(
    app: AppHandle,
    state: State<'_, ScreenRecorderState>,
    x: Option<i32>,
    y: Option<i32>,
    width: Option<u32>,
    height: Option<u32>,
) -> Result<RecordingStatus, String> {
    let region = match (x, y, width, height) {
        (Some(x), Some(y), Some(w), Some(h)) if w >= 16 && h >= 16 => Some((x, y, w, h)),
        _ => None,
    };
    // 先原子显示录屏虚线框与控制条（NOACTIVATE），再隐藏截图遮罩，消除闪烁与跳动
    show_recording_frame(&app, region);
    show_recording_bar(&app);
    let ss_state = app.state::<ScreenshotState>();
    ss_state.session_epoch.fetch_add(1, Ordering::Relaxed);
    ss_state.locked.store(false, Ordering::Relaxed);
    if let Some(sw) = app.get_webview_window("screenshot") {
        let _ = sw.hide();
    }
    let status = start_screen_recording(&app, &state, region).inspect_err(|_| {
        hide_recording_bar(&app);
        hide_recording_frame(&app);
    })?;
    Ok(status)
}

#[tauri::command]
async fn stop_recording_cmd(app: AppHandle) -> Result<String, String> {
    let app_hide = app.clone();
    let _ = app.run_on_main_thread(move || {
        hide_recording_bar(&app_hide);
        hide_recording_frame(&app_hide);
    });
    let app_clone = app.clone();
    let res = tokio::task::spawn_blocking(move || {
        let st = app_clone.state::<ScreenRecorderState>();
        stop_screen_recording(&app_clone, &st)
    })
    .await
    .map_err(|e| format!("停止录屏任务失败: {e}"))?;
    let app_hide2 = app.clone();
    let _ = app.run_on_main_thread(move || {
        hide_recording_bar(&app_hide2);
        hide_recording_frame(&app_hide2);
    });
    if let Ok(ref path) = res {
        let _ = app.emit("recording-saved", path.clone());
    }
    res
}

#[tauri::command]
async fn cancel_recording_cmd(app: AppHandle) -> Result<(), String> {
    let app_hide = app.clone();
    let _ = app.run_on_main_thread(move || {
        hide_recording_bar(&app_hide);
        hide_recording_frame(&app_hide);
    });
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || {
        let st = app_clone.state::<ScreenRecorderState>();
        cancel_screen_recording(&app_clone, &st)
    })
    .await
    .map_err(|e| format!("取消录屏任务失败: {e}"))?
}

#[tauri::command]
fn trigger_selection_from_ui(app: AppHandle) {
    trigger_selection_translate(app);
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    env_logger::init();

    let mut builder = tauri::Builder::default();
    #[cfg(desktop)]
    {
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            show_main_window(app);
            if args.iter().any(|a| a == "--open-clipboard") {
                let _ = app.emit("open-clipboard-tab", ());
            }
        }));
    }

    builder
        .manage(ScreenshotState::default())
        .manage(SelectionState::default())
        .manage(MouseWatchState::default())
        .manage(ClipboardWatchState::default())
        .manage(ScreenRecorderState::default())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .setup(|app| {
            let handle = app.handle().clone();
            let cfg = load_config(&handle);

            if let Err(err) = register_shortcuts(&handle, &cfg) {
                log::warn!("初始化全局快捷键失败: {err}");
            }

            // 更新或重装后自动校验并恢复开机启动注册表项（保证用户偏好不丢失）
            let autolaunch = app.autolaunch();
            if cfg.autostart {
                if !autolaunch.is_enabled().unwrap_or(false) {
                    if let Err(err) = autolaunch.enable() {
                        log::warn!("恢复开机启动失败: {err}");
                    }
                }
            }

            let watch_state = app.state::<MouseWatchState>();
            watch_state.set_enabled(cfg.auto_selection_toolbar);
            start_mouse_watcher(
                handle.clone(),
                watch_state.enabled.clone(),
                trigger_selection_silent,
            );

            let clip_watch_state = app.state::<ClipboardWatchState>();
            clip_watch_state.set_enabled(cfg.enable_clipboard_history);
            clip_watch_state.set_ttl_minutes(cfg.clipboard_ttl_minutes);
            start_clipboard_watcher(
                handle.clone(),
                clip_watch_state.enabled.clone(),
                clip_watch_state.ttl_minutes.clone(),
            );

            // 构建系统托盘
            let show_item = MenuItem::with_id(app, "show", "打开主界面", true, None::<&str>)?;
            let select_item = MenuItem::with_id(
                app,
                "selection",
                format!(
                    "划词翻译 ({})",
                    format_shortcut_for_menu(&cfg.selection_shortcut)
                ),
                true,
                None::<&str>,
            )?;
            let shot_item = MenuItem::with_id(
                app,
                "screenshot",
                format!(
                    "截图翻译 ({})",
                    format_shortcut_for_menu(&cfg.screenshot_shortcut)
                ),
                true,
                None::<&str>,
            )?;
            let sep = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, "quit", "退出", true, None::<&str>)?;

            let menu = Menu::with_items(
                app,
                &[&show_item, &select_item, &shot_item, &sep, &quit_item],
            )?;

            let mut tray_builder = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("轻译 · Light Translator")
                .on_menu_event(|app, event| match event.id.as_ref() {
                    "show" => show_main_window(app),
                    "selection" => trigger_selection_translate(app.clone()),
                    "screenshot" => trigger_screenshot(app.clone()),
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
                        show_main_window(tray.app_handle());
                    }
                });

            if let Some(icon) = app.default_window_icon() {
                tray_builder = tray_builder.icon(icon.clone());
            }

            let _ = tray_builder.build(app)?;

            // 启动时确保辅助窗口全部隐藏且原生背景透明（避免 Windows WebView2 首帧白底闪烁）
            let init_js = theme_inject_js(is_effective_dark(&handle, &cfg.theme));
            for label in ["screenshot", "popup", "toolbar", "clipboard_popup"] {
                if let Some(w) = app.get_webview_window(label) {
                    let _ = w.set_background_color(Some(tauri::window::Color(0, 0, 0, 0)));
                    let _ = w.eval(init_js);
                    let _ = w.hide();
                }
            }
            show_main_window(&handle);

            // 关闭主窗口时隐藏到托盘，保持后台快捷键可用（同时确保录键中断后快捷键已恢复）
            if let Some(main_win) = app.get_webview_window("main") {
                let win_clone = main_win.clone();
                let app_for_close = handle.clone();
                main_win.on_window_event(move |event| {
                    if let WindowEvent::CloseRequested { api, .. } = event {
                        api.prevent_close();
                        let cfg = load_config(&app_for_close);
                        let _ = register_shortcuts(&app_for_close, &cfg);
                        let _ = win_clone.hide();
                    }
                });
            }

            // 剪贴板浮窗失去聚焦时自动隐藏（世代计数防快速开关竞态 + 延迟二次确认避免误关）
            if let Some(clip_win) = app.get_webview_window("clipboard_popup") {
                use std::sync::atomic::{AtomicU64, Ordering};
                use std::sync::Arc;
                let clip_clone = clip_win.clone();
                let focus_epoch = Arc::new(AtomicU64::new(0));
                clip_win.on_window_event(move |event| match event {
                    WindowEvent::Focused(true) => {
                        focus_epoch.fetch_add(1, Ordering::Relaxed);
                    }
                    WindowEvent::Focused(false) => {
                        let epoch = focus_epoch.fetch_add(1, Ordering::Relaxed) + 1;
                        let w = clip_clone.clone();
                        let counter = Arc::clone(&focus_epoch);
                        tauri::async_runtime::spawn(async move {
                            tokio::time::sleep(std::time::Duration::from_millis(150)).await;
                            if counter.load(Ordering::Relaxed) == epoch
                                && w.is_visible().unwrap_or(false)
                                && !w.is_focused().unwrap_or(false)
                            {
                                let _ = w.hide();
                            }
                        });
                    }
                    _ => {}
                });
            }

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_config,
            set_effective_dark_cmd,
            set_theme_cmd,
            update_config,
            translate_cmd,
            get_history,
            remove_history_item,
            clear_all_history,
            get_clipboard_history_cmd,
            get_clipboard_item_image_cmd,
            restore_clipboard_item_cmd,
            remove_clipboard_item_cmd,
            clear_all_clipboard_history_cmd,
            set_clipboard_watch_enabled_cmd,
            hide_clipboard_popup_cmd,
            paste_clipboard_item_cmd,
            suspend_shortcuts_cmd,
            resume_shortcuts_cmd,
            start_screenshot_cmd,
            set_screenshot_locked_cmd,
            apply_screenshot_bounds_cmd,
            cancel_screenshot_cmd,
            submit_screenshot_region,
            submit_screenshot_image_cmd,
            copy_edited_screenshot_cmd,
            save_edited_screenshot_cmd,
            hide_toolbar_cmd,
            reveal_toolbar_cmd,
            toolbar_translate_cmd,
            toolbar_reply_cmd,
            toolbar_copy_cmd,
            toolbar_paste_cmd,
            open_settings_cmd,
            hide_popup_cmd,
            get_ocr_languages_cmd,
            open_windows_lang_settings_cmd,
            open_macos_permission_settings_cmd,
            open_external_url_cmd,
            open_local_file_cmd,
            trigger_selection_from_ui,
            get_recording_status_cmd,
            start_record_overlay_cmd,
            start_recording_cmd,
            stop_recording_cmd,
            cancel_recording_cmd,
        ])
        .build(tauri::generate_context!())
        .expect("启动 Tauri 应用失败")
        .run(|app, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                show_main_window(app);
            }

            #[cfg(not(target_os = "macos"))]
            let _ = (app, event);
        });
}
