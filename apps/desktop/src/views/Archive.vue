<script setup lang="ts">
import { computed, nextTick, onMounted, onScopeDispose, ref, watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { useVirtualizer } from '@tanstack/vue-virtual'
import {
  ArrowLeft,
  ChevronRight,
  CircleAlert,
  Download,
  FileArchive,
  FileText,
  Folder,
  Lock,
  LoaderCircle,
  Search,
  TriangleAlert,
  X,
} from 'lucide-vue-next'
import {
  Badge,
  Button,
  EmptyState,
  IconButton,
  Input,
  Popover,
  SegmentedControl,
  toast,
} from '../components/ui'
import type { SegmentedOption } from '../components/ui'
import { debounce, SEARCH_DEBOUNCE_MS } from '../lib/debounce'
import { formatBytes, formatDateTime, formatKindKey } from '../lib/format'
import type { ArchiveRow } from '../lib/archive-logic'
import { resolveExtractDest } from '../lib/format'
import { useArchiveStore } from '../stores/archive'
import { useSettingsStore } from '../stores/settings'
import { useTasksStore } from '../stores/tasks'

const archive = useArchiveStore()
const settings = useSettingsStore()
const tasks = useTasksStore()
const router = useRouter()
const route = useRoute()
const { t, te } = useI18n()

const scrollRef = ref<HTMLElement | null>(null)
const extractOpen = ref(false)
const starting = ref(false)
const selectedPath = ref<string | null>(null)

const rows = computed<ArchiveRow[]>(() => archive.rows)

const queryModel = computed<string>({
  get: () => archive.query,
  set: (value: string) => archive.setQuery(value),
})

const applySearch = debounce((value: string) => archive.applyQuery(value), SEARCH_DEBOUNCE_MS)

watch(
  () => archive.query,
  (value) => {
    applySearch(value)
  },
)

onScopeDispose(() => {
  applySearch.cancel()
})

const ENCODING_OPTIONS: readonly { value: string; labelKey: string }[] = [
  { value: 'auto', labelKey: 'auto' },
  { value: 'gbk', labelKey: 'gbk' },
  { value: 'gb18030', labelKey: 'gb18030' },
  { value: 'shift_jis', labelKey: 'shiftJis' },
  { value: 'big5', labelKey: 'big5' },
  { value: 'windows-1252', labelKey: 'windows1252' },
]

const encodingOptions = computed<SegmentedOption[]>(() =>
  ENCODING_OPTIONS.map((item) => ({
    value: item.value,
    label: t(`archive.encodings.${item.labelKey}`),
  })),
)

function onEncodingChange(value: unknown): void {
  if (typeof value === 'string') {
    void archive.setEncoding(value)
  }
}

const virtualizer = useVirtualizer(computed(() => ({
  count: rows.value.length,
  getScrollElement: () => scrollRef.value,
  estimateSize: () => 36,
  overscan: 8,
  getItemKey: (index: number) => index,
})))

watch(
  () => [archive.path, archive.info, archive.currentDir, archive.appliedQuery],
  async () => {
    selectedPath.value = null
    await nextTick()
    if (scrollRef.value) {
      scrollRef.value.scrollTop = 0
      virtualizer.value.scrollToOffset(0)
    }
  },
)

onMounted(() => {
  const queryPath = route.query.path
  if (typeof queryPath === 'string' && queryPath.length > 0 && archive.path !== queryPath) {
    void archive.open(queryPath)
  }
})

const formatLabel = computed<string>(() => {
  if (!archive.info) {
    return ''
  }
  return t(`formats.${formatKindKey(archive.info.format)}`)
})

const errorText = computed<string>(() => {
  const error = archive.error
  if (!error) {
    return ''
  }
  const key = `errors.${error.code}`
  return te(key) ? t(key) : error.message
})

const destPreview = computed<string>(() => {
  if (!archive.path) {
    return ''
  }
  return resolveExtractDest(archive.path, settings.settings)
})

const intoFolderLabel = computed<string>(() => t(`settings.intoFolder.${settings.settings.intoFolder}`))
const overwriteLabel = computed<string>(() => t(`settings.overwrite.${settings.settings.overwrite}`))

const emptyTitle = computed<string>(() =>
  archive.appliedQuery ? t('archive.noEntriesTitle') : t('archive.emptyDirTitle'),
)
const emptyDescription = computed<string>(() =>
  archive.appliedQuery ? t('archive.noEntriesHint') : t('archive.emptyDirHint'),
)

function goHome(): void {
  void router.push({ name: 'home' })
}

const password = ref('')
function retry(): void {
  void archive.retry(password.value || undefined)
  password.value = ''
}

function activateRow(row: ArchiveRow | undefined): void {
  if (!row) {
    return
  }
  if (row.isDir) {
    archive.enterDir(row.path)
    return
  }
  selectedPath.value = row.path
}

function startExtractAll(): void {
  if (!archive.path) {
    return
  }
  starting.value = true
  try {
    const destDir = destPreview.value
    void tasks.startExtract({
      archivePath: archive.path,
      filenameEncoding: archive.encoding === 'auto' ? undefined : archive.encoding,
      destDir,
      overwrite: settings.settings.overwrite,
      intoFolder: settings.settings.intoFolder,
    })
    extractOpen.value = false
    toast({ title: t('tasks.started'), tone: 'info' })
    void router.push({ name: 'tasks' })
  } finally {
    starting.value = false
  }
}
</script>

<template>
  <section class="archive-page">
    <header class="archive-head">
      <div class="archive-title-row">
        <Button variant="ghost" size="sm" @click="goHome">
          <ArrowLeft :size="16" aria-hidden="true" />
          {{ t('archive.back') }}
        </Button>
        <div class="archive-title">
          <Badge v-if="archive.info" tone="accent">{{ formatLabel }}</Badge>
          <h1 class="archive-name" :title="archive.path ?? ''">
            {{ archive.archiveName || t('archive.emptyTitle') }}
          </h1>
        </div>
        <Popover v-model:open="extractOpen" align="end">
          <template #trigger>
            <Button :disabled="!archive.info || archive.loading">
              <Download :size="16" aria-hidden="true" />
              {{ t('archive.extractAll') }}
            </Button>
          </template>
          <div class="extract-popover">
            <p class="popover-title">{{ t('archive.extractPopover.title') }}</p>
            <dl class="popover-summary">
              <div class="popover-row">
                <dt>{{ t('archive.extractPopover.dest') }}</dt>
                <dd :title="destPreview">{{ destPreview }}</dd>
              </div>
              <div class="popover-row">
                <dt>{{ t('archive.extractPopover.intoFolder') }}</dt>
                <dd>{{ intoFolderLabel }}</dd>
              </div>
              <div class="popover-row">
                <dt>{{ t('archive.extractPopover.overwrite') }}</dt>
                <dd>{{ overwriteLabel }}</dd>
              </div>
            </dl>
            <div class="popover-actions">
              <Button variant="secondary" size="sm" @click="extractOpen = false">{{ t('common.cancel') }}</Button>
              <Button size="sm" :loading="starting" @click="startExtractAll">
                {{ t('archive.extractPopover.start') }}
              </Button>
            </div>
          </div>
        </Popover>
      </div>

      <div v-if="archive.info" class="archive-meta tabular-nums">
        <span>{{ t('archive.meta.entries', { count: archive.info.entryCount }) }}</span>
        <span>{{ t('archive.meta.size', { size: formatBytes(archive.info.totalSize) }) }}</span>
        <span>{{ t('archive.meta.onDisk', { size: formatBytes(archive.info.sizeOnDisk) }) }}</span>
        <Badge v-if="archive.info.encrypted" tone="warning">{{ t('archive.encrypted') }}</Badge>
      </div>
    </header>

    <div v-if="archive.suspectMojibake && !archive.mojibakeDismissed" class="mojibake-bar" role="status">
      <TriangleAlert class="mojibake-icon" :size="16" aria-hidden="true" />
      <span class="mojibake-text">{{ t('archive.mojibakeHint') }}</span>
      <SegmentedControl
        :model-value="archive.encoding"
        :options="encodingOptions"
        size="sm"
        :aria-label="t('archive.encodingLabel')"
        @update:model-value="onEncodingChange"
      />
      <IconButton :label="t('common.dismiss')" size="sm" @click="archive.dismissMojibake()">
        <X :size="14" aria-hidden="true" />
      </IconButton>
    </div>

    <div class="archive-toolbar">
      <div class="search-box">
        <Input
          v-model="queryModel"
          :placeholder="t('archive.searchPlaceholder')"
          :aria-label="t('archive.searchAria')"
          :disabled="!archive.info || archive.loading"
        >
          <template #prefix>
            <Search :size="16" aria-hidden="true" />
          </template>
        </Input>
      </div>
      <nav class="breadcrumbs" :aria-label="t('archive.breadcrumbs')">
        <button
          type="button"
          class="crumb"
          :class="{ 'crumb--current': archive.currentDir === '' }"
          :disabled="!archive.info"
          :aria-label="t('archive.rootAria')"
          @click="archive.goRoot()"
        >
          {{ t('archive.root') }}
        </button>
        <template v-for="crumb in archive.breadcrumbs" :key="crumb.path">
          <ChevronRight class="crumb-sep" :size="14" aria-hidden="true" />
          <button
            type="button"
            class="crumb"
            :class="{ 'crumb--current': crumb.path === archive.currentDir }"
            @click="archive.enterDir(crumb.path)"
          >
            {{ crumb.name }}
          </button>
        </template>
      </nav>
    </div>

    <p v-if="archive.appliedQuery && archive.info" class="search-summary">
      {{ t('archive.searchResults', { count: rows.length, query: archive.appliedQuery }) }}
    </p>

    <div v-if="archive.loading" class="archive-state">
      <LoaderCircle :size="22" aria-hidden="true" />
      <p>{{ t('archive.loading') }}</p>
    </div>

    <EmptyState
      v-else-if="archive.error"
      :title="t('archive.loadFailed')"
      :description="errorText"
      :icon="CircleAlert"
    >
      <form class="retry-form" @submit.prevent="retry">
        <Input
          v-if="archive.error.code === 'PasswordRequired' || archive.error.code === 'WrongPassword'"
          v-model="password" type="password" :placeholder="t('tasks.passwordNeeded')" :aria-label="t('tasks.passwordNeeded')"
        />
        <Button size="sm" type="submit">{{ t('common.retry') }}</Button>
      </form>
    </EmptyState>

    <EmptyState
      v-else-if="!archive.info"
      :title="t('archive.emptyTitle')"
      :description="t('archive.emptyHint')"
      :icon="FileArchive"
    >
      <Button size="sm" @click="goHome">{{ t('archive.back') }}</Button>
    </EmptyState>

    <EmptyState
      v-else-if="rows.length === 0"
      :title="emptyTitle"
      :description="emptyDescription"
      :icon="Folder"
    >
      <Button v-if="archive.currentDir" size="sm" variant="secondary" @click="archive.goUp()">
        {{ t('archive.root') }}
      </Button>
    </EmptyState>

    <div
      v-else
      ref="scrollRef"
      class="archive-list"
      role="listbox"
      :aria-label="t('archive.listLabel')"
    >
      <div class="virtual-canvas" :style="{ height: `${virtualizer.getTotalSize()}px` }">
        <div
          v-for="item in virtualizer.getVirtualItems()"
          :key="String(item.key)"
          class="archive-row"
          :class="{ 'archive-row--selected': selectedPath === rows[item.index]?.path }"
          :style="{ transform: `translateY(${item.start}px)`, height: `${item.size}px` }"
          role="option"
          :aria-selected="selectedPath === rows[item.index]?.path"
          @click="activateRow(rows[item.index])"
        >
          <component
            :is="rows[item.index].isDir ? Folder : FileText"
            class="row-icon"
            :size="16"
            aria-hidden="true"
          />
          <span class="row-name">
            {{ archive.appliedQuery ? rows[item.index].displayPath : rows[item.index].name }}
          </span>
          <Lock
            v-if="rows[item.index].entry.encrypted"
            class="row-lock"
            :size="13"
            aria-hidden="true"
          />
          <span class="row-size tabular-nums">
            {{ rows[item.index].isDir ? '' : formatBytes(rows[item.index].entry.size) }}
          </span>
          <span class="row-date tabular-nums">
            {{ formatDateTime(rows[item.index].entry.mtime) }}
          </span>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped>
.retry-form {
  display: flex;
  align-items: center;
  gap: 8px;
}

.archive-page {
  display: flex;
  flex-direction: column;
  gap: 10px;
  height: 100%;
  min-height: 0;
  min-width: 0;
  overflow: hidden;
}

.archive-head {
  display: flex;
  flex-direction: column;
  gap: 8px;
  min-width: 0;
}

.archive-title-row {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  min-width: 0;
}

.archive-title {
  display: flex;
  align-items: center;
  gap: 8px;
  flex: 1 1 180px;
  min-width: 0;
}

.archive-name {
  font-size: 20px;
  font-weight: 600;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.archive-meta {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 12px;
  font-size: 12px;
  color: var(--text-2);
}

.mojibake-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  padding: 8px 10px;
  border: 1px solid var(--warning);
  border-radius: var(--radius-sm);
  background: var(--surface);
}

.mojibake-icon {
  flex: none;
  color: var(--warning);
}

.mojibake-text {
  flex: 1 1 160px;
  font-size: 12px;
  color: var(--text-2);
}

.archive-toolbar {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
  min-width: 0;
}

.search-box {
  flex: 1 1 180px;
  min-width: 140px;
}

.breadcrumbs {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 2px;
  min-width: 0;
}

.crumb {
  max-width: 180px;
  padding: 2px 6px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-2);
  cursor: pointer;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.crumb:hover:not(:disabled) {
  background: var(--surface-2);
  color: var(--text);
}

.crumb--current {
  color: var(--text);
  font-weight: 600;
}

.crumb-sep {
  flex: none;
  color: var(--text-3);
}

.search-summary {
  font-size: 12px;
  color: var(--text-2);
}

.archive-state {
  display: flex;
  flex: 1;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 8px;
  color: var(--text-2);
}

.archive-list {
  position: relative;
  flex: 1 1 auto;
  min-height: 160px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius);
  background: var(--surface);
}

.virtual-canvas {
  position: relative;
  width: 100%;
}

.archive-row {
  position: absolute;
  top: 0;
  left: 0;
  display: flex;
  align-items: center;
  gap: 10px;
  width: 100%;
  height: 36px;
  padding: 0 12px;
  box-sizing: border-box;
  border-bottom: 1px solid var(--border);
  font-size: 13px;
  cursor: default;
}

.archive-row:hover {
  background: var(--surface-2);
}

.archive-row--selected {
  background: var(--accent-soft);
}

.row-icon {
  flex: none;
  color: var(--text-2);
}

.row-name {
  flex: 1;
  min-width: 0;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-lock {
  flex: none;
  color: var(--warning);
}

.row-size {
  flex: none;
  width: 84px;
  text-align: right;
  font-size: 12px;
  color: var(--text-2);
}

.row-date {
  flex: none;
  width: 128px;
  text-align: right;
  font-size: 12px;
  color: var(--text-3);
}

.extract-popover {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.popover-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text);
}

.popover-summary {
  display: flex;
  flex-direction: column;
  gap: 6px;
  margin: 0;
}

.popover-row {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 12px;
  font-size: 12px;
}

.popover-row dt {
  color: var(--text-2);
  flex: none;
}

.popover-row dd {
  margin: 0;
  color: var(--text);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 220px;
}

.popover-actions {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
