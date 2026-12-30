import { useLayoutEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AppConfig, ThemeMode } from "../types";

export function applyTheme(
  mode: ThemeMode,
  reportToNative = false,
  overrideDark?: boolean
) {
  const root = document.documentElement;
  const prefersDark =
    typeof window !== "undefined" &&
    window.matchMedia("(prefers-color-scheme: dark)").matches;
  const isDark =
    typeof overrideDark === "boolean"
      ? overrideDark
      : mode === "dark" || (mode === "system" && prefersDark);
  root.classList.toggle("dark", isDark);
  root.style.colorScheme = isDark ? "dark" : "light";
  if (reportToNative) {
    invoke("set_effective_dark_cmd", { isDark }).catch(() => {});
  }
}

/**
 * 在所有窗口中初始化并实时同步主题（支持跟随系统自动切换）。
 * toolbar 窗口由 Rust 单一权威源通过 `toolbar-prepare` 驱动，避免与 matchMedia 相互打架。
 */
export function useThemeSync(windowLabel = "main") {
  useLayoutEffect(() => {
    if (windowLabel === "toolbar") {
      return;
    }
    const isMain = windowLabel === "main";
    let currentMode: ThemeMode = "system";

    // 支持 URL 参数预览（如 ?theme=dark / ?theme=light），不影响桌面端正常运行
    try {
      const paramTheme = new URLSearchParams(window.location.search).get(
        "theme"
      ) as ThemeMode | null;
      if (
        paramTheme === "light" ||
        paramTheme === "dark" ||
        paramTheme === "system"
      ) {
        currentMode = paramTheme;
        applyTheme(currentMode, isMain);
        return;
      }
      const cached = localStorage.getItem("yike-theme") as ThemeMode | null;
      if (cached === "light" || cached === "dark" || cached === "system") {
        currentMode = cached;
      }
    } catch {
      // noop
    }
    applyTheme(currentMode, isMain);

    invoke<AppConfig>("get_config")
      .then((cfg) => {
        currentMode = cfg.theme || "system";
        try {
          localStorage.setItem("yike-theme", currentMode);
        } catch {
          // noop
        }
        applyTheme(currentMode, isMain);
      })
      .catch(() => {});

    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const handleMediaChange = () => {
      if (currentMode === "system") {
        applyTheme("system", isMain);
      }
    };
    media.addEventListener("change", handleMediaChange);

    let unlisten: (() => void) | undefined;
    let unlistenEffective: (() => void) | undefined;
    listen<AppConfig>("config-updated", (event) => {
      currentMode = event.payload.theme || "system";
      try {
        localStorage.setItem("yike-theme", currentMode);
      } catch {
        // noop
      }
      applyTheme(currentMode, isMain);
    }).then((fn) => {
      unlisten = fn;
    });

    listen<boolean>("theme-effective-sync", (event) => {
      if (currentMode === "system") {
        applyTheme("system", false, Boolean(event.payload));
      }
    }).then((fn) => {
      unlistenEffective = fn;
    });

    const handleStorage = (e: StorageEvent) => {
      if (e.key === "yike-theme" && e.newValue) {
        const next = e.newValue as ThemeMode;
        if (next === "light" || next === "dark" || next === "system") {
          currentMode = next;
          applyTheme(currentMode, isMain);
        }
      }
    };
    window.addEventListener("storage", handleStorage);

    return () => {
      media.removeEventListener("change", handleMediaChange);
      window.removeEventListener("storage", handleStorage);
      if (unlisten) unlisten();
      if (unlistenEffective) unlistenEffective();
    };
  }, [windowLabel]);
}
