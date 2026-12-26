import assert from 'node:assert/strict'
import path from 'node:path'
import { fileURLToPath, pathToFileURL } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const target = path.resolve(here, '../apps/desktop/src/theme.ts')
const mod = await import(pathToFileURL(target).href)

assert.equal(typeof mod.resolveTheme, 'function', 'theme.ts must export resolveTheme')
assert.equal(typeof mod.isThemePreference, 'function', 'theme.ts must export isThemePreference')
assert.equal(typeof mod.applyTheme, 'function', 'theme.ts must export applyTheme')

assert.equal(mod.resolveTheme('light', true), 'light')
assert.equal(mod.resolveTheme('dark', false), 'dark')
assert.equal(mod.resolveTheme('system', true), 'dark')
assert.equal(mod.resolveTheme('system', false), 'light')

assert.equal(mod.isThemePreference('system'), true)
assert.equal(mod.isThemePreference('light'), true)
assert.equal(mod.isThemePreference('dark'), true)
assert.equal(mod.isThemePreference('blue'), false)
assert.equal(mod.isThemePreference(null), false)
assert.equal(mod.isThemePreference(undefined), false)

const fake = {
  attrs: {},
  setAttribute(name, value) { this.attrs[name] = value },
}
mod.applyTheme(fake, 'dark')
assert.equal(fake.attrs['data-theme'], 'dark')
mod.applyTheme(fake, 'light')
assert.equal(fake.attrs['data-theme'], 'light')

const fakeStorage = {
  map: {},
  getItem(key) { return Object.prototype.hasOwnProperty.call(this.map, key) ? this.map[key] : null },
  setItem(key, value) { this.map[key] = String(value) },
}
assert.equal(mod.readStoredTheme(fakeStorage), 'system')
mod.writeStoredTheme(fakeStorage, 'dark')
assert.equal(mod.readStoredTheme(fakeStorage), 'dark')
fakeStorage.setItem(mod.THEME_STORAGE_KEY, 'bogus')
assert.equal(mod.readStoredTheme(fakeStorage), 'system')

console.log('THEME LOGIC PASSED')
