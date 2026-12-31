import { api } from '../../lib/api'
import { app } from '../../lib/app.svelte'
import { text } from '../../lib/text'
import type { Alternative, AlternativeKind, Chosen } from '../../lib/types'

/** What a choice or removal says: its line, a second line, and the line after its Undo. */
export interface Said {
  said: string
  detail: string
  back: string
}

interface Undoable extends Said {
  change: number
  isRemoval: boolean
}

/** What can be undone among a game's pictures of a kind or values of a detail: every removal
 *  until the vault closes (D-119), and the last choice. It outlives the component that first asked
 *  for it, and a `$derived` here wouldn't. */
export class Picked {
  private undoable = $state.raw<Undoable[]>([])
  /** What Undo just did. */
  undone = $state('')
  get last() {
    return this.undoable.at(-1)
  }

  /** The alternatives after a choice, or `null` when it failed. */
  choose = (work: Promise<Chosen>, say: (after: Alternative[]) => Said) =>
    this.run(work, say, false)
  /** The same for a removal. */
  remove = (work: Promise<Chosen>, say: (after: Alternative[]) => Said) => this.run(work, say, true)

  private async run(
    work: Promise<Chosen>,
    say: (after: Alternative[]) => Said,
    isRemoval: boolean,
  ) {
    try {
      const { alternatives, change } = await work
      if (change !== null) {
        this.leave()
        this.undoable = [...this.undoable, { ...say(alternatives), change, isRemoval }]
      }
      return alternatives
    } catch (error) {
      app.fail(error)
      return null
    }
  }

  async undo() {
    const last = this.last
    if (!last) return
    this.undoable = this.undoable.slice(0, -1)
    this.undone = ''
    try {
      await api.undoAlternative(last.change)
      this.undone = text.choose.undone(last.back)
    } catch (error) {
      app.fail(error)
    }
  }

  /** The next change ends Undo of a choice, so only removals wait for the person's return. */
  leave() {
    this.undone = ''
    this.undoable = this.undoable.filter((one) => one.isRemoval)
  }
}

/** By the vault that is open: when it closed, its removed pictures are in the bin. */
const kept = new WeakMap<object, Map<string, Picked>>()

/** What can be undone for a game's pictures of a kind or values of a detail, the same when the
 *  person comes back to the game. */
export function pickedOf(gameId: number, kind: AlternativeKind): Picked {
  const all = kept.get(app.opened) ?? new Map<string, Picked>()
  kept.set(app.opened, all)
  const key = `${gameId} ${kind.of} ${kind.name}`
  const picked = all.get(key) ?? new Picked()
  all.set(key, picked)
  return picked
}

/** Where a picture or value came from: its library and the site that gave it to the library, or
 *  the database. `yours` names the person's own. */
export function fromOf(alternative: Alternative, yours: string): string {
  const { source, provided } = alternative
  return [source ?? provided?.by ?? yours, source && provided?.by].filter(Boolean).join(' · ')
}
