<template>
  <section class="mini">
    <p class="mini-hint">{{ t('mini.placeholder') }}</p>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<style scoped>
.mini {
  padding: 16px;
  background: var(--surface);
}
.mini-hint {
  color: var(--text-2);
  margin: 0;
}
</style>