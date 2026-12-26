import assert from 'node:assert/strict'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const srcRoot = path.resolve(here, '../apps/desktop/src')
const load = (rel) => import(pathToFileURL(path.join(srcRoot, rel)).href)
const read = (rel) => fs.readFileSync(path.join(srcRoot, rel), 'utf8')

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms))

async function waitFor(predicate, timeoutMs = 2000) {
  const start = Date.now()
  for (;;) {
    if (predicate()) return
    if (Date.now() - start > timeoutMs) throw new Error('waitFor timeout')
    await sleep(2)
  }
}

function flatten(obj, prefix = '', out = new Map()) {
  for (const [key, value] of Object.entries(obj)) {
    const full = prefix ? `${prefix}.${key}` : key
    if (value && typeof value === 'object') flatten(value, full, out)
    else out.set(full, String(value))
  }
  return out
}

function listVueFiles(dir, out = []) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) listVueFiles(full, out)
    else if (entry.name.endsWith('.vue')) out.push(full)
  }
  return out
}

// ---------- 1. 魔数分流 ----------
const magic = await load('lib/magic.ts')
assert.equal(typeof magic.detectArchiveFormat, 'function', 'lib/magic.ts 必须导出 detectArchiveFormat')
const bytes = (...values) => new Uint8Array(values)
assert.equal(magic.detectArchiveFormat(bytes(0x50, 0x4b, 0x03, 0x04), 'a.zip'), 'zip')
assert.equal(magic.detectArchiveFormat(bytes(0x50, 0x4b, 0x05, 0x06), 'empty.zip'), 'zip')
assert.equal(magic.detectArchiveFormat(bytes(0x50, 0x4b, 0x07, 0x08), 'spanned.zip'), 'zip')
assert.equal(magic.detectArchiveFormat(bytes(0x37, 0x7a, 0xbc, 0xaf, 0x27, 0x1c), 'a.7z'), '7z')
assert.equal(magic.detectArchiveFormat(bytes(0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x00), 'a.rar'), 'rar')
assert.equal(magic.detectArchiveFormat(bytes(0x52, 0x61, 0x72, 0x21, 0x1a, 0x07, 0x01, 0x00), 'a.rar'), 'rar')
assert.equal(magic.detectArchiveFormat(bytes(0x1f, 0x8b, 0x08), 'a.gz'), 'gz')
assert.equal(magic.detectArchiveFormat(bytes(0x1f, 0x8b, 0x08), 'a.tar.gz'), 'tar.gz')
assert.equal(magic.detectArchiveFormat(bytes(0x1f, 0x8b, 0x08), 'a.tgz'), 'tar.gz')
const tar = new Uint8Array(512)
tar.set([0x75, 0x73, 0x74, 0x61, 0x72], 257)
assert.equal(magic.detectArchiveFormat(tar, 'x.bin'), 'tar')
assert.equal(magic.detectArchiveFormat(bytes(0x25, 0x50, 0x44, 0x46), 'a.pdf'), null)
assert.equal(magic.detectArchiveFormat(new Uint8Array(0), 'a.zip'), null)

// ---------- 2. 压缩包树 / 搜索 / 乱码判定 ----------
const archiveLogic = await load('lib/archive-logic.ts')
const entry = (entryPath, isDir = false, size = 0) => ({
  path: entryPath,
  isDir,
  size,
  packedSize: null,
  mtime: null,
  encrypted: false,
})
const sampleEntries = [
  entry('docs', true),
  entry('docs/readme.txt', false, 100),
  entry('docs/sub', true),
  entry('docs/sub/a.txt', false, 200),
  entry('photos/2026/a.jpg', false, 500),
]
const index = archiveLogic.buildArchiveIndex(sampleEntries)
assert.deepEqual(archiveLogic.rowsForDir(index, '').map((r) => r.name), ['docs', 'photos'])
assert.deepEqual(archiveLogic.rowsForDir(index, 'docs').map((r) => r.name), ['sub', 'readme.txt'])
assert.deepEqual(archiveLogic.rowsForDir(index, 'photos').map((r) => r.name), ['2026'])
const found = archiveLogic.searchArchive(index, 'readme')
assert.equal(found.length, 1)
assert.equal(found[0].displayPath, 'docs/readme.txt')
const crumbs = archiveLogic.breadcrumbsForDir('docs/sub')
assert.deepEqual(crumbs.map((c) => c.path), ['docs', 'docs/sub'])
assert.equal(archiveLogic.looksLikeMojibake('ÖÐ¹ú¹ÅµäÎÄÑ§'), true)
assert.equal(archiveLogic.looksLikeMojibake('中国古典文学'), false)
assert.equal(archiveLogic.looksLikeMojibake('readme.txt'), false)

// ---------- 3. 格式化工具 ----------
const fmt = await load('lib/format.ts')
assert.equal(fmt.formatBytes(0), '0 B')
assert.equal(fmt.formatBytes(1023), '1023 B')
assert.equal(fmt.formatBytes(1024), '1.0 KB')
assert.equal(fmt.formatBytes(1536), '1.5 KB')
assert.equal(fmt.formatBytes(5 * 1024 * 1024), '5.0 MB')
assert.equal(fmt.formatDuration(0), '0:00')
assert.equal(fmt.formatDuration(5), '0:05')
assert.equal(fmt.formatDuration(65), '1:05')
assert.equal(fmt.formatDuration(3661), '1:01:01')
assert.equal(fmt.basenameOf('D:\\Downloads\\a.zip'), 'a.zip')
assert.equal(fmt.dirnameOf('D:\\Downloads\\a.zip'), 'D:\\Downloads')
assert.equal(fmt.basenameOf('/home/u/a.tar.gz'), 'a.tar.gz')
assert.equal(fmt.dirnameOf('a.zip'), '')
assert.equal(fmt.formatKindKey('tar.gz'), 'targz')
assert.equal(fmt.formatKindKey('zip'), 'zip')

// ---------- 4. 防抖 ----------
const debounceMod = await load('lib/debounce.ts')
assert.equal(debounceMod.SEARCH_DEBOUNCE_MS, 150)
const calls = []
const debounced = debounceMod.debounce((value) => calls.push(value), 25)
debounced('a')
debounced('b')
debounced('c')
assert.deepEqual(calls, [])
await sleep(60)
assert.deepEqual(calls, ['c'])
debounced('x')
debounced.cancel()
await sleep(50)
assert.deepEqual(calls, ['c'])
debounced('flush-me')
debounced.flush()
assert.deepEqual(calls, ['c', 'flush-me'])

// ---------- 5. Mock 后端 ----------
const mock = await load('api/mock.ts')
for (const name of [
  'configureMock', 'resetMock', 'generateEntriesMock', 'openArchiveMock', 'getSettingsMock',
  'saveSettingsMock', 'startExtractMock', 'startCompressMock', 'openFolderMock', 'pickFilesMock',
  'pickDirectoryMock', 'resolveExtractDestMock', 'formatFromPath', 'isMockError', 'closeMiniWindowMock',
]) {
  assert.equal(typeof mock[name], 'function', `api/mock.ts 必须导出 ${name}`)
}
assert.ok(mock.MINI_AUTO_CLOSE_MS >= 1000, 'MINI_AUTO_CLOSE_MS 必须存在')
mock.resetMock()
mock.configureMock({ latencyMs: 0, archiveError: null, entryCount: null, taskScenario: 'success', taskIntervalMs: 1, taskSteps: 4 })

const bigStart = Date.now()
const generated = mock.generateEntriesMock(100000)
assert.equal(generated.length, 100000)
assert.ok(Date.now() - bigStart < 5000, '10 万条目生成器必须足够快')
assert.ok(generated.some((e) => e.isDir), '生成器必须包含目录条目')
assert.ok(generated.filter((e) => !e.isDir).length > 90000)
assert.ok(generated.every((e) => typeof e.path === 'string' && e.path.length > 0))

const bigInfo = await mock.openArchiveMock('D:\\Downloads\\ArchiveKit-Demo-100k.zip')
assert.equal(bigInfo.format, 'zip')
assert.equal(bigInfo.entryCount, 100000)
assert.equal(bigInfo.entries.length, 100000)

const legacyGarbled = await mock.openArchiveMock('D:\\Downloads\\旧资料-gbk.zip')
assert.ok(legacyGarbled.entries.some((e) => archiveLogic.looksLikeMojibake(e.path)), '旧资料-gbk 在 auto 编码下应出现疑似乱码')
const legacyFixed = await mock.openArchiveMock('D:\\Downloads\\旧资料-gbk.zip', { filenameEncoding: 'gbk' })
assert.ok(legacyFixed.entries.some((e) => e.path.includes('中国古典文学')), 'GBK 编码应恢复中文文件名')
assert.ok(!legacyFixed.entries.some((e) => archiveLogic.looksLikeMojibake(e.path)), 'GBK 编码后不应再疑似乱码')

assert.equal(mock.formatFromPath('a.tar.gz'), 'tar.gz')
assert.equal(mock.formatFromPath('a.TGZ'), 'tar.gz')
assert.equal(mock.formatFromPath('a.7z'), '7z')
assert.equal(mock.formatFromPath('a.rar'), 'rar')
assert.equal(mock.formatFromPath('a.tar'), 'tar')
assert.equal(mock.formatFromPath('a.gz'), 'gz')
assert.equal(mock.formatFromPath('a.bin'), 'zip')

const baseSettings = { extractTarget: 'besideArchive', customDir: '', intoFolder: 'auto', overwrite: 'rename', openFolderAfter: false, theme: 'system', language: 'zh-CN', shellMenu: true, autoCloseMini: true, recent: [] }
assert.equal(mock.resolveExtractDestMock('D:\\Downloads\\a.zip', baseSettings), 'D:\\Downloads')
assert.equal(mock.resolveExtractDestMock('D:\\Downloads\\a.zip', { ...baseSettings, extractTarget: 'custom', customDir: 'E:\\Out' }), 'E:\\Out')
assert.equal(mock.resolveExtractDestMock('D:\\Downloads\\a.zip', { ...baseSettings, extractTarget: 'custom', customDir: '' }), 'D:\\Downloads')

const loadedSettings = await mock.getSettingsMock()
assert.ok(Array.isArray(loadedSettings.recent))
assert.ok(loadedSettings.recent.length <= 8)
assert.ok(loadedSettings.recent.length > 0)
await mock.saveSettingsMock({ ...loadedSettings, overwrite: 'skip', recent: ['D:\\a.zip'] })
const reloaded = await mock.getSettingsMock()
assert.equal(reloaded.overwrite, 'skip')
assert.deepEqual(reloaded.recent, ['D:\\a.zip'])
await mock.saveSettingsMock(loadedSettings)

// 延迟模拟
mock.configureMock({ latencyMs: 25 })
const delayStart = Date.now()
await mock.openArchiveMock('D:\\Downloads\\small.zip')
assert.ok(Date.now() - delayStart >= 15, '延迟模拟必须生效')
mock.configureMock({ latencyMs: 0 })

// 错误注入
mock.configureMock({ archiveError: 'Corrupt' })
await assert.rejects(
  () => mock.openArchiveMock('D:\\Downloads\\a.zip'),
  (err) => mock.isMockError(err) && err.code === 'Corrupt',
)
mock.resetMock()
mock.configureMock({ latencyMs: 0, archiveError: null, entryCount: null, taskScenario: 'success', taskIntervalMs: 1, taskSteps: 4 })
await assert.rejects(
  () => mock.openArchiveMock('D:\\Downloads\\corrupt-demo.zip'),
  (err) => mock.isMockError(err) && err.code === 'Corrupt',
)

// 进度模拟（成功）
const extractArgs = { archivePath: 'D:\\Downloads\\a.zip', destDir: 'D:\\Downloads\\a', overwrite: 'rename', intoFolder: 'auto' }
const extractEvents = []
const extractHandle = mock.startExtractMock(extractArgs, (event) => extractEvents.push(event), { steps: 5, intervalMs: 1, totalBytes: 1000 })
await waitFor(() => extractEvents.some((e) => e.type === 'done'))
assert.equal(extractEvents[0].type, 'queued')
assert.equal(extractEvents[1].type, 'started')
assert.equal(extractEvents[1].kind, 'extract')
const progressEvents = extractEvents.filter((e) => e.type === 'progress')
assert.ok(progressEvents.length >= 2)
let previous = -1
for (const ev of progressEvents) {
  assert.ok(ev.bytesDone >= previous, 'bytesDone 必须单调递增')
  previous = ev.bytesDone
  assert.ok(ev.bytesTotal === 1000)
  assert.ok(typeof ev.speedBps === 'number')
}
const doneEvent = extractEvents.find((e) => e.type === 'done')
assert.equal(doneEvent.outputPath, 'D:\\Downloads\\a')
assert.ok(Array.isArray(doneEvent.warnings))
assert.ok(typeof extractHandle.id === 'string')

// 进度模拟（取消）
const cancelEvents = []
const cancelHandle = mock.startExtractMock(extractArgs, (e) => cancelEvents.push(e), { steps: 100, intervalMs: 10, totalBytes: 1000 })
await waitFor(() => cancelEvents.some((e) => e.type === 'progress'))
cancelHandle.cancel()
await waitFor(() => cancelEvents.some((e) => e.type === 'cancelled'))
await sleep(40)
assert.equal(cancelEvents.filter((e) => e.type === 'cancelled').length, 1)
assert.ok(!cancelEvents.some((e) => e.type === 'done'))

// 进度模拟（错误注入）
const failedEvents = []
mock.startExtractMock(extractArgs, (e) => failedEvents.push(e), { steps: 4, intervalMs: 1, scenario: 'error', errorCode: 'DiskFull', totalBytes: 1000 })
await waitFor(() => failedEvents.some((e) => e.type === 'failed'))
const failedEvent = failedEvents.find((e) => e.type === 'failed')
assert.equal(failedEvent.code, 'DiskFull')
assert.ok(!failedEvents.some((e) => e.type === 'done'))

// 进度模拟（需要密码）
const passwordEvents = []
mock.startExtractMock(extractArgs, (e) => passwordEvents.push(e), { steps: 4, intervalMs: 1, scenario: 'needPassword', totalBytes: 1000 })
await waitFor(() => passwordEvents.some((e) => e.type === 'needPassword'))
assert.equal(passwordEvents.find((e) => e.type === 'needPassword').wrong, false)
assert.ok(!passwordEvents.some((e) => e.type === 'done' || e.type === 'failed'))

// 压缩模拟
const compressEvents = []
const compressArgs = { inputs: ['D:\\a.txt'], destPath: 'D:\\Downloads\\pack.zip', format: 'zip', level: 'normal' }
mock.startCompressMock(compressArgs, (e) => compressEvents.push(e), { steps: 3, intervalMs: 1, totalBytes: 500 })
await waitFor(() => compressEvents.some((e) => e.type === 'done'))
assert.equal(compressEvents.find((e) => e.type === 'started').kind, 'compress')
assert.equal(compressEvents.find((e) => e.type === 'done').outputPath, 'D:\\Downloads\\pack.zip')

await mock.openFolderMock('D:\\Downloads')
assert.ok(Array.isArray(await mock.pickFilesMock()))
assert.equal(typeof (await mock.pickDirectoryMock()), 'string')
await mock.closeMiniWindowMock()

// ---------- 6. i18n 与模板约束 ----------
const zh = flatten((await load('i18n/zh-CN.ts')).default)
const en = flatten((await load('i18n/en.ts')).default)
const requiredKeys = [
  'app.name', 'nav.home', 'nav.tasks', 'nav.settings', 'common.cancel', 'common.retry',
  'home.dropTitle', 'home.recentTitle', 'archive.extractAll', 'archive.searchPlaceholder',
  'archive.mojibakeHint', 'archive.encodingLabel', 'tasks.openFolder', 'tasks.speed', 'tasks.eta',
  'tasks.status.done', 'compress.title', 'compress.encryptNames', 'settings.extractTarget.label',
  'settings.intoFolder.label', 'settings.overwrite.label', 'settings.openFolderAfter.label',
  'settings.theme.label', 'settings.language.label', 'settings.shellMenu.label',
  'settings.autoCloseMini.label', 'mini.idleTitle', 'errors.Corrupt',
]
for (const key of requiredKeys) {
  assert.ok(zh.has(key), `zh-CN 缺少键 ${key}`)
  assert.ok(en.has(key), `en 缺少键 ${key}`)
}
assert.deepEqual([...en.keys()].sort(), [...zh.keys()].sort(), 'en 骨架必须与 zh-CN 键集合一致')

const vueFiles = listVueFiles(srcRoot)
assert.ok(vueFiles.length >= 10)
for (const file of vueFiles) {
  const rel = path.relative(srcRoot, file).replaceAll('\\', '/')
  const raw = fs.readFileSync(file, 'utf8')
  const templateMatch = raw.match(/<template>([\s\S]*)<\/template>/)
  if (templateMatch) {
    const template = templateMatch[1].replace(/<!--[\s\S]*?-->/g, '')
    assert.ok(!/[\u4e00-\u9fff]/.test(template), `模板内出现硬编码中文: ${rel}`)
  }
  for (const match of raw.matchAll(/\bt\(\s*'([A-Za-z0-9_.]+)'/g)) {
    assert.ok(zh.has(match[1]), `${rel} 引用了不存在的 zh-CN 键: ${match[1]}`)
  }
  if (!rel.startsWith('components/ui/')) {
    assert.ok(!/from\s+['"]reka-ui['"]/.test(raw), `${rel} 不得直接依赖 reka-ui，必须走 components/ui`)
  }
}

const srcTextFiles = []
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const full = path.join(dir, entry.name)
    if (entry.isDirectory()) walk(full)
    else if (/\.(ts|vue)$/.test(entry.name)) srcTextFiles.push(full)
  }
}
walk(srcRoot)
for (const file of srcTextFiles) {
  const text = fs.readFileSync(file, 'utf8')
  assert.ok(!text.includes('@tauri-apps/api/tauri'), `${file} 使用了 Tauri v1 API`)
  assert.ok(!text.includes('tauri::api'), `${file} 使用了 Tauri v1 API`)
  assert.ok(!text.includes('allowlist'), `${file} 使用了 Tauri v1 的 allowlist`)
}

console.log('M6b LOGIC PASSED')