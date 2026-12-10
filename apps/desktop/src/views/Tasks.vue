<template>
  <section class="page">
    <h1 class="page-title">{{ t('app.tasks') }}</h1>
    <p class="page-hint">{{ t('tasks.placeholder') }}</p>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<style scoped>
.page-title {
  font-size: 20px;
  font-weight: 600;
  margin: 0 0 8px;
}
.page-hint {
  color: var(--text-2);
  margin: 0;
}
</style>