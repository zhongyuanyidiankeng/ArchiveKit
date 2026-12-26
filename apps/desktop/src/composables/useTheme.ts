import { computed, onScopeDispose, ref, watchEffect, type ComputedRef, type Ref } from 'vue'
import { useSettingsStore } from '../stores/settings'
import { applyTheme, resolveTheme, type ThemeName, type ThemePreference } from '../theme'

export const DARK_MODE_QUERY = '(prefers-color-scheme: dark)'

export interface UseThemeReturn {
  /** 用户偏好：system | light | dark（存在 settings store）。 */
  preference: ComputedRef<ThemePreference>
  /** 实际渲染主题：light | dark。 */
  resolved: ComputedRef<ThemeName>
  systemPrefersDark: Ref<boolean>
  setTheme: (preference: ThemePreference) => void
}

/**
 * 把主题偏好同步到 <html data-theme>，并在 system 模式下跟随
 * prefers-color-scheme 变化；组件卸载时清理监听。
 */
export function useTheme(): UseThemeReturn {
  const store = useSettingsStore()
  const systemPrefersDark = ref(false)

  if (typeof window !== 'undefined' && typeof window.matchMedia === 'function') {
    const mediaQuery = window.matchMedia(DARK_MODE_QUERY)
    systemPrefersDark.value = mediaQuery.matches
    const handleChange = (event: MediaQueryListEvent) => {
      systemPrefersDark.value = event.matches
    }
    mediaQuery.addEventListener('change', handleChange)
    onScopeDispose(() => {
      mediaQuery.removeEventListener('change', handleChange)
    })
  }

  const preference = computed<ThemePreference>(() => store.settings.theme)
  const resolved = computed<ThemeName>(() => resolveTheme(preference.value, systemPrefersDark.value))

  watchEffect(() => {
    if (typeof document !== 'undefined') {
      applyTheme(document.documentElement, resolved.value)
    }
  })

  return {
    preference,
    resolved,
    systemPrefersDark,
    setTheme: (value: ThemePreference) => store.setTheme(value),
  }
}