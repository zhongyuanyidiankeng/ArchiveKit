/**
 * 前后端契约 —— 唯一事实来源（archivekit_v3.md §6）。
 * Rust 侧 DTO 统一 #[serde(rename_all = "camelCase")]，字段名必须与此处一致。
 * 错误码字符串必须与 crates/ac-engine/src/error.rs 的 ArchiveError::code() 严格一致。
 */

export type FormatKind = 'zip' | '7z' | 'rar' | 'tar' | 'gz' | 'tar.gz'

export type ErrorCode =
  | 'UnsupportedFormat' | 'UnsupportedMethod' | 'PasswordRequired' | 'WrongPassword'
  | 'Corrupt' | 'LimitExceeded' | 'DiskFull' | 'PermissionDenied' | 'Io' | 'Cancelled' | 'Internal'

export interface EntryDto {
  path: string
  isDir: boolean
  size: number
  packedSize: number | null
  mtime: number | null
  encrypted: boolean
}

export interface ArchiveInfo {
  path: string
  format: FormatKind
  sizeOnDisk: number
  entryCount: number
  totalSize: number
  encrypted: boolean
  entries: EntryDto[]
}

export type Overwrite = 'rename' | 'skip' | 'overwrite'
export type IntoFolder = 'auto' | 'always' | 'never'
export type Level = 'fast' | 'normal' | 'max'

export interface ExtractArgs {
  archivePath: string
  destDir: string
  entries?: string[]
  password?: string
  overwrite: Overwrite
  intoFolder: IntoFolder
  filenameEncoding?: string
}

export interface CompressArgs {
  inputs: string[]
  destPath: string
  format: 'zip' | '7z' | 'tar.gz'
  level: Level
  password?: string
  encryptNames?: boolean
  /** 7z only: solid archive (default true); --no-solid maps to false. */
  solid?: boolean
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
  extractTarget: 'besideArchive' | 'custom'
  customDir: string
  intoFolder: IntoFolder
  overwrite: Overwrite
  openFolderAfter: boolean
  theme: 'system' | 'light' | 'dark'
  language: 'zh-CN' | 'en'
  shellMenu: boolean
  autoCloseMini: boolean
  recent: string[]
}