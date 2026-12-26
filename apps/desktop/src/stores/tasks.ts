import { defineStore } from 'pinia'
import type { CompressArgs, ErrorCode, ExtractArgs, TaskEvent } from '../api/contract'
import type { TaskHandle } from '../api/contract'
import { backend, asFailure } from '../api'
import { useSettingsStore } from './settings'

export type TaskKind = 'extract' | 'compress'
export type TaskStatus = 'queued' | 'running' | 'done' | 'failed' | 'cancelled' | 'needPassword'

export interface TaskItem {
  id: string
  kind: TaskKind
  title: string
  status: TaskStatus
  bytesDone: number
  bytesTotal: number
  current: string | null
  speedBps: number
  etaSec: number | null
  outputPath: string | null
  warnings: string[]
  errorCode: ErrorCode | null
  errorMessage: string | null
  wrongPassword: boolean
  createdAt: number
  elapsed: number | null
}

interface TaskFallback {
  kind: TaskKind
  title: string
}

const controllers = new Map<string, TaskHandle>()
const retries = new Map<string, ExtractArgs>()

function baseName(path: string): string {
  const parts = path.split(/[\\/]/).filter((part) => part.length > 0)
  return parts.length > 0 ? parts[parts.length - 1] : path
}

function createTask(id: string, fallback: TaskFallback): TaskItem {
  return {
    id,
    kind: fallback.kind,
    title: fallback.title,
    status: 'queued',
    bytesDone: 0,
    bytesTotal: 0,
    current: null,
    speedBps: 0,
    etaSec: null,
    outputPath: null,
    warnings: [],
    errorCode: null,
    errorMessage: null,
    wrongPassword: false,
    createdAt: Date.now(),
    elapsed: null,
  }
}

export const useTasksStore = defineStore('tasks', {
  state: () => ({
    items: [] as TaskItem[],
  }),
  getters: {
    ordered: (state): TaskItem[] => [...state.items].sort((a, b) => b.createdAt - a.createdAt),
    hasFinished: (state): boolean => state.items.some((item) => item.status === 'done' || item.status === 'cancelled'),
    miniTask(): TaskItem | undefined {
      const active = this.items.find((item) => item.status === 'running')
        ?? this.items.find((item) => item.status === 'queued')
      if (active) {
        return active
      }
      const attention = this.items.find((item) => item.status === 'needPassword' || item.status === 'failed' || item.status === 'cancelled')
      if (attention) {
        return attention
      }
      return this.items[0]
    },
  },
  actions: {
    ensureItem(id: string, fallback: TaskFallback): TaskItem {
      const existing = this.items.find((item) => item.id === id)
      if (existing) {
        return existing
      }
      const item = createTask(id, fallback)
      this.items.unshift(item)
      return item
    },
    applyEvent(event: TaskEvent, fallback: TaskFallback = { kind: 'extract', title: '' }): void {
      let item = this.items.find((row) => row.id === event.taskId)
      if (!item) {
        item = createTask(event.taskId, fallback)
        this.items.unshift(item)
      }
      if (['done', 'cancelled', 'needPassword', 'failed'].includes(event.type)) {
        controllers.delete(event.taskId)
        item.elapsed = Math.round((Date.now() - item.createdAt) / 1000)
      }
      switch (event.type) {
        case 'queued':
          item.status = 'queued'
          break
        case 'started':
          item.kind = event.kind
          item.title = event.title
          item.status = 'running'
          item.createdAt = Date.now()
          break
        case 'progress':
          item.status = 'running'
          item.bytesDone = event.bytesDone
          item.bytesTotal = event.bytesTotal
          item.current = event.current ?? null
          item.speedBps = event.speedBps
          item.etaSec = event.etaSec
          break
        case 'needPassword':
          item.status = 'needPassword'
          item.wrongPassword = event.wrong
          item.speedBps = 0
          item.etaSec = null
          break
        case 'done':
          item.status = 'done'
          item.bytesDone = item.bytesTotal
          item.speedBps = 0
          item.etaSec = 0
          item.current = null
          item.outputPath = event.outputPath
          item.warnings = [...event.warnings]
          if (item.kind === 'extract' && useSettingsStore().settings.openFolderAfter) {
            void backend.openFolder(event.outputPath).catch((error) => item.warnings.push(asFailure(error).message))
          }
          break
        case 'failed':
          item.status = 'failed'
          item.errorCode = event.code
          item.errorMessage = event.message
          item.speedBps = 0
          item.etaSec = null
          break
        case 'cancelled':
          item.status = 'cancelled'
          item.speedBps = 0
          item.etaSec = null
          break
      }
    },
    async startExtract(args: ExtractArgs): Promise<string> {
      return this.start(args)
    },
    async startCompress(args: CompressArgs): Promise<string> {
      return this.start(args)
    },
    async start(args: ExtractArgs | CompressArgs): Promise<string> {
      const fallback: TaskFallback = 'archivePath' in args
        ? { kind: 'extract', title: baseName(args.archivePath) }
        : { kind: 'compress', title: baseName(args.destPath) }
      const receive = (event: TaskEvent) => {
        if (event.type === 'needPassword' && 'archivePath' in args) {
          retries.set(event.taskId, { ...args, password: undefined })
        }
        this.applyEvent(event, fallback)
      }
      try {
        const handle = 'archivePath' in args
          ? await backend.startExtract(args, receive)
          : await backend.startCompress(args, receive)
        const item = this.ensureItem(handle.id, fallback)
        if (item.status === 'queued' || item.status === 'running') controllers.set(handle.id, handle)
        return handle.id
      } catch (error) {
        const taskId = crypto.randomUUID()
        receive({ type: 'failed', taskId, ...asFailure(error) })
        return taskId
      }
    },
    async retryPassword(id: string, password: string): Promise<void> {
      const args = retries.get(id)
      if (!args || !password) return
      this.removeTask(id)
      await this.startExtract({ ...args, password })
    },
    cancelTask(id: string): void {
      const controller = controllers.get(id)
      if (controller) {
        void Promise.resolve(controller.cancel()).catch((error) => {
          this.applyEvent({ type: 'failed', taskId: id, ...asFailure(error) })
        })
      }
    },
    async openFolder(task: TaskItem): Promise<boolean> {
      if (!task.outputPath) {
        return false
      }
      await backend.openFolder(task.outputPath)
      return true
    },
    removeTask(id: string): void {
      this.items = this.items.filter((item) => item.id !== id)
      controllers.delete(id)
      retries.delete(id)
    },
    clearFinished(): void {
      this.items = this.items.filter((item) => item.status !== 'done' && item.status !== 'cancelled')
    },
    reset(): void {
      this.items = []
      controllers.clear()
      retries.clear()
    },
  },
})
