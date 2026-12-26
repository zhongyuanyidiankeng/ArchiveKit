<script setup lang="ts">
import { LoaderCircle } from 'lucide-vue-next'

defineOptions({ inheritAttrs: false })

withDefaults(defineProps<{
  variant?: 'primary' | 'secondary' | 'ghost' | 'danger'
  size?: 'sm' | 'md'
  disabled?: boolean
  loading?: boolean
  type?: 'button' | 'submit' | 'reset'
  block?: boolean
}>(), {
  variant: 'primary',
  size: 'md',
  disabled: false,
  loading: false,
  type: 'button',
  block: false,
})

const emit = defineEmits<{
  (e: 'click', event: MouseEvent): void
}>()
</script>

<template>
  <button
    :type="type"
    class="ak-button"
    :class="[`ak-button--${variant}`, `ak-button--${size}`, { 'ak-button--block': block }]"
    :disabled="disabled || loading"
    :aria-busy="loading ? 'true' : undefined"
    v-bind="$attrs"
    @click="emit('click', $event)"
  >
    <LoaderCircle v-if="loading" class="ak-button-icon" :size="16" aria-hidden="true" />
    <slot />
  </button>
</template>

<style scoped>
.ak-button {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  border: 1px solid transparent;
  border-radius: var(--radius-sm);
  font: inherit;
  font-weight: 500;
  white-space: nowrap;
  user-select: none;
  cursor: pointer;
  transition:
    opacity 150ms var(--ease),
    transform 150ms var(--ease);
}

.ak-button:hover:not(:disabled) {
  opacity: 0.9;
}

.ak-button:active:not(:disabled) {
  transform: scale(0.98);
}

.ak-button:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.ak-button--primary {
  background: var(--accent);
  border-color: var(--accent);
  color: var(--on-accent);
}

.ak-button--secondary {
  background: var(--surface);
  border-color: var(--border);
  color: var(--text);
}

.ak-button--ghost {
  background: none;
  border-color: transparent;
  color: var(--text-2);
}

.ak-button--danger {
  background: var(--danger);
  border-color: var(--danger);
  color: var(--on-accent);
}

.ak-button--sm {
  height: 30px;
  padding: 0 10px;
  font-size: 12px;
}

.ak-button--md {
  height: 36px;
  padding: 0 14px;
  font-size: 14px;
}

.ak-button--block {
  width: 100%;
}

.ak-button-icon {
  flex: none;
}
</style>