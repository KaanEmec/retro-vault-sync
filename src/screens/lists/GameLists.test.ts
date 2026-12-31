import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import type { World } from '../../lib/mock'
import { openApp } from '../../open-app'
import { chooseLibrary, headline, startButton } from '../export/open-export'

type Opened = Awaited<ReturnType<typeof openApp>>
type User = Opened['user']

const button = (name: string | RegExp) => screen.getByRole('button', { name })
const dialog = () => within(screen.getByRole('dialog'))
const panel = (name: string) => within(screen.getByRole('complementary', { name }))
/** The titles of a list in its order. */
const order = (name: string) =>
  panel(name)
    .getAllByRole('listitem')
    .map((row) => row.querySelector('b')!.textContent)

async function openLists(arrange?: (world: World) => void) {
  const opened = await openApp({ arrange })
  await opened.user.click(
    within(screen.getByRole('navigation')).getByRole('button', { name: /^Game lists/ }),
  )
  await screen.findByRole('heading', { name: 'Game lists' })
  return opened
}

/** Goes on with Tab until the element has the focus, as a person would. */
async function tabTo(user: User, target: HTMLElement) {
  for (let i = 0; i < 40 && document.activeElement !== target; i++) await user.tab()
  expect(target).toHaveFocus()
}

async function newList(user: User, name: string) {
  await user.click(button('New list'))
  await user.type(dialog().getByLabelText('Name'), name)
}

test('deleting a list leaves every game, tag and tick as it was', async () => {
  const { user, world } = await openApp()
  await screen.findByText(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  const rail = within(screen.getByRole('navigation'))
  const lists = rail.getByRole('button', { name: 'Game lists 2' })
  const before = structuredClone(world.games.map((game) => game.tags))

  await user.click(lists)
  await screen.findByRole('heading', { name: 'Game lists' })
  expect(lists).toHaveAttribute('aria-current', 'page')
  await user.click(button(/^Rename or delete Racing/))
  await user.click(dialog().getByRole('button', { name: 'Delete list' }))
  await waitFor(() => expect(rail.getByRole('button', { name: 'Game lists 1' })).toBeVisible())
  expect(world.games).toHaveLength(42)
  expect(world.games.map((game) => game.tags)).toEqual(before)
  await user.click(rail.getByRole('button', { name: /^All games/ }))
  expect(await screen.findByLabelText('Select Afterglow')).toBeChecked()
  expect(app.selected.size).toBe(1)
})

test('an empty list says how to fill it and has nothing to export', async () => {
  const { user, world } = await openLists((world) => (world.gameLists = []))
  expect(screen.getByText(/^No lists yet/)).toBeVisible()
  await newList(user, 'Weekend')
  await user.click(dialog().getByRole('button', { name: 'Make list' }))
  expect(await screen.findByText(/^No games yet/)).toBeVisible()
  expect(panel('Weekend').getByText('0 games · in your order')).toBeVisible()
  expect(button('Export list')).toBeDisabled()
  expect(world.gameLists).toEqual([{ id: 1, name: 'Weekend', rule: null, games: [] }])

  // A name is refused when another list has it, in any case.
  await newList(user, 'weekend')
  await user.click(dialog().getByRole('button', { name: 'Make list' }))
  expect(await dialog().findByText('another list is called Weekend')).toBeVisible()
})

test('a list by hand gets games of any system once, in an order made with the keyboard', async () => {
  const { user, world } = await openLists((world) => (world.gameLists = []))
  await newList(user, 'Couch')
  await user.click(dialog().getByRole('button', { name: 'Make list' }))
  await user.click(await screen.findByRole('button', { name: 'Add to list' }))
  for (const title of ['Afterglow', 'Alpine Run', 'Arc Drift']) {
    await user.clear(dialog().getByRole('searchbox'))
    await user.type(dialog().getByRole('searchbox'), title)
    await user.click(await dialog().findByRole('checkbox', { name: title }))
  }
  await user.click(dialog().getByRole('button', { name: 'Add 3 games' }))
  await waitFor(() => expect(order('Couch')).toEqual(['Afterglow', 'Alpine Run', 'Arc Drift']))

  // A game already in the list can't be added twice.
  await user.click(button('Add to list'))
  await user.type(dialog().getByRole('searchbox'), 'Alpine')
  expect(await dialog().findByRole('checkbox', { name: 'Alpine Run' })).toBeDisabled()
  expect(dialog().getByText('In the list')).toBeVisible()
  await user.keyboard('{Escape}')

  // The keyboard alone moves a row, and the move is read aloud.
  expect(screen.getByText(/press Alt\+Up or Alt\+Down/)).toBeVisible()
  await tabTo(user, panel('Couch').getAllByRole('listitem')[0]!)
  await user.keyboard('{Alt>}{ArrowDown}{/Alt}')
  await waitFor(() => expect(order('Couch')).toEqual(['Alpine Run', 'Afterglow', 'Arc Drift']))
  expect(screen.getByText('Afterglow moved to place 2 of 3.')).toBeInTheDocument()
  expect(panel('Couch').getAllByRole('listitem')[1]).toHaveFocus()
  await user.keyboard('{Alt>}{ArrowDown}{/Alt}')
  await waitFor(() => expect(order('Couch')).toEqual(['Alpine Run', 'Arc Drift', 'Afterglow']))
  // The buttons do the same, and the focus stays on the one pressed.
  await tabTo(user, button('Move Afterglow up'))
  await user.keyboard('{Enter}')
  await waitFor(() => expect(order('Couch')).toEqual(['Alpine Run', 'Afterglow', 'Arc Drift']))
  expect(button('Move Afterglow up')).toHaveFocus()
  await waitFor(() => expect(world.gameLists[0]!.games).toEqual([21, 32, 1]))

  await user.click(button('Remove Afterglow from the list'))
  await waitFor(() => expect(order('Couch')).toEqual(['Alpine Run', 'Arc Drift']))
  expect(screen.getByText(/^Afterglow removed from the list/)).toBeInTheDocument()
  await waitFor(() => expect(world.gameLists[0]!.games).toEqual([21, 1]))
  expect(world.games.some((game) => game.id === 32)).toBe(true)
})

test('a list by rule shows its games in title order before it is made', async () => {
  const { user, world, api } = await openLists()
  await newList(user, 'Fast favourites')
  await user.click(dialog().getByRole('radio', { name: /^By a rule/ }))
  await user.type(dialog().getByLabelText('Search words'), 'racing')
  await user.click(dialog().getByRole('checkbox', { name: 'Favourites only' }))
  expect(await dialog().findByText('2 games match now')).toBeVisible()
  const shown = dialog()
    .getAllByRole('listitem')
    .map((item) => item.textContent)
  expect(shown).toEqual(['Arc Drift', 'Horizon GT'])
  expect(world.gameLists).toHaveLength(2)

  await user.click(dialog().getByRole('button', { name: 'Make list' }))
  const list = await screen.findByRole('complementary', { name: 'Fast favourites' })
  await within(list).findByText(/^2 games · Favourites and “racing” · in title order/)
  expect(within(list).queryByRole('button', { name: /^Move/ })).toBeNull()
  // A game joins as soon as it is marked.
  await api.setFavorite([5], true)
  await waitFor(() =>
    expect(order('Fast favourites')).toEqual(['Arc Drift', 'Horizon GT', 'Ion Racer']),
  )
})

test('a list starts from the ticked games, which stay ticked', async () => {
  const { user, world } = await openApp()
  await screen.findByText(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.click(screen.getByLabelText('Select Alpine Run'))
  await user.click(button('More'))
  await user.click(dialog().getByRole('button', { name: /^Make a game list/ }))
  expect(dialog().getByText('Starts with the 2 ticked games.')).toBeVisible()
  await user.type(dialog().getByLabelText('Name'), 'Pair')
  await user.click(dialog().getByRole('button', { name: 'Make list' }))
  await screen.findByRole('complementary', { name: 'Pair' })
  expect(order('Pair')).toEqual(['Afterglow', 'Alpine Run'])
  expect(world.gameLists.at(-1)!.games).toEqual([32, 21])
  expect(app.selected.size).toBe(2)
})

test('a collection of an earlier import is offered, and becomes a list after a yes', async () => {
  const { user, world } = await openLists()
  await user.click(button(/^Couch OLD CARD · ES-DE · 2 games/))
  expect(dialog().getByText('Arc Drift')).toBeVisible()
  expect(dialog().getByText('%ROMPATH%/snes/Gone Away.sfc')).toBeVisible()
  await user.click(dialog().getByRole('button', { name: 'Make list' }))
  await screen.findByRole('complementary', { name: 'Couch' })
  expect(order('Couch')).toEqual(['Arc Drift', 'Glass Harbor'])
  expect(screen.queryByRole('region', { name: 'From your imports' })).toBeNull()
  expect(world.listOffers).toEqual([])
})

/** Weekend has three games. Arc Drift and Alpine Run are on RETRO already, Copper Ridge isn't. */
async function exportWeekend() {
  const opened = await openLists((world) => {
    world.gameLists = [{ id: 1, name: 'Weekend', rule: null, games: [21, 1, 23] }]
  })
  await opened.user.click(button('Export list'))
  await screen.findByRole('heading', { name: 'Export game list Weekend' })
  await opened.user.click(await screen.findByRole('button', { name: /RETRO/ }))
  await screen.findByText(/^ES-DE 3\.4\.0 detected/)
  await opened.user.click(button('Review export'))
  await screen.findByRole('region', { name: 'Game list Weekend' })
  return opened
}

test('a list with a missing game names the two that are there, and can take the third', async () => {
  const { user, api } = await exportWeekend()
  const plan = vi.spyOn(api, 'planExport')
  const part = within(screen.getByRole('region', { name: 'Game list Weekend' }))
  expect(part.getByText('ES-DE/collections/custom-Weekend.cfg')).toBeVisible()
  expect(part.getByRole('radio', { name: /^Only games already there/ })).toBeChecked()
  expect(await part.findByText('ES-DE will show 2 games in this list.')).toBeVisible()
  const states = part.getAllByRole('listitem').map((item) => item.textContent)
  expect(states).toEqual([
    'Alpine Run In the list',
    'Arc Drift In the list',
    'Copper Ridge Not there · left out of the list',
  ])
  expect(part.getByText(/sorts the games of a collection by title/)).toBeVisible()
  expect(headline()).not.toHaveTextContent('Nothing')
  expect(screen.getByText(/^ES-DE\/settings\/es_settings.xml isn't there yet/)).toBeVisible()
  expect(button('Export the list')).toBeEnabled()

  await user.click(part.getByRole('radio', { name: /^Include missing games/ }))
  expect(await part.findByText('ES-DE will show 3 games in this list.')).toBeVisible()
  expect(plan.mock.lastCall![0].scope.added).toEqual([23])
  expect(startButton()).toHaveTextContent('Export 1 game')
  await user.click(part.getByRole('radio', { name: /^Only games already there/ }))
  expect(await part.findByText('ES-DE will show 2 games in this list.')).toBeVisible()
})

test('a target without lists says so and offers the games alone', async () => {
  const { user, api } = await exportWeekend()
  const plan = vi.spyOn(api, 'planExport')
  await user.click(button('Change destination'))
  await chooseLibrary(user, 'Plain folders')
  expect(await screen.findByText('This format has no game lists')).toBeVisible()
  expect(screen.getByText('A plain folder has no lists.')).toBeVisible()
  await user.click(button('Export only the games'))
  await waitFor(() => expect(plan.mock.lastCall![0].gameLists).toEqual([]))
  expect(plan.mock.lastCall![0].scope.added.toSorted()).toEqual([1, 21, 23])
  expect(screen.getByRole('heading', { name: 'Export' })).toBeVisible()
})
