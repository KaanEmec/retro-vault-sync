// The list of games: what is asked for, which rows are loaded and where the person is in it.

import { api } from '../../lib/api'
import { app, type Games, type Place } from '../../lib/app.svelte'
import type { FileStatus, GameQuery, GameRow, MediaType, SortKey } from '../../lib/types'

export type VaultPlace = Extract<Place, { name: 'vault' }>

export interface Filters {
  region: string | null
  status: FileStatus | null
  tag: number | null
  missingMedia: MediaType | null
  edited: boolean
}
const noFilters = (): Filters => ({
  region: null,
  status: null,
  tag: null,
  missingMedia: null,
  edited: false,
})

/** Where the person is in the list. */
interface Position {
  scrollTop: number
  focused: number
  focusedId: number | null
}
const start = (): Position => ({ scrollTop: 0, focused: 0, focusedId: null })

/** Rows are asked for in pages of this size. */
const PAGE = 100

class GameList {
  /** The place these games belong to. Another place starts a new search. */
  place = $state.raw<VaultPlace | null>(null)
  search = $state('')
  filters = $state.raw<Filters>(noFilters())
  filtersOpen = $state(false)
  sort = $state<SortKey>('title')
  descending = $state(false)

  total = $state(0)
  bytes = $state(0)
  loaded = $state(false)
  private pages = $state.raw<Record<number, GameRow[]>>({})

  scrollTop = $state(0)
  /** Position and id of the game whose details are shown. */
  focused = $state(0)
  focusedId = $state<number | null>(null)
  /** Ticked games that search and filters hide right now. */
  hidden = $state(0)
  /** Somebody asked for the focused game, so the table shows and opens it. */
  sought = $state(false)
  /** The last change to several games was made here, so the list offers to undo it. */
  canUndo = $state(false)
  /** What the last choice for ticked games did, and what its Undo did. */
  said = $state('')
  saidBack = $state('')

  /** Where the person was before searching and filtering. */
  private before: Position | null = null
  /** Position of the last tick, where a range starts. Another order or search has none yet. */
  private lastTick: number | null = null
  /** Answers to an older question are thrown away. */
  private question = 0
  private view: [first: number, last: number] = [0, 0]
  private loading = false

  filterCount = $derived(Object.values(this.filters).filter(Boolean).length)
  narrowed = $derived(this.filterCount > 0 || this.search.trim() !== '')
  query = $derived.by((): GameQuery => {
    const games: Games = this.place?.games ?? { kind: 'all' }
    return {
      ...this.filters,
      text: this.search.trim(),
      system: games.kind === 'system' ? games.system : null,
      tag: games.kind === 'tag' ? games.tag : this.filters.tag,
      favorites: games.kind === 'favorites',
      importId: games.kind === 'import' ? games.operation : null,
      sort: this.sort,
      descending: this.descending,
    }
  })

  /** Shows a place. Coming back to the same one keeps search, filters and position. */
  async open(place: VaultPlace) {
    if (place === this.place) return this.reload()
    this.place = place
    this.saidBack = ''
    this.search = ''
    this.filters = noFilters()
    this.filtersOpen = false
    this.before = null
    if (place.games.kind === 'system' && this.sort === 'system') this.sort = 'title'
    this.loaded = false
    this.total = 0
    await this.load([0], start())
    if (place.game === undefined) return
    await this.find(place.game)
    this.sought = this.focusedId === place.game
  }

  row(index: number): GameRow | undefined {
    return this.pages[Math.floor(index / PAGE)]?.[index % PAGE]
  }

  /** Changes the search or filters. The first change remembers the position. */
  async narrow(change: Partial<Filters> & { search?: string }) {
    const { search = this.search, ...filters } = change
    if (!this.narrowed) {
      const { scrollTop, focused, focusedId } = this
      this.before = { scrollTop, focused, focusedId }
    }
    this.search = search
    this.filters = { ...this.filters, ...filters }
    if (this.narrowed) await this.load([0], start())
    else await this.restore()
  }

  /** Back to every game of the place, at the position from before. */
  async clear() {
    this.search = ''
    this.filters = noFilters()
    await this.restore()
  }

  async sortBy(key: SortKey) {
    this.descending = this.sort === key && !this.descending
    this.sort = key
    this.before = null
    await this.load([0], start())
  }

  private async restore() {
    const position = this.before ?? start()
    this.before = null
    // The rows in view can stay the same, and then nothing else asks for them.
    const pages = new Set([Math.floor(position.focused / PAGE), ...this.pagesInView()])
    await this.load([...pages], position)
  }

  /** Loads again after a change in the library, and finds the focused game if it moved. */
  async reload() {
    const id = this.focusedId
    await this.load([...new Set([Math.floor(this.focused / PAGE), ...this.pagesInView()])])
    if (id !== null && this.row(this.focused)?.id !== id) await this.find(id)
  }

  /** Focuses a game, or the nearest one when it isn't in the list any more. */
  private async find(id: number) {
    const ids = await api.gameIds(this.query)
    const index = ids.indexOf(id)
    this.focus(index < 0 ? Math.min(this.focused, this.total - 1) : index)
    // Its new page may not be loaded yet. The details stay on the same game all the same.
    if (index >= 0) this.focusedId = id
  }

  /** Replaces all rows by those of the current query, and with them the position. */
  private async load(pages: number[], position?: Position) {
    const question = ++this.question
    if (position) this.lastTick = null
    try {
      const answers = await Promise.all(
        pages.map((page) => api.listGames(this.query, page * PAGE, PAGE)),
      )
      if (question !== this.question) return
      this.pages = Object.fromEntries(pages.map((page, i) => [page, answers[i]!.rows]))
      this.total = answers[0]!.total
      this.bytes = answers[0]!.bytes
      this.loaded = true
      if (position) Object.assign(this, position)
      this.focusedId ??= this.row(this.focused)?.id ?? null
      await this.countHidden()
    } catch (error) {
      if (question === this.question) app.fail(error, () => this.load(pages, position))
    }
  }

  /** Tells which rows are in view, so that they get loaded. One page at a time: quick scrolling
   *  skips the pages it has already left. */
  async show(first: number, last: number) {
    this.view = [first, last]
    if (this.loading) return
    this.loading = true
    try {
      let page = this.missingPage()
      while (page !== undefined) {
        const question = this.question
        const { rows } = await api.listGames(this.query, page * PAGE, PAGE)
        if (question === this.question) {
          this.pages = { ...this.pages, [page]: rows }
          this.focusedId ??= this.row(this.focused)?.id ?? null
        }
        page = this.missingPage()
      }
    } catch (error) {
      app.fail(error, () => this.show(...this.view))
    } finally {
      this.loading = false
    }
  }

  /** Pages of the rows in view and a few beside them. */
  private pagesInView(): number[] {
    const [first, last] = this.view
    const from = Math.floor(Math.max(0, first - 20) / PAGE)
    const until = Math.floor(Math.max(0, Math.min(this.total - 1, last + 20)) / PAGE)
    return Array.from({ length: until - from + 1 }, (_, i) => from + i)
  }

  private missingPage(): number | undefined {
    return this.total ? this.pagesInView().find((page) => !this.pages[page]) : undefined
  }

  focus(index: number) {
    this.focused = Math.max(0, Math.min(index, this.total - 1))
    this.focusedId = this.row(this.focused)?.id ?? null
  }

  /** Ticks one game, or every game since the last tick. */
  async tick(index: number, ticked: boolean, range: boolean) {
    if (range && this.lastTick !== null) {
      const [from, to] = [this.lastTick, index].sort((a, b) => a - b) as [number, number]
      const ids = await api.gameIds(this.query)
      this.set(ids.slice(from, to + 1), ticked)
    } else {
      const row = this.row(index)
      if (row) this.set([row.id], ticked)
    }
    this.lastTick = index
  }

  tickRows(first: number, last: number, ticked: boolean) {
    const ids: number[] = []
    for (let i = first; i <= last; i++) {
      const row = this.row(i)
      if (row) ids.push(row.id)
    }
    this.set(ids, ticked)
  }

  async tickAll() {
    this.set(await api.gameIds(this.query), true)
  }

  /** Waits for a change to several games and then offers to undo it. `said` is the line for a
   *  choice of what is used, which its action and count alone don't tell. */
  async change(work: Promise<void>, said = '') {
    try {
      await work
      // A change that changed nothing leaves the last choice the one to undo.
      if (said) this.said = said
      this.saidBack = ''
      this.canUndo = true
    } catch (error) {
      app.fail(error)
    }
  }

  /** `back` is the line that then stays. */
  async undo(back = '') {
    this.saidBack = back
    this.canUndo = false
    try {
      await api.undoChange()
    } catch (error) {
      this.saidBack = ''
      app.fail(error)
    }
  }

  /** Games that are gone. */
  untick(ids: number[]) {
    for (const id of ids) app.selected.delete(id)
  }

  untickAll() {
    app.selected.clear()
    this.hidden = 0
  }

  private set(ids: number[], ticked: boolean) {
    for (const id of ids) {
      if (ticked) app.selected.add(id)
      else app.selected.delete(id)
    }
  }

  private async countHidden() {
    if (!app.selected.size) {
      this.hidden = 0
      return
    }
    const question = this.question
    const ids = await api.gameIds(this.query)
    if (question !== this.question) return
    this.hidden = app.selected.size - ids.filter((id) => app.selected.has(id)).length
  }
}

export const list = new GameList()
