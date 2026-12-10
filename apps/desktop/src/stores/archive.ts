import { defineStore } from 'pinia'

export const useArchiveStore = defineStore('archive', {
  state: () => ({
    currentPath: null as string | null,
  }),
})