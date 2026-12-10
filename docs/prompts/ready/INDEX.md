# 直接粘贴版｜会话提示词总目录

## 怎么用（三步）
1. 新开一个会话（新开对话，不要复用旧上下文）。
2. 按下面顺序表找到该会话对应的**单个文件**，整份复制、整份粘贴发送。
3. 会话结束时它会更新 `docs/HANDOFF.md`；下一个会话直接粘下一个文件即可。

> 每份文件都已内联通用规则（铁律 + 收尾动作），**不需要**再粘 `00-common.md`。
> `ALL-SESSIONS.md` 只是全量合集，供阅读/打印/搜索用 —— 实际粘贴请用单文件，避免粘错段。

## 顺序表
| 顺序 | 粘贴这个文件 | 做什么 | 前置会话 |
|:--:|:--|:--|:--|
| 1 | `S0-M0.md` | 环境自检 + workspace + 空壳 + `check.ps1` | — |
| 2 | `S1-M1.md` | error / detect / safe_path / limits / progress | S0 |
| 3 | `S2a-M2a.md` | ZIP 读取（编码回退、加密、坏包） | S1 |
| 4 | `S2b-M2b.md` | ZIP 写入（智能 Stored、加密写） | S2a |
| 5 | `S2c-M2c.md` | TAR / GZ / TAR.GZ + ac-cli 打通 | S2b |
| 6 | `S3-M3.md` | 7Z 读写 | S2c |
| 7 | `S4-M4.md` | RAR 只读（需你先提供 4 个样本） | S3 |
| 8 | `S5a-M6a.md` | UI 组件库 + tokens + 主题 | S0（可与 2–7 并行） |
| 9 | `S5b-M6b.md` | 四个主页面 + store + i18n | S5a |
| 10 | `S5c-M6c.md` | 虚拟滚动 / 搜索 / 窄屏验收 | S5b |
| 11 | `S6-M5.md` | 后端合龙：全部命令 + TaskManager | S1–S4 + S5b |
| 12 | `S7a-M7-1.md` | 右键抢跑 + MiniProgress 小窗 | S6 |
| 13 | `S7b-M7-2.md` | 经典右键菜单（HKCU / winreg） | S7a |
| 14 | `S7c-M7-3.md` | NSIS 打包 + 体积与速度基准 | S7b |
| 15 | `S8-M7b.md` | （可选）Win11 IExplorerCommand，无签名证书则跳过 | S7c |
| 16 | `S9-M8.md` | 后续增强 backlog，暂不排期 | — |

## 需要你亲自准备的东西（会阻塞对应会话）
- **S4（M4 RAR）**：`crates/ac-engine/tests/fixtures/rar/` 下 4 个样本 `rar4.rar`、`rar5.rar`、`encrypted.rar`（给出密码）、`solid.rar`。RAR 无法由程序生成。
- **S2a / S3（ZIP 加密、7Z 互通夹具）**：本机需要有 `7z.exe`（7-Zip），或用 `pyzipper`/`py7zr`。缺失时对应会话会停下询问你。
- **S8（M7b）**：代码签名证书。没有就直接跳过，不要开这个会话。

## 想改规则怎么办
1. 改 `docs/prompts/00-common.md`（通用规则）或 `docs/prompts/Mx.md`（某阶段任务书）。
2. 重跑：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/gen-prompts.ps1`
3. `ready/` 下 16 份文件会自动重建。

## 三个纪律（跨会话）
1. **契约冻结**：`contract.ts` 在 M0 落类型、M5 定稿 v1；之后改字段必须同批改 Rust DTO + `mock.ts` + `tauri.ts`，并在 HANDOFF 记 ADR。
2. **不并行改同一文件**：引擎会话只碰 `crates/`，UI 会话只碰 `apps/desktop/src/`，M5 之后才碰 `src-tauri/src/`。
3. **API 必先验证**：`zip` / `sevenz-rust2` / `unrar` / `tauri` v2 先写最小示例跑通，把版本与签名写进 HANDOFF。