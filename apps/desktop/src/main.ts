import { createApp } from 'vue'
import { createPinia } from 'pinia'
import { createRouter, createWebHashHistory } from 'vue-router'
import App from './App.vue'
import { i18n } from './i18n'
import './styles/base.css'

// vue-router 使用 hash 模式：Tauri 打包后走自定义协议，history 模式会 404。
const router = createRouter({
  history: createWebHashHistory(),
  routes: [
    { path: '/', name: 'home', component: () => import('./views/Home.vue') },
    { path: '/archive', name: 'archive', component: () => import('./views/Archive.vue') },
    { path: '/tasks', name: 'tasks', component: () => import('./views/Tasks.vue') },
    { path: '/settings', name: 'settings', component: () => import('./views/Settings.vue') },
    { path: '/mini', name: 'mini', component: () => import('./views/MiniProgress.vue') },
  ],
})

createApp(App).use(createPinia()).use(router).use(i18n).mount('#app')