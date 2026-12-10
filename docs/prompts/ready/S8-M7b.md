# 会话提示词：M7b（可选：Win11 IExplorerCommand）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M7b（可选：Win11 IExplorerCommand）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§9 里程碑表里 M7b 那一行、§3.1 的 Windows 集成行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S8-M7b.md`）。

### 铁律复述（违反即返工）
- **一次只做当前里程碑/子步骤**，做完立刻停下汇报，不顺手做下一个。
- **测试先行**：先写测试或验收脚本并看到它失败，再写实现。
- **禁止凭记忆写 API**：`zip`、`sevenz-rust2`、`unrar`、`tauri` v2 的调用，先写最小可编译示例验证版本/feature/签名，再落到正式代码。
- **依赖只能来自 `archivekit_v3.md` §3**；要新增就停下等我确认。
- 生产代码**禁止 `unwrap()`/`expect()`/`unsafe`**；错误统一 `ArchiveError`。
- 所有解压写盘**只能走 `safe_path::safe_join`**。
- Tauri 2 写法：`@tauri-apps/api/core` 的 `invoke`，权限在 `src-tauri/capabilities/*.json`，禁用 v1 的 `allowlist`/`tauri::api::*`。
- UI 只用 `styles/tokens.css` 变量 + `components/ui/` 组件，零硬编码颜色。
- **方案与库能力冲突 → 停下汇报，不许缩水功能**。

### 收尾固定动作
1. 跑 `powershell -NoProfile -File scripts/check.ps1`，原样保留输出。
2. 更新 `docs/HANDOFF.md`（当前状态 / 验收证据 / 已验证 API / 偏差 / 下游坑）。
3. 按下面格式汇报后**停止**：
   - 改动文件列表（新增/修改，逐个一句话用途）
   - `scripts/check.ps1` 实际输出（原文粘贴，不许改写）
   - 遗留项 + 对下一会话的提醒
   - 本会话验证过的外部 API：crate/包名 + 版本 + 真实签名或 feature 名

---

## 二、任务书 · M7b（可选）Win11 新式右键菜单 ac-shell（会话 S8）

> **先确认前提再动手**：是否有可用的**代码签名证书**。没有 → 直接停下汇报“跳过 M7b”，不要写代码。

### 内容
- 新建 `crates/ac-shell`：`IExplorerCommand` COM 实现 + 稀疏包（sparse MSIX）清单。
- **整个仓库唯一的 `unsafe` 白名单就是这个 crate**，且每个 `unsafe` 块必须有 `// SAFETY:` 注释说明不变量。
- 需要 `windows` crate（§3 允许，仅本阶段引入，`cfg(windows)` 之外不编译）。
- 降级路径：Win10 或未签名环境下，回落到 M7-2 的经典菜单，不能出现“菜单消失”。
- 交付：`docs/adr-m7b.md` 记录 COM 注册方式、签名流程、卸载清理点，以及人工审阅记录（谁审的、审了什么）。

### 验收
Win11 上“显示更多选项”之外可直接看到 ArchiveKit 菜单项；签名校验通过；卸载后 sparse 包与注册表清理干净；`cargo clippy` 对其它 crate 仍 0 unsafe。
