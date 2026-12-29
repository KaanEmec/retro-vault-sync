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

  /** Where the person was before searching and filtering. */
  private before: { scrollTop: number; focused: number; focusedId: number | null } | null = null
  /** Position of the last tick, where a range starts. */
  private lastTick = 0
  /** Answers to an older question are thrown away. */
  private question = 0
  private asked = new Set<number>()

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
    this.search = ''
    this.filters = noFilters()
    this.filtersOpen = false
    this.before = null
    if (place.games.kind === 'system' && this.sort === 'system') this.sort = 'title'
    this.loaded = false
    await this.fromTop()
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
    if (this.narrowed) await this.fromTop()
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
    await this.fromTop()
  }

  private async fromTop() {
    this.scrollTop = 0
    this.focused = 0
    this.focusedId = null
    await this.load([0])
  }

  private async restore() {
    if (!this.before) return this.fromTop()
    const { scrollTop, focused, focusedId } = this.before
    this.before = null
    await this.load([Math.floor(focused / PAGE)])
    Object.assign(this, { scrollTop, focused, focusedId })
  }

  /** Loads again after a change in the library, and finds the focused game if it moved. */
  async reload() {
    const id = this.focusedId
    await this.load([...new Set([0, Math.floor(this.focused / PAGE), ...this.asked])])
    if (id === null || this.row(this.focused)?.id === id) return
    const ids = await api.gameIds(this.query)
    const index = ids.indexOf(id)
    this.focus(index < 0 ? Math.min(this.focused, this.total - 1) : index)
  }

  /** Replaces all rows by those of the current query. */
  private async load(pages: number[]) {
    const question = ++this.question
    this.asked = new Set(pages)
    try {
      const answers = await Promise.all(
        pages.map((page) => api.listGames(this.query, page * PAGE, PAGE)),
      )
      if (question !== this.question) return
      this.pages = Object.fromEntries(pages.map((page, i) => [page, answers[i]!.rows]))
      this.total = answers[0]!.total
      this.bytes = answers[0]!.bytes
      this.loaded = true
      this.focusedId ??= this.row(this.focused)?.id ?? null
      await this.countHidden()
    } catch (error) {
      app.fail(error)
    }
  }

  /** Loads the pages for the rows in view that aren't there yet. */
  async show(first: number, last: number) {
    const question = this.question
    for (let page = Math.floor(first / PAGE); page <= Math.floor(last / PAGE); page++) {
      if (this.asked.has(page)) continue
      this.asked.add(page)
      try {
        const { rows } = await api.listGames(this.query, page * PAGE, PAGE)
        if (question !== this.question) return
        this.pages = { ...this.pages, [page]: rows }
        if (page === Math.floor(this.focused / PAGE)) this.focusedId ??= this.row(this.focused)!.id
      } catch (error) {
        this.asked.delete(page)
        app.fail(error)
      }
    }
  }

  focus(index: number) {
    this.focused = Math.max(0, Math.min(index, this.total - 1))
    this.focusedId = this.row(this.focused)?.id ?? null
  }

  /** Ticks one game, or every game since the last tick. */
  async tick(index: number, ticked: boolean, range: boolean) {
    if (range) {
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
