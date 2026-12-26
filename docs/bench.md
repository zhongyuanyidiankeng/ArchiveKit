# ArchiveKit 发布与性能基准

## S7c 发布体积与单核吞吐

2026-12-26，Windows 11 专业工作站版 x64（10.0.26300.10251），Intel Core i5-1240P。当前用户 NSIS 安装包 **2.58 MB**，通过 20 MB 上限。7Z 解压中位吞吐为 7-Zip 的 **78.77%**。进度小窗三组中位数均超过 1 秒。

### Release 体积

三个 Rust 包和 Tauri 均为 0.1.0。保留 `opt-level = "s"`、`lto = "fat"`、`strip = true`、`codegen-units = 1`，热路径按工作区配置单独优化。保留默认功能与 panic unwind。

| 产物 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `target/release/archivekit-desktop.exe` | 8,834,560 | `82BD9C22AB9D05F625B59166CE6FCC1BAC0417DBC04832F95CBBE52211AB72C4` |
| `target/release/ac-cli.exe` | 2,250,240 | `D442BB8951C8AB843BA4B623027CC6E26347600C3F4FC79D6DF7C296E785991E` |
| `target/release/bundle/nsis/ArchiveKit_0.1.0_x64-setup.exe` | 2,584,264 | `7C51D9EBD83F578A34D6D0A802023794A8C4DBA21C85EF6237152900E34215B2` |

桌面 EXE 为 x64，检出 23 个 Vite JS/CSS 文件名和两个菜单管理参数。20,000,000 字节上限只用于安装包。此包未签名，按当前用户安装，使用 WebView2 `downloadBootstrapper`，缺少 WebView2 时安装需联网。两次临时安装的 EXE 哈希均与表中一致，安装与卸载结果见 [Windows 验收清单](acceptance-win.md)。

缓存的 NSIS 3.11 在 `/VERSION` 即报 `Illegal System DLL Relocation`。使用 Tauri CLI 2.13.0 的 `bundle.useLocalToolsDir`，由 CLI 在 `target/.tauri` 获取并校验 NSIS 3.13、nsis_tauri_utils 0.6.1。打包时禁用二进制补丁以便对照已测的 Release 程序。

### 1 GB 单核对照

2026-12-26 使用官方 7-Zip Extra 26.06 的 x64 `7za.exe`，系统无需安装 7-Zip。`7z2606-extra.7z` 的 SHA-256 与发布资产摘要一致，为 `396C180F12D2247C24B0B1FCD482C6FC2A2700F61211FFEDE1061DD971F5E104`。下表取同轮各三次的中位数，单位 MB/s，按未压缩原文的十进制字节数计算。[原始 CSV](bench-codecs-20261226.csv) 中 18/18 项原文校验一致。

| 操作 | ArchiveKit 0.1.0 | 7-Zip 26.06 x64 |
| --- | ---: | ---: |
| ZIP 压缩 | 136.93 | 28.07 |
| ZIP 解压 | 579.25 | 428.75 |
| 7Z 解压 | 156.64 | 198.85 |

- 夹具为 1,000,000,000 字节单文件，每个 1 MB 块由 125,000 字节伪随机数据和重复日志组成，`System.Random(42)`，原文 SHA-256 为 `CDE158FDFDB239EECDD29F2A96F97AF8DFCC4B51A06C8FF1859B500A2E8E606F`。
- 解压共用 ArchiveKit 生成的 ZIP（Normal，Deflate 6，132,793,809 字节）和 7Z（Fast，LZMA2 1，126,205,060 字节）。压缩均用常规档。ArchiveKit 的 ZIP 为 132,793,809 字节，7-Zip 的 ZIP（`-mx=5`）为 128,540,570 字节，后者小 4,253,239 字节。该样本上 ArchiveKit 的 ZIP 吞吐更高，压缩率略低。
- 父进程在创建子进程前设置单逻辑处理器亲和性，掩码为 1。7-Zip 另传 `-mmt=1`。每轮交换先后顺序。计时含进程启动和文件读写，排除造数、准备归档和校验，未清系统文件缓存。压缩结果经 .NET ZIP 读回，解压结果直接对文件校验。仅代表这一份样本和当时系统负载。
- 独立互通测试使用 8,192 字节二进制样本和含中文、空格的文件名。普通 ZIP、AES-256 ZIP、普通 7Z、加密文件名的 7Z 均通过双向读写。7-Zip 对 ArchiveKit 产物执行 `t` 与 `x -so`，ArchiveKit 对 7-Zip 产物执行 `extract`，两边均逐字节比对。

#### 2026-12-18 补充对照

当时没有可用的 7-Zip。下表保留同一夹具与 Bandizip 7.38 Beta x64 的[历史结果](bench-codecs-20261218.csv)，18/18 项校验一致。Bandizip `-l:5` 的 ZIP 为 128,660,838 字节。两天的负载不同，跨表比较会引入偏差。

| 操作 | ArchiveKit 0.1.0 | Bandizip 7.38 Beta x64 |
| --- | ---: | ---: |
| ZIP 压缩 | 214.22 | 105.72 |
| ZIP 解压 | 1,375.62 | 473.78 |
| 7Z 解压 | 220.91 | 184.13 |

### 复测命令

在仓库根目录执行，使用真实后端，确保未设置 `VITE_USE_MOCK=true`。把 `$seven` 指向已校验的 `7za.exe` 或 `7z.exe`。正式测试在 `.tmp/codecs-<GUID>` 隔离，成功后保留 `results.csv`。可另传 `-Bandizip D:/software/Bandizip/bz.exe` 进行补充对照。

```powershell
$seven = '.tmp/7z2606-extra/x64/7za.exe'
cargo build --offline --locked --release -p ac-cli
pnpm.cmd --dir apps/desktop tauri build --ci --no-bundle -- --locked
New-Item -ItemType Directory -Force -Path .tmp | Out-Null
'{"bundle":{"useLocalToolsDir":true}}' | Set-Content -LiteralPath .tmp/m7c-tools.json -Encoding ASCII
$tools = (Resolve-Path -LiteralPath .tmp/m7c-tools.json).Path
pnpm.cmd --dir apps/desktop tauri bundle --ci --bundles nsis --config $tools --no-binary-patching
node scripts/verify-m7c.mjs --installer --smoke --sevenzip $seven
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bench-codecs.ps1 -SevenZip $seven -Runs 3
```

## S7a 进度小窗

### 2026-12-26 真实 WebView2 首帧

目标为通常 1 秒内出现可见进度小窗。Release 版正式测量 15 次，均成功退出且内容校验通过，**0/15 在 1 秒内达到首帧条件**。首次单独探测 `extract-here` 为 4,523 ms，标为 `probe`，未计入下表。[逐次记录](bench-mini-20261226.csv) 保留完整 16 次数据。

| 操作 | 次数 | 最短 ms | 中位数 ms | 最长 ms |
| --- | ---: | ---: | ---: | ---: |
| 解压到此处 | 5 | 1,563 | 1,607 | 2,739 |
| 解压到同名文件夹 | 5 | 1,384 | 1,631 | 2,208 |
| 快速压缩 ZIP | 5 | 1,411 | 1,463 | 1,542 |

### 2026-12-18 无界面检查

| 检查 | 结果 |
| --- | --- |
| 4 MiB 确定性样本、ZIP 写入和读回 | `-PrepareOnly` 通过，SHA-256 为 `DEFA1DA56D31B7522F21591A1FA8821CDBB1261581092020CC38DEEE792F00EB` |
| 无窗口抢跑 | 后端在未创建 WebView 的测试中完成快速压缩、解压与密码重试 |
| 启动分流及订阅 | Tauri MockRuntime 下调用生产 dispatch，仅创建 mini，通过 attach_active_task 收到 queued、started、failed，随后普通启动创建 main |

### 复测方法

在可交互的 Windows 桌面中关闭已有 ArchiveKit 实例，开启小窗自动关闭，关闭解压后打开文件夹。先完成上面的 Release 构建。

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bench-mini.ps1 -Profile release -Action extract-here -Runs 5
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bench-mini.ps1 -Profile release -Action extract-folder -Runs 5
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/bench-mini.ps1 -Profile release -Action compress-quick -Runs 5
```

每轮起一个新进程，不清系统文件缓存。脚本在 `Start-Process` 前启动计时。页面收到正数的进度或成功终态后，等待两次 requestAnimationFrame，并检查页面可见性。仅在基准环境变量开启时，Rust 会把小窗标题改为 `ArchiveKit [mini-frame]`。脚本每 10 ms 检查可见主窗口句柄和标题。结果涵盖进程启动、WebView2 初始化、事件订阅、绘制等待和轮询，属于可见进度首帧的近似上界。短任务可能首帧已完成。压缩还包含 400 ms 多选合并等待。

脚本在 `.tmp/mini-<GUID>` 下隔离每次运行的输入和输出，校验 SHA-256 后生成 timings.csv 和中位数。超时、窗口不可见、配置禁用自动关闭或内容不符都会中止，保留样本。仅验证样本时使用 `-PrepareOnly`，不会启动 GUI。
