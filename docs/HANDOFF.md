# HANDOFF —— 跨会话交接

## 最新状态：M4（RAR 只读）已完成（会话 S4，2026-12-15）

- 范围纪律：只做 M4（RAR 只读），做完即停。**M5 / 前端 UI / `contract.ts` 未动**。
- 验收结论：
  - `scripts/check.ps1` **五关全绿**（原文见下）。
  - `cargo test --workspace` **124 绿**：M3 结束时 108 + 新增 `rar_read` 16。
  - `scripts/verify-rar-memory.ps1` → `VERIFY RAR MEMORY PASSED`：512 MiB 单条目，RSS baseline 2.5 MB / peak 13.4 MB / delta **10.9 MB**（阈值 150 MB，18 次 20 ms 采样）。
- 样本：`tests/fixtures/rar/` 5 个真实 RAR（`rar4.rar`、`rar5.rar`、`solid.rar`、`encrypted.rar`、`encrypted-content.rar`），生成方式 / 条目哈希 / 归档哈希 / 密码见 `tests/fixtures/rar/README.md`（密码 `archivekit-rar-pass`）。
- RARLAB license：`unrar_sys 0.5.8` 随附 `vendor/unrar/license.txt`（UnRAR license）——允许免费用于任何处理 RAR 归档的软件，**禁止**用其源码开发 RAR 兼容压缩器 / 重建压缩算法；若分发修改过的 UnRAR 源码须附带许可文本与源码。本项目**只读解压、不修改 UnRAR 源码**，符合；产品发布时须随附该许可文本。Rust 包装层 `unrar` crate 为 MIT/Apache-2.0。
- 沙箱环境：本会话 `rsproxy.cn` 在沙箱内 DNS 仍不可达（`curl` exit 6），但 `unrar` / `unrar_sys 0.5.8` 已在本机 Cargo 缓存，全程 `CARGO_NET_OFFLINE=true` 完成，无需联网。

### 本会话改动文件

- `Cargo.toml`（修改）：`[workspace.dependencies]` 增加 `unrar = "=0.5.8"`（§3.1/§3.2 注释；含 build.rs 修复说明）。
- `Cargo.lock`（修改）：离线加入 `unrar 0.5.8`、`unrar_sys 0.5.8`、`widestring` 等。
- `crates/ac-engine/Cargo.toml`（修改）：`[features] default = ["rar-unrar"]`、`rar-unrar = ["dep:unrar"]`；可选依赖 `unrar = { workspace = true, optional = true }`。
- `crates/ac-engine/build.rs`（新增）：Windows + `rar-unrar` 时输出 `cargo:rustc-link-lib=advapi32`，修 `unrar_sys 0.5.8` 在 MSVC 上的 LNK2019（见偏差）。
- `crates/ac-engine/src/formats/rar.rs`（新增）：`RarBackend` trait（`list` / `extract`）、`RarReader`（`ArchiveReader` 适配器）、`UnrarBackend`（feature `rar-unrar`）。`extract` 先 listing 做条目数 / 磁盘空间限制，再由 `open_for_processing` 逐条：过滤 → `safe_join`（拦截进 warnings）→ `has_reparse_ancestor` → overwrite 策略 → 同目录临时文件 `.archivekit-{pid}-{seq}-{attempt}.tmp` → `header.extract_to(verbatim 临时路径)` → `check_entry_write` → `fs::rename`；失败清临时文件。错误统一 `ArchiveError`，进度按条目推进，条目边界检查取消。
- `crates/ac-engine/src/formats/mod.rs`（修改）：`pub mod rar;`。
- `crates/ac-engine/src/lib.rs`（修改）：`open()` 增加 `Some(FormatKind::Rar) => RarReader::open(...)`，删除已不可达的 `Some(other)` 分支，模块 doc 更新。
- `crates/ac-engine/tests/rar_read.rs`（新增，16 个）：RAR4 / RAR5 list + extract + 已知 SHA-256、固实归档、加密头（无 / 错 / 对密码）、仅内容加密（无 / 错 / 对密码）、条目过滤（普通 + 固实）、overwrite Rename / Skip / Overwrite、RAR 创建 → `UnsupportedFormat`、手工 RAR4 穿越条目 → warnings + 只提取合法条目、截断 / 翻转字节 → `Corrupt` 不 panic、条目数限制 → `LimitExceeded`、进度到声明总和、开始前 / 首条后取消。
- `crates/ac-engine/examples/rar_probe.rs`（新增）：`unrar 0.5.8` API 探针（自带 `#[link(name = "advapi32")]`，见坑）。
- `tests/fixtures/rar/`（新增）：5 个真实 RAR + `README.md`（含 `encrypted-content.rar` 额外夹具：仅内容加密，846 B，SHA-256 `40c362cbf3e1611c011fc3aab68d0f2e3f683cc0d538d79c7fc2d45a3b54ecc5`）。
- `scripts/verify-rar-memory.ps1`（新增）：512 MiB 单条目内存验收（WinRAR 7.11 `Rar.exe a -m0` 造样本；`ac-cli extract` 每 20 ms 采样 WorkingSet64；校验尺寸 + SHA-256）。
- `docs/HANDOFF.md`（修改）：本文件。

### 已验证 API（`unrar` / `unrar_sys` 0.5.8，feature `rar-unrar`；探针 `examples/rar_probe.rs`）

| 项 | 真实签名 / 结论 |
|:--|:--|
| 依赖 | `unrar = "=0.5.8"`（`unrar_sys 0.5.8`，MIT/Apache-2.0；含 RARLAB C++ 源码，需 MSVC）；ac-engine feature `rar-unrar`（`default = ["rar-unrar"]`） |
| 打开 | `Archive::new(&path)` / `Archive::with_password(&path, &pw)` → `Archive<'a>` |
| 列表 | `open_for_listing() -> Result<OpenArchive<List, CursorBeforeHeader>, UnrarError>`；`Iterator<Item = Result<FileHeader, UnrarError>>`；`has_encrypted_headers()`、`is_solid()`、`is_locked()` |
| 元数据 | `FileHeader { filename: PathBuf, unpacked_size: u64, file_crc: u32, file_time: u32, method: u8, file_attr: u32 }` + `is_directory()`、`is_encrypted()`；**无 packed size** |
| 时间 | `file_time` 为 DOS 日期时间打包：`date = file_time >> 16`，`time = file_time & 0xffff`；夹具 `0x5c214000` = 2026-01-01 08:00 UTC = `1767254400` |
| 遍历 | `open_for_processing() -> Result<OpenArchive<Process, CursorBeforeHeader>, UnrarError>`；`read_header() -> Result<Option<OpenArchive<Process, CursorBeforeFile>>, UnrarError>`；`entry() -> &FileHeader` |
| 解压写盘 | `extract_to(&Path) -> Result<OpenArchive<Process, CursorBeforeHeader>, UnrarError>`：内部 `RARProcessFileW(..., RAR_EXTRACT, NULL, dest)` 直接写目标路径；支持 `\\?\` verbatim 路径和覆盖已存在文件。**不要用 `read()` / `read_bytes()`**（整条读入内存） |
| 跳过 | `skip()`（推进到下一条目；固实归档中跳过前项后仍能正确提取后续所选条目，已测） |
| 错误 | `UnrarError { code: Code, when: When }`；`Code::{MissingPassword, BadPassword, BadData, BadArchive, EOpen, ECreate, EWrite, ...}`；`When::{Open, Read, Process}` |
| 密码错误时点 | 头加密：list → `MissingPassword@Read` / `BadPassword@Read`；仅内容加密：extract → `MissingPassword@Process` / `BadPassword@Process`（错密码偶见 `BadData@Process`，按 `WrongPassword` 处理） |
| 截断 / 损坏 | 半截文件 → `BadData@Process`（CRC）；过短 marker → `BadArchive@Open`；RAR4 头截断 list → `BadData@Read` |
| 链接缺陷 | `unrar_sys 0.5.8` 的 build.rs 只发 `powrprof` / `shell32`，漏 `advapi32`（注册表 / 令牌 / ACL / `CryptGenRandom`）；`crates/ac-engine/build.rs` 补 `advapi32`（lib / bin / 集成测试生效；examples 不继承） |

### 实测坑（下游必读）

- **`unrar_sys` C++ 编译慢**：`cargo clean` 后首次 `clippy --all-targets` / `test` 会重编 RARLAB C++（本会话冷启动整轮 432.2s：clippy 84.3s、test 306.9s；增量 183.1s）。
- **`unrar` 内部 `CString::new(...).unwrap()`**：密码含 NUL 字节会 panic → 实现在 `checked_password` 中提前返回 `WrongPassword`；空字符串密码按“未提供”处理。
- **不要用 `read()` / `read_bytes()`**：会把整条读进内存，违反防 OOM。必须 `extract_to(同目录临时文件)` + `rename`。
- **`file_time` 是 DOS 打包值**，不是 Unix 秒（`rar5.rar` 文件条目 2026-01-01 08:00 UTC，目录条目 `1797330520`）。
- **RAR 内部路径用反斜杠**（`dir\note.txt`），entry 名归一化为 `/`；RAR4 夹具没有 `dir` 目录条目（靠建父目录）；RAR5 有。
- **路径穿越**：unrar 会把 RAR4 的 `C:\abs.txt` 列成 `C_\abs.txt`，测试用 `..\evil.txt` / `\rooted.txt` / `dir\..\..\up.txt` 构造穿越条目；引擎 `safe_join` 拦截并跳过（进 warnings），只提取 `good.txt`。
- **examples 不继承 build-script 链接标志**：`crates/ac-engine/build.rs` 的 `advapi32` 对 lib / bin / 集成测试生效，但同包 example 链接时收不到 → `examples/rar_probe.rs` 必须自带 `#[cfg(windows)] #[link(name = "advapi32")] extern "C" {}`（实测移除即 LNK2019）。
- 取消只在条目间检查（同步 C++ `RARProcessFileW` 期间不可抢占）；进度也是条目粒度（crate 未暴露 `UCM_PROCESSDATA` 回调）。

### M4 内存验收（`scripts/verify-rar-memory.ps1 -SkipBuild` 原文，2026-12-15）

```
ac-cli : D:\github\ArchiveKit\target\debug\ac-cli.exe
WinRAR : C:\Program Files\WinRAR\Rar.exe
writing 512 MiB payload ... ok (536870912 bytes)
creating single-entry RAR (-m0) ... ok (536871084 bytes)
extracting while sampling RSS ... done
  ok: ac-cli: extracted 1 files, 536870912 bytes, skipped 0
  ok: extracted size 536870912
  ok: sha256 65A33EEB2D66994ADFCDCA658F19B2C89C004A86519DDB3E2364408DD544B679
RSS baseline: 2.5 MB, peak: 13.4 MB, delta: 10.9 MB (limit 150 MB, 18 samples)
  ok: RSS delta 10.9 MB < 150 MB
VERIFY RAR MEMORY PASSED
```

### M4 门禁（`scripts/check.ps1` 原文，2026-12-15，`CARGO_NET_OFFLINE=true`）

```
[1/5] fmt ... OK (1.0s)
[2/5] clippy ... OK (20.2s)
[3/5] test ... OK (146.0s)
[4/5] typecheck ... OK (8.4s)
[5/5] build ... OK (7.3s)
ALL 5 GATES PASSED (183.1s)
```

（冷启动全量重建那次为 `fmt 1.8s / clippy 84.3s / test 306.9s / typecheck 19.6s / build 19.4s / ALL 5 GATES PASSED (432.2s)`；上面是最终状态复跑的原文。）

### 偏差 / 需人工确认

1. **`Entry.packed_size` 对 RAR 为 `None`**：`unrar` 的 `FileHeader` 不提供压缩大小。
2. **进度按条目粒度**：`unrar` crate 未暴露 `UCM_PROCESSDATA` 回调，`bytes_done` 在每条目完成后更新；`bytes_total` = 非目录条目 `unpacked_size` 之和（夹具 4162）。
3. **取消在条目边界检查**（循环入口 + 每条目 `read_header` 前）；同步 C++ 提取期间不可中断。
4. **额外夹具 `encrypted-content.rar`**：任务书点名 4 个样本；为覆盖“头明文、仅内容加密”的密码路径另加了第 5 个（`-p`，非 `-hp`），密码相同。
5. **`rar4.rar` 为手工 RAR4 stored 归档**：WinRAR 7.11 已不能创建 RAR4（`-ma4` 未知选项），已用官方 `UnRAR.exe t/x` 验证并记录在 `tests/fixtures/rar/README.md`。
6. **`OpenOptions.filename_encoding` 对 RAR 忽略**：文件名由 unrar 按 RAR 自身的编码处理。
7. **`crates/ac-engine/build.rs` 链接修复**：上游 `unrar_sys 0.5.8` 的 Windows 构建脚本漏 `advapi32`，不修则 MSVC 链接 `ac-cli` / 测试报 LNK2019；仅 Windows + `rar-unrar` 时生效。
8. **清单外依赖**：仅新增 §3.2 已有 `unrar = "=0.5.8"`；未新增其他依赖。

### 遗留项 / 下一会话提醒

1. 前端未接入 RAR 只读（按里程碑安排，M5+）。
2. M1~M4 全部改动仍在工作区，**未提交 git**（等用户决定 commit/push）。
3. 运行 `scripts/check.ps1` 前如改动涉及 clean，预留 `unrar_sys` C++ 重编时间（约 2–5 分钟）。
4. 沙箱内 cargo 仍须 `$env:CARGO_NET_OFFLINE='true'`（crates 已全在本地缓存；rsproxy 在沙箱 DNS 不可达）。
5. 产品发布需随附 RARLAB UnRAR license 文本（见上）。

## 历史状态：M3（7Z）已完成（会话 S3，2026-12-14）

- 范围纪律：只做 M3（7Z 读 + 写 + CLI 分派 + 测试 + 第三方验收），做完即停。**RAR（M4）与前端 UI 未动**（`contract.ts` 只给 `CompressArgs` 追加可选 `solid?: boolean`）。
- 验收结论：
  - `scripts/check.ps1` **五关全绿**（原文见下）。
  - `cargo test --workspace` **108 绿**：M2 结束时 91 + 新增 `sevenz_read` 9 + `sevenz_write` 7 + CLI 1。
  - `scripts/verify-sevenz.ps1` → `7Z VERIFY: PASS`。
- **7-Zip 替代（用户已批准）**：本机无 `7z.exe`，改用 Bandizip 7.38（`D:\software\Bandizip\bz.exe`）+ WinRAR 7.11 + bsdtar 3.8.9 作为独立第三方实现做双向互通；未缩水 7Z 功能。

### 本会话改动文件
- `crates/ac-engine/src/formats/sevenz.rs`（新增）：7Z reader。`list()` 读 `archive.files`（`\`→`/`、FILETIME 手算 mtime、固实包 `packed_size=None`、`is_file_encrypted`）；`extract()` 走 `for_each_entries_with_decision`，256 KiB 流式写盘、全路径 `safe_path::safe_join` + reparse 检查、空目录、`Overwrite::{Rename,Skip,Overwrite}`、进度/取消/失败清半成品，固实包不做 per-entry ratio。
- `crates/ac-engine/src/formats/sevenz_write.rs`（新增）：7Z writer。LZMA2 preset 1/5/9 + 可选 AES-256（顺序 `[Aes, Lzma2]`）；`set_encrypt_header(req.encrypt_names)`（crate 默认 true，必须显式设）；固实走 `push_archive_entries`（按 64 文件 / 8 MiB 分批）、`--no-solid` 走 `push_archive_entry`；同目录临时文件 + rename；取消返回 `Cancelled` 且无残留。
- `crates/ac-engine/src/formats/mod.rs`：注册 `sevenz` / `sevenz_write`。
- `crates/ac-engine/src/lib.rs`：`Level::lzma2_level()`（fast 1 / normal 5 / max 9，§5.5）；`CreateRequest.solid: bool`（手写 `Default`，默认 true，§5.4）；`OpenOptions.password`；`open()` / `create()` 分派 `SevenZ`；`extract_archive()` 把 `req.password` 兜底传给 `open()`（加密文件名的 7Z 必须）。
- `crates/ac-cli/src/main.rs`：`list --password`；`create --no-solid`；`extract` 把密码传给 `OpenOptions`；`bench` 固定 `solid: false`。
- `Cargo.toml` / `Cargo.lock`：`sevenz-rust2 = { version = "=0.28.0", default-features = false, features = ["compress", "aes256"] }`（§3.1/§3.2）；新增 `[profile.dev.package.lzma-rust2]` 与 `[profile.dev.package.sevenz-rust2]` 的 `opt-level = 3`（见偏差）。
- `crates/ac-engine/Cargo.toml`：`sevenz-rust2` 同时加入 `[dependencies]` 与 `[dev-dependencies]`（测试直接造路径穿越/空包夹具）。
- `crates/ac-engine/tests/sevenz_read.rs`（新增 9 个）：list 元数据、非固实 packed size、条目过滤、overwrite rename/skip/overwrite、路径穿越跳过+warning、损坏包→Corrupt、非 7z→UnsupportedFormat、空包、entry count 限制。
- `crates/ac-engine/tests/sevenz_write.rs`（新增 7 个）：固实往返、非固实往返、档位 1/5/9 递减、内容加密（无密码 PasswordRequired / 错密码 WrongPassword / 对密码成功）、加密文件名、`encrypt_names` 无密码拒绝、取消无残留。
- `crates/ac-cli/tests/cli.rs`：新增 `create_list_extract_7z_with_password`（CLI 端到端，含加密文件名与错误码）。
- 既有文件适配新字段：`crates/ac-engine/tests/zip_read.rs`（`OpenOptions.password`）、`zip_write.rs`（`CreateRequest.solid`；7z 已支持，改断言 RAR 仍为 `UnsupportedFormat`）、`tar_write.rs`（`solid`）、`examples/zip_write_sample.rs`（`solid: false`）；`examples/sevenz_probe.rs`（新增探针，保留）。
- `apps/desktop/src/api/contract.ts`：`CompressArgs` 增加可选 `solid?: boolean`（7z only，默认 true）。
- `scripts/verify-sevenz.ps1`（新增，UTF-8 BOM）：第三方互通验收脚本（见下）。
- `docs/HANDOFF.md`：本文件。

### 已验证 API（`sevenz-rust2` 0.28.0，探针 `examples/sevenz_probe.rs` + 实现中复验）
| 项目 | 真实名字 / 行为 |
|:--|:--|
| features | `compress`、`aes256`（其余 `util/brotli/bzip2/deflate/lz4/nt-time/ppmd/zstd/default*` 均关） |
| 读 | `ArchiveReader::open(path, Password) -> Result<ArchiveReader<File>, Error>`（**没有 `SevenZReader` 这个名字**）；`ArchiveReader::new(R: Read+Seek, Password)`、`archive() -> &Archive`、`read_file(&mut self, name)` |
| 遍历 | `for_each_entries(|&ArchiveEntry, &mut dyn Read| -> Result<bool, Error>)`；`for_each_entries_with_decision(|&ArchiveEntry, &mut dyn Read| -> Result<EntryDecision, Error>)`，`EntryDecision::{Continue, SkipBlock, Stop}`；回调未读完的字节自动 drain + 验 CRC |
| 元数据 | `archive.files: Vec<ArchiveEntry>`：`name()` / `is_directory` / `has_stream` / `size` / `compressed_size` / `has_last_modified_date` / `last_modified_date(): NtTime`；`archive.is_solid: bool`；`is_file_encrypted(index) -> bool` |
| 时间 | `u64::from(NtTime)` = Windows FILETIME（100ns，1601 起）；`From<NtTime> for SystemTime` **会 panic**，生产代码自己用 u64 换算 Unix 秒 |
| 写 | `ArchiveWriter::create(path)`（**没有 `SevenZWriter`**）；`set_content_methods(Vec<EncoderConfiguration>)`；`set_encrypt_header(bool)`（**默认 true**）；`push_archive_entry(entry, Option<R>)`（非固实）；`push_archive_entries(Vec<ArchiveEntry>, Vec<SourceReader<R>>)`（固实，内部 `assert_eq!(len)`）；`finish()` |
| 档位/加密 | `encoder_options::Lzma2Options::from_level(u32)`（0–9）→ `.into()`；`encoder_options::AesEncoderOptions::new(Password)` → `.into()`；`Password::from(&str)` / `Password::empty()`；`SourceReader::new(std::io::empty())` |
| 错误 | `Error::{BadSignature([u8;6]), NextHeaderCrcMismatch, ChecksumVerificationFailed, Io(io::Error, Cow<str>), FileOpen(io::Error, PathBuf), PasswordRequired, MaybeBadPassword(io::Error), UnsupportedCompressionMethod(String), UnsupportedVersion{..}, MaxMemLimited{..}, EntryLimitExceeded{..}, TotalSizeLimitExceeded{..}, ...}` |

### 实测坑（下游必读）
- **`ChecksumVerificationFailed` 在数据读取时被 crate 包在 `io::Error::other` 里**，必须 `get_ref().downcast_ref::<SzError>()` 解包后再映射（`examples/sevenz_probe.rs` 与七个测试已覆盖）。
- `for_each_entries` **先吐有流条目、最后才吐目录/空文件**（与 header 顺序不同）；目录名无尾部 `/`。过滤未命中条目必须返回 `Continue`（让 crate drain），**不能 `SkipBlock`**——在固实块里会连坐跳过后面所有条目。
- 固实包一块多条目，没有逐条压缩尺寸 → `Entry.packed_size = None`；非固实用 `compressed_size`。
- `set_encrypt_header` 默认 **true**，不加密文件名必须显式 `false`；`encrypt_names` 但无密码在前置校验拒绝（`Io` invalid）。
- 错密码映射：有密码 + 条目加密时，把解码/CRC 失败（`Corrupt`/`Io`）降级成 `WrongPassword`；`MaybeBadPassword` → `WrongPassword`；无密码 → `PasswordRequired`；`BadSignature`/`NextHeaderCrcMismatch`/截断 → `Corrupt`。
- **debug 下 LZMA2 preset 9 极慢**（1.5 MiB 文本 >20 分钟）；给 `[profile.dev.package.lzma-rust2]` / `sevenz-rust2` 设 `opt-level = 3` 后测试 3 秒内完成。release §3.3 配置未动。
- 第三方工具行为：Bandizip `bz.exe c -fmt:7z -y archive dir`；`bz t/l/x` 用 `-p:<pw>`，错/无密码退出码 14；**Bandizip 用 `-p:` 建 7z 会同时加密文件名（header）**；WinRAR 需 `Start-Process ... -Wait` 才拿得到退出码；bsdtar 不支持加密 header 的 7z（“archive header is encrypted, but currently not supported”）。

### M3 门禁（`scripts/check.ps1` 原文，2026-12-14，`CARGO_NET_OFFLINE=true`）
```
[1/5] fmt ... OK (12.3s)
[2/5] clippy ... OK (54.7s)
[3/5] test ... OK (209.0s)
[4/5] typecheck ... OK (18.8s)
[5/5] build ... OK (13.4s)
ALL 5 GATES PASSED (308.3s)
```

### M3 第三方互通验收（`scripts/verify-sevenz.ps1 -SkipBuild` 摘要）
```
[verify] our create -> Bandizip test / list / extract   ... bz.exe t/l/x ok; tree identical
[verify] --no-solid                                     ... bz.exe t/x ok; tree identical
[verify] passwords (our create -> Bandizip, our extract)... bz wrong/no pwd exit 14; ac-cli PasswordRequired / WrongPassword; tree identical
[verify] encrypted names (--encrypt-names)              ... bz l no-pwd exit 14; bz l -p ok; ac-cli list/extract ok; WinRAR extract ok
[verify] Bandizip create -> our list / extract          ... bz c -fmt:7z -> ac-cli list/extract ok
[verify] Bandizip encrypted create -> our list / extract... ac-cli PasswordRequired / WrongPassword / ok
[verify] levels fast / normal / max                     ... 175790 > 120305 > 109655 bytes, bz.exe t OK
[verify] corrupt archives -> Corrupt, never a panic     ... truncated / header flip / data flip -> error[Corrupt] exit 2

7Z VERIFY: PASS
```

### 偏差 / 需人工确认
1. **无 7-Zip**：经用户批准，用 Bandizip `bz.exe` + WinRAR/bsdtar 独立第三方实现做双向互通验收（替代 `7z.exe`）。
2. **dev profile 优化**：`[profile.dev.package.lzma-rust2]`、`[profile.dev.package.sevenz-rust2]` 的 `opt-level = 3`（仅测试/调试构建，release 配置不变）。
3. **`Entry.packed_size` 对固实 7Z 为 `None`**（一块多条目的压缩尺寸不可分）。
4. **`encrypt_names` 无密码报 `Io` invalid**（ZIP 是不支持该特性报 `UnsupportedMethod`；7Z 支持特性只是参数非法）。
5. **`OpenOptions` 新增 `password`**，`extract_archive` 会把 `req.password` 透传给 `open()`（只影响 7Z 加密头部；ZIP/TAR 忽略）。
6. `contract.ts` 的 `CompressArgs.solid?: boolean` 为可选新增字段（默认 true 对应 §5.4 固实）。

### 遗留项 / 下一会话提醒
1. **M4（RAR）未开始**；RAR reader/writer 分派目前返回 `UnsupportedFormat`。
2. 前端未接入 7Z 新能力（`list --password`、`create --no-solid`、`solid` 契约字段）—— 按里程碑安排。
3. M1~M3 全部改动仍在工作区，**未提交 git**（等用户决定 commit/push）。
4. 可选复验：若用户提供 7-Zip，可用 `7z t` 再跑一轮（脚本现在用 Bandizip/WinRAR/bsdtar）。
5. 根 `Cargo.toml` §3.3 的 release 包优化：`lzma-rust2`/`sevenz-rust2` 已确实命中；`miniz_oxide`/`zlib-rs` 的命中情况仍可后续 `cargo tree` 核对。
## 历史状态：M2c（TAR / GZ / TAR.GZ + ac-cli 打通）已完成（会话 S2c，2026-12-14）
- 范围纪律：本次只做 M2c（M2 的第 3/3 步），做完即停。M3（7Z）、前端 UI、`apps/desktop/src/api/contract.ts` 均**未改**。
- 引擎新增 `formats/tar.rs`（TAR / TAR.GZ `list`+`extract`+`create`，GNU 长名、流式 256 KiB）、`formats/gz.rs`（裸 `.gz` 单文件读写，保留 FNAME/MTIME）、`plan.rs`（输入→条目规划，ZIP/TAR 共用，从 `zip_write.rs` 抽出）、`layout.rs`（§5.4 `intoFolder` 布局：隐藏临时目录 `.ac-tmp-<pid>-<n>` → 单顶层目录时同盘 `rename` 提出 → 删临时目录）。
- `lib.rs`：`open()` / `create()` 分派 `Tar|TarGz|Gz`；新增 `IntoFolder` 枚举与 `ExtractRequest.into_folder`；新增 `extract_archive(path, opts, req, ctx)`（CLI/Tauri 都走布局层）；`Level::gzip_level()` = `fast 1 / normal 6 / max 9`（§5.5）。
- `progress.rs`：`CountingReader` 增加 `Arc<AtomicU64>` 共享计数器（`counter()`），让 `tar::Archive<MultiGzDecoder<..>>` 外层仍能取“已读**压缩**字节”，进度按包体大小算。
- `detect.rs`：gzip 嗅探把 `InvalidData | InvalidInput | UnexpectedEof` 统一映射为 `Corrupt`。
- ac-cli（`src/main.rs` 重写）：`list / extract / create / bench` 全部真实实现。`create` 按目标扩展名推断格式（`--format` 可覆盖，`gz` 只接受恰好一个文件）；`extract` 支持 `--overwrite rename|skip|overwrite`（默认 rename）、`--into-folder auto|always|never`（CLI 默认 `auto`）、`--password`、`--encoding`；`bench` 生成合成载荷测 3 档 tar.gz 吞吐，并可对给定包测解压吞吐。
- 测试：ac-engine **82**（lib 2 / zip_read 20 / zip_write 8 / tar_read 17 / tar_write 11 / detect 10 / limits 4 / safe_path 8 / progress 2）+ ac-cli **9** = **91 个全绿**（`cargo test --workspace`）。
- 生产代码仍 0 处 `unwrap()/expect()`、0 处真实 `unsafe`（grep 唯一命中仍是 `safe_path.rs` 文档注释里的 “no unsafe”）。

### M2c 验收证据（`scripts/check.ps1 -E2E` 原文；本会话全部改动之后运行）
```
[1/6] fmt ... OK (12.0s)
[2/6] clippy ... OK (35.5s)
[3/6] test ... OK (98.6s)
[4/6] typecheck ... OK (5.0s)
[5/6] build ... OK (4.5s)
[6/6] e2e ... OK (22.5s)
ALL 6 GATES PASSED (178.2s)
```
- 不带开关仍是原五关（fmt/clippy/test/typecheck/build）；`-E2E` 追加第 6 关“真实 `ac-cli` 往返”。
- **S2c 复核（本会话 2026-12-14 重跑）**：`scripts/check.ps1 -E2E` 再次全绿——fmt 5.3s / clippy 4.0s（增量缓存）/ test 62.8s / typecheck 7.1s / build 6.3s / e2e 23.0s，`ALL 6 GATES PASSED (108.7s)`；`cargo test --workspace` 仍 **91 绿**；`verify-tar-streaming.ps1` 1024 MiB 复跑：解压 61.7 MiB/s、WS 增量 **0 MiB**（60ms 起采样，峰值 6.8 MiB）。
- **7-Zip 环境缺失（已如实记录）**：本机未安装 7-Zip，DoD 的“7-Zip 可打开产出包”以 **WinRAR + bsdtar(libarchive) + Python tarfile** 三路独立实现替代验证（均 PASS）；标准 `.zip`/`.tar` 资源管理器（Win11 原生）可打开。

### M2c 端到端（`scripts/e2e-m2.ps1` 原文摘要）
```
E2E M2: PASS (7 checks)
```
覆盖：`zip / tar / tar.gz` 三格式 create→list→extract→SHA-256 树比对（含 Unicode 文件名、空目录、1 MiB 随机块）；`tar.gz --into-folder auto`（单顶层目录不多套一层、无 `.ac-tmp-*` 残留）；`--into-folder always`（落 `roundtrip/payload`）；单文件 `gz` 往返（FNAME 保留、内容一致）；`bench --size-mib 8` 三档打印 MiB/s；工作区 `*.part` 零残留。

### M2c 外部互通（`scripts/verify-tar-write.ps1` 原文；体积随随机夹具每次不同）
```
[verify] python tarfile / gzip (independent implementation)
python tarfile: 3 files, 2 dirs, 0 failures
  ok: python tarfile: out.tar.gz
python tarfile: 3 files, 2 dirs, 0 failures
  ok: python tarfile: out.tar
python gzip: payload identical (SHA-256)
  ok: python gzip: hello.txt.gz
[verify] bsdtar (libarchive)
  ok: bsdtar: out.tar.gz identical (2 ASCII files; Unicode names covered by tarfile)
  ok: bsdtar: out.tar identical (2 ASCII files; Unicode names covered by tarfile)
[verify] WinRAR (third-party engine)
  ok: WinRAR: hello.txt.gz extracted
  ok: WinRAR: out.tar.gz identical

TAR WRITE VERIFY: PASS
```
结论：Python `tarfile`/`gzip`（独立实现：逐文件 SHA-256 + 目录集合）、`tar.exe`（libarchive）列表、**WinRAR** 完整解出，三路一致。

### M2c 流式内存（`scripts/verify-tar-streaming.ps1` 原文）
```
  archive 10372321 bytes, 12.8 MiB/s, peak WS 6.9 MiB
[stream] extract with working-set sampling
  payload 1073741824 bytes, 56.2 MiB/s
  start WS 2.6 MiB, peak WS 6.8 MiB, delta 4.2 MiB

STREAMING CHECK: PASS (peak delta 4.2 MiB < 100 MiB for 1024 MiB payload)
```
1024 MiB 载荷：**工作集增量 4.2 MiB « 100 MB**（本会话复跑另一采样为增量 0 MiB），证明全程流式（256 KiB 缓冲，未整包/整条读入）。吞吐数字来自 **debug** 构建（gzip 12.8 MiB/s / 解压 56.2 MiB/s）；release 下 gzip 实测约 470 MiB/s，debug 数字不代表产品性能。

### M2c 已验证外部 API（真实签名 / 版本）
| 项目 | 结论 |
|:--|:--|
| `tar` | **0.4.46**（`tar = "0.4"`，§3.1 白名单）。`Archive::new(R: Read)`、`entries() -> io::Result<Entries>`、`Entry::path_bytes()`/`header().entry_type()`/`size()`/`header().mtime() -> io::Result<u64>`、`Archive::into_inner()`、`entries().skip(..)`；写端 `Builder::new(W: Write)`、`append(&Header, R: Read)`、`finish()`；`Header::new_gnu()` + `set_entry_type/set_size/set_mode/set_uid/set_gid/set_mtime/set_path`（>100 字节拒绝/不回退）/`set_link_name`/`set_cksum`/`as_gnu_mut().name`；`EntryType::{Regular,Directory,Symlink,Link,Char,Block,Fifo,Continuous,GNUSparse,GNULongName,...}`。Windows 无额外原生依赖（unix-only 依赖 `filetime 0.2.30`/`xattr 1.7.0` 不参与编译）。 |
| `flate2` | 1.1.11（既有依赖）。读：`read::MultiGzDecoder::new(R)`（拼接多成员）、`header() -> Option<&GzHeader>`（`filename() -> Option<&[u8]>`、`mtime() -> u32`）、`get_ref()`；写：`GzBuilder::new().filename(Vec<u8>).mtime(u32).write(w, level) -> GzEncoder<W>`、`GzEncoder::finish() -> W`、`Compression::new(1..=9)`。CRC 不符 = `InvalidInput("corrupt gzip stream does not have a matching checksum")`。 |

### M2c 接口与约定（M4 必读）
- `extract_archive(&Path, &OpenOptions, &ExtractRequest, &TaskCtx) -> ExtractReport` 是**带布局**的入口（CLI 用它）；`open()` 返回的 reader 的 `extract()` 是**不带布局**的底层入口（库/测试用）。
- `ExtractRequest` 新增 `into_folder: IntoFolder`（`Auto/Always/Never`，`Default = Never`）与既有 `limits: Limits`。
- `IntoFolder::Auto`：只解到临时目录后判断“顶层是否唯一目录”，是则把该目录 `rename` 到 `<dest>/<dirname>`；否则整体 `rename` 到 `<dest>/<archive-stem>`。`Always`：一律 `<dest>/<archive-stem>/...`。`Never`：直接把条目铺到 `<dest>`。
- 布局层只在**同一卷**内 `rename`（临时目录建在 `<dest>` 下，天然同盘），跨卷不会发生；失败/取消会清理 `.ac-tmp-*`。
- `create()` 对 `FormatKind::SevenZ` 仍返回 `UnsupportedFormat("7z writer is not implemented yet")`（M3 接）。

### M2c 偏差 / 待确认
1. **新增 `tar` 依赖**：属 `archivekit_v3.md` §3.1 白名单（`tar 0.4`），`Cargo.lock` 已锁 `tar 0.4.46`；未新增方案外依赖。
2. **`IntoFolder` 默认值两处不同且是故意的**：引擎 `IntoFolder::default() = Never`（库语义保守，不擅自改输出结构），`ac-cli extract --into-folder` 默认 `auto`（面向用户的产品语义，§5.4）。Tauri 命令层届时应显式传用户设置，别依赖默认值。
3. **debug 构建 gzip 吞吐低**（12.8 MiB/s）：`flate2` 未优化编译所致，release 实测 ~470 MiB/s；门禁用 debug，别据此调参。
4. **bsdtar Unicode 限制**：`tar.exe` 在非 UTF-8 控制台把 Unicode 名落地乱码，故互通脚本对 bsdtar 只比 ASCII 文件；Unicode 名由 Python `tarfile` 与 WinRAR 覆盖。
5. **TAR 保留的能力边界**：目录条目/普通文件/符号链接可写；硬链接按普通文件复制；不支持设备/FIFO 条目（源目录里也不会出现）。符号链接输入/子项跳过并记入 `CreateReport.warnings`（延续 M2b 策略，禁止跟随链接出包）。
6. **mtime**：TAR/GZ 写入沿用源 mtime；解压端仍未回写 mtime（延续 M2a，待后续里程碑统一）。
7. **已知非致命警告**：个别构建配置下出现 `profile package spec lzma-rust2/sevenz-rust2 did not match`（来自 M3 预置依赖的 profile 条目），M3 落地时校正。

### 下游必须知道的坑（M2c 追加）
- `tar::Archive::entries()` 在“干净 EOF”和“块边界截断”**都**返回 `Ok(None)`；截断条目只会读到比 `size()` 更少的字节。必须比较 `written != declared → Corrupt`，否则坏包静默通过（`tests/tar_read.rs` 有专门用例）。
- 解压收尾必须 `archive.into_inner()` 后再把余量 copy 到 sink，才能耗尽 gzip trailer（触发 CRC/截断错误）并把进度推到 100%。
- `Header::set_path` 拒绝 `..` 且 >100 字节不会自动回退 → 长名/Unicode 名必须手工发 GNU `L`（`././@LongLink`）记录，并给真实头 `as_gnu_mut().name` 写截断名。
- 空 header / 未 `set_cksum` 的 header `append` 会失败；`Builder` 默认 `follow_symlinks(true)`（危险），本实现用 `walkdir(follow_links(false))` 自管条目。
- tar 头校验失败 = `ErrorKind::Other("archive header checksum mismatch")`；gzip CRC/长度失败 = `InvalidInput` / `UnexpectedEof` → 统一映射 `ArchiveError::Corrupt`。
- gzip 的 ISIZE 是 32 位**取模**：>4 GiB 单文件比较必须按 `size & 0xFFFF_FFFF`，`Entry.size` 只是展示提示。
- `tar.gz` 的进度总量用**压缩后大小**（包体字节），不是解压后字节；别混用两种单位。

### ADR（M2c 追加）
- ADR-011：TAR / TAR.GZ 用 `tar 0.4` + `flate2`；条目遍历自管（`walkdir` 不跟链接、排序稳定），长名手工 GNU `L`，读取用 `path_bytes()` 原始字节再走统一 `FilenameDecoder`。
- ADR-012：`intoFolder` 落地为“解到 `<dest>/.ac-tmp-<pid>-<n>` → 单顶层目录则同盘 `rename` 提出 → 删临时目录”，零拷贝，避免“解压两次/先落地再搬”的中间态。
## 历史：M2b（ZIP 写入）已完成（会话 S2b，2026-12-14）
- 范围纪律：本次只做 M2b。`ac-cli` **未改**：`list` 可用，`extract/create/bench` 仍是 `Internal("not implemented")` + exit 2（M2c 统一打通 CLI）。
- 引擎新增 `formats/zip_write.rs`，并在 `lib.rs` 落地 §5.1 的 `create(req, ctx) -> CreateReport`，附带 `CreateRequest` / `CreateReport` / `Level`（与 `contract.ts` 的 `CompressArgs` 对齐：`inputs/destPath/format/level/password/encryptNames`）。
- 行为：目录输入带自身名字做根（`payload/**`）；空目录写目录条目；`.jpg/.png/...`（§5.4 清单）与 0 字节文件走 `Stored`；其余 Deflate `fast=1 / normal=6 / max=9`（§5.5）；`password` 非空 → WinZip **AES-256 AE-2**；创建时**一律 UTF-8 名字**（见偏差 2）；mtime 按 UTC→DOS 写入；写盘先写 `<dest>.<pid>.part` 再 `rename`，失败/取消删除半成品；取消在条目与 256 KiB 块之间检查。
- 测试：`crates/ac-engine/tests/zip_write.rs` **8 个全绿**（目录往返 SHA-256、智能 Stored、档位单调、AES-256 往返/错密码/缺密码、UTF-8 标志位、取消回滚、请求校验、SHA-256 自检）。工作区测试总数 = 50 + 8 = **58**。
- 生产代码仍 0 处 `unwrap()/expect()`、0 处真实 `unsafe`。

### M2b 验收证据（check.ps1 原文）
```
[1/5] fmt ... OK (0.6s)
[2/5] clippy ... OK (4.8s)
[3/5] test ... OK (64.3s)
[4/5] typecheck ... OK (3.1s)
[5/5] build ... OK (3.6s)
ALL 5 GATES PASSED (76.5s)
```
- `cargo test -p ac-engine --test zip_write`：8 passed / 0 failed。

### M2b 外部互通（`scripts/verify-zip-write.ps1`，原文摘录；体积随随机夹具每次不同）
```
[verify] Expand-Archive (Windows .NET, Explorer engine family)
  ok: Expand-Archive: 4 files + 4 dirs match (SHA-256)
[verify] python zipfile (independent implementation)
python zipfile: PASS (9 entries, 4 files, 4 dirs, CRC ok)
[verify] tar.exe (bsdtar/libarchive) listing
  ok: tar.exe listed 9 entries
[verify] WinRAR (C:\Program Files\WinRAR\WinRAR.exe)
  ok: WinRAR plain: 4 files + 4 dirs match (SHA-256)
  ok: WinRAR AES-256: 4 files + 4 dirs match (SHA-256)
  ok: WinRAR rejected the wrong password (exit 1), no files written
  ok: max level smaller than normal: 11801255 < 11801277 bytes
ZIP WRITE VERIFY: PASS
```
结论：本机**无 7-Zip**，改用同等强度的四个独立读者交叉验证：Windows `Expand-Archive`（.NET `System.IO.Compression`，资源管理器 ZIP 引擎族，用于代替“资源管理器打开”的手动确认）+ Python 标准库 `zipfile`（独立实现、逐条目 CRC、UTF-8 标志）+ `tar.exe`（libarchive）+ **WinRAR.exe**（真实第三方引擎，也是本机唯一能解 AES-256 ZIP 的工具）。AES-256 包能被 WinRAR 正确解出且错密码被拒绝；“资源管理器能打开”指未加密包（资源管理器原生不支持 AES ZIP，属系统限制，非本实现问题）。

### M2b 已验证外部 API（zip 9.9.0 写接口）
| 项目 | 结论 |
|:--|:--|
| 写入口 | `ZipWriter::new(W: Write + Seek)`；`start_file(name: S: ToString, options)` **存在**（内部转成 `options.name(name.as_bytes())` 再走 `start_file_with_options(options)`）；`add_directory(name, options)`；`finish() -> W`。 |
| `SimpleFileOptions` | `compression_method(CompressionMethod::{Stored,Deflated})`、`compression_level(Option<i64>)`、`last_modified_time(DateTime)`、`large_file(bool)`、`unix_permissions`、`name(&[u8])`。**`Stored` 时 `compression_level` 必须为 `None`**，否则 `UnsupportedArchive("Unsupported compression level")`。 |
| Deflate 档位 | `deflate` feature = `deflate-flate2-zlib-rs` + `deflate-zopfli`；级别 1..=9 走 `flate2`（`Compression::new(level)`），>9 才切 zopfli。故 1/6/9 与 §5.5 完全一致。 |
| AES 写 | `with_aes_encryption(AesMode::Aes256, &str)` 固定写 **AE-2**（extra field `0x9901`，CRC 写 0，真实大小放 extra field），`method = 99`。目录条目由 `add_directory` 强制 Stored + 不加密。 |
| UTF-8 标志 | `types.rs::initialize_local_block`：**仅当名字是合法 UTF-8 且非 ASCII** 时置 bit 11；ASCII 名字不置位。公开 API 无法强制置位（见偏差 2）。 |
| `DateTime` | `DateTime::from_date_and_time(y: u16, m: u8, d: u8, h: u8, mi: u8, s: u8) -> Result<DateTime, DateTimeRangeError>`，合法年 1980..=2107。 |
| 读回检查用 | `ZipFile::compression() -> CompressionMethod`（不是 `compression_method()`）、`name_raw()`、`header_start()`、`by_index_data()`、`compressed_size()`、`size()`。 |
| 压缩依赖 | 新增 `walkdir = "2"`（2.5.1，§3.1 允许清单，`follow_links(false)` + `sort_by_file_name()`）。无其他新依赖。 |

### M2b 接口与约定（M2c/M4 必读）
- `CreateRequest { inputs: Vec<PathBuf>, dest_path: PathBuf, format: FormatKind, level: Level, password: Option<String>, encrypt_names: bool }`（`Default` 已实现：zip/normal/不加密）。
- `CreateReport { output_path, entries, files, dirs, bytes_in, bytes_out, warnings }`：`entries = files + dirs`（含根目录条目），`bytes_in` 是输入文件字节数之和，`bytes_out` 是成品包大小。
- `create()` 按 `format` 分派；非 ZIP → `UnsupportedFormat("<fmt> writer is not implemented yet")`。
- ZIP 下 `encrypt_names = true` → `UnsupportedMethod("ZIP cannot encrypt file names; use 7z for that")`（文件名加密是 7z 能力）。
- 空 `password`（`Some("")`）按“不加密”处理。
- 输入根名取 `Path::file_name()`；多个输入同名 → `Io("invalid create request: duplicate entry name …")`；空输入 → `Io("invalid create request: no input paths")`。
- 目标已存在会被**覆盖**（`rename` 原子替换）；压缩接口没有 overwrite 策略（契约里 `CompressArgs` 也没有）。
- 进度：`bytes_total = bytes_in`，`current = 归档内条目名`，节流仍是 `ThrottledProgress`（≤20/s，`finish` 补发末条）。

### M2b 偏差 / 待确认
1. **无 7-Zip**：外部互通改用 `Expand-Archive` + Python `zipfile` + `bsdtar` + **WinRAR**（详见上文）。WinRAR 为 GUI 程序，脚本用 `Start-Process -WindowStyle Hidden -Wait -PassThru` 后台调用；错密码退出码实测 **1**（非 7-Zip 的 2）。
2. **ASCII 名字不写 UTF-8 标志位**：zip 9.9.0 只在“合法 UTF-8 且非 ASCII”时置 bit 11，无公开开关。ASCII 在 UTF-8/CP437 下字节相同，所有读者行为一致；非 ASCII 名字（中文等）**一律置位**。这是 §5.4“创建时一律写 UTF-8 标志”的落地近似，如需强制置位必须改 crate 或后处理字节流（不建议）。
3. **mtime 语义**：写入时把文件系统 mtime 当作 UTC 换算成 DOS 时间（与读取端一致）；跨时区会显示偏移 8h。解压端仍未回写 mtime（延续 M2a）。
4. **`walkdir` 是新依赖**：属 §3.1 清单内，未新增方案外依赖。
5. **符号链接输入/子项一律跳过**并写入 `CreateReport.warnings`（与解压端一致，禁止跟随链接出包）。
6. **文件名必须可转 UTF-8**：Windows 上极端情况（未配对代理项）返回 `Io("invalid create request: non-UTF-8 path …")`；ZIP 无通用无损方案，未做 CP437 回退写。
7. 单条 ≥4 GiB 时设 `large_file(true)`（ZIP64 本地头）；整体 >4 GiB 的中央目录 ZIP64 由 crate 自动处理，**未在本次实测**（夹具最大 11 MiB）。

### 下游必须知道的坑（M2b 追加）
- `Stored` 条目传 `compression_level(Some(_))` 会直接报错；智能 Stored 分支必须省略 level。
- `ZipWriter::start_file(name, options)` 的 `name: ToString` 会先 `to_string()` 再取字节；非 UTF-8 名字走 `start_file_with_options(options.name(&[u8]))`。
- crate 内部按文件名去重（`insert_file_data` 会报 `Duplicate filename`）；本实现提前用 `HashSet` 拒绝重复，避免落到 `Internal`。
- `write_all` 在 `ZipWriter` 上是 `io::Result`（`impl Write`），而 `start_file*/add_directory/finish` 是 `ZipResult`；两者用不同的错误映射（`map_io` / `map_write_error`）。
- `std::fs::rename` 在 Windows 上会替换已存在的目标文件；取消/失败时只删除 `.part` 临时文件。
- AES AE-2 的 CRC 恒为 0：别拿 CRC 判错密码，读端沿用 M2a 的“解码/HMAC 失败 → `WrongPassword`”。
- `Expand-Archive`（PS 5.1）能处理 UTF-8 标志的中文名与空目录条目；`tar.exe` 只用于列目录验证。

### ADR（M2b 追加）
- ADR-008：ZIP 写入用 `zip::write::{ZipWriter, SimpleFileOptions}` + `walkdir`，智能 Stored 用 §5.4 扩展名清单 + 0 字节规则；不引入压缩库之外的依赖。
- ADR-009：目标包先写 `<dest>.<pid>.part` 再 `rename`，保证失败/取消不留半成品（与 §5.3 #3 的回滚精神一致）。
- ADR-010：本机无 7-Zip，互通验收以 WinRAR + .NET `Expand-Archive` + Python `zipfile` + `bsdtar` 四路交叉代替；脚本 `scripts/verify-zip-write.ps1` 可复跑。
## 历史：M2a（ZIP 读取：list + extract）已完成（会话 S2a，2026-12-14）
- 范围纪律：本次只做 M2a。`ac-cli list <zip>` 已可用；`extract`/`create`/`bench` 仍是 `Internal("not implemented")` + exit 2。
- `ac-engine` 新增 `encoding`（文件名解码）、`formats::zip`（`ZipReader`），并在 `lib.rs` 落地 §5.1 核心接口：`Entry` / `TaskCtx` / `ArchiveReader` / `OpenOptions` / `ExtractRequest` / `ExtractReport` / `Overwrite` / `open()`。`open()` 按魔数分派，目前只认 ZIP，其余格式返回 `UnsupportedFormat`（M2b/M3 再接）。
- 测试：`crates/ac-engine/tests/zip_read.rs` **20 个全绿**（运行期自造夹具，无二进制入库）；`crates/ac-cli/tests/cli.rs` **4 个全绿**。工作区测试总数 = M1 的 26 + 20 + 4 = 50。
- 生产代码仍 0 处 `unwrap()/expect()`、0 处真实 `unsafe`（唯一 grep 命中是 `safe_path.rs` 文档注释里的 “no unsafe”）。

### M2a 验收证据（check.ps1 原文）
```
[1/5] fmt ... OK (1.3s)
[2/5] clippy ... OK (2.1s)
[3/5] test ... OK (199.9s)
[4/5] typecheck ... OK (20.3s)
[5/5] build ... OK (11.8s)
ALL 5 GATES PASSED (235.5s)
```
- `cargo test -p ac-engine --test zip_read`：20 passed / 0 failed。
- `cargo test -p ac-cli`：4 passed。
- 脚本夹具（`scripts/make-fixtures.py --out .tmp/fixtures/zip`）已用 `ac-cli list` 全量验证：plain 3 条；gbk/utf8 均显示 `中文.txt`；cp437 显示 `café.txt`；zipcrypto 标记 `encrypted`；corrupt/truncated 均报 `error[Corrupt]`。
- 额外端到端（临时 example，已删除）：Python 生成的 `zipcrypto.zip` 用密码 `secret` 解出 `"zipcrypto payload"`（report extracted=1, bytes_written=17），错密码报 `WrongPassword`；`gbk-name.zip` 列表为 `"中文.txt"`。

### M2a 已验证外部 API（zip 9.9.0，探针 `crates/ac-engine/examples/api_probe.rs`）
| crate | 版本 | 结论 |
|:--|:--|:--|
| zip | **9.9.0**（`=9.9.0` 精确锁定） | `default-features = false` 时实际 feature：`deflate` = `[deflate-zopfli, deflate-flate2-zlib-rs]`；**`deflate64` 是独立 feature**（不随 `deflate` 打开），`aes-crypto` 独立。故本项目开 `["deflate","deflate64","aes-crypto"]`。读到 deflate64 需显式开该 feature：与 §3.2 的“deflate（含 deflate64 解码）”意图一致，但 9.9.0 需拆开写。 |
| zip 读接口 | 9.9.0 | `ZipArchive::new(R)`（`R: Read+Seek`）、`len()`（**按文件名去重后**的数量）、`by_index(i)`、`by_index_decrypt(i, &[u8])`、`by_index_data(i)`（只读元数据，不需要解密）；`ZipFile/ZipFileEntry`：`name_raw() -> &[u8]`、`name() -> ZipResult<Cow<str>>`（内部=UTF-8 否则 CP437）、`enclosed_name()`、`encrypted()`、`size()`、`compressed_size()`、`is_dir()`、`is_symlink()`、`header_start() -> u64`、`last_modified() -> Option<DateTime>`，`DateTime` 可用 `let (datepart, timepart): (u16,u16) = dt.into()`。 |
| zip 错误 | 9.9.0 | `ZipError::{Io, InvalidArchive(Cow), UnsupportedArchive(&'static str), FileNotFound, InvalidPassword, CompressionMethodNotSupported(u16), DecompressedSizeLimitExceeded{size,limit}, DecompressedSizeUnknown}`，`#[non_exhaustive]`（匹配需 `_`）。无密码读加密条目 → `UnsupportedArchive(ZipError::PASSWORD_REQUIRED)`（常量字符串 `"Password required to decrypt file"`）；AES 错密码 → `InvalidPassword`。 |
| zip 写接口（仅测试造夹具） | 9.9.0 | `ZipWriter::new(W: Write+Seek)`；名称放在 options 里：`SimpleFileOptions::default().name(&[u8])` + `start_file_with_options(options)`（**没有** `(name, options)` 两参版本）；`with_aes_encryption(AesMode::Aes256, "pw")`；ZipCrypto 写只在 `zip::unstable::write::FileOptionsExt::with_deprecated_encryption(&[u8])`（因此 Cargo.toml 精确锁 `=9.9.0`）。 |
| encoding_rs | 0.8.44 | `Encoding::for_label(&[u8]) -> Option<&'static Encoding>`、`decode_without_bom_handling(&[u8]) -> (Cow<str>, bool /*had_errors*/)`。**不含 CP437** → 本项目自带 0x80..0xFF 码表（由 Python `cp437` codec 生成）。 |

### M2a 接口与约定（下游 M2b/M2c/M4 必读）
- `open(path, &OpenOptions) -> Box<dyn ArchiveReader>`；`OpenOptions { filename_encoding: Option<String> }`，标签支持 `utf-8`/`gbk`/`cp437`/`ibm437`/`437`/`dos` 及任意 WHATWG 标签；未知标签 → `UnsupportedMethod("unknown filename encoding: …")`。
- 编码回退链：UTF-8 标志位 → UTF-8（lossy）；无标志 → 严格 UTF-8 → 严格 GBK → CP437（永不失败）。CP437 表在 `encoding.rs`。
- `Entry.path` 已把 `\` 换成 `/`，**未做安全净化**（列表要如实显示，净化只在写盘时做）。
- `ExtractRequest { dest_dir, entries: Option<Vec<String>>, password, overwrite, limits }`（`entries` 为前缀匹配，`"dir"` 覆盖 `dir/**`）；`ExtractReport { extracted, skipped, bytes_written, warnings }`（目录不计入 `extracted`）。
- 写盘链路：`safe_join` → 跳过 symlink 条目 → `has_reparse_ancestor` 检查 → 父目录 `to_verbatim` + `create_dir_all` → `File::create(to_verbatim(..))`；失败时删除当前半成品文件（已测试）。
- 加密：无密码 → `PasswordRequired`（在创建文件**之前**判定，避免空文件）；密码错误：`InvalidPassword` 或读取期 CRC/解码失败（`io::ErrorKind::InvalidData/InvalidInput/UnexpectedEof`）→ 统一 `WrongPassword`。这就是 §5.4 要求的“以 CRC 失败为准”，`zipcrypto_checksum_failure_is_wrong_password_not_corrupt` 用 1/256 命中校验头的错密码做了回归测试。
- 进度：`ThrottledProgress` 每 256 KiB 采样一次，`finish` 补发最后一条（`bytes_total`=中央目录声明的解压总大小，未知则 0）。
- 磁盘预检只对“声明总大小已知”的 ZIP 做（`decompressed_size()`）；测试用 `limits.disk_reserve = 0` 避免沙箱磁盘余量影响。

### M2a 偏差 / 待确认
1. **环境无 7-Zip、无 pyzipper**：任务书说“两者都不可用则停下汇报”。为不缩水，`scripts/make-fixtures.py` 用 APPNOTE 算法**纯 Python 实现 ZipCrypto 写夹具**（脚本内自校验 + 引擎实解验证通过）；AES-256 夹具改由 `cargo test` 用 zip crate 写 API 生成。需你确认接受该替代。
2. `zip` 9.9.0 的 `deflate64` 是独立 feature（见上），已显式开启；`deflate` 还会拉入 `zopfli`（仅压缩用）。
3. workspace `rust-version` 1.88 → **1.89**（zip 9.9.0 MSRV），仍满足方案“Rust stable ≥ 1.88”。
4. `zip` 9.9.0 对**重复文件名会去重**（`archive.len()` 是去重后数量，`has_duplicate_names()` 可检测），因此列表/解压会少条目。属库行为，暂不处理，M2c 前需评估。
5. `Entry.mtime` 把 DOS 时间当 UTC 换算 Unix 秒（zip 无时区信息）；解压时**暂不回写**文件 mtime（std 无 set_file_times，后续里程碑决定是否引入）。
6. ZIP 的 symlink 条目一律跳过并写 warning（§5.3 “跳过符号链接”）；权限位/Unix mode 暂不应用。

### 下游必须知道的坑（M2a 追加）
- `ZipFile::flags()` 返回 `zip::format::flags::ZipFileFlags`，该类型在私有模块、**不可用**；UTF-8 标志位由引擎自己从本地头 `header_start + 6` 读 2 字节 LE（`ZipReader::read_flags`）。
- `zip` crate 的 `name()` 不认 GBK（UTF-8 失败直接 CP437），所以**绝不能**用 `name()` 做条目名，必须 `name_raw()` + 自己的回退链。
- 加密条目必须在**打开条目之后**再 `File::create`，否则错密码/损坏会留下 0 字节半成品（本次测试抓到并已修）。
- 造 ZipCrypto 夹具只能用 `zip::unstable::write::FileOptionsExt`，该 API 要求精确版本号钉死；升级 zip 前先跑 `examples/api_probe.rs`。
- `zip` 写出 AES 时 AE-2 会禁用 CRC，错密码由 verifier 报 `InvalidPassword`；ZipCrypto 没有可信校验，需读完整条目让 CRC 判错。

### ADR（追加）
- ADR-006：ZIP 读取用 `zip = "=9.9.0"`（`default-features=false` + `deflate,deflate64,aes-crypto`）；deflate64 单独开启。
- ADR-007：文件名解码不让 `zip` crate 代劳（它只认 UTF-8/CP437）；统一走 `ac-engine::encoding`，CP437 码表内置，不引入新依赖。

## 历史：M1 引擎核心已完成（会话 S1，2026-12-10）
- `ac-engine` 5 个地基模块落地并通过门禁：`error`（沿用）+ `safe_path` / `detect` / `limits` / `progress`。
- `scripts/check.ps1` 五关全绿（见下「M1 验收证据」），总 190.9s。
- 测试：ac-engine 共 26 个测试函数（lib 2 + detect 10 + limits 4 + progress 2 + safe_path 8）；safe_path 表驱动 32 条（≥30 要求；另含 2 条动态构造的 NameTooLong/PathTooLong 用例）。
- 生产代码 0 处 `unwrap()/expect()`，0 处真实 `unsafe`（唯一 grep 命中是 `safe_path.rs` 文档注释里的 “no unsafe” 字样）。
- 新增依赖均在 §3.1 白名单内、无方案外新增：`dunce = "1"`(1.0.5)、`flate2 = "1"`(1.1.11，gzip 头探测/测试造样本)、`fs4 = "1"`(1.1.1，磁盘余量)。

### M1 验收证据（check.ps1 原文）
```
[1/5] fmt ... OK (0.6s)
[2/5] clippy ... OK (51.1s)
[3/5] test ... OK (115.4s)
[4/5] typecheck ... OK (16.7s)
[5/5] build ... OK (7.1s)
ALL 5 GATES PASSED (190.9s)
```
- `cargo test -p ac-engine`：lib 2 / detect 10 / limits 4 / progress 2 / safe_path 8，全 passed。
- `cargo clippy -p ac-engine --all-targets -- -D warnings` 干净。

### M1 已验证外部 API（真实签名 / feature）
| crate | 版本 | 结论 |
|:--|:--|:--|
| fs4 | 1.1.1 | `fs4::available_space<P: AsRef<Path>>(path: P) -> std::io::Result<u64>`（`cfg(any(unix,windows))`；`default = ["sync"]`，Windows 底层 `windows-sys 0.101`）；同组还有 `free_space` / `total_space` / `statvfs` |
| flate2 | 1.1.11 | `flate2::read::GzDecoder::new(R)` + `Read`；`flate2::write::GzEncoder::new(Vec, Compression::default())`（默认纯 Rust miniz_oxide，无 C 依赖） |
| dunce | 1.0.5 | `dunce::simplified(&Path) -> &Path`（去 `\\?\` 前缀，给 UI） |

### M1 接口与约定（下游 M2 必读）
- `safe_path::safe_join(dest_root:&Path, entry_path:&str) -> Result<PathBuf, SkipReason>`：返回**已拼到 dest_root 下的完整路径**（保证以 dest_root 为前缀）；调用方需 `strip_prefix(dest_root)` 取相对段。
- `safe_path::safe_join_notifying(dest_root, entry_path, &dyn WarningSink) -> Option<PathBuf>`：Skip 时向 sink 报 **1 条** warning 并返回 None，**不中断**整包解压（对齐 §5.3“跳过该条目并记录 warnings”）。
- `SkipReason`：EmptyPath / AbsolutePath / DriveRelativePath / UncPath / ExtendedPrefix / ParentTraversal / EmptyName / NameTooLong / PathTooLong / ReparsePoint / EscapesRoot。
- `safe_path::to_verbatim(&Path)->PathBuf`：加 `\\?\` 前缀（幂等、非 Windows 原样），**留给 M2 写盘**；`to_simplified` 给 UI。
- `safe_path::has_reparse_ancestor(root, joined)->bool`：写前检查父链重解析点（junction/symlink），仅 std 安全 API（`MetadataExt::file_attributes() & 0x400`，无 unsafe）。
- `detect::sniff_bytes(&[u8])->Option<FormatKind>`（纯魔术号，gz→Gz）；`detect::detect_reader(&mut R)->io::Result<Option<FormatKind>>`（gz 解压前 512B 区分 TarGz/Gz）；`detect::detect_path(&Path)->Result<Option<FormatKind>,ArchiveError>`（内容优先于扩展名）。`TAR_MAGIC_OFFSET = 257`。
- `limits::Limits::default()`：MAX_ENTRIES=1_000_000 / WRITE_TOLERANCE_BYTES=16 / RATIO_LIMIT=1000 / RATIO_MIN_BYTES=1_000_000_000 / DISK_RESERVE_BYTES=1_000_000_000；方法 `check_entry_count/check_entry_write/check_ratio/ensure_disk_space`，另有 `limits::available_space(&Path)->Result<u64,ArchiveError>`。
- `progress::ThrottledProgress::{new,with_interval,emit,emit_at,finish}`：50ms 间隔（≤20/秒），`finish` 强制补发最后一条；`progress::CountingReader<R>{new,count,into_inner}` + `impl Read`。
- 核心类型：`FormatKind{Zip,SevenZ,Rar,Tar,Gz,TarGz}`、`Progress{bytes_done,bytes_total,current}`。`Entry`/`TaskCtx`/`ArchiveReader`/`open()`/`create()` 仍留待 M2。

### M1 偏差 / 待确认
1. `WRITE_TOLERANCE_BYTES=16`：为让“声明 10 / 实写 100”触发 LimitExceeded 而取很小；若 M2 格式有合法头部/填充差异需回调（届时说明理由）。
2. `safe_join` 把 `a:b`（单字母+冒号）判为盘符相对路径→Skip；`x.txt:stream`（冒号前非单字母）判为 ADS→替换 `_` 保留。属 Windows 语义区分，已由表测试固化。
3. limits 现为纯函数，尚未接入真实解压写循环（M2 接线）。
4. 本沙箱默认只读，写文件/编译需**提权**，网络也仅提权下可用；`.tools/env.ps1` 指向空的 `.tools/cargo-home`，本会话实际用 `CARGO_HOME=D:\software\rust\cargo`（含全部缓存 + 本次拉取的 fs4 1.1.1）跑门禁。新克隆/新沙箱首次需联网 `cargo fetch`。


> 每个会话结束必须更新本文件；下一个会话开工前必读。只保留最新状态，历史决策**追加不删**。

## 当前状态
- 已完成里程碑：**M0 / M1 / M2a / M2b / M2c / M3 / M4**。引擎支持 zip / tar / tar.gz / gz / 7z 的 list + extract + create，以及 RAR 的 list + extract（只读）。M4 门禁五关全绿见本文件顶部；`cargo test --workspace` 共 **124** 个测试全绿；RAR 内存验收 `scripts/verify-rar-memory.ps1` PASS。**下一步：M5（见 `docs/prompts/ready/`）**。
- 下方「历史：M0 时的状态」等小节是 M0 快照，仅供参考，不要当作当前状态。
- M0 时代的空窗验证（`pnpm tauri dev` 960×640 通过）与远端推送状态见下方历史小节；M1~M4 均**未提交**，工作区改动待用户决定何时 commit/push。
- 契约版本：`contract.ts` 已按 §6 落全量类型；M3 为 `CompressArgs` 追加可选 `solid`（7z only）；M4 未改前端契约。

## 历史：交接待办（M0，2026-12-10，已清空）
- **无。** 空窗已验证、代码已推送，M0 待办清空。
- 可选（非阻塞）：把提交身份从占位的 `zhongyuanyidiankeng <...@users.noreply.github.com>` 换成真实身份；历史已推送，非必须。

## 环境基线（2026-12-10 实测）
- Rust：rustc/cargo **1.100.1**，全部在 D 盘：`RUSTUP_HOME=D:\software\rust\rustup`、`CARGO_HOME=D:\software\rust\cargo`（`C:\Users\<u>\.cargo` / `.rustup` **均不存在**，无残留）。toolchain `stable-x86_64-pc-windows-msvc` 含 rustc/cargo/rustfmt/cargo-clippy，`rust-toolchain.toml` 覆盖生效，**不会触发下载**。
- ⚠️ 这两个变量**必须持久化**（用户级），否则新终端里 rustup 会回落到 `C:\Users\<u>\.rustup` 并报 `could not create home directory: 拒绝访问 (os error 5)`；同时 `%USERPROFILE%\...` PATH 里原本没有 `D:\software\rust\cargo\bin`。
- crates 镜像：`D:\software\rust\cargo\config.toml` 已用 rsproxy sparse（`replace-with = 'rsproxy-sparse'`）。rustup 分发镜像（`RUSTUP_DIST_SERVER`/`RUSTUP_UPDATE_ROOT`）可选，仅在 `rustup update` 时需要。
- MSVC：VS Community 2022 17.14.46 / MSVC 14.44.35207，`cl.exe`+`link.exe` 位于 `C:\Program Files\Microsoft Visual Studio\2022\Community\VC\Tools\MSVC\14.44.35207\bin\Hostx64\x64\`；**普通终端找不到 cl.exe 是正常的**，cargo 自行定位，无需 Developer PowerShell。
- WebView2 运行时：已安装。
- Node **v26.14.0** / pnpm **12.28.0**；pnpm store `D:\software\pnpm-store`；npm registry `https://registry.npmmirror.com`（`C:\Users\<u>\.npmrc`，cache 在 D 盘）。Node 25+ 已无 corepack 内置。
- **PowerShell 5.1，ExecutionPolicy Restricted**：一律 `powershell -NoProfile -ExecutionPolicy Bypass -File ...`。
- **PS 5.1 读无 BOM 的 UTF-8 `.ps1` 会按 GBK 解码**，含中文即解析失败 → 仓库内 `.ps1` 必须 **UTF-8 with BOM**。

## 历史：验收证据（M0，2026-12-10）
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
| clap | 4.6.10 | derive `Parser`/`Subcommand` + `ValueEnum`；M2c 起四个子命令全部真实实现，错误统一 `eprintln!("error[{code}]: {msg}")` + `exit(2)`，不 panic |
| vue | 3.5.47 | 组合式 API + `<script setup>` |
| vite | **8.4.2** | ⚠️ 底层已换 rolldown/oxc：`build.minify` 只接受 `boolean \| "oxc" \| "terser" \| "esbuild"`，写 `"esbuild"` 会加载 `vite:esbuild-transpile` 并要求**单独安装 esbuild**（未装 → `ERR_MODULE_NOT_FOUND: esbuild`）。本项目用 `minify: 'oxc'` |
| typescript | **5.9.3**（钉死） | ⚠️ TS 7.0.2 **不可用**：删除了 `./lib/tsc` 导出，vue-tsc 3.4.1 的 `resolveTscPath` 依赖它 → `ERR_PACKAGE_PATH_NOT_EXPORTED`。vue-tsc 最新仍 3.4.1（peer `typescript >=5.0.0`），故 TS 必须留 5.x |
| vue-tsc | 3.4.1 | `vue-tsc --noEmit -p tsconfig.json` 通过（typescript 5.9.3） |
| tailwindcss / @tailwindcss/vite | 4.3.5 | CSS-first：`@import 'tailwindcss';` + vite 插件，无 `tailwind.config.js` / postcss 链 |
| pinia / vue-router / vue-i18n | 4.1.0 / 5.6.1 / 11.4.27 | router 用 `createWebHashHistory()`；i18n `createI18n({ legacy:false, locale, fallbackLocale })` |
| lucide-vue-next | **1.0.0（deprecated）** | registry 上只有 1.0.0 且被标弃用；包本体可用（`dist/esm` 226 KB、1707 个 export、含 Home 等图标），M0 未引用 |
| @tauri-apps/cli | 2.13.0 | `pnpm tauri dev` 走项目内 CLI，**不需要** `cargo install tauri-cli` |

## 历史：与方案的偏差（M0 记录）/ 需人工确认
> 下列为 M0 时的记录；M2/M3 的新偏差见本文件顶部各里程碑小节。
1. **TypeScript 钉在 `~5.9`（5.9.3）而不是 7.x**：vue-tsc 3.4.1 与 TS7 不兼容（详见上表）。§3 只要求"TypeScript"，未锁大版本，属落地约束，非功能缩水。
2. **`vite.config.ts` 用 `minify: 'oxc'`**：Vite 8 默认压缩器已是 oxc；写 `'esbuild'` 需额外装 §3 之外的 `esbuild` 包，故不引入。
3. **`lucide-vue-next@1.0.0` 有 deprecation 提示**：registry 无其他版本可选，且 §3 只列包名；包本体功能完整，M0 未使用。若后续要换图标库属"新增依赖"，需用户确认。
4. **single-instance 无 capability 权限项**：`capabilities/default.json` 仅 `core:default` + `dialog:default` + `opener:default`；该插件在 Rust 侧注册，不暴露命令。**未加 `fs` 插件**（按铁律，文件 IO 全部走 Rust 命令）。
5. **tauri CLI 用项目内 `@tauri-apps/cli`**（devDependency），而非 `cargo install tauri-cli`。
6. **图标是脚本生成的占位图**（蓝底 AK，32/128/256 PNG + ICO），M7 打包前必须替换。
7. **`apps/desktop/src-tauri/gen/schemas/` 已 gitignore**：tauri-build 每次构建再生成，不入库。
8. §4 目录树外的最小补充：`src/i18n/index.ts`、`src/vite-env.d.ts`、`src-tauri/icons/`、根 `rust-toolchain.toml`、`scripts/check.ps1`。
9. ~~**没有任何解压逻辑**（M0 目标）~~ —— M2a/M2b/M2c 已实现 ZIP/TAR/GZ 的读、写与 CLI；仅 7Z/RAR 待 M3/M4。

## 下游必须知道的坑
- `.ps1` 必须 UTF-8 **BOM**（PS 5.1 按 GBK 解码无 BOM 文件）。
- `cargo fmt --all --check` 会跑 `cargo metadata`，**离线环境别指望它过**（依赖索引不可达）。沙箱内需 `CARGO_HOME` 指向已有缓存目录复用。
- Tailwind v4 CSS-first：不要引入 `tailwind.config.js` / postcss 三件套。
- vue-router 必须 hash 模式，否则 Tauri 自定义协议下刷新 404。
- 不要给 capabilities 加 `fs` 权限。
- 根 `Cargo.toml` 的 `[profile.release.package.*]` 四个热路径包（`miniz_oxide`/`zlib-rs`/`lzma-rust2`/`sevenz-rust2`）是 §3.3 占位；M3（S3）加入 `sevenz-rust2 0.28.0` 后 `lzma-rust2 0.26.1` 与 `sevenz-rust2` 已真实出现在依赖树里（`miniz_oxide`/`zlib-rs` 是否命中仍待 `cargo tree` 确认）。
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
- 引擎后端：`crates/ac-engine/src/formats/{zip,zip_write,tar,gz,sevenz,sevenz_write}.rs`；公共层 `plan.rs`（条目规划）/ `layout.rs`（intoFolder）/ `safe_path.rs` / `progress.rs` / `detect.rs` / `limits.rs` / `encoding.rs`
- CLI：`crates/ac-cli/src/main.rs`（list / extract / create / bench）
- 验收脚本：`scripts/check.ps1`（`-E2E` 六关）/ `scripts/e2e-m2.ps1` / `scripts/verify-tar-write.ps1` / `scripts/verify-tar-streaming.ps1` / M3 `scripts/verify-sevenz.ps1`；探针 `crates/ac-engine/examples/sevenz_probe.rs`


