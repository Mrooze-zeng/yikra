import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Check, Clipboard, Copy, Languages, MessageSquareReply } from "lucide-react";
import { useI18n } from "../i18n";

export default function SelectionToolbar() {
  const { t } = useI18n();
  const [copied, setCopied] = useState(false);
  const [isDark, setIsDark] = useState<boolean>(() => {
    if (typeof document !== "undefined") {
      return document.documentElement.classList.contains("dark");
    }
    return false;
  });

  useEffect(() => {
    const handleKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        invoke("hide_toolbar_cmd").catch(() => {});
      }
    };
    window.addEventListener("keydown", handleKeyDown);

    let unlistenPrepare: (() => void) | undefined;
    listen<boolean>("toolbar-prepare", (event) => {
      const dark = Boolean(event.payload);
      document.documentElement.classList.toggle("dark", dark);
      document.documentElement.style.colorScheme = dark ? "dark" : "light";
      setIsDark(dark);
      // 等待 React 提交与浏览器完成这一帧绘制后，再通知 Rust 显示窗口（单一权威源，零闪烁）
      window.requestAnimationFrame(() => {
        window.requestAnimationFrame(() => {
          invoke("reveal_toolbar_cmd").catch(() => {});
        });
      });
    }).then((fn) => {
      unlistenPrepare = fn;
    });

    let unlistenSync: (() => void) | undefined;
    listen<boolean>("toolbar-theme-sync", (event) => {
      const dark = Boolean(event.payload);
      document.documentElement.classList.toggle("dark", dark);
      document.documentElement.style.colorScheme = dark ? "dark" : "light";
      setIsDark(dark);
    }).then((fn) => {
      unlistenSync = fn;
    });

    return () => {
      window.removeEventListener("keydown", handleKeyDown);
      if (unlistenPrepare) unlistenPrepare();
      if (unlistenSync) unlistenSync();
    };
  }, []);

  const handleTranslate = () => {
    setCopied(false);
    invoke("toolbar_translate_cmd").catch(() => {});
  };

  const handleReply = () => {
    setCopied(false);
    invoke("toolbar_reply_cmd").catch(() => {});
  };

  const handleCopy = async () => {
    try {
      await invoke("toolbar_copy_cmd");
      setCopied(true);
      setTimeout(() => {
        setCopied(false);
        invoke("hide_toolbar_cmd").catch(() => {});
      }, 420);
    } catch {
      invoke("hide_toolbar_cmd").catch(() => {});
    }
  };

  const handlePaste = () => {
    invoke("toolbar_paste_cmd").catch(() => {});
  };

  return (
    <div className="flex h-full w-full items-center justify-center bg-transparent select-none">
      {/* 胶囊贴合整个透明窗口，使用纯不透明背景色避免虚拟显卡 / RDP 透明合成异常 */}
      <div
        style={{
          backgroundColor: isDark ? "#18181b" : "#ffffff",
          borderColor: isDark ? "rgba(255,255,255,0.12)" : "rgba(226,232,240,0.95)",
        }}
        className="flex h-full w-full items-center justify-center gap-1 rounded-[12px] border px-1.5 transition-none"
      >
        <button
          onClick={handleTranslate}
          title={t("toolbar_translate")}
          aria-label={t("toolbar_translate")}
          className={`flex h-8 w-8 items-center justify-center rounded-[8px] outline-none active:scale-95 ${
            isDark
              ? "text-neutral-200 hover:bg-white/10 hover:text-white"
              : "text-slate-700 hover:bg-slate-100 hover:text-slate-950"
          }`}
        >
          <Languages className="h-[16px] w-[16px]" strokeWidth={1.9} />
        </button>

        <button
          onClick={handleReply}
          title="回复建议"
          aria-label="回复建议"
          className={`flex h-8 w-8 items-center justify-center rounded-[8px] outline-none active:scale-95 ${
            isDark
              ? "text-neutral-200 hover:bg-white/10 hover:text-white"
              : "text-slate-700 hover:bg-slate-100 hover:text-slate-950"
          }`}
        >
          <MessageSquareReply className="h-[15px] w-[15px]" strokeWidth={1.9} />
        </button>

        <button
          onClick={handleCopy}
          title={copied ? t("toolbar_copied") : t("toolbar_copy")}
          aria-label={t("toolbar_copy")}
          className={`flex h-8 w-8 items-center justify-center rounded-[8px] outline-none active:scale-95 ${
            isDark
              ? "text-neutral-200 hover:bg-white/10 hover:text-white"
              : "text-slate-700 hover:bg-slate-100 hover:text-slate-950"
          }`}
        >
          {copied ? (
            <Check
              className="h-[16px] w-[16px] text-emerald-500 dark:text-emerald-400"
              strokeWidth={2.2}
            />
          ) : (
            <Copy className="h-[15px] w-[15px]" strokeWidth={1.9} />
          )}
        </button>

        <button
          onClick={handlePaste}
          title={t("toolbar_paste")}
          aria-label={t("toolbar_paste")}
          className={`flex h-8 w-8 items-center justify-center rounded-[8px] outline-none active:scale-95 ${
            isDark
              ? "text-neutral-200 hover:bg-white/10 hover:text-white"
              : "text-slate-700 hover:bg-slate-100 hover:text-slate-950"
          }`}
        >
          <Clipboard className="h-[15px] w-[15px]" strokeWidth={1.9} />
        </button>
      </div>
    </div>
  );
}
