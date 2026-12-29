import { Download, ExternalLink, Loader2, X } from "lucide-react";
import { invoke } from "@tauri-apps/api/core";
import { Update } from "@tauri-apps/plugin-updater";
import BrandLogo from "./BrandLogo";
import { UpdateStatus } from "../hooks/useUpdater";
import { useI18n } from "../i18n";

const CHANGELOG_URL = "https://mrooze-zeng.github.io/yikra/changelog.html";

function parseReleaseNotes(raw?: string | null): string[] {
  if (!raw) return [];
  const trimmed = raw.trim();
  if (
    !trimmed ||
    /^Light Translator v[\d.]+\s*\(Windows:/i.test(trimmed) ||
    /^Windows\s*&\s*macOS/i.test(trimmed)
  ) {
    return [];
  }
  return trimmed
    .split(/\r?\n/)
    .map((line) => line.replace(/^\s*(?:[-*+•·]|\d+[.)])\s*/, "").trim())
    .filter(Boolean);
}

interface UpdateModalProps {
  open: boolean;
  currentVersion: string;
  update: Update | null;
  status: UpdateStatus;
  progress: number;
  message: string | null;
  onDismiss: () => void;
  onInstall: () => void;
}

export default function UpdateModal({
  open,
  currentVersion,
  update,
  status,
  progress,
  message,
  onDismiss,
  onInstall,
}: UpdateModalProps) {
  const { t } = useI18n();
  if (!open || !update) return null;

  const isDownloading = status === "downloading";
  const noteItems = parseReleaseNotes(update.body);

  const handleOpenChangelog = () => {
    invoke("open_external_url_cmd", { url: CHANGELOG_URL }).catch(() => {});
  };

  return (
    <div
      className="fixed inset-0 z-50 flex items-center justify-center bg-slate-950/50 p-4 backdrop-blur-sm"
      role="dialog"
      aria-modal="true"
      aria-labelledby="update-modal-title"
    >
      <div className="relative w-full max-w-md rounded-2xl border border-slate-200/80 bg-white p-6 shadow-2xl dark:border-white/10 dark:bg-[#18181b]">
        {!isDownloading && (
          <button
            type="button"
            onClick={onDismiss}
            title={t("update_dismiss_tip")}
            className="absolute right-4 top-4 rounded-lg p-1.5 text-slate-400 transition hover:bg-slate-100 hover:text-slate-600 dark:hover:bg-white/10 dark:hover:text-neutral-200"
          >
            <X className="h-4 w-4" />
          </button>
        )}

        <div className="flex items-center gap-3.5">
          <BrandLogo className="h-12 w-12 shrink-0 rounded-xl shadow-md shadow-indigo-500/20" />
          <div>
            <h3
              id="update-modal-title"
              className="text-base font-bold text-slate-900 dark:text-neutral-100"
            >
              {t("update_found", { version: update.version })}
            </h3>
            <p className="mt-0.5 text-xs text-slate-500 dark:text-neutral-400">
              {t("update_current", { version: currentVersion })}
            </p>
          </div>
        </div>

        <div className="mt-4 rounded-xl border border-slate-200/70 bg-slate-50 p-3.5 dark:border-white/10 dark:bg-[#111113]">
          <div className="mb-2 flex items-center justify-between gap-2">
            <span className="text-[11px] font-semibold tracking-wide text-slate-500 dark:text-neutral-400">
              v{update.version} 更新内容
            </span>
            <button
              type="button"
              onClick={handleOpenChangelog}
              className="flex items-center gap-1 text-[11px] font-medium text-indigo-600 transition hover:text-indigo-500 dark:text-indigo-400 dark:hover:text-indigo-300"
            >
              完整更新日志
              <ExternalLink className="h-3 w-3" />
            </button>
          </div>
          <div className="max-h-40 overflow-y-auto text-xs leading-relaxed text-slate-700 dark:text-neutral-300">
            {noteItems.length > 0 ? (
              <ul className="list-disc space-y-1.5 pl-4">
                {noteItems.map((item, idx) => (
                  <li key={idx}>{item}</li>
                ))}
              </ul>
            ) : (
              <p className="text-slate-500 dark:text-neutral-400">
                {t("update_default_body")}
              </p>
            )}
          </div>
        </div>

        {isDownloading && (
          <div className="mt-4">
            <div className="mb-1.5 flex justify-between text-[11px] text-slate-500 dark:text-neutral-400">
              <span>{message || "正在下载更新包…"}</span>
              <span>{progress}%</span>
            </div>
            <div className="h-2 w-full overflow-hidden rounded-full bg-slate-200 dark:bg-white/10">
              <div
                className="h-full rounded-full bg-indigo-600 transition-all duration-200"
                style={{ width: `${progress}%` }}
              />
            </div>
          </div>
        )}

        {status === "error" && message && (
          <p className="mt-3 text-xs text-rose-500">{message}</p>
        )}

        <div className="mt-5 flex items-center justify-end gap-2.5">
          <button
            type="button"
            disabled={isDownloading}
            onClick={onDismiss}
            className="rounded-xl border border-slate-200 bg-white px-4 py-2 text-xs font-medium text-slate-600 transition hover:bg-slate-50 hover:text-slate-900 disabled:opacity-50 dark:border-white/10 dark:bg-[#111113] dark:text-neutral-300 dark:hover:bg-white/10"
          >
            {t("update_later")}
          </button>
          <button
            type="button"
            disabled={isDownloading}
            onClick={onInstall}
            className="flex items-center gap-1.5 rounded-xl bg-indigo-600 px-4 py-2 text-xs font-medium text-white shadow-sm transition hover:bg-indigo-700 disabled:opacity-60"
          >
            {isDownloading ? (
              <Loader2 className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <Download className="h-3.5 w-3.5" />
            )}
            {isDownloading ? t("update_downloading") : t("update_now")}
          </button>
        </div>
      </div>
    </div>
  );
}
