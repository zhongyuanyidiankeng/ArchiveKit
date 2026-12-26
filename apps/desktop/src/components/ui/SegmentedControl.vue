<script setup lang="ts">
import { ToggleGroupItem, ToggleGroupRoot } from 'reka-ui'
import type { SegmentedOption } from './types'

const model = defineModel<string>()

withDefaults(defineProps<{
  options: SegmentedOption[]
  size?: 'sm' | 'md'
  disabled?: boolean
  ariaLabel?: string
}>(), {
  size: 'md',
  disabled: false,
})

function onValueChange(value: unknown): void {
  if (typeof value === 'string') {
    model.value = value
  }
}
</script>

<template>
  <ToggleGroupRoot
    type="single"
    class="ak-segmented"
    :class="`ak-segmented--${size}`"
    :model-value="model"
    :disabled="disabled"
    :aria-label="ariaLabel"
    @update:model-value="onValueChange"
  >
    <ToggleGroupItem
      v-for="option in options"
      :key="option.value"
      :value="option.value"
      :disabled="option.disabled"
      class="ak-segmented-item"
    >
      {{ option.label }}
    </ToggleGroupItem>
  </ToggleGroupRoot>
</template>

<style scoped>
.ak-segmented {
  display: inline-flex;
  align-items: center;
  gap: 2px;
  padding: 2px;
  background: var(--surface-2);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
}

.ak-segmented-item {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: none;
  color: var(--text-2);
  font-weight: 500;
  white-space: nowrap;
  cursor: pointer;
  transition:
    opacity 150ms var(--ease),
    transform 150ms var(--ease);
}

.ak-segmented-item:hover:not([data-disabled]) {
  opacity: 0.85;
}

.ak-segmented-item[data-disabled] {
  opacity: 0.45;
  cursor: not-allowed;
}

.ak-segmented-item[data-state='on'] {
  background: var(--surface);
  border-color: var(--border);
  color: var(--text);
}

.ak-segmented--sm .ak-segmented-item {
  height: 24px;
  padding: 0 8px;
  font-size: 12px;
}

.ak-segmented--md .ak-segmented-item {
  height: 28px;
  padding: 0 12px;
  font-size: 13px;
}
</style>