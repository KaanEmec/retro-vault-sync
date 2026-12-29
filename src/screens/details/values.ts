// How the vault's texts for details and media are shown, and which come first.

import { bytes, dateTime } from '../../lib/format'
import { usesDiscs } from '../../lib/systems'
import { text } from '../../lib/text'
import type { Field, MediaFile, MediaType } from '../../lib/types'

/** Always shown, also when they are missing. */
export const coreFields: Field[] = ['genre', 'release_date', 'players', 'developer', 'publisher']
export const coreMedia: MediaType[] = ['cover', 'physical_media', 'screenshot', 'video', 'manual']
/** Videos and manuals open in their own way. */
export const isPicture = (kind: MediaType) => kind !== 'video' && kind !== 'manual'

export function mediaName(kind: MediaType, system: string): string {
  if (kind !== 'physical_media') return text.media[kind]
  return usesDiscs(system) ? text.vault.discArt : text.vault.cartArt
}

export const mediaIcon = (kind: MediaType, system: string) => {
  if (kind === 'physical_media') return usesDiscs(system) ? 'disc' : 'cart'
  if (kind === 'cover' || kind === 'video' || kind === 'manual') return kind
  return 'image'
}

/** The main file of a kind. */
export const mainOf = (media: MediaFile[], kind: MediaType) =>
  media.find((file) => file.kind === kind && file.main) ?? media.find((file) => file.kind === kind)

/** `PNG · 1 MB · USA · Disc 2 · OLD CARD`. */
export function mediaFacts(file: MediaFile): string {
  const type = /\.(\w+)$/.exec(file.name)?.[1]?.toUpperCase()
  return [
    type,
    file.duration !== null && clock(file.duration),
    bytes(file.bytes),
    file.region,
    file.language,
    file.disc && text.details.disc(file.disc),
    file.source,
  ]
    .filter(Boolean)
    .join(' · ')
}

/** `0:12`, `1:02:05`. */
export function clock(seconds: number): string {
  const whole = Math.round(seconds)
  const [h, m, s] = [Math.floor(whole / 3600), Math.floor(whole / 60) % 60, whole % 60]
  const two = (part: number) => String(part).padStart(2, '0')
  return h ? `${h}:${two(m)}:${two(s)}` : `${m}:${two(s)}`
}

const flags: Field[] = ['favorite', 'hidden', 'completed', 'kid_game', 'broken']

/** A detail in words. The vault keeps its canonical text, described in the engine's `Field`. */
export function fieldText(field: Field, value: string): string {
  if (field === 'release_date') return dateText(value)
  if (field === 'players') return value.replace('-', '–')
  if (field === 'rating') return `${Math.round(Number(value) * 100)}%`
  if (field === 'play_time') return clock(Number(value))
  if (field === 'last_played') return dateTime(value)
  if (flags.includes(field)) return value === 'true' ? text.details.yes : text.details.no
  return value
}

const isDate = /^\d{4}(-\d{2}(-\d{2})?)?$/

function dateText(value: string): string {
  if (!isRealDate(value)) return value
  return new Intl.DateTimeFormat('en-GB', {
    year: 'numeric',
    month: value.length > 4 ? 'short' : undefined,
    day: value.length > 7 ? 'numeric' : undefined,
    timeZone: 'UTC',
  }).format(new Date(value))
}

/** A year, a month or a day that exists. */
export function isRealDate(value: string): boolean {
  if (!isDate.test(value)) return false
  const date = new Date(value)
  return !isNaN(date.getTime()) && date.toISOString().startsWith(value)
}
