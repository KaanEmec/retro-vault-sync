// Drives the built app through WebDriver (tauri-driver on port 4444) and answers GTK's folder
// dialogs with xdotool, as a person would. Shared by the scripts next to it.

import { execFileSync } from 'node:child_process'
import { createHash, randomFillSync } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import zlib from 'node:zlib'

export const sleep = ms => new Promise(done => setTimeout(done, ms))
let session
async function wd(method, url, body) {
  const response = await fetch(`http://127.0.0.1:4444${url}`, {
    method,
    headers: { 'content-type': 'application/json' },
    body: body && JSON.stringify(body),
  })
  const { value } = await response.json()
  if (value?.error) throw new Error(`${value.error}: ${value.message}`)
  return value
}
export const js = (script, ...args) => wd('POST', `/session/${session}/execute/sync`, { script, args })

// Starts the app, runs `steps` and closes it again, also when a step fails.
export async function withApp(app, steps) {
  session = (await wd('POST', '/session', {
    capabilities: { alwaysMatch: { 'tauri:options': { application: app } } },
  })).sessionId
  try {
    await steps()
  } catch (error) {
    console.log(`--- the window showed:\n${await text().catch(() => '')}\n---`)
    throw error
  } finally {
    // Ending the session leaves the app running inside the AppImage, and it keeps the vault.
    // Without a window manager there is no close button: this is what the window does once a
    // person closed it.
    await js(`window.__TAURI_INTERNALS__.invoke('plugin:window|destroy', { label: 'main' })`).catch(() => {})
    await wd('DELETE', `/session/${session}`).catch(() => {})
  }
  const running = () => { try { return execFileSync('pgrep', ['-l', 'retro-vault'], { encoding: 'utf8' }) } catch { return '' } }
  await until('the app to end', () => !running(), 10).catch(error => { console.log(running()); throw error })
}

// The first visible control whose name matches, as a person reads it.
export const FIND = `
  const [pattern, kinds] = arguments
  const name = el => (el.getAttribute('aria-label') || el.labels?.[0]?.textContent || el.textContent || '').replace(/\\s+/g, ' ').trim()
  const shown = el => el.getClientRects().length > 0
  const hit = [...document.querySelectorAll(kinds)].find(el => shown(el) && new RegExp(pattern).test(name(el)))`

export async function until(what, test, seconds = 30) {
  for (let i = 0; i < seconds * 4; i++) {
    if (await test()) return
    await sleep(250)
  }
  throw new Error(`waited ${seconds} s for ${what}`)
}
export const text = () => js('return document.body.innerText')
export const see = (wanted, seconds) => until(`"${wanted}"`, async () => (await text()).includes(wanted), seconds)

export async function click(pattern, seconds = 30) {
  const kinds = 'button,[role=button],a,label'
  const found = () => js(`${FIND}; if (hit && !hit.disabled) { hit.click(); return true } return false`, pattern, kinds)
  await until(`a button ${pattern}`, found, seconds).catch(async error => {
    const names = await js(`return [...document.querySelectorAll('button')].filter(b => b.getClientRects().length)
      .map(b => (b.getAttribute('aria-label') || b.textContent).trim() + (b.disabled ? ' (off)' : ''))`)
    throw new Error(`${error.message}; buttons: ${names.join(' | ')}`)
  })
  console.log(`clicked ${pattern}`)
}

export async function type(label, value) {
  const field = await js(`${FIND}; return hit || null`, label, 'input,textarea')
  const id = Object.values(field)[0]
  await wd('POST', `/session/${session}/element/${id}/clear`, {})
  await wd('POST', `/session/${session}/element/${id}/value`, { text: value })
}

export async function choose(label, option) {
  const done = await js(`${FIND}; if (!hit) return false
    const o = [...hit.options].find(o => o.text === arguments[2]); if (!o) return false
    hit.value = o.value; hit.dispatchEvent(new Event('change', { bubbles: true })); return true`,
    label, 'select', option)
  if (!done) throw new Error(`no ${option} in ${label}`)
}

// GTK's dialog opens on Recent, where a typed path does nothing. Home first, then the path.
// Delete drops what GTK completes by itself, such as a single subfolder. `shown` is what the
// window shows once it has the folder.
export async function pick(button, folder, shown = folder) {
  const xdo = (...args) => execFileSync('xdotool', args, { encoding: 'utf8' }).trim()
  const before = xdo('search', '--onlyvisible', '--name', '.').split('\n')
  click(button)
  let dialog
  await until('the folder dialog', () => {
    const now = xdo('search', '--onlyvisible', '--name', '.').split('\n')
    dialog = now.find(id => !before.includes(id) && xdo('getwindowname', id) !== 'retro-vault-sync')
    return Boolean(dialog)
  })
  await sleep(700)
  xdo('windowfocus', '--sync', dialog)
  xdo('mousemove', '--window', dialog, '60', '59', 'click', '1')
  await sleep(700)
  xdo('key', 'ctrl+l')
  xdo('key', 'ctrl+a')
  xdo('type', '--delay', '15', folder)
  await sleep(700)
  xdo('key', 'Delete')
  xdo('key', 'Return')
  await sleep(1500)
  if (xdo('search', '--onlyvisible', '--name', '.').split('\n').includes(dialog)) xdo('key', 'Return')
  await see(shown, 60)
  console.log(`picked ${folder}`)
}

export function digests(folder) {
  const out = []
  const walk = dir => {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const file = path.join(dir, entry.name)
      if (entry.isDirectory()) walk(file)
      else out.push(`${path.relative(folder, file)} ${fs.statSync(file).mtimeMs} ${sha256(file)}`)
    }
  }
  walk(folder)
  return out.sort().join('\n')
}
export const sha256 = file => createHash('sha256').update(fs.readFileSync(file)).digest('hex')

export function check(what, ok) {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`)
  if (!ok) process.exitCode = 1
}

// An invented library big enough to stop while it copies: 20 games of 32 MB of random bytes in
// an ES-DE layout. A copy of it takes several seconds even on a fast disk.
export const GAMES = 20
export function bigLibrary(folder) {
  const roms = path.join(folder, 'ROMs/gba')
  if (fs.existsSync(roms)) return
  fs.mkdirSync(roms, { recursive: true })
  const bytes = Buffer.alloc(32 << 20)
  for (let i = 1; i <= GAMES; i++) fs.writeFileSync(path.join(roms, `Game ${i}.gba`), randomFillSync(bytes))
}

// Whether folder `b` holds the games of folder `a`, each once and with the same bytes.
export function sameGames(a, b) {
  const games = dir => fs.existsSync(dir) ? fs.readdirSync(dir).filter(name => !name.startsWith('.')).sort() : []
  const [want, got] = [games(a), games(b)]
  return want.join() === got.join() && want.every(name => sha256(path.join(a, name)) === sha256(path.join(b, name)))
}

// Temporary copies an export leaves until it goes on or is discarded.
export function leftovers(folder) {
  return fs.readdirSync(folder, { recursive: true }).filter(file => path.basename(file).startsWith('.rvs-'))
}

// First opening: import all of `library` into a new vault in `vault`.
export async function importLibrary(library, vault) {
  await see('Bring your games together')
  await click('^Import my games')
  await pick('^Local folder', library, `What do you want from ${path.basename(library)}?`)
  await see(`${GAMES} games`)
  await pick('^Choose vault folder', vault)
  await click('^Start import$')
}

// Export the whole vault to ES-DE in `folder`, up to the review.
export async function reviewExport(folder) {
  await click('^Export$', 300)
  await pick('^Local folder', folder)
  await choose('^Format$', 'ES-DE')
  await choose('^Target platform$', 'Linux')
  await click('^Review export$')
  await see('EXPORT SUMMARY')
}

// A restarted app reopens the vault where it was.
export async function vaultOpens(name) {
  await see(`${name} · 640 MB of games`, 60)
  check(`${name} opens again with its ${GAMES} games`, (await text()).includes(`${GAMES} verified`))
}

// Waits until a running copy has checked `percent` of its bytes.
export const reach = percent => until(`${percent}% copied`, async () => {
  const shown = (await text()).match(/^(\d+)%$/m)
  return shown && Number(shown[1]) >= percent
}, 120)

// Ticks the box a person reads as `pattern`.
export async function tick(pattern) {
  const done = await js(`${FIND}; if (!hit || hit.disabled) return false; hit.click(); return true`, pattern, 'input')
  if (!done) throw new Error(`no box ${pattern}`)
  console.log(`ticked ${pattern}`)
}

// Writes invented files: game files with bytes of their own name, so that the same name has the
// same bytes in every library, and pictures as small PNGs of one colour.
export function writeLibrary(folder, files) {
  for (const [file, content] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(folder, file)), { recursive: true })
    fs.writeFileSync(path.join(folder, file), content ?? Buffer.alloc(64 << 10, path.basename(file)))
  }
}
export function png(width, height, [r, g, b]) {
  const chunk = (type, data) => {
    const body = Buffer.concat([Buffer.from(type), data])
    const size = Buffer.alloc(4)
    size.writeUInt32BE(data.length)
    const crc = Buffer.alloc(4)
    crc.writeUInt32BE(zlib.crc32(body))
    return Buffer.concat([size, body, crc])
  }
  const head = Buffer.alloc(13)
  head.writeUInt32BE(width, 0)
  head.writeUInt32BE(height, 4)
  head.set([8, 2, 0, 0, 0], 8)
  const row = Buffer.concat([Buffer.from([0]), Buffer.from(Array(width).fill([r, g, b]).flat())])
  const pixels = zlib.deflateSync(Buffer.concat(Array(height).fill(row)))
  const signature = Buffer.from([137, 80, 78, 71, 13, 10, 26, 10])
  return Buffer.concat([signature, chunk('IHDR', head), chunk('IDAT', pixels), chunk('IEND', Buffer.alloc(0))])
}

// Every file under `folder`, relative and sorted.
export const files = folder => fs.existsSync(folder)
  ? fs.readdirSync(folder, { recursive: true }).filter(file => fs.statSync(path.join(folder, file)).isFile()).sort()
  : []

// The first number in the line of the window that matches.
export async function shown(pattern) {
  const line = (await text()).split('\n').find(line => new RegExp(pattern).test(line))
  if (!line) throw new Error(`no line ${pattern}`)
  return Number(line.match(/\d[\d,]*/)[0].replace(/,/g, ''))
}

// A number of the review of an import, such as "Media files".
export const stat = name => js(`const at = [...document.querySelectorAll('dt')].find(dt => dt.textContent === arguments[0])
  return at ? Number(at.nextElementSibling.textContent.replace(/,/g, '')) : null`, name)

export const isOff = pattern => js(`${FIND}; return Boolean(hit?.disabled)`, pattern, 'button')
