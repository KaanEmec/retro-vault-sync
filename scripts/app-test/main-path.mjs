// The main path in the built app on Linux: first opening, import layout A, edit a title, choose
// the second cover, export to ES-DE. Runs inside the container of `run.sh`, which starts Xvfb and
// tauri-driver. The system's folder dialogs are answered with xdotool.
//
// node main-path.mjs <app> <work folder with source/, vault/ and card/>

import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'

const [app, work] = process.argv.slice(2)
const source = path.join(work, 'source')
const vault = path.join(work, 'vault')
const card = path.join(work, 'card')
const TITLE = 'Voyage & Tide: Linux Cut'
// What J7.6 expects of this game on ES-DE (crates/engine/tests/journeys/devices.rs).
const GAMELIST = `<?xml version="1.0"?>
<gameList>
\t<game>
\t\t<path>./Sea/Voyage.m3u</path>
\t\t<name>${TITLE.replace('&', '&amp;')}</name>
\t\t<sortname>Voyage</sortname>
\t\t<releasedate>19981003T000000</releasedate>
\t\t<rating>0.8</rating>
\t\t<favorite>true</favorite>
\t</game>
</gameList>
`
const COVER = 'a1b7eb81d77385f384307de578f84aff4277c11d599c1462ecf1b19daaf75c52'

const sleep = ms => new Promise(done => setTimeout(done, ms))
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
const js = (script, ...args) => wd('POST', `/session/${session}/execute/sync`, { script, args })

// The first visible control whose name matches, as a person reads it.
const FIND = `
  const [pattern, kinds] = arguments
  const name = el => (el.getAttribute('aria-label') || el.labels?.[0]?.textContent || el.textContent || '').replace(/\\s+/g, ' ').trim()
  const shown = el => el.getClientRects().length > 0
  const hit = [...document.querySelectorAll(kinds)].find(el => shown(el) && new RegExp(pattern).test(name(el)))`

async function until(what, test, seconds = 30) {
  for (let i = 0; i < seconds * 4; i++) {
    if (await test()) return
    await sleep(250)
  }
  throw new Error(`waited ${seconds} s for ${what}`)
}
const text = () => js('return document.body.innerText')
const see = wanted => until(`"${wanted}"`, async () => (await text()).includes(wanted))

async function click(pattern, seconds = 30) {
  const kinds = 'button,[role=button],a,label'
  const found = () => js(`${FIND}; if (hit && !hit.disabled) { hit.click(); return true } return false`, pattern, kinds)
  await until(`a button ${pattern}`, found, seconds).catch(async error => {
    const names = await js(`return [...document.querySelectorAll('button')].filter(b => b.getClientRects().length)
      .map(b => (b.getAttribute('aria-label') || b.textContent).trim() + (b.disabled ? ' (off)' : ''))`)
    throw new Error(`${error.message}; buttons: ${names.join(' | ')}`)
  })
  console.log(`clicked ${pattern}`)
}

async function type(label, value) {
  const field = await js(`${FIND}; return hit || null`, label, 'input,textarea')
  const id = Object.values(field)[0]
  await wd('POST', `/session/${session}/element/${id}/clear`, {})
  await wd('POST', `/session/${session}/element/${id}/value`, { text: value })
}

async function choose(label, option) {
  const done = await js(`${FIND}; if (!hit) return false
    const o = [...hit.options].find(o => o.text === arguments[2]); if (!o) return false
    hit.value = o.value; hit.dispatchEvent(new Event('change', { bubbles: true })); return true`,
    label, 'select', option)
  if (!done) throw new Error(`no ${option} in ${label}`)
}

// GTK's dialog opens on Recent, where a typed path does nothing. Home first, then the path.
// Delete drops what GTK completes by itself, such as a single subfolder.
async function pick(button, folder) {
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
  await see(folder)
  console.log(`picked ${folder}`)
}

function digests(folder) {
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
const sha256 = file => createHash('sha256').update(fs.readFileSync(file)).digest('hex')

function check(what, ok) {
  console.log(`${ok ? 'ok  ' : 'FAIL'} ${what}`)
  if (!ok) process.exitCode = 1
}

const before = digests(source)
session = (await wd('POST', '/session', {
  capabilities: { alwaysMatch: { 'tauri:options': { application: app } } },
})).sessionId
try {
  await see('Bring your games together')
  await click('^Import my games')
  await pick('^Local folder', source)
  await pick('^Add a separate media folder', path.join(source, 'Alternates'))
  await click('^Scan source$')
  await see('1 game ready to import')
  await pick('^Choose vault folder', vault)
  await click('^Start import$')
  await see('1 game imported and checked')

  await click('^View imported games')
  await click('^Edit details')
  await type('^Title$', TITLE)
  await click('^Save changes')
  await see(TITLE)
  await click('^Manage$')
  await click('^Voyage \\(2\\)\\.png')
  await until('the second cover as main', async () =>
    js(`${FIND}; return Boolean(hit)`, '^Voyage \\(2\\)\\.png .*Main$', 'button'))
  await click('^Close$')
  await until('the dialog to close', async () => !(await text()).includes('Manage media'))

  // Export waits until the import's own work after the copy is finished.
  await click('^Export$', 300)
  await pick('^Local folder', card)
  await choose('^Format$', 'ES-DE')
  await choose('^Target platform$', 'Linux')
  await click('^Review export$')
  await see('Review before exporting')
  // Invented games come without the console's system files.
  await click('^Continue without this file')
  await click('^Export 1 game$')
  await see('1 game exported and checked')
} finally {
  await wd('DELETE', `/session/${session}`).catch(() => {})
}

const games = path.join(card, 'ROMs/psx/Sea/Voyage.m3u')
const read = file => fs.readFileSync(path.join(card, file), 'utf8')
check('the game list has the edited title', read('ES-DE/gamelists/psx/gamelist.xml') === GAMELIST)
check('the playlist names both discs', read('ROMs/psx/Sea/Voyage.m3u/Voyage.m3u') === 'D1/Day.cue\nD2/Night.cue\n')
check('the second cover was exported', sha256(path.join(card, 'ES-DE/downloaded_media/psx/covers/Sea/Voyage.m3u.png')) === COVER)
for (const disc of ['D1/Day.cue', 'D1/Day data.bin', 'D1/Day audio.bin', 'D2/Night.cue', 'D2/Night.bin']) {
  check(`${disc} has the bytes of the source`, sha256(path.join(games, disc)) === sha256(path.join(source, 'ROMs/psx/Sea', disc)))
}
check('the source is unchanged', digests(source) === before)
