import type { EntryDto } from '../api/contract'

export interface ArchiveRow {
  entry: EntryDto
  name: string
  path: string
  isDir: boolean
  displayPath: string
}

export interface ArchiveIndex {
  childrenByDir: Map<string, ArchiveRow[]>
  entries: EntryDto[]
  totalSize: number
}

export interface ArchiveBreadcrumb {
  name: string
  path: string
}

export function normalizeArchivePath(value: string): string {
  return value.replace(/\\/g, '/').replace(/^\/+/, '').replace(/\/+$/, '')
}

function dirnameOfNormalized(path: string): string {
  const index = path.lastIndexOf('/')
  return index < 0 ? '' : path.slice(0, index)
}

function basenameOfNormalized(path: string): string {
  const index = path.lastIndexOf('/')
  return index < 0 ? path : path.slice(index + 1)
}

function syntheticDir(path: string): EntryDto {
  return { path, isDir: true, size: 0, packedSize: null, mtime: null, encrypted: false }
}

/**
 * 把扁平条目列表构建成目录索引（O(n)）。隐式父目录自动补齐，
 * 每层目录的子项按“目录优先 + 名称升序”排序。
 */
export function buildArchiveIndex(entries: EntryDto[]): ArchiveIndex {
  const childrenByDir = new Map<string, ArchiveRow[]>()
  const registered = new Set<string>()

  const addChild = (parent: string, row: ArchiveRow): void => {
    const list = childrenByDir.get(parent)
    if (list) {
      list.push(row)
    } else {
      childrenByDir.set(parent, [row])
    }
  }

  const ensureDir = (dirPath: string, explicit?: EntryDto): void => {
    if (dirPath.length === 0 || registered.has(dirPath)) {
      return
    }
    const parent = dirnameOfNormalized(dirPath)
    if (parent.length > 0 && !registered.has(parent)) {
      ensureDir(parent)
    }
    registered.add(dirPath)
    const entry = explicit ?? syntheticDir(dirPath)
    addChild(parent, {
      entry,
      name: basenameOfNormalized(dirPath),
      path: dirPath,
      isDir: true,
      displayPath: dirPath,
    })
  }

  const dirEntries = entries
    .filter((entry) => entry.isDir)
    .map((entry) => ({ entry, path: normalizeArchivePath(entry.path) }))
    .filter((item) => item.path.length > 0)
  dirEntries.sort((a, b) => a.path.split('/').length - b.path.split('/').length)
  for (const item of dirEntries) {
    ensureDir(item.path, item.entry)
  }

  for (const entry of entries) {
    if (entry.isDir) {
      continue
    }
    const path = normalizeArchivePath(entry.path)
    if (path.length === 0) {
      continue
    }
    const parent = dirnameOfNormalized(path)
    if (parent.length > 0) {
      ensureDir(parent)
    }
    addChild(parent, {
      entry,
      name: basenameOfNormalized(path),
      path,
      isDir: false,
      displayPath: path,
    })
  }

  for (const rows of childrenByDir.values()) {
    rows.sort((a, b) => {
      if (a.isDir !== b.isDir) {
        return a.isDir ? -1 : 1
      }
      if (a.name === b.name) {
        return 0
      }
      return a.name < b.name ? -1 : 1
    })
  }

  let totalSize = 0
  for (const entry of entries) {
    if (!entry.isDir) {
      totalSize += entry.size
    }
  }
  return { childrenByDir, entries, totalSize }
}

export function rowsForDir(index: ArchiveIndex, dir: string): ArchiveRow[] {
  return index.childrenByDir.get(normalizeArchivePath(dir)) ?? []
}

export function searchArchive(index: ArchiveIndex, query: string): ArchiveRow[] {
  const needle = query.trim().toLowerCase()
  if (needle.length === 0) {
    return []
  }
  const result: ArchiveRow[] = []
  for (const rows of index.childrenByDir.values()) {
    for (const row of rows) {
      if (row.path.toLowerCase().includes(needle)) {
        result.push(row)
      }
    }
  }
  return result
}

export function breadcrumbsForDir(dir: string): ArchiveBreadcrumb[] {
  const normalized = normalizeArchivePath(dir)
  if (normalized.length === 0) {
    return []
  }
  const crumbs: ArchiveBreadcrumb[] = []
  let current = ''
  for (const segment of normalized.split('/')) {
    if (segment.length === 0) {
      continue
    }
    current = current.length === 0 ? segment : `${current}/${segment}`
    crumbs.push({ name: segment, path: current })
  }
  return crumbs
}

const MOJIBAKE_HINTS = /(?:锟斤拷|â€|Ã.|Â.|ï»¿)/
const MOJIBAKE_RUN = /[\u00A1-\u00FF\u0100-\u017F]{3,}/

/** 启发式判断条目名是否疑似编码错乱（如 GBK 被按 Latin-1 解读）。 */
export function looksLikeMojibake(text: string): boolean {
  if (text.length === 0) {
    return false
  }
  return MOJIBAKE_HINTS.test(text) || MOJIBAKE_RUN.test(text)
}
