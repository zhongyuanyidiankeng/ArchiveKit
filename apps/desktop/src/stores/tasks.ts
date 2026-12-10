import { defineStore } from 'pinia'

export interface TaskRow {
  id: string
  title: string
  percent: number
}

export const useTasksStore = defineStore('tasks', {
  state: () => ({
    rows: [] as TaskRow[],
  }),
})