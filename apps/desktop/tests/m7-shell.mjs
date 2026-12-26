import assert from 'node:assert/strict'
import { handleShellLaunch } from '../src/lib/shell.ts'
const events = []
const tools = {
  pickDirectory: async () => 'D:\\out',
  extract: async (archive, dest) => events.push([archive, dest]),
  open: async path => events.push(['open', path]),
  compress: paths => events.push(['compress', ...paths]),
}
const paths = ['a.zip', 'b.zip']
await handleShellLaunch({ action: 'extract-dialog', paths }, tools)
await handleShellLaunch({ action: 'extract-dialog', paths }, { ...tools, pickDirectory: async () => '' })
await handleShellLaunch({ action: 'compress-dialog', paths }, tools)
await handleShellLaunch({ action: 'open', paths: ['broken.zip'] }, tools)
assert.deepEqual(events, [['a.zip','D:\\out'], ['b.zip','D:\\out'], ['compress', ...paths], ['open','broken.zip']])
console.log('M7 SHELL PASSED')
