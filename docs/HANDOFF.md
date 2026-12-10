# HANDOFF —— 跨会话交接

> 每个会话结束必须更新本文件；下一个会话开工前必读。只保留最新状态，历史决策**追加不删**。

## 当前状态
- 已完成里程碑：<无>（M0 进行中：脚手架 + 门禁已落地，**五关尚未跑绿**）
- 正在做：M0 脚手架（会话 S0）
- 下一步：装依赖（见下「交接待办」）→ 跑 `scripts/check.ps1` → `pnpm tauri dev` 出空窗 → 提交 `Cargo.lock` / `pnpm-lock.yaml`
- 契约版本：`contract.ts` 已按 §6 落全量类型，字段细节 M1 冻结

## 交接待办（必须先做，S0 未完成的部分）
本会话沙箱**无外网、且只能写仓库目录**，无法 `cargo fetch` / `pnpm install`。请在正常网络下执行：

```powershell
cd D:\github\ArchiveKit\apps\desktop
pnpm add vue pinia vue-router vue-i18n reka-ui lucide-vue-next @tanstack/vue-virtual @tauri-apps/api
pnpm add -D vite @vitejs/plugin-vue typescript vue-tsc tailwindcss @tailwindcss/vite @tauri-apps/cli

cd D:\github\ArchiveKit
cargo fetch
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1
```

## 环境基线（2026-12-10 实测）
- Rust：rustc/cargo **1.100.1**，`RUSTUP_HOME=D:\software\rust\rustup`，`CARGO_HOME=D:\software\rust\cargo`（crates.io 已配 rsproxy 稀疏镜像）
- MSVC：VS Community 2022 17.14.46 / MSVC 14.44.35207，`cl.exe` + `link.exe` 位于
  `C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\`；空 crate 编译链接实测通过（**无需装 Build Tools**）
- WebView2 运行时：已安装
- Node **v26.14.0** / npm 11.21.3 / pnpm **12.28.0**（Node 25+ 已不再内置 corepack，`corepack enable` 这条路不存在）
- **PowerShell 5.1，ExecutionPolicy 全为 Undefined（即 Restricted）**：脚本必须用
  `powershell -NoProfile -ExecutionPolicy Bypass -File ...` 调用
- **PS 5.1 读「无 BOM 的 UTF-8 .ps1」会按 GBK 解码**，含中文的脚本直接解析失败 → 仓库内所有 `.ps1` 必须存 **UTF-8 with BOM**

## 验收证据（最近一次 check.ps1）
- 时间：2026-12-10（空壳阶段，**预期红灯**：测试先行）
- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/check.ps1`
- 结果：`[1/5] fmt ... FAILED GATE: fmt (exit 1)`
  ```
  error: could not find `Cargo.toml` in `D:\github\ArchiveKit` or any parent directory
  ```
  其余四关未执行（门禁遇到失败立即 exit 1，符合设计）。
- 关键数字：待依赖装好后补齐（engine 单元测试 2 条 + cli 集成测试 2 条 = 4 条）

## 已验证的第三方 API（版本 + 结论）
| crate / 包 | 版本 | 验证结论（签名 / feature / 坑） |
|:--|:--|:--|
| rustup / rustc / cargo | 1.100.1 | host `x86_64-pc-windows-msvc`；`rustfmt 1.11.0-stable`、`clippy 0.1.100` 已装 |
| pnpm | 12.28.0 | 本机全局 npm 安装；`pnpm.cmd` 可直接调用（`pnpm.ps1` 受 ExecutionPolicy 阻挡） |
| tauri 2 / tauri-build / 三个插件 | 未安装 | **尚未验证**：等 `cargo fetch` 后核对 `cargo tree -p tauri` 为 2.x |
| vue / pinia / vue-router / vue-i18n / tailwind v4 / reka-ui | 未安装 | **尚未验证**：等 `pnpm add` 后核对 |

## 与方案的偏差 / 需人工确认
1. **single-instance 无 capability 权限项**：`capabilities/default.json` 只写
   `core:default` + `dialog:default` + `opener:default`；single-instance 在 Rust 侧注册（插件不暴露命令）。
2. **tauri CLI 用项目内 `@tauri-apps/cli`**（devDependency），而非 `cargo install tauri-cli`，`pnpm tauri dev` 等价且版本随仓库锁定。
3. **图标是脚本生成的占位图**（蓝底 AK 字样，32/128/256 PNG + ICO），M7 打包前需替换为正式图标。
4. §4 目录树外的最小补充：`src/i18n/index.ts`（createI18n 实例）、`src/vite-env.d.ts`、`src-tauri/icons/`。
5. **只做了 clap/tauri 的骨架调用，没有任何解压逻辑**（符合 M0 目标）。

## 下游必须知道的坑
- `.ps1` 必须 UTF-8 **BOM**；门禁脚本已按此保存。
- `cargo fmt --all --check` 内部会跑 `cargo metadata`，**离线也会失败**；无网环境别指望它过。
- Tailwind v4 是 CSS-first：`styles/base.css` 里 `@import 'tailwindcss';` + `@tailwindcss/vite` 插件，
  **不要**再引入 `tailwind.config.js` / postcss 三件套。
- vue-router 必须 hash 模式（`createWebHashHistory`），否则 Tauri 自定义协议下刷新 404。
- **不要**给 capabilities 加 `fs` 插件权限：所有文件 IO 走 Rust 命令。
- 根 `Cargo.toml` 的 `[profile.release.package.*]` 四个热路径包名是 §3.3 占位，M2/M3 落地后用 `cargo tree` 校正。
- 本会话沙箱用 `.tools/`（已 gitignore）放 cargo/pnpm 缓存；你本机正常跑不受影响。

## 决策记录（ADR，追加）
- ADR-001：前端路由用 hash 模式；设计令牌集中在 `styles/tokens.css`，组件零硬编码颜色。
- ADR-002：M0 图标先用脚本生成占位（无设计资源），避免阻塞脚手架验收。

## 关键文件索引
- 契约：`apps/desktop/src/api/contract.ts`
- 错误码映射：`crates/ac-engine/src/error.rs`（11 个变体 + `code()`，与 `ErrorCode` 一一对应）
- 门禁：`scripts/check.ps1`（`-SkipFrontend` 可只跑 Rust 三关）
- Tauri 配置：`apps/desktop/src-tauri/tauri.conf.json`（960×640 / min 720×480 / 原生标题栏）
- 权限：`apps/desktop/src-tauri/capabilities/default.json`