/**
 * 主题纯逻辑（不依赖 Vue / DOM，可在 Node 中直接单测）。
 * 主题偏好来自 settings store（system | light | dark），
 * 解析结果写到 <html data-theme="light|dark">。
 */

export type ThemePreference = 'system' | 'light' | 'dark'
export type ThemeName = 'light' | 'dark'

export const THEME_ATTRIBUTE = 'data-theme'
export const THEME_STORAGE_KEY = 'archivekit.theme'

export function isThemePreference(value: unknown): value is ThemePreference {
  return value === 'system' || value === 'light' || value === 'dark'
}

/** 把偏好与系统深浅色合并为实际主题。 */
export function resolveTheme(preference: ThemePreference, systemPrefersDark: boolean): ThemeName {
  if (preference === 'system') {
    return systemPrefersDark ? 'dark' : 'light'
  }
  return preference
}

export interface ThemeElement {
  setAttribute(name: string, value: string): void
}

export function applyTheme(element: ThemeElement, theme: ThemeName): void {
  element.setAttribute(THEME_ATTRIBUTE, theme)
}

export interface ThemeStorage {
  getItem(key: string): string | null
  setItem(key: string, value: string): void
}

export function browserStorage(): ThemeStorage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage
  } catch {
    return null
  }
}

export function readStoredTheme(storage: ThemeStorage | null | undefined): ThemePreference {
  if (!storage) {
    return 'system'
  }
  try {
    const raw = storage.getItem(THEME_STORAGE_KEY)
    return isThemePreference(raw) ? raw : 'system'
  } catch {
    return 'system'
  }
}

export function writeStoredTheme(storage: ThemeStorage | null | undefined, preference: ThemePreference): void {
  if (!storage) {
    return
  }
  try {
    storage.setItem(THEME_STORAGE_KEY, preference)
  } catch {
    // 存储不可用时忽略，主题仍在本次会话内生效。
  }
}