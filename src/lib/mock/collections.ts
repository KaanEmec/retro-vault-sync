// Invented collections for the import wizard. No title, file or list belongs to a real game.
// The path's last part chooses one.

import type * as T from '../types'
import { extensions, inventedGames, MB, type MockGame } from './games'

/** Every kind a collection can bring, media first. A kind's position is its bit in `has`. */
export const MEDIA: T.MediaType[] = [
  'cover',
  'back_cover',
  'box_3d',
  'physical_media',
  'screenshot',
  'title_screen',
  'logo',
  'fanart',
  'map',
  'video',
  'manual',
]
export const DETAILS: T.Field[] = [
  'title',
  'description',
  'genre',
  'series',
  'developer',
  'publisher',
  'players',
  'release_date',
  'rating',
  'favorite',
]
export const KINDS: T.ImportKind[] = [...MEDIA, ...DETAILS]
export const bit = (kind: T.ImportKind) => 1 << KINDS.indexOf(kind)

export interface SourceGame {
  id: number
  group: string
  title: string
  region: string | null
  /** File name without its type. */
  base: string
  extension: string
  /** `null`: the size follows the system that the folder gets. */
  bytes: number | null
  /** Kinds that the collection has, as bits. */
  has: number
  /** A game of the vault with the same name and another file, and what the game database says.
   *  `known` names both entries when the game database lists them. */
  match?: { vault: number; verdict: T.MatchVerdict; known?: [string, string] }
}

/** Favourites or a custom collection, with the games by their number. */
export interface SourceList {
  id: string
  name: string
  games: number[]
}

/** The entry key of a game: its file within its folder. */
export const keyOf = (game: SourceGame) => `${game.group}/${game.base}.${game.extension}`

export interface SourceGroup {
  id: string
  folder: string
  system: string | null
  suggestion: string | null
  reason: string | null
}

export interface Collection {
  source: Omit<T.ImportSource, 'path'>
  groups: SourceGroup[]
  games: SourceGame[]
  lists: SourceList[]
  noGameFiles: boolean
  saves: number
  settings: string[]
  excluded: T.ExcludedFiles[]
  /** Artwork of games that neither it nor the vault has. */
  unmatched: T.ImportPlan['unmatched']
}

/** The same numbers for the same seed. */
export function rnd(a: number, b = 0): number {
  let h = Math.imul(a + 1, 2654435761) ^ Math.imul(b + 7, 1597334677)
  h ^= h >>> 15
  h = Math.imul(h, 2246822519)
  h ^= h >>> 13
  return h >>> 0
}

const es: Omit<T.ImportSource, 'path'> = {
  product: 'es-de',
  productName: 'ES-DE',
  version: '3.4.0',
  evidence: ['ES-DE/gamelists', 'ES-DE/downloaded_media'],
  support: 'full',
  staysBehind: [],
  others: [],
}
const folders: Omit<T.ImportSource, 'path'> = {
  product: 'folders',
  productName: 'Folders',
  version: null,
  evidence: [],
  support: 'full',
  staysBehind: [],
  others: [],
}
const playnite: Omit<T.ImportSource, 'path'> = {
  product: 'playnite',
  productName: 'Playnite',
  version: null,
  evidence: ['library/database.json'],
  support: 'games_only',
  staysBehind: ['Titles and other edits', 'Favourites', 'Artwork'],
  others: [],
}
const minui: Omit<T.ImportSource, 'path'> = {
  ...es,
  product: 'minui',
  productName: 'MinUI',
  version: null,
  evidence: ['.system', 'Roms'],
}

const skyscraper: Omit<T.ImportSource, 'path'> = {
  product: 'skyscraper-cache',
  productName: 'Skyscraper cache',
  version: null,
  evidence: ['snes/db.xml', 'snes/quickid.xml'],
  support: 'full',
  staysBehind: [],
  others: [],
}

const empty = {
  lists: [],
  noGameFiles: false,
  saves: 0,
  settings: [],
  excluded: [],
  unmatched: { files: 0, bytes: 0 },
}
const samples = ['Sunward', 'Golden Vista', 'Quiet Planet']
const smallDetails = bit('title') | bit('genre') | bit('release_date') | bit('players')

/** The small sources of v1.0: three games in one folder, or a single file. */
function small(name: string, withMedia: boolean): Collection {
  const single = /\.\w+$/.test(name)
  const recognised = name === 'OLD CARD' || name === 'Playnite' || single
  const id = name === 'Cabinet' ? 'arcade' : recognised ? 'snes' : 'Family picks'
  const system = id === 'Family picks' ? null : id
  const media = withMedia ? bit('cover') | bit('screenshot') | bit('video') : 0
  const old = name === 'OLD CARD'
  return {
    ...empty,
    source: old ? es : name === 'Playnite' ? playnite : folders,
    groups: [
      {
        id,
        folder: id,
        system,
        suggestion: system ? null : 'snes',
        reason: system ? null : 'file type of one console',
      },
    ],
    games: (single ? samples.slice(0, 1) : samples).map((title, i) => ({
      id: i,
      group: id,
      title,
      region: 'USA',
      base: `${title} (USA)`,
      extension: extensions[system ?? 'snes'] ?? 'zip',
      bytes: null,
      has: media | smallDetails,
    })),
    saves: old ? 2 : 0,
    settings: old ? ['snes9x.opt'] : [],
    excluded: old ? [{ reason: 'login', files: 1, examples: ['es_settings.xml'] }] : [],
    unmatched: old ? { files: 12, bytes: 3_145_728 } : empty.unmatched,
  }
}

// prettier-ignore
const SYSTEMS = 'snes|megadrive|gba|psx|gb|nes|saturn|gamegear|arcade|ps2|dreamcast|segacd|n64|gbc|mastersystem|2-xl|adam|amiga|amstradcpc|apple2gs|arcadia|astrocde|atari7800|atarijaguarcd|atarist|atomiswave|bennugd|c64|cassettevision|cdimono1|chailove|chip-8|colecovision|cps1|crvision|dice|dragon32|enterprise|flash|fpinball|galaksija|gamecom|gametank|gp32|hbmame|intellivision|konamigq|laser310|lcdgames|love|macintosh|megaduck|microw8|model2|msx|mtx512|multivision|mz700|n3ds|namco11|namco22|naomi|nds|ngage|ngpc|openbor|palm|pc98|pcengine|pcw|pet|pico8|playdia|ps3|psxarcade|pv2000|rx78|sc3000|sega32x|sg-1000|singe|spectravideo|sufami|supracan|symbian|taitofx1|thumby|tic80|trs-80|tvgames|uzebox|vg5000|videopacplus|vis|wii|windows9x|wonderswancolor|xbox|zmachine|zx81'.split('|')
// prettier-ignore
const NAMES = 'Super Nintendo|Mega Drive|Game Boy Advance|PlayStation|Game Boy|Nintendo Entertainment System|Saturn|Game Gear|Arcade|PlayStation 2|Dreamcast|Sega CD|Nintendo 64|Game Boy Color|Master System|Mego 2-XL|Coleco Adam|Commodore Amiga|Amstrad CPC|Apple IIGS|Emerson Arcadia 2001|Bally Astrocade|Atari 7800|Atari Jaguar CD|Atari ST|Sammy Atomiswave|BennuGD|Commodore 64|Epoch Cassette Vision|Philips CD-i|ChaiLove|CHIP-8|ColecoVision|Capcom Play System|VTech CreatiVision|Discrete Logic Arcade|Dragon 32 and 64|Enterprise 64 and 128|Adobe Flash|Future Pinball|Galaksija|Tiger Game.com|GameTank|GamePark GP32|Homebrew MAME|Mattel Intellivision|Konami GQ|VTech Laser 310|LCD Handheld Games|LOVE|Apple Macintosh|Mega Duck|MicroW8|Sega Model 2|MSX|Memotech MTX512|Othello Multivision|Sharp MZ-700|Nintendo 3DS|Namco System 11|Namco System 22|Sega NAOMI|Nintendo DS|Nokia N-Gage|Neo Geo Pocket Color|OpenBOR|Palm OS|NEC PC-9800|PC Engine|Amstrad PCW|Commodore PET|PICO-8|Bandai Playdia|PlayStation 3|PlayStation Based Arcade|Casio PV-2000|Bandai RX-78|Sega SC-3000|Sega 32X|Sega SG-1000|Singe LaserDisc Games|Spectravideo|Sufami Turbo|Funtech Super A’Can|Symbian|Taito FX-1|TinyCircuits Thumby|TIC-80|Tandy TRS-80|Plug and Play TV Games|Uzebox|Philips VG 5000|Philips Videopac+ G7400|Tandy Video Information System|Nintendo Wii|Windows 9x|WonderSwan Color|Xbox|Infocom Z-machine|Sinclair ZX81'.split('|')

/** Names of the systems that the vault's invented `allSystems` doesn't know. */
export const collectionSystems: T.System[] = SYSTEMS.map((id, i) => ({ id, name: NAMES[i]! }))

// prettier-ignore
const A = 'Amber Copper Velvet Paper Marble Saffron Cobalt Walnut Thistle Juniper Pewter Linen Cedar Mustard Indigo Granite Willow Clover Barley Ginger Nutmeg Opal Russet Sable Tawny Umber Vermilion Wicker Yarrow Zinc Almond Birch Cinder Damson Ebony Fennel Gingham Hazel Ivory Jasper Kelp Lichen Maple Nettle Oaken Plum Quartz Rowan Slate Teal Alder Brass Chalk Dusty Elder Flint Gauze Heather Inky Jute Knitted Lilac Mossy Nickel Olive Pebble Quilted Rusty Sorrel Tin Upland Verbena Woollen Aspen Bramble Cotton Dewy Enamel Felt Glazed'.split(' ')
// prettier-ignore
const B = 'Heron Lantern Orchard Kettle Compass Almanac Causeway Parasol Bellows Turnip Harrier Windmill Teapot Gazette Lighthouse Umbrella Accordion Badger Carousel Dovecote Envelope Footbridge Greenhouse Hedgehog Inkwell Jamboree Kingfisher Ladle Mandolin Noodle Otter Pantry Quill Rowboat Signpost Trolley Upholstery Violin Wheelbarrow Yacht Zeppelin Anchovy Balcony Cupboard Dumpling Earmuff Ferret Gondola Haystack Iguana Jigsaw Kiosk Locket Marmot Napkin Ocarina Pelican Quiche Raincoat Sandpiper Thimble Ukulele Vicarage Walrus Xylophone Yodel Artichoke Biscuit Chimney Doorbell Escalator Flannel Gosling Hammock Icicle Jackdaw Kimono Lemonade Metronome Nightingale Oatmeal Pigeon Quilt Rhubarb Scarecrow Tambourine Urchin Vestibule Weathervane Yardstick Zither'.split(' ')
const regions = ['USA', 'Europe', 'Japan', 'World']
const unit: Record<string, number> = {
  psx: 120,
  saturn: 130,
  ps2: 260,
  dreamcast: 160,
  segacd: 110,
}
/** How many of 100 games have each kind, in the order of `KINDS`. */
const shares = [92, 38, 55, 48, 88, 70, 74, 41, 3, 64, 22, 100, 86, 86, 86, 86, 86, 86, 86, 86, 6]

/** The games of the vault as the collection has them, and the few that only share a name. */
function fromVault(id: (game: MockGame) => number, systems: string[], noFiles: boolean) {
  const vault = inventedGames().filter((game) => systems.includes(game.system))
  const games: SourceGame[] = vault.map((game) => ({
    id: id(game),
    group: game.system,
    title: game.original.title!,
    region: game.region,
    base: game.base,
    extension: game.extension,
    bytes: noFiles ? 0 : game.bytes,
    has: kinds(game.id, 1),
  }))
  const like = (
    title: string,
    verdict: T.MatchVerdict,
    change: Partial<SourceGame> = {},
    known?: [string, string],
  ) => {
    const at = vault.findIndex((game) => game.original.title === title)
    if (at < 0) return
    Object.assign(games[at]!, change, { match: { vault: vault[at]!.id, verdict, known } })
  }
  // Two editions of one game, matches nobody can judge, and one name for two games.
  like('Night Ferry', 'another_edition', { region: 'Europe', base: 'Night Ferry (Europe)' }, [
    'Night Ferry (USA)',
    'Night Ferry (Europe)',
  ])
  // The same contents under another name: it gets all the details.
  like('Crater Quest', 'same_file', { base: 'crater quest' })
  like('Amber Road', 'same_full_name')
  like('Bitstream', 'same_full_name')
  like('Tidepool', 'title_only', { region: null, base: 'tidepool' })
  like('Afterglow', 'different_game', {}, [
    'Afterglow (USA) by Atlas Soft',
    'Afterglow (USA) by Nimbus',
  ])
  return games
}

function kinds(seed: number, scale: number): number {
  let has = 0
  shares.forEach((share, k) => {
    if (k === KINDS.indexOf('title') || rnd(seed * 41, k + 20) % 100 < share * scale) has |= 1 << k
  })
  return has
}

/** A card with 100 systems, 20,000 games and six game lists. */
function bigCard(): Collection {
  const famous = [1120, 860, 1240, 980, 720, 790, 310, 260, 1450, 640, 380, 150, 310, 540, 280]
  const counts = SYSTEMS.map((_, i) => famous[i] ?? 20 + (rnd(i, 3) % 190))
  const rest = counts.slice(15).reduce((sum, n) => sum + n, 0)
  const left = 20000 - famous.reduce((sum, n) => sum + n, 0)
  for (let i = 15; i < counts.length; i++) counts[i] = Math.round((counts[i]! * left) / rest)
  counts[20]! += 20000 - counts.reduce((sum, n) => sum + n, 0)

  let next = 0
  const own = fromVault(() => next++, ['psx', 'gba', 'snes', 'megadrive', 'gb'], false)
  // The same name on another system is another game.
  own.push({
    id: next++,
    group: 'megadrive',
    title: 'Moon Glider',
    region: 'Japan',
    base: 'Moon Glider (Japan)',
    extension: 'md',
    bytes: MB,
    has: kinds(9001, 1),
    match: { vault: 26, verdict: 'other_system' },
  })
  const games: SourceGame[] = [...own]
  SYSTEMS.forEach((system, i) => {
    const have = own.filter((game) => game.group === system).length
    for (let k = have; k < counts[i]!; k++) {
      const at = (rnd(i + 2, 1) + k * 1783) % 8000
      const title = `${A[at % 80]} ${B[Math.floor(at / 80)]}`
      const region = regions[rnd(i * 9001 + k) % 4]!
      const id = next++
      games.push({
        id,
        group: system,
        title,
        region,
        base: `${title} (${region})`,
        extension: extensions[system] ?? 'zip',
        bytes: Math.round((unit[system] ?? 2) * MB * (0.6 + (rnd(i * 77 + k) % 80) / 100)),
        has: kinds(id, 1),
      })
    }
  })
  const main = games.filter((game) => SYSTEMS.indexOf(game.group) < 8)
  const pick = (seed: number, count: number) => {
    const out = new Set<number>()
    for (let j = 0; out.size < count; j++) out.add(main[rnd(j, seed) % main.length]!.id)
    return [...out].sort((a, b) => a - b)
  }
  const lists = [
    ['Favourites', 212],
    ['Sofa evenings', 64],
    ['Weekend', 18],
    ['Short games', 140],
    ['For the kids', 96],
    ['Finished', 75],
  ].map(([name, count], i) => ({
    id: i ? `collection/${name}` : 'favourites',
    name: i ? (name as string) : '',
    games: pick(400 + i, count as number),
  }))
  return {
    ...empty,
    source: es,
    groups: SYSTEMS.map((id) => ({ id, folder: id, system: id, suggestion: null, reason: null })),
    games,
    lists,
    saves: 214,
  }
}

/** Loose games in plain folders, one of them unknown, and no game lists. */
function attic(): Collection {
  const games: SourceGame[] = []
  const add = (group: string, title: string, region: string | null, bytes: number) =>
    games.push({
      id: games.length,
      group,
      title,
      region,
      base: region ? `${title} (${region})` : title.toLowerCase().replaceAll(' ', '_'),
      extension: group === 'Family picks' ? 'bin' : extensions[group]!,
      bytes,
      has: kinds(games.length, 0.12) | bit('title'),
    })
  for (const [group, count] of [
    ['snes', 140],
    ['gb', 60],
  ] as const) {
    for (let k = 0; k < count; k++) {
      const at = (rnd(k, group.length) + k * 1783) % 8000
      add(group, `${A[at % 80]} ${B[Math.floor(at / 80)]}`, regions[k % 4]!, 2 * MB)
    }
  }
  for (const title of ['Grandpa Fishing', 'Lemon Picnic', 'Snail Post'])
    add('Family picks', title, null, MB)
  return {
    ...empty,
    source: folders,
    groups: [
      { id: 'snes', folder: 'snes', system: 'snes', suggestion: null, reason: null },
      { id: 'gb', folder: 'gb', system: 'gb', suggestion: null, reason: null },
      {
        id: 'Family picks',
        folder: 'Family picks',
        system: null,
        suggestion: 'snes',
        reason: 'file type of one console',
      },
    ],
    games,
  }
}

/** Pictures and game lists without any game file. Lists hold the checksums. */
function mediaOnly(): Collection {
  let next = 0
  const games = fromVault(() => next++, ['snes', 'megadrive', 'gba'], true)
  for (const [group, count] of [
    ['snes', 86],
    ['megadrive', 61],
    ['gba', 52],
  ] as const) {
    for (let k = games.filter((game) => game.group === group).length; k < count; k++) {
      const at = (rnd(k, 7) + k * 1783) % 8000
      const title = `${A[at % 80]} ${B[Math.floor(at / 80)]}`
      const id = next++
      games.push({
        id,
        group,
        title,
        region: 'USA',
        base: `${title} (USA)`,
        extension: extensions[group]!,
        bytes: 0,
        has: kinds(id, 1),
      })
    }
  }
  return {
    ...empty,
    source: es,
    groups: ['snes', 'megadrive', 'gba'].map((id) => ({
      id,
      folder: id,
      system: id,
      suggestion: null,
      reason: null,
    })),
    games,
    noGameFiles: true,
  }
}

/** The launchers on a card for a handheld that starts two of them, beside a third. */
export function launchersAt(path: string, chosen: string): T.OtherLibrary[] {
  const launcher = (product: string, name: string, canRead = true) => ({
    product,
    name,
    root: path,
    place: null,
    canRead,
  })
  if (!path.endsWith('/SHARED CARD')) return []
  return [
    launcher('es-de', 'ES-DE'),
    launcher('minui', 'MinUI'),
    launcher('retroarch', 'RetroArch', false),
  ].filter((one) => one.product !== chosen)
}

/** ES-DE with three games, or MinUI with a single one. */
function shared(path: string, product: string): Collection {
  const isMinui = product === 'minui'
  const collection = small(isMinui ? 'Voyage.sfc' : 'OLD CARD', !isMinui)
  const source = { ...(isMinui ? minui : es), others: launchersAt(path, product) }
  return { ...collection, source }
}

export function collectionAt(path: string, withMedia: boolean, product = 'es-de'): Collection {
  const name = path.split('/').at(-1)!
  const found =
    name === 'BIG CARD'
      ? bigCard()
      : name === 'Attic'
        ? attic()
        : name === 'Media collection'
          ? mediaOnly()
          : name === 'cache'
            ? { ...mediaOnly(), source: skyscraper }
            : name === 'SHARED CARD'
              ? shared(path, product)
              : small(name, withMedia || name === 'OLD CARD')
  // One folder can't hold two files of one name.
  const taken = new Set<string>()
  for (const game of found.games) {
    for (let n = 2; taken.has(keyOf(game)); n++)
      game.base = `${game.base.replace(/ \(\d+\)$/, '')} (${n})`
    taken.add(keyOf(game))
  }
  return found
}
