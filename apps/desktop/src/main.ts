import { createApp } from 'vue'
import { createPinia } from 'pinia'
import { createRouter, createWebHashHistory } from 'vue-router'
import App from './App.vue'
import { i18n } from './i18n'
import { useSettingsStore } from './stores/settings'
import { applyTheme, resolveTheme } from './theme'
import './styles/base.css'

// vue-router 使用 hash 模式：Tauri 打包后走自定义协议，history 模式会 404。
const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'home', component: () => import('./views/Home.vue') },
    { path: '/archive', name: 'archive', component: () => import('./views/Archive.vue') },
    { path: '/tasks', name: 'tasks', component: () => import('./views/Tasks.vue') },
    { path: '/settings', name: 'settings', component: () => import('./views/Settings.vue') },
    { path: '/mini', name: 'mini', meta: { standalone: true }, component: () => import('./views/MiniProgress.vue') },
  ],
})

const pinia = createPinia()
const settings = useSettingsStore(pinia)
// 挂载前先恢复并应用主题，避免首屏闪烁；system 模式随后由 useTheme() 监听跟随。
settings.restoreTheme()
const prefersDark = typeof window !== 'undefined' && typeof window.matchMedia === 'function'
  ? window.matchMedia('(prefers-color-scheme: dark)').matches
  : false
applyTheme(document.documentElement, resolveTheme(settings.settings.theme, prefersDark))

const app = createApp(App).use(pinia).use(router).use(i18n)
void Promise.all([settings.load(), router.isReady()]).then(() => {
  app.mount('#app')
})
