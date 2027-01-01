// What the whole window shares: the open vault, where the person is, ticked games and copying.

import { SvelteSet } from 'svelte/reactivity'
import { api, type Stop } from './api'
import { errorText } from './text'
import type {
  FindKind,
  GameQuery,
  ImportLimit,
  LibrarySummary,
  LookupStatus,
  Operation,
  QuestionKind,
  VaultState,
} from './types'

/** Which games the list shows. */
export type Games =
  | { kind: 'all' }
  | { kind: 'favorites' }
  | { kind: 'system'; system: string }
  | { kind: 'tag'; tag: number }
  /** The games one import added. */
  | { kind: 'import'; operation: number }

export type Place =
  /** `game` is found in the list and opened. */
  | { name: 'vault'; games: Games; game?: number }
  /** `system` opens the list filtered, `file` opens one entry. `exportTarget` is the target of
   *  the export under review that asks for the file and waits for the way back. */
  | { name: 'system-files'; system?: string; file?: string; exportTarget?: string }
  /** `item` is the id of a problem or question to show first, `type` the filter to start with. */
  | { name: 'attention'; item?: string; type?: QuestionKind }
  /** `path` is read at once. `limit` asks only for media and details of a system or games. */
  | { name: 'import'; path?: string; limit?: ImportLimit }
  /** Without `games` everything is ticked. `list` exports one game list. */
  | { name: 'export'; games?: number[]; list?: number }
  /** `list` is shown, or else the first one. */
  | { name: 'lists'; list?: number }
  /** A running or stopped copy, and afterwards its report. */
  | { name: 'operation'; id: number }
  | { name: 'activity' }
  /** `page` opens one page, or else Vault. `back` is set when a task sent the person here and
   *  waits for the way back. */
  | { name: 'settings'; page?: SettingsPage; back?: boolean }
  /** Find artwork and details. `games` starts a new lookup, where `scope` says how the person
   *  chose them; without, the last lookup is shown. `kinds` are those that were ticked before
   *  the person went to Settings. */
  | { name: 'find'; games?: number[]; scope?: string; kinds?: FindKind[] }
  /** Opens another vault. Also shown whenever no vault is open. */
  | { name: 'start' }

export type SettingsPage =
  'vault' | 'databases' | 'sources' | 'appearance' | 'maintenance' | 'about'

export type Theme = 'system' | 'light' | 'dark'

/** Details beside the list, under it, or only on demand with every column. */
export type Layout = 'inspector' | 'panel' | 'grid'

/** Asks for the whole vault. */
export const everyGame: GameQuery = {
  text: '',
  system: null,
  tag: null,
  favorites: false,
  region: null,
  status: null,
  missingMedia: null,
  edited: false,
  importId: null,
  sort: 'title',
  descending: false,
}

/** Places without the rail. They have one task and a way back. */
const tasks: Place['name'][] = ['import', 'export', 'operation', 'start', 'find']

const allGames = (): Place => ({ name: 'vault', games: { kind: 'all' } })

class App {
  /** `null` until the engine has answered. */
  vault = $state.raw<VaultState | null>(null)
  summary = $state.raw<LibrarySummary | null>(null)
  place = $state.raw<Place>(allGames())
  /** Ticked games. They stay ticked while search and filters change. */
  selected = new SvelteSet<number>()
  /** The import or export that runs, or stopped and can continue. */
  operation = $state.raw<Operation | null>(null)
  /** `retry` loads again what the person is still waiting for. */
  error = $state.raw<{ title: string; text: string; retry?: () => void } | null>(null)
  theme = $state<Theme>('system')
  /** A list file that Settings shows before adding it to the game databases. */
  databaseFile = $state<string | null>(null)
  layout = $state<Layout>('inspector')
  /** The last Find artwork and details, until the next one. */
  lookup = $state.raw<LookupStatus | null>(null)

  inTask = $derived(tasks.includes(this.place.name))
  /** Stands for the open vault with its present catalog: another object when another vault or an
   *  older catalog opens, the same when its drive only comes back. */
  opened = {}
  private trail: Place[] = []
  /** The vault that ticks and the trail belong to. */
  private vaultId: string | null = null
  private stops: Stop[] = []

  /** Loads everything from the beginning and listens to the engine. */
  async start() {
    this.stop()
    this.place = allGames()
    this.trail = []
    this.selected.clear()
    this.vault = this.summary = this.operation = this.error = this.vaultId = this.lookup = null
    this.setTheme((localStorage.getItem('theme') as Theme | null) ?? 'system')
    this.layout = (localStorage.getItem('layout') as Layout | null) ?? 'inspector'
    try {
      this.stops = await Promise.all([
        api.onLibraryChanged(() => void this.refresh()),
        api.onVaultChanged((state) => void this.setVault(state).catch((error) => this.fail(error))),
        api.onOperation((operation) => {
          this.heard.set(operation.id, (this.heard.get(operation.id) ?? 0) + 1)
          this.follow(operation)
        }),
        api.onDrop((paths) => this.receive(paths)),
        api.onLookup((status) => (this.lookup = status)),
      ])
      await this.setVault(await api.openLastVault())
    } catch (error) {
      // Without a vault the person can still open another one.
      this.vault = { state: 'none' }
      this.fail(error)
    }
  }

  stop() {
    for (const stop of this.stops) stop()
    this.stops = []
  }

  /** Operation events so far, by operation. */
  private heard = new Map<number, number>()

  /** Use it with every answer that is a `VaultState`. */
  async setVault(state: VaultState) {
    // The rail and the list need the summary from the start.
    if (state.state === 'open') {
      await this.look()
      if (state.vault.id !== this.vaultId || this.place.name === 'start') this.enter(state.vault.id)
    } else if (this.place.name === 'start') this.place = allGames()
    this.vault = state
    this.error = null
    this.lookup = null
    if (state.state !== 'open') return
    // Events come in order, the answer may not: one heard meanwhile is the newer news.
    const heard = new Map(this.heard)
    const [last] = await api.operations()
    if (last && heard.get(last.id) === this.heard.get(last.id)) this.follow(last)
    this.lookup = await api.lookupStatus()
  }

  /** A vault opens with the games that were shown last. */
  private enter(id: string) {
    if (id !== this.vaultId) {
      this.selected.clear()
      this.operation = null
      this.opened = {}
    }
    this.vaultId = id
    this.trail = []
    // An import can create the vault it copies into, and goes on.
    if (this.place.name !== 'import' && this.place.name !== 'operation') {
      this.place = { name: 'vault', games: this.lastGames(id) }
    }
  }

  private lastGames(id: string): Games {
    const stored = localStorage.getItem(`games:${id}`)
    const games: Games = stored ? JSON.parse(stored) : { kind: 'all' }
    const { systems, tags } = this.summary!
    const gone =
      (games.kind === 'system' && !systems.some((system) => system.id === games.system)) ||
      (games.kind === 'tag' && !tags.some((tag) => tag.id === games.tag))
    return gone ? { kind: 'all' } : games
  }

  async refresh() {
    try {
      await this.look()
    } catch (error) {
      this.fail(error, () => this.refresh())
    }
  }

  private async look() {
    this.summary = await api.librarySummary()
    if (!this.selected.size) return
    // A restored backup or an undone change can take ticked games away.
    const games = new Set(await api.gameIds(everyGame))
    for (const id of this.selected) if (!games.has(id)) this.selected.delete(id)
  }

  /** Something dropped on the window is a source for Import, unless another task needs an answer. */
  private receive([path]: string[]) {
    const mayImport = this.vault?.state === 'open' || this.vault?.state === 'none'
    const busy = ['export', 'operation'].includes(this.place.name)
    if (!path || !mayImport || busy || document.querySelector('dialog[open]')) return
    // A pack in a zip or MAME's list is only a list file where Settings shows the databases.
    const list =
      /\.(dat|ini)$/i.test(path) || (this.place.name === 'settings' && /\.(zip|xml)$/i.test(path))
    if (list && this.vault?.state === 'open') {
      this.databaseFile = path
      if (this.place.name === 'settings') this.place = { ...this.place, page: 'databases' }
      else this.go({ name: 'settings', page: 'databases' })
    } else this.go({ name: 'import', path })
  }

  private follow(operation: Operation) {
    const open = ['running', 'interrupted'].includes(operation.state)
    if (open) this.operation = operation
    else if (this.operation?.id === operation.id) this.operation = null
  }

  go(place: Place) {
    this.trail.push(this.place)
    this.place = place
    this.error = null
    if (place.name === 'vault' && place.games.kind !== 'import' && this.vaultId) {
      localStorage.setItem(`games:${this.vaultId}`, JSON.stringify(place.games))
    }
  }

  /** Opens one game in the list of all games, where no filter hides it. */
  openGame(id: number) {
    this.go({ name: 'vault', games: { kind: 'all' }, game: id })
  }

  /** Returns to the place before, as it was left. */
  back() {
    this.place = this.trail.pop() ?? allGames()
  }

  /** Leaves a task for the games that were shown last. */
  backToVault() {
    while (this.trail.length && this.trail.at(-1)?.name !== 'vault') this.trail.pop()
    this.back()
  }

  /** Shows a rejected command to the person. Stopping on purpose isn't an error. A list that
   *  could not be loaded passes `retry`. */
  fail(error: unknown, retry?: () => void) {
    if ((error as { kind?: string }).kind !== 'cancelled') {
      this.error = { ...errorText(error), retry }
    }
  }

  retry() {
    const again = this.error?.retry
    this.error = null
    again?.()
  }

  setTheme(theme: Theme) {
    this.theme = theme
    localStorage.setItem('theme', theme)
    if (theme === 'system') delete document.documentElement.dataset.theme
    else document.documentElement.dataset.theme = theme
  }

  setLayout(layout: Layout) {
    this.layout = layout
    localStorage.setItem('layout', layout)
  }

  /** The button in the top bar goes to the other of light and dark. */
  switchTheme() {
    const dark =
      this.theme === 'dark' ||
      (this.theme === 'system' && matchMedia('(prefers-color-scheme: dark)').matches)
    this.setTheme(dark ? 'light' : 'dark')
  }

  systemName(id: string): string {
    return this.summary?.systems.find((system) => system.id === id)?.name ?? id
  }
}

export const app = new App()
