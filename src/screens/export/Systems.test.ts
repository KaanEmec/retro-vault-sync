import { fireEvent, screen, waitFor } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import { app } from '../../lib/app.svelte'
import { manyGames } from '../../lib/mock'
import { MB } from '../../lib/mock/games'
import type { ExportRequest } from '../../lib/types'
import {
  changePlans,
  chooseLibrary,
  headline,
  openExport,
  openReview,
  startButton,
  summary,
} from './open-export'
import { openApp } from '../../open-app'

const tick = (name: string) => screen.getByRole<HTMLInputElement>('checkbox', { name })
const button = (name: string) => screen.getByRole('button', { name })
const search = () => screen.getByRole('searchbox', { name: 'Find a game' })
const lineOf = (system: string) => tick(system).closest('.line')

test('everything is ticked at first', async () => {
  await openReview('MinUI')
  expect(screen.getByText('Games · 42 selected')).toBeVisible()
  expect(tick('PlayStation')).toBeChecked()
  expect(lineOf('PlayStation')).toHaveTextContent('10 of 10 · 3.87 GB')
})

test('a partly chosen system says how many of its games go along', async () => {
  const { user } = await openReview('MinUI')
  await user.click(button('Choose games for Super Nintendo'))
  await user.click(await screen.findByRole('checkbox', { name: 'Tidepool' }))
  await user.click(tick('Alpine Run'))
  expect(lineOf('Super Nintendo')).toHaveTextContent('6 of 8')
  expect(tick('Super Nintendo')).toBePartiallyChecked()
  await waitFor(() => expect(startButton()).toHaveTextContent('Export 34 games'))
  await user.click(tick('Super Nintendo'))
  expect(lineOf('Super Nintendo')).toHaveTextContent('8 of 8')
  expect(tick('Tidepool')).toBeChecked()
})

test('without any game there is nothing to export', async () => {
  const { user } = await openReview('MinUI')
  await user.click(button('None'))
  await waitFor(() => expect(headline()).toHaveTextContent('No games chosen'))
  expect(startButton()).toBeDisabled()
  await user.click(button('All'))
  await waitFor(() => expect(startButton()).toBeEnabled())
})

test('Favourites ticks the favourites and nothing else', async () => {
  const { user, world } = await openReview('MinUI')
  const favorites = world.games.filter((game) => game.favorite).length
  await user.click(button('Favourites'))
  expect(await screen.findByText(`Games · ${favorites} selected`)).toBeVisible()
})

test('a search changes no tick and says what it hides', async () => {
  const { user, world } = await openReview('MinUI')
  const others = world.games.filter((game) => !/night/i.test(game.base)).length
  await user.type(search(), 'night')
  expect(await screen.findByRole('checkbox', { name: 'Night Ferry' })).toBeChecked()
  expect(screen.queryByRole('checkbox', { name: 'Super Nintendo' })).toBeNull()
  expect(screen.getByText(new RegExp(`^${others} games selected outside`))).toBeVisible()
  expect(screen.getByText('Games · 42 selected')).toBeVisible()
  // The system's tick is about the games in view.
  await user.click(tick('PlayStation'))
  expect(tick('Night Ferry')).not.toBeChecked()
  await user.clear(search())
  await screen.findByRole('checkbox', { name: 'Super Nintendo' })
  expect(lineOf('PlayStation')).toHaveTextContent('9 of 10')
  await user.type(search(), 'nothing like this')
  expect(await screen.findByText('No matching games')).toBeVisible()
})

test('games selected in the vault are the only ones ticked', async () => {
  const { user } = await openApp()
  for (const id of [11, 21, 22]) app.selected.add(id)
  await user.click(await screen.findByRole('button', { name: 'Export · 3' }))
  await chooseLibrary(user, 'MinUI')
  await waitFor(() => expect(screen.getByText('Games · 3 selected')).toBeVisible())
  expect(lineOf('PlayStation')).toHaveTextContent('0 of 10')
  expect(lineOf('Game Boy Advance')).toHaveTextContent('1 of 9')
  expect(lineOf('Super Nintendo')).toHaveTextContent('2 of 8')
  await user.click(tick('Super Nintendo'))
  expect(lineOf('Super Nintendo')).toHaveTextContent('8 of 8')
})

test('a game with two discs is one tick', async () => {
  const { user } = await openReview('MinUI')
  await user.type(search(), 'Blue Meridian')
  const game = await screen.findByRole('checkbox', { name: /Blue Meridian/ })
  expect(game.closest('.game')).toHaveTextContent('Disc missing')
})

test('leaving out videos lowers the total by exactly their size', async () => {
  let bytes = 0
  const { user, world } = await openReview('Plain folders', undefined, {
    arrange: (_, api) => changePlans(api, (plan) => ((bytes = plan.bytes), {})),
  })
  const files = world.games.filter(
    (game) => game.status === 'verified' && game.media.includes('video'),
  ).length
  expect(screen.getByText(`${files} videos · ${files * 24} MB`)).toBeVisible()
  const before = bytes
  await user.click(tick('Video'))
  await waitFor(() => expect(before - bytes).toBe(files * 24 * MB))
  expect(tick('Video')).not.toBeChecked()
})

test('media that the target has no place for stays in the vault', async () => {
  await openReview('RetroArch')
  expect(tick('Video')).toBeDisabled()
  expect(tick('Video').closest('.kind')).toHaveTextContent('Vault only')
  expect(tick('Cover')).toBeEnabled()
})

test('a system that the target cannot use shows the reason', async () => {
  const unsupported = 'MinUI has no folder for this system.'
  await openReview('MinUI', undefined, {
    arrange: (_, api) =>
      changePlans(api, ({ systems }) => ({
        systems: systems.map((one) => (one.system === 'gb' ? { ...one, unsupported } : one)),
      })),
  })
  expect(tick('Game Boy')).toBeDisabled()
  expect(tick('Game Boy')).not.toBeChecked()
  expect(screen.getByText(unsupported)).toBeVisible()
  expect(screen.getByText('Games · 35 selected')).toBeVisible()
})

test('a selection that does not fit says so, and what would help', async () => {
  const { user } = await openReview('Plain folders')
  await user.click(button('Change destination'))
  await user.click(screen.getByRole('button', { name: /POCKET/ }))
  await user.selectOptions(await screen.findByLabelText('Format'), 'Plain folders')
  await waitFor(() => expect(button('Review export')).toBeEnabled())
  await user.click(button('Review export'))
  await waitFor(() => expect(headline()).toHaveTextContent(/more space$/))
  expect(summary()).toHaveTextContent('512 MB free · Does not fit')
  expect(summary()).toHaveTextContent('Removing video saves')
  await user.click(tick('PlayStation'))
  await user.click(tick('Video'))
  await waitFor(() => expect(startButton()).toBeEnabled())
})

test('one tick in a large vault is one small request, and few rows are drawn', async () => {
  const requests: ExportRequest[] = []
  const { user } = await openReview('Plain folders', undefined, {
    games: manyGames(20000),
    arrange: (_, api) => changePlans(api, ({ request }) => (requests.push(request), {})),
  })
  await user.click(button('Choose games for PlayStation'))
  const box = await screen.findByRole('checkbox', { name: 'Arc Drift' })
  expect(document.querySelectorAll('.game').length).toBeLessThan(60)
  requests.length = 0
  await fireEvent.click(box)
  await waitFor(() => expect(requests).toHaveLength(1))
  const { systems, added, removed } = requests[0]!.scope
  expect([systems.length, added, removed]).toEqual([5, [], [1]])
})

test('ticks made while a plan is worked out are planned together', async () => {
  const { user, api } = await openReview('MinUI')
  const plan = api.planExport
  let running = 0
  let most = 0
  const scopes: string[][] = []
  api.planExport = async (request) => {
    most = Math.max(most, ++running)
    scopes.push(request.scope.systems)
    await new Promise((done) => setTimeout(done, 40))
    running--
    return plan(request)
  }
  await user.click(tick('Game Boy'))
  expect(startButton()).toBeDisabled()
  await user.click(tick('Mega Drive'))
  await user.click(tick('Super Nintendo'))
  await waitFor(() => expect(startButton()).toBeEnabled())
  expect(most).toBe(1)
  expect(scopes.at(-1)).toEqual(['psx', 'gba'])
})

/** Holds back every plan until the answer is called. */
function holdPlans(api: Api) {
  const plan = api.planExport
  let finish = () => {}
  const held = new Promise<void>((done) => (finish = done))
  api.planExport = async (request) => {
    await held
    return plan(request)
  }
  return finish
}
const totals = () => summary().querySelector('.between')!

test('the total follows every tick at once, long before the plan', async () => {
  const { user, api } = await openReview('MinUI')
  expect(totals()).toHaveTextContent('36 games 3.34 GB')
  const finish = holdPlans(api)
  await user.click(tick('PlayStation'))
  await waitFor(() => expect(totals()).toHaveTextContent(/^2\d games About [\d.]+ MB$/))
  await user.click(button('None'))
  await waitFor(() => expect(totals()).toHaveTextContent('0 games About 0 B'))
  await user.click(button('All'))
  await waitFor(() => expect(totals()).toHaveTextContent('36 games About 3.34 GB'))
  expect(startButton()).toBeDisabled()
  finish()
  await waitFor(() => expect(startButton()).toBeEnabled())
  expect(totals()).toHaveTextContent('36 games 3.34 GB')
})

test('the total is there before the first plan', async () => {
  const { user, api } = await openExport()
  const finish = holdPlans(api)
  const chosen = chooseLibrary(user, 'MinUI')
  expect(await screen.findByText('About 3.34 GB')).toBeVisible()
  expect(screen.getByText('36 games')).toBeVisible()
  finish()
  await chosen
  expect(startButton()).toHaveTextContent('Export 36 games')
})

test('a search asks once and not for every system', async () => {
  const { user, api } = await openReview('ES-DE', 'Linux')
  await user.type(search(), 'night')
  await screen.findByRole('checkbox', { name: 'Night Ferry' })
  const gameIds = vi.spyOn(api, 'gameIds')
  await user.clear(search())
  await user.type(search(), 'tide')
  await screen.findByRole('checkbox', { name: 'Tidepool' })
  expect(gameIds.mock.calls.length).toBeLessThan(3)
})
