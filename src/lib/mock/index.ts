// The whole engine as an invented vault in memory. Nothing on the computer is read or changed.

import type { Api } from '../api'
import type * as T from '../types'
import { attentionApi } from './attention'
import { exportApi } from './export'
import type { MockGame } from './games'
import { importApi } from './import'
import { libraryApi } from './library'
import { earlierReport, operationsApi } from './operations'
import { systemFilesApi } from './system-files'
import { fail, total, VAULT_PATH, vaultAt, wait, World } from './world'

export { World } from './world'
export { inventedGames, manyGames } from './games'

/** `world` lets a test arrange a situation and look at the result. */
export function createMock(games?: MockGame[]): { api: Api; world: World } {
  const world = new World(games)
  world.reports = [earlierReport()]
  const imports = importApi(world)
  const api: Api = {
    ...computerApi(world),
    ...vaultApi(world),
    ...libraryApi(world),
    ...systemFilesApi(world),
    ...imports,
    ...exportApi(world),
    ...operationsApi(world),
    ...attentionApi(world),
    ...databaseApi(world, imports.cancelTask),
    onTaskProgress: (handler) => world.on('task', handler),
    onOperation: (handler) => world.on('operation', handler),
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
  { id: 'b2', madeAt: '2026-12-30T10:12:00Z', games: 42, laterChanges: 3 },
  { id: 'b1', madeAt: '2026-12-29T18:40:00Z', games: 41, laterChanges: 17 },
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
      for (let done = 0; done <= 2; done++) {
        const found = { current: '', systems: 0, games: 0 }
        world.emit('task', { task: 'rebuild', done, total: 2, ...found })
        await wait(world.tick)
      }
    },
    exportJson: async () => {},
  }
}

/** `cancelScan` is the other work that `cancelTask` ends. */
function databaseApi(world: World, cancelScan: () => Promise<void>) {
  const release = { version: '2026.12', bytes: 48 * 1024 ** 2 }
  const source = 'https://example.org/games.sqlite.gz'
  let stopped = false
  const set = async (value: boolean) => {
    world.gameDatabase = value
    world.changed()
  }
  return {
    gameDatabase: async (): Promise<T.GameDatabase> => ({
      installed: world.gameDatabase ? release : null,
      offer: world.gameDatabase ? null : { ...release, source },
    }),
    async cancelTask() {
      stopped = true
      await cancelScan()
    },
    async downloadGameDatabase() {
      stopped = false
      for (let part = 1; part <= 4; part++) {
        const progress = { done: (release.bytes / 4) * part, total: release.bytes }
        world.emit('task', { task: 'database', current: '', systems: 0, games: 0, ...progress })
        await wait(world.tick)
        if (stopped) fail('cancelled', 'stopped')
      }
      await set(true)
    },
    useGameDatabaseFile: () => set(true),
    removeGameDatabase: () => set(false),
  }
}
