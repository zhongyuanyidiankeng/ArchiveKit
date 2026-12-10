<template>
  <div class="shell">
    <nav class="rail">
      <span class="rail-brand">{{ t('app.name') }}</span>
      <RouterLink class="rail-link" to="/">{{ t('app.home') }}</RouterLink>
      <RouterLink class="rail-link" to="/tasks">{{ t('app.tasks') }}</RouterLink>
      <RouterLink class="rail-link" to="/settings">{{ t('app.settings') }}</RouterLink>
    </nav>
    <main class="content">
      <RouterView />
    </main>
  </div>
</template>

<script setup lang="ts">
import { RouterLink, RouterView } from 'vue-router'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>

<style scoped>
.shell {
  display: flex;
  height: 100%;
  background: var(--bg);
  color: var(--text);
}
.rail {
  width: 56px;
  flex: 0 0 56px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 12px 0;
  background: var(--surface);
  border-right: 1px solid var(--border);
  writing-mode: vertical-rl;
}
.rail-brand {
  font-weight: 600;
  color: var(--text);
}
.rail-link {
  color: var(--text-2);
  text-decoration: none;
  transition: color 150ms var(--ease);
}
.rail-link.router-link-active {
  color: var(--accent);
}
.content {
  flex: 1;
  padding: 24px;
  overflow: auto;
}
.content > * {
  max-width: 880px;
  margin: 0 auto;
}
</style>