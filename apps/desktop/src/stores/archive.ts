import { defineStore } from 'pinia'
import { markRaw } from 'vue'
import type { ArchiveInfo, ErrorCode } from '../api/contract'
import { asFailure, backend } from '../api'
import {
  breadcrumbsForDir,
  buildArchiveIndex,
  looksLikeMojibake,
  rowsForDir,
  searchArchive,
  type ArchiveIndex,
  type ArchiveRow,
} from '../lib/archive-logic'
import { useSettingsStore } from './settings'

export interface ArchiveError {
  code: ErrorCode
  message: string
}

export interface ArchiveState {
  path: string | null
  info: ArchiveInfo | null
  loading: boolean
  error: ArchiveError | null
  query: string
  appliedQuery: string
  encoding: string
  currentDir: string
  mojibakeDismissed: boolean
}

let requestToken = 0

export const useArchiveStore = defineStore('archive', {
  state: (): ArchiveState => ({
    path: null,
    info: null,
    loading: false,
    error: null,
    query: '',
    appliedQuery: '',
    encoding: 'auto',
    currentDir: '',
    mojibakeDismissed: false,
  }),
  getters: {
    isOpen: (state): boolean => state.info !== null,
    index(state): ArchiveIndex | null {
      if (!state.info) {
        return null
      }
      return buildArchiveIndex(state.info.entries)
    },
    rows(): ArchiveRow[] {
      const archiveIndex = this.index
      if (!archiveIndex) {
        return []
      }
      if (this.appliedQuery.trim().length > 0) {
        return searchArchive(archiveIndex, this.appliedQuery)
      }
      return rowsForDir(archiveIndex, this.currentDir)
    },
    breadcrumbs: (state): { name: string; path: string }[] => breadcrumbsForDir(state.currentDir),
    suspectMojibake(state): boolean {
      if (!state.info) {
        return false
      }
      for (const entry of state.info.entries) {
        if (looksLikeMojibake(entry.path)) {
          return true
        }
      }
      return false
    },
    archiveName: (state): string => {
      if (!state.path) {
        return ''
      }
      const parts = state.path.split(/[\\/]/).filter((part) => part.length > 0)
      return parts.length > 0 ? parts[parts.length - 1] : state.path
    },
  },
  actions: {
    async open(path: string, openOptions: { filenameEncoding?: string; password?: string } = {}): Promise<void> {
      const token = ++requestToken
      this.path = path
      this.info = null
      this.loading = true
      this.error = null
      this.query = ''
      this.appliedQuery = ''
      this.currentDir = ''
      this.mojibakeDismissed = false
      this.encoding = openOptions.filenameEncoding ?? 'auto'
      try {
        const info = await backend.openArchive(path, openOptions)
        if (token !== requestToken) {
          return
        }
        this.info = markRaw(info)
        const settings = useSettingsStore()
        settings.addRecent(path)
      } catch (error) {
        if (token !== requestToken) {
          return
        }
        this.info = null
        this.error = asFailure(error)
      } finally {
        if (token === requestToken) {
          this.loading = false
        }
      }
    },
    async retry(password?: string): Promise<void> {
      if (!this.path) {
        return
      }
      await this.open(this.path, { filenameEncoding: this.encoding === 'auto' ? undefined : this.encoding, password })
    },
    async setEncoding(encoding: string): Promise<void> {
      this.encoding = encoding
      this.mojibakeDismissed = false
      if (!this.path) {
        return
      }
      const token = ++requestToken
      this.loading = true
      this.error = null
      this.currentDir = ''
      try {
        const info = await backend.openArchive(this.path, encoding === 'auto' ? {} : { filenameEncoding: encoding })
        if (token !== requestToken) {
          return
        }
        this.info = markRaw(info)
      } catch (error) {
        if (token !== requestToken) {
          return
        }
        this.info = null
        this.error = asFailure(error)
      } finally {
        if (token === requestToken) {
          this.loading = false
        }
      }
    },
    setQuery(value: string): void {
      this.query = value
    },
    applyQuery(value: string): void {
      this.appliedQuery = value.trim()
    },
    enterDir(path: string): void {
      this.currentDir = path
      this.query = ''
      this.appliedQuery = ''
    },
    goRoot(): void {
      this.enterDir('')
    },
    goUp(): void {
      if (!this.currentDir) {
        return
      }
      const index = this.currentDir.lastIndexOf('/')
      this.currentDir = index < 0 ? '' : this.currentDir.slice(0, index)
      this.query = ''
      this.appliedQuery = ''
    },
    dismissMojibake(): void {
      this.mojibakeDismissed = true
    },
    reset(): void {
      requestToken += 1
      this.path = null
      this.info = null
      this.loading = false
      this.error = null
      this.query = ''
      this.appliedQuery = ''
      this.encoding = 'auto'
      this.currentDir = ''
      this.mojibakeDismissed = false
    },
  },
})
