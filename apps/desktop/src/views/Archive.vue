<template>
  <section class="page">
    <p class="page-hint">{{ t('archive.placeholder') }}</p>
  </section>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<style scoped>
.page-hint {
  color: var(--text-2);
  margin: 0;
}
</style>