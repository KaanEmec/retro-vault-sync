import type { Api } from '../api'
import type * as T from '../types'
import { fail, type World } from './world'

type SavesApi = Pick<Api, 'undoSaveBackup' | 'removeSaveCopy' | 'setSaveStates'>

/** Copies of saves by game, the latest backup and the choice about states, of one mock vault. */
interface Saves {
  copies: Map<number, T.SaveCopy[]>
  lastBackup: number
  states: Map<number, boolean>
}

const vaults = new WeakMap<World, Saves>()

function of(world: World): Saves {
  let saves = vaults.get(world)
  if (!saves) {
    saves = { copies: new Map(), lastBackup: 0, states: new Map() }
    vaults.set(world, saves)
  }
  return saves
}

export const savesOf = (world: World, game: number): T.SaveCopy[] =>
  of(world).copies.get(game) ?? []

/** Brings the first game's battery save from a remembered destination, as an update does. */
export function backUp(
  world: World,
  destination: number,
  name: string,
  game?: { id: number; title: string; system: string },
): T.SavesBackup {
  const saves = of(world)
  const backupId = game && !savesOf(world, game.id).length ? ++saves.lastBackup : null
  if (game && backupId) {
    const copy: T.SaveCopy = {
      id: backupId,
      release: game.id,
      system: game.system,
      kind: 'save',
      name: `${game.title}.srm`,
      foundAt: `.config/retroarch/saves/${game.title}.srm`,
      cameFrom: name,
      broughtAt: '2026-12-31T10:00:00Z',
      backup: backupId,
      size: 8192,
      path: `saves/${game.system}/${game.id}/1a2b3c4d5e6f7a8b/${game.title}.srm`,
      newest: true,
      asked: false,
    }
    saves.copies.set(game.id, [copy])
  }
  const shown = (copy: T.SaveCopy): T.BackedUp => ({
    id: copy.id,
    gameId: copy.release,
    title: game?.title ?? null,
    name: copy.name,
    kind: copy.kind,
  })
  return {
    destinationId: destination,
    backupId,
    copies: backupId && game ? savesOf(world, game.id).map(shown) : [],
    asked: [],
    found: game ? 1 : 0,
    inVault: game ? 1 : 0,
    states: saves.states.get(destination) ?? true,
    statesLeft: 0,
    unreadable: [],
    missingBytes: 0,
    renamed: [],
    leftOut: [],
    noPlace: false,
    links: [],
    keys: [],
  }
}

export function savesApi(world: World): SavesApi {
  const { copies, states } = of(world)
  return {
    async undoSaveBackup(backupId) {
      if (backupId !== of(world).lastBackup)
        fail('refused', 'a later backup of saves came after this one')
      for (const [game, kept] of copies) {
        copies.set(
          game,
          kept.filter((copy) => copy.backup !== backupId),
        )
      }
    },
    async removeSaveCopy(copyId) {
      for (const [game, kept] of copies) {
        copies.set(
          game,
          kept.filter((copy) => copy.id !== copyId),
        )
      }
    },
    async setSaveStates(destinationId, on) {
      states.set(destinationId, on)
    },
  }
}
