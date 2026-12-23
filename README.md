# 不背安规 · 0.3.1

面向 Windows 和 Android 的本地刷题应用。Vue 3 与 TypeScript 共用一套竖屏页面，Tauri 2 调用 Rust，SQLite 存储题目、答题记录及设置。不需要账号或业务服务器。

## 在本机试用

- 本机打包后可启动 `release/portable/bubei-angui.exe`。主分支构建包可按提交存放在 `release/master-<提交号>/`，解压整个 `bubei-angui-windows-x64.zip` 后启动，保留同目录的 `portable.flag`。
- Windows 安装包为 `*-setup.exe`。两个版本都需要系统已有 WebView2 运行时，安装包不包含该运行时。
- 便携版通过同目录 `portable.flag` 识别，数据在 `data/study.sqlite3`。安装版使用系统应用本地目录（Windows 为 `%LOCALAPPDATA%/app.bubei.angui/`），两份记录独立。备份时先关闭应用。
- Android 正式构建显式关闭系统备份，并为 Android 12 及以上声明云备份和设备迁移排除规则。更换设备前请保留原始题库，不要依赖系统自动迁移学习记录。厂商定制的迁移工具未逐一验证。
- 电脑内容区基准 400 × 800，按工作区上限缩小。使用「我的」里的加减按钮或 Ctrl + 滚轮缩放，Ctrl + 0 恢复默认比例。

## 本地题库

- 新装没有预置题。旧版已有的题库及答题记录会原样迁移，升级前请关闭旧版本并备份数据库，升级后勿用旧程序打开新版数据库。
- 从「题库 → 导入题库」选择本地文件或粘贴文字。仅在本机按规则识别，不调用云端服务。单文件最多 10 MB，一次最多 10,000 题。可改名、分页核对、筛选提醒与待修正记录。修改只影响本次导入，不改源文件。缺少答案等问题需修正或勾选跳过；重复选项按原答案字母保留。导入成功自动选中新题库，重名需改名。
- Excel（.xls、.xlsx）、CSV 和识别为表格的粘贴内容：有多张工作表时优先选择有题目数据、表头匹配度高的一张；只导入当前选中的工作表，不按专业筛选。自动识别后直接核对题目。无法识别表头或列有冲突时，点「手动选择列」按示例指定用途。空列自动隐藏，保留原表列号。没有表头可从第 1 行开始。
- 每行一题。选项都在一个单元格（如 A. 甲,B. 乙）时选「全部选项」，分列时分别选「选项 A」至「选项 H」。支持单选、多选、判断和可选解析。答案示例 B、AC、对，也支持与选项对应的完整文字。桌面端可保存 Excel 模板。
- 选列界面的表头与示例各取前 80 个字符；识别、核题和入库仍使用完整内容。
- 文字版 Word（.docx 正文、带表头的表格，.doc 常用二进制正文）、TXT、粘贴：建议每题另起一行并带题号。支持全角题号、常见 Word 自动编号、同行或分行选项、括号内答案、分行答案与解析、文末按题号匹配的答案表。Word 同时含表格和正文时，可在核对页切换，每次导入一部分。图片或扫描件不做 OCR，未提供的解析不会生成。未识别的特殊排版可直接复制正文调整后粘贴。
- 文末答案按题号关联，题号重复或多个来源的答案冲突会标为待修正。调整表格列失败时，可以取消调整回到原来的核对结果。
- 底部可直接查看待修正记录。缺答案、题干答案与答案列冲突、选项标号不连续等问题可逐题处理，无需重新选列。如确有列识别错误，可点「手动选择列」。取消选列会回到原来的核对结果，保留题库名称和手动改题内容。
- 示例：

    1. 哪些是偶数？

    A. 2  B. 3  C. 4

    答案：AC

    解析：2 和 4 能被 2 整除。

- 每套题库的顺序续练、随机练习、收藏、错题、已练数和每日统计独立。答错自动加入错题本，再答对后移出。今日统计按本地日期累计每次提交。点击题库旁的删除按钮并二次确认会永久删除该库及其全部记录。
- 打开「答题卡」会自动定位当前题。多种题型按单选题、多选题、判断题分组，上下滑动查看，点原题号跳转。顶部可直接切换题型，点「全部」恢复全部题型。点答对、答错、未答可组合筛选，再点已选状态取消该项。点击卡片外的空白处或按 Esc 关闭。
- 答题卡按所选题型统计本轮进度和正确率，未答题不计入正确率。答题后优先前往后面的第一道未答题，若只剩前面的漏题，点「继续未答」回到第一道漏题。回看已答题可用「上一题」或答题卡。全部答完后手动完成练习。
- 尚未实现组卷考试、备份恢复及跨端迁移。

## 视觉资源

- [矢量标志](public/mark.svg) 为应用图标源文件，平台图标位于 `src-tauri/icons`。
- [public](public/) 只保留应用实际引用的标志、表情和探头图案。设计提案和预览图不参与构建。

## 开发

日常打包可直接使用 GitHub Actions，不需要在本机安装原生编译工具链。只调试页面时，用 Node.js 22 运行 `npm ci` 和 `npm run dev`。

在标准 Tauri 开发环境中使用 Node.js、Rust 及各平台工具链，先运行 `npm ci`：

| 命令 | 用途 |
| --- | --- |
| `npm run desktop` | 运行带原生数据库的开发版 |
| `npm test` | 题库解析、答案匹配和选项列回归测试 |
| `npm run build` | 桌面前端类型检查与构建，输出 dist/desktop |
| `npm run dev:android` / `npm run build -- --mode android` | 手机页面预览 / 构建，输出 dist/android；网页预览不含原生 SQLite 和文件选择器 |
| `cargo test --manifest-path src-tauri/core/Cargo.toml --lib --locked` | 仅测试离线核心，不需要 Tauri、Node 或 WebView |
| `cargo test --manifest-path src-tauri/Cargo.toml --workspace --lib --release --locked` | 同时测试核心与 Tauri 接口 |
| `cargo test --manifest-path src-tauri/core/Cargo.toml --lib --release --locked -- --ignored --nocapture` | 运行离线核心基准测试 |
| `npm run win` | Windows MSVC 环境生成 NSIS 安装包和便携 ZIP，输出到 release。PATH 有 7z.exe 时用高压缩率 Deflate，否则用 PowerShell |
| `npm run apk` | 自动初始化、同步小折图标、打包 ARM64 测试版并验证签名，输出到 release |

Android 环境：JDK 21、Android SDK 36、Build Tools 36.0.0、NDK r28c，设置 ANDROID_HOME、NDK_HOME，再运行 `rustup target add aarch64-linux-android`。生成的安卓工程不入库，需长期保留的配置在 scripts/android.mjs 中维护。

GitHub Actions：推送到 master 分支或推送 v 开头的标签时自动构建两端。只改 Markdown 或 docs 的分支推送跳过构建；连续推送同一分支会取消过时构建。Actions → Build → Run workflow 可以选择 all、windows 或 android。产物在 Artifacts 保留 14 天。

Tauri 用 tauri.conf.json 加载公共配置，按目标合并 tauri.windows.conf.json 或 tauri.android.conf.json。Android 的最低 API 为 26。两端分别生成前端资源，避免本地交替编译时覆盖。上传前用 `node scripts/verify.mjs windows` 或 `node scripts/verify.mjs android` 检查相应前端和安装包。仅上传校验过的文件，运行摘要列出体积，超过预设值会警告。

构建参考：[Tauri 官方矩阵](https://github.com/tauri-apps/tauri-action/blob/dev/.github/workflows/test-action.yml)、[HuLa 手动选择平台](https://github.com/HuLaSpark/HuLa/blob/master/.github/workflows/debug-build.yml)、[Spacedrive 并发控制](https://github.com/spacedriveapp/spacedrive/blob/main/.github/workflows/ci.yml)。

Windows 任务同时检查题库识别和 SQLite 练习逻辑。发布构建启用完整链接时优化，以较长编译时间换取更小的程序。Actions 缓存 npm、Rust 和 Android Gradle 依赖。安卓打包遇到 HTTP 429 时最多再试两次，分别等待 30、60 秒；其他错误直接停止。

两端共用内置 SQLite，使用单个私有连接。`.cargo/config.toml` 关闭了未用的全文检索、空间索引、DBSTAT、Soundex、STAT4、列来源查询、共享缓存和动态扩展加载，保留题库迁移及判题所需的 JSON 支持。Tauri 按静态权限裁剪插件命令；新增插件或动态授权时需核对所需权限。

APK 使用测试签名。本地复用 .tools/android/debug.keystore，云端默认每次新建，签名不同不能覆盖安装。要覆盖本地测试版，将该文件的 Base64 内容存到仓库 Actions Secret `ANDROID_TEST_KEYSTORE_BASE64`。不要提交密钥或把测试签名用于商店发布。

## 体积审计

每次 Build 复用正式编译。Summary 按平台列出字节数、差值和变化率；单独的 `size-windows`、`size-android` 产物保留 90 天，JSON 包含提交号、各项字节、可识别的原生模块估算和告警。仅报告进入审计附件，安装包和便携 ZIP 不混入报告。

- 自动对比此前最近一次成功的 master 推送。历史报告缺失、过期或无法读取时，对比固定基线 `914b80b`，以摘要标注为准。无历史数据的项显示「—」。
- 快查构建日志中的 `AUDIT` 行即可看到对比提交、非零字节差值和警告。JSON 的 `base` 和 `delta` 提供相同口径。正式 APK 必须通过关闭备份和声明提取规则的检查。
- EXE、安装包、ZIP、APK 超预算，或单项增长同时超过 3% 和 8 KiB 时发出警告。APK 检查实际权限、备份与原生库提取声明；既有 INTERNET 权限会展示，未批准或新增权限会告警。清单不能证明网络行为或系统备份结果。
- Web 为 JS、CSS 和 HTML 合计，gzip 是逐文件压缩参考。APK 的 SO 是原始大小，SO 包内、DEX、ARSC、res 是归档内占用。子项与总量不能相加。链接估算按 Windows MAP 符号间距、Android LLD 符号范围归类，受内联、合并及符号可见性影响，不等于删除依赖的收益。
- 本地执行 `npm run size` 自动选取 `release`、`release/master-提交号` 或 `release/experiment-提交号` 中便携 ZIP 修改时间最新的双端包，同时校验同目录下的压缩 APK（如有）；也可 `npm run size -- release/master-914b80b`。按当前版本文件名和模板校验，固定对比 914b80b，不联网、不重编译、不写报告。前端与链接估算仅在构建时采集。

## 性能基准

Windows 构建在测试后复用 Release 测试程序，输出 BENCH 行和 Actions 摘要。基准只用 Rust 标准库计时，使用内存数据库和合成题库。每项预热一次、采样 21 次，报告中位数和 P95（微秒）。导入每次新增一万题，累计 22 套；答题与跳题合并计时。另测首页统计、一万题答题卡和随附 Excel 模板解析。结果不包含磁盘写入、界面渲染和跨进程传输，适合在相同机器上多次对照，不设置跨机器硬性耗时门槛。

## 代码入口

- `src/App.vue`、`src/Home.vue`、`src/Practice.vue`：导航、首页和练习界面。
- `src/banks.ts` 负责题库摘要缓存、切换和删除；`src/appState.ts` 管理设置、缩放和全局提示；`src/study.ts` 定义练习模式和命令类型。
- `src/Import.vue`、`src/importer.ts`、`src/recognition.ts`、`src/tables.ts`：文件选择、DOCX 的平台 XML 解析、手动映射与分页预览。翻页和修题共用 `preview_page`，题库名称复用首页摘要，重名由 SQLite 最终校验。
- `src-tauri/core`：独立 Rust 库，和外壳共用 Cargo.lock。`src/office.rs` 读取文件，`src/recognition/` 识别表格与文本，`src/review.rs` 首次建索引，改题时增量更新统计和筛选位置，`src/banks.rs` 在确认导入时单事务入库。
- `src-tauri/src/lib.rs`：本地目录和共享命令。`desktop.rs` 只在桌面端编译，提供窗口缩放和模板保存。`picker.rs` 按目标选择桌面文件对话框或 Android 的 `PickerPlugin.kt`。
- `vite.config.ts`：按构建目标裁掉桌面专用交互，选择 `src/desktop.css` 或 `src/android.css`。共用样式在 `src/style.css`。
- `src/question.ts`：导入预览、练习和答题卡共用的题型、选项与答案表示。
- `src-tauri/core/src/study.rs`：判分、练习轮次和统计。回归测试位于同目录的 study/tests.rs，基准测试位于 benchmarks.rs。
- `src-tauri/core/src/init.sql`：基础表结构；`v2.sql` 支持多题库；`v3.sql` 保存练习进度；`v4.sql` 重建题库统计并保存设置；`v5.sql` 为连续题号的顺序练习按访问保存题位。旧轮次和其他模式继续使用完整题序。数据库升级后不能直接用旧程序打开。后续改表需按 `user_version` 追加迁移。
