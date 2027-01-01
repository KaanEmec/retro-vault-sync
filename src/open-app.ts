// For screen tests: the whole window with the invented vault.

import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import App from './App.svelte'
import { useApi, type Api } from './lib/api'
import { createMock, type World } from './lib/mock'
import type { MockGame } from './lib/mock/games'
import { drafts } from './screens/details/EditDetails.svelte'
import { check, forgetRun } from './screens/settings/Databases.svelte'
import { list } from './screens/vault/list.svelte'

interface Options {
  games?: MockGame[]
  /** Changes the vault before the window opens. */
  arrange?: (world: World, api: Api) => void
}

export async function openApp({ games, arrange }: Options = {}) {
  const { api, world } = createMock(games)
  world.tick = 5
  arrange?.(world, api)
  useApi(api)
  // The order of the list, drafts and a database check are kept from place to place, but not
  // from test to test.
  Object.assign(list, { sort: 'title', descending: false })
  drafts.clear()
  Object.assign(check, { at: null, unreachable: [] })
  forgetRun()
  render(App)
  await screen.findByRole('main')
  if (world.vault.state === 'open') await screen.findByRole('navigation', { name: 'Main' })
  return { api, world, user: userEvent.setup() }
}

/** Goes to a place in the rail, such as `Activity` or `PlayStation`. */
export function railItem(name: string): HTMLElement {
  return screen.getByRole('button', { name: new RegExp(`^${name}( [\\d,]+)?$`) })
}
