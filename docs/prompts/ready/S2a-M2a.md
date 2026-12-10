# 会话提示词：M2a（ZIP 读取）｜M2 的第 1/3 步，本次只做这一段

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M2a（ZIP 读取）｜M2 的第 1/3 步，本次只做这一段**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§5.4 的「ZIP」段、§5.5、§3.2 的 zip 裁剪规则**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S2a-M2a.md`）。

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

## 二、任务书 · M2a —— ZIP 读取（list + extract）

**先验证 API（写 `crates/ac-engine/examples/api_probe.rs` 并 `cargo run --example api_probe`）**
- `zip` crate 当前锁定版本？`default-features = false` 时哪些 feature 名可开：`deflate`（是否含 deflate64 解码）、`aes-crypto`、`deflate64` 是否独立 feature。
- 读接口：`ZipArchive::new(reader)`、`by_index`/`by_index_decrypt`、`file.is_encrypted()`、`file.name_raw()`、`file.enclosed_name()`、`ZipError` 的变体名。
- 把“版本 + 实际支持的 feature 名”写进 HANDOFF 与 `ac-engine/Cargo.toml` 注释。

**夹具（`scripts/make-fixtures.py`，用 Python 标准库 zipfile 生成，别提交二进制大文件）**
- `gbk-name.zip`（无 UTF-8 标志 + GBK 文件名，用 `flag_bits`/raw 名手工构造或 python 写入后改标志）
- `zipcrypto.zip`（`zipfile.ZipFile(...)` 不支持加密 → 用 7-Zip 命令生成，或在 python 里用 `pyzipper`；若两个都不可用则停下汇报）
- `aes256.zip`（7-Zip `-mem=AES256`）
- `corrupt-header.zip`、`truncated.zip`、`entry-traversal.zip`（条目名含 `../../evil.txt`）

**测试**
- 遍历所有 ZIP 夹具 `list()` 不 panic；损坏档返回 `Corrupt` 而非 panic。
- 编码回退链：UTF-8 标志 → UTF-8 → GBK → CP437；`OpenOptions.filename_encoding` 可手动覆盖。
- ZipCrypto 错密码 → `WrongPassword`（以 CRC 校验失败为准，不靠 1 字节校验头）。
- 无密码读加密包 → `PasswordRequired`。
- 穿越条目被 `safe_join` 拦下并进 warnings。

**验收**：上述测试全绿；`ac-cli list <zip>` 能用（先只实现 list）。
