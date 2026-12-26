<script setup lang="ts">
import { computed, ref } from 'vue'
import { useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { ChevronRight, UploadCloud } from 'lucide-vue-next'
import { Badge, Button, EmptyState } from '../components/ui'
import CompressDrawer from '../components/CompressDrawer.vue'
import { useArchiveStore } from '../stores/archive'
import { useSettingsStore } from '../stores/settings'
import { detectArchiveFormat } from '../lib/magic'
import { basenameOf, formatFromPath, formatKindKey } from '../lib/format'
import { backend, useNative } from '../api'
import { toast } from '../components/ui'

const { t } = useI18n()
const router = useRouter()
const archive = useArchiveStore()
const settings = useSettingsStore()

const fileInput = ref<HTMLInputElement | null>(null)
const dragDepth = ref(0)
const compressOpen = ref(false)
const compressFiles = ref<string[]>([])

const dragActive = computed<boolean>(() => dragDepth.value > 0)
const recent = computed<string[]>(() => settings.recentTop)

function formatLabel(path: string): string {
  return t(`formats.${formatKindKey(formatFromPath(path))}`)
}

function openRecent(path: string): void {
  void archive.open(path)
  void router.push({ name: 'archive' })
}

async function openPicker(): Promise<void> {
  if (!useNative) {
    fileInput.value?.click()
    return
  }
  try {
    const paths = await backend.pickFiles()
    if (!paths.length) return
    if (paths.length === 1 && await backend.identifyArchive(paths[0])) {
      openRecent(paths[0])
    } else {
      compressFiles.value = paths
      compressOpen.value = true
    }
  } catch {
    toast({ title: t('errors.Io'), tone: 'danger' })
  }
}

function onDragEnter(event: DragEvent): void {
  event.preventDefault()
  dragDepth.value += 1
}

function onDragOver(event: DragEvent): void {
  event.preventDefault()
}

function onDragLeave(): void {
  dragDepth.value = Math.max(0, dragDepth.value - 1)
}

function filePathOf(file: File): string {
  const maybe = (file as File & { path?: string }).path
  return typeof maybe === 'string' && maybe.length > 0 ? maybe : file.name
}

async function readHead(file: File): Promise<Uint8Array> {
  try {
    const buffer = await file.slice(0, 512).arrayBuffer()
    return new Uint8Array(buffer)
  } catch {
    return new Uint8Array(0)
  }
}

async function handleFiles(files: File[]): Promise<void> {
  if (files.length === 0) {
    return
  }
  const archivePaths: string[] = []
  const plainFiles: string[] = []
  for (const file of files) {
    const head = await readHead(file)
    const format = detectArchiveFormat(head, file.name)
    const path = filePathOf(file)
    if (format) {
      archivePaths.push(path)
    } else {
      plainFiles.push(path)
    }
  }
  if (archivePaths.length > 0) {
    void archive.open(archivePaths[0])
    void router.push({ name: 'archive' })
    return
  }
  if (plainFiles.length > 0) {
    compressFiles.value = plainFiles
    compressOpen.value = true
  }
}

function onDrop(event: DragEvent): void {
  event.preventDefault()
  dragDepth.value = 0
  if (useNative) return
  const files = event.dataTransfer?.files
  if (files && files.length > 0) {
    void handleFiles(Array.from(files))
  }
}

function onPickerChange(event: Event): void {
  const input = event.target as HTMLInputElement | null
  const files = input?.files ? Array.from(input.files) : []
  if (input) {
    input.value = ''
  }
  void handleFiles(files)
}
</script>

<template>
  <section class="home">
    <header class="home-head">
      <h1 class="page-title">{{ t('home.title') }}</h1>
      <p class="page-subtitle">{{ t('home.subtitle') }}</p>
    </header>

    <div
      class="dropzone"
      :class="{ 'dropzone--active': dragActive }"
      role="group"
      :aria-label="t('home.dropAria')"
      @click="openPicker"
      @dragenter.prevent="onDragEnter"
      @dragover.prevent="onDragOver"
      @dragleave.prevent="onDragLeave"
      @drop.prevent="onDrop"
    >
      <input
        ref="fileInput"
        class="file-input"
        type="file"
        multiple
        tabindex="-1"
        aria-hidden="true"
        @change="onPickerChange"
      />
      <span class="dropzone-icon" aria-hidden="true">
        <UploadCloud :size="30" />
      </span>
      <p class="dropzone-title">{{ t('home.dropTitle') }}</p>
      <p class="dropzone-hint">{{ t('home.dropHint') }}</p>
      <Button variant="secondary" size="sm" @click.stop="openPicker">{{ t('home.pickFiles') }}</Button>
    </div>

    <section class="recent">
      <div class="section-head">
        <h2 class="section-title">{{ t('home.recentTitle') }}</h2>
        <span class="section-hint">{{ t('home.recentHint') }}</span>
      </div>
      <EmptyState
        v-if="recent.length === 0"
        :title="t('home.recentEmptyTitle')"
        :description="t('home.recentEmptyHint')"
      />
      <ul v-else class="recent-list">
        <li v-for="path in recent" :key="path">
          <button type="button" class="recent-item" :title="path" @click="openRecent(path)">
            <Badge tone="neutral">{{ formatLabel(path) }}</Badge>
            <span class="recent-body">
              <span class="recent-name">{{ basenameOf(path) }}</span>
              <span class="recent-path">{{ path }}</span>
            </span>
            <ChevronRight class="recent-arrow" :size="16" aria-hidden="true" />
          </button>
        </li>
      </ul>
    </section>

    <CompressDrawer v-model:open="compressOpen" :initial-files="compressFiles" />
  </section>
</template>

<style scoped>
.home {
  display: flex;
  flex-direction: column;
  gap: 20px;
  height: 100%;
  overflow-y: auto;
  min-width: 0;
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

.dropzone {
  position: relative;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  min-height: 220px;
  padding: 24px;
  border: 1px dashed var(--border);
  border-radius: var(--radius-lg);
  background: var(--surface);
  text-align: center;
  cursor: pointer;
  transition:
    opacity 160ms var(--ease),
    transform 160ms var(--ease);
}

.dropzone:hover {
  opacity: 0.96;
}

.dropzone--active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.file-input {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
  opacity: 0;
  pointer-events: none;
}

.dropzone-icon {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 56px;
  height: 56px;
  border-radius: var(--radius-lg);
  background: var(--surface-2);
  color: var(--accent);
}

.dropzone-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}

.dropzone-hint {
  max-width: 420px;
  font-size: 12px;
  color: var(--text-2);
}

.recent {
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 0;
}

.section-head {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 8px;
}

.section-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}

.section-hint {
  font-size: 12px;
  color: var(--text-3);
}

.recent-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.recent-item {
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  min-width: 0;
  padding: 10px 12px;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface);
  text-align: left;
  cursor: pointer;
}

.recent-item:hover {
  background: var(--surface-2);
}

.recent-body {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-width: 0;
}

.recent-name {
  font-size: 14px;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.recent-path {
  font-size: 12px;
  color: var(--text-2);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.recent-arrow {
  flex: none;
  color: var(--text-3);
}
</style>
