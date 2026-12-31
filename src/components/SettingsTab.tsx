import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Check, Download, ExternalLink, Loader2, Monitor, Moon, RefreshCw, RotateCcw, Sun } from "lucide-react";
import { Update } from "@tauri-apps/plugin-updater";
import { AppConfig, OcrLanguage, ThemeMode, UiLangMode } from "../types";
import { DEFAULT_CONFIG, OCR_PRESETS, REPLY_AI_PRESETS } from "../constants/config";
import { UpdateStatus } from "../hooks/useUpdater";
import { applyTheme } from "../hooks/useTheme";
import { UI_LANGUAGE_OPTIONS, useI18n } from "../i18n";
import { SOURCE_LANGUAGES, TARGET_LANGUAGES } from "../utils/languages";
import { isMacOS } from "../utils/shortcuts";
import ShortcutRecorder from "./ShortcutRecorder";

interface SettingsTabProps {
  config: AppConfig;
  appVersion: string;
  ocrLanguages: OcrLanguage[];
  updateStatus: UpdateStatus;
  availableUpdate: Update | null;
  updateMessage: string | null;
  downloadProgress: number;
  configError: string | null;
  savedNotice: string | null;
  onChangeConfig: (next: AppConfig) => void;
  onSaveConfig: () => void;
  onCheckUpdate: (silent: boolean) => void;
  onInstallUpdate: () => void;
  onRefreshOcrLanguages: () => void;
}

export default function SettingsTab({
  config,
  appVersion,
  ocrLanguages,
  updateStatus,
  availableUpdate,
  updateMessage,
  downloadProgress,
  configError,
  savedNotice,
  onChangeConfig,
  onSaveConfig,
  onCheckUpdate,
  onInstallUpdate,
  onRefreshOcrLanguages,
}: SettingsTabProps) {
  const { t, setUiLang } = useI18n();
  const macOS = isMacOS();
  const [autoSaveState, setAutoSaveState] = useState<"idle" | "saving" | "saved" | "error">("idle");
  const [autoSaveError, setAutoSaveError] = useState<string | null>(null);
  const debounceTimerRef = useRef<number | null>(null);
  const savedResetTimerRef = useRef<number | null>(null);

  useEffect(() => {
    return () => {
      if (debounceTimerRef.current !== null) window.clearTimeout(debounceTimerRef.current);
      if (savedResetTimerRef.current !== null) window.clearTimeout(savedResetTimerRef.current);
    };
  }, []);

  const writeConfigNow = (next: AppConfig) => {
    setAutoSaveState("saving");
    setAutoSaveError(null);
    invoke("update_config", { config: next })
      .then(() => {
        setAutoSaveState("saved");
        if (savedResetTimerRef.current !== null) window.clearTimeout(savedResetTimerRef.current);
        savedResetTimerRef.current = window.setTimeout(() => {
          setAutoSaveState("idle");
        }, 1800);
      })
      .catch((err) => {
        setAutoSaveState("error");
        setAutoSaveError(String(err));
      });
  };

  const persistConfig = (next: AppConfig) => {
    onChangeConfig(next);
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
      debounceTimerRef.current = null;
    }
    writeConfigNow(next);
  };

  const persistConfigDebounced = (next: AppConfig) => {
    onChangeConfig(next);
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
    }
    debounceTimerRef.current = window.setTimeout(() => {
      debounceTimerRef.current = null;
      writeConfigNow(next);
    }, 450);
  };

  return (
    <div className="flex h-full flex-col overflow-y-auto p-6">
      <div className="mx-auto w-full max-w-2xl space-y-5">
        {macOS && (
          <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
            <h2 className="mb-1 text-sm font-semibold text-slate-900 dark:text-neutral-100">
              {t("mac_permissions_title")}
            </h2>
            <p className="mb-4 text-xs leading-relaxed text-slate-500 dark:text-neutral-400">
              {t("mac_permissions_desc")}
            </p>
            <div className="grid gap-3 sm:grid-cols-2">
              {([
                ["screen_capture", "mac_permission_screen_title", "mac_permission_screen_desc"],
                ["accessibility", "mac_permission_accessibility_title", "mac_permission_accessibility_desc"],
              ] as const).map(([permission, titleKey, descKey]) => (
                <div key={permission} className="rounded-xl border border-slate-200 bg-slate-50 p-3 dark:border-white/10 dark:bg-[#111113]">
                  <div className="mb-1 text-xs font-semibold text-slate-800 dark:text-neutral-200">{t(titleKey)}</div>
                  <p className="mb-3 min-h-8 text-[11px] leading-relaxed text-slate-500 dark:text-neutral-400">{t(descKey)}</p>
                  <button
                    type="button"
                    onClick={() => invoke("open_macos_permission_settings_cmd", { permission }).catch(() => {})}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-indigo-200 bg-indigo-50 px-3 py-2 text-xs font-medium text-indigo-700 transition hover:bg-indigo-100 dark:border-indigo-400/40 dark:bg-indigo-500/20 dark:text-indigo-300"
                  >
                    {t("mac_permission_open_settings")}<ExternalLink className="h-3 w-3" />
                  </button>
                </div>
              ))}
            </div>
          </section>
        )}
        {/* 外观与开机启动 */}
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
          <h2 className="mb-4 text-sm font-semibold text-slate-900 dark:text-neutral-100">
            {t("settings_appearance_title")}
          </h2>

          <div className="mb-4">
            <div className="mb-2 flex items-center justify-between">
              <span className="text-xs font-medium text-slate-600 dark:text-neutral-400">
                {t("ui_lang_title")}
              </span>
              <span className="text-[11px] text-slate-400 dark:text-neutral-500">
                {t("ui_lang_desc")}
              </span>
            </div>
            <select
              value={config.uiLang || "auto"}
              onChange={(e) => {
                const nextLang = e.target.value as UiLangMode;
                persistConfig({ ...config, uiLang: nextLang });
                setUiLang(nextLang);
              }}
              className="w-full rounded-xl border border-slate-200 bg-slate-50 px-3 py-2 text-xs font-medium text-slate-700 outline-none focus:border-indigo-400 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-200"
            >
              {UI_LANGUAGE_OPTIONS.map((opt) => (
                <option key={opt.value} value={opt.value} className="bg-white dark:bg-[#18181b]">
                  {opt.label}
                </option>
              ))}
            </select>
          </div>

          <div className="mb-4">
            <span className="mb-2 block text-xs font-medium text-slate-600 dark:text-neutral-400">
              {t("theme_title")}
            </span>
            <div className="grid grid-cols-3 gap-2">
              {(
                [
                  { id: "system", label: t("theme_system"), icon: Monitor },
                  { id: "light", label: t("theme_light"), icon: Sun },
                  { id: "dark", label: t("theme_dark"), icon: Moon },
                ] as { id: ThemeMode; label: string; icon: typeof Monitor }[]
              ).map((opt) => {
                const Icon = opt.icon;
                const active = config.theme === opt.id;
                return (
                  <button
                    key={opt.id}
                    type="button"
                    onClick={() => {
                      onChangeConfig({ ...config, theme: opt.id });
                      try {
                        localStorage.setItem("yike-theme", opt.id);
                      } catch {
                        // noop
                      }
                      applyTheme(opt.id, true);
                      invoke("set_theme_cmd", { theme: opt.id }).catch(() => {});
                    }}
                    className={`flex items-center justify-center gap-1.5 rounded-xl border px-3 py-2 text-xs font-medium transition ${
                      active
                        ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                        : "border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-white/20"
                    }`}
                  >
                    <Icon className="h-3.5 w-3.5" />
                    {opt.label}
                  </button>
                );
              })}
            </div>
          </div>

          <label className="flex items-center gap-2 text-xs text-slate-600 cursor-pointer dark:text-neutral-300">
            <input
              type="checkbox"
              checked={config.autostart}
              onChange={(e) =>
                persistConfig({ ...config, autostart: e.target.checked })
              }
              className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
            />
            {t("autostart_label")}
          </label>
        </section>

        {/* 软件更新（热更新） */}
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
          <div className="mb-3 flex items-center justify-between">
            <div>
              <h2 className="text-sm font-semibold text-slate-900 dark:text-neutral-100">
                {t("update_title")}
              </h2>
              <p className="mt-0.5 text-xs text-slate-400 dark:text-neutral-500">
                {t("update_subtitle", { version: appVersion })}
              </p>
            </div>

            <div className="flex items-center gap-2">
              {updateStatus === "available" && availableUpdate && (
                <button
                  type="button"
                  onClick={onInstallUpdate}
                  className="flex items-center gap-1.5 rounded-xl bg-indigo-600 px-3 py-1.5 text-xs font-medium text-white shadow-sm transition hover:bg-indigo-700"
                >
                  <Download className="h-3.5 w-3.5" />
                  {t("update_to_ver", { version: availableUpdate.version })}
                </button>
              )}
              <button
                type="button"
                onClick={() => onCheckUpdate(false)}
                disabled={
                  updateStatus === "checking" || updateStatus === "downloading"
                }
                className="flex items-center gap-1.5 rounded-xl border border-slate-200 bg-white px-3 py-1.5 text-xs font-medium text-slate-700 transition hover:border-indigo-300 hover:text-indigo-600 disabled:opacity-50 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-200"
              >
                {updateStatus === "checking" ||
                updateStatus === "downloading" ? (
                  <Loader2 className="h-3.5 w-3.5 animate-spin" />
                ) : (
                  <RefreshCw className="h-3.5 w-3.5" />
                )}
                {updateStatus === "checking" ? t("update_checking") : t("update_check")}
              </button>
            </div>
          </div>

          <label className="flex items-center gap-2 text-xs text-slate-600 cursor-pointer dark:text-neutral-300">
            <input
              type="checkbox"
              checked={config.autoCheckUpdate}
              onChange={(e) =>
                persistConfig({ ...config, autoCheckUpdate: e.target.checked })
              }
              className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
            />
            {t("update_auto_check")}
          </label>

          {updateStatus === "downloading" && (
            <div className="mt-3">
              <div className="mb-1 flex justify-between text-[11px] text-slate-500 dark:text-neutral-400">
                <span>{updateMessage}</span>
                <span>{downloadProgress}%</span>
              </div>
              <div className="h-1.5 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
                <div
                  className="h-full bg-indigo-600 transition-all"
                  style={{ width: `${downloadProgress}%` }}
                />
              </div>
            </div>
          )}

          {updateMessage && updateStatus !== "downloading" && (
            <p
              className={`mt-2.5 text-xs leading-relaxed whitespace-pre-wrap ${
                updateStatus === "error"
                  ? "text-rose-500"
                  : updateStatus === "available"
                  ? "text-indigo-600 dark:text-indigo-400"
                  : "text-emerald-600 dark:text-emerald-400"
              }`}
            >
              {updateMessage}
            </p>
          )}
        </section>

        {/* 快捷键设置 */}
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
          <div className="mb-1 flex items-center justify-between gap-2">
            <h2 className="text-sm font-semibold text-slate-900 dark:text-neutral-100">
              {t("shortcuts_title")}
            </h2>
            {(config.selectionShortcut !== DEFAULT_CONFIG.selectionShortcut ||
              config.screenshotShortcut !== DEFAULT_CONFIG.screenshotShortcut ||
              (config.clipboardShortcut || DEFAULT_CONFIG.clipboardShortcut) !==
                DEFAULT_CONFIG.clipboardShortcut ||
              (config.recordingShortcut || DEFAULT_CONFIG.recordingShortcut) !==
                DEFAULT_CONFIG.recordingShortcut ||
              (config.openWindowShortcut || DEFAULT_CONFIG.openWindowShortcut) !==
                DEFAULT_CONFIG.openWindowShortcut) && (
              <button
                type="button"
                onClick={() =>
                  persistConfig({
                    ...config,
                    selectionShortcut: DEFAULT_CONFIG.selectionShortcut,
                    screenshotShortcut: DEFAULT_CONFIG.screenshotShortcut,
                    clipboardShortcut: DEFAULT_CONFIG.clipboardShortcut,
                    recordingShortcut: DEFAULT_CONFIG.recordingShortcut,
                    openWindowShortcut: DEFAULT_CONFIG.openWindowShortcut,
                  })
                }
                className="flex items-center gap-1 rounded-lg border border-slate-200 bg-white px-2.5 py-1 text-[11px] font-medium text-slate-600 transition hover:border-indigo-300 hover:text-indigo-600 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-indigo-400/50 dark:hover:text-indigo-300"
              >
                <RotateCcw className="h-3 w-3" />
                {t("shortcut_reset_all")}
              </button>
            )}
          </div>
          <p className="mb-4 text-xs text-slate-400">{t("shortcut_record_hint")}</p>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <ShortcutRecorder
              label={t("shortcut_selection")}
              value={config.selectionShortcut}
              defaultValue={DEFAULT_CONFIG.selectionShortcut}
              macOS={macOS}
              onChange={(next) =>
                persistConfig({ ...config, selectionShortcut: next })
              }
            />
            <ShortcutRecorder
              label={t("shortcut_screenshot")}
              value={config.screenshotShortcut}
              defaultValue={DEFAULT_CONFIG.screenshotShortcut}
              macOS={macOS}
              onChange={(next) =>
                persistConfig({ ...config, screenshotShortcut: next })
              }
            />
            <ShortcutRecorder
              label={t("shortcut_clipboard")}
              value={config.clipboardShortcut ?? DEFAULT_CONFIG.clipboardShortcut}
              defaultValue={DEFAULT_CONFIG.clipboardShortcut}
              macOS={macOS}
              onChange={(next) =>
                persistConfig({ ...config, clipboardShortcut: next })
              }
            />
            <ShortcutRecorder
              label={t("shortcut_screen_record")}
              value={config.recordingShortcut ?? DEFAULT_CONFIG.recordingShortcut}
              defaultValue={DEFAULT_CONFIG.recordingShortcut}
              macOS={macOS}
              onChange={(next) =>
                persistConfig({ ...config, recordingShortcut: next })
              }
            />
            <ShortcutRecorder
              label={t("shortcut_open_window")}
              value={config.openWindowShortcut ?? DEFAULT_CONFIG.openWindowShortcut}
              defaultValue={DEFAULT_CONFIG.openWindowShortcut}
              macOS={macOS}
              onChange={(next) =>
                persistConfig({ ...config, openWindowShortcut: next })
              }
            />
          </div>

          <div className="mt-4 flex items-center justify-between gap-3 border-t border-slate-100 pt-3.5 dark:border-white/10">
            <div>
              <div className="text-xs font-medium text-slate-700 dark:text-neutral-200">
                剪贴板有效时长
              </div>
              <div className="text-[11px] text-slate-400 dark:text-neutral-500">
                超过有效时长的历史记录将自动清除（含图片缓存）
              </div>
            </div>
            <select
              value={String(config.clipboardTtlMinutes ?? 10080)}
              onChange={(e) =>
                persistConfig({
                  ...config,
                  clipboardTtlMinutes: Number(e.target.value) || 0,
                })
              }
              className="rounded-xl border border-slate-200 bg-slate-50 px-3 py-1.5 text-xs font-medium text-slate-700 outline-none focus:border-indigo-400 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-200"
            >
              <option value="0" className="bg-white dark:bg-[#18181b]">永久保留</option>
              <option value="10" className="bg-white dark:bg-[#18181b]">10 分钟</option>
              <option value="60" className="bg-white dark:bg-[#18181b]">1 小时</option>
              <option value="1440" className="bg-white dark:bg-[#18181b]">1 天</option>
              <option value="10080" className="bg-white dark:bg-[#18181b]">7 天</option>
              <option value="43200" className="bg-white dark:bg-[#18181b]">30 天</option>
            </select>
          </div>
        </section>

        {/* 默认翻译设置 */}
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
          <h2 className="mb-4 text-sm font-semibold text-slate-900 dark:text-neutral-100">
            {t("prefs_title")}
          </h2>
          <div className="grid grid-cols-1 gap-4 sm:grid-cols-3">
            <label className="block">
              <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                {t("pref_default_engine")}
              </span>
              <select
                value={config.textEngine}
                onChange={(e) =>
                  persistConfig({
                    ...config,
                    textEngine: e.target.value as AppConfig["textEngine"],
                  })
                }
                className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100"
              >
                <option value="google" className="bg-white dark:bg-[#18181b]">{t("engine_google")}</option>
                <option value="edge" className="bg-white dark:bg-[#18181b]">{t("engine_edge")}</option>
                <option value="mymemory" className="bg-white dark:bg-[#18181b]">{t("engine_mymemory")}</option>
                <option value="openai" className="bg-white dark:bg-[#18181b]">{t("engine_openai_short")}</option>
              </select>
            </label>
            <label className="block">
              <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                {t("pref_source_lang")}
              </span>
              <select
                value={config.sourceLang}
                onChange={(e) =>
                  persistConfig({ ...config, sourceLang: e.target.value })
                }
                className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100"
              >
                {SOURCE_LANGUAGES.map((l) => (
                  <option key={l.code} value={l.code} className="bg-white dark:bg-[#18181b]">
                    {l.label}
                  </option>
                ))}
              </select>
            </label>
            <label className="block">
              <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                {t("pref_target_lang")}
              </span>
              <select
                value={config.targetLang}
                onChange={(e) =>
                  persistConfig({ ...config, targetLang: e.target.value })
                }
                className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100"
              >
                {TARGET_LANGUAGES.map((l) => (
                  <option key={l.code} value={l.code} className="bg-white dark:bg-[#18181b]">
                    {l.label}
                  </option>
                ))}
              </select>
            </label>
          </div>

          <div className="mt-4">
            <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
              {t("pref_selection_behavior")}
            </span>
            <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
              <button
                type="button"
                onClick={() => persistConfig({ ...config, selectionMode: "toolbar" })}
                className={`rounded-xl border px-3 py-2 text-left text-xs transition ${
                  config.selectionMode === "toolbar"
                    ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                    : "border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-white/20"
                }`}
              >
                <div className="font-medium">{t("pref_mode_toolbar_title")}</div>
                <div className="mt-0.5 text-[11px] opacity-75">
                  {t("pref_mode_toolbar_desc")}
                </div>
              </button>
              <button
                type="button"
                onClick={() => persistConfig({ ...config, selectionMode: "popup" })}
                className={`rounded-xl border px-3 py-2 text-left text-xs transition ${
                  config.selectionMode === "popup"
                    ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                    : "border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-white/20"
                }`}
              >
                <div className="font-medium">{t("pref_mode_popup_title")}</div>
                <div className="mt-0.5 text-[11px] opacity-75">
                  {t("pref_mode_popup_desc")}
                </div>
              </button>
            </div>
          </div>

          <div className="mt-4 flex flex-col gap-2.5 text-xs text-slate-600 dark:text-neutral-300">
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={config.autoSelectionToolbar}
                onChange={(e) =>
                  persistConfig({ ...config, autoSelectionToolbar: e.target.checked })
                }
                className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
              />
              {t("pref_auto_toolbar")}
            </label>
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={config.autoCopyResult}
                onChange={(e) =>
                  persistConfig({ ...config, autoCopyResult: e.target.checked })
                }
                className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
              />
              {t("pref_auto_copy")}
            </label>
            <label className="flex items-center gap-2 cursor-pointer">
              <input
                type="checkbox"
                checked={config.hidePopupOnBlur}
                onChange={(e) =>
                  persistConfig({ ...config, hidePopupOnBlur: e.target.checked })
                }
                className="h-4 w-4 rounded border-slate-300 text-indigo-600 focus:ring-indigo-500"
              />
              {t("pref_hide_blur")}
            </label>
          </div>
        </section>

        {/* 截图 OCR 配置 */}
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
          <div className="mb-1 flex items-center justify-between">
            <h2 className="text-sm font-semibold text-slate-900 dark:text-neutral-100">
              {t("ocr_title")}
            </h2>
          </div>
          <p className="mb-3 text-xs text-slate-400 dark:text-neutral-500">
            {t("ocr_desc")}
          </p>

          <div className="mb-4 grid grid-cols-1 gap-2 sm:grid-cols-2">
            <button
              type="button"
              onClick={() => persistConfig({ ...config, ocrEngine: "offline" })}
              className={`rounded-xl border px-3 py-2 text-left text-xs transition ${
                config.ocrEngine === "offline"
                  ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                  : "border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-white/20"
              }`}
            >
              <div className="font-medium">{t("ocr_offline_title")}</div>
              <div className="mt-0.5 text-[11px] opacity-75">
                {t("ocr_offline_desc")}
              </div>
            </button>
            <button
              type="button"
              onClick={() => persistConfig({ ...config, ocrEngine: "vision" })}
              className={`rounded-xl border px-3 py-2 text-left text-xs transition ${
                config.ocrEngine === "vision"
                  ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                  : "border-slate-200 bg-white text-slate-600 hover:border-slate-300 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-white/20"
              }`}
            >
              <div className="font-medium">{t("ocr_vision_title")}</div>
              <div className="mt-0.5 text-[11px] opacity-75">
                {t("ocr_vision_desc")}
              </div>
            </button>
          </div>

          {config.ocrEngine === "vision" ? (
            <>
              <div className="mb-4 flex flex-wrap gap-2">
                {OCR_PRESETS.map((preset) => {
                  const active =
                    (config.ocrBaseUrl || "").trim().replace(/\/+$/, "") ===
                    preset.baseUrl.replace(/\/+$/, "");
                  return (
                  <button
                    key={preset.name}
                    onClick={() =>
                      persistConfig({
                        ...config,
                        ocrBaseUrl: preset.baseUrl,
                        ocrModel: preset.model,
                      })
                    }
                    className={`rounded-lg border px-2.5 py-1 text-[11px] font-medium transition ${
                      active
                        ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                        : "border-slate-200 bg-slate-50 text-slate-600 hover:border-indigo-300 hover:bg-indigo-50 hover:text-indigo-600 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-indigo-400/50 dark:hover:bg-indigo-500/15 dark:hover:text-indigo-300"
                    }`}
                  >
                    {preset.name}
                  </button>
                  );
                })}
              </div>

              <div className="space-y-3">
                <label className="block">
                  <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                    Base URL
                  </span>
                  <input
                    value={config.ocrBaseUrl}
                    onChange={(e) =>
                      persistConfigDebounced({ ...config, ocrBaseUrl: e.target.value })
                    }
                    placeholder="https://api.openai.com/v1"
                    className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 select-text dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100 dark:placeholder:text-neutral-500"
                  />
                </label>
                <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                  <label className="block">
                    <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                      API Key
                    </span>
                    <input
                      type="password"
                      value={config.ocrApiKey}
                      onChange={(e) =>
                        persistConfigDebounced({ ...config, ocrApiKey: e.target.value })
                      }
                      placeholder="sk-..."
                      className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 select-text dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100 dark:placeholder:text-neutral-500"
                    />
                  </label>
                  <label className="block">
                    <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                      {t("ocr_model_name")}
                    </span>
                    <input
                      value={config.ocrModel}
                      onChange={(e) =>
                        persistConfigDebounced({ ...config, ocrModel: e.target.value })
                      }
                      placeholder="gpt-4o-mini"
                      className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 select-text dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100 dark:placeholder:text-neutral-500"
                    />
                  </label>
                </div>
              </div>
            </>
          ) : (
            <div className="space-y-3">
              <div className="flex flex-wrap items-end gap-2">
                <label className="block flex-1 min-w-[200px]">
                  <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                    {t("ocr_installed_lang", { count: ocrLanguages.length })}
                  </span>
                  <select
                    value={config.ocrLang}
                    onChange={(e) =>
                      persistConfig({ ...config, ocrLang: e.target.value })
                    }
                    className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100"
                  >
                    <option value="auto" className="bg-white dark:bg-[#18181b]">
                      {t("ocr_lang_auto")}
                    </option>
                    {ocrLanguages.map((l) => (
                      <option
                        key={l.tag}
                        value={l.tag}
                        className="bg-white dark:bg-[#18181b]"
                      >
                        {l.displayName} ({l.tag})
                      </option>
                    ))}
                  </select>
                </label>

                <button
                  type="button"
                  onClick={onRefreshOcrLanguages}
                  className="rounded-xl border border-slate-200 bg-white px-3 py-2 text-xs font-medium text-slate-600 transition hover:border-indigo-300 hover:text-indigo-600 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300"
                >
                  {t("ocr_refresh")}
                </button>
                <button
                  type="button"
                  onClick={() =>
                    invoke("open_windows_lang_settings_cmd").catch(() => {})
                  }
                  className="rounded-xl border border-indigo-200 bg-indigo-50 px-3 py-2 text-xs font-medium text-indigo-700 transition hover:bg-indigo-100 dark:border-indigo-400/40 dark:bg-indigo-500/20 dark:text-indigo-300"
                >
                  {t("ocr_install_more")}
                </button>
              </div>

              <p className="rounded-xl border border-emerald-200/70 bg-emerald-50/70 px-3 py-2 text-xs leading-relaxed text-emerald-700 dark:border-emerald-500/30 dark:bg-emerald-500/10 dark:text-emerald-300">
                {t("ocr_offline_note")}
              </p>
            </div>
          )}
        </section>

        {/* 智能回复建议接口（独立配置，始终可见） */}
        <section className="rounded-2xl border border-slate-200/80 bg-white p-5 shadow-sm dark:border-white/10 dark:bg-[#18181b]">
          <div className="mb-1 flex items-center justify-between">
            <h2 className="text-sm font-semibold text-slate-900 dark:text-neutral-100">
              智能回复建议接口（可选）
            </h2>
          </div>
          <p className="mb-3 text-xs text-slate-400 dark:text-neutral-500">
            用于悬浮胶囊「回复建议」定制生成。留空时默认使用免费翻译 + 场景模板；支持智谱免费版、硅基流动、本地 Ollama 等 OpenAI 兼容接口。
          </p>
          <div className="mb-3 flex flex-wrap gap-2">
            {REPLY_AI_PRESETS.map((preset) => {
              const active =
                (config.replyBaseUrl || "").trim().replace(/\/+$/, "") ===
                preset.baseUrl.replace(/\/+$/, "");
              return (
              <button
                key={preset.name}
                type="button"
                onClick={() =>
                  persistConfig({
                    ...config,
                    replyBaseUrl: preset.baseUrl,
                    replyModel: preset.model,
                  })
                }
                className={`rounded-lg border px-2.5 py-1 text-[11px] font-medium transition ${
                  active
                    ? "border-indigo-400 bg-indigo-50 text-indigo-700 dark:border-indigo-400/60 dark:bg-indigo-500/20 dark:text-indigo-300"
                    : "border-slate-200 bg-slate-50 text-slate-600 hover:border-indigo-300 hover:bg-indigo-50 hover:text-indigo-600 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:border-indigo-400/50 dark:hover:bg-indigo-500/15 dark:hover:text-indigo-300"
                }`}
              >
                {preset.name}
              </button>
              );
            })}
          </div>
          <div className="space-y-3">
            <label className="block">
              <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                Base URL
              </span>
              <input
                value={config.replyBaseUrl ?? ""}
                onChange={(e) =>
                  persistConfigDebounced({ ...config, replyBaseUrl: e.target.value })
                }
                placeholder="https://open.bigmodel.cn/api/paas/v4（留空则复用视觉 OCR 配置）"
                className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 select-text dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100 dark:placeholder:text-neutral-500"
              />
            </label>
            <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
              <label className="block">
                <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                  API Key（Ollama 本地可留空）
                </span>
                <input
                  type="password"
                  value={config.replyApiKey ?? ""}
                  onChange={(e) =>
                    persistConfigDebounced({ ...config, replyApiKey: e.target.value })
                  }
                  placeholder="留空则使用场景模板或复用 OCR Key"
                  className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 select-text dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100 dark:placeholder:text-neutral-500"
                />
              </label>
              <label className="block">
                <span className="mb-1.5 block text-xs font-medium text-slate-600 dark:text-neutral-400">
                  模型名
                </span>
                <input
                  value={config.replyModel ?? ""}
                  onChange={(e) =>
                    persistConfigDebounced({ ...config, replyModel: e.target.value })
                  }
                  placeholder="glm-4-flash"
                  className="w-full rounded-xl border border-slate-200 bg-white px-3 py-2 text-sm text-slate-800 outline-none focus:border-indigo-400 select-text dark:border-white/10 dark:bg-[#111113] dark:text-neutral-100 dark:placeholder:text-neutral-500"
                />
              </label>
            </div>
          </div>
        </section>

        {/* 自动保存状态提示（顶部/底部均可随时看到右下角浮窗提醒） */}
        <div className="flex items-center justify-between pb-4 text-xs">
          <span className="text-slate-400 dark:text-neutral-500">
            所有更改会自动保存并立即生效
          </span>
          <span className="hidden" aria-hidden="true">{Boolean(onSaveConfig)}</span>
        </div>
      </div>

      {(configError || autoSaveError || autoSaveState === "saving" || autoSaveState === "saved" || savedNotice) && (
        <div
          className={`fixed bottom-5 right-5 z-50 flex max-w-sm items-center gap-2 rounded-xl border px-3.5 py-2 text-xs font-medium shadow-lg backdrop-blur-md transition ${
            (configError || autoSaveError)
              ? "border-rose-200 bg-rose-50/95 text-rose-700 dark:border-rose-500/40 dark:bg-rose-950/90 dark:text-rose-200"
              : autoSaveState === "saving"
              ? "border-slate-200 bg-white/95 text-slate-600 dark:border-white/15 dark:bg-[#18181b]/95 dark:text-neutral-300"
              : "border-emerald-200 bg-emerald-50/95 text-emerald-700 dark:border-emerald-500/40 dark:bg-emerald-950/90 dark:text-emerald-200"
          }`}
        >
          {(configError || autoSaveError) ? (
            <span>{autoSaveError || configError}</span>
          ) : autoSaveState === "saving" ? (
            <>
              <Loader2 className="h-3.5 w-3.5 shrink-0 animate-spin text-indigo-500" />
              <span>正在自动保存…</span>
            </>
          ) : (
            <>
              <Check className="h-3.5 w-3.5 shrink-0 text-emerald-500" />
              <span>{savedNotice || "更改已自动保存并生效"}</span>
            </>
          )}
        </div>
      )}
    </div>
  );
}
