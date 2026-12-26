import { isTauri } from '@tauri-apps/api/core'
import { mock } from './mock'
import { native } from './tauri'
import type { ErrorCode } from './contract'

export const useNative = isTauri() && import.meta.env.VITE_USE_MOCK !== 'true'
export const backend = useNative ? native : mock

export function asFailure(error: unknown): { code: ErrorCode; message: string } {
  if (typeof error === 'object' && error && 'code' in error && 'message' in error) {
    return { code: error.code as ErrorCode, message: String(error.message) }
  }
  return { code: 'Internal', message: String(error) }
}
