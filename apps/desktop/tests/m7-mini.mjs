import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { native } from '../src/api/tauri.ts'
import { mock } from '../src/api/mock.ts'
const read = path => readFileSync(new URL(path, import.meta.url), 'utf8')
const windows = JSON.parse(read('../src-tauri/tauri.conf.json')).app.windows
assert.ok(windows.every(w => w.create === false), 'setup must select the only startup window')
const mini = windows.find(w => w.label === 'mini')
assert.deepEqual([mini.url, mini.width, mini.height, mini.resizable, mini.center], ['index.html#/mini', 420, 180, false, true])
assert.deepEqual(Object.keys(native).sort(), Object.keys(mock).sort())
const calls = []
globalThis.window = { __TAURI_INTERNALS__: {
  transformCallback: () => 42,
  invoke: async (name, args) => {
    calls.push(name)
    if (name === 'attach_active_task') {
      args.events.onmessage({ type: 'started', taskId: 'q', kind: 'extract', title: '中文.zip' })
      args.events.onmessage({ type: 'needPassword', taskId: 'q', wrong: false })
    } else if (name !== 'mini_frame') {
      assert.equal(args.taskId, 'q')
      if (name === 'retry_mini') assert.equal(args.password, 'secret')
    }
  },
} }
const replay = []
await native.attachActiveTask(event => replay.push(event.type))
assert.deepEqual(replay, ['started', 'needPassword'])
await native.retryMini('q', 'secret')
await native.cancelTask('q')
await native.miniFrame()
await native.closeMiniWindow('q')
await native.dismissMini('q')
assert.deepEqual(calls, ['attach_active_task', 'retry_mini', 'cancel_task', 'mini_frame', 'close_mini_window', 'dismiss_mini'])
const { shouldCloseMini, MINI_AUTO_CLOSE_MS } = await import('../src/lib/mini.ts')
assert.equal(MINI_AUTO_CLOSE_MS, 2000)
for (const status of ['queued', 'running', 'failed', 'cancelled', 'needPassword', 'done']) {
  assert.equal(shouldCloseMini([{ status }], true), status === 'done')
  assert.equal(shouldCloseMini([{ status }], false), false)
  assert.equal(shouldCloseMini([{ status }, { status: 'done' }], true), status === 'done')
}
assert.equal(shouldCloseMini([], true), false)
console.log('M7 MINI PASSED')
