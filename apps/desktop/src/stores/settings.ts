import { defineStore } from 'pinia'
import type { Settings } from '../api/contract'
import { backend, useNative } from '../api'
import { browserStorage, readStoredTheme, writeStoredTheme, type ThemePreference } from '../theme'

export const DEFAULT_SETTINGS: Settings = {
  extractTarget: 'besideArchive',
  customDir: '',
  intoFolder: 'auto',
  overwrite: 'rename',
  openFolderAfter: false,
  theme: 'system',
  language: 'zh-CN',
  shellMenu: !useNative,
  autoCloseMini: true,
  recent: [],
}

let pendingSave = Promise.resolve()

function cloneSettings(settings: Settings): Settings {
  return { ...settings, recent: [...settings.recent] }
}

function scheduleSave(settings: Settings): void {
  const snapshot = cloneSettings(settings)
  const store = useSettingsStore()
  store.saving = true
  const saving = pendingSave.then(() => backend.saveSettings(snapshot))
  pendingSave = saving.then(() => { store.saveError = false }, () => { store.saveError = true })
  const current = pendingSave
  void current.then(() => {
    if (current === pendingSave) store.saving = false
  })
}

export const useSettingsStore = defineStore('settings', {
  state: () => ({
    settings: cloneSettings(DEFAULT_SETTINGS),
    loaded: false,
    saving: false,
    saveError: false,
  }),
  getters: {
    theme: (state): ThemePreference => state.settings.theme,
    language: (state): Settings['language'] => state.settings.language,
    recentTop: (state): string[] => state.settings.recent.slice(0, 8),
  },
  actions: {
    /** M6a：先从本地存储恢复主题偏好；M5 接入 Rust settings 命令后再由后端数据覆盖。 */
    restoreTheme(): void {
      this.settings.theme = readStoredTheme(browserStorage())
    },
    setTheme(theme: ThemePreference): void {
      this.settings.theme = theme
      writeStoredTheme(browserStorage(), theme)
      scheduleSave(this.settings)
    },
    async load(): Promise<void> {
      if (this.loaded) {
        return
      }
      try {
        const currentTheme = this.settings.theme
        await pendingSave
        const loaded = await backend.getSettings()
        this.settings = {
          ...cloneSettings(DEFAULT_SETTINGS),
          ...loaded,
          recent: loaded.recent.slice(0, 8),
          theme: useNative ? loaded.theme : currentTheme,
        }
      } catch {
        this.saveError = true
      }
      this.loaded = true
    },
    async reload(): Promise<void> {
      this.loaded = false
      await this.load()
    },
    update(patch: Partial<Settings>): void {
      this.settings = {
        ...this.settings,
        ...patch,
        recent: patch.recent ? patch.recent.slice(0, 8) : this.settings.recent,
      }
      scheduleSave(this.settings)
    },
    setLanguage(language: Settings['language']): void {
      this.settings.language = language
      scheduleSave(this.settings)
    },
    addRecent(path: string): void {
      const next = [path, ...this.settings.recent.filter((item) => item !== path)].slice(0, 8)
      this.settings.recent = next
      scheduleSave(this.settings)
    },
    clearRecent(): void {
      this.settings.recent = []
      scheduleSave(this.settings)
    },
  },
})
