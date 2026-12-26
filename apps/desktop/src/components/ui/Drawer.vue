<script setup lang="ts">
import {
  DrawerContent,
  DrawerDescription,
  DrawerOverlay,
  DrawerPortal,
  DrawerRoot,
  DrawerTitle,
  DrawerTrigger,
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
  side?: 'right' | 'left'
  width?: string
  closeLabel?: string
}>(), {
  side: 'right',
  width: '420px',
  closeLabel: 'Close',
})
</script>

<template>
  <DrawerRoot v-model:open="open">
    <DrawerTrigger v-if="$slots.trigger" as-child>
      <slot name="trigger" />
    </DrawerTrigger>
    <DrawerPortal>
      <DrawerOverlay class="ak-drawer-overlay" />
      <DrawerContent
        class="ak-drawer-content"
        :class="`ak-drawer-content--${side}`"
        :style="{ width }"
        v-bind="$attrs"
      >
        <header class="ak-drawer-header">
          <div class="ak-drawer-heading">
            <DrawerTitle class="ak-drawer-title">
              <slot name="title">{{ title }}</slot>
            </DrawerTitle>
            <DrawerDescription v-if="description || $slots.description" class="ak-drawer-description">
              <slot name="description">{{ description }}</slot>
            </DrawerDescription>
          </div>
          <IconButton :label="closeLabel" size="sm" @click="open = false">
            <X :size="16" aria-hidden="true" />
          </IconButton>
        </header>
        <div class="ak-drawer-body">
          <slot />
        </div>
        <footer v-if="$slots.footer" class="ak-drawer-footer">
          <slot name="footer" />
        </footer>
      </DrawerContent>
    </DrawerPortal>
  </DrawerRoot>
</template>

<style scoped>
.ak-drawer-overlay {
  position: fixed;
  inset: 0;
  z-index: 50;
  background: var(--text);
  opacity: 0.45;
  animation: ak-fade-in 160ms var(--ease);
}

.ak-drawer-content {
  position: fixed;
  top: 0;
  bottom: 0;
  z-index: 51;
  display: flex;
  flex-direction: column;
  max-width: 92vw;
  background: var(--surface);
  color: var(--text);
  box-shadow: var(--shadow);
  animation: ak-slide-in-right 180ms var(--ease);
}

.ak-drawer-content--right {
  right: 0;
  border-left: 1px solid var(--border);
}

.ak-drawer-content--left {
  left: 0;
  border-right: 1px solid var(--border);
  animation-name: ak-slide-in-left;
}

.ak-drawer-header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 18px 18px 12px;
  border-bottom: 1px solid var(--border);
}

.ak-drawer-heading {
  min-width: 0;
}

.ak-drawer-title {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  line-height: 1.4;
}

.ak-drawer-description {
  margin-top: 4px;
  font-size: 12px;
  color: var(--text-2);
}

.ak-drawer-body {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 16px 18px;
}

.ak-drawer-footer {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 18px 16px;
  border-top: 1px solid var(--border);
}
</style>
