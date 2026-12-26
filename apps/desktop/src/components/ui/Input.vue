<script setup lang="ts">
defineOptions({ inheritAttrs: false })

const model = defineModel<string>({ default: '' })

withDefaults(defineProps<{
  type?: string
  placeholder?: string
  disabled?: boolean
  invalid?: boolean
  size?: 'sm' | 'md'
}>(), {
  type: 'text',
  disabled: false,
  invalid: false,
  size: 'md',
})
</script>

<template>
  <span
    class="ak-input-wrap"
    :class="[`ak-input-wrap--${size}`, { 'ak-input-wrap--invalid': invalid, 'ak-input-wrap--disabled': disabled }]"
  >
    <span v-if="$slots.prefix" class="ak-input-prefix" aria-hidden="true">
      <slot name="prefix" />
    </span>
    <input
      v-model="model"
      class="ak-input"
      :type="type"
      :placeholder="placeholder"
      :disabled="disabled"
      :aria-invalid="invalid ? 'true' : undefined"
      v-bind="$attrs"
    />
    <span v-if="$slots.suffix" class="ak-input-suffix" aria-hidden="true">
      <slot name="suffix" />
    </span>
  </span>
</template>

<style scoped>
.ak-input-wrap {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  width: 100%;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  color: var(--text);
}

.ak-input-wrap:focus-within {
  border-color: var(--accent);
}

.ak-input-wrap:has(.ak-input:focus-visible) {
  outline: 2px solid var(--accent);
  outline-offset: 2px;
}

.ak-input-wrap--invalid {
  border-color: var(--danger);
}

.ak-input-wrap--disabled {
  opacity: 0.55;
}

.ak-input-wrap--sm {
  height: 30px;
  padding: 0 8px;
  font-size: 12px;
}

.ak-input-wrap--md {
  height: 36px;
  padding: 0 10px;
  font-size: 14px;
}

.ak-input {
  flex: 1;
  min-width: 0;
  height: 100%;
  border: 0;
  outline: none;
  background: none;
  color: inherit;
  font: inherit;
}

.ak-input::placeholder {
  color: var(--text-3);
}

.ak-input-prefix,
.ak-input-suffix {
  display: inline-flex;
  align-items: center;
  flex: none;
  color: var(--text-3);
}
</style>