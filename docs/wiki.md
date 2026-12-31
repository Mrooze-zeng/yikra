# 轻译（Light Translator）Wiki

> 一款轻量、免费、开源、无需订阅的跨平台桌面 **划词翻译 · 截图 OCR 标注 · 原生录屏 · 剪贴板历史 · AI 回复建议** 工具（支持 **Windows / macOS**），基于 **Tauri v2 + React 18 + TypeScript + Tailwind CSS** 构建。

- **当前版本**：`v0.2.84`
- **代码仓库**：<https://github.com/Mrooze-zeng/yikra>
- **产品官网**：<https://mrooze-zeng.github.io/yikra/>
- **更新日志**：<https://mrooze-zeng.github.io/yikra/changelog.html>
- **隐私政策**：<https://mrooze-zeng.github.io/yikra/privacy.html>
- **下载最新版**：<https://github.com/Mrooze-zeng/yikra/releases/latest>
- **问题反馈**：<https://github.com/Mrooze-zeng/yikra/issues>

---

## 目录

1. [软件简介与核心特性](#1-软件简介与核心特性)
2. [全局快捷键一览](#2-全局快捷键一览)
3. [安装与系统权限](#3-安装与系统权限)
4. [功能使用指南](#4-功能使用指南)
5. [可选 AI / 视觉 OCR / 智能回复配置](#5-可选-ai--视觉-ocr--智能回复配置)
6. [系统架构与多窗口设计](#6-系统架构与多窗口设计)
7. [目录结构说明](#7-目录结构说明)
8. [安全与隐私设计](#8-安全与隐私设计)
9. [本地开发、构建与发布流程](#9-本地开发构建与发布流程)
10. [常见问题（FAQ）](#10-常见问题faq)

---

## 1. 软件简介与核心特性

轻译致力于以极低资源占用（Windows 安装包约 6 MB、macOS Universal 通用包约 21 MB）整合高频桌面效率工具：

- **划词悬浮栏 & 不抢焦点**
  - 划词或双击选词后自动弹出 `152×42` 无边框悬浮胶囊：**翻译 / 复制 / 粘贴 / 回复建议**。
  - 启用 `focusable: false`（Windows `WS_EX_NOACTIVATE`），输入框内划词仍可继续打字、退格或粘贴。
  - 支持单实例锁（`tauri-plugin-single-instance`），防止双开重复弹窗。
- **AI 智能回复建议**
  - 复制同事或客户消息后点击胶囊栏第 4 个按钮「回复建议」，自动生成中文摘要、3 条**保持原文语言**的不同语气回复建议及表达用法说明。
  - 内置智谱 AI 免费版（`glm-4-flash`）、硅基流动、本地 Ollama（免 Key）、Google Gemini、OpenAI 预设；未配置时自动回退免费翻译 + 场景模板。
- **高清截图、标注、马赛克与原生录屏**
  - 多显示器光标实时跟随，未框选前跨屏移动自动预解码避免闪烁。
  - 内置矩形、椭圆、箭头、画笔、真实像素块马赛克、文字批注与 20 步撤销（`Ctrl+Z`）。
  - **原生零依赖录屏**：Windows 采用 Win32 GDI `BitBlt` + MediaFoundation（`IMFSinkWriter`）H.264 `.mp4` 编码；macOS 调用系统原生 `screencapture` 输出 `.mov`。支持选区框选、全屏录制、置顶录制控制条、取消丢弃及原生完成通知（点击通知直达剪贴板页）。
- **离线 OCR + 视觉大模型双方案**
  - Windows 默认调用 `Windows.Media.Ocr`（内置 2×/3× Lanczos3 放大与 CJK 多余空格清理）。
  - macOS 默认调用 Apple Vision（`VNRecognizeTextRequest`）。
  - 可按需切换至 OpenAI 兼容视觉大模型 OCR。
- **免 Key 多引擎翻译兜底**
  - 默认链路：**Google（双通道 `gtx` / `clients5`）→ Microsoft Edge（国内直连）→ MyMemory（自动 450 字符分片与错误字符串过滤）**。
  - 亦支持切换至 OpenAI 兼容大模型翻译。
- **剪贴板历史（文本 + 图片 + 视频）**
  - 零写入序列号监听（Windows `GetClipboardSequenceNumber()` / macOS `NSPasteboard.changeCount`）。
  - 自动记录最近 100 条文本、图片与视频文件（支持 HTML5 视频预览模态框与「系统打开」）。
  - 有效时长默认 **7 天**（可选 `永久 / 10 分钟 / 1 小时 / 1 天 / 7 天 / 30 天`），内置 40 张 LRU 图片缓存。
- **界面与体验细节**
  - 支持 **6 种界面语言**（简体中文 / English / 日本語 / 한국어 / Español / Français）与跟随系统。
  - 支持 **浅色 / 深色 / 跟随系统** 多窗口（含 Windows 原生标题栏）实时同步。
  - 侧边栏支持中间 **pill 按钮单击展开/收起**（`68px` ↔ `208px`）及分隔条拖拽微调宽度，`cubic-bezier` 平滑缓动且图标固定锚点不跳动。
  - 所有偏好设置 **修改即自动保存**，右下角 Toast 实时提示。
  - **隐藏彩蛋**：2.2 秒内连点左上角 Logo **5 次**，触发全屏飘雪与多语言问候雪片，并在窗口底部、顶部、侧边栏顶部及 Logo 顶帽覆盖一层薄雪，随后平滑融化。

---

## 2. 全局快捷键一览

所有全局快捷键均可在「偏好设置」中**直接按键录制**，支持单项或全部一键恢复默认：

| 功能 | 默认快捷键 | 说明 |
| :--- | :--- | :--- |
| 划词翻译 / 弹出动作条 | `Alt + D` | 手动触发划词翻译或悬浮胶囊 |
| 截图框选 / 标注 / 打码 / OCR | `Alt + S` | 进入跨屏截图遮罩，内含红色「录屏」入口 |
| 屏幕录制 | `Alt + R` | 开始/停止选区或全屏录屏 |
| 快捷剪贴板浮窗 | `Alt + V` | 类似 `Win + V`，支持搜索、`↑↓`、`Enter` 回贴、`Esc` 关闭 |
| 打开 / 隐藏主界面 | `Alt + M` | 可见且未最小化时隐藏到托盘，否则恢复并聚焦 |
| 快速重新翻译 | `Ctrl + Enter` | 主窗口或翻译弹窗内使用 |
| 取消截图 / 关闭浮窗 | `Esc` | 退出当前遮罩或悬浮窗口 |

> macOS 上 `Alt` 对应 `Option`（`⌥`）。

---

## 3. 安装与系统权限

### 下载渠道

- **Windows**：GitHub Releases 提供 `x64` `.exe` / `.msi` 安装包（约 6 MB），支持后台静默热更新（`installMode: "quiet"`）。
- **macOS（双轨发布）**：
  - **GitHub Releases**：Universal `.dmg` 通用包（支持 Apple Silicon `arm64` 与 Intel `x64`，macOS 11+），已完成 Developer ID 签名与 Apple 公证。
  - **Mac App Store / TestFlight**：通过 Xcode Cloud 构建的沙盒版（`src-tauri/entitlements.mas.plist`）。

### macOS 首次授权

在「系统设置 → 隐私与安全性」中按需授予：

1. **辅助功能（Accessibility）**：用于划词触发复制与剪贴板回贴。
2. **屏幕录制（Screen Recording）**：用于截图翻译（`Alt+S`）与屏幕录制（`Alt+R`）。

「偏好设置」中提供了直达对应系统设置面板的快捷按钮。

---

## 4. 功能使用指南

### 4.1 文本翻译与历史记录
- 在主界面输入或粘贴文本，按 `Ctrl + Enter` 或点击「立即翻译」。
- 支持自由切换源语言（默认自动检测）、目标语言及翻译引擎。
- 自动保留最近 100 条翻译历史，支持搜索、复制、单条删除与清空。

### 4.2 截图、标注与屏幕录制
1. 按 **`Alt + S`** 进入截图遮罩（多屏环境下移动鼠标可实时切换当前显示器）。
2. 拖拽框选区域后，可进行矩形、椭圆、箭头、画笔、马赛克、文字批注或拖动移动选区。
3. 工具栏点击「OCR 翻译」进行离线/大模型识别，或直接复制/保存 PNG 至 `图片/LightTranslator/`。
4. 按 **`Alt + R`**（或在截图工具栏点击红色「录屏」按钮）进入录屏模式：
   - 录屏期间选区保持红色细边框显示（`recording_frame`，鼠标穿透不遮挡操作）。
   - 顶部/底部悬浮 `recording_bar` 实时显示计时、停止保存、取消丢弃（`X` 按钮删除临时文件且不写入历史）。
   - 保存路径为 `视频/LightTranslator/`，完成后发送系统原生通知（点击通知直达应用「剪贴板」页）。

### 4.3 剪贴板历史与快捷浮窗
- 主界面「剪贴板」页支持按全部/文本/图片/视频筛选、搜索、视频弹窗预览（`<video>`）、系统默认播放器打开、发送至翻译页及一键回贴。
- 按 **`Alt + V`** 随时呼出紧凑剪贴板浮窗，键盘 `↑↓` 选择、`Enter` 回贴、`Esc` 或失焦自动隐藏。

### 4.4 在线更新
- 应用内置不定时后台检测（随机 4~8 小时），发现新版本时弹窗展示来自 `docs/changelog.html` 的真实更新内容（`CURATED_NOTES`）。
- 启用基于 `tauri-plugin-updater` 的 **minisign 公钥签名校验**，并配置国内镜像回退（`github.com` → `gh-proxy.com` → `git.yylx.win`）。

---

## 5. 可选 AI / 视觉 OCR / 智能回复配置

所有 API Key 均仅保存于用户本地 `config.json`，不上传至任何第三方服务器。

### 5.1 视觉大模型 OCR（可选）

入口：`偏好设置 → 截图 OCR 识别方案 → 视觉大模型 OCR（API）`

| 预设 | Base URL | 推荐模型 |
| :--- | :--- | :--- |
| OpenAI | `https://api.openai.com/v1` | `gpt-4o-mini` |
| 通义千问 Qwen-VL | `https://dashscope.aliyuncs.com/compatible-mode/v1` | `qwen-vl-plus` |
| 硅基流动 | `https://api.siliconflow.cn/v1` | `Qwen/Qwen2.5-VL-7B-Instruct` |
| Ollama 本地 | `http://localhost:11434/v1` | `llava` |

### 5.2 智能回复建议接口（可选）

入口：`偏好设置 → 智能回复建议接口（可选）`

| 预设 | Base URL | 推荐模型 | 备注 |
| :--- | :--- | :--- | :--- |
| 智谱 AI（免费） | `https://open.bigmodel.cn/api/paas/v4` | `glm-4-flash` | 免费额度友好 |
| 硅基流动（免费） | `https://api.siliconflow.cn/v1` | 免费对话模型 | 国内直连 |
| Ollama 本地 | `http://localhost:11434/v1` | 本地对话模型 | 免 API Key |
| Google Gemini | 官方 OpenAI 兼容端点 | Gemini Flash | 需自备 Key |
| OpenAI | `https://api.openai.com/v1` | `gpt-4o-mini` | 需自备 Key |

> 留空时默认复用视觉 OCR 接口配置；若均未配置 Key，自动回退为「免费翻译 + 场景模板」。

---

## 6. 系统架构与多窗口设计

```mermaid
flowchart TB
  subgraph Frontend["React 18 + TypeScript + Tailwind CSS"]
    Main["main 主窗口"]
    Toolbar["toolbar 划词胶囊 (152×42)"]
    Popup["popup 翻译/回复弹窗"]
    ClipPopup["clipboard_popup 快捷剪贴板"]
    Shot["screenshot 截图/录屏遮罩"]
    RecBar["recording_bar 录屏控制条"]
    RecFrame["recording_frame 穿透选区边框"]
  end

  subgraph Core["Rust / Tauri v2 后端"]
    Lib["lib.rs 窗口/快捷键/托盘/主题/IPC"]
    Cfg["config.rs 配置持久化 (Unix 0600)"]
    Trans["translator.rs 多引擎翻译 & AI 回复"]
    OCR["offline_ocr.rs 原生离线 OCR"]
    Rec["screen_recorder.rs GDI+MF / screencapture"]
    Clip["clipboard_history.rs 零写入监听 & LRU"]
  end

  Frontend <-->|"Tauri IPC / Event"| Core
```

### 预声明窗口清单（`src-tauri/tauri.conf.json`）

| Label | 默认尺寸 | 特点 |
| :--- | :--- | :--- |
| `main` | `940×660`（最小 `760×540`） | 关闭时最小化至系统托盘 |
| `toolbar` | `152×42` | `focusable: false`、透明无边框、置顶 |
| `popup` | `440×420` | 翻译与回复建议共用，可拖拽缩放 |
| `clipboard_popup` | `360×440` | 失焦自动隐藏，支持键盘导航 |
| `screenshot` | 动态匹配光标所在显示器 | 全屏透明遮罩，支持截图与录屏选区模式 |
| `recording_bar` | `248×52` | 置顶不抢焦点控制条（计时 / 停止 / 取消） |
| `recording_frame` | 动态贴合选区外框 `2px` | `focusable: false` + 鼠标事件穿透 |

---

## 7. 目录结构说明

```text
my-translator/
├── src/                        # React 前端源码
│   ├── components/
│   │   ├── MainWindow.tsx      # 主窗口、侧边栏缩放/折叠、Logo 彩蛋、全局 Toast
│   │   ├── SettingsTab.tsx     # 偏好设置（自动保存、快捷键录制、AI 预设）
│   │   ├── ClipboardTab.tsx    # 剪贴板历史、视频预览模态框
│   │   ├── SelectionToolbar.tsx# 划词悬浮胶囊
│   │   ├── TranslatorPopup.tsx # 翻译 & AI 回复建议弹窗
│   │   ├── ScreenshotOverlay.tsx # 截图/标注/马赛克/录屏选区遮罩
│   │   ├── RecordingBar.tsx    # 录屏悬浮控制条
│   │   ├── RecordingFrame.tsx  # 录屏红框穿透边框
│   │   └── UpdateModal.tsx     # 更新弹窗（展示真实 CURATED_NOTES）
│   ├── constants/config.ts     # 默认配置项
│   ├── i18n/index.tsx          # 6 语言国际化词典
│   ├── types/index.ts          # TypeScript 类型定义
│   └── index.css               # Tailwind 与动画关键帧（含飘雪彩蛋）
├── src-tauri/                  # Rust / Tauri v2 后端
│   ├── src/
│   │   ├── lib.rs              # 启动入口、托盘、快捷键、窗口调度、IPC 命令
│   │   ├── config.rs           # AppConfig 读写（Unix 自动 chmod 0600）
│   │   ├── translator.rs       # Google/Edge/MyMemory/OpenAI 翻译与回复建议
│   │   ├── offline_ocr.rs      # Windows.Media.Ocr / Apple Vision
│   │   ├── screen_recorder.rs  # 原生录屏与完成通知
│   │   └── clipboard_history.rs# 剪贴板序列号监听、历史存储、LRU 图片缓存
│   ├── capabilities/default.json # Tauri v2 窗口权限配置
│   ├── entitlements.mas.plist  # Mac App Store 沙盒权限
│   └── tauri.conf.json         # 应用配置、CSP、assetProtocol、Updater 公钥
├── docs/                       # GitHub Pages 官网与文档
│   ├── index.html              # 产品官网（含 en/ja/ko/es/fr 多语言）
│   ├── changelog.html          # 版本更新日志 & CURATED_NOTES 数据源
│   ├── privacy.html            # 隐私政策
│   ├── wiki.md                 # 本文档
│   └── screenshots/            # SVG/PNG 界面预览图
└── .github/workflows/          # CI/CD 工作流
    ├── release.yml             # Windows + macOS 打包发布与 latest.json 生成
    └── pages.yml               # GitHub Pages 自动部署
```

---

## 8. 安全与隐私设计

- **前端安全**：无 `dangerouslySetInnerHTML` / `eval` / `new Function`；严格 CSP（`script-src 'self'`）；`npm audit --omit=dev` 保持 **0 漏洞**。
- **接口与凭据保护**：
  - `validate_api_base_url` 拒绝空白/控制字符，精确匹配回环主机（`localhost` / `127.0.0.1` / `::1`），非本地接口强制 `https://` 防止 API Key 明文传输。
  - Unix/macOS 写入 `config.json` 后自动收紧文件权限为 `0600`。
- **外部进程与文件安全**：
  - 录屏完成通知在 Windows 端通过环境变量 / `MessageData` 传参（`Test-Path -LiteralPath`），macOS 端通过 `on run argv` 传参，消除脚本拼接注入。
  - `open_external_url_cmd` 仅允许 `http://` / `https://` 且绕过 `cmd.exe`；`open_local_file_cmd` 限定视频扩展名白名单与 `is_file()` 校验。
  - `assetProtocol.scope` 仅开放用户视频、桌面、下载、文档、图片与临时目录。
- **更新校验**：所有在线更新包均经过 ed25519（minisign）签名验证。

---

## 9. 本地开发、构建与发布流程

### 环境要求
- Node.js 18+
- Rust 工具链（`rustup`）
- Windows：Visual Studio「使用 C++ 的桌面开发」（MSVC）
- macOS：Xcode Command Line Tools

### 常用命令

```bash
# 安装依赖
npm install

# 前端类型检查与构建
npx tsc && npx vite build

# 桌面端开发调试
npm run tauri dev

# 构建发布安装包
npm run tauri build
```

> **WSL2 开发提示**：在 WSL 共享路径下运行 Windows Cargo 时，请设置 `CARGO_INCREMENTAL=0`，并将 `CARGO_TARGET_DIR` 指向本地 NTFS 目录（如 `C:\Temp\my-translator-target`）以获得最佳编译速度。

### 自动发布（CI/CD）
1. 同步更新 `package.json`、`src-tauri/tauri.conf.json` 版本号。
2. 在 `docs/changelog.html` 的卡片列表与 `CURATED_NOTES` 中补充本次更新说明。
3. 推送 Git Tag（如 `git tag v0.2.84 && git push origin main v0.2.84`）。
4. GitHub Actions（原生 Node.js 24 actions）自动并发执行 `build-windows` 与 `build-macos`，解析 `CURATED_NOTES` 生成 `latest.json` 与 GitHub Release，并同步部署 GitHub Pages。

---

## 10. 常见问题（FAQ）

1. **为什么按了 `Alt + R` / `Alt + S` 没反应？**
   - 检查是否与其他应用快捷键冲突；可在「偏好设置 → 全局快捷键」重新录制其他组合键。
   - macOS 请确认已在「系统设置 → 隐私与安全性」授予「屏幕录制」与「辅助功能」权限。
2. **为什么划词后没有弹出悬浮胶囊？**
   - 确认「偏好设置」中已开启自动划词工具栏；也可直接按 `Alt + D` 手动触发。
3. **翻译长文本会失败吗？**
   - Google 通道失败时会自动回退 Edge（国内直连）；MyMemory 已内置 `≤450` 字符自动分片与错误字符串过滤。
4. **回复建议一直显示「模板」？**
   - 请在「偏好设置 → 智能回复建议接口（可选）」填写有效 API Key（推荐智谱免费 `glm-4-flash`），或检查 Base URL 是否为 `https://`（本地 Ollama 使用 `http://localhost:11434/v1`）。
5. **如何触发隐藏彩蛋？**
   - 在主界面 2.2 秒内连续点击左上角 **Logo 5 次**，即可召唤全屏飘雪与薄雪覆盖效果。
