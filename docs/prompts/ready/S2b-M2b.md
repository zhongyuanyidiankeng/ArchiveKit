# 会话提示词：M2b（ZIP 写入）｜M2 的第 2/3 步，本次只做这一段

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M2b（ZIP 写入）｜M2 的第 2/3 步，本次只做这一段**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§5.4 的「ZIP」段、§5.5、§3.2 的 zip 裁剪规则**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S2b-M2b.md`）。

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

## 二、任务书 · M2b —— ZIP 写入（含智能 Stored + 加密写）

**先验证**：`zip` 当前版本写接口（`ZipWriter::start_file` / `SimpleFileOptions` / `FileOptions`）、AES 写是否支持、`compression_level` 取值范围、UTF-8 名字标志是否默认写入。

**测试（往返 + 外部互通）**
- 目录往返：建含中文名/深目录/空目录/大文件（>10 MB）的目录 → 压缩 → 解压 → **逐文件 SHA-256 与目录树一致**。
- 智能 Stored：`.jpg/.png/.mp4/.zip/.7z/.docx/.apk` 等命中清单时 `packed_size ≈ size` 且 `compression_method == Stored`。
- 档位：`fast/normal/max` → ZIP Deflate 1/6/9（断言产出体积单调递减）。
- 加密写：AES-256 包能被 7-Zip 打开；错密码 → `WrongPassword`。
- **7-Zip 与资源管理器能打开产出包**（手动验证，把结论写进 HANDOFF）。
