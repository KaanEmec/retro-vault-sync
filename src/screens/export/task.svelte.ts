// One export from the choice of its place to the start: what the person chose and what the engine
// says about it. It outlives the screen, so that going back and coming again keeps every choice.

import { api } from '../../lib/api'
import { app, everyGame, type Place } from '../../lib/app.svelte'
import { errorText, text } from '../../lib/text'
import type * as T from '../../lib/types'

export type ExportPlace = Extract<Place, { name: 'export' }>

/** How the person came to the location. */
export type Way = 'drive' | 'folder' | 'network'

/** Every game of a system except some, or none of them except some. */
interface Ticks {
  whole: boolean
  except: ReadonlySet<number>
}
const none: Ticks = { whole: false, except: new Set() }

const kinds = Object.keys(text.media) as T.MediaType[]
export const gamesOf = (system: string, text: string): T.GameQuery => ({
  ...everyGame,
  system,
  text,
})

class ExportTask {
  private place: ExportPlace | null = null
  step = $state<'destination' | 'review'>('destination')

  drives = $state.raw<T.Drive[]>([])
  targets = $state.raw<T.ExportTarget[]>([])
  way = $state<Way | null>(null)
  path = $state<string | null>(null)
  /** What the engine sees at `path`. */
  destination = $state.raw<T.Destination | null>(null)
  product = $state<string | null>(null)
  targetId = $state<string | null>(null)

  /** Where the launcher's parts go. `null` until the engine said it. Nothing is written to a folder
   *  that isn't in here, because the person sees these. */
  folders = $state.raw<T.ExportFolder[] | null>(null)
  /** What the person picked. Before that the launcher's settings answer. */
  private picked = $state.raw<T.LibraryFolders | null>(null)
  /** The picks that `folders` answers. Others wait for the engine to look at them. */
  private seen = $state.raw<T.LibraryFolders | null>(null)

  private ticks = $state.raw<Record<string, Ticks>>({})
  leftOut = $state.raw<T.MediaType[]>([])
  /** Ids of the game lists that go along. */
  gameLists = $state.raw<number[]>([])
  /** The game list that this export is for, if it is for one. */
  list = $state<number | null>(null)
  /** The list names only games that are there already, and no game is copied. */
  listOnly = $state(true)
  /** The separate yes to changing the launcher's settings, so that it shows the lists. */
  switchOnLists = $state(false)
  private answers = $state.raw<T.ConflictAnswer[]>([])
  acceptedRisks = $state.raw<string[]>([])
  private deviceRoot = $state<string>()
  private launchCommand = $state<string>()
  /** Games that match the search, by system. It only changes what is shown. */
  found = $state.raw<{ text: string; ids: Record<string, number[]> } | null>(null)

  plan = $state.raw<T.ExportPlan | null>(null)
  /** What is ticked now, and what was ticked for `plan`. */
  private sum = $state.raw<T.ExportTotal | null>(null)
  private plannedSum = $state.raw<T.ExportTotal | null>(null)
  private adding: Promise<T.ExportTotal | null> = Promise.resolve(null)
  /** Why there is no plan. */
  problem = $state.raw<{ title: string; text: string } | null>(null)
  /** The plan doesn't show the last choice yet. */
  planning = $state(false)
  starting = $state(false)
  private stale = false
  private searches = 0
  private watching = false
  private games: { library: T.LibrarySummary | null; systems: Map<number, string> } | null = null

  target = $derived(this.targets.find((target) => target.id === this.targetId))
  /** Why nothing can go to this place. */
  refusal = $derived.by(() => {
    if (!this.destination) return null
    const { online, problem } = this.destination
    if (!online) return 'offline'
    // The handheld may still have to start with this card. That is advice and stops nothing.
    return problem === 'not_prepared' ? null : problem
  })
  /** Parts that don't go to the usual folder at the location. */
  apart = $derived(this.folders?.filter((folder) => folder.isApart) ?? [])
  isSplit = $derived(this.apart.length > 0)
  chosen = $derived(
    Boolean(this.target && this.destination && !this.refusal) &&
      this.picked === this.seen &&
      (this.folders?.every((folder) => !folder.problem) ?? false),
  )
  systems = $derived(app.summary?.systems ?? [])
  private unsupported = $derived(
    new Map(this.plan?.systems.map((system) => [system.system, system.unsupported])),
  )
  private usable = $derived(this.systems.filter((system) => !this.unsupported.get(system.id)))
  selected = $derived(this.usable.reduce((sum, system) => sum + this.count(system), 0))
  /** What the export copies. While a plan is worked out, the ticks since the last one count at
   *  once, as if none of their files were there. */
  total = $derived.by(() => {
    const { plan, sum, plannedSum } = this
    if (!plan || !sum || !plannedSum) return plan ?? sum
    return {
      games: Math.max(0, plan.games + sum.games - plannedSum.games),
      bytes: Math.max(0, plan.bytes + sum.bytes - plannedSum.bytes),
    }
  })
  /** Ticked games that the search doesn't show. */
  hidden = $derived.by(() => {
    if (!this.found) return 0
    const { ids } = this.found
    const shown = this.usable.reduce((sum, system) => sum + this.ticked(system.id, ids), 0)
    return this.selected - shown
  })

  /** Shows a place. The same one again keeps every choice and looks at the engine anew. */
  async open(place: ExportPlace) {
    if (place !== this.place) {
      this.reset(place)
      this.tickAll(!place.games && !place.list)
      if (place.games) void this.tickGames(async () => place.games!)
      if (place.list) this.gameLists = [place.list]
    }
    if (this.step === 'review') await this.replan()
    else await this.look()
  }

  private reset(place: ExportPlace) {
    this.place = place
    this.step = 'destination'
    this.way = this.path = this.destination = this.product = this.targetId = null
    this.folders = this.picked = null
    this.leftOut = []
    this.gameLists = []
    this.list = place.list ?? null
    this.listOnly = true
    this.plan = this.sum = this.found = this.problem = null
    this.forgetAnswers()
  }

  /** What was agreed to counts for one destination only. */
  private forgetAnswers() {
    this.answers = []
    this.acceptedRisks = []
    this.switchOnLists = false
    this.deviceRoot = undefined
    this.launchCommand = undefined
  }

  // -------------------------------------------------------------- Destination

  /** Looks again which drives are there, and at the chosen place. */
  async look() {
    try {
      ;[this.drives, this.targets] = await Promise.all([api.drives(), api.exportTargets()])
      if (this.path) await this.inspect(this.path)
    } catch (error) {
      app.fail(error)
    }
  }

  async choose(way: Way, path: string) {
    this.way = way
    if (path !== this.path) {
      this.path = path
      this.destination = null
      this.chooseTarget(null)
    }
    await this.inspect(path)
  }

  private async inspect(path: string) {
    try {
      const destination = await api.inspectDestination(path)
      if (path !== this.path) return
      this.destination = destination
      const detected = this.targets.find((target) => target.id === destination.detected?.targetId)
      if (detected && !this.product) this.chooseTarget(detected)
      else await this.findFolders()
    } catch (error) {
      if (path === this.path) this.destination = null
      app.fail(error)
    }
  }

  chooseProduct(product: string | null) {
    const variants = this.targets.filter((target) => target.product === product)
    this.chooseTarget(variants.length === 1 ? variants[0]! : null)
    this.product = product
  }

  chooseTarget(target: T.ExportTarget | null) {
    if (target?.id !== this.targetId) {
      this.forgetAnswers()
      this.plan = this.sum = null
      this.folders = this.picked = null
    }
    this.targetId = target?.id ?? null
    this.product = target?.product ?? null
    void this.findFolders()
  }

  /** `null` puts a part back into its usual folder. */
  async chooseFolder(part: T.LibraryPart, path: string | null) {
    const { [part]: _, ...others } = this.picked ?? this.apartFolders()
    this.picked = path ? { ...others, [part]: path } : others
    this.forgetAnswers()
    this.plan = this.sum = null
    await this.findFolders()
  }

  private apartFolders(): T.LibraryFolders {
    return Object.fromEntries(this.apart.map(({ part, path }) => [part, path!]))
  }

  private async findFolders() {
    const { path, targetId, picked } = this
    if (!path || !targetId || !this.destination || this.refusal) return
    try {
      const folders = await api.exportFolders(targetId, path, picked)
      const isCurrent = path === this.path && targetId === this.targetId && picked === this.picked
      // The review shows the folders of its plan, so a late answer waits for the way back.
      if (isCurrent && this.step === 'destination') {
        this.folders = folders
        this.seen = picked
      }
    } catch (error) {
      app.fail(error)
    }
  }

  async review() {
    this.step = 'review'
    await this.replan()
  }

  async changeDestination() {
    this.step = 'destination'
    await this.look()
  }

  // -------------------------------------------------------------- Games and media

  private ofSystem = (system: string) => this.ticks[system] ?? none

  isTicked(system: string, game: number): boolean {
    const { whole, except } = this.ofSystem(system)
    return whole !== except.has(game)
  }

  /** Ticked games of a system. */
  count({ id, games }: T.SystemCount): number {
    const { whole, except } = this.ofSystem(id)
    return whole ? games - except.size : except.size
  }

  /** How many of these games are ticked. */
  ticked(system: string, ids: Record<string, number[]>): number {
    return ids[system]?.filter((id) => this.isTicked(system, id)).length ?? 0
  }

  tick(system: string, games: number[], on: boolean) {
    this.setTicks({ [system]: this.changed(system, games, on) })
  }

  /** Ticks a system, or only its games that match the search. */
  tickSystem(system: string, on: boolean) {
    if (this.found) this.tick(system, this.found.ids[system] ?? [], on)
    else this.setTicks({ [system]: { ...none, whole: on } })
  }

  tickAll(on: boolean) {
    this.setTicks(Object.fromEntries(this.systems.map(({ id }) => [id, { ...none, whole: on }])))
  }

  /** Ticks the matching games and no others. */
  tickOnly(query: Partial<T.GameQuery>) {
    return this.tickGames(() => api.gameIds({ ...everyGame, ...query }))
  }

  private async tickGames(which: () => Promise<number[]>) {
    try {
      const games = Object.entries(await this.bySystem(await which()))
      this.setTicks(
        Object.fromEntries(games.map(([id, ids]) => [id, { ...none, except: new Set(ids) }])),
      )
    } catch (error) {
      app.fail(error)
    }
  }

  /** Leaves out every game that a warning is about. */
  async leaveOut(warning: T.ExportWarning) {
    try {
      const affected = await api.warningGames(this.plan!.id, warning.id)
      const games = Object.entries(await this.bySystem(affected))
      this.setTicks(
        Object.fromEntries(games.map(([id, ids]) => [id, this.changed(id, ids, false)])),
      )
    } catch (error) {
      app.fail(error)
    }
  }

  private changed(system: string, games: number[], on: boolean): Ticks {
    const { whole, except: before } = this.ofSystem(system)
    const except = new Set(before)
    for (const game of games) {
      if (on === whole) except.delete(game)
      else except.add(game)
    }
    return { whole, except }
  }

  private setTicks(ticks: Record<string, Ticks>) {
    this.ticks = { ...this.ticks, ...ticks }
    this.changedChoice()
  }

  /** Ids of the matching games for each system. */
  private async bySystem(games: number[]) {
    const systems = await this.systemsOfGames()
    const found: Record<string, number[]> = Object.fromEntries(
      this.systems.map(({ id }) => [id, []]),
    )
    for (const game of games) found[systems.get(game) ?? '']?.push(game)
    return found
  }

  /** The system of every game. Asked for once until the library changes, not for each search. */
  private async systemsOfGames() {
    const library = app.summary
    if (this.games?.library !== library) {
      const lists = await Promise.all(
        this.systems.map(async ({ id }) => {
          const ids = await api.gameIds({ ...everyGame, system: id })
          return ids.map((game) => [game, id] as const)
        }),
      )
      this.games = { library, systems: new Map(lists.flat()) }
    }
    return this.games!.systems
  }

  async search(typed: string) {
    const search = ++this.searches
    const text = typed.trim()
    try {
      const ids = text ? await this.bySystem(await api.gameIds({ ...everyGame, text })) : {}
      if (search === this.searches) this.found = text ? { text, ids } : null
    } catch (error) {
      app.fail(error)
    }
  }

  tickList(id: number, on: boolean) {
    this.gameLists = on ? [...this.gameLists, id] : this.gameLists.filter((other) => other !== id)
    this.changedChoice()
  }

  /** Takes along games of a list that weren't chosen. */
  async addGames(games: number[]) {
    try {
      const found = Object.entries(await this.bySystem(games)).filter(([, ids]) => ids.length)
      this.setTicks(Object.fromEntries(found.map(([id, ids]) => [id, this.changed(id, ids, true)])))
    } catch (error) {
      app.fail(error)
    }
  }

  /** The list names only the games there, or this export copies the missing ones too. */
  async chooseListOnly(only: boolean) {
    this.listOnly = only
    const list = this.plan?.gameLists.find((one) => one.id === this.list)
    if (only) this.tickAll(false)
    else if (list) await this.addGames(list.missing.map((game) => game.id))
  }

  /** For a target without lists: the games of the list go, the list stays in the vault. */
  async onlyGames() {
    try {
      const page = await api.gameListGames(this.list!, 0, Number.MAX_SAFE_INTEGER)
      this.gameLists = this.gameLists.filter((id) => id !== this.list)
      this.list = null
      await this.addGames(page.rows.map((game) => game.id))
    } catch (error) {
      app.fail(error)
    }
  }

  switchOn(on: boolean) {
    this.switchOnLists = on
    this.changedChoice()
  }

  tickMedia(kind: T.MediaType, on: boolean) {
    this.leftOut = on ? this.leftOut.filter((other) => other !== kind) : [...this.leftOut, kind]
    this.changedChoice()
  }

  // -------------------------------------------------------------- Plan

  answer(conflicts: T.Conflict[], action: T.ConflictAnswer['action'] | null) {
    const answered = new Set(conflicts.map((conflict) => conflict.path))
    const others = this.answers.filter((answer) => !answered.has(answer.path))
    const answers = conflicts.flatMap(({ path, shown }): T.ConflictAnswer[] => {
      if (action === 'replace') return shown ? [{ path, action, shown }] : []
      return action ? [{ path, action }] : []
    })
    this.answers = [...others, ...answers]
    this.changedChoice()
  }

  acceptRisk(id: string, on: boolean) {
    this.acceptedRisks = on
      ? [...this.acceptedRisks, id]
      : this.acceptedRisks.filter((other) => other !== id)
    this.changedChoice()
  }

  setDeviceRoot(path: string) {
    this.deviceRoot = path
    this.changedChoice()
  }

  setLaunchCommand(command: string) {
    this.launchCommand = command
    this.changedChoice()
  }

  private request(): T.ExportRequest {
    const all = Object.entries(this.ticks)
    const whole = all.filter(([, ticks]) => ticks.whole)
    const parts = all.filter(([, ticks]) => !ticks.whole)
    return {
      path: this.path!,
      targetId: this.targetId!,
      folders: this.apartFolders(),
      deviceRoot: this.deviceRoot,
      launchCommand: this.launchCommand,
      scope: {
        systems: whole.map(([system]) => system),
        added: parts.flatMap(([, ticks]) => [...ticks.except]),
        removed: whole.flatMap(([, ticks]) => [...ticks.except]),
      },
      media: kinds.filter((kind) => !this.leftOut.includes(kind)),
      answers: this.answers,
      acceptedRisks: this.acceptedRisks,
      gameLists: this.gameLists,
      switchOnLists: this.switchOnLists,
    }
  }

  private changedChoice() {
    if (this.step === 'review') void this.replan()
  }

  private async addUp() {
    const adding = api.exportTotal(this.request()).catch(() => null)
    this.adding = adding
    const sum = await adding
    if (adding === this.adding) this.sum = sum
  }

  /** Plans one request at a time. Choices made meanwhile are planned together afterwards. */
  async replan() {
    void this.addUp()
    this.stale = true
    if (this.planning) return
    this.planning = true
    while (this.stale) {
      this.stale = false
      try {
        const [plan, sum] = await Promise.all([api.planExport(this.request()), this.adding])
        if (this.stale) continue
        this.plan = plan
        this.plannedSum = this.sum = sum
        this.problem = null
      } catch (error) {
        this.plan = null
        this.problem = errorText(error)
      }
    }
    this.planning = false
  }

  // -------------------------------------------------------------- Start

  async start() {
    this.starting = true
    try {
      const operation = await api.startExport(this.plan!.id)
      app.go({ name: 'operation', id: operation.id })
    } catch (error) {
      app.fail(error)
      await this.replan()
    }
    this.starting = false
  }

  /**
   * Opens Export with the choices of an earlier export. Keep, Replace and accepted risks are asked
   * again, because the destination has changed since.
   */
  async again({ root, request }: T.Report) {
    const place: ExportPlace = { name: 'export' }
    this.reset(place)
    this.tickAll(true)
    app.go(place)
    await this.look()
    const isDrive = this.drives.some((drive) => drive.path === root)
    await this.choose(isDrive ? 'drive' : 'folder', root)
    if (!request) return
    this.chooseTarget(this.targets.find((target) => target.id === request.targetId) ?? null)
    this.picked = request.folders ?? {}
    await this.findFolders()
    this.deviceRoot = request.deviceRoot
    this.launchCommand = request.launchCommand
    this.leftOut = kinds.filter((kind) => !request.media.includes(kind))
    this.gameLists = request.gameLists ?? []
    await this.tickScope(request.scope)
    if (this.chosen) await this.review()
  }

  private async tickScope({ systems, added, removed }: T.ExportScope) {
    try {
      // Games may have left the vault or changed their system since.
      const [some, others] = await Promise.all([this.bySystem(added), this.bySystem(removed)])
      const ticks = this.systems.map(({ id }) => {
        const whole = systems.includes(id)
        return [id, { whole, except: new Set((whole ? others : some)[id]) }]
      })
      this.setTicks(Object.fromEntries(ticks))
    } catch (error) {
      app.fail(error)
    }
  }

  /** Shows a card as soon as it is plugged in. */
  async watchDrives() {
    if (this.watching) return
    this.watching = true
    // A list that can't be read now is tried again soon.
    const drives = await api.drives().catch(() => this.drives)
    this.watching = false
    const seen = (all: T.Drive[]) => all.map((drive) => `${drive.online} ${drive.path}`).join('\n')
    if (seen(drives) !== seen(this.drives)) await this.look()
  }
}

export const task = new ExportTask()
