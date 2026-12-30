import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Square, X } from "lucide-react";

export default function RecordingBar() {
  const [secs, setSecs] = useState(0);
  const [stopping, setStopping] = useState(false);

  useEffect(() => {
    invoke<{ recording: boolean; elapsedSecs: number }>("get_recording_status_cmd")
      .then((st) => {
        setSecs(st.elapsedSecs || 0);
      })
      .catch(() => {});

    let unlisten: (() => void) | undefined;
    listen<{ recording: boolean; elapsedSecs: number }>("recording-status-changed", (event) => {
      if (event.payload.recording) {
        setSecs(event.payload.elapsedSecs || 0);
      } else {
        getCurrentWindow().hide().catch(() => {});
      }
      setStopping(false);
    }).then((fn) => {
      unlisten = fn;
    });

    const timer = window.setInterval(() => {
      setSecs((s) => s + 1);
    }, 1000);

    return () => {
      if (unlisten) unlisten();
      window.clearInterval(timer);
    };
  }, []);

  const formatDuration = (total: number) => {
    const m = Math.floor(total / 60);
    const s = total % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const handleStop = async () => {
    if (stopping) return;
    setStopping(true);
    try {
      await invoke<string>("stop_recording_cmd");
      await getCurrentWindow().hide().catch(() => {});
    } finally {
      setStopping(false);
    }
  };

  const handleCancel = async () => {
    if (stopping) return;
    setStopping(true);
    try {
      await invoke("cancel_recording_cmd");
      await getCurrentWindow().hide().catch(() => {});
    } finally {
      setStopping(false);
    }
  };

  return (
    <div className="flex h-screen w-screen select-none items-center justify-center bg-transparent">
      <div
        data-tauri-drag-region
        className="flex items-center gap-3 rounded-full border border-white/15 bg-[#18181b]/95 px-3.5 py-1.5 text-white shadow-2xl backdrop-blur-md"
      >
        <div data-tauri-drag-region className="flex items-center gap-2 cursor-move">
          <span className="h-2.5 w-2.5 animate-pulse rounded-full bg-rose-500" />
          <span className="font-mono text-xs font-semibold tabular-nums tracking-wider">
            {formatDuration(secs)}
          </span>
        </div>
        <div className="h-3.5 w-px bg-white/15" />
        <button
          type="button"
          onClick={handleStop}
          disabled={stopping}
          className="flex items-center gap-1 rounded-full bg-rose-500 px-2.5 py-1 text-[11px] font-medium text-white transition hover:bg-rose-600 disabled:opacity-60"
        >
          <Square className="h-2.5 w-2.5 fill-current" />
          {stopping ? "保存中" : "停止"}
        </button>
        <button
          type="button"
          onClick={handleCancel}
          disabled={stopping}
          title="取消并丢弃录屏"
          className="flex h-6 w-6 items-center justify-center rounded-full text-neutral-400 transition hover:bg-white/15 hover:text-white disabled:opacity-50"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
