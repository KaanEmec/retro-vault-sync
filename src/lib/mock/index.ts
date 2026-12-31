// The whole engine as an invented vault in memory. Nothing on the computer is read or changed.

import type { Api } from '../api'
import type * as T from '../types'
import { attentionApi } from './attention'
import { exportApi } from './export'
import { findApi } from './find'
import { gameListsApi } from './game-lists'
import type { MockGame } from './games'
import { importApi } from './import'
import { libraryApi } from './library'
import { earlierReport, operationsApi } from './operations'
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
    ...gameListsApi(world),
    ...systemFilesApi(world),
    ...importApi(world),
    ...exportApi(world),
    ...operationsApi(world),
    ...attention,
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
  const release = { version: '2026.12', bytes: 48 * 1024 ** 2 }
  const source = 'https://example.org/games.sqlite.gz'
  const set = async (value: boolean) => {
    world.gameDatabase = value
    world.changed()
  }
  return {
    gameDatabase: async (): Promise<T.GameDatabase> => ({
      installed: world.gameDatabase ? release : null,
      offer: world.gameDatabase ? null : { ...release, source },
    }),
    async downloadGameDatabase() {
      await world.work('database', async (step) => {
        for (let part = 1; part <= 4; part++) {
          await step({ done: (release.bytes / 4) * part, total: release.bytes })
        }
      })
      await set(true)
    },
    useGameDatabaseFile: () => set(true),
    removeGameDatabase: () => set(false),
    async readDatabaseFile(path: string): Promise<T.DatabaseFile> {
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
    async addDatabaseFile(systems: Record<string, string | null>) {
      if (!read) fail('refused', 'Choose the database file again.')
      read = null
      world.databaseFiles.push(systems)
      world.changed()
    },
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
      return { games, details, change }
    },
    async undoFill(change: number) {
      const undo = world.undo
      if (!undo || undo.id !== change) fail('refused', 'This change can no longer be undone.')
      world.games = undo.games
      world.undo = null
      world.changed()
    },
    databaseSources: async (): Promise<T.DatabaseSource[]> => sources,
    checkDatabase: async (id: string) => (id === 'nplayers' ? true : null),
    async downloadDatabase(id: string): Promise<T.DatabaseFile> {
      const source = sources.find((one) => one.id === id && one.how !== 'person')
      if (!source) return fail('refused', 'The app may not download this database.')
      world.downloads.push(id)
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
