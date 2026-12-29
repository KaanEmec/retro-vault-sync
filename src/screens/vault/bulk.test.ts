import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import { manyGames, type World } from '../../lib/mock'
import { openApp, railItem } from '../../open-app'

type User = Awaited<ReturnType<typeof openApp>>['user']

const tick = (title: string) => screen.getByLabelText(`Select ${title}`)
const game = (world: World, title: string) =>
  world.games.find((game) => game.original.title === title)!
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const dialog = () => within(screen.getByRole('dialog'))
const undo = async (user: User) => user.click(await screen.findByRole('button', { name: 'Undo' }))

/** Opens the vault with Afterglow (Mega Drive) and Alpine Run (Super Nintendo) ticked. */
async function openTwo() {
  const opened = await openApp()
  await screen.findByText(/^42 games/)
  await opened.user.click(tick('Afterglow'))
  await opened.user.click(tick('Alpine Run'))
  return opened
}

async function more(user: User, action: string) {
  await user.click(button('More'))
  await user.click(dialog().getByRole('button', { name: new RegExp(`^${action}`) }))
}

/** Ticks the first `count` games with the keyboard alone. */
async function tickFirst(user: User, count: number) {
  await user.keyboard('{Home}')
  await waitFor(() => expect(document.activeElement).toHaveAttribute('aria-rowindex', '2'))
  await user.keyboard(' ')
  for (let i = 1; i < count; i++) await user.keyboard('{ArrowDown}')
  await waitFor(() =>
    expect(document.activeElement).toHaveAttribute('aria-rowindex', String(count + 1)),
  )
  await user.keyboard('{Shift>} {/Shift}')
  await screen.findByText(`${count} selected`)
}

test('ticking works with the keyboard alone, and the number is announced', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  // The region is there before the first tick. Otherwise its first text would stay silent.
  const regions = screen.getAllByRole('status')
  await tickFirst(user, 4)
  expect(regions).toContain(screen.getByText('4 selected'))
})

test('the box in the header ticks the games in view', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  await user.click(screen.getByLabelText('Select the games in view'))
  const count = app.selected.size
  expect(count).toBeGreaterThan(0)
  await user.click(screen.getByLabelText('Select the games in view'))
  expect(app.selected.size).toBe(0)
})

test('with 5 games ticked and 3 of them hidden the bar says so', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  for (const title of ['Action Squad', 'Afterglow', 'Alpine Run', 'Bitstream', 'Blade Rush']) {
    await user.click(tick(title))
  }
  await user.click(button('Filters'))
  await user.selectOptions(screen.getByLabelText('Region'), 'Japan')
  expect(await screen.findByText('5 selected · 3 hidden')).toBeVisible()
})

test('favourites are marked and taken back', async () => {
  const { user, world } = await openTwo()
  await more(user, 'Mark as favourites')
  expect(await screen.findByText('Favourites changed for 2 games')).toBeVisible()
  expect(game(world, 'Alpine Run').favorite).toBe(true)
  await undo(user)
  await waitFor(() => expect(game(world, 'Alpine Run').favorite).toBe(false))
  // It was one before.
  expect(game(world, 'Afterglow').favorite).toBe(true)
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull())
})

test('games are removed from the favourites and stay in the vault', async () => {
  const { user, world } = await openTwo()
  await more(user, 'Remove from favourites')
  await screen.findByText('Favourites changed for 2 games')
  expect(game(world, 'Afterglow').favorite).toBe(false)
  expect(world.games).toHaveLength(42)
})

test('the tag dialog shows what some games have and changes only what was touched', async () => {
  const { user, world } = await openApp()
  await screen.findByText(/^42 games/)
  // Starter and Travel, and Starter and Co-op.
  await user.click(tick('Alpine Run'))
  await user.click(tick('Arc Drift'))
  await user.click(button('Tag'))
  expect(await dialog().findByLabelText('Starter')).toBePartiallyChecked()
  expect(dialog().getAllByText('1 of 2').length).toBeGreaterThan(0)
  expect(dialog().getByRole('button', { name: 'Apply tags' })).toBeDisabled()

  await user.click(dialog().getByLabelText('Must play'))
  expect(dialog().getByText('Add to all')).toBeVisible()
  await user.click(dialog().getByLabelText('Must play'))
  expect(dialog().getByRole('button', { name: 'Apply tags' })).toBeDisabled()

  await user.click(dialog().getByLabelText('Must play'))
  await user.type(dialog().getByLabelText('New tag'), 'Rainy day{Enter}')
  expect(await screen.findByText('Tags changed for 2 games')).toBeVisible()
  expect(game(world, 'Alpine Run').tags).toEqual(
    expect.arrayContaining(['Travel', 'Must play', 'Rainy day']),
  )
  expect(game(world, 'Alpine Run').tags).not.toContain('Co-op')
  await waitFor(() => expect(railItem('Rainy day')).toHaveTextContent('2'))
})

test('a typed tag that exists in other letters is used as it is', async () => {
  const { user, world } = await openTwo()
  await user.click(button('Tag'))
  await dialog().findByLabelText('Starter')
  await user.type(dialog().getByLabelText('New tag'), 'must PLAY')
  await user.click(dialog().getByRole('button', { name: 'Apply tags' }))
  await screen.findByText('Tags changed for 2 games')
  expect(game(world, 'Afterglow').tags).toContain('Must play')
  expect(world.tags).toHaveLength(4)
})

test('Undo after tagging 50 games gives each game its earlier tags', async () => {
  const { user, world } = await openApp({ games: manyGames(100) })
  await screen.findByText(/^100 games/)
  const before = new Map(world.games.map(({ id, tags }) => [id, tags]))
  await tickFirst(user, 50)
  await user.click(button('Tag'))
  await user.click(await dialog().findByLabelText('Travel'))
  await user.click(dialog().getByRole('button', { name: 'Apply tags' }))
  await screen.findByText('Tags changed for 50 games')
  expect(world.games.filter((game) => game.tags.includes('Travel')).length).toBeGreaterThan(50)
  await undo(user)
  await waitFor(() => {
    for (const { id, tags } of world.games) expect(tags).toEqual(before.get(id))
  })
})

test('the system of several games is changed and taken back', async () => {
  const { user, world } = await openTwo()
  await more(user, 'Change system')
  const change = () => dialog().getByRole('button', { name: 'Change system' })
  expect(change()).toBeDisabled()
  await waitFor(() => expect(dialog().getAllByRole('option').length).toBeGreaterThan(5))
  await user.selectOptions(dialog().getByLabelText('New system'), 'Dreamcast')
  await user.click(change())
  expect(await screen.findByText('System changed for 2 games')).toBeVisible()
  expect(railItem('Dreamcast')).toHaveTextContent('2')
  await undo(user)
  await waitFor(() => expect(game(world, 'Afterglow').system).toBe('megadrive'))
})

test('removing asks first, with the number of games and of their own files', async () => {
  const { user, world, api } = await openTwo()
  const preview = await api.removalPreview([...app.selected])
  await more(user, 'Remove from vault')
  expect(screen.getByRole('dialog', { name: 'Remove 2 games?' })).toBeVisible()
  expect(await dialog().findByText(new RegExp(`^${preview.files} · `))).toBeVisible()
  await user.click(dialog().getByRole('button', { name: 'Cancel' }))
  expect(world.games).toHaveLength(42)

  await more(user, 'Remove from vault')
  await waitFor(() => expect(dialog().getByRole('button', { name: /^Remove/ })).toBeEnabled())
  await user.click(dialog().getByRole('button', { name: /^Remove/ }))
  await screen.findByText(/^40 games/)
  expect(screen.queryByText(/selected/)).toBeNull()
  expect(screen.queryByLabelText('Select Afterglow')).toBeNull()
})

test('removing says that some of the games are hidden', async () => {
  const { user } = await openTwo()
  await user.type(screen.getByRole('searchbox'), 'alpine')
  await screen.findByText('2 selected · 1 hidden')
  await more(user, 'Remove from vault')
  expect(dialog().getByText(/^1 of them is hidden/)).toBeVisible()
})

test('a change that fails leaves the ticks and says why', async () => {
  const { user, api } = await openTwo()
  api.setFavorite = () => Promise.reject({ kind: 'catalog', message: 'the catalog is busy' })
  await more(user, 'Mark as favourites')
  expect(await screen.findByRole('alert')).toHaveTextContent('the catalog is busy')
  expect(screen.getByText('2 selected')).toBeVisible()
  expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull()
})

test('Export selected opens Export with only the 50 ticked games', async () => {
  const { user } = await openApp({ games: manyGames(100) })
  await screen.findByText(/^100 games/)
  await tickFirst(user, 50)
  const ticked = [...app.selected]
  await user.click(button('Export selected'))
  expect(screen.getByRole('heading', { name: 'Export' })).toBeVisible()
  expect(app.place).toEqual({ name: 'export', games: ticked })
  expect(ticked).toHaveLength(50)
})
