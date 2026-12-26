<script setup lang="ts">
import { TooltipContent, TooltipPortal, TooltipProvider, TooltipRoot, TooltipTrigger } from 'reka-ui'

withDefaults(defineProps<{
  content?: string
  side?: 'top' | 'right' | 'bottom' | 'left'
  delayDuration?: number
  disabled?: boolean
}>(), {
  side: 'top',
  delayDuration: 300,
  disabled: false,
})
</script>

<template>
  <TooltipProvider :delay-duration="delayDuration">
    <TooltipRoot :disabled="disabled">
      <TooltipTrigger as-child>
        <slot />
      </TooltipTrigger>
      <TooltipPortal>
        <TooltipContent class="ak-tooltip" :side="side" :side-offset="6" :collision-padding="8">
          <slot name="content">{{ content }}</slot>
        </TooltipContent>
      </TooltipPortal>
    </TooltipRoot>
  </TooltipProvider>
</template>

<!-- reka-ui 通过 Portal 渲染到 body，scoped 样式无法命中 → 使用 ak- 前缀的全局类。 -->
<style>
.ak-tooltip {
  z-index: 70;
  max-width: 240px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--text);
  color: var(--bg);
  font-size: 12px;
  line-height: 1.4;
  box-shadow: var(--shadow);
  pointer-events: none;
  animation: ak-fade-in 150ms var(--ease);
}
</style>