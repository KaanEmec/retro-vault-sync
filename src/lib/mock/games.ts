// The invented vault of the browser preview and of all screen tests: 42 games on five systems.
// Six of them have something wrong. No title, company or file belongs to a real game.

import type { ArcadeSet, Field, FileStatus, MediaFile, MediaType, System } from '../types'

export interface MockGame {
  id: number
  system: string
  /** File name without its type. */
  base: string
  extension: string
  bytes: number
  region: string
  status: FileStatus
  missingDisc: number | null
  arcadeSet?: ArcadeSet
  /** Kinds that came from the source, one file each. */
  media: MediaType[]
  /** Files the person added, or uses for a second kind. */
  added?: MediaFile[]
  /** Media id of the person's choice for a kind. */
  main?: Partial<Record<MediaType, number>>
  original: Partial<Record<Field, string>>
  /** The game database that filled in an original. */
  filledBy?: Partial<Record<Field, string>>
  /** The game database whose value the person took as an edit. */
  takenFrom?: Partial<Record<Field, string>>
  /** Personal edits. `null` clears a field. */
  edits: Partial<Record<Field, string | null>>
  tags: string[]
  favorite: boolean
  importId: number
}

export const MB = 1024 * 1024
export const FIRST_IMPORT = 1

export const systems: System[] = [
  { id: 'psx', name: 'PlayStation' },
  { id: 'gba', name: 'Game Boy Advance' },
  { id: 'snes', name: 'Super Nintendo' },
  { id: 'megadrive', name: 'Mega Drive' },
  { id: 'gb', name: 'Game Boy' },
]
/** Known systems without games in the vault. */
export const otherSystems: System[] = [
  { id: 'arcade', name: 'Arcade' },
  { id: 'dreamcast', name: 'Dreamcast' },
  { id: 'n64', name: 'Nintendo 64' },
  { id: 'nes', name: 'Nintendo Entertainment System' },
  { id: 'saturn', name: 'Saturn' },
]

export const extensions: Record<string, string> = {
  psx: 'chd',
  gba: 'gba',
  snes: 'sfc',
  megadrive: 'md',
  gb: 'gb',
}
const firstYear: Record<string, number> = {
  psx: 1997,
  gba: 2001,
  snes: 1991,
  megadrive: 1989,
  gb: 1990,
}
const unitSize: Record<string, number> = { gba: 8, snes: 2, megadrive: 1, gb: 0.25 }
const discSizes = [342, 412, 526, 318, 451, 470, 286, 392, 483, 313]

// title | genre
const titles: Record<string, string> = {
  psx: `Arc Drift|Racing, Blue Meridian|Adventure, Echo Run|Platformer, Glass Harbor|Adventure,
    Ion Racer|Racing, Last Signal|Strategy, Night Ferry|Mystery, Solar Crest|RPG,
    Super Circuit|Racing, Twin Peak Rally|Racing`,
  gba: `Amber Road|RPG, Bitstream|Puzzle, Crater Quest|Adventure, Drift League|Racing,
    Horizon GT|Racing, Iris Bay|Action, Pocket Rally|Racing, Riverbound|Adventure, Solar Pilot|Shooter`,
  snes: `Alpine Run|Sports, Blade Rush|Action, Copper Ridge|Adventure, Crystal Wing|Shooter,
    Delta Forge IX|Action, Moon Glider|Platformer, Nova Twins|Platformer, Tidepool|Puzzle`,
  megadrive: `Action Squad|Action, Afterglow|Platformer, Burnout City|Racing, Jade Circuit|Racing,
    Night Courier|Racing, Orbit Club|Sports, Overland Hills|Racing, Wild River|Sports`,
  gb: `Boulder Bay|Puzzle, Dash League|Sports, Night Shift|Action, Sky Atlas|Adventure,
    Star Vale|RPG, Sunset Relay|Racing, Tidal Loop|Puzzle`,
}
const regions = ['Japan', 'USA', 'Europe', 'USA', 'World']
const developers = [
  'Vertex Works',
  'Northstar Studio',
  'Atlas Soft',
  'Beacon Interactive',
  'Nimbus',
  'Signal House',
]
const publishers = ['Skyline', 'Maple Soft', 'Arcadia', 'Orion Games', 'Lotus']

// Numbers are ten times the system's position plus the game's position.
const favorites = [0, 1, 3, 11, 14, 21, 31, 42]
const tagged: Record<string, number[]> = {
  Starter: [0, 1, 2, 6, 10, 12, 14, 22, 23, 30, 35, 40, 41],
  Travel: [2, 5, 8, 14, 15, 18, 20, 21, 32, 33, 44],
  'Co-op': [0, 3, 15, 26, 35, 37],
  'Must play': [1, 2, 7, 11, 13, 23, 24, 32, 42, 43],
}
const wrong: Record<number, FileStatus> = {
  1: 'missing',
  6: 'changed',
  12: 'unknown',
  24: 'missing',
  33: 'changed',
  45: 'unknown',
}

export function inventedGames(): MockGame[] {
  return systems.flatMap(({ id: system }, i) =>
    titles[system]!.split(',').map((entry, j) => {
      const [title, genre] = entry.trim().split('|') as [string, string]
      const n = i * 10 + j
      const region = regions[j % 5]!
      const status = wrong[n] ?? 'verified'
      const size = system === 'psx' ? discSizes[j]! : unitSize[system]! * [1, 2, 1, 2][j % 4]!
      // Disc 1 of Blue Meridian is there, disc 2 is not.
      const bytes = n === 1 ? 382 : status === 'missing' ? 0 : size
      const tags = Object.keys(tagged).filter((tag) => tagged[tag]!.includes(n))
      const several = tags.includes('Co-op') || ['Sports', 'Racing'].includes(genre)
      return {
        id: n + 1,
        system,
        base: `${title} (${region})`,
        extension: extensions[system]!,
        bytes: bytes * MB,
        region,
        status,
        missingDisc: n === 1 ? 2 : null,
        media: inventedMedia(n),
        original: {
          title,
          genre,
          region,
          release_date: String(firstYear[system]! + (j % 6)),
          ...(n % 8 !== 4 && { players: several ? '1-2' : '1' }),
          ...(n % 9 !== 5 && { developer: developers[n % 6]! }),
          ...(n % 4 !== 1 && { publisher: publishers[n % 5]! }),
        },
        edits: {},
        tags,
        favorite: favorites.includes(n),
        importId: FIRST_IMPORT,
      }
    }),
  )
}

function inventedMedia(n: number): MediaType[] {
  const media: MediaType[] = []
  if (n % 9 !== 7) media.push('cover')
  if (n % 4 !== 2) media.push('physical_media')
  if (n % 7 !== 3) media.push('screenshot')
  if (n % 3 !== 2) media.push('video')
  if (n % 3 === 0) media.push('manual')
  return media
}

/** The same games over and over, for measuring large vaults. */
export function manyGames(count: number): MockGame[] {
  const games = inventedGames()
  return Array.from({ length: count }, (_, n) => {
    const game = games[n % games.length]!
    const round = Math.floor(n / games.length)
    if (!round) return game
    const title = `${game.original.title} ${round + 1}`
    return {
      ...game,
      id: n + 1000,
      base: `${title} (${game.region})`,
      original: { ...game.original, title },
      edits: {},
      favorite: false,
    }
  })
}

export const shown = (game: MockGame, field: Field): string | null =>
  field in game.edits ? (game.edits[field] ?? null) : (game.original[field] ?? null)

export const mediaKinds = (game: MockGame): MediaType[] => [
  ...new Set([...game.media, ...(game.added ?? []).map((file) => file.kind)]),
]

export const titleOf = (game: MockGame) => shown(game, 'title') ?? game.base
