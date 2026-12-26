import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { join, resolve } from 'node:path'

const cwd = fileURLToPath(new URL('../', import.meta.url))
const desktop = join(cwd, 'apps/desktop/src-tauri')
const config = JSON.parse(readFileSync(join(desktop, 'tauri.conf.json'), 'utf8'))
const metadata = JSON.parse(execFileSync('cargo', [
  'metadata', '--no-deps', '--offline', '--locked', '--format-version', '1',
], { cwd, encoding: 'utf8' }))
for (const name of ['ac-engine', 'ac-cli', 'archivekit-desktop']) {
  assert.equal(metadata.packages.find(p => p.name === name)?.version, config.version, name)
}
const { active, targets, windows } = config.bundle
assert.equal(active, true)
assert.ok(targets.includes('nsis'))
assert.equal(windows?.nsis?.installMode, 'currentUser', 'Shell menus belong to HKCU')
assert.equal(windows.webviewInstallMode.type, 'downloadBootstrapper')
const hooksPath = join(desktop, windows.nsis.installerHooks)
const hooks = readFileSync(hooksPath, 'utf8')
for (const [stage, flag] of [['POSTINSTALL', '--register-shell'], ['PREUNINSTALL', '--unregister-shell']]) {
  const block = hooks.split('!macro NSIS_HOOK_' + stage)[1]?.split('!macroend')[0]
  assert.ok(block?.includes(flag), stage)
  if (stage === 'PREUNINSTALL') {
    const check = block.indexOf('!insertmacro CheckIfAppIsRunning "$INSTDIR\\${MAINBINARYNAME}.exe" "${PRODUCTNAME}"')
    assert.ok(check >= 0 && check < block.indexOf(flag), 'check for cancellation before removing menus')
  }
}
assert.ok(hooks.includes('ExecWait \'"$INSTDIR\\${MAINBINARYNAME}.exe"'))
assert.match(hooks, /IfErrors/)
assert.match(hooks, /IntCmp \$0 0 shell_done/)
assert.match(hooks, /Abort/)
const cleanup = hooks.split('!macro NSIS_HOOK_POSTUNINSTALL')[1]?.split('!macroend')[0]
assert.ok(cleanup?.includes('${If} $UpdateMode <> 1'), 'preserve upgrade state')
assert.ok(cleanup.includes('DeleteRegValue SHCTX "${MANUPRODUCTKEY}" ""'), 'remove previous install path')
assert.ok(cleanup.includes('DeleteRegKey /ifempty SHCTX "${MANUPRODUCTKEY}"'), 'keep unrelated values')
assert.ok(!cleanup.includes('RmDir'), 'must not delete user data')
console.log('M7C CONFIG PASSED', config.version)

const release = join(metadata.target_directory, 'release')
const program = join(release, 'archivekit-desktop.exe')
if (process.argv.includes('--release') || process.argv.includes('--installer')) {
  const exe = readFileSync(program)
  const pe = exe.readUInt32LE(0x3c)
  assert.equal(exe.toString('ascii', 0, 2), 'MZ')
  assert.equal(exe.readUInt32LE(pe), 0x4550, 'missing PE header')
  assert.equal(exe.readUInt16LE(pe + 4), 0x8664, 'expected x64 desktop')
  const assets = readdirSync(join(desktop, config.build.frontendDist, 'assets'))
    .filter(name => /\.(js|css)$/.test(name))
  assert.ok(assets.some(name => /^index-.*\.js$/.test(name)), 'missing frontend entry point')
  for (const asset of assets) assert.ok(exe.includes(asset), 'missing embedded ' + asset)
  for (const flag of ['--register-shell', '--unregister-shell']) assert.ok(exe.includes(flag), flag)
  console.log('M7C DESKTOP PASSED', exe.length, 'bytes,', assets.length, 'assets')
}

const sevenZipIndex = process.argv.indexOf('--sevenzip')
let sevenZip
if (sevenZipIndex >= 0) {
  const path = process.argv[sevenZipIndex + 1]
  assert.ok(path && !path.startsWith('--'), 'supply the path to 7z.exe or 7za.exe')
  sevenZip = resolve(path)
}
if (process.argv.includes('--smoke')) {
  const output = execFileSync('powershell', ['-NoProfile', '-ExecutionPolicy', 'Bypass',
    '-File', join(cwd, 'scripts/bench-codecs.ps1'), '-SizeMB', '2', '-Runs', '1',
    ...(sevenZip ? ['-SevenZip', sevenZip] : [])],
  { cwd, encoding: 'utf8' })
  for (const task of ['zip-create', 'zip-extract', '7z-extract']) {
    assert.ok(output.includes('ArchiveKit ' + task + ' SHA256 OK'), output)
    if (sevenZip) assert.ok(output.includes('7-Zip ' + task + ' SHA256 OK'), output)
  }
  console.log(output)
}

if (sevenZip) {
  const cli = join(release, 'ac-cli.exe')
  mkdirSync(join(cwd, '.tmp'), { recursive: true })
  const work = mkdtempSync(join(cwd, '.tmp', 'm7c-interop-'))
  const run = (exe, args) => execFileSync(exe, args, { cwd: work, windowsHide: true, timeout: 60000 })
  const name = '测试 data.bin'
  const data = Buffer.from(Array.from({ length: 8192 }, (_, i) => i % 256))
  writeFileSync(join(work, name), data)
  for (const ext of ['zip', '7z']) {
    for (const encrypted of [false, true]) {
      const label = encrypted ? 'encrypted' : 'plain'
      const ours = `ours-${label}.${ext}`
      const theirs = `theirs-${label}.${ext}`
      const password = 'm7c-test-only'
      const cliPass = encrypted ? ['--password', password] : []
      const zPass = encrypted ? ['-p' + password] : []
      const cliMode = encrypted && ext === '7z' ? ['--encrypt-names'] : []
      const zMode = encrypted ? [ext === '7z' ? '-mhe=on' : '-mem=AES256'] : []
      run(cli, ['create', ours, name, ...cliPass, ...cliMode])
      run(sevenZip, ['t', ...zPass, ours])
      assert.ok(run(sevenZip, ['x', '-so', ...zPass, ours, name]).equals(data), ours)
      run(sevenZip, ['a', '-t' + ext, ...zPass, ...zMode, theirs, name])
      const out = `out-${label}-${ext}`
      run(cli, ['extract', theirs, out, '--into-folder', 'never', ...cliPass])
      assert.ok(readFileSync(join(work, out, name)).equals(data), theirs)
      console.log('M7C 7-ZIP INTEROP PASSED', ext, label, 'both directions')
    }
  }
}

if (process.argv.includes('--installer')) {
  const file = join(release, 'bundle/nsis',
    `${config.productName}_${config.version}_x64-setup.exe`)
  const built = statSync(file).mtimeMs
  // Tauri restores the original EXE after makensis writes the bundle. This can
  // advance its mtime slightly. The install test compares the actual SHA-256.
  assert.ok(statSync(program).mtimeMs <= built + 2000, 'installer predates desktop executable')
  for (const input of [hooksPath, join(desktop, 'tauri.conf.json')]) {
    assert.ok(built >= statSync(input).mtimeMs, 'installer predates ' + input)
  }
  const bytes = readFileSync(file)
  assert.equal(bytes.toString('ascii', 0, 2), 'MZ')
  assert.ok(bytes.includes(Buffer.from('NullsoftInst')), 'missing NSIS header')
  console.log(file, bytes.length, 'bytes')
  assert.ok(bytes.length <= 20_000_000, 'installer exceeds 20 MB')
}
