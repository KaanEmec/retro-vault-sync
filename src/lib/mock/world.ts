// The state behind the invented vault, shared by all parts of the mock.

import type * as T from '../types'
import { collectionSystems } from './collections'
import type { MockLookup } from './find'
import { inventedGames, MB, otherSystems, systems, titleOf, type MockGame } from './games'

type Events = {
  task: T.TaskProgress
  operation: T.Operation
  library: void
  vault: T.VaultState
  drop: string[]
  lookup: T.LookupStatus
}
type Task = { name: T.TaskName }
export type MockList = { id: number; name: string; rule: T.ListRule | null; games: number[] }
type Step = (progress: { done: number; total: number } & Partial<T.TaskProgress>) => Promise<void>
type Handlers = { [E in keyof Events]: Set<(payload: Events[E]) => void> }

export const VAULT_PATH = '/Volumes/Archive/Retro Vault'

/** What is plugged in at the start. */
const drives: T.Drive[] = [
  {
    path: '/Volumes/RETRO',
    name: 'RETRO',
    kind: 'card',
    fileSystem: 'exFAT',
    online: true,
    freeBytes: 6800 * MB,
  },
  {
    path: '/Volumes/POCKET',
    name: 'POCKET',
    kind: 'card',
    fileSystem: 'FAT32',
    online: true,
    freeBytes: 512 * MB,
  },
  {
    path: '/Volumes/Studio/Retro',
    name: 'Studio NAS',
    kind: 'network',
    fileSystem: null,
    online: false,
    freeBytes: null,
  },
]

export class World {
  drives = [...drives]
  /** Skyscraper's cache, which the wizard offers. */
  skyscraperCache: string | null = '/Users/you/.skyscraper/cache'
  games: MockGame[]
  vault: T.VaultState
  /** Paths the system dialogs answer with, in order. An empty list answers with a default. */
  picks: (string | null)[] = []
  tags = ['Starter', 'Travel', 'Co-op', 'Must play'].map((name, i) => ({ id: i + 1, name }))
  /** Game lists by game id. A list by rule finds its games itself. */
  gameLists: MockList[] = [
    { id: 1, name: 'Weekend', rule: null, games: [22, 23, 12] },
    { id: 2, name: 'Racing', rule: null, games: [3, 25] },
  ]
  /** Collections of imported sources that wait for an answer. */
  listOffers: (Omit<T.ListOffer, 'games'> & { games: number[] })[] = [
    {
      sourceId: 1,
      source: 'OLD CARD · ES-DE',
      name: 'Couch',
      games: [1, 4],
      unresolved: ['%ROMPATH%/snes/Gone Away.sfc'],
    },
  ]
  /** What `undoChange` puts back. */
  undo: {
    change: T.Change
    games: MockGame[]
    tags: World['tags']
    id?: number
    /** What a choice for ticked games also puts back. */
    back?: () => void
  } | null = null
  /** Runs of Fill in details so far, each one's change id. */
  fills = 0
  /** The change id of what came back before the review of an update, while it can be undone:
   *  until the next change, which sets `undo`. */
  backChange: number | null = null
  /** System files the person added. */
  located = new Set<string>()
  /** The work that runs, and a download beside it. `cancelTask` takes it out. */
  tasks = new Set<Task>()
  answers = new Map<string, T.Answer>()
  /** Incoming changes a test or the preview asks about, beside the unknown games. */
  questions: T.Question[] = []
  /** How many years `findBetterDetails` finds to be wrong. */
  wrongYears = 3
  /** Questions that `settleQuestions` answers. */
  certain = new Set<number>()
  undoAnswers: {
    answers: Map<string, T.Answer>
    games: MockGame[]
    databaseChanges?: T.DatabaseChange[]
  } | null = null
  lastCheck: T.CheckResult | null = null
  gameDatabase = false
  /** What each database knows of the vault. */
  databaseKnown: T.DatabaseKnown = { games: 284, byName: 83, details: 57, unfilled: 30 }
  projectVersion = '2026.12'
  /** The databases that were added to the vault, by file or download. */
  addedDatabases: T.Database[] = []
  /** The ids in the order of Settings. Others follow. */
  databaseOrder: string[] = []
  /** What the last check found, by database. */
  checked: Record<string, boolean> = {}
  /** The databases whose site has a newer version. */
  newerOnSite: string[] = []
  /** Checking finds no connection. */
  offline = false
  /** The databases whose site can't be reached while others can. */
  unreachable: string[] = []
  /** The vaults that wait for their copies of the databases that earlier versions kept. */
  waitingVaults: T.WaitingVault[] = []
  /** Games that the last database change would match differently, until they are answered. */
  databaseChanges: T.DatabaseChange[] = []
  /** What the next update brings. `null` invents two of the first games. */
  changesOnUpdate: T.DatabaseChange[] | null = null
  /** The systems of each database file that was added, by console name. */
  databaseFiles: Record<string, string | null>[] = []
  /** The databases that were downloaded, and those whose page was opened. */
  downloads: string[] = []
  opened: string[] = []
  arcadeList: T.ArcadeList = { path: null, readable: false }
  /** Remembered destinations. `otherMark`: the card at the place carries another mark than the
   *  last export's, so an update is refused until the person says that it is the card. */
  destinations: MockDestination[] = []
  reports: T.Report[] = []
  /** Find artwork and details: the last lookup, the answer about the thumbnails, a wait that the
   *  site asked for, and verdicts a test sets by game. */
  lookup: MockLookup | null = null
  thumbnailsAllowed: boolean | null = null
  siteWait: string | null = null
  /** Games are still being recognised, which a lookup of details waits for. */
  recognising = false
  verdicts: Record<number, T.Verdict> = {}
  /** Milliseconds between two steps of long work. */
  tick = 400
  private handlers: Handlers = {
    task: new Set(),
    operation: new Set(),
    library: new Set(),
    vault: new Set(),
    drop: new Set(),
    lookup: new Set(),
  }

  constructor(games: MockGame[] = inventedGames()) {
    this.games = games
    this.vault = { state: 'open', vault: vaultAt(VAULT_PATH) }
  }

  on<E extends keyof Events>(event: E, handler: (payload: Events[E]) => void): Promise<() => void> {
    this.handlers[event].add(handler)
    return Promise.resolve(() => this.handlers[event].delete(handler))
  }

  emit<E extends keyof Events>(event: E, payload: Events[E]) {
    for (const handler of this.handlers[event]) handler(payload)
  }

  /** Long work in steps. As in the engine, the same work again replaces what runs, and other
   *  work is refused. */
  async work<A>(name: T.TaskName, work: (step: Step) => Promise<A>): Promise<A> {
    const isDownload = name === 'database'
    for (const other of this.tasks) {
      if ((other.name === 'database') !== isDownload) continue
      if (other.name !== name) fail('refused', 'Something else is running.')
      this.tasks.delete(other)
    }
    const task: Task = { name }
    this.tasks.add(task)
    try {
      return await work(async (progress) => {
        this.emit('task', { task: name, current: '', systems: 0, games: 0, ...progress })
        await wait(this.tick)
        if (!this.tasks.has(task)) fail('cancelled', 'stopped')
      })
    } finally {
      this.tasks.delete(task)
    }
  }

  changed() {
    this.emit('library', undefined)
  }

  game(id: number): MockGame {
    return this.games.find((game) => game.id === id) ?? fail('invalid', `There is no game ${id}`)
  }

  some(ids: number[]): MockGame[] {
    const wanted = new Set(ids)
    return this.games.filter((game) => wanted.has(game.id))
  }

  pick(fallback: string): Promise<string | null> {
    return Promise.resolve(this.picks.length ? this.picks.shift()! : fallback)
  }

  /** Marks a problem or question as answered, so that it can be undone. */
  answer(keys: string[], answer: T.Answer) {
    this.undoAnswers = { answers: new Map(this.answers), games: this.games }
    for (const key of keys) {
      if (answer === 'restore') this.answers.delete(key)
      else this.answers.set(key, answer)
    }
    this.changed()
  }

  get lastOperation(): T.Operation | undefined {
    return this.reports[0]?.operation
  }
}

export function vaultAt(path: string): T.Vault {
  const parts = path.split('/')
  return { id: `vault-${path}`, name: parts.at(-1)!, path, volume: parts[2] ?? '' }
}

export function fail(kind: T.ApiError['kind'], message: string, card?: T.CardQuestion): never {
  throw { kind, message, ...(card && { card }) } satisfies T.ApiError
}

export interface MockDestination {
  id: number
  name: string
  path: string
  /** Target ids, in order. */
  apps: string[]
  otherMark: boolean
  /** Its games. Every console when left out. */
  scope?: T.ExportScope
  /** Games chosen at its last export, and those the vault changed since. Its games now when left
   *  out. */
  there?: number[]
  changed?: number[]
  /** Written before marks. */
  noMark?: boolean
  /** Another card, or one set up again, is at its place: no record of this vault. */
  blank?: boolean
  /** Its card, with its mark, is mounted at another path now, such as a new drive letter. */
  mountedAt?: string
  /** What is at `mountedAt`, or else at its own place, is on another drive, so it may be a clone. */
  isTwin?: boolean
  exportedAt?: string
  /** What its next update brings back. */
  back?: Omit<T.ChangesBack, 'change'>
}

export const wait = (ms: number) => new Promise<void>((done) => setTimeout(done, ms))

export const systemName = (id: string) =>
  [...systems, ...otherSystems, ...collectionSystems].find((system) => system.id === id)?.name ?? id

export const reference = (game: MockGame): T.GameRef => ({
  id: game.id,
  title: titleOf(game),
  system: game.system,
})

const mediaSizes: Partial<Record<T.MediaType, number>> = {
  cover: MB,
  physical_media: MB / 2,
  screenshot: MB / 2,
  video: 24 * MB,
  manual: 2 * MB,
}
export const mediaBytes = (kind: T.MediaType) => mediaSizes[kind] ?? MB / 2

export const total = (games: MockGame[]) => games.reduce((sum, game) => sum + game.bytes, 0)
