# 本地开发与构建

[项目首页](../README.md)

[Vue 3 + TypeScript 界面](../src/) · [Tauri 原生命令](../src-tauri/src/) · [Rust 题库识别、判题与 SQLite 存储](../src-tauri/core/)

使用 Node.js 22，先运行 `npm ci`。网页预览不含原生文件选择器和数据库，完整调试请用 `npm run desktop`。

| 任务 | 命令 |
| --- | --- |
| 预览 | `npm run dev` 或 `npm run dev:android` |
| 前端测试与构建 | `npm test`、`npm run build` |
| 核心测试 | `cargo test --manifest-path src-tauri/core/Cargo.toml --lib --locked` |
| 性能基准（按需） | `cargo test --manifest-path src-tauri/core/Cargo.toml --lib --release --locked -- --ignored --nocapture` |
| 原生调试与打包 | `npm run desktop`、`npm run win`、`npm run mac`、`npm run apk`，需对应平台工具链 |

Android 打包只接受固定签名。本地使用 `~/.bubei-angui/release.p12` 和 `release.pass`，GitHub 使用 `ANDROID_KEYSTORE_BASE64` 和 `ANDROID_KEYSTORE_PASSWORD` 两个 Secrets。缺失或证书不符时停止构建。

## 发布

在 `master` 运行 [Build](../.github/workflows/build.yml) 并选择 `all`，或推送 `v*` 标签。手动构建使用 `v版本号-build.构建号`，标签构建沿用原标签。

三端全部通过且四个附件的 SHA-256 核对一致后，自动发布到 [Releases](https://github.com/Pearsoon/bubei-angui/releases)。首页直链跟随 Latest。单平台构建和普通分支构建只生成测试包。
