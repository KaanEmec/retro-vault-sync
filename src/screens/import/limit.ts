import { app } from '../../lib/app.svelte'
import { text } from '../../lib/text'
import type { ImportLimit } from '../../lib/types'

/** "Super Nintendo", or "3 selected games". */
export const limitName = (limit: ImportLimit) =>
  'system' in limit ? app.systemName(limit.system) : text.import.selectedGames(limit.games.length)
