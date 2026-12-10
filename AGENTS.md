# ArchiveKit AI 开发规范

你在分阶段实现 ArchiveKit（Windows 10/11 x64）。严格遵守以下规则：

1. **单次单里程碑**：一次只做一个里程碑（或子步骤）。完成后立即停下并汇报：改动文件列表、scripts/check.ps1 实际输出、遗留项。
2. **测试先行**：先写单元测试/验收脚本，再写实现。提交前必须通过 `scripts/check.ps1`。
3. **禁止凭记忆写 API**：`zip`、`sevenz-rust2`、`unrar`、`tauri` v2 的 API 变化大。写代码前必须查阅当前锁定的版本文档或先写最小可编译示例验证。
4. **严控依赖**：仅使用方案 §3 列出的依赖；如需新增，先说明理由并停下等待确认。
5. **代码安全与健壮性**：
   - 生产代码禁止 `unwrap()` / `expect()`（测试代码除外）；错误统一返回 `ArchiveError`。
   - 禁止 `unsafe`（唯一例外：M7b 的 `crates/ac-shell`）。
   - 所有解压写盘必须经过 `safe_path::safe_join`，严禁绕过安全层。
6. **Tauri 2 规范**：严禁使用 Tauri v1 的 `allowlist`、`tauri::api::*`、`@tauri-apps/api/tauri`。前端调用 `@tauri-apps/api/core` 的 `invoke`，权限配置在 `src-tauri/capabilities/*.json`。
7. **UI 规范**：只使用 `styles/tokens.css` 变量与 `components/ui/` 组件；禁止硬编码颜色、渐变或引入其他 UI 库。
8. **如实汇报冲突**：若第三方库无法满足方案要求，停下来说明原因并给出替代方案，不要擅自缩水功能。
