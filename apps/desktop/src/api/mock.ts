// 前端 Mock 后端：M5 之前让 UI 可以脱离 Rust 独立开发（archivekit_v3.md §2.2）。
import type { ArchiveInfo } from './contract'

export async function openArchiveMock(_path: string): Promise<ArchiveInfo> {
  throw new Error('mock backend not implemented yet (lands in M5)')
}