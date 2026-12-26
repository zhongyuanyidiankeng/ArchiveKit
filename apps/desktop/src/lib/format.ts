import type { CompressArgs, FormatKind, Settings } from '../api/contract'

const BYTE_UNITS = ['B', 'KB', 'MB', 'GB', 'TB'] as const

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return '0 B'
  }
  let value = bytes
  let unit = 0
  while (value >= 1024 && unit < BYTE_UNITS.length - 1) {
    value /= 1024
    unit += 1
  }
  if (unit === 0) {
    return `${Math.round(value)} B`
  }
  return `${value.toFixed(1)} ${BYTE_UNITS[unit]}`
}

function pad2(value: number): string {
  return String(value).padStart(2, '0')
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) {
    return '0:00'
  }
  const total = Math.floor(seconds)
  const hours = Math.floor(total / 3600)
  const minutes = Math.floor((total % 3600) / 60)
  const secs = total % 60
  if (hours > 0) {
    return `${hours}:${pad2(minutes)}:${pad2(secs)}`
  }
  return `${minutes}:${pad2(secs)}`
}

export function formatDateTime(mtime: number | null): string {
  if (mtime === null || !Number.isFinite(mtime) || mtime <= 0) {
    return '—'
  }
  const date = new Date(mtime * 1000)
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())} ${pad2(date.getHours())}:${pad2(date.getMinutes())}`
}

export function basenameOf(path: string): string {
  const parts = path.split(/[\\/]/).filter((part) => part.length > 0)
  return parts.length > 0 ? parts[parts.length - 1] : path
}

export function dirnameOf(path: string): string {
  const trimmed = path.replace(/[\\/]+$/, '')
  const index = Math.max(trimmed.lastIndexOf('\\'), trimmed.lastIndexOf('/'))
  if (index === 2 && trimmed[1] === ':') return trimmed.slice(0, 3)
  return index > 0 ? trimmed.slice(0, index) : ''
}

export function resolveExtractDest(
  archivePath: string,
  settings: Pick<Settings, 'extractTarget' | 'customDir'>,
): string {
  const custom = settings.extractTarget === 'custom' && settings.customDir.trim()
  return custom || dirnameOf(archivePath)
}

export function suggestCompressDest(inputs: string[], format: CompressArgs['format']): string {
  if (!inputs.length) return ''
  const stem = basenameOf(inputs[0]).replace(/\.(?:tar\.gz|[^.]+)$/i, '') || 'archive'
  const parent = dirnameOf(inputs[0]).replace(/[\\/]+$/, '')
  const name = `${stem}.${format}`
  return parent ? `${parent}\\${name}` : name
}

export function formatFromPath(path: string): FormatKind {
  const lower = path.toLowerCase()
  if (lower.endsWith('.tar.gz') || lower.endsWith('.tgz')) return 'tar.gz'
  for (const suffix of ['7z', 'rar', 'tar', 'gz'] as const) {
    if (lower.endsWith(`.${suffix}`)) return suffix
  }
  return 'zip'
}

export function formatKindKey(format: FormatKind): string {
  return format === 'tar.gz' ? 'targz' : format
}
