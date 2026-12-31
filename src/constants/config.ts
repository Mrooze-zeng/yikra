import { AppConfig } from "../types";

export const DEFAULT_CONFIG: AppConfig = {
  selectionShortcut: "Alt+D",
  screenshotShortcut: "Alt+S",
  clipboardShortcut: "Alt+V",
  recordingShortcut: "Alt+R",
  openWindowShortcut: "Alt+M",
  sourceLang: "auto",
  targetLang: "zh-CN",
  textEngine: "google",
  ocrBaseUrl: "https://api.openai.com/v1",
  ocrApiKey: "",
  ocrModel: "gpt-4o-mini",
  replyBaseUrl: "",
  replyApiKey: "",
  replyModel: "",
  autoCopyResult: false,
  hidePopupOnBlur: true,
  selectionMode: "toolbar",
  autoSelectionToolbar: true,
  theme: "system",
  autostart: false,
  autoCheckUpdate: true,
  ocrEngine: "offline",
  ocrLang: "auto",
  uiLang: "auto",
  enableClipboardHistory: true,
  clipboardTtlMinutes: 10080,
};

export const OCR_PRESETS = [
  {
    name: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
  },
  {
    name: "通义千问 Qwen-VL",
    baseUrl: "https://dashscope.aliyuncs.com/compatible-mode/v1",
    model: "qwen-vl-plus",
  },
  {
    name: "硅基流动",
    baseUrl: "https://api.siliconflow.cn/v1",
    model: "Qwen/Qwen2.5-VL-7B-Instruct",
  },
  {
    name: "Ollama 本地",
    baseUrl: "http://localhost:11434/v1",
    model: "llava",
  },
];

export const REPLY_AI_PRESETS = [
  {
    name: "智谱 AI（免费）",
    baseUrl: "https://open.bigmodel.cn/api/paas/v4",
    model: "glm-4-flash",
  },
  {
    name: "硅基流动（免费）",
    baseUrl: "https://api.siliconflow.cn/v1",
    model: "Qwen/Qwen2.5-7B-Instruct",
  },
  {
    name: "Ollama 本地",
    baseUrl: "http://localhost:11434/v1",
    model: "qwen2.5:7b",
  },
  {
    name: "Google Gemini",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta/openai",
    model: "gemini-2.5-flash",
  },
  {
    name: "OpenAI",
    baseUrl: "https://api.openai.com/v1",
    model: "gpt-4o-mini",
  },
];
