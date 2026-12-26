<script setup lang="ts">
import { computed } from 'vue'
import { ProgressIndicator, ProgressRoot } from 'reka-ui'

const props = withDefaults(defineProps<{
  value?: number | null
  max?: number
  size?: 'sm' | 'md'
  label?: string
  showValue?: boolean
}>(), {
  value: null,
  max: 100,
  size: 'md',
  showValue: false,
})

const safeMax = computed(() => (typeof props.max === 'number' && props.max > 0 ? props.max : 100))

const clamped = computed<number | null>(() => {
  const v = props.value
  if (typeof v !== 'number' || !Number.isFinite(v)) {
    return null
  }
  return Math.min(Math.max(v, 0), safeMax.value)
})

const percent = computed(() => (clamped.value === null ? 0 : (clamped.value / safeMax.value) * 100))

const indicatorStyle = computed(() => ({ transform: `scaleX(${percent.value / 100})` }))
</script>

<template>
  <div class="ak-progress" :class="`ak-progress--${size}`">
    <ProgressRoot
      class="ak-progress-track"
      :model-value="clamped"
      :max="safeMax"
      :aria-label="label"
    >
      <ProgressIndicator class="ak-progress-indicator" :style="indicatorStyle" />
    </ProgressRoot>
    <span v-if="showValue" class="ak-progress-value">{{ Math.round(percent) }}%</span>
  </div>
</template>

<style scoped>
.ak-progress {
  display: flex;
  align-items: center;
  gap: 8px;
  width: 100%;
}

.ak-progress-track {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  background: var(--surface-2);
  border-radius: var(--radius-sm);
}

.ak-progress--sm .ak-progress-track {
  height: 4px;
}

.ak-progress--md .ak-progress-track {
  height: 6px;
}

.ak-progress-indicator {
  width: 100%;
  height: 100%;
  background: var(--accent);
  transform-origin: left center;
  transition: transform 160ms var(--ease);
}

.ak-progress-value {
  flex: none;
  min-width: 3ch;
  text-align: right;
  font-size: 12px;
  color: var(--text-2);
  font-variant-numeric: tabular-nums;
}
</style>