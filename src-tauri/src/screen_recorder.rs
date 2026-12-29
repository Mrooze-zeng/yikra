use crate::clipboard_history::record_video_path;
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::Instant;
use tauri::{AppHandle, Emitter, Manager};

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
fn spawn_recorder(
    app: &AppHandle,
    region: Option<(i32, i32, u32, u32)>,
) -> Result<(Child, PathBuf), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let dir = recordings_dir(app)?;
    let output_path = dir.join(format!(
        "LightTranslator_{}.mp4",
        Local::now().format("%Y%m%d_%H%M%S")
    ));

    let mut cmd = Command::new("ffmpeg");
    cmd.arg("-y")
        .arg("-f")
        .arg("gdigrab")
        .arg("-framerate")
        .arg("30");

    if let Some((x, y, w, h)) = region {
        let even_w = (w.max(2) / 2) * 2;
        let even_h = (h.max(2) / 2) * 2;
        cmd.arg("-offset_x")
            .arg(x.to_string())
            .arg("-offset_y")
            .arg(y.to_string())
            .arg("-video_size")
            .arg(format!("{even_w}x{even_h}"));
    }

    cmd.arg("-i")
        .arg("desktop")
        .arg("-c:v")
        .arg("libx264")
        .arg("-preset")
        .arg("ultrafast")
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-movflags")
        .arg("+faststart")
        .arg(&output_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);

    let child = cmd.spawn().map_err(|_| {
        "未检测到 ffmpeg，无法启动 Windows 录屏。请先安装 ffmpeg（如 winget install Gyan.FFmpeg）并重启应用。".to_string()
    })?;

    Ok((child, output_path))
}

#[cfg(target_os = "macos")]
fn spawn_recorder(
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
fn spawn_recorder(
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

    let (child, output_path) = spawn_recorder(app, region)?;
    let status = RecordingStatus {
        recording: true,
        elapsed_secs: 0,
        output_path: output_path.to_string_lossy().to_string(),
    };
    *guard = Some(ActiveRecording {
        child,
        output_path,
        started_at: Instant::now(),
    });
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
    {
        use std::io::Write;
        if let Some(mut stdin) = active.child.stdin.take() {
            let _ = stdin.write_all(b"q\n");
            let _ = stdin.flush();
        }
        let _ = active.child.wait();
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

    let _ = app.emit(
        "recording-status-changed",
        RecordingStatus {
            recording: false,
            elapsed_secs: 0,
            output_path: String::new(),
        },
    );

    if !active.output_path.is_file() {
        return Err("录屏文件未生成，请确认屏幕录制权限或 ffmpeg 状态".to_string());
    }

    // 录屏完成后自动写入剪贴板视频历史，方便随时复用
    let _ = record_video_path(app, &active.output_path);

    Ok(active.output_path.to_string_lossy().to_string())
}
