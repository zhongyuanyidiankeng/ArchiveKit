# 会话提示词：M2c（TAR/GZ/TAR.GZ + ac-cli）｜M2 的第 3/3 步，本次只做这一段

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M2c（TAR/GZ/TAR.GZ + ac-cli）｜M2 的第 3/3 步，本次只做这一段**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§5.4 的「TAR / GZ / TAR.GZ」段、§5.5、§4 的 ac-cli 行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S2c-M2c.md`）。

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

## 二、任务书 · M2c —— TAR / GZ / TAR.GZ + ac-cli 打通

**测试**
- `tar`、`tar.gz` 往返哈希一致；进度走 `CountingReader`（已读压缩字节/压缩包大小）。
- **`.tar.gz` 防双解压**：`intoFolder == auto` 时解到目标目录下隐藏临时目录 → 若只有单个顶层目录则同盘 `rename` 提出来（零拷贝）→ 删临时目录。测试断言最终结构与期望一致且不出现“解压两次”的中间态。
- 坏 gz / 坏 tar（截断）→ `Corrupt`，不 panic。
- 大文件流式：1 GB tar.gz 解压时进程 RSS 增量 < 100 MB（记录数字）。

**ac-cli 打通**：`list / extract / create / bench` 全部真实现（`bench` 只需能跑通并打印吞吐）。加 `scripts/e2e-m2.ps1`：生成夹具 → create → extract → 哈希比对 → 打印 PASS/FAIL，纳入 check.ps1（可选参数）。

**里程碑 DoD**：往返哈希一致；坏包不 panic 且返回正确错误码；7-Zip 与资源管理器可正常打开产出包；`check.ps1` 全绿。
