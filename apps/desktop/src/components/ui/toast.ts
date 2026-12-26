import { createToastManager } from 'reka-ui'

export type ToastTone = 'info' | 'success' | 'warning' | 'danger'

export interface ToastData {
  tone: ToastTone
}

export interface ToastOptions {
  title?: string
  description?: string
  tone?: ToastTone
  duration?: number
}

/** 模块级管理器：可从任意 TS / 组件中调用 toast()，由 App.vue 中的 <Toast /> 承载渲染。 */
export const toastManager = createToastManager<ToastData>()

export function toast(options: ToastOptions): string {
  return toastManager.add({
    title: options.title,
    description: options.description,
    duration: options.duration,
    data: { tone: options.tone ?? 'info' },
  })
}