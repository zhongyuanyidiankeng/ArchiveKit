<script setup lang="ts">
import {
  DialogContent,
  DialogDescription,
  DialogOverlay,
  DialogPortal,
  DialogRoot,
  DialogTitle,
  DialogTrigger,
} from 'reka-ui'
import { X } from 'lucide-vue-next'
import IconButton from './IconButton.vue'
import { useEscapeClose } from '../../composables/useEscapeClose'

defineOptions({ inheritAttrs: false })

const open = defineModel<boolean>('open', { default: false })
useEscapeClose(open)

withDefaults(defineProps<{
  title?: string
  description?: string
  size?: 'sm' | 'md' | 'lg'
  closeLabel?: string
}>(), {
  size: 'md',
  closeLabel: 'Close',
})
</script>

<template>
  <DialogRoot v-model:open="open">
    <DialogTrigger v-if="$slots.trigger" as-child>
      <slot name="trigger" />
    </DialogTrigger>
    <DialogPortal>
      <DialogOverlay class="ak-dialog-overlay" />
      <DialogContent
        class="ak-dialog-content"
        :class="`ak-dialog-content--${size}`"
        v-bind="$attrs"
      >
        <header class="ak-dialog-header">
          <div class="ak-dialog-heading">
            <DialogTitle class="ak-dialog-title">
              <slot name="title">{{ title }}</slot>
            </DialogTitle>
            <DialogDescription v-if="description || $slots.description" class="ak-dialog-description">
              <slot name="description">{{ description }}</slot>
            </DialogDescription>
          </div>
          <IconButton :label="closeLabel" size="sm" @click="open = false">
            <X :size="16" aria-hidden="true" />
          </IconButton>
        </header>
        <div class="ak-dialog-body">
          <slot />
        </div>
        <footer v-if="$slots.footer" class="ak-dialog-footer">
          <slot name="footer" />
        </footer>
      </DialogContent>
    </DialogPortal>
  </DialogRoot>
</template>

<style scoped>
.ak-dialog-overlay {
  position: fixed;
  inset: 0;
  z-index: 50;
  background: var(--text);
  opacity: 0.45;
  animation: ak-fade-in 160ms var(--ease);
}

.ak-dialog-content {
  position: fixed;
  inset: 0;
  z-index: 51;
  margin: auto;
  height: fit-content;
  max-height: 85vh;
  overflow: auto;
  padding: 20px;
  background: var(--surface);
  color: var(--text);
  border: 1px solid var(--border);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow);
  animation: ak-pop-in 160ms var(--ease);
}

.ak-dialog-content--sm {
  width: min(92vw, 360px);
}

.ak-dialog-content--md {
  width: min(92vw, 480px);
}

.ak-dialog-content--lg {
  width: min(92vw, 640px);
}

.ak-dialog-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
}

.ak-dialog-heading {
  min-width: 0;
}

.ak-dialog-title {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  line-height: 1.4;
  color: var(--text);
}

.ak-dialog-description {
  margin-top: 4px;
  font-size: 12px;
  color: var(--text-2);
}

.ak-dialog-body {
  margin-top: 14px;
}

.ak-dialog-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  margin-top: 18px;
  padding-top: 14px;
  border-top: 1px solid var(--border);
}
</style>
