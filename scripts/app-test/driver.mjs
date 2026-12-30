// Drives the built app through WebDriver (tauri-driver on port 4444) and answers GTK's folder
// dialogs with xdotool, as a person would. Shared by the scripts next to it.

import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'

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
  } finally {
    await wd('DELETE', `/session/${session}`).catch(() => {})
  }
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
// Delete drops what GTK completes by itself, such as a single subfolder.
export async function pick(button, folder) {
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
