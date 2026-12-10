# 会话提示词：M6a（UI 组件库 + tokens + 主题）｜M6 的第 1/3 步

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M6a（UI 组件库 + tokens + 主题）｜M6 的第 1/3 步**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§8.1、§8.2 的框架段**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S5a-M6a.md`）。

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

## 二、任务书 · M6a —— 组件库 + tokens + 主题

1. 先落 `styles/tokens.css`（§8.1 原样）与 `styles/base.css`（reset、`font-variant-numeric: tabular-nums`、`150–200ms` 只动画 opacity/transform）。
2. `components/ui/`：`Button` `IconButton` `Input` `Dialog` `Drawer` `Progress` `Toast` `SegmentedControl` `Chip` `Switch` `Badge` `ScrollArea` `EmptyState` `Tooltip` `ContextMenu`。基于 `reka-ui` 封装，图标用 `lucide-vue-next`，**所有颜色/圆角/阴影只引用 CSS 变量**。
3. 主题：`data-theme="light|dark"` 切换 + `system` 跟随（`prefers-color-scheme`），存 settings store。
4. **门禁脚本 `scripts/check-colors.ps1`**：扫描 `apps/desktop/src/**/*.{vue,css}`，除 `styles/tokens.css` 外出现 `#rgb/#rrggbb/rgb(/hsl(` 或 `linear-gradient` 即失败；接入 `check.ps1`。
