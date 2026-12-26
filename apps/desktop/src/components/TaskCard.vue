<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { FileArchive, FolderOpen, Package, Trash2, X } from 'lucide-vue-next'
import { Badge, Button, Input, Progress } from './ui'
import { formatBytes, formatDuration } from '../lib/format'
import type { TaskItem } from '../stores/tasks'

type BadgeTone = 'neutral' | 'accent' | 'success' | 'warning' | 'danger'

const props = defineProps<{ task: TaskItem }>()
const password = ref('')

const emit = defineEmits<{
  (e: 'openFolder'): void
  (e: 'cancel'): void
  (e: 'remove'): void
  (e: 'retry', password: string): void
}>()

const { t, te } = useI18n()

const percent = computed<number>(() => {
  if (props.task.bytesTotal <= 0) {
    return 0
  }
  return Math.min(100, (props.task.bytesDone / props.task.bytesTotal) * 100)
})

const statusTone = computed<BadgeTone>(() => {
  switch (props.task.status) {
    case 'running':
      return 'accent'
    case 'done':
      return 'success'
    case 'failed':
      return 'danger'
    case 'needPassword':
      return 'warning'
    default:
      return 'neutral'
  }
})

const titleText = computed<string>(() => {
  const name = props.task.title
  return props.task.kind === 'extract'
    ? t('tasks.extractTitle', { name })
    : t('tasks.compressTitle', { name })
})

const errorText = computed<string>(() => {
  const code = props.task.errorCode
  if (!code) {
    return props.task.errorMessage ?? ''
  }
  const key = `errors.${code}`
  return te(key) ? t(key) : (props.task.errorMessage ?? code)
})

const etaText = computed<string>(() => {
  if (props.task.etaSec === null) {
    return t('tasks.etaUnknown')
  }
  return t('tasks.eta', { time: formatDuration(props.task.etaSec) })
})
</script>

<template>
  <article class="task-card" :data-status="task.status">
    <header class="task-head">
      <div class="task-heading">
        <span class="task-icon" aria-hidden="true">
          <component :is="task.kind === 'extract' ? FileArchive : Package" :size="18" />
        </span>
        <div class="task-titles">
          <h3 class="task-title">{{ titleText }}</h3>
          <p class="task-kind">{{ t(`tasks.kind.${task.kind}`) }}</p>
        </div>
      </div>
      <Badge :tone="statusTone">{{ t(`tasks.status.${task.status}`) }}</Badge>
    </header>

    <Progress
      :value="task.bytesTotal > 0 ? percent : null"
      :label="t('tasks.progressLabel')"
      show-value
    />

    <div class="task-meta tabular-nums">
      <span v-if="task.status === 'running'">{{ t('tasks.speed', { speed: formatBytes(task.speedBps) }) }}</span>
      <span v-if="task.status === 'running'">{{ etaText }}</span>
      <span v-if="task.status === 'running' && task.current" class="task-current">
        {{ t('tasks.currentFile', { name: task.current }) }}
      </span>
      <span v-if="task.status === 'done' && task.outputPath" class="task-output">
        {{ t('tasks.output', { path: task.outputPath }) }}
      </span>
      <span v-if="task.status === 'done' && task.elapsed != null">{{ t('tasks.elapsed', { time: formatDuration(task.elapsed) }) }}</span>
      <span v-if="task.status === 'failed'" class="task-error">{{ errorText }}</span>
      <span v-if="task.status === 'needPassword'" class="task-error">
        {{ task.wrongPassword ? t('tasks.wrongPassword') : t('tasks.passwordNeeded') }}
      </span>
      <span v-if="task.warnings.length > 0">{{ t('tasks.warnings', { count: task.warnings.length }) }}</span>
    </div>

    <footer class="task-actions">
      <form v-if="task.status === 'needPassword'" class="task-actions" @submit.prevent="emit('retry', password)">
        <Input v-model="password" type="password" :placeholder="t('tasks.passwordNeeded')" :aria-label="t('tasks.passwordNeeded')" />
        <Button type="submit" size="sm" :disabled="!password">{{ t('common.retry') }}</Button>
      </form>
      <Button v-if="task.status === 'done'" size="sm" @click="emit('openFolder')">
        <FolderOpen :size="14" aria-hidden="true" />
        {{ t('tasks.openFolder') }}
      </Button>
      <Button
        v-if="task.status === 'running' || task.status === 'queued'"
        variant="secondary"
        size="sm"
        @click="emit('cancel')"
      >
        <X :size="14" aria-hidden="true" />
        {{ t('tasks.cancel') }}
      </Button>
      <Button
        v-if="task.status !== 'running' && task.status !== 'queued'"
        variant="ghost"
        size="sm"
        @click="emit('remove')"
      >
        <Trash2 :size="14" aria-hidden="true" />
        {{ t('tasks.remove') }}
      </Button>
    </footer>
  </article>
</template>

<style scoped>
.task-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 14px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  min-width: 0;
}

.task-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  min-width: 0;
}

.task-heading {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.task-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  flex: none;
  width: 32px;
  height: 32px;
  border-radius: var(--radius-sm);
  background: var(--surface-2);
  color: var(--accent);
}

.task-titles {
  min-width: 0;
}

.task-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.task-kind {
  font-size: 12px;
  color: var(--text-2);
}

.task-meta {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  font-size: 12px;
  color: var(--text-2);
  min-width: 0;
}

.task-current,
.task-output {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 100%;
}

.task-error {
  color: var(--danger);
}

.task-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px;
}
</style>
