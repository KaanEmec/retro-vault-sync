import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import { inventedGames, manyGames, type World } from '../../lib/mock'
import type { MockGame } from '../../lib/mock/games'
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

async function openLists(arrange?: (world: World) => void, games?: MockGame[]) {
  const opened = await openApp({ arrange, games })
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

test('a list opens a game for editing and keeps its position and focus on return', async () => {
  const { user } = await openLists((world) => {
    world.gameLists = [{ id: 1, name: 'Weekend', rule: null, games: [21, 1] }]
  })
  const game = await panel('Weekend').findByRole('button', { name: 'Alpine Run' })
  await user.click(game)
  const details = await screen.findByRole('dialog', { name: 'Game details' })
  await user.click(await within(details).findByRole('button', { name: 'Edit details' }))
  const title = await screen.findByLabelText('Title')
  await user.clear(title)
  await user.type(title, 'Summit Run')
  await user.click(button('Save changes'))
  await waitFor(() => expect(order('Weekend')).toEqual(['Summit Run', 'Arc Drift']))
  await user.click(within(details).getByRole('button', { name: 'Close' }))
  expect(game).toHaveFocus()
})

test('the first list can start from either method and previews a rule before saving', async () => {
  const { user, world } = await openLists((world) => (world.gameLists = []))
  await user.click(button(/^Choose games by hand/))
  expect(dialog().getByRole('radio', { name: /^Chosen by hand/ })).toBeChecked()
  await user.click(dialog().getByRole('button', { name: 'Cancel' }))
  await user.click(button(/^Create a rule/))
  expect(dialog().getByRole('radio', { name: /^By a rule/ })).toBeChecked()
  await user.type(dialog().getByLabelText('Search words'), 'racing')
  await user.click(dialog().getByRole('checkbox', { name: 'Favourites only' }))
  expect(await dialog().findByText('2 games match now')).toBeVisible()
  await user.click(dialog().getByRole('radio', { name: /^Chosen by hand/ }))
  expect(dialog().queryByLabelText('Search words')).toBeNull()
  expect(world.gameLists).toEqual([])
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
  // A one-step move makes Svelte move the neighbour, so in jsdom the focus stays even without
  // `move` giving it back. A browser may move the row itself, so `move` gives it back.
  expect(document.activeElement).toBe(panel('Couch').getAllByRole('listitem')[2])
  // The buttons do the same, and the focus stays on the one pressed.
  await tabTo(user, button('Move Afterglow up'))
  await user.keyboard('{Enter}')
  await waitFor(() => expect(order('Couch')).toEqual(['Alpine Run', 'Afterglow', 'Arc Drift']))
  expect(button('Move Afterglow up')).toHaveFocus()
  await waitFor(() => expect(world.gameLists[0]!.games).toEqual([21, 32, 1]))

  await user.click(button('Remove Afterglow from the list'))
  await waitFor(() => expect(order('Couch')).toEqual(['Alpine Run', 'Arc Drift']))
  expect(screen.getByText(/^Afterglow removed from the list/)).toBeInTheDocument()
  expect(document.activeElement).toBe(panel('Couch').getAllByRole('listitem')[1])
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
async function exportWeekend(games = [21, 1, 23], name = 'Weekend') {
  const opened = await openLists((world) => {
    world.gameLists = [{ id: 1, name, rule: null, games }]
  })
  await opened.user.click(button('Export list'))
  await screen.findByRole('heading', { name: `Export game list ${name}` })
  await opened.user.click(await screen.findByRole('button', { name: /RETRO/ }))
  await screen.findByText(/^ES-DE 3\.4\.0 detected/)
  await opened.user.click(button('Review export'))
  await screen.findByRole('region', { name: `Game list ${name}` })
  return opened
}

test('a list with a missing game names the two that are there, and can take the third', async () => {
  const { user, api } = await exportWeekend()
  const plan = vi.spyOn(api, 'planExport')
  const part = within(screen.getByRole('region', { name: 'Game list Weekend' }))
  expect(part.getByText('ES-DE/collections/custom-Weekend.cfg')).toBeVisible()
  expect(part.getByRole('radio', { name: /^Only games already there/ })).toBeChecked()
  expect(await part.findByText('ES-DE will show 2 games in this list.')).toBeVisible()
  expect(part.getByText('The list doesn’t name 1 game:')).toBeVisible()
  const states = part.getAllByRole('listitem').map((item) => item.textContent)
  expect(states).toEqual(['Copper Ridge Not there · left out of the list'])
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

test('a list alone that would name no game is nothing to export, and says how to fill it', async () => {
  const { user } = await exportWeekend([22, 23, 12])
  const part = within(screen.getByRole('region', { name: 'Game list Weekend' }))
  expect(await part.findByText('ES-DE will show 0 games in this list.')).toBeVisible()
  expect(headline()).toHaveTextContent('The list would name no game. Include the missing games')
  expect(button('Export the list')).toBeDisabled()
  await user.click(part.getByRole('radio', { name: /^Include missing games/ }))
  expect(await part.findByText('ES-DE will show 3 games in this list.')).toBeVisible()
  await waitFor(() => expect(startButton()).toBeEnabled())
})

test('every game that a list leaves out is named, also beyond the first ones', async () => {
  const all = inventedGames().map((game) => game.id)
  const { user } = await exportWeekend(all)
  const part = within(screen.getByRole('region', { name: 'Game list Weekend' }))
  expect(await part.findByText('The list doesn’t name 36 games:')).toBeVisible()
  expect(part.getAllByRole('listitem')).toHaveLength(20)
  await user.click(part.getByRole('button', { name: 'Show all 36' }))
  expect(part.getAllByRole('listitem')).toHaveLength(36)
  expect(part.getByText('Wild River')).toBeVisible()
})

test('a list whose name the launcher skips says why and can be renamed', async () => {
  const { user, api } = await exportWeekend([21, 1, 23], 'Road: trip')
  const plan = vi.spyOn(api, 'planExport')
  const part = within(screen.getByRole('region', { name: 'Game list Road: trip' }))
  expect(part.getByText('This list can’t go along as it is')).toBeVisible()
  expect(part.getByText(/skips a list whose name has ":"/)).toBeVisible()
  expect(part.queryByText('This format has no game lists')).toBeNull()
  expect(part.queryByRole('button', { name: 'Export only the games' })).toBeNull()
  await user.click(part.getByRole('button', { name: 'Rename the list' }))
  await user.clear(dialog().getByLabelText('Name'))
  await user.type(dialog().getByLabelText('Name'), 'Road trip')
  await user.click(dialog().getByRole('button', { name: 'Rename' }))
  await waitFor(() => expect(plan).toHaveBeenCalled())
  expect(await screen.findByText('ES-DE/collections/custom-Road trip.cfg')).toBeVisible()
})

test('a long list comes a page at a time, and a move sends only the move', async () => {
  const many = manyGames(300)
  const ids = many.slice(0, 250).map((game) => game.id)
  const { user, api, world } = await openLists((world) => {
    world.gameLists = [{ id: 1, name: 'Long', rule: null, games: ids }]
  }, many)
  const long = await screen.findByRole('complementary', { name: 'Long' })
  await waitFor(() => expect(within(long).getAllByRole('listitem')).toHaveLength(200))
  expect(within(long).getByText(/^And 50 more games\./)).toBeVisible()
  const loads = vi.spyOn(api, 'gameListGames')
  const moves = vi.spyOn(api, 'moveInGameList')

  // The last row shown moves down: the next page comes first.
  const rows = within(long).getAllByRole('listitem')
  rows[199]!.focus()
  await user.keyboard('{Alt>}{ArrowDown}{/Alt}')
  await waitFor(() => expect(within(long).getAllByRole('listitem')).toHaveLength(250))
  expect(moves).toHaveBeenCalledExactlyOnceWith(1, ids[199], 200)
  expect(loads).toHaveBeenCalledExactlyOnceWith(1, 200, 200)
  await waitFor(() => expect(world.gameLists[0]!.games[200]).toBe(ids[199]))

  // A reload waits for a move that is still on its way.
  const move = api.moveInGameList
  api.moveInGameList = async (...args) => {
    await new Promise((done) => setTimeout(done, 150))
    return move(...args)
  }
  within(long).getAllByRole('listitem')[0]!.focus()
  await user.keyboard('{Alt>}{ArrowDown}{/Alt}')
  await api.addToGameList(1, [many[260]!.id])
  await within(long).findByText('251 games · in your order')
  const shown = within(long)
    .getAllByRole('listitem')
    .map((row) => row.dataset.game)
  expect(shown.slice(0, 2)).toEqual([String(ids[1]), String(ids[0])])
})

test('an offered collection may name the same missing file twice', async () => {
  const { user } = await openLists((world) => {
    world.listOffers[0]!.unresolved = ['%ROMPATH%/snes/Gone.sfc', '%ROMPATH%/snes/Gone.sfc']
  })
  await user.click(button(/^Couch/))
  expect(dialog().getAllByText('%ROMPATH%/snes/Gone.sfc')).toHaveLength(2)
})

test('pressing Show more twice while a page is on its way loads it once', async () => {
  const many = manyGames(300)
  const ids = many.slice(0, 250).map((game) => game.id)
  const { user, api } = await openLists((world) => {
    world.gameLists = [{ id: 1, name: 'Long', rule: null, games: ids }]
  }, many)
  const long = await screen.findByRole('complementary', { name: 'Long' })
  await waitFor(() => expect(within(long).getAllByRole('listitem')).toHaveLength(200))
  const load = api.gameListGames
  const loads = vi.fn(async (...args: Parameters<typeof load>) => {
    await new Promise((done) => setTimeout(done, 150))
    return load(...args)
  })
  api.gameListGames = loads
  const more = within(long).getByRole('button', { name: 'Show 50 more' })
  await user.click(more)
  await user.click(more)
  await waitFor(() => expect(within(long).getAllByRole('listitem')).toHaveLength(250))
  await new Promise((done) => setTimeout(done, 300))
  expect(loads).toHaveBeenCalledExactlyOnceWith(1, 200, 200)
  expect(within(long).getAllByRole('listitem')).toHaveLength(250)
})
