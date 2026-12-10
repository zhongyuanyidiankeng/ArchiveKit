import { defineStore } from 'pinia'
import type { Settings } from '../api/contract'

export const DEFAULT_SETTINGS: Settings = {
  extractTarget: 'besideArchive',
  customDir: '',
  intoFolder: 'auto',
  overwrite: 'rename',
  openFolderAfter: false,
  theme: 'system',
  language: 'zh-CN',
  shellMenu: true,
  autoCloseMini: true,
  recent: [],
}

export const useSettingsStore = defineStore('settings', {
  state: () => ({ settings: { ...DEFAULT_SETTINGS } }),
})