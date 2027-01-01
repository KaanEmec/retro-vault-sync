// One import from the choice of a source to Start import: what the collection holds, what the
// person answered and what the engine says about it. Going back keeps every answer. Nothing is
// copied before `start`.

import { api } from '../../lib/api'
import { app, type Place } from '../../lib/app.svelte'
import type * as T from '../../lib/types'
import { allKinds, toChoices, type Rules } from './rules'

export type ImportPlace = Extract<Place, { name: 'import' }>
export type Step = 'source' | 'what' | 'games' | 'matches' | 'rules' | 'compare' | 'summary'

/** What a change of a rule can change: its rule and the answers that were given under it. */
type RuleState = Pick<T.ImportChoices, 'rule' | 'kinds' | 'includeVideos' | 'answers' | 'rest'>
const ruleState = (choices: T.ImportChoices): RuleState => {
  const { rule, kinds, includeVideos, answers, rest } = choices
  return { rule, kinds, includeVideos, answers, rest }
}
const without = <V>(all: Partial<Record<T.ImportKind, V>>, kinds: Set<T.ImportKind>) =>
  Object.fromEntries(
    Object.entries(all).filter(([kind]) => !kinds.has(kind as T.ImportKind)),
  ) as Partial<Record<T.ImportKind, V>>
const key = ({ game, kind }: { game: string; kind: T.ImportKind }) => `${kind} ${game}`

/** Verdicts that a person may accept. The others are shown so that nobody wonders. */
export const acceptable = (verdict: T.MatchVerdict) =>
  verdict !== 'different_game' && verdict !== 'other_system'

/** Lines whose games may be accepted all at once: the same file, another edition, and the same
 *  full name. */
export const together = (line: MatchLine) => line.kind !== 'title' && line.kind !== 'different'

/** One line of Check matches: the matches of one verdict, per system where they can be accepted
 *  together. */
export interface MatchLine {
  key: string
  kind: 'same' | 'edition' | 'name' | 'title' | 'different'
  /** `null` for the lines across systems. */
  system: string | null
  matches: T.ImportMatch[]
}

class Wizard {
  step = $state<Step>('source')
  /** On the first step: choosing, reading, or a problem with the source. */
  reading = $state<'idle' | 'scan' | 'problem'>('idle')
  path = $state<string | null>(null)
  mediaPath = $state<string | null>(null)
  /** Where the folders are that the source's settings name. */
  private folders: Record<string, string> = {}
  /** The launcher that the person chose, where the source holds several. */
  private library: T.ScanRequest['library']
  progress = $state.raw<T.TaskProgress | null>(null)
  /** Systems in the order they were read. */
  read = $state.raw<string[]>([])
  problem = $state.raw<unknown>(null)
  /** Only media and details for these, when the wizard was opened from a system or games. */
  limit = $state.raw<T.ImportLimit | null>(null)
  /** Hides the offer of the game database for this import. */
  databaseLater = $state(false)
  /** The game database arrived after this reading began. */
  databaseArrived = $state(false)

  plan = $state.raw<T.ImportPlan | null>(null)
  choices = $state.raw<T.ImportChoices | null>(null)
  collection = $state.raw<T.ImportCollection | null>(null)
  matches = $state.raw<T.ImportMatch[]>([])
  /** Every system, for the question of an unknown folder and Change system. */
  systems = $state.raw<T.System[]>([])
  questions = $state.raw<T.ImportQuestion[]>([])
  /** Waiting for the engine's numbers after an answer. */
  waiting = $state(false)
  /** A page that was opened beside the steps and leads back: Check them, and the rules before
   *  the games or matches are settled. The steps end with it. */
  aside = $state<{ step: 'matches' | 'rules'; from: Step } | null>(null)
  checking = $derived(this.aside?.step === 'matches')
  /** With new games the rules are a step only once they were opened, so that Everything stays
   *  short. */
  private withRules = $state(false)
  /** The rules before each change since the page opened. */
  undoable = $state.raw<RuleState[]>([])
  /** What Cancel on that page brings back, and where it leads. */
  private entry: { rules: RuleState; from: Step } | null = null
  /** The line of Check matches being reviewed. */
  line = $state<string | null>(null)
  /** Folders whose system the scan couldn't tell. Their question stays after the answer. */
  asked = $state.raw<string[]>([])
  /** The copy that Start import began. */
  started = $state<number | null>(null)

  /** Changes with every tick, so that the many games need no state of their own. */
  private ticked = new Set<string>()
  private version = $state(0)
  private turn = 0
  /** The last choices the engine answered. A failed answer goes back to them. */
  private settled: T.ImportChoices | null = null
  private settledUndoable: RuleState[] = []
  /** Every kind of the whole collection, for the rules while no game is chosen yet. */
  private firstKinds = $state.raw<T.KindPlan[]>([])
  private asking = 0
  private looking = 0
  private ending: Promise<unknown> = Promise.resolve()

  /** Games by their folder, and every game by its id. */
  byGroup = $derived.by(() => {
    const groups = new Map<string, T.ImportGame[]>()
    for (const game of this.collection?.games ?? []) {
      const list = groups.get(game.group)
      if (list) list.push(game)
      else groups.set(game.group, [game])
    }
    return groups
  })

  /** Changes the system of a folder, or leaves it out with `''`, at once, so that a second
   *  change builds on it. Its games and matches are looked at again with it, and answers for
   *  matches that are gone don't count. */
  async setSystem(group: string, system: string | null) {
    const groups = this.choices!.groups.map((one) =>
      one.id === group ? { ...one, included: system !== '', system: system || null } : one,
    )
    this.choices = { ...this.choices!, groups }
    const scanId = this.plan!.scanId
    const mine = ++this.looking
    // Start waits for the new plan, and a plan asked for before this change no longer counts.
    const asked = ++this.asking
    this.waiting = true
    try {
      const [collection, matches] = await Promise.all([
        api.importGames(scanId, groups),
        api.importMatches(scanId, groups),
      ])
      if (mine !== this.looking) return
      this.collection = collection
      this.matches = matches
      const shown = new Set(matches.map((match) => `${match.game} ${match.vaultGame.id}`))
      const kept = (answers: Record<string, number>) =>
        Object.fromEntries(
          Object.entries(answers).filter(([game, id]) => shown.has(`${game} ${id}`)),
        )
      const { matched, notSame } = this.choices!
      await this.update({ groups, matched: kept(matched), notSame: kept(notSame) })
    } catch (error) {
      if (mine === this.looking) this.choices = { ...this.choices!, groups: this.settled!.groups }
      if (asked === this.asking) this.waiting = false
      app.fail(error)
    }
  }

  /** Folders of the collection within the limit. */
  groups = $derived.by(() => {
    const limit = this.limit
    const groups = this.plan?.groups ?? []
    return limit && 'system' in limit
      ? groups.filter((group) => group.system === limit.system)
      : groups
  })

  /** Games of the collection within the limit. */
  games = $derived.by(() => {
    const limit = this.limit
    const games = this.collection?.games ?? []
    if (!limit) return games
    if ('system' in limit) {
      const ids = new Set(this.groups.map((group) => group.id))
      return games.filter((game) => ids.has(game.group))
    }
    // Games with another file come in through the match that Check matches suggests.
    const wanted = new Set(limit.games)
    const suggested = new Set(
      this.matches.filter((match) => wanted.has(match.vaultGame.id)).map((match) => match.game),
    )
    return games.filter(
      (game) => (game.vaultGame !== null && wanted.has(game.vaultGame)) || suggested.has(game.id),
    )
  })

  /** New, in the vault, and familiar, within the limit. */
  counts = $derived.by(() => {
    const counts = { new: 0, in_vault: 0, familiar: 0 }
    for (const game of this.games) counts[game.status]++
    return counts
  })

  inScope = $derived.by(() => {
    const ids = new Set(this.games.map((game) => game.id))
    return this.matches.filter((match) => ids.has(match.game))
  })

  lines = $derived.by((): MatchLine[] => {
    const lines: MatchLine[] = []
    const add = (
      key: string,
      kind: MatchLine['kind'],
      system: string | null,
      matches: T.ImportMatch[],
    ) => matches.length && lines.push({ key, kind, system, matches })
    const systems = [...new Set(this.inScope.map((match) => match.theirs.system))]
    for (const system of systems) {
      const own = this.inScope.filter((match) => match.theirs.system === system)
      add(
        `same-${system}`,
        'same',
        system,
        own.filter((match) => match.verdict === 'same_file'),
      )
    }
    for (const system of systems) {
      const own = this.inScope.filter((match) => match.theirs.system === system)
      add(
        `edition-${system}`,
        'edition',
        system,
        own.filter((match) => match.verdict === 'another_edition'),
      )
    }
    for (const system of systems) {
      const own = this.inScope.filter((match) => match.theirs.system === system)
      add(
        `name-${system}`,
        'name',
        system,
        own.filter((match) => match.verdict === 'same_full_name'),
      )
    }
    add(
      'title',
      'title',
      null,
      this.inScope.filter((match) => match.verdict === 'title_only'),
    )
    add(
      'different',
      'different',
      null,
      this.inScope.filter((match) => !acceptable(match.verdict)),
    )
    return lines
  })

  /** The name of a system of the collection. */
  systemName(id: string): string {
    return this.plan?.groups.find((group) => group.system === id)?.name ?? app.systemName(id)
  }

  private hasMatches = $derived(
    this.choices?.route === 'media' && this.inScope.some((match) => acceptable(match.verdict)),
  )

  steps = $derived.by((): Step[] => {
    const steps: Step[] = ['source', 'what']
    const route = this.choices?.route
    if (!route) return steps
    if (this.aside) return [...steps, this.aside.step]
    if (route === 'part') steps.push('games')
    if (this.hasMatches) steps.push('matches')
    if (route === 'media' || this.withRules) steps.push('rules')
    if (this.plan?.questions) steps.push('compare')
    if (steps.length > 2 || route !== 'everything') steps.push('summary')
    return steps
  })

  /** The second page has Start import, so Everything stays two steps. */
  direct = $derived(this.steps.length === 2)

  /** Starts again, for Import, a dropped folder, a system or selected games. */
  open(place: ImportPlace) {
    this.cancel()
    this.step = 'source'
    this.reading = 'idle'
    this.path = place.path ?? null
    this.mediaPath = null
    this.folders = {}
    this.library = undefined
    this.limit = place.limit ?? null
    this.databaseLater = false
    this.started = null
    this.waiting = false
    this.forget()
    if (place.path) void this.scan()
  }

  private forget() {
    this.plan = this.choices = this.settled = this.collection = null
    this.asking++
    this.waiting = false
    this.matches = this.questions = []
    this.aside = this.line = this.entry = null
    this.withRules = false
    this.undoable = this.settledUndoable = []
    this.firstKinds = []
    this.ticked = new Set()
    this.version++
  }

  /** Reads the chosen source. Only the latest reading may change the wizard. */
  async scan() {
    if (this.reading === 'scan') this.cancel()
    const mine = ++this.turn
    this.step = 'source'
    this.reading = 'scan'
    this.databaseArrived = false
    this.progress = null
    this.read = []
    this.forget()
    // The engine reads one source at a time.
    await this.ending
    if (mine !== this.turn) return
    const result = api.scanSource({
      path: this.path!,
      mediaPath: this.mediaPath,
      ...(Object.keys(this.folders).length && { folders: this.folders }),
      ...(this.library && { library: this.library }),
    })
    this.ending = result.catch(() => {})
    try {
      const plan = await result
      const [collection, matches, systems] = await Promise.all([
        api.importGames(plan.scanId, plan.choices.groups),
        api.importMatches(plan.scanId, plan.choices.groups),
        api.allSystems(),
      ])
      if (mine !== this.turn) return
      this.collection = collection
      this.matches = matches
      this.systems = systems
      this.plan = plan
      // A system or selected games, or a collection without new games, start on another route.
      // That plan is part of the reading, so its failure is a problem with the source.
      const route = this.usualRoute()
      const ready =
        route !== plan.choices.route || this.limit
          ? await api.planImport(plan.scanId, {
              ...plan.choices,
              route,
              limit: this.limit,
              picked: null,
            })
          : plan
      if (mine !== this.turn) return
      this.plan = ready
      this.firstKinds = plan.kinds.map((one) => ({ ...one, planned: 0, bytes: 0, differ: 0 }))
      this.choices = this.settled = ready.choices
      this.asked = plan.groups.filter((group) => group.system === null).map((group) => group.id)
      this.reading = 'idle'
      this.step = 'what'
    } catch (error) {
      if (mine !== this.turn) return
      this.problem = error
      this.reading = 'problem'
    }
  }

  /** A folder named by the source's settings is somewhere else. Artwork can be left out. */
  locate(configured: string, folder: string) {
    this.folders = { ...this.folders, [configured]: folder }
    void this.scan()
  }

  /** A reading with another media folder or the game database is another reading. */
  private reread() {
    if (this.step === 'source' && this.path && (this.plan || this.reading === 'problem')) {
      void this.scan()
    }
  }

  setMediaPath(path: string | null) {
    this.mediaPath = path
    this.reread()
  }

  /** The game database arrived. On the first page the source is read again. Later, or during a
   *  reading, What to import offers to read again, so that no answer is lost by itself. */
  databaseInstalled() {
    if (this.step === 'source' && this.reading !== 'scan') this.reread()
    else if (this.path) this.databaseArrived = true
  }

  /** Another source has its own folders. */
  choose(path: string) {
    this.path = path
    this.folders = {}
    this.library = undefined
    void this.scan()
  }

  /** Reads another launcher of the same source. Its settings name folders of their own. */
  readOther({ product, root }: T.OtherLibrary) {
    this.library = { product, root }
    this.folders = {}
    void this.scan()
  }

  cancel() {
    if (this.reading !== 'scan') return
    this.turn++
    this.reading = 'idle'
    api.cancelTask('scan').catch((error) => app.fail(error))
  }

  /** Which routes the collection allows. */
  routes = $derived.by(() => {
    const games = this.limit && 'games' in this.limit
    const fresh = this.counts.new + this.counts.familiar > 0 || !!this.plan?.restoredFiles
    const own = !this.collection?.noGameFiles && !games && fresh
    return {
      everything: own,
      part: own,
      media: this.counts.in_vault + this.counts.familiar > 0 || !own,
    }
  })

  private usualRoute(): T.ImportRoute {
    return this.routes.everything && !this.limit ? 'everything' : 'media'
  }

  /** Shows an answer at once. Numbers follow when the engine has them. Only a part sends the
   *  ticked games, the other routes take all. Tells whether the engine took this answer, and
   *  no later one came. */
  async update(next: Partial<T.ImportChoices>): Promise<boolean> {
    if (!this.choices || !this.plan) return false
    if (next.route) {
      const leftOut = this.choices.leftOut
      // Only a part starts without what the last import of this source left out.
      if (next.route === 'part' && !this.ticked.size && leftOut.length) {
        const out = new Set(leftOut)
        for (const game of this.games) if (!out.has(game.id)) this.ticked.add(game.id)
        this.version++
      }
      next = { ...next, picked: next.route === 'part' ? [...this.ticked] : null }
    }
    const asked = (this.choices = { ...this.choices, ...next })
    const undoable = this.undoable
    const mine = ++this.asking
    this.waiting = true
    try {
      const answer = await api.planImport(this.plan.scanId, asked)
      if (mine !== this.asking) return false
      this.plan = answer
      this.settled = asked
      this.settledUndoable = undoable
      return true
    } catch (error) {
      if (mine !== this.asking) return false
      const settled = this.settled!
      this.choices = settled
      this.undoable = this.settledUndoable
      if (settled.picked) {
        this.ticked = new Set(settled.picked)
        this.version++
      }
      app.fail(error)
      return false
    } finally {
      if (mine === this.asking) this.waiting = false
    }
  }

  unlimit() {
    this.limit = null
    void this.update({ limit: null, route: this.usualRoute() })
  }

  // Choosing games: one selection seen as systems, lists and games.

  isTicked(id: string): boolean {
    void this.version
    return this.ticked.has(id)
  }
  /** How many of these games are ticked. */
  share(games: readonly { id: string }[] | readonly string[]): number {
    void this.version
    let ticked = 0
    for (const game of games)
      if (this.ticked.has(typeof game === 'string' ? game : game.id)) ticked++
    return ticked
  }
  get tickedCount(): number {
    void this.version
    return this.ticked.size
  }
  tick(ids: Iterable<string>, on: boolean) {
    for (const id of ids) {
      if (on) this.ticked.add(id)
      else this.ticked.delete(id)
    }
    this.version++
    void this.update({ picked: [...this.ticked] })
  }

  // Matches

  decision(game: string): 'yes' | 'no' | null {
    const choices = this.choices
    if (!choices) return null
    if (game in choices.matched) return 'yes'
    return game in choices.notSame ? 'no' : null
  }

  /** The same answer again takes it back. */
  decide(matches: T.ImportMatch[], answer: 'yes' | 'no' | null) {
    const choices = this.choices!
    const ids = new Set(matches.map((match) => match.game))
    const without = (answers: Record<string, number>) =>
      Object.fromEntries(Object.entries(answers).filter(([game]) => !ids.has(game)))
    const matched = without(choices.matched)
    const notSame = without(choices.notSame)
    for (const match of matches) {
      if (answer === 'yes') matched[match.game] = match.vaultGame.id
      if (answer === 'no') notSame[match.game] = match.vaultGame.id
    }
    void this.update({ matched, notSame })
  }

  // Rules

  /** The kinds that the chosen games have. */
  kinds = $derived(this.plan?.kinds.length ? this.plan.kinds : this.firstKinds)

  ruleOf(kind: T.ImportKind): T.KindRule {
    const { rule, kinds, includeVideos } = this.choices!
    if (kind === 'video' && !includeVideos) return 'skip'
    return rule === 'per_kind' ? (kinds[kind] ?? 'fill') : rule
  }

  /** Changes the rules of some kinds in one go. Answers that were given under another rule of
   *  their kind no longer count. */
  setRules(next: Partial<Rules>) {
    const changed = new Set(
      allKinds.filter((kind) => next[kind] && next[kind] !== this.ruleOf(kind)),
    )
    if (!changed.size) return
    const { answers, rest } = this.choices!
    const rules = Object.fromEntries(
      allKinds.map((kind) => [kind, next[kind] ?? this.ruleOf(kind)]),
    ) as Rules
    this.undoable = [...this.undoable, ruleState(this.choices!)]
    void this.update({
      ...toChoices(rules),
      answers: answers.filter(({ kind }) => !changed.has(kind)),
      rest: without(rest, changed),
    })
  }

  undoRules() {
    const last = this.undoable.at(-1)
    if (!last) return
    this.undoable = this.undoable.slice(0, -1)
    void this.update(last)
  }

  /** Before the games or matches are settled the page leads back here. Otherwise it is the next
   *  step. */
  editRules() {
    if (this.step === 'what' && (this.choices!.route === 'part' || this.hasMatches)) {
      this.move('rules')
      this.aside = { step: 'rules', from: 'what' }
    } else {
      this.withRules = true
      this.move('rules')
    }
  }

  /** Leaves the rules as they were when the page opened. */
  async cancelRules() {
    const { rules, from } = this.entry!
    const now = ruleState(this.choices!)
    if (JSON.stringify(now) !== JSON.stringify(rules)) {
      this.undoable = []
      if (!(await this.update(rules)) || this.step !== 'rules') return
    }
    this.aside = null
    this.move(from)
  }

  /** From the rules to the choice of games, which decides whether new ones come. */
  toScope() {
    this.aside = null
    this.move('what')
  }

  // Compare

  private given = $derived(
    new Map((this.choices?.answers ?? []).map((answer) => [key(answer), answer.answer])),
  )

  async loadQuestions() {
    if (!this.plan || !this.choices) return
    try {
      const questions = await api.importQuestions(this.plan.scanId, this.choices)
      // One kind after the other, as Compare lists them. The engine goes game by game.
      this.questions = questions.sort((a, b) => allKinds.indexOf(a.kind) - allKinds.indexOf(b.kind))
    } catch (error) {
      app.fail(error)
    }
  }

  answerOf(question: T.ImportQuestion): T.CompareAnswer | undefined {
    const given = this.given.get(key(question))
    return given ?? (question.edited ? undefined : this.choices!.rest[question.kind])
  }

  /** Whether this question has an answer that isn't only the one for the rest of its kind. */
  hasOwnAnswer(question: T.ImportQuestion): boolean {
    return this.given.has(key(question))
  }

  /** `null` leaves the question for Needs attention. */
  answer(question: T.ImportQuestion, answer: T.CompareAnswer | null, rest: boolean) {
    const { game, kind, edited } = question
    const choices = this.choices!
    let forRest = choices.rest
    const answers = choices.answers.filter((other) => key(other) !== key(question))
    if (answer) {
      answers.push({ game, kind, answer })
      if (rest && !edited) forRest = { ...forRest, [kind]: answer }
    } else if (forRest[kind] && !edited) {
      // The one answer for the rest covers this question too. The others keep it as their own.
      const given = forRest[kind]
      for (const other of this.questions) {
        if (other === question || other.kind !== kind || other.edited) continue
        if (!this.hasOwnAnswer(other)) answers.push({ game: other.game, kind, answer: given })
      }
      forRest = without(forRest, new Set([kind]))
    }
    void this.update({ answers, rest: forRest })
  }

  // Moving between steps

  /** The rules remember how they were whenever their page opens. Back on What to import, rules
   *  that are the usual ones need no step. */
  private move(step: Step) {
    if (step === 'rules' && this.step !== 'rules') {
      this.entry = { rules: ruleState(this.choices!), from: this.step }
      this.undoable = this.settledUndoable = []
    }
    if (step === 'what' || step === 'source') {
      if (this.choices?.rule === 'fill') this.withRules = false
    }
    this.step = step
  }

  go(step: Step) {
    this.line = null
    if (step !== this.aside?.step) this.aside = null
    this.move(step)
  }

  next() {
    const steps = this.steps
    this.go(steps[steps.indexOf(this.step) + 1] ?? this.step)
  }

  /** One step back. Every answer stays. */
  back() {
    if (this.line) this.line = null
    else if (this.aside) {
      const { from } = this.aside
      this.aside = null
      this.move(from)
    } else {
      const steps = this.steps
      this.move(steps[Math.max(0, steps.indexOf(this.step) - 1)]!)
    }
  }

  check() {
    this.aside = { step: 'matches', from: this.step }
    this.step = 'matches'
  }

  /** Answers at once. The copy follows in its own place. */
  async start(): Promise<T.Operation | null> {
    this.waiting = true
    try {
      const operation = await api.startImport(this.plan!.scanId, this.choices!)
      this.started = operation.id
      return operation
    } catch (error) {
      app.fail(error)
      // The engine checked again. The new plan says what is in the way.
      await this.update({})
      return null
    } finally {
      this.waiting = false
    }
  }
}

export const wizard = new Wizard()
