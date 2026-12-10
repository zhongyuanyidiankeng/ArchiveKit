# HANDOFF —— 跨会话交接

> 每个会话结束必须更新本文件；下一个会话开工前必读。只保留最新状态，历史决策**追加不删**。

## 当前状态
- 已完成里程碑：**M0（脚手架）功能与门禁已完成**，`scripts/check.ps1` **五关全绿**（本地实测，见下「验收证据」）。
- 唯一未闭环项：`pnpm tauri dev` 出空窗需在用户桌面会话人工确认（沙箱无桌面/无网络）；远端 push 未执行（沙箱无网络）。
- 下一步（S1）：**等用户确认空窗 + 绿灯后进入 M1**，本会话不得自行开工。
- 契约版本：`contract.ts` 已按 §6 落全量类型；字段细节在 M1 冻结。

## 交接待办（用户侧，两条）
```powershell
# 1) 空窗验证（桌面会话，需 WebView2）
cd D:\github\ArchiveKit\apps\desktop
pnpm tauri dev        # 期望：960x640 原生标题栏空窗，devtools 无红错

# 2) 推送（沙箱无外网，未能执行）
cd D:\github\ArchiveKit
git push -u origin main
```
- 仓库已初始化：分支 `main`，远端 `origin = https://github.com/zhongyuanyidiankeng/ArchiveKit.git`，首个提交 `chore(m0): ...`（81 文件）。
- 提交身份是**仓库级**的 `zhongyuanyidiankeng <zhongyuanyidiankeng@users.noreply.github.com>`（全局 git 身份本机为空）。若要换成自己的：
  `git config user.name "..." && git config user.email "..." && git commit --amend --reset-author --no-edit`
- `.git` 由沙箱账户（CodexSandboxOffline）创建，但 ACL 继承 `Authenticated Users: Modify`，用户账户可直接读写；用户侧 git 不会报 dubious ownership（仓库根目录 owner = Ziroom）。

## 环境基线（2026-12-10 实测）
- Rust：rustc/cargo **1.100.1**，全部在 D 盘：`RUSTUP_HOME=D:\software\rust\rustup`、`CARGO_HOME=D:\software\rust\cargo`（`C:\Users\<u>\.cargo` / `.rustup` **均不存在**，无残留）。toolchain `stable-x86_64-pc-windows-msvc` 含 rustc/cargo/rustfmt/cargo-clippy，`rust-toolchain.toml` 覆盖生效，**不会触发下载**。
- ⚠️ 这两个变量**必须持久化**（用户级），否则新终端里 rustup 会回落到 `C:\Users\<u>\.rustup` 并报 `could not create home directory: 拒绝访问 (os error 5)`；同时 `%USERPROFILE%\...` PATH 里原本没有 `D:\software\rust\cargo\bin`。
- crates 镜像：`D:\software\rust\cargo\config.toml` 已用 rsproxy sparse（`replace-with = 'rsproxy-sparse'`）。rustup 分发镜像（`RUSTUP_DIST_SERVER`/`RUSTUP_UPDATE_ROOT`）可选，仅在 `rustup update` 时需要。
- MSVC：VS Community 2022 17.14.46 / MSVC 14.44.35207，`cl.exe`+`link.exe` 位于 `C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\`；**普通终端找不到 cl.exe 是正常的**，cargo 自行定位，无需 Developer PowerShell。
- WebView2 运行时：已安装。
- Node **v26.14.0** / pnpm **12.28.0**；pnpm store `D:\software\pnpm-store`；npm registry `https://registry.npmmirror.com`（`C:\Users\<u>\.npmrc`，cache 在 D 盘）。Node 25+ 已无 corepack 内置。
- **PowerShell 5.1，ExecutionPolicy Restricted**：一律 `powershell -NoProfile -ExecutionPolicy Bypass -File ...`。
- **PS 5.1 读无 BOM 的 UTF-8 `.ps1` 会按 GBK 解码**，含中文即解析失败 → 仓库内 `.ps1` 必须 **UTF-8 with BOM**。

## 验收证据（最近一次 check.ps1，2026-12-10）
命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1`
```
[1/5] fmt ... OK (15.6s)
[2/5] clippy ... OK (19.3s)
[3/5] test ... OK (63.5s)
[4/5] typecheck ... OK (34.0s)
[5/5] build ... OK (6.1s)
ALL 5 GATES PASSED (138.9s)
```
- 测试数：engine 单元测试 2 条（11 个错误码全覆盖 + code() 稳定性）+ cli 集成测试 2 条（`--help`、未实现子命令退出码 2）。
- `cargo tree -p tauri --offline` → `tauri v2.13.0`。
- `unwrap()/expect()` 扫描：仅 `crates/ac-cli/tests/cli.rs`（测试代码，允许），生产代码 0 处。
- 前端产物：`apps/desktop/dist/`（`vite v8.4.2`，64 modules，index.js 157.58 kB / gzip 57.93 kB）。

## 已验证的第三方 API（版本 + 结论）
| crate / 包 | 版本 | 验证结论（签名 / feature / 坑） |
|:--|:--|:--|
| rustup / rustc / cargo | 1.100.1 | host `x86_64-pc-windows-msvc`；`cargo fmt --all --check`、`clippy --workspace --all-targets -- -D warnings`、`test --workspace` 三关实跑通过 |
| tauri | **2.13.0** | `tauri::Builder::default().plugin(...).run(tauri::generate_context!()) -> tauri::Result<()>`；`cargo tree -p tauri` 确认 2.x |
| tauri-plugin-dialog / -opener / -single-instance | 2.x | `tauri_plugin_dialog::init()`、`tauri_plugin_opener::init()`、`tauri_plugin_single_instance::init(|app, argv, cwd| {})` 均可编译；single-instance 必须在 builder 里**最先**注册 |
| tauri-build | 2.x | `build.rs` 调 `tauri_build::build()`；`frontendDist` 目录在编译期必须存在（check.ps1 会预生成占位 index.html） |
| thiserror | 2.0.21 | `#[derive(Debug, thiserror::Error)]` + `#[error("...")]` |
| clap | 4.6.10 | derive `Parser`/`Subcommand`；子命令 `list/extract/create/bench` 全部 `ArchiveError::Internal(String::from("not implemented"))`，`eprintln!` + `exit(2)`，不 panic |
| vue | 3.5.47 | 组合式 API + `<script setup>` |
| vite | **8.4.2** | ⚠️ 底层已换 rolldown/oxc：`build.minify` 只接受 `boolean \| "oxc" \| "terser" \| "esbuild"`，写 `"esbuild"` 会加载 `vite:esbuild-transpile` 并要求**单独安装 esbuild**（未装 → `ERR_MODULE_NOT_FOUND: esbuild`）。本项目用 `minify: 'oxc'` |
| typescript | **5.9.3**（钉死） | ⚠️ TS 7.0.2 **不可用**：删除了 `./lib/tsc` 导出，vue-tsc 3.4.1 的 `resolveTscPath` 依赖它 → `ERR_PACKAGE_PATH_NOT_EXPORTED`。vue-tsc 最新仍 3.4.1（peer `typescript >=5.0.0`），故 TS 必须留 5.x |
| vue-tsc | 3.4.1 | `vue-tsc --noEmit -p tsconfig.json` 通过（typescript 5.9.3） |
| tailwindcss / @tailwindcss/vite | 4.3.5 | CSS-first：`@import 'tailwindcss';` + vite 插件，无 `tailwind.config.js` / postcss 链 |
| pinia / vue-router / vue-i18n | 4.1.0 / 5.6.1 / 11.4.27 | router 用 `createWebHashHistory()`；i18n `createI18n({ legacy:false, locale, fallbackLocale })` |
| lucide-vue-next | **1.0.0（deprecated）** | registry 上只有 1.0.0 且被标弃用；包本体可用（`dist/esm` 226 KB、1707 个 export、含 Home 等图标），M0 未引用 |
| @tauri-apps/cli | 2.13.0 | `pnpm tauri dev` 走项目内 CLI，**不需要** `cargo install tauri-cli` |

## 与方案的偏差 / 需人工确认
1. **TypeScript 钉在 `~5.9`（5.9.3）而不是 7.x**：vue-tsc 3.4.1 与 TS7 不兼容（详见上表）。§3 只要求"TypeScript"，未锁大版本，属落地约束，非功能缩水。
2. **`vite.config.ts` 用 `minify: 'oxc'`**：Vite 8 默认压缩器已是 oxc；写 `'esbuild'` 需额外装 §3 之外的 `esbuild` 包，故不引入。
3. **`lucide-vue-next@1.0.0` 有 deprecation 提示**：registry 无其他版本可选，且 §3 只列包名；包本体功能完整，M0 未使用。若后续要换图标库属"新增依赖"，需用户确认。
4. **single-instance 无 capability 权限项**：`capabilities/default.json` 仅 `core:default` + `dialog:default` + `opener:default`；该插件在 Rust 侧注册，不暴露命令。**未加 `fs` 插件**（按铁律，文件 IO 全部走 Rust 命令）。
5. **tauri CLI 用项目内 `@tauri-apps/cli`**（devDependency），而非 `cargo install tauri-cli`。
6. **图标是脚本生成的占位图**（蓝底 AK，32/128/256 PNG + ICO），M7 打包前必须替换。
7. **`apps/desktop/src-tauri/gen/schemas/` 已 gitignore**：tauri-build 每次构建再生成，不入库。
8. §4 目录树外的最小补充：`src/i18n/index.ts`、`src/vite-env.d.ts`、`src-tauri/icons/`、根 `rust-toolchain.toml`、`scripts/check.ps1`。
9. **没有任何解压逻辑**（M0 目标），CLI 四个子命令统一返回 `Internal("not implemented")` 并退出码 2。

## 下游必须知道的坑
- `.ps1` 必须 UTF-8 **BOM**（PS 5.1 按 GBK 解码无 BOM 文件）。
- `cargo fmt --all --check` 会跑 `cargo metadata`，**离线环境别指望它过**（依赖索引不可达）。沙箱内需 `CARGO_HOME` 指向已有缓存目录复用。
- Tailwind v4 CSS-first：不要引入 `tailwind.config.js` / postcss 三件套。
- vue-router 必须 hash 模式，否则 Tauri 自定义协议下刷新 404。
- 不要给 capabilities 加 `fs` 权限。
- 根 `Cargo.toml` 的 `[profile.release.package.*]` 四个热路径包（`miniz_oxide`/`zlib-rs`/`lzma-rust2`/`sevenz-rust2`）是 §3.3 占位，`lzma-rust2`、`sevenz-rust2` 目前**尚未出现在依赖树里**，cargo 会打印 `profile package spec ... did not match any packages` 警告（非致命）。M2/M3 落地后用 `cargo tree` 校正真实包名。
- Vite 8 + rolldown：`build.minify: 'esbuild'` 是陷阱（见上表），别从 Vite 5/6 的文章里照抄。
- 沙箱（本会话）用 `.tools/`、`.tmp/`（已 gitignore）放临时文件与缓存；用户本机不受影响。

## 决策记录（ADR，追加）
- ADR-001：前端路由用 hash 模式；设计令牌集中在 `styles/tokens.css`，组件零硬编码颜色。
- ADR-002：M0 图标先用脚本生成占位（无设计资源），避免阻塞脚手架验收。
- ADR-003：TypeScript 固定 5.9.x（vue-tsc 3.4.1 与 TS7 不兼容）；升级 TS 时必须先确认 vue-tsc 支持。
- ADR-004：`build.minify` 用 oxc，拒绝为 `'esbuild'` 引入方案外依赖。
- ADR-005：`src-tauri/gen/schemas/` 不入库（构建产物）。

## 关键文件索引
- 契约：`apps/desktop/src/api/contract.ts`
- 错误码映射：`crates/ac-engine/src/error.rs`（11 变体 + `code()`，与 `ErrorCode` 一一对应）
- 门禁：`scripts/check.ps1`（`-SkipFrontend` 只跑 Rust 三关）
- Tauri 配置：`apps/desktop/src-tauri/tauri.conf.json`（960×640 / min 720×480 / 原生标题栏 / `com.archivekit.desktop`）
- 权限：`apps/desktop/src-tauri/capabilities/default.json`
- 前端构建：`apps/desktop/vite.config.ts`（port 1420 / strictPort / minify oxc）