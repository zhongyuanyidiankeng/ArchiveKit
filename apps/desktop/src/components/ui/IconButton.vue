<script setup lang="ts">
import Tooltip from './Tooltip.vue'

defineOptions({ inheritAttrs: false })

withDefaults(defineProps<{
  label: string
  variant?: 'ghost' | 'secondary'
  size?: 'sm' | 'md'
  disabled?: boolean
}>(), {
  variant: 'ghost',
  size: 'md',
  disabled: false,
})
</script>

<template>
  <Tooltip :content="label" side="top">
    <button
      type="button"
      class="ak-icon-button"
      :class="[`ak-icon-button--${variant}`, `ak-icon-button--${size}`]"
      :aria-label="label"
      :disabled="disabled"
      v-bind="$attrs"
    >
      <slot />
    </button>
  </Tooltip>
</template>

<style scoped>
.ak-icon-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex: none;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  background: none;
  color: var(--text-2);
  cursor: pointer;
  transition:
    opacity 150ms var(--ease),
    transform 150ms var(--ease);
}

.ak-icon-button:hover:not(:disabled) {
  opacity: 0.85;
}

.ak-icon-button:active:not(:disabled) {
  transform: scale(0.96);
}

.ak-icon-button:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.ak-icon-button--ghost {
  background: none;
  color: var(--text-2);
}

.ak-icon-button--ghost:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--text);
}

.ak-icon-button--secondary {
  background: var(--surface);
  border-color: var(--border);
  color: var(--text);
}

.ak-icon-button--sm {
  width: 28px;
  height: 28px;
}

.ak-icon-button--md {
  width: 32px;
  height: 32px;
}
</style>