<script setup lang="ts">
import {
  ScrollAreaCorner,
  ScrollAreaRoot,
  ScrollAreaScrollbar,
  ScrollAreaThumb,
  ScrollAreaViewport,
} from 'reka-ui'

withDefaults(defineProps<{
  type?: 'auto' | 'always' | 'scroll' | 'hover' | 'glimpse'
  orientation?: 'vertical' | 'horizontal' | 'both'
  scrollHideDelay?: number
}>(), {
  type: 'hover',
  orientation: 'vertical',
  scrollHideDelay: 300,
})
</script>

<template>
  <ScrollAreaRoot class="ak-scroll-area" :type="type" :scroll-hide-delay="scrollHideDelay">
    <ScrollAreaViewport class="ak-scroll-viewport">
      <slot />
    </ScrollAreaViewport>
    <ScrollAreaScrollbar
      v-if="orientation !== 'horizontal'"
      class="ak-scrollbar"
      orientation="vertical"
    >
      <ScrollAreaThumb class="ak-scroll-thumb" />
    </ScrollAreaScrollbar>
    <ScrollAreaScrollbar
      v-if="orientation !== 'vertical'"
      class="ak-scrollbar ak-scrollbar--horizontal"
      orientation="horizontal"
    >
      <ScrollAreaThumb class="ak-scroll-thumb" />
    </ScrollAreaScrollbar>
    <ScrollAreaCorner />
  </ScrollAreaRoot>
</template>

<style scoped>
.ak-scroll-area {
  position: relative;
  overflow: hidden;
}

.ak-scroll-viewport {
  width: 100%;
  height: 100%;
}

.ak-scrollbar {
  display: flex;
  flex: none;
  width: 8px;
  padding: 1px;
  touch-action: none;
  user-select: none;
  background: none;
  z-index: 1;
}

.ak-scrollbar--horizontal {
  flex-direction: column;
  width: auto;
  height: 8px;
}

.ak-scroll-thumb {
  position: relative;
  flex: 1;
  background: var(--border);
  border-radius: var(--radius-sm);
}

.ak-scroll-thumb:hover {
  background: var(--text-3);
}
</style>