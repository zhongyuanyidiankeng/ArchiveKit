export const SEARCH_DEBOUNCE_MS = 150

export interface Debounced<A extends unknown[]> {
  (...args: A): void
  cancel(): void
  flush(): void
}

export function debounce<A extends unknown[]>(fn: (...args: A) => void, delayMs: number): Debounced<A> {
  let timer: ReturnType<typeof setTimeout> | null = null
  let pendingArgs: A | null = null

  const invoke = (): void => {
    if (pendingArgs === null) {
      return
    }
    const args = pendingArgs
    pendingArgs = null
    fn(...args)
  }

  const debounced = ((...args: A): void => {
    pendingArgs = args
    if (timer !== null) {
      clearTimeout(timer)
    }
    timer = setTimeout(() => {
      timer = null
      invoke()
    }, delayMs)
  }) as Debounced<A>

  debounced.cancel = (): void => {
    if (timer !== null) {
      clearTimeout(timer)
      timer = null
    }
    pendingArgs = null
  }

  debounced.flush = (): void => {
    if (timer !== null) {
      clearTimeout(timer)
      timer = null
    }
    invoke()
  }

  return debounced
}