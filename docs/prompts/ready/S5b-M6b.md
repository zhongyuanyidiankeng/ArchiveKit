# 会话提示词：M6b（四个主页面 + store + i18n）｜M6 的第 2/3 步

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M6b（四个主页面 + store + i18n）｜M6 的第 2/3 步**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§6 契约类型、§8 全文**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S5b-M6b.md`）。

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

## 二、任务书 · M6b —— 四个页面 + store + i18n

1. 路由（hash）+ `stores/{tasks,archive,settings}.ts`（Pinia）。
2. 页面按 §8.2：
   - **Home**：虚线圆角拖放区（按魔数分流：压缩包 → Archive 视图，普通文件 → 新建压缩 Drawer）+ 最近 8 条。
   - **Archive**：格式徽章 + 搜索框（150ms 防抖）+ 面包屑 + “解压全部” Popover + 虚拟滚动列表（行高 36px）+ 乱码提示条（切换编码）。
   - **Tasks**：卡片 + 6px 圆角进度条 + 速度/剩余时间 + 完成后“打开文件夹”。
   - **Settings**：extractTarget / intoFolder / overwrite / openFolderAfter / theme / language / shellMenu / autoCloseMini。
   - **MiniProgress.vue**：420×180 单卡片视图（本会话只做视图，窗口由 M7 创建）。
3. i18n：先 `zh-CN`，`en` 只留骨架；所有可见文案走 `t()`。
4. 全部数据走 `api/mock.ts`（含 10 万条目生成器、延迟、进度模拟、错误注入）。
