# 不背安规

Windows、macOS 和 Android 离线刷题应用。点练习页标题可切换答题和背题，背题不计入答题统计。

## 开始使用

- **Windows**：运行安装包，或完整解压便携 ZIP（含空的 `data/` 目录）后打开 `bubei-angui.exe`。系统需有 WebView2。
- **macOS**：打开通用 `.dmg`，将应用拖入「应用程序」。支持 Apple 芯片和 Intel。测试包仅作本机签名，未经 Apple 公证，首次打开可能被拦截。
- **Android ARM64**：手机下载 `.apk` 后点开安装。正式签名不能覆盖旧测试签名，卸载会丢失本地记录。

首次使用，在「题库」中选择「导入题库」。支持 Excel、CSV、Word、TXT 和粘贴文字。单文件最多 10 MB，每次最多 10,000 题，扫描件需先转文字。

带图题请用 DOCX，每题在题干后、选项前插入一张 PNG 或 JPEG。图片随题库离线保存。旧版 DOC 请先另存为 DOCX。

表格每行一题，建议用「题干、A、B、C、D、答案、解析」作表头。识别有误时可手动选列。纯文本示例：

```text
1. 哪些是偶数？
A. 2  B. 3  C. 4
答案：AC
```

核对后修正或跳过问题题目，再确认导入。答错的题自动进入错题本，答对后移出。

## 数据与备份

删除题库会同时删除其学习记录。Windows 升级前先关闭应用，备份 `study.sqlite3`；不要用旧版打开升级后的数据库。

- 便携版：程序通过同目录的 `data/` 识别便携模式。升级时保留该目录，只替换程序文件。
- 安装版：`%LOCALAPPDATA%\app.bubei.angui\`。
- Android：应用关闭系统备份，换机前保留原题库，学习记录不跨端同步。

## 开发

Vue 3 + TypeScript 界面在 `src/`，Tauri 命令在 `src-tauri/src/`，Rust 识别、判题和 SQLite 存储在 `src-tauri/core/`。

使用 Node.js 22，先运行 `npm ci`。网页预览不含原生文件选择器和数据库。

| 任务 | 命令 |
| --- | --- |
| 预览 | `npm run dev` 或 `npm run dev:android` |
| 前端测试与构建 | `npm test`、`npm run build` |
| 核心测试 | `cargo test --manifest-path src-tauri/core/Cargo.toml --lib --locked` |
| 性能基准（按需） | `cargo test --manifest-path src-tauri/core/Cargo.toml --lib --release --locked -- --ignored --nocapture` |
| 原生调试与打包 | `npm run desktop`、`npm run win`、`npm run mac`、`npm run apk`，需对应平台工具链 |

Android 打包只接受固定签名。本地使用 `~/.bubei-angui/release.p12` 和 `release.pass`，GitHub 使用 `ANDROID_KEYSTORE_BASE64` 和 `ANDROID_KEYSTORE_PASSWORD` 两个 Secrets。缺失或证书不符时停止构建。

普通推送只运行 [Check](.github/workflows/check.yml)。在 Actions 的 [Build](.github/workflows/build.yml) 选择分支和平台，或推送 `v*` 标签构建三端。到 Artifacts 分别下载 `.exe`、便携 `.zip`、`.dmg` 或 `.apk`，保留 14 天。
