<script setup lang="ts">
import { SwitchRoot, SwitchThumb } from 'reka-ui'

defineOptions({ inheritAttrs: false })

const model = defineModel<boolean>({ default: false })

withDefaults(defineProps<{
  disabled?: boolean
  id?: string
  label?: string
}>(), {
  disabled: false,
})
</script>

<template>
  <label class="ak-switch-field" :class="{ 'ak-switch-field--bare': !label && !$slots.default }">
    <SwitchRoot
      :id="id"
      v-model="model"
      class="ak-switch"
      :disabled="disabled"
      v-bind="$attrs"
    >
      <SwitchThumb class="ak-switch-thumb" />
    </SwitchRoot>
    <span v-if="label || $slots.default" class="ak-switch-label">
      <slot>{{ label }}</slot>
    </span>
  </label>
</template>

<style scoped>
.ak-switch-field {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
  color: var(--text);
  font-size: 14px;
}

.ak-switch {
  position: relative;
  display: inline-flex;
  align-items: center;
  flex: none;
  width: 36px;
  height: 20px;
  padding: 2px;
  background: var(--surface-2);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  cursor: pointer;
  transition: opacity 150ms var(--ease);
}

.ak-switch:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.ak-switch[data-state='checked'] {
  background: var(--accent);
  border-color: var(--accent);
}

.ak-switch-thumb {
  display: block;
  width: 14px;
  height: 14px;
  background: var(--text-3);
  border-radius: var(--radius);
  transform: translateX(0);
  transition: transform 160ms var(--ease);
}

.ak-switch[data-state='checked'] .ak-switch-thumb {
  background: var(--on-accent);
  transform: translateX(16px);
}

.ak-switch-label {
  user-select: none;
}
</style>