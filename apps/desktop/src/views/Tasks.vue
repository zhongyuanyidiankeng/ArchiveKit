<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { ListTodo } from 'lucide-vue-next'
import { Button, EmptyState, toast } from '../components/ui'
import TaskCard from '../components/TaskCard.vue'
import { useTasksStore, type TaskItem } from '../stores/tasks'

const { t } = useI18n()
const router = useRouter()
const tasks = useTasksStore()

async function openFolder(task: TaskItem): Promise<void> {
  try {
    const ok = await tasks.openFolder(task)
    toast({
      title: ok ? t('tasks.openFolderDone') : t('tasks.openFolderFailed'),
      tone: ok ? 'success' : 'warning',
    })
  } catch {
    toast({ title: t('tasks.openFolderFailed'), tone: 'danger' })
  }
}

function goHome(): void {
  void router.push({ name: 'home' })
}
</script>

<template>
  <section class="tasks-page">
    <header class="page-head">
      <div>
        <h1 class="page-title">{{ t('tasks.title') }}</h1>
        <p class="page-subtitle">{{ t('tasks.subtitle') }}</p>
      </div>
      <Button v-if="tasks.hasFinished" variant="secondary" size="sm" @click="tasks.clearFinished()">
        {{ t('tasks.clearFinished') }}
      </Button>
    </header>

    <EmptyState
      v-if="tasks.items.length === 0"
      :title="t('tasks.emptyTitle')"
      :description="t('tasks.emptyHint')"
      :icon="ListTodo"
    >
      <Button size="sm" @click="goHome">{{ t('tasks.goHome') }}</Button>
    </EmptyState>

    <div v-else class="task-list">
      <TaskCard
        v-for="task in tasks.ordered"
        :key="task.id"
        :task="task"
        @open-folder="openFolder(task)"
        @cancel="tasks.cancelTask(task.id)"
        @retry="tasks.retryPassword(task.id, $event)"
        @remove="tasks.removeTask(task.id)"
      />
    </div>
  </section>
</template>

<style scoped>
.tasks-page {
  display: flex;
  flex-direction: column;
  gap: 16px;
  height: 100%;
  overflow-y: auto;
  min-width: 0;
}

.page-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.page-title {
  font-size: 20px;
  font-weight: 600;
  color: var(--text);
}

.page-subtitle {
  margin-top: 4px;
  font-size: 12px;
  color: var(--text-2);
}

.task-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
}
</style>
