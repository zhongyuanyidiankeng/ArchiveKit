# M7b（可选）Win11 新式右键菜单 ac-shell（会话 S8）

> **先确认前提再动手**：是否有可用的**代码签名证书**。没有 → 直接停下汇报“跳过 M7b”，不要写代码。

## 内容
- 新建 `crates/ac-shell`：`IExplorerCommand` COM 实现 + 稀疏包（sparse MSIX）清单。
- **整个仓库唯一的 `unsafe` 白名单就是这个 crate**，且每个 `unsafe` 块必须有 `// SAFETY:` 注释说明不变量。
- 需要 `windows` crate（§3 允许，仅本阶段引入，`cfg(windows)` 之外不编译）。
- 降级路径：Win10 或未签名环境下，回落到 M7-2 的经典菜单，不能出现“菜单消失”。
- 交付：`docs/adr-m7b.md` 记录 COM 注册方式、签名流程、卸载清理点，以及人工审阅记录（谁审的、审了什么）。

## 验收
Win11 上“显示更多选项”之外可直接看到 ArchiveKit 菜单项；签名校验通过；卸载后 sparse 包与注册表清理干净；`cargo clippy` 对其它 crate 仍 0 unsafe。