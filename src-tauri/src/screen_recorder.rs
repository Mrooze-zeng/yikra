use crate::clipboard_history::record_video_path;
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};

#[cfg(target_os = "windows")]
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};
#[cfg(target_os = "windows")]
use std::thread::JoinHandle;
#[cfg(not(target_os = "windows"))]
use std::process::{Child, Command, Stdio};

#[cfg(target_os = "windows")]
struct ActiveRecording {
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<Result<(), String>>>,
    output_path: PathBuf,
    started_at: Instant,
}

#[cfg(not(target_os = "windows"))]
struct ActiveRecording {
    child: Child,
    output_path: PathBuf,
    started_at: Instant,
}

#[derive(Default)]
pub struct ScreenRecorderState {
    active: Mutex<Option<ActiveRecording>>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingStatus {
    pub recording: bool,
    pub elapsed_secs: u64,
    pub output_path: String,
}

fn recordings_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = app
        .path()
        .video_dir()
        .or_else(|_| app.path().desktop_dir())
        .map_err(|e| format!("无法获取视频保存目录: {e}"))?
        .join("LightTranslator");
    fs::create_dir_all(&dir).map_err(|e| format!("创建录屏目录失败: {e}"))?;
    Ok(dir)
}

#[cfg(target_os = "windows")]
fn encode_u32_pair(high: u32, low: u32) -> u64 {
    ((high as u64) << 32) | (low as u64)
}

#[cfg(target_os = "windows")]
fn record_windows_mf(
    output_path: PathBuf,
    region: Option<(i32, i32, u32, u32)>,
    stop_flag: Arc<AtomicBool>,
) -> Result<(), String> {
    use std::ffi::c_void;
    use std::time::Duration;
    use windows::core::HSTRING;
    use windows::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC,
        SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, CAPTUREBLT, DIB_RGB_COLORS, SRCCOPY,
    };
    use windows::Win32::Media::MediaFoundation::{
        IMFSinkWriter, MFCreateMediaType, MFCreateMemoryBuffer, MFCreateSample,
        MFCreateSinkWriterFromURL, MFMediaType_Video, MFShutdown, MFStartup,
        MFVideoFormat_H264, MFVideoFormat_RGB32, MFVideoInterlace_Progressive,
        MFSTARTUP_FULL, MF_MT_AVG_BITRATE, MF_MT_FRAME_RATE, MF_MT_FRAME_SIZE,
        MF_MT_INTERLACE_MODE, MF_MT_MAJOR_TYPE, MF_MT_SUBTYPE, MF_VERSION,
    };
    use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

    const FPS: u32 = 24;
    const FRAME_DURATION_100NS: i64 = 10_000_000 / FPS as i64;
    const BITRATE: u32 = 4_000_000;

    let (cap_x, cap_y, raw_w, raw_h) = match region {
        Some((x, y, w, h)) => (x, y, w, h),
        None => unsafe {
            let sw = GetSystemMetrics(SM_CXSCREEN).max(2) as u32;
            let sh = GetSystemMetrics(SM_CYSCREEN).max(2) as u32;
            (0, 0, sw, sh)
        },
    };
    let width = ((raw_w.max(2)) / 2) * 2;
    let height = ((raw_h.max(2)) / 2) * 2;
    let byte_len = (width as usize)
        .checked_mul(height as usize)
        .and_then(|v| v.checked_mul(4))
        .ok_or_else(|| "录屏尺寸溢出".to_string())?;
    if byte_len > u32::MAX as usize {
        return Err("录屏尺寸过大".to_string());
    }

    let result: Result<(), String> = (|| unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        MFStartup(MF_VERSION, MFSTARTUP_FULL)
            .map_err(|e| format!("初始化 Windows Media Foundation 失败: {e}"))?;

        let cleanup_mf = || {
            let _ = MFShutdown();
            CoUninitialize();
        };

        let url = HSTRING::from(output_path.to_string_lossy().as_ref());
        let writer: IMFSinkWriter = MFCreateSinkWriterFromURL(&url, None, None).map_err(|e| {
            cleanup_mf();
            format!("创建 MP4 写入器失败: {e}")
        })?;

        let out_type = MFCreateMediaType().map_err(|e| {
            cleanup_mf();
            format!("创建输出媒体类型失败: {e}")
        })?;
        let _ = out_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = out_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264);
        let _ = out_type.SetUINT32(&MF_MT_AVG_BITRATE, BITRATE);
        let _ = out_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32);
        let _ = out_type.SetUINT64(&MF_MT_FRAME_SIZE, encode_u32_pair(width, height));
        let _ = out_type.SetUINT64(&MF_MT_FRAME_RATE, encode_u32_pair(FPS, 1));

        let stream_index = writer.AddStream(&out_type).map_err(|e| {
            cleanup_mf();
            format!("添加 H.264 视频流失败: {e}")
        })?;

        let in_type = MFCreateMediaType().map_err(|e| {
            cleanup_mf();
            format!("创建输入媒体类型失败: {e}")
        })?;
        let _ = in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video);
        let _ = in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32);
        let _ = in_type.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32);
        let _ = in_type.SetUINT64(&MF_MT_FRAME_SIZE, encode_u32_pair(width, height));
        let _ = in_type.SetUINT64(&MF_MT_FRAME_RATE, encode_u32_pair(FPS, 1));

        writer
            .SetInputMediaType(stream_index, &in_type, None)
            .map_err(|e| {
                cleanup_mf();
                format!("设置输入 RGB32 格式失败: {e}")
            })?;

        writer.BeginWriting().map_err(|e| {
            cleanup_mf();
            format!("启动 MP4 写入失败: {e}")
        })?;

        let screen_dc = GetDC(None);
        if screen_dc.is_invalid() {
            cleanup_mf();
            return Err("获取屏幕 DC 失败".to_string());
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc.is_invalid() {
            let _ = ReleaseDC(None, screen_dc);
            cleanup_mf();
            return Err("创建内存 DC 失败".to_string());
        }

        // 正高度 DIB 为自底向上排列，与 MFVideoFormat_RGB32 默认方向一致，避免视频倒置
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: height as i32,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                biSizeImage: byte_len as u32,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [Default::default()],
        };
        let mut bits_ptr: *mut c_void = std::ptr::null_mut();
        let bitmap = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            .map_err(|e| {
                let _ = DeleteDC(mem_dc);
                let _ = ReleaseDC(None, screen_dc);
                cleanup_mf();
                format!("创建录屏 DIB 缓冲失败: {e}")
            })?;
        let old_obj = SelectObject(mem_dc, bitmap);

        let start = Instant::now();
        let mut frame_idx: u64 = 0;

        while !stop_flag.load(Ordering::Relaxed) {
            let target_time = Duration::from_nanos(frame_idx * (1_000_000_000u64 / FPS as u64));
            let elapsed = start.elapsed();
            if target_time > elapsed {
                let sleep_dur = target_time - elapsed;
                if sleep_dur > Duration::from_millis(2) {
                    std::thread::sleep(sleep_dur.min(Duration::from_millis(40)));
                    continue;
                }
            }

            let ok = BitBlt(
                mem_dc,
                0,
                0,
                width as i32,
                height as i32,
                screen_dc,
                cap_x,
                cap_y,
                SRCCOPY | CAPTUREBLT,
            );
            if ok.is_ok() && !bits_ptr.is_null() {
                if let Ok(buffer) = MFCreateMemoryBuffer(byte_len as u32) {
                    let mut dst_ptr: *mut u8 = std::ptr::null_mut();
                    if buffer.Lock(&mut dst_ptr, None, None).is_ok() && !dst_ptr.is_null() {
                        std::ptr::copy_nonoverlapping(bits_ptr as *const u8, dst_ptr, byte_len);
                        let _ = buffer.Unlock();
                        let _ = buffer.SetCurrentLength(byte_len as u32);

                        if let Ok(sample) = MFCreateSample() {
                            if sample.AddBuffer(&buffer).is_ok() {
                                let sample_time = (start.elapsed().as_nanos() / 100) as i64;
                                let _ = sample.SetSampleTime(sample_time);
                                let _ = sample.SetSampleDuration(FRAME_DURATION_100NS);
                                let _ = writer.WriteSample(stream_index, &sample);
                            }
                        }
                    }
                }
            }
            frame_idx += 1;
        }

        let _ = writer.Finalize();
        let _ = SelectObject(mem_dc, old_obj);
        let _ = DeleteObject(bitmap);
        let _ = DeleteDC(mem_dc);
        let _ = ReleaseDC(None, screen_dc);
        cleanup_mf();
        Ok(())
    })();

    result
}

#[cfg(target_os = "macos")]
fn spawn_macos_recorder(
    app: &AppHandle,
    region: Option<(i32, i32, u32, u32)>,
) -> Result<(Child, PathBuf), String> {
    let dir = recordings_dir(app)?;
    let output_path = dir.join(format!(
        "LightTranslator_{}.mov",
        Local::now().format("%Y%m%d_%H%M%S")
    ));

    let mut cmd = Command::new("screencapture");
    cmd.arg("-v").arg("-x");
    if let Some((x, y, w, h)) = region {
        cmd.arg("-R").arg(format!("{x},{y},{w},{h}"));
    }
    cmd.arg(&output_path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());

    let child = cmd
        .spawn()
        .map_err(|e| format!("启动 macOS 录屏失败: {e}"))?;

    Ok((child, output_path))
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn spawn_macos_recorder(
    _app: &AppHandle,
    _region: Option<(i32, i32, u32, u32)>,
) -> Result<(Child, PathBuf), String> {
    Err("当前平台暂不支持原生录屏".to_string())
}

pub fn get_status(state: &ScreenRecorderState) -> RecordingStatus {
    if let Ok(guard) = state.active.lock() {
        if let Some(rec) = guard.as_ref() {
            return RecordingStatus {
                recording: true,
                elapsed_secs: rec.started_at.elapsed().as_secs(),
                output_path: rec.output_path.to_string_lossy().to_string(),
            };
        }
    }
    RecordingStatus {
        recording: false,
        elapsed_secs: 0,
        output_path: String::new(),
    }
}

pub fn start_recording(
    app: &AppHandle,
    state: &ScreenRecorderState,
    region: Option<(i32, i32, u32, u32)>,
) -> Result<RecordingStatus, String> {
    let mut guard = state
        .active
        .lock()
        .map_err(|_| "录屏状态锁异常".to_string())?;
    if guard.is_some() {
        return Err("当前正在录屏中".to_string());
    }

    #[cfg(target_os = "windows")]
    let (active, status) = {
        let dir = recordings_dir(app)?;
        let output_path = dir.join(format!(
            "LightTranslator_{}.mp4",
            Local::now().format("%Y%m%d_%H%M%S")
        ));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = stop_flag.clone();
        let path_clone = output_path.clone();
        let worker = std::thread::spawn(move || record_windows_mf(path_clone, region, stop_clone));

        let status = RecordingStatus {
            recording: true,
            elapsed_secs: 0,
            output_path: output_path.to_string_lossy().to_string(),
        };
        let active = ActiveRecording {
            stop_flag,
            worker: Some(worker),
            output_path,
            started_at: Instant::now(),
        };
        (active, status)
    };

    #[cfg(not(target_os = "windows"))]
    let (active, status) = {
        let (child, output_path) = spawn_macos_recorder(app, region)?;
        let status = RecordingStatus {
            recording: true,
            elapsed_secs: 0,
            output_path: output_path.to_string_lossy().to_string(),
        };
        let active = ActiveRecording {
            child,
            output_path,
            started_at: Instant::now(),
        };
        (active, status)
    };

    *guard = Some(active);
    let _ = app.emit("recording-status-changed", status.clone());
    Ok(status)
}

pub fn stop_recording(
    app: &AppHandle,
    state: &ScreenRecorderState,
) -> Result<String, String> {
    let mut active = {
        let mut guard = state
            .active
            .lock()
            .map_err(|_| "录屏状态锁异常".to_string())?;
        guard
            .take()
            .ok_or_else(|| "当前没有正在进行的录屏".to_string())?
    };

    #[cfg(target_os = "windows")]
    let worker_err: Option<String> = {
        active.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = active.worker.take() {
            match handle.join() {
                Ok(Ok(())) => None,
                Ok(Err(e)) => Some(e),
                Err(_) => Some("录屏线程异常退出".to_string()),
            }
        } else {
            None
        }
    };

    #[cfg(target_os = "macos")]
    let worker_err: Option<String> = {
        let pid = active.child.id().to_string();
        let _ = Command::new("kill").args(["-INT", &pid]).status();
        let _ = active.child.wait();
        None
    };

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    let worker_err: Option<String> = {
        let _ = active.child.kill();
        let _ = active.child.wait();
        None
    };

    let _ = app.emit(
        "recording-status-changed",
        RecordingStatus {
            recording: false,
            elapsed_secs: 0,
            output_path: String::new(),
        },
    );

    if let Some(err) = worker_err {
        return Err(err);
    }

    if !active.output_path.is_file() {
        return Err("录屏文件未生成，请确认屏幕录制权限".to_string());
    }

    // 录屏完成后自动写入剪贴板视频历史，方便随时复用
    let _ = record_video_path(app, &active.output_path);

    let saved = active.output_path.to_string_lossy().to_string();
    notify_recording_saved(&saved);
    Ok(saved)
}

/// 取消并丢弃当前录屏（不写入剪贴板历史，删除未完成的临时文件）。
pub fn cancel_recording(
    app: &AppHandle,
    state: &ScreenRecorderState,
) -> Result<(), String> {
    let mut active = {
        let mut guard = state
            .active
            .lock()
            .map_err(|_| "录屏状态锁异常".to_string())?;
        guard
            .take()
            .ok_or_else(|| "当前没有正在进行的录屏".to_string())?
    };

    #[cfg(target_os = "windows")]
    {
        active.stop_flag.store(true, Ordering::Relaxed);
        if let Some(handle) = active.worker.take() {
            let _ = handle.join();
        }
    }

    #[cfg(target_os = "macos")]
    {
        let pid = active.child.id().to_string();
        let _ = Command::new("kill").args(["-INT", &pid]).status();
        let _ = active.child.wait();
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = active.child.kill();
        let _ = active.child.wait();
    }

    let _ = fs::remove_file(&active.output_path);

    let _ = app.emit(
        "recording-status-changed",
        RecordingStatus {
            recording: false,
            elapsed_secs: 0,
            output_path: String::new(),
        },
    );
    Ok(())
}

/// 录屏保存完成后发送系统原生桌面通知（后台线程异步执行，不阻塞主流程）。
fn notify_recording_saved(path: &str) {
    let file_name = std::path::Path::new(path)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "录屏文件".to_string());

    std::thread::spawn(move || {
        #[cfg(target_os = "windows")]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            let exe_path = std::env::current_exe()
                .ok()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            // 通过环境变量与 MessageData 传参，彻底避免文件名/安装路径字符注入 PowerShell 脚本
            let script = "[Windows.UI.Notifications.ToastNotificationManager, Windows.UI.Notifications, ContentType = WindowsRuntime] > $null; \
                 $xml = [Windows.UI.Notifications.ToastNotificationManager]::GetTemplateContent([Windows.UI.Notifications.ToastTemplateType]::ToastText02); \
                 $texts = $xml.GetElementsByTagName('text'); \
                 $texts.Item(0).AppendChild($xml.CreateTextNode('轻译 · 录屏已完成')) > $null; \
                 $texts.Item(1).AppendChild($xml.CreateTextNode(\"已保存 $($env:LT_REC_NAME)（点击打开剪贴板）\")) > $null; \
                 $toast = [Windows.UI.Notifications.ToastNotification]::new($xml); \
                 $script:done = $false; \
                 Register-ObjectEvent -InputObject $toast -EventName Activated -MessageData $env:LT_REC_EXE -Action { \
                   $exe = [string]$Event.MessageData; \
                   if ($exe -and (Test-Path -LiteralPath $exe)) { Start-Process -FilePath $exe -ArgumentList '--open-clipboard' } \
                   $script:done = $true; \
                 } > $null; \
                 Register-ObjectEvent -InputObject $toast -EventName Dismissed -Action { $script:done = $true } > $null; \
                 [Windows.UI.Notifications.ToastNotificationManager]::CreateToastNotifier('cn.v-hiker.translator').Show($toast); \
                 $deadline = (Get-Date).AddSeconds(25); \
                 while (-not $script:done -and (Get-Date) -lt $deadline) { Start-Sleep -Milliseconds 200 }";
            let _ = std::process::Command::new("powershell")
                .env("LT_REC_NAME", &file_name)
                .env("LT_REC_EXE", &exe_path)
                .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", script])
                .creation_flags(CREATE_NO_WINDOW)
                .status();
        }
        #[cfg(target_os = "macos")]
        {
            let msg = format!("已保存 {file_name} 并加入剪贴板视频历史");
            // 优先使用 terminal-notifier 支持点击直达应用，缺失时回退原生 osascript 通知
            let tn_ok = std::process::Command::new("terminal-notifier")
                .args([
                    "-title",
                    "轻译 · 录屏已完成",
                    "-message",
                    &msg,
                    "-activate",
                    "cn.v-hiker.translator",
                ])
                .status()
                .map(|s| s.success())
                .unwrap_or(false);
            if !tn_ok {
                // 通过 on run argv 传参，避免特殊字符破坏 AppleScript 字符串
                let _ = std::process::Command::new("osascript")
                    .args([
                        "-e",
                        "on run argv",
                        "-e",
                        "display notification (item 1 of argv) with title \"轻译 · 录屏已完成\"",
                        "-e",
                        "end run",
                        "--",
                        &msg,
                    ])
                    .status();
            }
        }
        #[cfg(not(any(target_os = "windows", target_os = "macos")))]
        let _ = file_name;
    });
}
