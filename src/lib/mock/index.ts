// The whole engine as an invented vault in memory. Nothing on the computer is read or changed.

import type { Api } from '../api'
import type * as T from '../types'
import { alternativesApi } from './alternatives'
import { attentionApi } from './attention'
import { exportApi } from './export'
import { findApi } from './find'
import { gameListsApi } from './game-lists'
import type { MockGame } from './games'
import { importApi } from './import'
import { libraryApi } from './library'
import { earlierReport, operationsApi } from './operations'
import { savesApi } from './saves'
import { systemFilesApi } from './system-files'
import { fail, total, VAULT_PATH, vaultAt, World } from './world'

export { World } from './world'
export { inventedGames, manyGames } from './games'

/** `world` lets a test arrange a situation and look at the result. */
export function createMock(games?: MockGame[]): { api: Api; world: World } {
  const world = new World(games)
  world.reports = [earlierReport()]
  const attention = attentionApi(world)
  const api: Api = {
    ...computerApi(world),
    ...vaultApi(world),
    ...libraryApi(world),
    ...alternativesApi(world),
    ...gameListsApi(world),
    ...systemFilesApi(world),
    ...importApi(world),
    ...exportApi(world),
    ...operationsApi(world),
    ...attention,
    ...savesApi(world),
    ...databaseApi(world),
    ...findApi(world, attention.answerQuestions),
    async cancelTask(name) {
      for (const task of world.tasks) if (task.name === name) world.tasks.delete(task)
    },
    onTaskProgress: (handler) => world.on('task', handler),
    onOperation: (handler) => world.on('operation', handler),
    onLookup: (handler) => world.on('lookup', handler),
    onLibraryChanged: (handler) => world.on('library', handler),
    onVaultChanged: (handler) => world.on('vault', handler),
    onDrop: (handler) => world.on('drop', handler),
    onClose: async () => () => {},
  }
  return { api, world }
}

function computerApi(world: World) {
  return {
    appInfo: async (): Promise<T.AppInfo> => ({ version: '0.1.0', os: 'macos' }),
    pickFolder: () => world.pick('/Games/Library'),
    pickFile: () => world.pick('/Volumes/OLD CARD/BIOS/scph5502.bin'),
    pickSaveFile: (_title: string, name: string) => world.pick(`/Games/${name}`),
    showFile: async () => {},
    showFolder: async () => {},
    openFile: async () => {},
    showLogs: async () => {},
    checkNewVersion: async (): Promise<T.NewVersion> => ({ latest: '0.1.0', newer: false }),
    showNewVersion: async () => {},
    credits: async (): Promise<T.Credit[]> => [
      { name: 'Retro Vault Sync', licence: 'GPL-3.0-only', url: '', kind: 'app' },
      {
        name: 'Invented game list',
        licence: 'CC0-1.0',
        url: 'https://example.org/list',
        kind: 'data',
      },
      { name: 'Invented library', licence: 'MIT', url: '', kind: 'library' },
    ],
  }
}

const backups: T.Backup[] = [
  {
    id: 'b2',
    madeAt: '2026-12-30T10:12:00Z',
    games: 42,
    later: { changes: 3, games: 0, pictures: 0, systemFiles: 0 },
    beforeRestore: false,
  },
  {
    id: 'b1',
    madeAt: '2026-12-29T18:40:00Z',
    games: 41,
    later: { changes: 17, games: 1, pictures: 4, systemFiles: 0 },
    beforeRestore: false,
  },
]

function vaultApi(world: World) {
  const open = (path: string) => {
    world.vault = { state: 'open', vault: vaultAt(path) }
    return world.vault
  }
  return {
    openLastVault: async () => world.vault,
    openVault: async (path: string) => open(path),
    async createVault(path: string) {
      world.games = []
      return open(path)
    },
    async locateMovedVault(path: string) {
      if (!path.endsWith('Retro Vault')) fail('refused', 'This is a different vault.')
      return open(path)
    },
    recentVaults: async () => [vaultAt(VAULT_PATH), vaultAt('/Volumes/External/Second Vault')],
    restoreBackup: async (path: string) => open(path),
    vaultStorage: async (): Promise<T.VaultStorage> => ({
      games: world.games.length,
      bytes: total(world.games),
      gameBytes: total(world.games) * 0.69,
      mediaBytes: total(world.games) * 0.28,
      freeBytes: 86 * 1024 ** 3,
      backups,
    }),
    async rebuildSearch() {
      await world.work('rebuild', async (step) => {
        for (let done = 0; done <= 2; done++) await step({ done, total: 2 })
      })
    },
    exportJson: async () => {},
  }
}

/** Invented sites, so that the preview never looks like it asks a real one. */
const sources: T.DatabaseSource[] = [
  {
    id: 'redump',
    name: 'Disc Preservation List',
    content: 'Disc games: names, serials and checksums, one list per console',
    address: 'https://discs.example/datfile/{}',
    licence: 'Public domain',
    size: 'About 0.1 MB per console',
    credit: 'discs.example, whose site calls the data public domain.',
    how: 'redump',
    site: 'discs.example',
  },
  {
    id: 'nplayers',
    name: 'Players list',
    content: 'Players of arcade sets',
    address: 'https://players.example/players.zip',
    licence: 'CC BY-SA 3.0',
    size: '0.3 MB',
    credit: 'players.example, CC BY-SA 3.0.',
    how: 'arcade',
    site: 'players.example',
  },
  {
    id: 'no-intro',
    name: 'Cartridge Archive',
    content: 'Cartridge games of every console, as a daily pack',
    address: 'https://cartridges.example/download',
    licence: 'Free to use and pass on',
    size: 'About 10 MB',
    credit: 'cartridges.example. Added by you.',
    how: 'person',
    site: 'cartridges.example',
  },
]

function databaseApi(world: World) {
  let read: T.DatabaseFile | null = null
  /** The source of the database that was read last, when it was downloaded. */
  let readFrom: T.DatabaseSource | null = null
  const release = { version: '2026.12', bytes: 48 * 1024 ** 2 }
  const source = 'https://example.org/games.sqlite.gz'
  const set = async (value: boolean) => {
    world.gameDatabase = value
    world.changed()
  }
  /** Each database that was downloaded, or the project's, says what the last check found. */
  const newer = (id: string, kind: T.Database['kind']) =>
    kind === 'file' ? null : (world.checked[id] ?? null)
  function databases(): T.Database[] {
    const project: T.Database[] = world.gameDatabase
      ? [
          {
            id: 'project',
            name: 'Retro Vault Sync game database',
            kind: 'project',
            source: null,
            consoles: 52,
            games: 61400,
            bytes: release.bytes,
            version: world.projectVersion,
            licence: 'Each source’s own terms',
            credit: 'Built by this project from invented lists of public domain.',
            fields: [],
            readAgain: false,
            newer: null,
            size: world.newerOnSite.includes('project') ? '48 MB' : null,
            unreachable: false,
          },
        ]
      : []
    const all = [...project, ...world.addedDatabases].map((one) => ({
      ...one,
      newer: newer(one.id, one.kind),
      unreachable: false,
    }))
    const place = (id: string) => {
      const at = world.databaseOrder.indexOf(id)
      return at < 0 ? Infinity : at
    }
    return all.sort((a, b) => place(a.id) - place(b.id))
  }
  /** What an update would match differently: the arranged games, else two invented ones. */
  function afterUpdate() {
    world.databaseChanges =
      world.changesOnUpdate ??
      world.games.slice(0, 2).map((game, i) => ({
        questionId: 9000 + game.id,
        game: {
          id: game.id,
          title: game.edits.title ?? game.original.title ?? '',
          system: game.system,
        },
        now: i ? `${game.original.title} (Europe)` : null,
        file: `${game.base}.${game.extension}`,
        after: `${game.original.title} (Europe) (Rev 1)`,
        title: i ? null : `${game.original.title} Deluxe`,
        edited: 'title' in game.edits,
        chosen: false,
      }))
  }
  return {
    gameDatabase: async (): Promise<T.GameDatabase> => ({
      installed: world.gameDatabase ? { ...release, version: world.projectVersion } : null,
      offer: world.gameDatabase ? null : { ...release, source },
    }),
    async downloadGameDatabase() {
      await world.work('database', async (step) => {
        for (let part = 1; part <= 4; part++) {
          await step({ done: (release.bytes / 4) * part, total: release.bytes })
        }
      })
      if (world.gameDatabase) {
        world.projectVersion = '2027.01'
        world.newerOnSite = world.newerOnSite.filter((id) => id !== 'project')
        world.checked.project = false
        afterUpdate()
      }
      await set(true)
    },
    useGameDatabaseFile: () => set(true),
    databases: async () => databases(),
    async checkDatabases() {
      const away = (id: string) => world.offline || world.unreachable.includes(id)
      for (const one of databases()) {
        if (one.kind !== 'file' && !away(one.id)) {
          world.checked[one.id] = world.newerOnSite.includes(one.id)
        }
      }
      return databases().map((one) => ({
        ...one,
        unreachable: one.kind !== 'file' && away(one.id),
      }))
    },
    databasesWaiting: async () => [...world.waitingVaults],
    async stopWaitingFor(id: string) {
      world.waitingVaults = world.waitingVaults.filter((vault) => vault.id !== id)
    },
    async setDatabaseOrder(ids: string[]) {
      const known = databases().map((one) => one.id)
      if ([...ids].sort().join() !== [...known].sort().join()) {
        fail('refused', 'The databases changed meanwhile. Try again.')
      }
      world.databaseOrder = ids
    },
    async removeDatabase(id: string) {
      if (id === 'project') return set(false)
      world.addedDatabases = world.addedDatabases.filter((one) => one.id !== id)
      world.changed()
    },
    databaseChanges: async () => world.databaseChanges,
    async readDatabaseFile(path: string): Promise<T.DatabaseFile> {
      readFrom = null
      const name = path.split(/[\\/]/).pop()!
      if (!/\.(dat|xml|ini|zip)$/i.test(name)) {
        fail('refused', `${name} holds no game list or support file`)
      }
      await world.work('database-file', async (step) => {
        for (let done = 0; done <= 2; done++) await step({ done, total: 2 })
      })
      read = {
        name,
        consoles: [
          { name: 'Sega Mega Drive & Genesis', system: 'megadrive', lists: 12, games: 2140 },
          { name: 'Nintendo Famicom & Entertainment System', system: 'nes', lists: 4, games: 880 },
          { name: 'Invented Gizmo 2000', system: null, lists: 2, games: 31 },
        ],
        support: [{ name: 'catver.ini', sets: 48210 }],
        skipped: [{ name: 'readme.txt', reason: 'not a game list or a support file' }],
      }
      return read
    },
    async addDatabaseFile(systems: Record<string, string | null>, replaces: string | null) {
      if (!read) return fail('refused', 'Choose the database file again.')
      const kept = read.consoles.filter((one) => systems[one.name] ?? one.system)
      world.databaseFiles.push(systems)
      const old = world.addedDatabases.find((one) => one.id === replaces)
      if (replaces && !old) fail('invalid', `${replaces} is no added database file`)
      if (old) {
        Object.assign(old, {
          version: '30 Dec 2026',
          name: readFrom?.name ?? read.name,
          readAgain: false,
        })
        world.newerOnSite = world.newerOnSite.filter((id) => id !== old.id)
        if (old.kind !== 'file') world.checked[old.id] = false
        afterUpdate()
      } else {
        const last = Math.max(0, ...world.addedDatabases.map((one) => Number(one.id)))
        world.addedDatabases.push({
          id: String(last + 1).padStart(4, '0'),
          name: readFrom?.name ?? read.name,
          kind: readFrom ? 'download' : 'file',
          source: readFrom?.id ?? null,
          consoles: new Set(kept.map((one) => systems[one.name] ?? one.system)).size,
          games: kept.reduce((sum, one) => sum + one.games, 0),
          bytes: 1.2 * 1024 ** 2,
          version: '29 Dec 2026',
          licence: readFrom?.licence ?? null,
          credit: readFrom?.credit ?? `Added by you from ${read.name}`,
          fields: ['genre', 'players'],
          readAgain: false,
          newer: null,
          size: readFrom?.size ?? null,
          unreachable: false,
        })
        if (readFrom) world.checked[world.addedDatabases.at(-1)!.id] = false
      }
      read = null
      world.changed()
      return replaces ?? world.addedDatabases.at(-1)!.id
    },
    databaseKnown: async (): Promise<T.DatabaseKnown> => world.databaseKnown,
    forgetDatabaseFile: async () => {
      read = null
    },
    /** Gives the players, developer, publisher and series that a game lacks, from one database. */
    async fillDetails(): Promise<T.FilledDetails> {
      const known: Partial<Record<T.Field, string>> = {
        players: '1-2',
        developer: 'Invented Studio',
        publisher: 'Invented House',
        series: 'Invented Saga',
      }
      let details = 0
      const before = world.games
      world.games = world.games.map((game) => {
        const empty = (Object.keys(known) as T.Field[]).filter(
          (field) => !(field in game.original) && !(field in game.edits),
        )
        if (!empty.length) return game
        details += empty.length
        const filled = Object.fromEntries(empty.map((field) => [field, known[field]]))
        const by = Object.fromEntries(empty.map((field) => [field, 'libretro-database']))
        return { ...game, original: { ...game.original, ...filled }, filledBy: by }
      })
      const games = world.games.filter((game, i) => game !== before[i]).length
      const change = details ? ++world.fills : null
      if (change) {
        const undo = { change: { action: 'details' as const, games }, games: before }
        world.undo = { ...undo, tags: world.tags, id: change }
      }
      world.changed()
      return { games, details, titles: 0, change }
    },
    /** The first games with a year are a year off. */
    async findBetterDetails(): Promise<T.BetterDetails> {
      const dated = world.games.filter(
        ({ original, edits }) => original.release_date && !('release_date' in edits),
      )
      const better = dated.slice(0, world.wrongYears).map((game): T.Question => {
        const field = 'release_date'
        const year = game.original[field]!
        const text = String(Number(year.slice(0, 4)) - 1)
        return {
          id: 5000 + game.id,
          kind: 'better-detail',
          game: { id: game.id, title: game.original.title ?? game.base, system: game.system },
          shows: null,
          about: null,
          current: { text: year, field, fileId: null, source: 'OLD CARD · ES-DE' },
          incoming: { text, field, fileId: null, source: 'MAME arcade list' },
          evidence: 'A game database that knows this detail well says something else.',
          ignored: false,
        }
      })
      world.questions = [
        ...world.questions.filter((item) => item.kind !== 'better-detail'),
        ...better,
      ]
      const open = better.filter((item) => !world.answers.has(`question-${item.id}`))
      world.changed()
      return { games: open.length, details: open.length }
    },
    async undoFill(change: number) {
      const undo = world.undo
      if (!undo || undo.id !== change) fail('refused', 'This change can no longer be undone.')
      world.games = undo.games
      world.undo = null
      world.changed()
    },
    databaseSources: async (): Promise<T.DatabaseSource[]> => sources,
    async downloadDatabase(id: string): Promise<T.DatabaseFile> {
      const source = sources.find((one) => one.id === id && one.how !== 'person')
      if (!source) return fail('refused', 'The app may not download this database.')
      world.downloads.push(id)
      readFrom = source
      await world.work('database-file', async (step) => {
        for (let done = 0; done <= 2; done++) await step({ done, total: 2 })
      })
      read = {
        name: source.name,
        consoles: [{ name: 'Sony - PlayStation', system: 'psx', lists: 1, games: 1320 }],
        support: [],
        skipped: [],
      }
      return read
    },
    openDatabasePage: async (id: string) => void world.opened.push(id),
  }
}
