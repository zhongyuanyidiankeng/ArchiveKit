// Tauri 2 桥接层：只允许使用 @tauri-apps/api/core 的 invoke（禁止 v1 的 tauri/api）。
import { invoke } from '@tauri-apps/api/core'

/** 调用后端命令；命令名与参数在 M5 才落地，本阶段仅提供通道。 */
export function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return invoke<T>(command, args)
}