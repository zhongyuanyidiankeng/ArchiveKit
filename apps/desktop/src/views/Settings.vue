<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Button, Input, SegmentedControl, Switch, toast } from '../components/ui'
import type { SegmentedOption } from '../components/ui'
import { backend, asFailure } from '../api'
import { useSettingsStore } from '../stores/settings'

const { t } = useI18n()
const settings = useSettingsStore()

const extractTargetOptions = computed<SegmentedOption[]>(() => [
  { value: 'besideArchive', label: t('settings.extractTarget.besideArchive') },
  { value: 'custom', label: t('settings.extractTarget.custom') },
])

const intoFolderOptions = computed<SegmentedOption[]>(() => [
  { value: 'auto', label: t('settings.intoFolder.auto') },
  { value: 'always', label: t('settings.intoFolder.always') },
  { value: 'never', label: t('settings.intoFolder.never') },
])

const overwriteOptions = computed<SegmentedOption[]>(() => [
  { value: 'rename', label: t('settings.overwrite.rename') },
  { value: 'skip', label: t('settings.overwrite.skip') },
  { value: 'overwrite', label: t('settings.overwrite.overwrite') },
])

const themeOptions = computed<SegmentedOption[]>(() => [
  { value: 'system', label: t('settings.theme.system') },
  { value: 'light', label: t('settings.theme.light') },
  { value: 'dark', label: t('settings.theme.dark') },
])

const languageOptions = computed<SegmentedOption[]>(() => [
  { value: 'zh-CN', label: t('settings.language.zhCN') },
  { value: 'en', label: t('settings.language.en') },
])

const extractTarget = computed<string>({
  get: () => settings.settings.extractTarget,
  set: (value) => {
    if (value === 'besideArchive' || value === 'custom') {
      settings.update({ extractTarget: value })
    }
  },
})

const intoFolder = computed<string>({
  get: () => settings.settings.intoFolder,
  set: (value) => {
    if (value === 'auto' || value === 'always' || value === 'never') {
      settings.update({ intoFolder: value })
    }
  },
})

const overwrite = computed<string>({
  get: () => settings.settings.overwrite,
  set: (value) => {
    if (value === 'rename' || value === 'skip' || value === 'overwrite') {
      settings.update({ overwrite: value })
    }
  },
})

const theme = computed<string>({
  get: () => settings.settings.theme,
  set: (value) => {
    if (value === 'system' || value === 'light' || value === 'dark') {
      settings.setTheme(value)
    }
  },
})

const language = computed<string>({
  get: () => settings.settings.language,
  set: (value) => {
    if (value === 'zh-CN' || value === 'en') {
      settings.setLanguage(value)
    }
  },
})

const customDir = computed<string>({
  get: () => settings.settings.customDir,
  set: (value) => {
    settings.update({ customDir: value })
  },
})

const openFolderAfter = computed<boolean>({
  get: () => settings.settings.openFolderAfter,
  set: (value) => {
    settings.update({ openFolderAfter: value })
  },
})

const changingMenu = ref(false)
const shellMenu = computed<boolean>({
  get: () => settings.settings.shellMenu,
  set: (value) => {
    if (changingMenu.value) return
    changingMenu.value = true
    void backend.setShellMenu(value).then(() => settings.update({ shellMenu: value }))
      .catch((error) => toast({ title: t(`errors.${asFailure(error).code}`), tone: 'danger' }))
      .finally(() => { changingMenu.value = false })
  },
})

const autoCloseMini = computed<boolean>({
  get: () => settings.settings.autoCloseMini,
  set: (value) => {
    settings.update({ autoCloseMini: value })
  },
})

async function chooseCustomDir(): Promise<void> {
  try {
    const dir = await backend.pickDirectory()
    if (!dir) return
    settings.update({ customDir: dir })
  } catch {
    toast({ title: t('settings.extractTarget.chooseDirFailed'), tone: 'danger' })
  }
}
</script>

<template>
  <section class="settings-page">
    <header class="page-head">
      <div>
        <h1 class="page-title">{{ t('settings.title') }}</h1>
        <p class="page-subtitle">{{ t('settings.subtitle') }}</p>
      </div>
      <span class="save-hint">{{ t('settings.autoSaveHint') }}</span>
    </header>

    <section class="card-section">
      <h2 class="section-title">{{ t('settings.sections.extract') }}</h2>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.extractTarget.label') }}</p>
        </div>
        <SegmentedControl
          :model-value="extractTarget"
          :options="extractTargetOptions"
          :aria-label="t('settings.extractTarget.label')"
          @update:model-value="extractTarget = $event ?? ''"
        />
      </div>

      <div v-if="settings.settings.extractTarget === 'custom'" class="setting-row setting-row--stack">
        <label class="setting-label" for="settings-custom-dir">{{ t('settings.extractTarget.customDir') }}</label>
        <div class="dir-row">
          <Input
            id="settings-custom-dir"
            v-model="customDir"
            :placeholder="t('settings.extractTarget.customDirPlaceholder')"
          />
          <Button variant="secondary" size="md" @click="chooseCustomDir">
            {{ t('settings.extractTarget.chooseDir') }}
          </Button>
        </div>
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.intoFolder.label') }}</p>
        </div>
        <SegmentedControl
          :model-value="intoFolder"
          :options="intoFolderOptions"
          :aria-label="t('settings.intoFolder.label')"
          @update:model-value="intoFolder = $event ?? ''"
        />
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.overwrite.label') }}</p>
        </div>
        <SegmentedControl
          :model-value="overwrite"
          :options="overwriteOptions"
          :aria-label="t('settings.overwrite.label')"
          @update:model-value="overwrite = $event ?? ''"
        />
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.openFolderAfter.label') }}</p>
          <p class="setting-hint">{{ t('settings.openFolderAfter.hint') }}</p>
        </div>
        <Switch v-model="openFolderAfter" :aria-label="t('settings.openFolderAfter.label')" />
      </div>
    </section>

    <section class="card-section">
      <h2 class="section-title">{{ t('settings.sections.appearance') }}</h2>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.theme.label') }}</p>
        </div>
        <SegmentedControl
          :model-value="theme"
          :options="themeOptions"
          :aria-label="t('settings.theme.label')"
          @update:model-value="theme = $event ?? ''"
        />
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.language.label') }}</p>
        </div>
        <SegmentedControl
          :model-value="language"
          :options="languageOptions"
          :aria-label="t('settings.language.label')"
          @update:model-value="language = $event ?? ''"
        />
      </div>
    </section>

    <section class="card-section">
      <h2 class="section-title">{{ t('settings.sections.integration') }}</h2>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.shellMenu.label') }}</p>
          <p class="setting-hint">{{ t('settings.shellMenu.hint') }}</p>
        </div>
        <Switch v-model="shellMenu" :disabled="changingMenu" :aria-label="t('settings.shellMenu.label')" />
      </div>

      <div class="setting-row">
        <div class="setting-copy">
          <p class="setting-label">{{ t('settings.autoCloseMini.label') }}</p>
          <p class="setting-hint">{{ t('settings.autoCloseMini.hint') }}</p>
        </div>
        <Switch v-model="autoCloseMini" :aria-label="t('settings.autoCloseMini.label')" />
      </div>
    </section>
  </section>
</template>

<style scoped>
.settings-page {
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

.save-hint {
  font-size: 12px;
  color: var(--text-3);
}

.card-section {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 16px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: var(--radius);
  min-width: 0;
}

.section-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text);
}

.setting-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
  min-width: 0;
}

.setting-row--stack {
  align-items: stretch;
  flex-direction: column;
  gap: 8px;
}

.setting-copy {
  min-width: 0;
  flex: 1 1 180px;
}

.setting-label {
  font-size: 14px;
  color: var(--text);
}

.setting-hint {
  margin-top: 2px;
  font-size: 12px;
  color: var(--text-2);
}

.dir-row {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}
</style>
