import type { Api } from '../api'
import type * as T from '../types'
import { extensions, MB, type MockGame } from './games'
import { startOperation } from './operations'
import { fail, mediaBytes, total, VAULT_PATH, vaultAt, wait, type World } from './world'

type ImportApi = Pick<
  Api,
  'scanSource' | 'cancelTask' | 'planImport' | 'startImport' | 'chooseArcadeList'
>

/** Sources of the preview. The path's last part chooses one. */
const samples = ['Sunward', 'Golden Vista', 'Quiet Planet']
const sizes: Record<string, number> = { psx: 330, gba: 8, snes: 2, megadrive: 1, gb: 0.5 }
const recognised: Record<string, Omit<T.ImportSource, 'path'>> = {
  'OLD CARD': {
    product: 'es-de',
    productName: 'ES-DE',
    version: '3.4.0',
    evidence: ['ES-DE/gamelists', 'ES-DE/downloaded_media'],
    support: 'full',
    staysBehind: [],
  },
  LaunchBox: {
    product: 'launchbox',
    productName: 'LaunchBox',
    version: null,
    evidence: ['Data/Platforms.xml'],
    support: 'games_only',
    staysBehind: ['Titles and other edits', 'Favourites', 'Artwork'],
  },
}
const folders: Omit<T.ImportSource, 'path'> = {
  product: 'folders',
  productName: 'Folders',
  version: null,
  evidence: [],
  support: 'full',
  staysBehind: [],
}

export function importApi(world: World): ImportApi {
  let request: T.ScanRequest = { path: '', mediaPath: null }
  let cancelled = false

  const incoming = (choices: T.ImportChoices): MockGame[] => {
    const [group] = choices.groups
    if (!group?.included || !group.system) return []
    const names = /\.\w+$/.test(request.path) ? samples.slice(0, 1) : samples
    const withMedia = request.path.endsWith('OLD CARD') || request.mediaPath !== null
    const media: T.MediaType[] = ['cover', 'screenshot']
    if (choices.includeVideos) media.push('video')
    return names.map((title, i) => ({
      id: 501 + i,
      system: group.system!,
      base: `${title} (USA)`,
      extension: extensions[group.system!] ?? 'zip',
      bytes: (sizes[group.system!] ?? 4) * MB,
      region: 'USA',
      status: 'verified',
      missingDisc: null,
      media: withMedia ? media : [],
      original: { title, region: 'USA', genre: 'Adventure', release_date: '1994', players: '1' },
      edits: {},
      tags: [],
      favorite: false,
      importId: 0,
    }))
  }

  function plan(choices: T.ImportChoices): T.ImportPlan {
    const name = request.path.split('/').at(-1)!
    const source = { path: request.path, ...(recognised[name] ?? folders) }
    const [group] = choices.groups as [T.ImportGroupChoice]
    const count = /\.\w+$/.test(name) ? 1 : 3
    const games = incoming(choices)
    const known = games.filter((game) => world.games.some((other) => other.base === game.base))
    const added = games.filter((game) => !known.includes(game))
    const media = (['cover', 'screenshot', 'video'] as const)
      .map((kind) => {
        const files = added.filter((game) => game.media.includes(kind)).length
        return { kind, files, bytes: files * mediaBytes(kind) }
      })
      .filter((item) => item.files)
    const neededBytes = total(added) + media.reduce((sum, item) => sum + item.bytes, 0)
    const vaultPath =
      choices.newVaultPath ?? (world.vault.state === 'open' ? world.vault.vault.path : '')
    const freeBytes = vaultPath.includes('USB') ? 4 * MB : 86 * 1024 * MB
    const old = name === 'OLD CARD'

    const blockers: T.ImportBlocker[] = []
    if (group.included && !group.system) blockers.push('question')
    else if (!added.length) blockers.push('nothing_new')
    if (!vaultPath) blockers.push('no_vault')
    if (neededBytes > freeBytes) blockers.push('space')
    if (world.lastOperation?.state === 'running') blockers.push('busy')

    return {
      scanId: `scan-${request.path}`,
      source,
      choices,
      groups: [
        {
          id: group.id,
          folder: group.id,
          system: group.system,
          suggestion: group.system ? null : 'snes',
          included: group.included,
          games: count,
          existingGames: known.length,
          bytes: total(games),
          examples: samples.slice(0, count).map((title) => `${title} (USA).${extensions.snes}`),
        },
      ],
      newGames: added.length,
      existingGames: known.length,
      leftOutGames: group.included ? 0 : count,
      restoredFiles: 0,
      media,
      systemFiles: [],
      settings: old ? ['snes9x.opt'] : [],
      excluded: old ? [{ reason: 'login', files: 1, examples: ['es_settings.xml'] }] : [],
      saves: old ? { files: 2, place: 'OLD CARD' } : null,
      vaultPath,
      neededBytes,
      freeBytes,
      gameDatabase: world.gameDatabase,
      arcadeList: group.id === 'arcade' ? world.arcadeList : null,
      blockers,
    }
  }

  return {
    async scanSource(next) {
      const name = next.path.split('/').at(-1)!
      if (next.path === VAULT_PATH) fail('source_in_vault', 'This is the open vault.')
      if (name.startsWith('Private')) fail('source_unreadable', `${next.path} can't be read.`)
      if (name === 'Moved' && !next.folders) {
        const folder = { holds: 'artwork', configured: '/card/media', suggestion: null } as const
        throw { kind: 'source_folder_missing', message: 'Not here.', folder } satisfies T.ApiError
      }
      cancelled = false
      for (let games = 0; games <= 3; games++) {
        const progress = { done: games, total: 0, current: `snes/${samples[games] ?? ''}` }
        world.emit('task', { task: 'scan', systems: Math.min(games, 1), games, ...progress })
        await wait(world.tick)
        if (cancelled) fail('cancelled', 'stopped')
      }
      if (name.startsWith('Empty')) fail('source_empty', `${next.path} has no games.`)
      request = next
      const system = name === 'Cabinet' ? 'arcade' : 'snes'
      const unknown = !recognised[name] && system !== 'arcade' && !/\.\w+$/.test(name)
      return plan({
        groups: [
          {
            id: unknown ? 'Family picks' : system,
            system: unknown ? null : system,
            included: true,
          },
        ],
        includeVideos: true,
        newVaultPath: null,
      })
    },
    async cancelTask() {
      cancelled = true
    },
    planImport: async (_scanId, choices) => plan(choices),
    async startImport(_scanId, choices) {
      const ready = plan(choices)
      if (ready.blockers.length) fail('refused', 'This import is not ready yet.')
      if (choices.newVaultPath) {
        world.games = []
        world.vault = { state: 'open', vault: vaultAt(choices.newVaultPath) }
        world.emit('vault', world.vault)
      }
      const known = new Set(world.games.map((game) => game.base))
      const added = incoming(choices).filter((game) => !known.has(game.base))
      const operation = startOperation(
        world,
        {
          kind: 'import',
          place: ready.source.path.split('/').at(-1)!,
          productName: ready.source.productName,
          games: ready.newGames,
          totalBytes: ready.neededBytes,
        },
        {
          root: ready.vaultPath,
          gamesAdded: ready.newGames,
          filesWritten: added.reduce((sum, game) => sum + 1 + game.media.length, 0),
          filesIdentical: ready.existingGames,
          filesUpdated: 0,
          skipped: [],
          renamed: [],
          losses: [],
          saves: ready.saves,
          steps: [],
          help: [],
          request: null,
        },
        () => {
          const importId = operation.id
          world.games = [...world.games, ...added.map((game) => ({ ...game, importId }))]
        },
      )
      return operation
    },
    async chooseArcadeList(path) {
      if (path && !path.endsWith('.dat')) fail('invalid', `${path} is not a list of arcade sets.`)
      world.arcadeList = { path, readable: path !== null }
      if (world.vault.state === 'open') world.changed()
    },
  }
}
