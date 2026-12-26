<script setup lang="ts">
import { computed, type Component } from 'vue'
import { Inbox } from 'lucide-vue-next'

const props = withDefaults(defineProps<{
  title: string
  description?: string
  icon?: Component
}>(), {})

const iconComponent = computed<Component>(() => props.icon ?? Inbox)
</script>

<template>
  <div class="ak-empty">
    <div class="ak-empty-icon" aria-hidden="true">
      <slot name="icon">
        <component :is="iconComponent" :size="28" />
      </slot>
    </div>
    <p class="ak-empty-title">{{ title }}</p>
    <p v-if="description || $slots.description" class="ak-empty-description">
      <slot name="description">{{ description }}</slot>
    </p>
    <div v-if="$slots.default" class="ak-empty-action">
      <slot />
    </div>
  </div>
</template>

<style scoped>
.ak-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 32px 24px;
  text-align: center;
  color: var(--text-2);
}

.ak-empty-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 56px;
  height: 56px;
  margin-bottom: 4px;
  border-radius: var(--radius-lg);
  background: var(--surface-2);
  border: 1px solid var(--border);
  color: var(--text-3);
}

.ak-empty-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}

.ak-empty-description {
  max-width: 360px;
  font-size: 12px;
  color: var(--text-2);
}

.ak-empty-action {
  margin-top: 8px;
}
</style>