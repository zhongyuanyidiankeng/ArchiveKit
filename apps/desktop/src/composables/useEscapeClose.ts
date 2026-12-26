import { onScopeDispose, watch, type Ref } from 'vue'

/**
 * 捕获阶段监听 Esc，确保一次 Esc 就能关闭 Drawer / Dialog。
 * reka-ui 的 Tooltip 也是 DismissableLayer，焦点停在带 Tooltip 的图标按钮上时
 * 会先消费 Esc（只关 Tooltip），因此这里用 capture 监听抢先关闭最外层弹层。
 */
export function useEscapeClose(open: Ref<boolean>): void {
  function onKeydown(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || !open.value) {
      return
    }
    event.preventDefault()
    event.stopPropagation()
    open.value = false
  }

  watch(
    open,
    (value) => {
      if (typeof document === 'undefined') {
        return
      }
      if (value) {
        document.addEventListener('keydown', onKeydown, true)
      } else {
        document.removeEventListener('keydown', onKeydown, true)
      }
    },
    { immediate: true },
  )

  onScopeDispose(() => {
    if (typeof document !== 'undefined') {
      document.removeEventListener('keydown', onKeydown, true)
    }
  })
}