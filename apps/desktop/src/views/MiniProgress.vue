<script setup lang="ts">
import { computed, onMounted, onScopeDispose, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { LoaderCircle } from 'lucide-vue-next'
import { toast } from '../components/ui'
import TaskCard from '../components/TaskCard.vue'
import { backend, useNative } from '../api'
import { MINI_AUTO_CLOSE_MS, shouldCloseMini } from '../lib/mini'
import { useSettingsStore } from '../stores/settings'
import { useTasksStore, type TaskItem } from '../stores/tasks'

const { t } = useI18n()
const settings = useSettingsStore()
const tasks = useTasksStore()

const task = computed<TaskItem | undefined>(() => tasks.miniTask)
const failed = ref(false)
let disposed = false
let frameSent = false

onMounted(async () => {
  if (!useNative) return
  try {
    await backend.attachActiveTask((event) => {
      if (disposed) return
      tasks.applyEvent(event)
      if (!frameSent && ((event.type === 'progress' && event.bytesDone > 0) || event.type === 'done')) {
        frameSent = true
        requestAnimationFrame(() => requestAnimationFrame(() => {
          if (!disposed && document.visibilityState === 'visible') void backend.miniFrame().catch(() => {})
        }))
      }
    })
  } catch {
    failed.value = true
  }
})

let autoCloseTimer: ReturnType<typeof setTimeout> | null = null

function clearAutoClose(): void {
  if (autoCloseTimer !== null) {
    clearTimeout(autoCloseTimer)
    autoCloseTimer = null
  }
}

watch(
  () => shouldCloseMini(tasks.items, settings.settings.autoCloseMini) ? task.value?.id : undefined,
  (id) => {
    clearAutoClose()
    if (id) {
      autoCloseTimer = setTimeout(() => {
        autoCloseTimer = null
        void backend.closeMiniWindow(id).catch(showError)
      }, MINI_AUTO_CLOSE_MS)
    }
  },
  { immediate: true },
)

onScopeDispose(() => {
  disposed = true
  clearAutoClose()
})

function showError(): void {
  toast({ title: t('errors.Internal'), tone: 'danger' })
}

async function retry(password: string): Promise<void> {
  const id = task.value?.id
  if (!id || !password) return
  if (!useNative) return tasks.retryPassword(id, password)
  try {
    await backend.retryMini(id, password)
    tasks.removeTask(id)
  } catch {
    showError()
  }
}

async function openFolder(): Promise<void> {
  if (!task.value) {
    return
  }
  try {
    const ok = await tasks.openFolder(task.value)
    if (ok) {
      toast({ title: t('tasks.openFolderDone'), tone: 'success' })
    }
  } catch {
    toast({ title: t('tasks.openFolderFailed'), tone: 'danger' })
  }
}

function cancelTask(): void {
  if (task.value) {
    if (useNative) void backend.cancelTask(task.value.id).catch(showError)
    else tasks.cancelTask(task.value.id)
  }
}

function removeTask(): void {
  const id = task.value?.id
  if (!id) return
  if (useNative) void backend.dismissMini(id).then(() => tasks.removeTask(id)).catch(showError)
  else tasks.removeTask(id)
}
</script>

<template>
  <section class="mini" role="region" :aria-label="t('mini.regionLabel')" :data-status="task?.status ?? 'idle'">
    <TaskCard
      v-if="task"
      :key="task.id"
      :task="task"
      @retry="retry"
      @open-folder="openFolder"
      @cancel="cancelTask"
      @remove="removeTask"
    />
    <div v-else class="mini-empty">
      <LoaderCircle v-if="!failed" class="mini-empty-icon" :size="22" aria-hidden="true" />
      <p class="mini-empty-title">{{ failed ? t('errors.Internal') : t('mini.idleTitle') }}</p>
      <p v-if="!failed" class="mini-empty-hint">{{ t('mini.idleHint') }}</p>
    </div>
  </section>
</template>

<style scoped>
.mini {
  width: 420px;
  height: 180px;
  box-sizing: border-box;
  padding: 12px;
  overflow: hidden;
  background: var(--bg);
  color: var(--text);
}

.mini :deep(.task-card) {
  height: 100%;
  box-sizing: border-box;
  gap: 6px;
  padding: 10px 12px;
  overflow: hidden;
}

.mini :deep(.task-meta),
.mini :deep(.task-actions) {
  flex-wrap: nowrap;
  min-width: 0;
  white-space: nowrap;
}

.mini :deep(form.task-actions) {
  flex: 1;
}

.mini :deep(.ak-input-wrap),
.mini :deep(.ak-input) {
  min-width: 0;
}

.mini-empty {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 4px;
  height: 100%;
  text-align: center;
  color: var(--text-2);
}

.mini-empty-icon {
  color: var(--text-3);
}

.mini-empty-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}

.mini-empty-hint {
  font-size: 12px;
  color: var(--text-2);
}
</style>
