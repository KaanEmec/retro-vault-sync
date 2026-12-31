import { api } from '../../lib/api'
import { app } from '../../lib/app.svelte'
import { text } from '../../lib/text'
import type { Alternative, Chosen } from '../../lib/types'

/** What a choice or removal says: its line, a second line, and the line after its Undo. */
export interface Said {
  said: string
  detail: string
  back: string
}

/** The last choice or removal among a game's pictures or values, with its Undo, or what Undo
 *  just did. */
export class Picked {
  said = $state('')
  detail = $state('')
  change = $state<number | null>(null)
  private back = ''

  /** The alternatives after the change, or `null` when it failed. */
  async run(work: Promise<Chosen>, say: (after: Alternative[]) => Said) {
    try {
      const { alternatives, change } = await work
      if (change !== null) Object.assign(this, say(alternatives), { change })
      return alternatives
    } catch (error) {
      app.fail(error)
      return null
    }
  }

  async undo() {
    const change = this.change
    if (change === null) return
    this.change = null
    this.detail = ''
    try {
      await api.undoAlternative(change)
      this.said = text.choose.undone(this.back)
    } catch (error) {
      this.said = ''
      app.fail(error)
    }
  }
}

/** Where a picture or value came from: its library and the site that gave it to the library, or
 *  the database. `yours` names the person's own. */
export function fromOf(alternative: Alternative, yours: string): string {
  const { source, provided } = alternative
  return [source ?? provided?.by ?? yours, source && provided?.by].filter(Boolean).join(' · ')
}
