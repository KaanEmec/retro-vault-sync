import type { Api } from '../api'
import type * as T from '../types'
import { art } from './art'
import { gameListsOf } from './game-lists'
import { mediaKinds, otherSystems, shown, systems, titleOf, type MockGame } from './games'
import { savesOf } from './saves'
import { systemFileRows } from './system-files'
import { fail, mediaBytes, systemName, total, type World } from './world'

const sourceMedia: T.MediaType[] = ['cover', 'physical_media', 'screenshot', 'video', 'manual']
const coreFields: T.Field[] = ['genre', 'release_date', 'players', 'developer', 'publisher']

type LibraryApi = Pick<
  Api,
  | 'librarySummary'
  | 'allSystems'
  | 'listGames'
  | 'gameIds'
  | 'gameDetails'
  | 'saveDetails'
  | 'pictureUrl'
  | 'setMainMedia'
  | 'addMedia'
  | 'setFavorite'
  | 'tagsOf'
  | 'changeTags'
  | 'renameTag'
  | 'deleteTag'
  | 'changeSystem'
  | 'undoChange'
  | 'undoChangesBack'
  | 'removalPreview'
  | 'removeGames'
>

export function libraryApi(world: World): LibraryApi {
  const tagList = (games: MockGame[]): T.Tag[] =>
    world.tags.map(({ id, name }) => ({
      id,
      name,
      games: games.filter((game) => game.tags.includes(name)).length,
    }))

  /** Changes several games at once and remembers how they were. */
  function change(ids: number[], action: T.Change['action'], edit: (game: MockGame) => MockGame) {
    const chosen = new Set(ids)
    world.undo = { change: { action, games: ids.length }, games: world.games, tags: world.tags }
    world.games = world.games.map((game) => (chosen.has(game.id) ? edit(game) : game))
    world.changed()
  }

  function update(game: MockGame, change: Partial<MockGame>): T.GameDetails {
    world.games = world.games.map((other) => (other === game ? { ...game, ...change } : other))
    world.changed()
    return details(game.id)
  }

  /** The files of the source and then the added ones, each kind with one main file. */
  function mediaFiles(game: MockGame): T.MediaFile[] {
    const files: T.MediaFile[] = game.media.map((kind) => ({
      id: mediaId(game.id, kind),
      fileId: mediaId(game.id, kind),
      kind,
      name: `${game.base}.${{ video: 'mp4', manual: 'pdf' }[kind as string] ?? 'png'}`,
      bytes: mediaBytes(kind),
      main: false,
      status: 'verified',
      region: game.region,
      language: null,
      disc: null,
      source: 'OLD CARD · ES-DE',
    }))
    const all = [...files, ...(game.added ?? [])]
    return all.map((file) => {
      const first = all.find((other) => other.kind === file.kind)!
      return { ...file, main: file.id === (game.main?.[file.kind] ?? first.id) }
    })
  }

  const newMedia = (game: MockGame, file: Omit<T.MediaFile, 'id' | 'main'>): T.MediaFile => ({
    ...file,
    id: ADDED + game.id * 10 + (game.added?.length ?? 0),
    main: false,
  })

  function details(id: number): T.GameDetails {
    const game = world.game(id)
    const fields = [
      ...new Set([
        ...coreFields,
        'title',
        'region',
        ...(game.original.revision ? ['revision'] : []),
        ...Object.keys(game.filledBy ?? {}),
        ...Object.keys(game.edits),
      ]),
    ]
    return {
      ...row(world, game),
      tags: tagList([game]).filter((tag) => tag.games),
      issue: issue(game),
      recognised: world.gameDatabase ? recognised(game) : null,
      fields: (fields as T.Field[]).map((field) => ({
        field,
        value: shown(game, field),
        original: game.original[field] ?? null,
        edited: field in game.edits,
        source: field in game.original && !game.filledBy?.[field] ? 'OLD CARD · ES-DE' : null,
        ...(field === 'genre' &&
          field in game.original &&
          !game.filledBy?.[field] && {
            provided: { by: 'screenscraper', at: '2026-01-15T12:00:00Z' },
          }),
        ...(field in game.edits && game.takenFrom?.[field] && { takenFrom: game.takenFrom[field] }),
        ...(game.filledBy?.[field] && { provided: { by: game.filledBy[field] } }),
      })),
      otherFields: [
        { name: 'sourcenote', value: 'From the attic box', source: 'OLD CARD · ES-DE' },
      ],
      media: mediaFiles(game),
      files: files(game),
      systemFiles: systemFileRows(world).filter((file) => file.systems.includes(game.system)),
      saves: savesOf(world, game.id),
    }
  }

  return {
    async librarySummary() {
      const games = world.games
      return {
        games: games.length,
        bytes: total(games),
        verified: games.filter((game) => game.status === 'verified').length,
        favorites: games.filter((game) => game.favorite).length,
        problems: problemCount(world),
        systems: [...systems, ...otherSystems]
          .map((system) => {
            const own = games.filter((game) => game.system === system.id)
            return { ...system, games: own.length, bytes: total(own) }
          })
          .filter((system) => system.games),
        tags: tagList(games),
        gameLists: gameListsOf(world),
        regions: [...new Set(games.map((game) => game.region))].sort(),
        gameDatabase: world.gameDatabase,
        lastChange: world.undo?.change ?? null,
      }
    },
    allSystems: async () =>
      [...systems, ...otherSystems].sort((a, b) => a.name.localeCompare(b.name)),
    async listGames(query, offset, limit) {
      const games = matching(world, query)
      return {
        total: games.length,
        bytes: total(games),
        rows: games.slice(offset, offset + limit).map((game) => row(world, game)),
      }
    },
    gameIds: async (query) => matching(world, query).map((game) => game.id),
    gameDetails: async (id) => details(id),
    async saveDetails(id, { set, revert }) {
      const game = world.game(id)
      if (set.title === null || set.title?.trim() === '') fail('refused', 'A game needs a title')
      const edits = { ...game.edits, ...set }
      for (const field of revert) delete edits[field]
      return update(game, { edits })
    },
    pictureUrl(file) {
      const added = file >= ADDED
      const id = Math.floor((file % ADDED) / 10)
      // An added picture gets other colours, so that it can be told apart.
      const cover = added || sourceMedia[file % 10] === 'cover'
      return art(added ? id + 1 + (file % 10) : id, titleOf(world.game(id)), cover)
    },
    async setMainMedia(mediaId, kind) {
      const game = world.game(Math.floor((mediaId % ADDED) / 10))
      const files = mediaFiles(game)
      const file = files.find((file) => file.id === mediaId) ?? fail('invalid', 'No such picture')
      const same = files.find((other) => other.fileId === file.fileId && other.kind === kind)
      const used = same ?? newMedia(game, { ...file, kind })
      const added = same ? game.added : [...(game.added ?? []), used]
      return update(game, { added, main: { ...game.main, [kind]: used.id } })
    },
    async addMedia(id, kind, path) {
      const name = path.split('/').at(-1)!
      const wanted = { video: /\.(mp4|mkv|webm)$/i, manual: /\.pdf$/i }[kind as string]
      if (!(wanted ?? /\.(png|jpe?g|webp)$/i).test(path)) {
        fail('refused', `${name} has other content than its place needs`)
      }
      const game = world.game(id)
      const file = newMedia(game, {
        fileId: ADDED + id * 10 + (game.added?.length ?? 0),
        kind,
        name,
        bytes: mediaBytes(kind),
        status: 'verified',
        region: null,
        language: null,
        disc: null,
        source: null,
      })
      return update(game, { added: [...(game.added ?? []), file] })
    },

    setFavorite: async (ids, favorite) =>
      change(ids, 'favorite', (game) => ({ ...game, favorite })),
    tagsOf: async (ids) => tagList(world.some(ids)),
    async changeTags(ids, add, remove) {
      change(ids, 'tags', (game) => ({
        ...game,
        tags: [...new Set([...game.tags, ...add])].filter((tag) => !remove.includes(tag)),
      }))
      for (const name of add) {
        if (world.tags.some((tag) => tag.name === name)) continue
        world.tags = [...world.tags, { id: Math.max(0, ...world.tags.map((t) => t.id)) + 1, name }]
      }
      world.changed()
    },
    async renameTag(id, name) {
      const old = tagName(world, id)
      // Two tags with one name become one.
      const twin = world.tags.some((tag) => tag.id !== id && tag.name === name)
      const swap = (tag: string) => (tag === old ? name : tag)
      world.tags = twin
        ? world.tags.filter((tag) => tag.id !== id)
        : world.tags.map((tag) => (tag.id === id ? { id, name } : tag))
      world.games = world.games.map((game) => ({
        ...game,
        tags: [...new Set(game.tags.map(swap))],
      }))
      world.changed()
    },
    async deleteTag(id) {
      const old = tagName(world, id)
      const games = world.games.filter((game) => game.tags.includes(old!)).length
      world.undo = { change: { action: 'tags', games }, games: world.games, tags: world.tags }
      world.tags = world.tags.filter((tag) => tag.id !== id)
      world.games = world.games.map((game) => ({
        ...game,
        tags: game.tags.filter((tag) => tag !== old),
      }))
      world.changed()
    },
    changeSystem: async (ids, system) => change(ids, 'system', (game) => ({ ...game, system })),
    async undoChangesBack(change) {
      if (world.undo || world.backChange !== change) {
        fail('refused', 'This change can no longer be undone.')
      }
      world.backChange = null
      world.changed()
    },
    async undoChange() {
      if (!world.undo) return
      world.games = world.undo.games
      world.tags = world.undo.tags
      world.undo.back?.()
      world.undo = null
      world.changed()
    },
    async removalPreview(ids) {
      const games = world.some(ids)
      return {
        games: games.length,
        files: games.reduce((sum, game) => sum + files(game).length + mediaFiles(game).length, 0),
        bytes: total(games),
        sharedFiles: games.some((game) => game.system === 'psx') ? 2 : 0,
      }
    },
    async removeGames(ids) {
      const gone = new Set(ids)
      world.games = world.games.filter((game) => !gone.has(game.id))
      world.gameLists = world.gameLists.map((list) => ({
        ...list,
        games: list.games.filter((id) => !gone.has(id)),
      }))
      world.undo = null
      world.changed()
    },
  }
}

const tagName = (world: World, id: number) => world.tags.find((tag) => tag.id === id)?.name

/** Media ids are ten times the game's id plus a position. Those of added files start here. */
const ADDED = 1e9
export const mediaId = (gameId: number, kind: T.MediaType) =>
  gameId * 10 + sourceMedia.indexOf(kind)

/** Games by console, title and version, so that 100,000 games are compared only once. */
let told: { games: MockGame[]; same: Map<string, number> } | null = null
const nameOf = (game: MockGame) =>
  `${game.system}/${titleOf(game)}/${shown(game, 'revision') ?? ''}`.toLowerCase()

export function row(world: World, game: MockGame): T.GameRow {
  if (told?.games !== world.games) {
    const same = new Map<string, number>()
    for (const game of world.games) same.set(nameOf(game), (same.get(nameOf(game)) ?? 0) + 1)
    told = { games: world.games, same }
  }
  return {
    id: game.id,
    title: titleOf(game),
    version: shown(game, 'revision'),
    fileName: told.same.get(nameOf(game))! > 1 ? `${game.base}.${game.extension}` : null,
    system: game.system,
    favorite: game.favorite,
    edited: Object.keys(game.edits).length > 0,
    genre: shown(game, 'genre'),
    tags: game.tags,
    region: game.region,
    bytes: game.bytes,
    status: game.status,
    missingDisc: game.missingDisc,
    media: mediaKinds(game),
    arcadeSet: game.arcadeSet ?? null,
  }
}

function files(game: MockGame): T.GameFile[] {
  const file = (name: string, bytes: number, status: T.FileStatus, disc: number | null = null) => ({
    id: status === 'missing' ? null : game.id * 10 + 9 - (disc ?? 0),
    name,
    path: `games/${game.system}/${name}`,
    role: disc ? 'disc' : 'entry',
    disc,
    bytes,
    status,
    checkedAt: status === 'missing' ? null : '2026-12-29T10:12:00Z',
    source: `OLD CARD · ${systemName(game.system)}`,
  })
  if (!game.missingDisc) {
    return [file(`${game.base}.${game.extension}`, game.bytes, game.status)]
  }
  return [
    file(`${game.base} (Disc 1).${game.extension}`, game.bytes, 'verified', 1),
    file(`${game.base} (Disc 2).${game.extension}`, 0, 'missing', 2),
  ]
}

function recognised(game: MockGame): T.Recognised | null {
  if (game.status === 'unknown' || game.arcadeSet === 'none') return null
  if (game.arcadeSet) {
    const verified = game.arcadeSet === 'content'
    return {
      database: 'arcade',
      list: 'Invented Arcade',
      version: 'Invented Arcade 1',
      by: verified ? 'crc32' : 'name',
      verified,
      differs: [],
      lacks: verified
        ? null
        : { missing: ['one.bin', 'two.bin'], other: ['sound.bin'], parent: 'orbitk' },
    }
  }
  const onDiscs = game.system === 'psx'
  const title = game.base.replace(/ \(.*/, '')
  return {
    database: onDiscs ? 'redump' : 'no-intro',
    list: systemName(game.system),
    version: '2026-12-01',
    by: onDiscs ? 'serial' : 'sha1',
    verified: !onDiscs && game.status === 'verified',
    differs: titleOf(game) === title ? [] : [{ field: 'title', value: title }],
    lacks: null,
  }
}

function issue(game: MockGame): T.GameIssue | null {
  if (game.status === 'missing') {
    const name = files(game).find((file) => file.status === 'missing')!.name
    return { fix: 'locate', target: { kind: 'game_file', gameId: game.id, name } }
  }
  if (game.status === 'changed') return { fix: 'compare', problemId: `game-${game.id}` }
  if (game.status === 'unknown') return { fix: 'review', questionId: game.id }
  return null
}

export function problemCount(world: World): number {
  const games = world.games.filter(
    (game) => ['missing', 'changed'].includes(game.status) && !world.answers.has(`game-${game.id}`),
  )
  const files = systemFileRows(world).filter(
    (file) => file.condition === 'missing' && !world.answers.has(file.id),
  )
  return games.length + files.length
}

/** The last answer, so that scrolling through 100,000 games doesn't sort them every time. */
let last: { games: MockGame[]; query: string; found: MockGame[] } | null = null

export function matching(world: World, query: T.GameQuery): MockGame[] {
  const text = JSON.stringify(query)
  if (last?.games !== world.games || last.query !== text) {
    last = { games: world.games, query: text, found: search(world, query) }
  }
  return last.found
}

const { compare } = new Intl.Collator('en')

function search(world: World, query: T.GameQuery): MockGame[] {
  const words = query.text.toLowerCase().trim().split(/\s+/).filter(Boolean)
  const tag = query.tag === null ? null : tagName(world, query.tag)
  const found = world.games.filter(
    (game) =>
      (query.system === null || game.system === query.system) &&
      (tag === null || (tag !== undefined && game.tags.includes(tag))) &&
      (!query.favorites || game.favorite) &&
      (query.region === null || game.region === query.region) &&
      (query.status === null || game.status === query.status) &&
      (query.missingMedia === null || !mediaKinds(game).includes(query.missingMedia)) &&
      (!query.edited || Object.keys(game.edits).length > 0) &&
      (query.importId === null || game.importId === query.importId) &&
      words.every((word) => searchText(game).includes(word)),
  )
  const direction = query.descending ? -1 : 1
  const key = (game: MockGame) => {
    if (query.sort === 'title') return titleOf(game)
    if (query.sort === 'system') return systemName(game.system)
    return game[query.sort]
  }
  return found.sort((a, b) => {
    const [x, y] = [key(a), key(b)]
    const order = x < y ? -1 : x > y ? 1 : 0
    return order * direction || compare(titleOf(a), titleOf(b)) || a.id - b.id
  })
}

const searchText = (game: MockGame) =>
  [
    titleOf(game),
    shown(game, 'revision'),
    game.base,
    shown(game, 'genre'),
    game.system,
    systemName(game.system),
    ...game.tags,
  ]
    .join(' ')
    .toLowerCase()
