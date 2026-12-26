<script setup lang="ts">
withDefaults(defineProps<{
  tone?: 'neutral' | 'accent' | 'success' | 'warning' | 'danger'
  size?: 'sm' | 'md'
}>(), {
  tone: 'neutral',
  size: 'sm',
})
</script>

<template>
  <span class="ak-badge" :class="[`ak-badge--${tone}`, `ak-badge--${size}`]">
    <slot />
  </span>
</template>

<style scoped>
.ak-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-sm);
  background: var(--surface-2);
  color: var(--text-2);
  font-weight: 500;
  line-height: 1;
  white-space: nowrap;
  font-variant-numeric: tabular-nums;
}

.ak-badge--sm {
  padding: 3px 6px;
  font-size: 11px;
}

.ak-badge--md {
  padding: 4px 8px;
  font-size: 12px;
}

.ak-badge--accent {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}

.ak-badge--success {
  border-color: var(--success);
  color: var(--success);
}

.ak-badge--warning {
  border-color: var(--warning);
  color: var(--warning);
}

.ak-badge--danger {
  border-color: var(--danger);
  color: var(--danger);
}
</style>