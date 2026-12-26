<template>
  <div v-if="standalone" class="standalone">
    <RouterView />
    <Toast :label="t('toast.label')" :close-label="t('common.close')" />
  </div>
  <div v-else class="shell">
    <nav class="rail" :aria-label="t('nav.label')">
      <RouterLink class="rail-brand" :to="{ name: 'home' }" :aria-label="t('app.name')">
        <Package :size="18" aria-hidden="true" />
      </RouterLink>
      <Tooltip v-for="item in navItems" :key="item.name" :content="item.label" side="right">
        <RouterLink
          class="rail-link"
          :class="{ 'is-active': route.name === item.name }"
          :to="item.to"
          :aria-label="item.label"
        >
          <component :is="item.icon" :size="20" aria-hidden="true" />
        </RouterLink>
      </Tooltip>
    </nav>
    <main class="content">
      <div class="content-inner">
        <RouterView />
      </div>
    </main>
    <CompressDrawer v-if="useNative" v-model:open="compressOpen" :initial-files="inputs" />
    <Toast :label="t('toast.label')" :close-label="t('common.close')" />
  </div>
</template>

<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { RouterLink, RouterView, useRoute, useRouter } from 'vue-router'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { listen } from '@tauri-apps/api/event'
import { backend, useNative } from './api'
import { toast } from './components/ui'
import CompressDrawer from './components/CompressDrawer.vue'
import { useArchiveStore } from './stores/archive'
import { useTasksStore } from './stores/tasks'
import { handleShellLaunch } from './lib/shell'
import { useI18n } from 'vue-i18n'
import { Home, ListTodo, Package, Settings } from 'lucide-vue-next'
import Toast from './components/ui/Toast.vue'
import Tooltip from './components/ui/Tooltip.vue'
import { useTheme } from './composables/useTheme'
import { useSettingsStore } from './stores/settings'

const { t, locale } = useI18n()
const route = useRoute()
const router = useRouter()
const archive = useArchiveStore()
const tasks = useTasksStore()
const inputs = ref<string[]>([])
const compressOpen = ref(false)
const settings = useSettingsStore()

useTheme()

const standalone = computed<boolean>(() => route.meta.standalone === true)

const navItems = computed(() => [
  { name: 'home', to: { name: 'home' }, label: t('nav.home'), icon: Home },
  { name: 'tasks', to: { name: 'tasks' }, label: t('nav.tasks'), icon: ListTodo },
  { name: 'settings', to: { name: 'settings' }, label: t('nav.settings'), icon: Settings },
])

const cleanups: (() => void)[] = []
let timer: ReturnType<typeof setTimeout> | undefined
async function receive(paths: string[], compress = false) {
  if (!paths.length) return
  try {
    if (!compress && paths.length === 1 && await backend.identifyArchive(paths[0])) {
      void archive.open(paths[0])
      await router.push({ name: 'archive' })
    } else {
      inputs.value = paths
      compressOpen.value = true
    }
  } catch {
    toast({ title: t('errors.Io'), tone: 'danger' })
  }
}

async function takeLaunches(): Promise<void> {
  try {
    for (const request of await backend.launchArgs()) {
      await handleShellLaunch(request, {
        pickDirectory: backend.pickDirectory,
        extract: async (archivePath, destDir) => {
          const { overwrite, intoFolder } = settings.settings
          await tasks.startExtract({ archivePath, destDir, overwrite, intoFolder })
          await router.push({ name: 'tasks' })
        },
        open: async (path) => {
          void archive.open(path)
          await router.push({ name: 'archive' })
        },
        compress: (paths) => {
          inputs.value = paths
          compressOpen.value = true
        },
      })
    }
  } catch {
    toast({ title: t('errors.Io'), tone: 'danger' })
  }
}

onMounted(async () => {
  if (settings.saveError) toast({ title: t('settings.saveError'), tone: 'danger' })
  if (!useNative || standalone.value) return
  cleanups.push(await getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === 'drop') void receive(payload.paths)
  }))
  cleanups.push(await listen('archivekit-launch', () => {
    clearTimeout(timer)
    timer = setTimeout(takeLaunches, 400)
  }))
  clearTimeout(timer)
  timer = setTimeout(takeLaunches, 400)
})

onUnmounted(() => {
  clearTimeout(timer)
  for (const dispose of cleanups) dispose()
})

watch(() => settings.saveError, (failed) => {
  if (failed) toast({ title: t('settings.saveError'), tone: 'danger' })
})

watch(
  () => settings.settings.language,
  (language) => {
    locale.value = language
  },
  { immediate: true },
)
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
}

.rail-brand {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 32px;
  height: 32px;
  color: var(--accent);
}

.rail-link {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  border-radius: var(--radius-sm);
  color: var(--text-2);
  transition: opacity 150ms var(--ease);
}

.rail-link:hover {
  color: var(--text);
}

.rail-link.is-active {
  background: var(--accent-soft);
  color: var(--accent);
}

.content {
  flex: 1;
  min-width: 0;
  padding: 24px;
  overflow: hidden;
  display: flex;
  justify-content: center;
}

.content-inner {
  width: 100%;
  max-width: 880px;
  min-width: 0;
  height: 100%;
}

.standalone {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 100%;
  height: 100%;
  background: var(--bg);
}
</style>
