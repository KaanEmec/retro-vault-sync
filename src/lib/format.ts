const KB = 1024

/** `4.01 GB`, `382 MB`, `256 KB`. */
export function bytes(count: number): string {
  if (count < KB) return `${count} B`
  if (count < KB ** 2) return `${Math.round(count / KB)} KB`
  if (count < KB ** 3) return `${round(count / KB ** 2, 10)} MB`
  if (count < KB ** 4) return `${round(count / KB ** 3, 100)} GB`
  return `${round(count / KB ** 4, 100)} TB`
}
const round = (value: number, steps: number) => Math.round(value * steps) / steps

const numbers = new Intl.NumberFormat('en')
/** `100,000`. */
export const number = (value: number) => numbers.format(value)

/** `1 game`, `42 games`. */
export const count = (value: number, one: string, many = `${one}s`) =>
  `${number(value)} ${value === 1 ? one : many}`

const dates = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium', timeStyle: 'short' })
/** `30 Dec 2026, 10:12` in the person's time zone. */
export const dateTime = (utc: string) => dates.format(new Date(utc))

const days = new Intl.DateTimeFormat('en-GB', { dateStyle: 'medium' })
/** `30 Dec 2026` in the person's time zone. */
export const date = (utc: string) => days.format(new Date(utc))

type Told = { title: string; version: string | null; fileName: string | null }
/** What tells a game from others with its title: `World, set 1`, `ffight.zip`, or both. */
export const versionOf = (game: Told) => [game.version, game.fileName].filter(Boolean).join(' · ')
/** The same behind the title, for a screen reader and a tooltip. */
export const titleWithVersion = (game: Told) =>
  [game.title, game.version, game.fileName].filter(Boolean).join(', ')

/** The last folder of a path, which Windows writes with `\`. A drive such as `E:\` is `E:`. */
export const folderName = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? path
