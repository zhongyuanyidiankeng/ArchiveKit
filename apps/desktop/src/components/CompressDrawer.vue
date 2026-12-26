<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { Button, Chip, Drawer, Input, SegmentedControl, Switch, toast } from './ui'
import type { SegmentedOption } from './ui'
import { backend } from '../api'
import { basenameOf, suggestCompressDest } from '../lib/format'
import { useTasksStore } from '../stores/tasks'
import type { CompressArgs } from '../api/contract'

const open = defineModel<boolean>('open', { default: false })
const props = withDefaults(defineProps<{ initialFiles?: string[] }>(), {
  initialFiles: () => [],
})

const { t } = useI18n()
const router = useRouter()
const tasks = useTasksStore()

const files = ref<string[]>([])
const format = ref<CompressArgs['format']>('zip')
const level = ref<CompressArgs['level']>('normal')
const password = ref('')
const encryptNames = ref(false)
const destPath = ref('')

const formatOptions = computed<SegmentedOption[]>(() => [
  { value: 'zip', label: t('compress.formatOptions.zip') },
  { value: '7z', label: t('compress.formatOptions.sevenZip') },
  { value: 'tar.gz', label: t('compress.formatOptions.tarGz') },
])

const levelOptions = computed<SegmentedOption[]>(() => [
  { value: 'fast', label: t('compress.levelOptions.fast') },
  { value: 'normal', label: t('compress.levelOptions.normal') },
  { value: 'max', label: t('compress.levelOptions.max') },
])

const visibleFiles = computed<string[]>(() => files.value.slice(0, 6))
const hiddenCount = computed<number>(() => Math.max(0, files.value.length - visibleFiles.value.length))
const encryptNamesVisible = computed<boolean>(() => format.value === '7z' && password.value.length > 0)

function uniqueFiles(list: string[]): string[] {
  const seen = new Set<string>()
  const result: string[] = []
  for (const item of list) {
    if (item.length > 0 && !seen.has(item)) {
      seen.add(item)
      result.push(item)
    }
  }
  return result
}

function resetForm(): void {
  files.value = uniqueFiles([...props.initialFiles])
  format.value = 'zip'
  level.value = 'normal'
  password.value = ''
  encryptNames.value = false
  destPath.value = suggestCompressDest(files.value, format.value)
}

watch(open, (value) => {
  if (value) {
    resetForm()
  }
})

watch(
  () => props.initialFiles,
  () => {
    if (open.value) {
      resetForm()
    }
  },
)

function onFormatChange(value: unknown): void {
  if (value !== 'zip' && value !== '7z' && value !== 'tar.gz') {
    return
  }
  const previousSuggestion = suggestCompressDest(files.value, format.value)
  format.value = value
  if (value !== '7z') {
    encryptNames.value = false
  }
  if (destPath.value.length === 0 || destPath.value === previousSuggestion) {
    destPath.value = suggestCompressDest(files.value, value)
  }
}

function onLevelChange(value: unknown): void {
  if (value === 'fast' || value === 'normal' || value === 'max') {
    level.value = value
  }
}

function removeFile(name: string): void {
  const previousSuggestion = suggestCompressDest(files.value, format.value)
  files.value = files.value.filter((item) => item !== name)
  if (!destPath.value || destPath.value === previousSuggestion) {
    destPath.value = suggestCompressDest(files.value, format.value)
  }
}

async function addFiles(): Promise<void> {
  try {
    const picked = await backend.pickFiles()
    files.value = uniqueFiles([...files.value, ...picked])
    if (destPath.value.length === 0) {
      destPath.value = suggestCompressDest(files.value, format.value)
    }
  } catch {
    toast({ title: t('compress.noFilesError'), tone: 'warning' })
  }
}

async function chooseDest(): Promise<void> {
  try {
    const dir = await backend.pickDirectory()
    if (!dir) return
    const fileName = basenameOf(destPath.value) || `archive.${format.value}`
    destPath.value = `${dir.replace(/[\\/]+$/, '')}\\${fileName}`
  } catch {
    toast({ title: t('compress.noDestError'), tone: 'warning' })
  }
}

function submit(): void {
  if (files.value.length === 0) {
    toast({ title: t('compress.noFilesError'), tone: 'warning' })
    return
  }
  const destination = destPath.value.trim()
  if (destination.length === 0) {
    toast({ title: t('compress.noDestError'), tone: 'warning' })
    return
  }
  const args: CompressArgs = {
    inputs: [...files.value],
    destPath: destination,
    format: format.value,
    level: level.value,
  }
  if (format.value !== 'tar.gz' && password.value.length > 0) {
    args.password = password.value
    if (format.value === '7z') {
      args.encryptNames = encryptNames.value
    }
  }
  void tasks.startCompress(args)
  password.value = ''
  toast({ title: t('compress.started'), tone: 'info' })
  open.value = false
  void router.push({ name: 'tasks' })
}
</script>

<template>
  <Drawer
    v-model:open="open"
    :title="t('compress.title')"
    :description="t('compress.description')"
    :close-label="t('common.close')"
  >
    <form class="compress-form" @submit.prevent="submit">
      <section class="field">
        <div class="field-head">
          <span class="field-label">{{ t('compress.filesLabel') }}</span>
          <Button type="button" variant="ghost" size="sm" @click="addFiles">{{ t('compress.addFiles') }}</Button>
        </div>
        <p v-if="files.length === 0" class="field-empty">{{ t('compress.filesEmpty') }}</p>
        <div v-else class="chip-list">
          <Chip
            v-for="name in visibleFiles"
            :key="name"
            closable
            :label="basenameOf(name)"
            :remove-label="t('compress.removeFile', { name: basenameOf(name) })"
            @close="removeFile(name)"
          />
          <Chip
            v-if="hiddenCount > 0"
            tone="accent"
            :label="t('compress.moreFiles', { count: hiddenCount })"
          />
        </div>
      </section>

      <section class="field">
        <span class="field-label">{{ t('compress.format') }}</span>
        <SegmentedControl
          :model-value="format"
          :options="formatOptions"
          :aria-label="t('compress.format')"
          @update:model-value="onFormatChange"
        />
      </section>

      <section class="field">
        <span class="field-label">{{ t('compress.level') }}</span>
        <SegmentedControl
          :model-value="level"
          :options="levelOptions"
          :aria-label="t('compress.level')"
          @update:model-value="onLevelChange"
        />
      </section>

      <section v-if="format !== 'tar.gz'" class="field">
        <label class="field-label" for="compress-password">{{ t('compress.password') }}</label>
        <Input
          id="compress-password"
          v-model="password"
          type="password"
          :placeholder="t('compress.passwordPlaceholder')"
        />
      </section>

      <section v-if="encryptNamesVisible" class="field">
        <Switch v-model="encryptNames" :aria-label="t('compress.encryptNames')">
          {{ t('compress.encryptNames') }}
        </Switch>
        <p class="field-hint">{{ t('compress.encryptNamesHint') }}</p>
      </section>

      <section class="field">
        <label class="field-label" for="compress-dest">{{ t('compress.destPath') }}</label>
        <div class="dest-row">
          <Input
            id="compress-dest"
            v-model="destPath"
            :placeholder="t('compress.destPlaceholder')"
          />
          <Button type="button" variant="secondary" @click="chooseDest">
            {{ t('compress.pickDest') }}
          </Button>
        </div>
      </section>
    </form>

    <template #footer>
      <div class="drawer-actions">
        <Button variant="secondary" @click="open = false">{{ t('common.cancel') }}</Button>
        <Button @click="submit">{{ t('compress.submit') }}</Button>
      </div>
    </template>
  </Drawer>
</template>

<style scoped>
.compress-form {
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.field-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.field-label {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-2);
}

.field-hint,
.field-empty {
  font-size: 12px;
  color: var(--text-2);
}

.chip-list {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.dest-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.drawer-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
