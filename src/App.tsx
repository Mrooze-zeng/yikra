import { useState } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import MainWindow from "./components/MainWindow";
import SelectionToolbar from "./components/SelectionToolbar";
import TranslatorPopup from "./components/TranslatorPopup";
import ScreenshotOverlay from "./components/ScreenshotOverlay";
import ClipboardPopup from "./components/ClipboardPopup";
import RecordingBar from "./components/RecordingBar";
import { useThemeSync } from "./hooks/useTheme";

function initialWindowLabel(): string {
  try {
    const paramView = new URLSearchParams(window.location.search).get("view");
    if (
      paramView === "toolbar" ||
      paramView === "popup" ||
      paramView === "main" ||
      paramView === "clipboard_popup"
    ) {
      return paramView;
    }
    return getCurrentWindow().label;
  } catch {
    return "main";
  }
}

export default function App() {
  const [windowLabel] = useState<string>(initialWindowLabel);
  useThemeSync(windowLabel);

  const isShowcase =
    typeof window !== "undefined" &&
    new URLSearchParams(window.location.search).get("showcase") === "1";

  if (windowLabel === "toolbar") {
    if (isShowcase) {
      return (
        <div className="flex h-screen w-screen items-center justify-center bg-slate-200/70 dark:bg-[#0d0d0f]">
          <div className="h-[42px] w-[116px] shadow-xl rounded-[12px]">
            <SelectionToolbar />
          </div>
        </div>
      );
    }
    return <SelectionToolbar />;
  }

  if (windowLabel === "popup") {
    if (isShowcase) {
      return (
        <div className="flex h-screen w-screen items-center justify-center bg-slate-200/70 dark:bg-[#0d0d0f]">
          <div className="h-[420px] w-[440px]">
            <TranslatorPopup />
          </div>
        </div>
      );
    }
    return <TranslatorPopup />;
  }

  if (windowLabel === "clipboard_popup") {
    return <ClipboardPopup />;
  }

  if (windowLabel === "screenshot") {
    return <ScreenshotOverlay />;
  }

  if (windowLabel === "recording_bar") {
    return <RecordingBar />;
  }

  if (windowLabel === "recording_frame") {
    return (
      <div className="pointer-events-none h-screen w-screen bg-transparent">
        <div className="h-full w-full rounded-[4px] border-2 border-dashed border-rose-500 shadow-[0_0_0_1px_rgba(255,255,255,0.45)]" />
      </div>
    );
  }

  return <MainWindow />;
}
