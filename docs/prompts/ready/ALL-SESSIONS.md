

<!-- ########################  以上是会话 S0-M0.md  ######################## -->


# 会话提示词：M0（脚手架）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M0（脚手架）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§2、§3、§4、§9 里程碑表里 M0 那一行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S0-M0.md`）。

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

## 二、任务书 · M0 脚手架（会话 S0）

> 前置：本会话之前，仓库里只有 `AGENTS.md` 和 `archivekit_v3.md`。先读 §2、§3、§4、§9-M0。

### 目标
把仓库变成“可编译、可运行、有门禁”的空壳。**不写任何解压逻辑。**

### 第 0 步：环境自检（缺什么停下汇报，不要擅自装大件）
```powershell
rustc --version; cargo --version        # 需 >= 1.88
node --version                          # 需 >= 20
pnpm --version
where.exe cl; where.exe link            # MSVC Build Tools，需在 VS Developer PowerShell 里才会有
Test-Path "$env:ProgramFiles(x86)\Microsoft\EdgeWebView\Application"
```
已知本机探测结果（2026-12-10）：rustc/cargo 1.100.1 位于 `C:\Users\Ziroom\.cargo\bin`（可能不在当前 shell PATH）；Node v26.14.0；**pnpm 未安装**；**cargo-tauri 未安装**；WebView2 运行时已安装；`cl.exe` 当前 shell 找不到（大概率只存在于 VS Developer 环境）。
→ 先处理 PATH / `corepack enable pnpm` / `cargo install tauri-cli --version "^2"`；MSVC 确缺失则**停下汇报**。

### 步骤（严格按序，1 必须先做）
1. **先写 `scripts/check.ps1`**（这就是本里程碑的“测试”）。
   - 五关，逐关打印 `[2/5] clippy ... OK (12.3s)`，任一失败立即 `exit 1` 并打印失败关名与原始输出：
     `cargo fmt --all --check` → `cargo clippy --workspace --all-targets -- -D warnings` → `cargo test --workspace` → `pnpm typecheck` → `pnpm build`。
   - 支持 `-SkipFrontend` 参数。
   - 首版因为还没有代码，先让它在空壳上跑通（全绿）。
2. 根 `Cargo.toml`：`members = ["crates/ac-engine","crates/ac-cli","apps/desktop/src-tauri"]`，`resolver = "2"`；`[profile.release]` 按 §3.3 **原样**抄（含 `opt-level="s"/lto="fat"/codegen-units=1/strip=true`，四个热路径 package 的 `opt-level=3` 先占位，M2/M3 落地后用 `cargo tree` 校正包名）。
3. `rust-toolchain.toml` 锁 channel；`.gitignore`（`target/`、`node_modules/`、`dist/`、`*.log`、`crates/ac-engine/tests/fixtures/**/*.bin` 视情况）。
4. `crates/ac-engine`：`src/lib.rs` 导出 `pub const ENGINE_VERSION`；`src/error.rs` 先落 `ArchiveError` 的 **11 个变体**（UnsupportedFormat/UnsupportedMethod/PasswordRequired/WrongPassword/Corrupt/LimitExceeded/DiskFull/PermissionDenied/Io/Cancelled/Internal）+ `pub fn code(&self) -> &'static str`（值与 `contract.ts` 的 `ErrorCode` 字符串严格一致）+ 一个断言 11 个码全覆盖的测试。
5. `crates/ac-cli`：clap derive，子命令 `list / extract / create / bench`，全部返回 `ArchiveError::Internal("not implemented")`（**不 panic**，退出码 2），附 `--help` 与“未实现子命令退出码”测试。
6. `apps/desktop`：Tauri 2 + Vue 3.5 + TS + Vite 模板。加依赖：`pinia`、`vue-router`(hash)、`vue-i18n`、`tailwindcss@4` + `@tailwindcss/vite`、`reka-ui`、`lucide-vue-next`、`@tanstack/vue-virtual`。按 §4 建目录骨架（空文件即可）：`api/{contract,tauri,mock}.ts`、`components/ui/`、`views/`、`stores/`、`styles/{tokens,base}.css`、`i18n/`。
   - `contract.ts` 本阶段**只放 §6 的全部类型定义**（唯一事实来源）。
7. `apps/desktop/src-tauri/tauri.conf.json`：窗口 960×640、min 720×480、保留原生标题栏；identifier `com.archivekit.desktop`。`capabilities/default.json` 最小化：`core:default` + 后续要用的 `dialog`/`opener`/`single-instance` 权限，**不加 `fs` 插件**。`src-tauri/Cargo.toml` 里加 `tauri-plugin-dialog`、`tauri-plugin-opener`、`tauri-plugin-single-instance`（v2）。
8. 跑 `check.ps1`；`pnpm tauri dev` 确认空窗打开、devtools 无红错。
9. 提交 `Cargo.lock`、`pnpm-lock.yaml`；更新 `docs/HANDOFF.md`。

### 验收（DoD）
- `scripts/check.ps1` 五关全绿。
- `pnpm tauri dev` 出空窗。
- `cargo tree -p tauri` 显示 2.x；`rg -n "unwrap\(\)|expect\(" crates apps/desktop/src-tauri/src` 无结果（测试与 example 除外）。
- 前端 `pnpm build` 产物在 `apps/desktop/dist`。

### 易错点
- Tailwind v4 是 CSS-first：`@import "tailwindcss";` + vite 插件，**不要**照搬 v3 的 `tailwind.config.js` + postcss 三件套。动手前查一眼 v4 文档。
- `src-tauri` 必须进 workspace members，否则 `--workspace` 门禁覆盖不到它。
- 不要在本阶段引入 §3 之外的 crate（`anyhow`、`tokio` 全量、`rayon` 等都不行）。


<!-- ########################  以上是会话 S1-M1.md  ######################## -->


# 会话提示词：M1（引擎核心）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M1（引擎核心）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§5.1、§5.3、§5.5**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S1-M1.md`）。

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

## 二、任务书 · M1 引擎核心（会话 S1）

> 读 §5.1、§5.3、§5.5 的错误码表。纯 Rust，无 GUI，不碰任何具体压缩格式。

### 目标
`ac-engine` 的 5 个地基模块 + 表驱动测试。

### 先写测试（全红），再实现
**`tests/safe_path_table.rs`（≥30 条，必须覆盖）**
1 `../etc/passwd` · 2 `a/../../b` · 3 `/abs/path` · 4 `C:\Windows\x` · 5 `C:relative`（盘符相对）· 6 `\\srv\share\x`（UNC）· 7 `\\?\C:\x`（扩展前缀）· 8 `CON` · 9 `con.txt` · 10 `NUL` · 11 `COM1.log` · 12 `LPT9` · 13 `aux.`（尾点）· 14 `"a "`（尾空格）· 15 `a.txt:stream`（ADS）· 16 `a:b` · 17 `a//b`（空段）· 18 `./a` · 19 `a/./b` · 20 纯 `..` · 21 `.` · 22 空串 · 23 单段 >255 字节 · 24 总长 >32767 · 25 中文/emoji · 26 含 `\u{0}` · 27 `a\b\c`（反斜杠分隔）· 28 `a:/b` · 29 `a/../CON` · 30 `x/..` · 31 末尾斜杠（目录）· 32 保留名大小写混写 `nul.TXT` · 33 `...`（三点）· 34 段名含 `*?<>|"`。

断言形式：`(input, expectation)`，expectation ∈ {`Ok(rel)` , `Skip(reason)`}；
- `Ok` 时断言：结果是相对路径、不含 `..`/盘符/前导斜杠、每段非空；`dest_root.join(rel).starts_with(dest_root)` 成立。
- `Skip` 时断言：warnings 收到 1 条且任务不中断（用 mock 收集器验证）。

**`tests/detect_fixtures.rs`**：每种格式正例（zip 空包 `50 4B 05 06`、zip64、7z、rar4、rar5、gz、tar 偏移 257 `ustar`、targz）+ 反例（8 字节内不足、扩展名对不上内容、`PK\x03\x04` 出现在中途）。
**`tests/limits_test.rs`**：条目数 1_000_000 边界、声明 10 字节实写 100 字节（超容差）、压缩比 >1000:1 且 >1 GB、磁盘余量 <1 GB。
**`tests/progress_test.rs`**：1 秒推 1000 次，下游收到 ≤20 次；`CountingReader` 读满后计数准确。

### 实现要点
- `safe_join(dest_root, entry_path) -> Result<PathBuf, SkipReason>`：净化前后各检一次 `..`；替换 Windows 非法字符与 `:`（防 ADS）为 `_`；去段尾点与空格；保留设备名加 `_` 前缀（含带扩展名形式）；逐段拼接后**再断言**以 `dest_root` 为前缀；跳过符号链接/junction（`#[cfg(windows)]` 里检查父链重解析点，不得用 unsafe）。
- 超长路径：`to_extended()`（`\\?\` 前缀）留给 M2 写盘时使用，M1 只留函数。`dunce::simplified()` 用于给 UI 的输出。
- `limits.rs` 用 `fs4` 查可用空间（先验证 fs4 的真实 API 名，写进 HANDOFF）。
- `progress.rs`：`ThrottledProgress`（≤20 次/秒，最后一条强制补发）+ `CountingReader<R>`。
- 11 个 ErrorCode 与 `ArchiveError::code()` 一一对应，测试覆盖。

### 验收
- `cargo test -p ac-engine` 全绿，safe_path 用例 ≥30（汇报里给数字）。
- `cargo clippy -p ac-engine --all-targets -- -D warnings` 干净。
- 0 处 `unwrap()/expect()/unsafe`（测试除外）。


<!-- ########################  以上是会话 S2a-M2a.md  ######################## -->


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


<!-- ########################  以上是会话 S2b-M2b.md  ######################## -->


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


<!-- ########################  以上是会话 S2c-M2c.md  ######################## -->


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


<!-- ########################  以上是会话 S3-M3.md  ######################## -->


# 会话提示词：M3（7Z）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M3（7Z）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§5.4 的「7Z」段、§5.5、§3.2 的 sevenz-rust2 裁剪规则**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S3-M3.md`）。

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

## 二、任务书 · M3 7Z（会话 S3）

> 读 §5.4 的 7Z 段、§5.5 档位表、§3.2 的 `sevenz-rust2` 裁剪规则。

### 先验证 API（写 `examples/api_probe.rs` 跑通再写正式代码）
- `sevenz-rust2` 当前版本；feature 名是否为 `compress`、`aes256`。
- 读：`SevenZReader::open` / `for_each_entries` / 密码在哪传入 / 解码错误类型（`Error::BadSignature`? `ChecksumVerificationFailed`? `LzmaError`?）。
- 写：`SevenZWriter` 的创建、`set_encrypt_header`（加密文件名）是否存在、固实开关、`LZMA2Options::from_level`（或 preset 1/5/9 的真实入口）、`push_archive_entry` 的签名。
- 把“版本 + 真实函数名”写进 HANDOFF，**不要凭记忆猜**。

### 测试
- 与 7-Zip 双向互通：用 `7z.exe a` 产出 → 我们用 `list/extract` 读；我们 create 产出 → `7z.exe t` 校验通过（`7z.exe` 不存在则停下汇报，改为等用户提供）。
- 密码错误：用户给了密码但解码器抛 LZMA/CRC 错 → **统一映射 `WrongPassword`**，测试要覆盖真实错密码样本。
- 无密码打开加密包 → `PasswordRequired`。
- 加密文件名开关：开启时 `list()` 在未给密码前应失败或返回空（按真实行为断言，并记录到 HANDOFF）。
- 档位：preset 1/5/9 产出体积单调递减。
- 固实模式开/关往返正确。
- 损坏 7z → `Corrupt`，不 panic。

### 验收
- 与 7-Zip 双向互通（`7z t` 通过）；错密码稳定返回 `WrongPassword`；`check.ps1` 全绿。


<!-- ########################  以上是会话 S4-M4.md  ######################## -->


# 会话提示词：M4（RAR 只读）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M4（RAR 只读）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§5.4 的「RAR」段、§3.2 的 unrar 说明**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S4-M4.md`）。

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

## 二、任务书 · M4 RAR 只读（会话 S4）

> 读 §5.4 的 RAR 段、§3.2 的 `unrar` 说明（feature `rar-unrar` 默认开启，封装 RARLAB C++ 库，需 MSVC C++ 工具链）。

### 第 0 步：先确认两件事，任一项不成立就**停下汇报**（规则 8）
1. MSVC C++ 工具链可用并能编译 `unrar-sys`（`cargo build -p ac-engine` 试一次）。
2. **RAR 样本**：RAR 无法由本工具生成，需要用户提供 `tests/fixtures/rar/` 下的 4 个样本：
   `rar4.rar`、`rar5.rar`、`encrypted.rar`（已知密码）、`solid.rar`。缺样本就先要样本，**不要用“自己生成的假 rar”糊弄**。
   同时确认 RARLAB 授权：随包分发需核对 license，把结论写进 HANDOFF。

### 实现
- 定义 `RarBackend` trait（`list`/`extract`），`UnrarBackend` 实现它；`formats/rar.rs` 只做适配。
- **防 OOM**：禁止 `read_bytes()` 整条读入内存。流程固定为：
  `safe_join` 校验条目名 → 由引擎建好父目录 → 把**校验后的同盘符临时文件路径**交给 unrar 写盘 → `rename` 到最终路径。
- 进度：按已解压字节数推进（无压缩字节概念），`bytes_total` 用条目声明大小之和。
- 加密/固实：`PasswordRequired` / `WrongPassword` 映射到统一错误码。
- 不支持创建：`create()` 遇到 `format = rar` 返回 `UnsupportedFormat`。

### 测试
- RAR4 / RAR5 / 加密（对/错密码）/ 固实样本全部 list + extract 通过，哈希与预期一致。
- **大文件内存**：500 MB+ 单条目解压，进程 RSS 增量 < 150 MB（`Get-Process` 采样，数字写进 HANDOFF）。
- 穿越条目名 → 拦截进 warnings。
- 截断 rar → `Corrupt`，不 panic。

### 验收
DoD 全过 + `check.ps1` 全绿（注意：`--all-targets` 下 unrar-sys 的 C++ 编译时间会明显变长，汇报里注明耗时）。


<!-- ########################  以上是会话 S5a-M6a.md  ######################## -->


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


<!-- ########################  以上是会话 S5b-M6b.md  ######################## -->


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


<!-- ########################  以上是会话 S5c-M6c.md  ######################## -->


# 会话提示词：M6c（虚拟滚动 / 搜索 / 窄屏验收）｜M6 的第 3/3 步

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M6c（虚拟滚动 / 搜索 / 窄屏验收）｜M6 的第 3/3 步**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§8.2、§1 的界面体验行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S5c-M6c.md`）。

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

## 二、任务书 · M6c —— 验收打磨

- 720×480 无横向滚动（用 devtools 设备模拟截图存档到 `docs/ui/`）。
- 10 万条目滚动流畅（Chrome perf 记录帧率；列表用 `@tanstack/vue-virtual`）。
- 零硬编码颜色（`check-colors.ps1` 绿）。
- 键盘可达：Tab 顺序、Esc 关 Drawer/Dialog、焦点环可见。

### DoD
三节合计：`check.ps1` 全绿（含 `check-colors.ps1`）、`pnpm build` 通过、截图归档。


<!-- ########################  以上是会话 S6-M5.md  ######################## -->


# 会话提示词：M5（主窗口后端合龙）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M5（主窗口后端合龙）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§6 全文、§7.1、§7.2 的 3 条**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S6-M5.md`）。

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

## 二、任务书 · M5 主窗口后端合龙（会话 S6）

> 前置：S1–S4 的引擎能力已通过 `ac-cli` 与 `cargo test` 验证；S5b 的 UI 已能跑在 mock 上。
> 读 §6 契约全文、§7.1 任务调度、§7.2 极速启动（本会话只做后半部分的命令，不建小窗）。

### 目标
`contract.ts` 里每个命令都真实现，前端把 `mock.ts` 切到 `tauri.ts` 后，主窗口能完整跑一次解压 + 一次压缩。

### 步骤
1. **冻结契约 v1**：确认 `contract.ts` 的类型与 Rust DTO 一一对应（`#[serde(rename_all = "camelCase")]`）。补一个 `#[test] serde_dto_matches_contract`（序列化示例 JSON 快照），防止字段漂移。
2. `src-tauri/src/commands.rs` 实现全部命令：
   `open_archive`、`start_extract`（`Channel<TaskEvent>`）、`start_compress`（`Channel<TaskEvent>`）、`cancel_task`、`get_settings`、`set_settings`、`launch_args`、`set_shell_menu`（M7 前先返回未支持）、`attach_active_task`。
3. `src-tauri/src/tasks.rs`：`TaskManager` 持 `Mutex<HashMap<TaskId, Arc<AtomicBool>>>`，**全局并发 1**（单 worker 线程 + 队列），每任务独立 `std::thread` 入口用 `std::panic::catch_unwind` 包住，panic → `Internal`；1 秒滑动窗口算 `speedBps`/`etaSec`；事件队列保留最近 N 条以便 `attach_active_task` 重放。
4. `settings.rs`：读写 `app_config_dir/settings.json`，原子写（临时文件 + rename），首次启动给默认值。
5. `tauri-plugin-single-instance`：第二个实例的参数转给主实例（`launch_args` 返回），`--compress-*` 400 ms 合并（聚合逻辑本会话先落函数 + 单测，M7 接菜单）。
6. 前端 `api/tauri.ts`：与 `mock.ts` 同签名，`invoke` 来自 `@tauri-apps/api/core`；`Channel` 在 JS 侧构造并随命令传入。加一个 `VITE_USE_MOCK` 开关。
7. `capabilities/default.json` 补最小权限（不要加 `fs`）。

### 测试
- Rust 侧：TaskManager 单测（排队/取消/panic 捕获/事件顺序）、settings 读写往返、`launch_args` 解析（`--extract-here` / `--extract-folder` / `--compress-quick`）。
- 前端：`pnpm typecheck` + `mock.ts` 与 `tauri.ts` 的接口签名一致性测试（`satisfies` 或类型断言文件）。
- 手测记录写进 HANDOFF：主窗口 → 打开 zip → 解压全部 → 任务页看到进度与耗时 → 设置持久化 → 重启后仍在。

### 验收（DoD）
- 关闭 mock 后，主窗口完整完成 1 次解压与 1 次压缩，无 panic、无 `unwrap` 崩溃。
- `check.ps1` 全绿。
- 契约改动（若有）同步落到 Rust DTO + mock.ts + tauri.ts，记 ADR。


<!-- ########################  以上是会话 S7a-M7-1.md  ######################## -->


# 会话提示词：M7-1（右键抢跑 + MiniProgress 小窗）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M7-1（右键抢跑 + MiniProgress 小窗）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§7.2、§1 的启动速度行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S7a-M7-1.md`）。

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

## 二、任务书 · M7-1 —— 右键抢跑 + MiniProgress 小窗

1. `src-tauri/src/main.rs` 的 `setup()` 里：解析 `--extract-here` / `--extract-folder` / `--compress-quick`，**立即起后台线程开始任务**，不等 WebView2 渲染。
2. 创建 `MiniProgress` 窗口：420×180、不可缩放、居中、无主窗口。`tauri.conf.json` 里单列一个 label，按需 `WebviewWindowBuilder` 建。
3. 前端 `MiniProgress.vue` 挂载后调 `attach_active_task` 接管进度流（M5 已做事件重放，这里只需订阅）。
4. 完成后：`autoCloseMini` 为真则 2 秒关窗；`failed` / `needPassword` 保持打开。
5. 测试：模拟冷启动（`Start-Process` 传参）到首帧可见 + 进度已在推进的总耗时，写进 `docs/bench.md`，目标“通常 1 秒内出窗”。


<!-- ########################  以上是会话 S7b-M7-2.md  ######################## -->


# 会话提示词：M7-2（经典右键菜单 HKCU）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M7-2（经典右键菜单 HKCU）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§7.3 全文**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S7b-M7-2.md`）。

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

## 二、任务书 · M7-2 —— 经典右键菜单（HKCU）

1. `shell_integration.rs`：`winreg`（仅 `#[cfg(windows)]`）写 HKCU：
   `SystemFileAssociations\.{zip,7z,rar,tar,gz,tgz}\shell\ArchiveKit`、`*\shell\ArchiveKit`、`Directory\shell\ArchiveKit`。
   菜单项按 §7.3 的清单（压缩包 4 项 / 任意文件与文件夹 3 项），图标用 exe 内嵌。
2. `--register-shell` / `--unregister-shell` 两个 CLI 分支；卸载要能完全清干净（测试：注册 → 快照注册表键 → 卸载 → 断言无残留）。
3. 多选：靠 `single-instance` 把参数转主实例；`--compress-*` 400 ms 合并。
4. 文档里写清 **Explorer 15 文件上限**属于系统机制，**严禁**改 `MultipleInvokePromptMinimum`；引导用户拖入主窗口。


<!-- ########################  以上是会话 S7c-M7-3.md  ######################## -->


# 会话提示词：M7-3（NSIS 打包 + 体积/速度基准）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M7-3（NSIS 打包 + 体积/速度基准）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§1、§7.3 的安装与卸载、§9 里程碑表里 M7 那一行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S7c-M7-3.md`）。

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

## 二、任务书 · M7-3 —— NSIS 打包 + 基准

1. `tauri.conf.json` 的 `bundle > windows > nsis` 配好；`installer.nsh` 用 `NSIS_HOOK_POSTINSTALL` → `--register-shell`、`NSIS_HOOK_PREUNINSTALL` → `--unregister-shell`。
2. 体积：目标安装包 ≤20 MB；先跑 `strip=true / lto=fat / opt-level=s` 的 release，量出真实体积，再按需微调（`opt-level` 在 `"s"` 与 `3` 间试）。数字写 `docs/bench.md`。
3. 速度基准：单核吞吐对比 7-Zip（同一批 1 GB 夹具，ZIP 解压/压缩、7Z 解压），出表格。
4. Win10 + Win11 右键验收清单（勾选表写进 `docs/acceptance-win.md`）：各格式解压到此处/到文件夹/打开、多选压缩、取消任务、密码错误提示、卸载无残留。
5. 版本号：`tauri.conf.json` 与三个 crate 的 `version` 统一。

### DoD
安装包 ≤20 MB（超标先汇报，不许砍功能）；右键验收清单全过；卸载无注册表残留；`docs/bench.md` 入库；`check.ps1` 全绿。


<!-- ########################  以上是会话 S8-M7b.md  ######################## -->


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


<!-- ########################  以上是会话 S9-M8.md  ######################## -->


# 会话提示词：M8（后续增强，单独立项）

## 一、通用规则

你在 `D:\github\ArchiveKit` 分阶段实现 ArchiveKit（Windows 10/11 x64）。当前阶段：**M8（后续增强，单独立项）**。

### 开工前只读这 4 个东西（不要全仓扫描）
1. `AGENTS.md` —— 硬性规则，优先级最高。
2. `archivekit_v3.md` 的 **§9 里程碑表里 M8 那一行**。
3. `docs/HANDOFF.md` —— 上一会话交接（已完成 / 已知偏差 / 下游坑）。
4. 本会话的任务书 = 下方「二、任务书」（已内联，直接用；同一份内容也在 `docs/prompts/ready/S9-M8.md`）。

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

## 二、任务书 · M8 后续增强（单独立项，暂不排期）

> 仅作为 backlog 占位。启动前必须重新出方案（性能目标、体积预算、测试策略），不要直接在当前架构上堆功能。

- ZIP 并行解压（多线程 + 有序写盘）
- BZIP2 / XZ / ZSTD 支持（注意体积与 feature 裁剪）
- 冲突逐个询问（UI 需要新的冲突对话框与队列语义，牵动 contract.ts → 需 ADR + 契约 v2）
- 纯 Rust RAR 替换（替换 `unrar` 以去掉 C++ 依赖与 license 顾虑）
- 增量/差异压缩、分卷、恢复记录

