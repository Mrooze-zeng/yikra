import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getVersion } from "@tauri-apps/api/app";
import {
  ArrowLeftRight,
  Bug,
  Camera,
  Check,
  ClipboardList,
  Copy,
  Film,
  History,
  Info,
  Languages,
  Loader2,
  MousePointerClick,
  Settings,
  Square,
  Volume2,
} from "lucide-react";
import { AppConfig, ClipboardHistoryItem, HistoryItem, OcrLanguage, TranslationResult } from "../types";
import { useI18n } from "../i18n";
import BrandLogo from "./BrandLogo";
import AboutTab from "./AboutTab";
import ClipboardTab from "./ClipboardTab";
import HistoryTab from "./HistoryTab";
import SettingsTab from "./SettingsTab";
import { formatShortcut } from "../utils/shortcuts";
import UpdateModal from "./UpdateModal";
import { DEFAULT_CONFIG } from "../constants/config";
import { GITHUB_ISSUE_URL } from "../constants/links";
import { useUpdater } from "../hooks/useUpdater";
import {
  clearClipboardImageCache,
  evictClipboardImageCache,
} from "../hooks/useClipboardImage";
import { applyTheme } from "../hooks/useTheme";
import {
  getEngineLabel,
  getLanguageLabel,
  SOURCE_LANGUAGES,
  TARGET_LANGUAGES,
} from "../utils/languages";

type TabId = "translate" | "history" | "clipboard" | "settings" | "about";

export default function MainWindow() {
  const { t } = useI18n();
  const [activeTab, setActiveTab] = useState<TabId>("translate");
  const [sidebarWidth, setSidebarWidth] = useState<number>(() => {
    try {
      const saved = Number(localStorage.getItem("lt-sidebar-width"));
      if (Number.isFinite(saved) && saved >= 176 && saved <= 240) {
        return Math.round(saved);
      }
      return 68;
    } catch {
      return 68;
    }
  });
  const [resizingSidebar, setResizingSidebar] = useState(false);
  const sidebarCollapsed = sidebarWidth < 176;
  const showShortcutBadges = sidebarWidth >= 196;

  const handleStartSidebarResize = (e: React.MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    const startX = e.clientX;
    const startW = sidebarWidth;
    setResizingSidebar(true);
    let latestW = startW;

    const onMove = (ev: MouseEvent) => {
      const raw = startW + (ev.clientX - startX);
      // 低于展开阈值时自动吸附收缩到最小图标栏（68px），避免出现拉宽的空白图标条
      const next = raw < 176 ? 68 : Math.min(240, Math.round(raw));
      latestW = next;
      setSidebarWidth(next);
    };

    const onUp = () => {
      setResizingSidebar(false);
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", onUp);
      try {
        localStorage.setItem("lt-sidebar-width", String(latestW));
      } catch {
        // noop
      }
    };

    window.addEventListener("mousemove", onMove);
    window.addEventListener("mouseup", onUp);
  };

  const handleToggleSidebar = () => {
    const next = sidebarCollapsed ? 208 : 68;
    setSidebarWidth(next);
    try {
      localStorage.setItem("lt-sidebar-width", String(next));
    } catch {
      // noop
    }
  };
  const [config, setConfig] = useState<AppConfig>(DEFAULT_CONFIG);
  const [savedNotice, setSavedNotice] = useState<string | null>(null);
  const [configError, setConfigError] = useState<string | null>(null);

  // Logo 连击彩蛋（下雪 + 薄薄积雪覆盖）
  const logoClickTimesRef = useRef<number[]>([]);
  const easterRoundRef = useRef(0);
  const snowTimersRef = useRef<number[]>([]);
  const [logoPopKey, setLogoPopKey] = useState(0);
  const [easterToast, setEasterToast] = useState<string | null>(null);
  const [snowWaveKey, setSnowWaveKey] = useState(0);
  const [snowActive, setSnowActive] = useState(false);
  const [snowMelting, setSnowMelting] = useState(false);
  const [snowflakes, setSnowflakes] = useState<
    Array<{
      id: number;
      kind: "dot" | "flake" | "pill";
      text: string;
      leftPct: number;
      size: number;
      delayS: number;
      durS: number;
      swayPx: number;
      rotDeg: number;
    }>
  >([]);

  const handleLogoClick = () => {
    const now = Date.now();
    setLogoPopKey((k) => k + 1);
    const recent = logoClickTimesRef.current.filter((t) => now - t < 2200);
    recent.push(now);
    logoClickTimesRef.current = recent;

    if (recent.length >= 5) {
      logoClickTimesRef.current = [];
      for (const id of snowTimersRef.current) {
        window.clearTimeout(id);
      }
      snowTimersRef.current = [];

      const greetings = ["你好!", "Hello!", "こんにちは!", "Bonjour!", "Hola!", "안녕하세요!"];
      const flakeGlyphs = ["❄", "❅", "✻"];
      const flakes: typeof snowflakes = [];

      // 6 枚多语言问候雪花，均匀分布在上方不同位置飘落
      greetings.forEach((text, i) => {
        flakes.push({
          id: now + i,
          kind: "pill",
          text,
          leftPct: 10 + i * 15 + ((i % 2 === 0 ? -1 : 1) * 2),
          size: 11,
          delayS: i * 0.34,
          durS: 4.8 + (i % 3) * 0.7,
          swayPx: (i % 2 === 0 ? 1 : -1) * (18 + (i % 3) * 8),
          rotDeg: (i % 2 === 0 ? 1 : -1) * 14,
        });
      });

      // 22 枚雪花与柔光雪点铺满全屏
      for (let i = 0; i < 22; i++) {
        const isGlyph = i % 3 === 0;
        flakes.push({
          id: now + 100 + i,
          kind: isGlyph ? "flake" : "dot",
          text: isGlyph ? flakeGlyphs[i % flakeGlyphs.length] : "",
          leftPct: ((i * 37 + 11) % 94) + 3,
          size: isGlyph ? 11 + (i % 4) * 3 : 4 + (i % 4) * 2,
          delayS: (i % 9) * 0.28 + Math.floor(i / 9) * 0.35,
          durS: 3.8 + (i % 5) * 0.65,
          swayPx: (i % 2 === 0 ? 1 : -1) * (14 + (i % 4) * 9),
          rotDeg: (i % 2 === 0 ? 1 : -1) * (90 + (i % 4) * 45),
        });
      }

      setSnowWaveKey((k) => k + 1);
      setSnowflakes(flakes);
      setSnowActive(true);
      setSnowMelting(false);

      const messages = [
        "❄️ 下雪啦！愿你每次翻译都像初雪一样澄澈 ✨",
        "🌍 Hello · 你好 · こんにちは · Bonjour · Hola!",
        "☃️ 隐藏成就解锁：初雪召唤师（已连点 5 次 Logo）",
      ];
      const msg = messages[easterRoundRef.current % messages.length];
      easterRoundRef.current += 1;
      setEasterToast(msg);

      const tToast = window.setTimeout(() => {
        setEasterToast((cur) => (cur === msg ? null : cur));
      }, 3600);
      const tMelt = window.setTimeout(() => {
        setSnowMelting(true);
      }, 6400);
      const tEnd = window.setTimeout(() => {
        setSnowActive(false);
        setSnowMelting(false);
        setSnowflakes([]);
      }, 8000);
      snowTimersRef.current = [tToast, tMelt, tEnd];
    }
  };

  // 翻译状态
  const [sourceLang, setSourceLang] = useState("auto");
  const [targetLang, setTargetLang] = useState("zh-CN");
  const [engine, setEngine] = useState<AppConfig["textEngine"]>("google");
  const [sourceText, setSourceText] = useState("");
  const [translatedText, setTranslatedText] = useState("");
  const [detectedLang, setDetectedLang] = useState("");
  const [translating, setTranslating] = useState(false);
  const [translateError, setTranslateError] = useState<string | null>(null);
  const [copiedId, setCopiedId] = useState<string | null>(null);

  // 历史记录
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [clipboardHistory, setClipboardHistory] = useState<ClipboardHistoryItem[]>([]);
  const [historyQuery, setHistoryQuery] = useState("");
  const [ocrLanguages, setOcrLanguages] = useState<OcrLanguage[]>([]);

  const loadOcrLanguages = useCallback(async () => {
    try {
      const list = await invoke<OcrLanguage[]>("get_ocr_languages_cmd");
      setOcrLanguages(list);
    } catch {
      // noop
    }
  }, []);

  // 软件更新状态（不定时后台检测 + 弹窗提醒 + 关闭后同版本不再打扰）
  const [appVersion, setAppVersion] = useState("0.2.8");
  const {
    updateStatus,
    availableUpdate,
    updateMessage,
    downloadProgress,
    showUpdateModal,
    checkForUpdate: handleCheckUpdate,
    dismissUpdateModal,
    installUpdate: handleInstallUpdate,
  } = useUpdater(config.autoCheckUpdate);

  const loadInitialData = useCallback(async () => {
    try {
      const cfg = await invoke<AppConfig>("get_config");
      setConfig(cfg);
      setSourceLang(cfg.sourceLang);
      setTargetLang(cfg.targetLang);
      setEngine(cfg.textEngine);
    } catch {
      // 忽略预览环境错误
    }
    try {
      const ver = await getVersion();
      setAppVersion(ver);
    } catch {
      // 忽略预览环境错误
    }
    try {
      const items = await invoke<HistoryItem[]>("get_history");
      setHistory(items);
    } catch {
      // 忽略预览环境错误
    }
    try {
      const clipItems = await invoke<ClipboardHistoryItem[]>("get_clipboard_history_cmd");
      setClipboardHistory(clipItems);
    } catch {
      // 忽略预览环境错误
    }
    loadOcrLanguages();
  }, [loadOcrLanguages]);

  useEffect(() => {
    loadInitialData();
    let unlisten: (() => void) | undefined;
    let unlistenSettings: (() => void) | undefined;
    let unlistenClipboard: (() => void) | undefined;
    listen("history-updated", async () => {
      try {
        const items = await invoke<HistoryItem[]>("get_history");
        setHistory(items);
      } catch {
        // noop
      }
    }).then((fn) => {
      unlisten = fn;
    });
    listen<ClipboardHistoryItem[]>("clipboard-history-updated", (event) => {
      setClipboardHistory(event.payload || []);
    }).then((fn) => {
      unlistenClipboard = fn;
    });
    listen("open-settings", () => {
      setActiveTab("settings");
    }).then((fn) => {
      unlistenSettings = fn;
    });
    return () => {
      if (unlisten) unlisten();
      if (unlistenSettings) unlistenSettings();
      if (unlistenClipboard) unlistenClipboard();
    };
  }, [loadInitialData]);

  const handleCopy = async (text: string, key: string) => {
    if (!text) return;
    try {
      await navigator.clipboard.writeText(text);
      setCopiedId(key);
      setTimeout(() => setCopiedId(null), 1500);
    } catch {
      // noop
    }
  };

  const handleSpeak = (text: string, lang: string) => {
    if (!text || !("speechSynthesis" in window)) return;
    window.speechSynthesis.cancel();
    const utter = new SpeechSynthesisUtterance(text);
    utter.lang = lang === "auto" ? "zh-CN" : lang;
    window.speechSynthesis.speak(utter);
  };

  const handleTranslate = async () => {
    if (!sourceText.trim() || translating) return;
    setTranslating(true);
    setTranslateError(null);
    try {
      const res = await invoke<TranslationResult>("translate_cmd", {
        text: sourceText,
        sourceLang,
        targetLang,
        engine,
        mode: "manual",
      });
      setTranslatedText(res.translatedText);
      setDetectedLang(res.detectedLang);
      if (config.autoCopyResult) {
        await navigator.clipboard.writeText(res.translatedText).catch(() => {});
      }
    } catch (err) {
      setTranslateError(String(err));
    } finally {
      setTranslating(false);
    }
  };

  const handleSwapLanguages = () => {
    const nextSource = targetLang;
    const nextTarget = sourceLang === "auto" ? "en" : sourceLang;
    setSourceLang(nextSource);
    setTargetLang(nextTarget);
    if (translatedText) {
      setSourceText(translatedText);
      setTranslatedText(sourceText);
    }
  };

  const handleSaveConfig = async () => {
    setConfigError(null);
    setSavedNotice(null);
    try {
      const updated = await invoke<AppConfig>("update_config", { config });
      setConfig(updated);
      setEngine(updated.textEngine);
      setSourceLang(updated.sourceLang);
      setTargetLang(updated.targetLang);
      setSavedNotice("设置已保存并立即生效");
      try {
        localStorage.setItem("yike-theme", updated.theme);
      } catch {
        // noop
      }
      applyTheme(updated.theme);
      setTimeout(() => setSavedNotice(null), 2500);
    } catch (err) {
      setConfigError(String(err));
    }
  };

  const handleDeleteHistory = async (id: string) => {
    try {
      const items = await invoke<HistoryItem[]>("remove_history_item", { id });
      setHistory(items);
    } catch {
      // noop
    }
  };

  const handleClearHistory = async () => {
    try {
      await invoke("clear_all_history");
      setHistory([]);
    } catch {
      // noop
    }
  };

  const [recording, setRecording] = useState(false);
  const [recordingSecs, setRecordingSecs] = useState(0);
  const [recordingToast, setRecordingToast] = useState<{
    kind: "error" | "success";
    text: string;
  } | null>(null);

  const showRecordingToast = (kind: "error" | "success", text: string) => {
    setRecordingToast({ kind, text });
    window.setTimeout(() => {
      setRecordingToast((cur) => (cur?.text === text ? null : cur));
    }, 5000);
  };

  useEffect(() => {
    invoke<{ recording: boolean; elapsedSecs: number }>("get_recording_status_cmd")
      .then((st) => {
        setRecording(Boolean(st.recording));
        setRecordingSecs(st.elapsedSecs || 0);
      })
      .catch(() => {});

    let unlistenRec: (() => void) | undefined;
    let unlistenErr: (() => void) | undefined;
    let unlistenSaved: (() => void) | undefined;
    let unlistenOpenClip: (() => void) | undefined;
    listen<{ recording: boolean; elapsedSecs: number }>("recording-status-changed", (event) => {
      setRecording(Boolean(event.payload.recording));
      setRecordingSecs(event.payload.elapsedSecs || 0);
    }).then((fn) => {
      unlistenRec = fn;
    });
    listen<string>("recording-error", (event) => {
      showRecordingToast("error", event.payload);
    }).then((fn) => {
      unlistenErr = fn;
    });
    listen<string>("recording-saved", (event) => {
      showRecordingToast("success", `录屏已保存并加入剪贴板视频历史：${event.payload}`);
    }).then((fn) => {
      unlistenSaved = fn;
    });
    listen("open-clipboard-tab", () => {
      setActiveTab("clipboard");
    }).then((fn) => {
      unlistenOpenClip = fn;
    });
    return () => {
      if (unlistenRec) unlistenRec();
      if (unlistenErr) unlistenErr();
      if (unlistenSaved) unlistenSaved();
      if (unlistenOpenClip) unlistenOpenClip();
    };
  }, []);

  useEffect(() => {
    if (!recording) return;
    const timer = window.setInterval(() => {
      setRecordingSecs((s) => s + 1);
    }, 1000);
    return () => window.clearInterval(timer);
  }, [recording]);

  const formatRecDuration = (secs: number) => {
    const m = Math.floor(secs / 60);
    const s = secs % 60;
    return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
  };

  const handleToggleRecording = async () => {
    setTranslateError(null);
    try {
      if (recording) {
        const savedPath = await invoke<string>("stop_recording_cmd");
        showRecordingToast("success", `录屏已保存并加入剪贴板视频历史：${savedPath}`);
      } else {
        await invoke("start_record_overlay_cmd");
      }
    } catch (err) {
      showRecordingToast("error", String(err));
    }
  };

  const handleStartScreenshot = async () => {
    try {
      await invoke("start_screenshot_cmd");
    } catch (err) {
      setTranslateError(String(err));
    }
  };

  const handleTriggerSelection = async () => {
    try {
      await invoke("trigger_selection_from_ui");
    } catch (err) {
      setTranslateError(String(err));
    }
  };

  const filteredHistory = useMemo(() => {
    const q = historyQuery.trim().toLowerCase();
    if (!q) return history;
    return history.filter(
      (item) =>
        item.sourceText.toLowerCase().includes(q) ||
        item.translatedText.toLowerCase().includes(q)
    );
  }, [history, historyQuery]);

  const handleOpenUrl = async (url: string) => {
    try {
      await invoke("open_external_url_cmd", { url });
    } catch {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  };

  const navItems: { id: TabId; label: string; icon: typeof Languages }[] = [
    { id: "translate", label: t("nav_translate"), icon: Languages },
    { id: "clipboard", label: t("nav_clipboard"), icon: ClipboardList },
    { id: "history", label: t("nav_history"), icon: History },
    { id: "settings", label: t("nav_settings"), icon: Settings },
    { id: "about", label: t("nav_about"), icon: Info },
  ];

  return (
    <div className="flex h-screen w-screen bg-slate-50 text-slate-800 select-none dark:bg-[#111113] dark:text-neutral-100">
      {/* 左侧导航栏（支持点击中间 pill 按钮展开/收起，或拖拽分隔条调整宽度） */}
      <aside
        style={{ width: sidebarWidth }}
        className={`flex shrink-0 flex-col overflow-hidden border-r border-slate-200/60 bg-white px-2.5 py-4 will-change-[width] dark:border-white/[0.06] dark:bg-[#18181b] ${
          resizingSidebar
            ? ""
            : "transition-[width] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)]"
        }`}
      >
        <div className="mb-5 flex items-center pl-1.5">
          <button
            type="button"
            onClick={handleLogoClick}
            title="轻译 · Light Translator"
            aria-label="轻译 Logo"
            className="shrink-0 cursor-pointer rounded-xl outline-none transition-transform active:scale-95 focus-visible:ring-2 focus-visible:ring-indigo-500/60"
          >
            <span
              key={logoPopKey}
              className={`block rounded-xl ${logoPopKey > 0 ? "lt-logo-pop" : ""}`}
            >
              <BrandLogo className="h-9 w-9 rounded-xl shadow-sm" />
            </span>
          </button>
          <div
            className={`min-w-0 overflow-hidden whitespace-nowrap transition-[opacity,max-width,margin] duration-200 ease-out ${
              sidebarCollapsed
                ? "ml-0 max-w-0 opacity-0 pointer-events-none"
                : "ml-2.5 max-w-[140px] opacity-100"
            }`}
          >
            <h1 className="truncate text-sm font-semibold tracking-tight text-slate-900 dark:text-neutral-100">
              {t("brand_name")}
            </h1>
            <p className="truncate text-[11px] text-slate-400 dark:text-neutral-500">
              {t("brand_sub")}
            </p>
          </div>
        </div>

        <nav className="flex flex-1 flex-col gap-1">
          {navItems.map((item) => {
            const Icon = item.icon;
            const active = activeTab === item.id;
            return (
              <button
                key={item.id}
                onClick={() => setActiveTab(item.id)}
                title={item.label}
                aria-label={item.label}
                className={`relative flex h-10 w-full items-center overflow-hidden rounded-xl pl-4 pr-3 text-sm font-medium transition-colors ${
                  active
                    ? "bg-indigo-50 text-indigo-600 dark:bg-indigo-500/20 dark:text-indigo-300"
                    : "text-slate-600 hover:bg-slate-100 hover:text-slate-900 dark:text-neutral-400 dark:hover:bg-white/10 dark:hover:text-neutral-100"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span
                  className={`truncate whitespace-nowrap transition-[opacity,max-width,margin] duration-200 ease-out ${
                    sidebarCollapsed
                      ? "ml-0 max-w-0 opacity-0"
                      : "ml-2.5 max-w-[140px] opacity-100"
                  }`}
                >
                  {item.label}
                </span>
                {item.id === "settings" && updateStatus === "available" && (
                  <span
                    className={`h-2 w-2 shrink-0 rounded-full bg-indigo-500 transition-all duration-200 ${
                      sidebarCollapsed ? "absolute right-2.5 top-2" : "ml-auto"
                    }`}
                  />
                )}
              </button>
            );
          })}
        </nav>

        {/* 快捷操作与热键提示 */}
        <div
          className={`mt-4 space-y-2 rounded-2xl border border-slate-200/70 bg-slate-50/90 transition-[padding] duration-300 ease-[cubic-bezier(0.22,1,0.36,1)] dark:border-white/10 dark:bg-[#111113]/70 ${
            sidebarCollapsed ? "p-1.5" : "p-2.5"
          }`}
        >
          <button
            onClick={handleStartScreenshot}
            title={`${t("btn_screenshot")} (${formatShortcut(config.screenshotShortcut)})`}
            aria-label={t("btn_screenshot")}
            className="flex h-9 w-full items-center overflow-hidden rounded-xl bg-indigo-600 px-2.5 text-xs font-medium text-white shadow-sm transition hover:bg-indigo-700"
          >
            <Camera className="h-4 w-4 shrink-0" />
            <span
              className={`truncate whitespace-nowrap transition-[opacity,max-width,margin] duration-200 ease-out ${
                sidebarCollapsed
                  ? "ml-0 max-w-0 opacity-0"
                  : "ml-2 max-w-[110px] opacity-100"
              }`}
            >
              {t("btn_screenshot")}
            </span>
            <kbd
              className={`ml-auto shrink-0 overflow-hidden whitespace-nowrap rounded bg-white/20 text-[10px] transition-[opacity,max-width,padding] duration-200 ease-out ${
                showShortcutBadges
                  ? "max-w-[64px] px-1.5 py-0.5 opacity-100"
                  : "max-w-0 px-0 py-0 opacity-0"
              }`}
            >
              {formatShortcut(config.screenshotShortcut)}
            </kbd>
          </button>

          <button
            onClick={handleToggleRecording}
            title={
              recording
                ? `停止录屏 (${formatRecDuration(recordingSecs)})`
                : `屏幕录制 (${formatShortcut(config.recordingShortcut || "Alt+R")})`
            }
            aria-label={recording ? "停止录屏" : "屏幕录制"}
            className={`flex h-9 w-full items-center overflow-hidden rounded-xl border px-2.5 text-xs font-medium transition ${
              recording
                ? "border-rose-300 bg-rose-500 text-white shadow-sm hover:bg-rose-600 dark:border-rose-500/60"
                : "border-slate-200 bg-white text-slate-700 hover:bg-slate-100 dark:border-white/10 dark:bg-[#18181b] dark:text-neutral-200 dark:hover:bg-white/10"
            }`}
          >
            {recording ? (
              <Square className="h-3.5 w-3.5 shrink-0 fill-current" />
            ) : (
              <Film className="h-4 w-4 shrink-0" />
            )}
            <span
              className={`truncate whitespace-nowrap transition-[opacity,max-width,margin] duration-200 ease-out ${
                sidebarCollapsed
                  ? "ml-0 max-w-0 opacity-0"
                  : "ml-2 max-w-[110px] opacity-100"
              }`}
            >
              {recording ? "停止录屏" : "屏幕录制"}
            </span>
            {recording ? (
              <span
                className={`ml-auto flex shrink-0 items-center gap-1 overflow-hidden whitespace-nowrap rounded bg-black/20 font-mono text-[10px] transition-[opacity,max-width,padding] duration-200 ease-out ${
                  showShortcutBadges
                    ? "max-w-[72px] px-1.5 py-0.5 opacity-100"
                    : "max-w-0 px-0 py-0 opacity-0"
                }`}
              >
                <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-white" />
                {formatRecDuration(recordingSecs)}
              </span>
            ) : (
              <kbd
                className={`ml-auto shrink-0 overflow-hidden whitespace-nowrap rounded bg-slate-100 text-[10px] text-slate-500 transition-[opacity,max-width,padding] duration-200 ease-out dark:bg-white/10 dark:text-neutral-400 ${
                  showShortcutBadges
                    ? "max-w-[64px] px-1.5 py-0.5 opacity-100"
                    : "max-w-0 px-0 py-0 opacity-0"
                }`}
              >
                {formatShortcut(config.recordingShortcut || "Alt+R")}
              </kbd>
            )}
          </button>

          <button
            onClick={handleTriggerSelection}
            title={`${t("btn_selection")} (${formatShortcut(config.selectionShortcut)})`}
            aria-label={t("btn_selection")}
            className="flex h-9 w-full items-center overflow-hidden rounded-xl border border-slate-200 bg-white px-2.5 text-xs font-medium text-slate-700 transition hover:border-indigo-300 hover:text-indigo-600 dark:border-white/10 dark:bg-[#1f1f23] dark:text-neutral-200 dark:hover:border-indigo-400/50 dark:hover:text-indigo-300"
          >
            <MousePointerClick className="h-4 w-4 shrink-0" />
            <span
              className={`truncate whitespace-nowrap transition-[opacity,max-width,margin] duration-200 ease-out ${
                sidebarCollapsed
                  ? "ml-0 max-w-0 opacity-0"
                  : "ml-2 max-w-[110px] opacity-100"
              }`}
            >
              {t("btn_selection")}
            </span>
            <kbd
              className={`ml-auto shrink-0 overflow-hidden whitespace-nowrap rounded bg-slate-100 text-[10px] text-slate-500 transition-[opacity,max-width,padding] duration-200 ease-out dark:bg-white/10 dark:text-neutral-400 ${
                showShortcutBadges
                  ? "max-w-[64px] px-1.5 py-0.5 opacity-100"
                  : "max-w-0 px-0 py-0 opacity-0"
              }`}
            >
              {formatShortcut(config.selectionShortcut)}
            </kbd>
          </button>

          <p
            className={`overflow-hidden px-0.5 text-[11px] leading-relaxed text-slate-400 transition-[opacity,max-height,margin] duration-200 ease-out dark:text-neutral-500 ${
              sidebarCollapsed ? "!mt-0 max-h-0 opacity-0" : "max-h-16 opacity-100"
            }`}
          >
            {t("tray_hint")}
          </p>

          <button
            onClick={() => handleOpenUrl(GITHUB_ISSUE_URL)}
            title={t("btn_issue")}
            aria-label={t("btn_issue")}
            className="flex w-full items-center justify-center overflow-hidden rounded-lg border border-transparent py-1.5 text-[11px] font-medium text-slate-500 transition hover:bg-slate-200/70 hover:text-indigo-600 dark:text-neutral-400 dark:hover:bg-white/10 dark:hover:text-indigo-300"
          >
            <Bug className="h-3.5 w-3.5 shrink-0" />
            <span
              className={`overflow-hidden whitespace-nowrap transition-[opacity,max-width,margin] duration-200 ease-out ${
                sidebarCollapsed
                  ? "ml-0 max-w-0 opacity-0"
                  : "ml-1.5 max-w-[140px] opacity-100"
              }`}
            >
              {t("btn_issue")}
            </span>
          </button>
        </div>
      </aside>

      {/* 侧边栏分隔条：中间 pill 为可点击按钮（单击展开/收起），拖拽分隔条仍可微调宽度 */}
      <div
        role="separator"
        aria-orientation="vertical"
        title="左右拖动调整侧边栏宽度"
        onMouseDown={handleStartSidebarResize}
        className="group relative z-10 -mx-1 flex w-2.5 shrink-0 cursor-col-resize items-center justify-center bg-transparent"
      >
        <button
          type="button"
          onMouseDown={(e) => e.stopPropagation()}
          onClick={handleToggleSidebar}
          aria-expanded={!sidebarCollapsed}
          aria-label={sidebarCollapsed ? "展开侧边栏" : "收起侧边栏"}
          title={sidebarCollapsed ? "点击展开侧边栏" : "点击收起侧边栏"}
          className={`flex h-12 w-2.5 cursor-pointer items-center justify-center rounded-full bg-transparent outline-none focus-visible:ring-2 focus-visible:ring-indigo-500/60`}
        >
          <span
            className={`w-1 rounded-full transition-all ${
              resizingSidebar
                ? "h-14 bg-indigo-500 dark:bg-indigo-400"
                : "h-10 bg-slate-300/80 group-hover:h-14 group-hover:bg-indigo-500/80 hover:h-14 hover:bg-indigo-500 dark:bg-white/20 dark:group-hover:bg-indigo-400/80 dark:hover:bg-indigo-400"
            }`}
          />
        </button>
      </div>

      {/* 右侧主内容区 */}
      <main className="flex flex-1 flex-col overflow-hidden">
        {activeTab === "translate" && (
          <div className="flex h-full flex-col p-6">
            {/* 顶部语言与引擎工具栏 */}
            <div className="mb-4 flex flex-wrap items-center justify-between gap-3">
              <div className="flex items-center gap-2 rounded-xl border border-slate-200 bg-white p-1.5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
                <select
                  value={sourceLang}
                  onChange={(e) => setSourceLang(e.target.value)}
                  className="rounded-lg bg-transparent px-2.5 py-1 text-sm font-medium text-slate-700 outline-none hover:bg-slate-50 dark:text-neutral-200 dark:hover:bg-white/10"
                >
                  {SOURCE_LANGUAGES.map((l) => (
                    <option key={l.code} value={l.code} className="bg-white dark:bg-[#18181b]">
                      {l.label}
                    </option>
                  ))}
                </select>
                <button
                  onClick={handleSwapLanguages}
                  title={t("swap_lang")}
                  className="rounded-lg p-1.5 text-slate-500 transition hover:bg-slate-100 hover:text-indigo-600 dark:text-neutral-400 dark:hover:bg-white/10 dark:hover:text-indigo-300"
                >
                  <ArrowLeftRight className="h-4 w-4" />
                </button>
                <select
                  value={targetLang}
                  onChange={(e) => setTargetLang(e.target.value)}
                  className="rounded-lg bg-transparent px-2.5 py-1 text-sm font-medium text-slate-700 outline-none hover:bg-slate-50 dark:text-neutral-200 dark:hover:bg-white/10"
                >
                  {TARGET_LANGUAGES.map((l) => (
                    <option key={l.code} value={l.code} className="bg-white dark:bg-[#18181b]">
                      {l.label}
                    </option>
                  ))}
                </select>
              </div>

              <div className="flex items-center gap-2">
                <select
                  value={engine}
                  onChange={(e) =>
                    setEngine(e.target.value as AppConfig["textEngine"])
                  }
                  className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-700 shadow-sm outline-none hover:border-indigo-300 dark:border-white/10 dark:bg-[#18181b] dark:text-neutral-200"
                >
                  <option value="google" className="bg-white dark:bg-[#18181b]">{t("engine_google_fallback")}</option>
                  <option value="edge" className="bg-white dark:bg-[#18181b]">{t("engine_edge_cn")}</option>
                  <option value="mymemory" className="bg-white dark:bg-[#18181b]">{t("engine_mymemory")}</option>
                  <option value="openai" className="bg-white dark:bg-[#18181b]">{t("engine_openai")}</option>
                </select>

                <button
                  onClick={handleTranslate}
                  disabled={translating || !sourceText.trim()}
                  className="flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-medium text-white shadow-sm transition hover:bg-indigo-700 disabled:cursor-not-allowed disabled:opacity-50"
                >
                  {translating ? (
                    <Loader2 className="h-3.5 w-3.5 animate-spin" />
                  ) : (
                    <Languages className="h-3.5 w-3.5" />
                  )}
                  {t("btn_translate")}
                </button>
              </div>
            </div>

            {/* 原文与译文双栏 */}
            <div className="grid flex-1 grid-cols-1 gap-4 overflow-hidden md:grid-cols-2">
              <div className="flex flex-col rounded-2xl border border-slate-200/90 bg-white p-4 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
                <div className="mb-2 flex items-center justify-between text-xs text-slate-400">
                  <span>
                    {t("label_source")}
                    {detectedLang && sourceLang === "auto"
                      ? ` · ${t("detected_prefix")} ${getLanguageLabel(detectedLang)}`
                      : ""}
                  </span>
                  <div className="flex items-center gap-1">
                    {sourceText && (
                      <>
                        <button
                          onClick={() => handleSpeak(sourceText, sourceLang)}
                          className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
                          title={t("speak_source")}
                        >
                          <Volume2 className="h-3.5 w-3.5" />
                        </button>
                        <button
                          onClick={() => {
                            setSourceText("");
                            setTranslatedText("");
                            setTranslateError(null);
                          }}
                          className="rounded-lg px-1.5 py-0.5 text-[11px] text-slate-400 hover:bg-slate-100 hover:text-slate-700"
                        >
                          {t("clear")}
                        </button>
                      </>
                    )}
                  </div>
                </div>
                <textarea
                  value={sourceText}
                  onChange={(e) => setSourceText(e.target.value)}
                  onKeyDown={(e) => {
                    if ((e.ctrlKey || e.metaKey) && e.key === "Enter") {
                      e.preventDefault();
                      handleTranslate();
                    }
                  }}
                  placeholder={t("placeholder_source")}
                  className="flex-1 resize-none bg-transparent text-[15px] leading-relaxed text-slate-800 outline-none placeholder:text-slate-300 select-text dark:text-neutral-100 dark:placeholder:text-neutral-600"
                />
                <div className="mt-2 flex items-center justify-between border-t border-slate-100 pt-2 text-[11px] text-slate-400 dark:border-white/10 dark:text-neutral-500">
                  <span>{t("chars_count", { count: sourceText.length })}</span>
                  <span>{t("hint_ctrl_enter")}</span>
                </div>
              </div>

              <div className="flex flex-col rounded-2xl border border-slate-200/90 bg-white p-4 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
                <div className="mb-2 flex items-center justify-between text-xs text-slate-400">
                  <span>{t("label_result")} · {getEngineLabel(engine)}</span>
                  <div className="flex items-center gap-1">
                    {translatedText && (
                      <>
                        <button
                          onClick={() => handleSpeak(translatedText, targetLang)}
                          className="rounded-lg p-1 text-slate-400 hover:bg-slate-100 hover:text-slate-700"
                          title={t("speak_result")}
                        >
                          <Volume2 className="h-3.5 w-3.5" />
                        </button>
                        <button
                          onClick={() => handleCopy(translatedText, "main-result")}
                          className="flex items-center gap-1 rounded-lg px-2 py-0.5 text-[11px] text-slate-500 hover:bg-slate-100 hover:text-indigo-600"
                        >
                          {copiedId === "main-result" ? (
                            <>
                              <Check className="h-3.5 w-3.5 text-emerald-500" />
                              {t("copied")}
                            </>
                          ) : (
                            <>
                              <Copy className="h-3.5 w-3.5" />
                              {t("copy")}
                            </>
                          )}
                        </button>
                      </>
                    )}
                  </div>
                </div>

                {translateError ? (
                  <div className="rounded-xl border border-rose-200 bg-rose-50 p-3 text-xs leading-relaxed text-rose-700 select-text">
                    {translateError}
                  </div>
                ) : (
                  <div className="flex-1 overflow-y-auto whitespace-pre-wrap text-[15px] leading-relaxed text-slate-800 select-text dark:text-neutral-100">
                    {translatedText ? (
                      translatedText
                    ) : (
                      <span className="text-slate-300 dark:text-neutral-600">
                        {translating ? t("translating") : t("placeholder_result")}
                      </span>
                    )}
                  </div>
                )}

                <div className="mt-2 flex items-center justify-between border-t border-slate-100 pt-2 text-[11px] text-slate-400 dark:border-white/10 dark:text-neutral-500">
                  <span>{getLanguageLabel(targetLang)}</span>
                  <span>
                    {config.ocrEngine === "offline"
                      ? t("ocr_status_offline")
                      : config.ocrApiKey
                      ? t("ocr_status_vision_ok")
                      : t("ocr_status_vision_no_key")}
                  </span>
                </div>
              </div>
            </div>
          </div>
        )}

        {activeTab === "clipboard" && (
          <ClipboardTab
            items={clipboardHistory}
            enabled={config.enableClipboardHistory}
            onToggleEnabled={async (next) => {
              try {
                const updated = await invoke<AppConfig>(
                  "set_clipboard_watch_enabled_cmd",
                  { enabled: next }
                );
                setConfig(updated);
              } catch {
                setConfig((prev) => ({ ...prev, enableClipboardHistory: next }));
              }
            }}
            onDelete={async (id) => {
              try {
                const updated = await invoke<ClipboardHistoryItem[]>(
                  "remove_clipboard_item_cmd",
                  { id }
                );
                evictClipboardImageCache(id);
                setClipboardHistory(updated);
              } catch {
                // noop
              }
            }}
            onClearAll={async () => {
              try {
                await invoke("clear_all_clipboard_history_cmd");
                clearClipboardImageCache();
                setClipboardHistory([]);
              } catch {
                // noop
              }
            }}
            onTranslateText={(text) => {
              setSourceText(text);
              setTranslatedText("");
              setTranslateError(null);
              setActiveTab("translate");
            }}
          />
        )}

        {activeTab === "history" && (
          <HistoryTab
            history={history}
            filteredHistory={filteredHistory}
            query={historyQuery}
            copiedId={copiedId}
            onQueryChange={setHistoryQuery}
            onClearAll={handleClearHistory}
            onCopy={handleCopy}
            onDelete={handleDeleteHistory}
          />
        )}

        {activeTab === "settings" && (
          <SettingsTab
            config={config}
            appVersion={appVersion}
            ocrLanguages={ocrLanguages}
            updateStatus={updateStatus}
            availableUpdate={availableUpdate}
            updateMessage={updateMessage}
            downloadProgress={downloadProgress}
            configError={configError}
            savedNotice={savedNotice}
            onChangeConfig={setConfig}
            onSaveConfig={handleSaveConfig}
            onCheckUpdate={handleCheckUpdate}
            onInstallUpdate={handleInstallUpdate}
            onRefreshOcrLanguages={loadOcrLanguages}
          />
        )}

        {activeTab === "about" && (
          <AboutTab
            appVersion={appVersion}
            onOpenUrl={handleOpenUrl}
            onCheckUpdate={() => {
              setActiveTab("settings");
              handleCheckUpdate(false);
            }}
          />
        )}
      </main>

      <UpdateModal
        open={showUpdateModal}
        currentVersion={appVersion}
        update={availableUpdate}
        status={updateStatus}
        progress={downloadProgress}
        message={updateMessage}
        onDismiss={dismissUpdateModal}
        onInstall={handleInstallUpdate}
      />

      {recordingToast && (
        <div
          className={`fixed bottom-5 right-5 z-50 max-w-md rounded-xl border px-4 py-2.5 text-xs shadow-lg ${
            recordingToast.kind === "error"
              ? "border-rose-200 bg-rose-50 text-rose-700 dark:border-rose-500/40 dark:bg-rose-950/90 dark:text-rose-200"
              : "border-emerald-200 bg-emerald-50 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-950/90 dark:text-emerald-200"
          }`}
        >
          {recordingToast.text}
        </div>
      )}

      {snowActive && (
        <div
          key={snowWaveKey}
          aria-hidden="true"
          className="pointer-events-none fixed inset-0 z-50 overflow-hidden"
        >
          {/* 顶部淡淡寒霜光晕 */}
          <div
            className={`lt-snow-frost fixed inset-x-0 top-0 h-14 bg-gradient-to-b from-sky-100/55 via-white/25 to-transparent dark:from-sky-200/20 dark:via-white/10 dark:to-transparent ${
              snowMelting ? "opacity-0" : "opacity-100"
            }`}
          />

          {/* 左侧边栏顶部薄薄积雪 */}
          <div
            style={{ width: sidebarWidth }}
            className={`lt-snow-frost fixed left-0 top-0 h-3 bg-gradient-to-b from-white/95 via-sky-50/75 to-transparent shadow-[0_2px_10px_rgba(186,230,253,0.45)] dark:from-slate-100/80 dark:via-sky-100/35 dark:to-transparent ${
              snowMelting ? "opacity-0" : "opacity-100"
            }`}
          />

          {/* Logo 顶帽一点积雪 */}
          <svg
            viewBox="0 0 40 12"
            className={`lt-snow-frost fixed left-[14px] top-[11px] h-3 w-10 drop-shadow-sm ${
              snowMelting ? "opacity-0" : "opacity-100"
            }`}
          >
            <path
              d="M2,10 C4,3 11,1 20,2 C29,1 36,3 38,10 C32,8 26,11 20,9 C14,11 8,8 2,10 Z"
              className="fill-white/95 dark:fill-slate-100/90"
            />
          </svg>

          {/* 右侧主区域边缘薄霜 */}
          <div
            className={`lt-snow-frost fixed inset-y-0 right-0 w-3 bg-gradient-to-l from-white/50 to-transparent dark:from-sky-100/15 dark:to-transparent ${
              snowMelting ? "opacity-0" : "opacity-100"
            }`}
          />

          {/* 飘落的雪花与多语言问候雪片 */}
          {snowflakes.map((p) => {
            const style = {
              left: `${p.leftPct}%`,
              top: "-28px",
              ["--delay" as string]: `${p.delayS}s`,
              ["--dur" as string]: `${p.durS}s`,
              ["--sway" as string]: `${p.swayPx}px`,
              ["--rot" as string]: `${p.rotDeg}deg`,
            };
            if (p.kind === "pill") {
              return (
                <span
                  key={p.id}
                  style={style}
                  className="lt-snowflake fixed whitespace-nowrap rounded-full border border-sky-200/80 bg-white/90 px-2 py-0.5 text-[11px] font-medium text-sky-700 shadow-sm backdrop-blur-sm dark:border-sky-200/35 dark:bg-[#1c2330]/85 dark:text-sky-100"
                >
                  ❄ {p.text}
                </span>
              );
            }
            if (p.kind === "flake") {
              return (
                <span
                  key={p.id}
                  style={{ ...style, fontSize: `${p.size}px` }}
                  className="lt-snowflake fixed leading-none text-sky-200 drop-shadow-[0_1px_4px_rgba(56,189,248,0.45)] dark:text-white/90"
                >
                  {p.text}
                </span>
              );
            }
            return (
              <span
                key={p.id}
                style={{
                  ...style,
                  width: `${p.size}px`,
                  height: `${p.size}px`,
                }}
                className="lt-snowflake fixed rounded-full bg-white/90 shadow-[0_0_8px_rgba(186,230,253,0.9)] dark:bg-slate-100/90"
              />
            );
          })}

          {/* 底部一层薄薄起伏的积雪 */}
          <svg
            viewBox="0 0 1200 44"
            preserveAspectRatio="none"
            className={`lt-snow-bank fixed inset-x-0 bottom-0 h-9 w-full drop-shadow-[0_-2px_8px_rgba(186,230,253,0.45)] ${
              snowMelting ? "opacity-0" : "opacity-100"
            }`}
          >
            <path
              d="M0,26 C90,14 170,30 280,22 C390,14 470,28 600,20 C730,12 830,30 960,18 C1060,10 1140,24 1200,18 L1200,44 L0,44 Z"
              className="fill-sky-100/70 dark:fill-sky-100/35"
            />
            <path
              d="M0,32 C110,20 220,34 340,26 C460,18 560,34 690,26 C820,18 930,34 1060,24 C1125,20 1170,28 1200,26 L1200,44 L0,44 Z"
              className="fill-white/95 dark:fill-slate-100/85"
            />
          </svg>
        </div>
      )}

      {easterToast && (
        <div className="pointer-events-none fixed bottom-10 left-1/2 z-50 -translate-x-1/2 whitespace-nowrap rounded-full border border-sky-200/80 bg-white/95 px-4 py-2 text-xs font-medium text-sky-800 shadow-lg backdrop-blur-md dark:border-sky-200/30 dark:bg-[#161c26]/95 dark:text-sky-100">
          {easterToast}
        </div>
      )}
    </div>
  );
}
