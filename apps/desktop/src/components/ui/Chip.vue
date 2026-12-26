<script setup lang="ts">
import { X } from 'lucide-vue-next'

withDefaults(defineProps<{
  label?: string
  tone?: 'neutral' | 'accent'
  closable?: boolean
  disabled?: boolean
  removeLabel?: string
}>(), {
  tone: 'neutral',
  closable: false,
  disabled: false,
  removeLabel: 'Remove',
})

const emit = defineEmits<{
  (e: 'close'): void
}>()
</script>

<template>
  <span class="ak-chip" :class="`ak-chip--${tone}`">
    <span class="ak-chip-label"><slot>{{ label }}</slot></span>
    <button
      v-if="closable"
      type="button"
      class="ak-chip-close"
      :disabled="disabled"
      :aria-label="removeLabel"
      @click="emit('close')"
    >
      <X :size="12" aria-hidden="true" />
    </button>
  </span>
</template>

<style scoped>
.ak-chip {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  max-width: 220px;
  height: 24px;
  padding: 0 8px;
  background: var(--surface-2);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  color: var(--text-2);
  font-size: 12px;
  line-height: 1;
}

.ak-chip--accent {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}

.ak-chip-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.ak-chip-close {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 16px;
  height: 16px;
  margin-right: -4px;
  border-radius: var(--radius-sm);
  background: none;
  color: inherit;
  cursor: pointer;
  opacity: 0.7;
  transition: opacity 150ms var(--ease);
}

.ak-chip-close:hover:not(:disabled) {
  opacity: 1;
}

.ak-chip-close:disabled {
  cursor: not-allowed;
  opacity: 0.4;
}
</style>