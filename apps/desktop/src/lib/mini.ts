import type { TaskItem } from '../stores/tasks'

export const MINI_AUTO_CLOSE_MS = 2000

export function shouldCloseMini(tasks: readonly Pick<TaskItem, 'status'>[], autoClose: boolean): boolean {
  return autoClose && tasks.length > 0 && tasks.every((task) => task.status === 'done')
}
