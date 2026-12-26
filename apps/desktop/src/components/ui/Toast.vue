<script setup lang="ts">
import { ToastProvider } from 'reka-ui'
import ToastStack from './ToastStack.vue'
import { toastManager } from './toast'

withDefaults(defineProps<{
  duration?: number
  label?: string
  closeLabel?: string
  limit?: number
}>(), {
  duration: 4000,
  label: 'Notifications',
  closeLabel: 'Close',
})
</script>

<template>
  <ToastProvider
    :toast-manager="toastManager"
    :duration="duration"
    :label="label"
    :limit="limit"
  >
    <ToastStack :close-label="closeLabel" />
  </ToastProvider>
</template>