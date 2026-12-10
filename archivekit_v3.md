# ArchiveKit 技术实施方案 v3（DeepSeek v4.1 Flash 执行版）

**目标平台**：Windows 10/11 x64 · **交付对象**：DeepSeek v4.1 Flash · **核心目标**：界面简洁大方、安装包小、启动快、解压缩效率高

---

## 1. 核心目标与工程指标

以下指标为实测校准前的目标值，M7 阶段通过基准测试最终定版：

| 维度        | 目标值                    | 核心实现手段                                                                                                    |
|:--------- |:---------------------- |:--------------------------------------------------------------------------------------------------------- |
| **安装包体积** | 12–20 MB（NSIS 安装包）     | Tauri 2 + 系统 WebView2（bootstrapper）、关闭未用 crate feature、`opt-level = "s"` + `lto = "fat"` + `strip = true` |
| **启动速度**  | 右键任务通常 1 秒内出进度小窗       | 右键静默任务在 Rust `setup()` 阶段**立刻起线程干活**，不等 WebView2 渲染完；前端轻量无重型依赖                                            |
| **解压缩效率** | 接近原生 7-Zip/WinRAR 单核吞吐 | 热路径 codec 单独 `opt-level = 3`、256 KiB 流式缓冲、已压缩媒体文件自动 `Stored`、`flate2` 优先启用 `zlib-rs`                      |
| **界面体验**  | 简洁、美观、大方、高对比度          | 56px 极简侧栏 + 大留白主区、Design Tokens、Reka UI 无障碍组件、虚拟滚动（10 万条目流畅）                                              |

---

## 2. 适配 DeepSeek v4.1 Flash 的执行原则

Flash 级模型响应快、成本低，但在**长上下文跨文件推理**和**冷门/新版 API 记忆**上容易出现幻觉。本方案通过以下 4 条硬约束保证其一次写对：

1. **三 Crate 极简架构**：仅保留 `ac-engine`、`ac-cli`、`apps/desktop`，大幅压缩单次任务需要读取的文件数。
2. **契约先行 + 前端 Mock**：`contract.ts` 作为唯一事实来源，引擎与 UI 解耦并行，避免模型同时改 Rust 和 TS 时顾此失彼。
3. **无头验证优先**：所有引擎能力先通过 `ac-cli` 和 `cargo test` 验证，不依赖启动 GUI 排查问题。
4. **小步里程碑 + 强门禁**：每个里程碑只聚焦单一职责，结束必须跑通 `scripts/check.ps1`；遇到新版 crate API 不确定时，强制先写最小可编译示例验证。

---

## 3. 技术栈与体积/性能配置

### 3.1 选型清单

| 层级             | 选型                                                                                                    | 关键约束                                                |
|:-------------- |:----------------------------------------------------------------------------------------------------- |:--------------------------------------------------- |
| **工具链**        | Rust stable ≥ 1.88、Node 20+、pnpm、MSVC Build Tools                                                     | 锁死 `Cargo.lock` 与 `pnpm-lock.yaml`，不随意升大版本          |
| **桌面壳**        | Tauri 2.x（`dialog`、`opener`、`single-instance`）                                                        | **严禁使用 Tauri v1 API**；不引入 `fs` 插件，所有文件 IO 走 Rust 命令 |
| **前端**         | Vue 3.5+ / TypeScript / Vite / Pinia / vue-router (hash) / vue-i18n                                   | 按需加载，避免引入重型 UI 框架                                   |
| **UI 与样式**     | Tailwind CSS v4 + CSS 变量、Reka UI、lucide-vue-next、`@tanstack/vue-virtual`                              | 零硬编码颜色，所有组件封装在 `components/ui/`                     |
| **引擎依赖**       | `zip`、`flate2`、`tar`、`sevenz-rust2`、`unrar`、`encoding_rs`、`walkdir`、`fs4`、`dunce`、`thiserror`、`serde` | 仅开启必要 features，减少 C 依赖与体积                           |
| **Windows 集成** | `winreg`（仅 `cfg(windows)`）、`clap`                                                                     | M7b（可选 Win11 新式菜单）再引入 `windows` crate               |

### 3.2 依赖裁剪规则（控制体积 + 提升速度）

* `zip`：`default-features = false`，仅开启 `deflate`（含 deflate64 解码）与 `aes-crypto`。不开启 `zstd`/`xz`/`ppmd`。
* `flate2`：优先使用 `zlib-rs`（纯 Rust 高性能实现，通常比默认 `miniz_oxide` 更快且无 C 依赖）；若与 `zip` 版本冲突则回退 `miniz_oxide`。
* `sevenz-rust2`：仅开启 `compress`、`aes256`（注意是带 `2` 的维护分支，**禁用**已停更的 `sevenz-rust`）。
* `unrar`：置于 feature `rar-unrar` 下（默认开启）。封装 RARLAB C++ 库，需 MSVC C++ 工具链，发布前需核对 license。

### 3.3 Release 编译优化（体积与速度兼顾）

在根目录 `Cargo.toml` 中配置：整体压体积，但把**压缩/解压热路径 crate 单独拉满 `opt-level = 3`**，同时保持 `panic = "unwind"` 防止坏包导致整个应用闪退：

```toml
[profile.release]
opt-level = "s"        # 整体控制二进制体积（M7 基准后在 "s" / 3 间微调）
lto = "fat"
codegen-units = 1
strip = true
# panic 保持默认 unwind，严禁改为 abort

# 热路径 codec 单独最高优化（具体包名以 cargo tree 为准）
[profile.release.package.miniz_oxide]
opt-level = 3
[profile.release.package.zlib-rs]
opt-level = 3
[profile.release.package.lzma-rust2]
opt-level = 3
[profile.release.package.sevenz-rust2]
opt-level = 3
```

---

## 4. 仓库结构

```text
archivekit/
├─ AGENTS.md                      # 给 DeepSeek v4.1 Flash 的硬性规则（见 §10）
├─ Cargo.toml                     # workspace: crates/*, apps/desktop/src-tauri
├─ crates/
│  ├─ ac-engine/                  # 核心引擎库
│  │  ├─ src/
│  │  │  ├─ lib.rs                # 统一入口 open() / create()
│  │  │  ├─ error.rs              # ArchiveError 错误枚举
│  │  │  ├─ detect.rs             # 魔数识别
│  │  │  ├─ safe_path.rs          # 路径安全净化与校验
│  │  │  ├─ limits.rs             # 防炸弹与磁盘空间限制
│  │  │  ├─ progress.rs           # 进度节流（≤20次/秒）与 CountingReader
│  │  │  └─ formats/{zip,tar,gz,sevenz,rar}.rs
│  │  └─ tests/                   # 集成测试 + fixtures/
│  └─ ac-cli/                     # list / extract / create / bench
├─ apps/desktop/
│  ├─ src/
│  │  ├─ api/{contract,tauri,mock}.ts
│  │  ├─ components/ui/           # Button, Dialog, Drawer, Progress, Toast...
│  │  ├─ views/{Home,Archive,Tasks,Settings,MiniProgress}.vue
│  │  ├─ stores/{tasks,archive,settings}.ts
│  │  ├─ styles/{tokens,base}.css
│  │  └─ i18n/{zh-CN,en}.ts
│  └─ src-tauri/
│     ├─ src/{main,commands,tasks,settings,shell_integration}.rs
│     ├─ capabilities/default.json
│     └─ tauri.conf.json
└─ scripts/{check.ps1,make-fixtures.py}
```

---

## 5. 引擎架构设计（`ac-engine`）

### 5.1 核心接口

```rust
pub enum FormatKind { Zip, SevenZ, Rar, Tar, Gz, TarGz }

pub struct Entry {
    pub path: String,             // 已净化，统一使用 / 分隔
    pub is_dir: bool,
    pub size: u64,
    pub packed_size: Option<u64>,
    pub mtime: Option<i64>,       // Unix 秒
    pub encrypted: bool,
}

pub struct Progress {
    pub bytes_done: u64,
    pub bytes_total: u64,
    pub current: Option<String>,
}

pub struct TaskCtx<'a> {
    pub cancel: &'a AtomicBool,
    pub on_progress: &'a (dyn Fn(Progress) + Sync), // 内部节流至 ≤20 次/秒
}

pub trait ArchiveReader: Send {
    fn list(&mut self) -> Result<Vec<Entry>, ArchiveError>;
    fn extract(&mut self, req: &ExtractRequest, ctx: &TaskCtx) -> Result<ExtractReport, ArchiveError>;
}

pub fn open(path: &Path, opts: &OpenOptions) -> Result<Box<dyn ArchiveReader>, ArchiveError>;
pub fn create(req: &CreateRequest, ctx: &TaskCtx) -> Result<CreateReport, ArchiveError>;
```

### 5.2 格式支持与魔数识别

按文件头魔数判断，不信任扩展名：

* **ZIP（含 ZIP64）**：`50 4B 03 04` 或空包 `50 4B 05 06`（读写，AES-256；ZipCrypto 仅读）。
* **7Z**：`37 7A BC AF 27 1C`（读写，LZMA2 + AES-256，可选加密文件名）。
* **RAR4 / RAR5**：`52 61 72 21 1A 07 00` / `52 61 72 21 1A 07 01 00`（仅读，支持密码，永不支持创建）。
* **GZ / TAR.GZ**：`1F 8B`，解压前 512 字节，偏移 257 为 `ustar` 判为 `TarGz`，否则 `Gz`（读写）。
* **TAR**：偏移 257 为 `ustar`（读写）。

### 5.3 安全层（M1 必须完成，所有写盘唯一出口）

1. **`safe_join(dest_root, entry_path)`**：
   * 拒绝绝对路径、盘符、UNC、`..`（净化前后各检一次）；违规条目跳过并记入 `warnings`，不中断任务。
   * 替换 Windows 非法字符及 `:`（防 NTFS ADS）为 `_`；去除段尾点与空格；保留设备名（`CON`、`PRN`、`AUX`、`NUL`、`COM1-9`、`LPT1-9`，含带扩展名形式）加前缀 `_`。
   * 逐段拼接后确认最终路径仍以 `dest_root` 为前缀；跳过符号链接与 junction，写入前确认父目录链无重解析点。
   * 超长路径加扩展长度前缀写盘，用 `dunce` 规范化输出给 UI。
2. **资源与炸弹防护（`limits.rs`）**：
   * 条目数上限 `1,000,000`。
   * 单条目实际写出字节超过头部声明大小（加容差）立即中止。
   * 压缩比 > 1000:1 且单条目 > 1 GB 时中止并报 `LimitExceeded`。
   * **磁盘空间检查**：对已知解压总大小的格式（ZIP/7Z/RAR），用 `fs4` 预检可用空间（保留 1 GB 余量）；对流式未知大小格式（GZ/TAR.GZ），采用尽力检查 + 写入时捕获 `DiskFull`。
3. **覆盖与回滚**：支持 `rename`（默认，生成 `name (1).ext`）/ `skip` / `overwrite`。取消或失败时仅删除当前未写完的半成品文件。

### 5.4 各格式实现与关键避坑点

* **ZIP**：
  * 使用 `BufReader<File>`（256 KiB）流式拷贝，不把整包读入内存。
  * **编码**：有 UTF-8 标志用 UTF-8；无标志时先试 UTF-8，失败依次试 GBK（`encoding_rs`）、CP437；支持 `OpenOptions.filename_encoding` 手动覆盖。创建时一律写 UTF-8 标志。
  * **智能存储**：对已压缩格式（`jpg/jpeg/png/webp/mp3/mp4/mkv/avi/mov/zip/7z/rar/gz/xz/bz2/zst/docx/xlsx/pptx/apk/jar`）自动使用 `Stored`，显著提升打包速度。
  * **密码校验**：ZipCrypto 校验头仅 1 字节，以 CRC 校验失败为准报 `WrongPassword`。
* **TAR / GZ / TAR.GZ**：
  * 进度通过 `CountingReader` 统计“已读压缩字节 / 压缩包大小”。
  * **避免双重解压**：当 `intoFolder == auto` 时，`.tar.gz` **不要**先全量扫描再解压，而是直接解到目标目录下的隐藏临时目录；解完后若发现仅有单个顶层文件夹，直接同盘符 `rename` 提出来（零拷贝），再删临时目录。
* **7Z（`sevenz-rust2`）**：
  * 创建默认 LZMA2 + 固实模式（提供开关）。
  * **密码错误映射**：当用户提供了密码，但底层解码器抛出 LZMA 解码错误或 CRC 校验错误时，统一映射为 `ArchiveError::WrongPassword`（而非 `Corrupt`）。
* **RAR（`UnrarBackend`）**：
  * 定义 `RarBackend` trait 隔离实现。
  * **防大文件 OOM**：不要用 `read_bytes()` 把大条目全读进内存；由引擎先对条目名做 `safe_join` 校验并建好父目录，再将**校验后的同盘符临时文件路径**传给 `unrar` 写盘，写完后 `rename` 到最终路径。

### 5.5 压缩档位与错误码

| 档位              | ZIP       | 7Z             | TAR.GZ |
|:--------------- |:--------- |:-------------- |:------ |
| 极速（`fast`）      | Deflate 1 | LZMA2 preset 1 | gzip 1 |
| 标准（`normal`，默认） | Deflate 6 | LZMA2 preset 5 | gzip 6 |
| 极限（`max`）       | Deflate 9 | LZMA2 preset 9 | gzip 9 |

**统一错误码**：`UnsupportedFormat`、`UnsupportedMethod`、`PasswordRequired`、`WrongPassword`、`Corrupt`、`LimitExceeded`、`DiskFull`、`PermissionDenied`、`Io`、`Cancelled`、`Internal`。

---

## 6. 前后端契约（`src/api/contract.ts`）

Rust 侧 DTO 统一使用 `#[serde(rename_all = "camelCase")]` 与下列类型严格对齐：

```ts
export type FormatKind = 'zip' | '7z' | 'rar' | 'tar' | 'gz' | 'tar.gz'
export type ErrorCode =
  | 'UnsupportedFormat' | 'UnsupportedMethod' | 'PasswordRequired' | 'WrongPassword'
  | 'Corrupt' | 'LimitExceeded' | 'DiskFull' | 'PermissionDenied' | 'Io' | 'Cancelled' | 'Internal'

export interface EntryDto {
  path: string; isDir: boolean; size: number; packedSize: number | null
  mtime: number | null; encrypted: boolean
}
export interface ArchiveInfo {
  path: string; format: FormatKind; sizeOnDisk: number
  entryCount: number; totalSize: number; encrypted: boolean; entries: EntryDto[]
}

export type Overwrite = 'rename' | 'skip' | 'overwrite'
export type IntoFolder = 'auto' | 'always' | 'never'
export type Level = 'fast' | 'normal' | 'max'

export interface ExtractArgs {
  archivePath: string; destDir: string; entries?: string[]; password?: string
  overwrite: Overwrite; intoFolder: IntoFolder; filenameEncoding?: string
}
export interface CompressArgs {
  inputs: string[]; destPath: string; format: 'zip' | '7z' | 'tar.gz'
  level: Level; password?: string; encryptNames?: boolean
}

export type TaskEvent =
  | { type: 'queued'; taskId: string }
  | { type: 'started'; taskId: string; kind: 'extract' | 'compress'; title: string }
  | { type: 'progress'; taskId: string; bytesDone: number; bytesTotal: number; current?: string; speedBps: number; etaSec: number | null }
  | { type: 'needPassword'; taskId: string; wrong: boolean }
  | { type: 'done'; taskId: string; outputPath: string; warnings: string[] }
  | { type: 'failed'; taskId: string; code: ErrorCode; message: string }
  | { type: 'cancelled'; taskId: string }

export interface Settings {
  extractTarget: 'besideArchive' | 'custom'; customDir: string
  intoFolder: IntoFolder; overwrite: Overwrite; openFolderAfter: boolean
  theme: 'system' | 'light' | 'dark'; language: 'zh-CN' | 'en'
  shellMenu: boolean; autoCloseMini: boolean; recent: string[]
}
```

**Tauri Commands**：`open_archive`、`start_extract`（带 `Channel<TaskEvent>`）、`start_compress`（带 `Channel<TaskEvent>`）、`cancel_task`、`get_settings`、`set_settings`、`launch_args`、`set_shell_menu`、`attach_active_task`（供右键进度小窗挂载后订阅已在跑的任务）。

---

## 7. 桌面后端与极速启动设计（`src-tauri`）

### 7.1 任务调度与稳定性

* `TaskManager` 维护 `Mutex<HashMap<TaskId, Arc<AtomicBool>>>`，单任务队列（并发 1，避免机械盘/SSD 随机 IO 争抢）。
* 每个任务独立 `std::thread`，入口用 `std::panic::catch_unwind` 包裹，panic 转为 `Internal` 错误。
* 后端用 1 秒滑动窗口计算 `speedBps` 与 `etaSec`。

### 7.2 右键静默任务的极速冷启动策略

* 当进程通过 `--extract-here` / `--extract-folder` / `--compress-quick` 启动时：
  1. 在 Rust `setup()` 中**直接解析参数并立即启动后台解压/压缩线程**，不等待前端 WebView2 加载完毕。
  2. 只创建轻量 `MiniProgress` 窗口（420×180，不可缩放，居中），不显示主窗口。
  3. 前端 `MiniProgress.vue` 挂载后调用 `attach_active_task` 接管进度流，用户看到窗口时进度条已在推进。

### 7.3 Windows 经典右键菜单（M7）

* 注册路径（免管理员权限，仅 `HKCU`）：
  * `HKCU\Software\Classes\SystemFileAssociations\.{zip,7z,rar,tar,gz,tgz}\shell\ArchiveKit`
  * `HKCU\Software\Classes\*\shell\ArchiveKit`
  * `HKCU\Software\Classes\Directory\shell\ArchiveKit`
* **菜单项**：
  * 压缩包：用 ArchiveKit 打开 / 解压到此处（`auto`）/ 解压到“名称/”（`always`）/ 解压到…
  * 任意文件/文件夹：添加到压缩包… / 压缩为 `名称.zip` / 压缩为 `名称.7z`
* **多选聚合**：经 `tauri-plugin-single-instance` 将后续进程参数转给主实例；`--compress-*` 请求等待 **400 ms** 合并为同一任务；解压请求各自独立。
* **系统限制说明**：Windows Explorer 对经典静态菜单默认有 **15 个文件**的多选上限（超过时系统隐藏菜单），属于系统机制，**严禁修改全局注册表 `MultipleInvokePromptMinimum`**，在文档中引导用户拖入主窗口即可。
* **安装与卸载**：NSIS 钩子 `NSIS_HOOK_POSTINSTALL` 调 `--register-shell`，`NSIS_HOOK_PREUNINSTALL` 调 `--unregister-shell`。

---

## 8. UI 设计规范（简洁、美观、大方）

### 8.1 视觉基调与 Design Tokens

* 风格：克制、现代、高留白。**不用渐变、不用毛玻璃**，靠三层背景色（`--bg` → `--surface` → `--surface-2`）和精细边框建立层次。
* 字号：正文 `14px`、次要 `12px`、标题 `20px / 600`，行高 `1.5`。所有数字（进度、大小、速度）强制 `font-variant-numeric: tabular-nums` 防抖动。
* 动效：`150–200ms`，仅动画 `opacity` 和 `transform`。

```css
/* apps/desktop/src/styles/tokens.css */
:root {
  --bg: #F7F8FA;  --surface: #FFFFFF;  --surface-2: #F1F3F6;  --border: #E6E8EC;
  --text: #111827;  --text-2: #6B7280;  --text-3: #9CA3AF;
  --accent: #4F6BF6;  --accent-soft: rgba(79,107,246,.10);  --on-accent: #FFFFFF;
  --success: #30A46C;  --warning: #F5A524;  --danger: #E5484D;
  --radius-lg: 16px;  --radius: 12px;  --radius-sm: 8px;
  --shadow: 0 1px 2px rgba(16,24,40,.06), 0 8px 24px rgba(16,24,40,.06);
  --font: 'Segoe UI Variable Text', 'Microsoft YaHei UI', system-ui, sans-serif;
  --ease: cubic-bezier(.2,.8,.2,1);
}
:root[data-theme='dark'] {
  --bg: #0F1115;  --surface: #171A21;  --surface-2: #1E222B;  --border: #2A2F3A;
  --text: #E8EAF0;  --text-2: #9AA3B2;  --text-3: #6B7383;
  --accent: #7C8CFF;  --accent-soft: rgba(124,140,255,.14);  --on-accent: #0F1115;
  --shadow: 0 1px 2px rgba(0,0,0,.4), 0 8px 24px rgba(0,0,0,.35);
}
```

### 8.2 页面布局

* **框架**：默认 `960×640`（最小 `720×480`），保留 Windows 原生标题栏（保证 Win11 贴靠布局可用）。左侧 `56px` 图标导航栏（首页 / 任务 / 设置），右侧主内容区最大宽度 `880px` 居中。
* **首页（Home）**：大面积虚线圆角拖放区（自动按魔数分流：压缩包进浏览视图，普通文件进新建压缩抽屉）+ 最近打开列表（最多 8 条）。
* **压缩包视图（Archive）**：顶部格式徽章 + 搜索框（150ms 防抖）+ 面包屑 + 主按钮“解压全部”（弹出轻量 Popover）；主体用 `@tanstack/vue-virtual` 虚拟滚动（行高 36px）；疑似乱码时顶部出现“切换编码”提示条。
* **新建压缩（右侧 Drawer，420px）**：文件 Chips（超过 6 个折叠为 `+N`）+ 格式/档位分段控件 + 密码框（7Z 时联动“加密文件名”开关）。
* **任务页（Tasks）**：简洁卡片，6px 圆角进度条、实时速度与剩余时间；完成后显示“打开文件夹”。
* **右键进度小窗（MiniProgress）**：`420×180` 独立小窗，仅展示单张任务卡片；完成后若开启“自动关闭”则 2 秒后关闭，出错或需密码时保持打开。

---

## 9. 分阶段里程碑（Flash 模型友好拆解）

每个里程碑结束必须通过 `scripts/check.ps1`：`cargo fmt --check`、`cargo clippy --workspace -- -D warnings`、`cargo test --workspace`、`pnpm typecheck`、`pnpm build`。

| 阶段                    | 核心内容                                                                          | 验收标准（DoD）                                                  |
|:--------------------- |:----------------------------------------------------------------------------- |:---------------------------------------------------------- |
| **M0 脚手架**            | Workspace、`ac-engine` 空壳、`ac-cli`、Tauri 2 + Vue 3 模板、`check.ps1`、`AGENTS.md`  | `pnpm tauri dev` 打开空窗；`check.ps1` 全绿                       |
| **M1 引擎核心**           | `error`、`detect`、`safe_path`、`limits`、`progress`                              | `safe_path` 表驱动测试 ≥30 条（穿越/盘符/保留名/ADS/超长路径）；`detect` 全夹具通过 |
| **M2 ZIP / TAR / GZ** | 读写、`Stored` 智能跳压、GBK 编码、加密 ZIP、`.tar.gz` 临时目录防双解压、`ac-cli`                    | 往返测试目录哈希一致；坏包不 panic；7-Zip 与资源管理器可正常打开产出包                  |
| **M3 7Z**             | `sevenz-rust2` 读写、LZMA2、AES、`WrongPassword` 错误映射                              | 与 7-Zip 双向互通；输错密码稳定返回 `WrongPassword`                      |
| **M4 RAR**            | `RarBackend` + `UnrarBackend`（安全路径 + 临时文件写盘防 OOM）                             | RAR4/RAR5/加密/固实样本全部通过；大文件无明显内存暴涨                           |
| **M5 主窗口后端**          | `contract.ts` 全部命令、`TaskManager`、Tauri `Channel`、`settings`、`single-instance` | 关闭 mock 后，主窗口可完整完成一次解压与一次压缩                                |
| **M6 前端 UI**          | `components/ui/`、4 个主页面、浅/深主题、i18n（先 `zh-CN`）                                 | 720×480 无横向滚动；mock 10 万条目滚动流畅；零硬编码颜色                       |
| **M7 Windows 集成与发布**  | 右键进度小窗（Rust `setup()` 抢跑）、经典右键菜单、NSIS 打包、体积与速度基准                              | 安装包 ≤20 MB；Win10/11 右键验收清单全过；卸载无注册表残留；基准报告入库               |
| **M7b（可选）**           | `ac-shell`（Win11 `IExplorerCommand` 新式菜单 + 稀疏包签名）                             | 需先具备代码签名证书；`unsafe` 仅限 `ac-shell` 且人工审阅                    |
| **M8（后续）**            | ZIP 并行解压、BZIP2/XZ/ZSTD、冲突逐个询问、纯 Rust RAR 替换                                   | 单独立项                                                       |

> **并行建议**：M1–M4（纯 Rust 引擎）与 M6（基于 `mock.ts` 的纯前端 UI）可完全并行开发，最后在 M5 合龙。

---

# 