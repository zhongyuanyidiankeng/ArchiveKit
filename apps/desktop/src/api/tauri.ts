import { Channel, invoke } from '@tauri-apps/api/core'
import type { Backend, CompressArgs, ExtractArgs, TaskHandle, TaskListener, TaskEvent } from './contract'

async function start(command: 'start_extract' | 'start_compress', args: ExtractArgs | CompressArgs, listener: TaskListener): Promise<TaskHandle> {
  const events = new Channel<TaskEvent>(listener)
  const id = await invoke<string>(command, { args, events })
  return { id, cancel: () => invoke<void>('cancel_task', { taskId: id }) }
}

export const native: Backend = {
  openArchive: (path, options) => invoke('open_archive', { path, ...options }),
  startExtract: (args, listener) => start('start_extract', args, listener),
  startCompress: (args, listener) => start('start_compress', args, listener),
  attachActiveTask: (listener) => invoke('attach_active_task', { events: new Channel<TaskEvent>(listener) }),
  retryMini: (taskId, password) => invoke('retry_mini', { taskId, password }),
  cancelTask: (taskId) => invoke('cancel_task', { taskId }),
  miniFrame: () => invoke('mini_frame'),
  closeMiniWindow: (taskId) => invoke('close_mini_window', { taskId }),
  dismissMini: (taskId) => invoke('dismiss_mini', { taskId }),
  getSettings: () => invoke('get_settings'),
  saveSettings: (settings) => invoke('set_settings', { settings }),
  pickFiles: () => invoke('pick_files'),
  pickDirectory: async () => (await invoke<string | null>('pick_directory')) ?? '',
  openFolder: (path) => invoke('open_folder', { path }),
  setShellMenu: (enabled) => invoke('set_shell_menu', { enabled }),
  launchArgs: () => invoke('launch_args'),
  identifyArchive: (path) => invoke('identify_archive', { path }),
}
