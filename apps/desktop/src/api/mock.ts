// 前端 Mock 后端：M5 之前让 UI 可以脱离 Rust 独立开发（archivekit_v3.md §2.2）。
// 提供：延迟模拟、10 万条目生成器、进度/取消/错误/需要密码模拟、设置持久化、最近记录。
import type {
  ArchiveInfo,
  CompressArgs,
  EntryDto,
  ErrorCode,
  ExtractArgs,
  FormatKind,
  Settings,
  TaskEvent,
} from './contract'

import type { Backend } from './contract'
import { basenameOf as baseName, formatFromPath } from '../lib/format.ts'
export { formatFromPath, resolveExtractDest as resolveExtractDestMock, suggestCompressDest as suggestCompressDestMock } from '../lib/format.ts'

export { MINI_AUTO_CLOSE_MS } from '../lib/mini.ts'

export type MockTaskScenario = 'success' | 'error' | 'needPassword'

export interface MockOptions {
  latencyMs: number
  /** 覆盖默认条目数；null 表示按路径推断（含 100k 时生成 10 万条）。 */
  entryCount: number | null
  /** 注入打开压缩包错误；非 null 时 openArchiveMock 必定失败。 */
  archiveError: ErrorCode | null
  taskScenario: MockTaskScenario
  taskErrorCode: ErrorCode
  taskIntervalMs: number
  taskSteps: number
}

export const DEFAULT_MOCK_OPTIONS: MockOptions = {
  latencyMs: 120,
  entryCount: null,
  archiveError: null,
  taskScenario: 'success',
  taskErrorCode: 'Corrupt',
  taskIntervalMs: 160,
  taskSteps: 20,
}

let options: MockOptions = { ...DEFAULT_MOCK_OPTIONS }

export function configureMock(patch: Partial<MockOptions>): void {
  options = { ...options, ...patch }
}

export function resetMock(): void {
  options = { ...DEFAULT_MOCK_OPTIONS }
  memorySettings = null
  taskCounter = 0
}

export class MockError extends Error {
  readonly code: ErrorCode

  constructor(code: ErrorCode, message?: string) {
    super(message ?? code)
    this.name = 'MockError'
    this.code = code
  }
}

export function isMockError(error: unknown): error is MockError {
  return error instanceof MockError
}

function wait(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, Math.max(0, ms)))
}

function hashString(value: string): number {
  let hash = 2166136261
  for (let i = 0; i < value.length; i += 1) {
    hash ^= value.charCodeAt(i)
    hash = Math.imul(hash, 16777619)
  }
  return hash >>> 0
}

function mulberry32(seed: number): () => number {
  let state = seed >>> 0
  return () => {
    state += 0x6d2b79f5
    let t = state
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

export interface GenerateEntriesOptions {
  seed?: number
}

const FILE_EXTENSIONS = ['txt', 'bin', 'jpg', 'png', 'md', 'json', 'log', 'dat'] as const

/** 生成 count 条确定性条目；10 万条用于虚拟滚动验收。 */
export function generateEntriesMock(count: number, genOptions: GenerateEntriesOptions = {}): EntryDto[] {
  const total = Math.max(0, Math.floor(count))
  const entries: EntryDto[] = new Array(total)
  if (total === 0) {
    return entries
  }
  const random = mulberry32(genOptions.seed ?? 20261215)
  const dirCount = total >= 1000 ? 100 : Math.max(1, Math.min(6, Math.floor(total / 4)))
  const dirs: string[] = new Array(Math.min(dirCount, total))
  let cursor = 0

  for (let i = 0; i < dirs.length && cursor < total; i += 1) {
    const dirPath = total >= 1000
      ? `dir-${String(i % 10).padStart(2, '0')}/sub-${String(Math.floor(i / 10)).padStart(2, '0')}`
      : `dir-${String(i).padStart(2, '0')}`
    dirs[i] = dirPath
    entries[cursor] = {
      path: dirPath,
      isDir: true,
      size: 0,
      packedSize: null,
      mtime: 1735689600 + i * 60,
      encrypted: false,
    }
    cursor += 1
  }

  while (cursor < total) {
    const dir = dirs[cursor % dirs.length]
    const extension = FILE_EXTENSIONS[Math.floor(random() * FILE_EXTENSIONS.length)]
    const size = Math.floor(random() * random() * 50 * 1024 * 1024) + (cursor % 9 === 0 ? 0 : 1)
    entries[cursor] = {
      path: `${dir}/file-${String(cursor).padStart(6, '0')}.${extension}`,
      isDir: false,
      size,
      packedSize: Math.max(0, Math.floor(size * (0.35 + random() * 0.4))),
      mtime: 1735689600 + Math.floor(random() * 31536000),
      encrypted: cursor % 997 === 0,
    }
    cursor += 1
  }
  return entries
}

function buildArchiveInfo(path: string, format: FormatKind, entries: EntryDto[]): ArchiveInfo {
  let totalSize = 0
  let encrypted = false
  for (const entry of entries) {
    if (!entry.isDir) {
      totalSize += entry.size
    }
    if (entry.encrypted) {
      encrypted = true
    }
  }
  return {
    path,
    format,
    sizeOnDisk: Math.max(512, Math.floor(totalSize * 0.42)),
    entryCount: entries.length,
    totalSize,
    encrypted,
    entries,
  }
}

interface LegacyEntryDef {
  proper: string
  garbled: string
  isDir: boolean
  size: number
}

const LEGACY_ENTRIES: readonly LegacyEntryDef[] = [
  { proper: '中国古典文学', garbled: 'ÖÐ¹ú¹ÅµäÎÄÑ§', isDir: true, size: 0 },
  { proper: '中国古典文学/卷一', garbled: 'ÖÐ¹ú¹ÅµäÎÄÑ§/¾íÒ»', isDir: true, size: 0 },
  { proper: '中国古典文学/卷一/序言.txt', garbled: 'ÖÐ¹ú¹ÅµäÎÄÑ§/¾íÒ»/ÐòÑÔ.txt', isDir: false, size: 2048 },
  { proper: '中国古典文学/卷一/第一章.txt', garbled: 'ÖÐ¹ú¹ÅµäÎÄÑ§/¾íÒ»/µÚÒ»ÕÂ.txt', isDir: false, size: 16384 },
  { proper: '说明.txt', garbled: 'ËµÃ÷.txt', isDir: false, size: 512 },
]

function isLegacyPath(path: string): boolean {
  const lower = path.toLowerCase()
  return lower.includes('gbk') || lower.includes('legacy') || path.includes('旧资料')
}

export interface OpenArchiveOptions {
  filenameEncoding?: string
  password?: string
}

export async function openArchiveMock(path: string, openOptions: OpenArchiveOptions = {}): Promise<ArchiveInfo> {
  await wait(options.latencyMs)
  if (options.archiveError) {
    throw new MockError(options.archiveError, `mock error injected: ${options.archiveError}`)
  }
  if (path.toLowerCase().includes('corrupt')) {
    throw new MockError('Corrupt', 'mock: corrupt archive')
  }
  const format = formatFromPath(path)
  if (isLegacyPath(path)) {
    const encoding = (openOptions.filenameEncoding ?? '').toLowerCase()
    const fixed = encoding === 'gbk' || encoding === 'gb18030'
    const entries: EntryDto[] = LEGACY_ENTRIES.map((item, index) => ({
      path: fixed ? item.proper : item.garbled,
      isDir: item.isDir,
      size: item.size,
      packedSize: item.isDir ? null : Math.floor(item.size * 0.5),
      mtime: 1735689600 + index * 3600,
      encrypted: false,
    }))
    return buildArchiveInfo(path, format, entries)
  }
  const lower = path.toLowerCase()
  const count = options.entryCount ?? (lower.includes('100k') ? 100000 : 32)
  const entries = generateEntriesMock(count, { seed: hashString(path) })
  return buildArchiveInfo(path, format, entries)
}

const SETTINGS_STORAGE_KEY = 'archivekit.mock.settings'

const DEFAULT_MOCK_SETTINGS: Settings = {
  extractTarget: 'besideArchive',
  customDir: '',
  intoFolder: 'auto',
  overwrite: 'rename',
  openFolderAfter: false,
  theme: 'system',
  language: 'zh-CN',
  shellMenu: true,
  autoCloseMini: true,
  recent: [
    'D:\\Downloads\\ArchiveKit-Demo-100k.zip',
    'D:\\Downloads\\旧资料-gbk.zip',
    'D:\\Downloads\\project-src.tar.gz',
    'D:\\Backup\\photos.7z',
    'D:\\Backup\\report-2026.zip',
    'D:\\Downloads\\docs.rar',
  ],
}

let memorySettings: Settings | null = null

function browserStorage(): Storage | null {
  try {
    if (typeof window === 'undefined') {
      return null
    }
    return window.localStorage ?? null
  } catch {
    return null
  }
}

function cloneSettings(settings: Settings): Settings {
  return { ...settings, recent: [...settings.recent] }
}

export async function getSettingsMock(): Promise<Settings> {
  await wait(options.latencyMs)
  const storage = browserStorage()
  let stored: Settings | null = null
  if (storage) {
    try {
      const raw = storage.getItem(SETTINGS_STORAGE_KEY)
      if (raw) {
        stored = JSON.parse(raw) as Settings
      }
    } catch {
      stored = null
    }
  }
  const source = stored ?? memorySettings ?? DEFAULT_MOCK_SETTINGS
  return cloneSettings({
    ...DEFAULT_MOCK_SETTINGS,
    ...source,
    recent: Array.isArray(source.recent) ? source.recent.slice(0, 8) : [],
  })
}

export async function saveSettingsMock(settings: Settings): Promise<void> {
  await wait(Math.floor(options.latencyMs / 2))
  const cloned = cloneSettings({
    ...DEFAULT_MOCK_SETTINGS,
    ...settings,
    recent: settings.recent.slice(0, 8),
  })
  memorySettings = cloned
  const storage = browserStorage()
  if (storage) {
    try {
      storage.setItem(SETTINGS_STORAGE_KEY, JSON.stringify(cloned))
    } catch {
      // 存储不可用时仅保留内存态。
    }
  }
}

export async function openFolderMock(_path: string): Promise<void> {
  await wait(Math.min(options.latencyMs, 60))
}

export async function closeMiniWindowMock(): Promise<void> {
  await wait(0)
}

const MOCK_PICK_FILES: readonly string[] = [
  'D:\\Users\\Demo\\Documents\\report.docx',
  'D:\\Users\\Demo\\Pictures\\cover.png',
]

export async function pickFilesMock(): Promise<string[]> {
  await wait(options.latencyMs)
  return [...MOCK_PICK_FILES]
}

export async function pickDirectoryMock(): Promise<string> {
  await wait(options.latencyMs)
  return 'D:\\Users\\Demo\\Extracted'
}

export interface MockTaskOptions {
  scenario?: MockTaskScenario
  errorCode?: ErrorCode
  steps?: number
  intervalMs?: number
  totalBytes?: number
  startDelayMs?: number
}

export interface MockTaskHandle {
  id: string
  cancel(): void
}

let taskCounter = 0

export const mock: Backend = {
  openArchive: openArchiveMock,
  startExtract: async (args, listener) => startExtractMock(args, listener),
  startCompress: async (args, listener) => startCompressMock(args, listener),
  getSettings: getSettingsMock,
  saveSettings: saveSettingsMock,
  openFolder: openFolderMock,
  pickFiles: pickFilesMock,
  pickDirectory: pickDirectoryMock,
  attachActiveTask: async () => {},
  setShellMenu: async () => {},
  launchArgs: async () => [],
  identifyArchive: async (path) => /\.(zip|7z|rar|tar|gz|tgz)$/i.test(path),
  retryMini: async () => {},
  cancelTask: async () => {},
  miniFrame: async () => {},
  closeMiniWindow: closeMiniWindowMock,
  dismissMini: async () => {},
}

interface SimulateTaskInput {
  kind: 'extract' | 'compress'
  title: string
  outputPath: string
  totalBytes: number
  currentNames?: string[]
}

function simulateTask(
  input: SimulateTaskInput,
  onEvent: (event: TaskEvent) => void,
  taskOptions: MockTaskOptions = {},
): MockTaskHandle {
  const id = `mock-task-${++taskCounter}`
  const scenario = taskOptions.scenario ?? options.taskScenario
  const errorCode = taskOptions.errorCode ?? options.taskErrorCode
  const steps = Math.max(1, taskOptions.steps ?? options.taskSteps)
  const intervalMs = Math.max(0, taskOptions.intervalMs ?? options.taskIntervalMs)
  const startDelayMs = Math.max(0, taskOptions.startDelayMs ?? Math.min(options.latencyMs, 60))
  const totalBytes = Math.max(1, taskOptions.totalBytes ?? input.totalBytes)
  const currentNames = input.currentNames && input.currentNames.length > 0
    ? input.currentNames
    : ['payload.bin', 'notes.txt', 'data.json']

  let stopped = false
  let ended = false
  let timer: ReturnType<typeof setTimeout> | null = null
  let wake: (() => void) | null = null

  const sleep = (ms: number): Promise<void> => new Promise((resolve) => {
    wake = resolve
    timer = setTimeout(() => {
      timer = null
      wake = null
      resolve()
    }, ms)
  })

  const run = async (): Promise<void> => {
    await sleep(0)
    if (stopped) {
      return
    }
    onEvent({ type: 'queued', taskId: id })
    await sleep(startDelayMs)
    if (stopped) {
      return
    }
    onEvent({ type: 'started', taskId: id, kind: input.kind, title: input.title })

    const progressSteps = scenario === 'needPassword' ? Math.max(1, Math.min(steps, 2)) : steps
    for (let step = 1; step <= progressSteps; step += 1) {
      await sleep(intervalMs)
      if (stopped) {
        return
      }
      if (scenario === 'error' && step === Math.max(1, Math.floor(progressSteps / 2))) {
        ended = true
        onEvent({
          type: 'failed',
          taskId: id,
          code: errorCode,
          message: `mock failed: ${errorCode}`,
        })
        return
      }
      const fraction = step / progressSteps
      const bytesDone = Math.min(totalBytes, Math.round(totalBytes * fraction))
      const speedBps = intervalMs > 0
        ? Math.round((totalBytes / progressSteps) / (intervalMs / 1000))
        : totalBytes * 2
      const remaining = totalBytes - bytesDone
      const etaSec = scenario === 'needPassword'
        ? null
        : Math.max(0, Math.ceil(remaining / Math.max(1, speedBps)))
      onEvent({
        type: 'progress',
        taskId: id,
        bytesDone,
        bytesTotal: totalBytes,
        current: currentNames[(step - 1) % currentNames.length],
        speedBps,
        etaSec,
      })
    }

    if (scenario === 'needPassword') {
      onEvent({ type: 'needPassword', taskId: id, wrong: false })
      return
    }
    if (stopped) {
      return
    }
    ended = true
    onEvent({ type: 'done', taskId: id, outputPath: input.outputPath, warnings: [] })
  }

  void run()

  return {
    id,
    cancel(): void {
      if (ended || stopped) {
        return
      }
      stopped = true
      if (timer !== null) {
        clearTimeout(timer)
        timer = null
      }
      const resume = wake
      wake = null
      if (resume) {
        resume()
      }
      onEvent({ type: 'cancelled', taskId: id })
    },
  }
}

export function startExtractMock(
  args: ExtractArgs,
  onEvent: (event: TaskEvent) => void,
  taskOptions: MockTaskOptions = {},
): MockTaskHandle {
  return simulateTask(
    {
      kind: 'extract',
      title: baseName(args.archivePath),
      outputPath: args.destDir,
      totalBytes: taskOptions.totalBytes ?? 100 * 1024 * 1024,
    },
    onEvent,
    taskOptions,
  )
}

export function startCompressMock(
  args: CompressArgs,
  onEvent: (event: TaskEvent) => void,
  taskOptions: MockTaskOptions = {},
): MockTaskHandle {
  return simulateTask(
    {
      kind: 'compress',
      title: baseName(args.destPath),
      outputPath: args.destPath,
      totalBytes: taskOptions.totalBytes ?? args.inputs.length * 8 * 1024 * 1024 + 1024,
      currentNames: args.inputs.map(baseName),
    },
    onEvent,
    taskOptions,
  )
}
