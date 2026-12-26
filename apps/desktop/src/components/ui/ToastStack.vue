<script setup lang="ts">
import {
  ToastDescription,
  ToastPortal,
  ToastRoot,
  ToastTitle,
  ToastViewport,
  useToastManager,
} from 'reka-ui'
import { X } from 'lucide-vue-next'
import IconButton from './IconButton.vue'
import type { ToastData } from './toast'

withDefaults(defineProps<{
  closeLabel?: string
}>(), {
  closeLabel: 'Close',
})

const { toasts, close } = useToastManager<ToastData>()
</script>

<template>
  <ToastPortal>
    <ToastViewport class="ak-toast-viewport">
      <ToastRoot
        v-for="item in toasts"
        :key="item.id"
        :toast="item"
        class="ak-toast"
        :data-tone="item.data?.tone ?? 'info'"
      >
        <div class="ak-toast-body">
          <ToastTitle class="ak-toast-title" />
          <ToastDescription class="ak-toast-description" />
        </div>
        <IconButton :label="closeLabel" size="sm" @click="close(item.id)">
          <X :size="14" aria-hidden="true" />
        </IconButton>
      </ToastRoot>
    </ToastViewport>
  </ToastPortal>
</template>

<!-- ToastViewport / ToastRoot 由 reka-ui Teleport 到 body，scoped 样式无法命中 → 使用 ak- 前缀的全局类。 -->
<style>
.ak-toast-viewport {
  position: fixed;
  right: 16px;
  bottom: 16px;
  z-index: 60;
  display: flex;
  flex-direction: column;
  gap: 8px;
  width: 320px;
  max-width: calc(100vw - 32px);
  margin: 0;
  padding: 0;
  list-style: none;
  outline: none;
  pointer-events: none;
}

.ak-toast {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 10px 12px;
  background: var(--surface);
  color: var(--text);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  pointer-events: auto;
  animation: ak-fade-in 160ms var(--ease);
}

.ak-toast[data-tone='success'] {
  border-color: var(--success);
}

.ak-toast[data-tone='warning'] {
  border-color: var(--warning);
}

.ak-toast[data-tone='danger'] {
  border-color: var(--danger);
}

.ak-toast-body {
  flex: 1;
  min-width: 0;
}

.ak-toast-title {
  font-size: 13px;
  font-weight: 600;
  line-height: 1.4;
  color: var(--text);
}

.ak-toast-description {
  margin-top: 2px;
  font-size: 12px;
  line-height: 1.4;
  color: var(--text-2);
}
</style>