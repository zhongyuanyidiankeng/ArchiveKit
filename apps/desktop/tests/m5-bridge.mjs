import assert from 'node:assert/strict'
import { buildArchiveIndex, rowsForDir } from '../src/lib/archive-logic.ts'
import { native } from '../src/api/tauri.ts'
import { mock, suggestCompressDestMock, resolveExtractDestMock } from '../src/api/mock.ts'

assert.equal(suggestCompressDestMock(['C:\\sample.txt'], 'tar.gz'), 'C:\\sample.tar.gz')
assert.equal(suggestCompressDestMock([], 'zip'), '')
assert.equal(resolveExtractDestMock('C:\\file.zip', { extractTarget: 'besideArchive' }), 'C:\\')

const entry = { path: 'a.txt', isDir: false, size: 1, encrypted: false, packedSize: 1, mtime: null }
assert.equal(rowsForDir(buildArchiveIndex([entry, { ...entry, size: 2 }]), '').length, 2)
assert.deepEqual(Object.keys(native).sort(), Object.keys(mock).sort())
const commands = []
const calls = []
globalThis.window = { __TAURI_INTERNALS__: {
  transformCallback: () => 1,
  invoke: async (name, args) => {
    commands.push(name)
    if (name === 'open_archive') {
      assert.equal(args.filenameEncoding, 'gbk')
      assert.equal(args.password, 'test')
      return { path: args.path }
    }
    if (name.startsWith('start_')) {
      assert.ok(args.args)
      args.events.onmessage({ type: 'queued', taskId: '42' })
      return '42'
    }
    if (name === 'cancel_task') assert.equal(args.taskId, '42')
    if (name === 'pick_directory') return null
    if (name === 'attach_active_task') args.events.onmessage({ type: 'done', taskId: '42', outputPath: 'out', warnings: [] })
  },
} }
const push = event => calls.push(event.type)
const info = await native.openArchive('archive.zip', { filenameEncoding: 'gbk', password: 'test' })
assert.equal(info.path, 'archive.zip')
const handle = await native.startExtract({ archivePath: 'archive.zip' }, push)
assert.equal(handle.id, '42')
await handle.cancel()
await native.startCompress({ inputs: ['a.txt'] }, push)
await native.attachActiveTask(push)
assert.equal(await native.pickDirectory(), '')
assert.deepEqual(calls, ['queued', 'queued', 'done'])
assert.deepEqual(commands, ['open_archive', 'start_extract', 'cancel_task', 'start_compress', 'attach_active_task', 'pick_directory'])
console.log('M5 BRIDGE PASSED')
