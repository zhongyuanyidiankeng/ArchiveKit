<script setup lang="ts">
import {
  ContextMenuContent,
  ContextMenuItem,
  ContextMenuPortal,
  ContextMenuRoot,
  ContextMenuSeparator,
  ContextMenuTrigger,
} from 'reka-ui'
import type { ContextMenuItemDef } from './types'

withDefaults(defineProps<{
  items: ContextMenuItemDef[]
}>(), {})

const emit = defineEmits<{
  (e: 'select', key: string): void
}>()
</script>

<template>
  <ContextMenuRoot>
    <ContextMenuTrigger as-child>
      <slot />
    </ContextMenuTrigger>
    <ContextMenuPortal>
      <ContextMenuContent class="ak-context-menu" :collision-padding="8">
        <template v-for="item in items" :key="item.key">
          <ContextMenuSeparator v-if="item.separatorBefore" class="ak-context-separator" />
          <ContextMenuItem
            class="ak-context-item"
            :class="{ 'ak-context-item--danger': item.danger }"
            :disabled="item.disabled"
            @select="emit('select', item.key)"
          >
            <component :is="item.icon" v-if="item.icon" :size="14" aria-hidden="true" />
            <span class="ak-context-label">{{ item.label }}</span>
            <span v-if="item.shortcut" class="ak-context-shortcut">{{ item.shortcut }}</span>
          </ContextMenuItem>
        </template>
      </ContextMenuContent>
    </ContextMenuPortal>
  </ContextMenuRoot>
</template>

<!-- ContextMenuContent 由 reka-ui Popper 渲染到 body，scoped 样式无法命中 → 使用 ak- 前缀的全局类。 -->
<style>
.ak-context-menu {
  z-index: 70;
  min-width: 168px;
  padding: 4px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  box-shadow: var(--shadow);
  animation: ak-fade-in 150ms var(--ease);
}

.ak-context-item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  color: var(--text);
  font-size: 13px;
  line-height: 1.4;
  outline: none;
  cursor: default;
  user-select: none;
}

.ak-context-item[data-highlighted] {
  background: var(--surface-2);
}

.ak-context-item[data-disabled] {
  opacity: 0.45;
}

.ak-context-item--danger {
  color: var(--danger);
}

.ak-context-label {
  flex: 1;
  min-width: 0;
}

.ak-context-shortcut {
  flex: none;
  color: var(--text-3);
  font-size: 12px;
  font-variant-numeric: tabular-nums;
}

.ak-context-separator {
  height: 1px;
  margin: 4px 0;
  background: var(--border);
}
</style>