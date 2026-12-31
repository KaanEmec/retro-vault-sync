// How step 1 of Export names a remembered destination: its place, its apps and what waits.

import { app } from '../../lib/app.svelte'
import type { IconName } from '../../lib/icons'
import { text } from '../../lib/text'
import type { Remembered } from '../../lib/types'
import { task } from './task.svelte'

const driveAt = (path: string) => task.drives.find((drive) => drive.path === path)

/** Such as `SD card · RETRO`, or the folder. */
export function placeOf({ path }: Remembered): string {
  const drive = driveAt(path)
  return drive ? `${text.export.drives[drive.kind]} · ${drive.name}` : path
}

export function iconOf({ path }: Remembered): IconName {
  const kind = driveAt(path)?.kind
  return kind === 'card' ? 'sd' : (kind ?? 'folder')
}

/** Such as `ES-DE + RetroArch`. */
export const appsOf = ({ apps }: Remembered) =>
  apps.map((id) => task.targets.find((one) => one.id === id)?.productName ?? id).join(' + ')

export const choiceOf = ({ systems, singleGames }: Remembered) =>
  text.remembered.choice(systems.map((id) => app.systemName(id)).join(', '), singleGames)

/** In words and with an icon, never only by colour. */
export function statusOf({ card, waiting }: Remembered): {
  icon: IconName
  words: string
  tone: 'good' | 'warn' | 'plain'
} {
  const counts = text.remembered.counts(waiting)
  const words = text.remembered
  if (card === 'away') {
    return { icon: 'drive', tone: 'plain', words: counts ? words.awayWaiting(counts) : words.away }
  }
  if (card === 'no_record') return { icon: 'sd', tone: 'warn', words: words.noRecord }
  if (card === 'other_mark') return { icon: 'warn', tone: 'warn', words: words.otherMark }
  if (card === 'other_drive') return { icon: 'warn', tone: 'warn', words: words.otherDrive }
  if (card === 'no_mark') return { icon: 'sd', tone: 'warn', words: words.noMark }
  return counts
    ? { icon: 'changed', tone: 'warn', words: words.waiting(counts) }
    : { icon: 'verified', tone: 'good', words: words.upToDate }
}
