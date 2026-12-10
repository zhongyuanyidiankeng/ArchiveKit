# ArchiveKit 分阶段提示词（跨会话接续包）

一份 `archivekit_v3.md` + 一份 `AGENTS.md`，拆成 10 个“一次会话只干一件事”的提示词。

## 怎么用
1. 新开一个会话，第一句发：
   `先读 AGENTS.md、archivekit_v3.md 的 <章节>、docs/HANDOFF.md、docs/prompts/<Mx>.md，然后执行 <Mx>。`
   （模型不主动读文件时，把 `00-common.md` + `<Mx>.md` 全文贴进去，效果一样。）
2. 会话结束，要求它更新 `docs/HANDOFF.md` 再停。
3. 下一个会话开工前先看 `docs/HANDOFF.md`，确认“下游必须知道的坑”。

## 会话排期（一个文件 = 一个会话）
| 会话 | 提示词文件 | 内容 | 依赖 | 可并行 |
|:--|:--|:--|:--|:--|
| S0 | `M0.md` | 环境、workspace、空壳、check.ps1 | — | — |
| S1 | `M1.md` | error/detect/safe_path/limits/progress | S0 | 与 S5 并行 |
| S2a | `M2.md` §M2a | ZIP 读（编码/加密/坏包） | S1 | 与 S5 并行 |
| S2b | `M2.md` §M2b | ZIP 写（智能 Stored/加密写） | S2a | 与 S5 并行 |
| S2c | `M2.md` §M2c | TAR/GZ/TAR.GZ + ac-cli 打通 | S2b | 与 S5 并行 |
| S3 | `M3.md` | 7Z 读写 | S2c | 与 S5 并行 |
| S4 | `M4.md` | RAR 只读 | S3 | 与 S5 并行 |
| S5a | `M6.md` §M6a | ui 组件库 + tokens + 主题 | S0 契约 | 与 S1–S4 并行 |
| S5b | `M6.md` §M6b | 4 个主页面 + store + i18n | S5a | 与 S1–S4 并行 |
| S5c | `M6.md` §M6c | 虚拟滚动/搜索/窄屏验收 | S5b | — |
| S6 | `M5.md` | 合龙：全部命令 + TaskManager | S1–S4, S5b | — |
| S7a | `M7.md` §M7-1 | 右键抢跑 + MiniProgress 小窗 | S6 | — |
| S7b | `M7.md` §M7-2 | 经典右键菜单（winreg/HKCU） | S7a | — |
| S7c | `M7.md` §M7-3 | NSIS 打包 + 体积/速度基准 | S7b | — |
| S8 | `M7b.md` | （可选）Win11 IExplorerCommand | S7c + 签名证书 | — |
| S9 | `M8.md` | 后续增强（单独立项） | — | — |

## 三条跨会话纪律
1. **契约冻结**：`contract.ts` 在 M0 落类型、M5 定稿 v1。之后任何字段改动必须在同一提交里同时改 Rust DTO（serde camelCase）、`mock.ts`、`tauri.ts`，并在 HANDOFF 记一条 ADR。
2. **不并行改同一文件**：引擎会话只碰 `crates/`，UI 会话只碰 `apps/desktop/src/`，M5 之后才允许碰 `src-tauri/src/`。
3. **API 必先验证**：`zip` / `sevenz-rust2` / `unrar` / `tauri` v2 任何调用，先在 `crates/ac-engine/examples/api_probe.rs`（或临时 example / 前端 `src/probe.ts`）写出可编译最小片段，把“版本 + 真实签名”写进 HANDOFF，再改正式代码。
---

## 已组装好的「直接粘贴版」
不想自己拼通用头的话，用 `docs/prompts/ready/INDEX.md`：每个会话一个文件，整份复制粘贴即可。
重建命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/gen-prompts.ps1`
