import type { FormatKind } from '../api/contract'

function startsWith(bytes: Uint8Array, signature: readonly number[], offset = 0): boolean {
  if (bytes.length < offset + signature.length) {
    return false
  }
  for (let i = 0; i < signature.length; i += 1) {
    if (bytes[offset + i] !== signature[i]) {
      return false
    }
  }
  return true
}

const ZIP_SIGNATURES: readonly (readonly number[])[] = [
  [0x50, 0x4b, 0x03, 0x04],
  [0x50, 0x4b, 0x05, 0x06],
  [0x50, 0x4b, 0x07, 0x08],
]
const SEVENZIP_SIGNATURE = [0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c] as const
const RAR4_SIGNATURE = [0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x00] as const
const RAR5_SIGNATURE = [0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00] as const
const GZIP_SIGNATURE = [0x1f, 0x8b] as const
const TAR_USTAR = [0x75, 0x73, 0x74, 0x61, 0x72] as const

/**
 * 按文件头魔数识别压缩包格式；无法识别时返回 null（按普通文件处理）。
 * GZIP 魔数本身不区分 .gz 与 .tar.gz，需结合文件名后缀判定。
 */
export function detectArchiveFormat(head: Uint8Array, fileName = ''): FormatKind | null {
  if (head.length === 0) {
    return null
  }
  if (ZIP_SIGNATURES.some((signature) => startsWith(head, signature))) {
    return 'zip'
  }
  if (startsWith(head, SEVENZIP_SIGNATURE)) {
    return '7z'
  }
  if (startsWith(head, RAR4_SIGNATURE) || startsWith(head, RAR5_SIGNATURE)) {
    return 'rar'
  }
  if (startsWith(head, GZIP_SIGNATURE)) {
    const lower = fileName.toLowerCase()
    if (lower.endsWith('.tar.gz') || lower.endsWith('.tgz')) {
      return 'tar.gz'
    }
    return 'gz'
  }
  if (startsWith(head, TAR_USTAR, 257)) {
    return 'tar'
  }
  return null
}