import { fireEvent, screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import { openApp, railItem } from '../../open-app'
import { manyGames } from '../../lib/mock'

const rows = () => screen.queryAllByRole('row').slice(1)
const titles = () => rows().map((row) => row.getAttribute('aria-label')!.split(',')[0])
const summary = (text: string | RegExp) => screen.findByText(text)
const search = () => screen.getByRole('searchbox')
const focused = () => rows().find((row) => row.getAttribute('aria-current'))
const row = (title: string) => screen.getByRole('row', { name: new RegExp(`^${title},`) })

async function choose(
  user: Awaited<ReturnType<typeof openApp>>['user'],
  filter: string,
  option: string,
) {
  if (!screen.queryByLabelText(filter))
    await user.click(screen.getByRole('button', { name: /^Filters/ }))
  await user.selectOptions(screen.getByLabelText(filter), option)
}

test('all games are listed by name with their size', async () => {
  await openApp()
  await summary('42 games · 4.01 GB')
  expect(titles().slice(0, 3)).toEqual(['Action Squad', 'Afterglow', 'Alpine Run'])
  expect(screen.getByRole('grid')).toHaveAttribute('aria-rowcount', '43')
})

test('a row is read with title, system and file status', async () => {
  await openApp()
  await summary(/^42 games/)
  expect(row('Blue Meridian')).toHaveAccessibleName(
    'Blue Meridian, PlayStation, Disc missing, Favourite',
  )
})

test('games with one title differ by their version, and by their file name where that is the same', async () => {
  const { user } = await openApp({
    arrange: (world) => {
      const [like, ...others] = world.games.filter((game) => game.system === 'snes')
      const kites = [
        ['kite', 'World, set 1'],
        ['kiteb', 'bootleg of Orbit Kite'],
        ['kitec', null],
        ['kited', null],
      ].map(([base, revision], at) => ({
        ...like!,
        id: 900 + at,
        base: base!,
        original: { title: 'Orbit Kite', genre: 'Puzzle', ...(revision && { revision }) },
      }))
      world.games = [...others, ...kites]
    },
  })
  await user.type(search(), 'orbit kite')
  await summary(/^4 games/)
  const names = rows().map((row) => row.getAttribute('aria-label')!.split(', Super')[0])
  expect(names).toEqual([
    'Orbit Kite, World, set 1',
    'Orbit Kite, bootleg of Orbit Kite',
    'Orbit Kite, kitec.sfc',
    'Orbit Kite, kited.sfc',
  ])
  // A long one is cut off, so the whole text stands in the tooltip.
  const version = within(rows()[1]!).getByText('bootleg of Orbit Kite')
  expect(version).toHaveAttribute('title', 'bootleg of Orbit Kite')
  expect(version.nextElementSibling).toHaveTextContent('Puzzle')
  await user.type(search(), ' bootleg')
  await summary(/^1 game/)
})

test('an arcade game says whether its content, only its name or nothing is in a list', async () => {
  await openApp({
    arrange: (world) => {
      const sets = ['content', 'name', 'none'] as const
      world.games.slice(0, 3).forEach((game, i) => (game.arcadeSet = sets[i]))
      world.games = world.games.slice(0, 3)
      world.games.forEach((game) => Object.assign(game, { status: 'verified', missingDisc: null }))
    },
  })
  await summary(/^3 games/)
  const words = rows().map((row) => row.getAttribute('aria-label')!.split(', ')[2])
  expect(words.sort()).toEqual(['In no list', 'Known by name', 'Verified'])
  expect(screen.getByText('Known by name')).toBeVisible()
})

test('rows show marks and no pictures', async () => {
  await openApp()
  await summary(/^42 games/)
  expect(within(row('Alpine Run')).getByText('SNES')).toBeVisible()
  expect(screen.getByRole('grid').querySelector('img')).toBeNull()
})

test('one system shows genre marks instead of the system', async () => {
  const { user } = await openApp()
  await user.click(railItem('Super Nintendo'))
  await summary('8 games · 22 MB')
  expect(screen.getByRole('columnheader', { name: 'Genre' })).toBeVisible()
  expect(screen.queryByRole('columnheader', { name: 'System' })).toBeNull()
  expect(within(row('Nova Twins')).getByText('Platformer')).toBeVisible()
  expect(within(row('Nova Twins')).queryByText('SNES')).toBeNull()
})

test.each([
  ['Status', 'Missing', ['Blue Meridian', 'Delta Forge IX']],
  [
    'Region',
    'World',
    ['Delta Forge IX', 'Horizon GT', 'Ion Racer', 'Night Courier', 'Star Vale', 'Twin Peak Rally'],
  ],
  [
    'Tag',
    'Co-op',
    ['Arc Drift', 'Glass Harbor', 'Iris Bay', 'Nova Twins', 'Orbit Club', 'Wild River'],
  ],
])('the filter %s = %s narrows the list', async (filter, option, expected) => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await choose(user, filter, option)
  await waitFor(() => expect(titles()).toEqual(expected))
  expect(screen.getByRole('button', { name: 'Filters · 1' })).toBeVisible()
})

test('the filter for missing videos lists exactly the games without one', async () => {
  const { user, world } = await openApp()
  await summary(/^42 games/)
  await choose(user, 'Media', 'Missing video')
  const without = world.games.filter((game) => !game.media.includes('video'))
  await summary(new RegExp(`^${without.length} games`))
})

test('Edited by you lists games with a changed detail', async () => {
  const { user } = await openApp({
    arrange: (world) => (world.games[5]!.edits = { title: 'Last Signal Restored' }),
  })
  await summary(/^42 games/)
  await user.click(screen.getByRole('button', { name: 'Filters' }))
  await user.click(screen.getByLabelText('Edited by you'))
  await summary(/^1 game /)
  expect(titles()).toEqual(['Last Signal Restored'])
})

test('favourites and tags have their own place', async () => {
  const { user } = await openApp()
  await user.click(railItem('Favourites'))
  await summary(/^8 games/)
  await user.click(railItem('Travel'))
  await summary(/^11 games/)
  await user.click(screen.getByRole('button', { name: 'Filters' }))
  expect(screen.queryByLabelText('Tag')).toBeNull()
})

test('search and filters work together', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.type(search(), 'racing')
  await summary(/^12 games/)
  await choose(user, 'Region', 'USA')
  await waitFor(() => expect(titles()).toContain('Drift League'))
  expect(titles()).not.toContain('Arc Drift')
  for (const row of rows()) expect(row).toHaveTextContent('USA')
})

test('Escape clears the search and returns to the game from before', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.click(row('Arc Drift'))
  await user.type(search(), 'tide')
  await summary(/^1 game /)
  await user.keyboard('{Escape}')
  await summary(/^42 games/)
  expect(focused()).toHaveAccessibleName(/^Arc Drift/)
  expect(search()).toHaveValue('')
})

test('an empty result clears the filters and stays in the system', async () => {
  const { user } = await openApp()
  await user.click(railItem('Game Boy'))
  await summary(/^7 games/)
  await choose(user, 'Status', 'Missing')
  await screen.findByText('No matching games')
  await user.click(screen.getByRole('button', { name: 'Clear filters' }))
  await summary(/^7 games/)
  expect(screen.getByRole('heading', { name: 'Game Boy' })).toBeVisible()
})

test('an empty vault offers Import', async () => {
  const { user } = await openApp({ games: [] })
  await screen.findByText('Your vault is empty')
  await user.click(screen.getByRole('button', { name: 'Import games' }))
  expect(screen.getByRole('heading', { name: 'Import' })).toBeVisible()
})

test('a column header sorts, and sorts the other way the second time', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.click(screen.getByRole('button', { name: 'Name' }))
  await waitFor(() => expect(titles()[0]).toBe('Wild River'))
  expect(screen.getByRole('columnheader', { name: 'Name' })).toHaveAttribute(
    'aria-sort',
    'descending',
  )
  await user.click(screen.getByRole('button', { name: 'Size' }))
  await user.click(screen.getByRole('button', { name: 'Size' }))
  await waitFor(() => expect(titles()[0]).toBe('Echo Run'))
})

test('arrows move between games and Space ticks the focused one', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.keyboard('{ArrowDown}')
  await waitFor(() => expect(row('Afterglow')).toHaveFocus())
  await user.keyboard(' ')
  expect(await screen.findByText('1 selected')).toBeVisible()
  expect(row('Afterglow')).toHaveAttribute('aria-selected', 'true')
  await user.keyboard('{ArrowUp}')
  await waitFor(() => expect(row('Action Squad')).toHaveFocus())
  expect(await screen.findByRole('heading', { name: 'Action Squad' })).toBeVisible()
})

test('Shift ticks every game in between', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.keyboard('{Shift>}')
  await user.click(screen.getByLabelText('Select Arc Drift'))
  await user.keyboard('{/Shift}')
  expect(await screen.findByText('4 selected')).toBeVisible()
})

test('ticked games stay ticked behind a filter, and the bar says so', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.click(screen.getByLabelText('Select Alpine Run'))
  await user.type(search(), 'alpine')
  expect(await screen.findByText('2 selected · 1 hidden')).toBeVisible()
  expect(screen.getByRole('button', { name: 'Export · 2' })).toBeVisible()
})

test('Select all ticks every matching game', async () => {
  const { user } = await openApp()
  await user.click(railItem('PlayStation'))
  await summary(/^10 games/)
  await user.click(screen.getByRole('button', { name: 'Select all 10' }))
  expect(await screen.findByText('10 selected')).toBeVisible()
})

test('coming back from another place keeps search and focus', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.type(search(), 'rally')
  await summary(/^2 games/)
  await user.click(row('Twin Peak Rally'))
  await user.click(screen.getByRole('button', { name: 'Import' }))
  await user.click(screen.getByRole('button', { name: 'Back to vault' }))
  await summary(/^2 games/)
  expect(search()).toHaveValue('rally')
  expect(focused()).toHaveAccessibleName(/^Twin Peak Rally/)
})

test('a changed title keeps the focus on the same game', async () => {
  const { user, api, world } = await openApp()
  await summary(/^42 games/)
  await user.click(row('Afterglow'))
  const { id } = world.games.find((game) => game.original.title === 'Afterglow')!
  await api.saveDetails(id, { set: { title: 'Bay of Glow' }, revert: [] })
  await waitFor(() => expect(focused()).toHaveAccessibleName(/^Bay of Glow/))
})

test('100,000 games draw only the rows in view and load only their pages', async () => {
  const asked: number[] = []
  await openApp({
    games: manyGames(100_000),
    arrange: (_, api) => {
      const { listGames } = api
      api.listGames = (query, offset, limit) => {
        asked.push(offset)
        return listGames(query, offset, limit)
      }
    },
  })
  await summary(/^100,000 games/)
  expect(rows().length).toBeLessThan(40)
  const scroller = document.querySelector('.scroller')!
  scroller.scrollTop = 54 * 50_000
  await fireEvent.scroll(scroller)
  await waitFor(() => expect(rows()[0]).toHaveAttribute('aria-rowindex', String(50_000 - 12 + 2)))
  expect(new Set(asked).size).toBeLessThan(5)
})

test('End goes to the last of many games', async () => {
  const { user } = await openApp({ games: manyGames(1_000) })
  await summary(/^1,000 games/)
  await user.keyboard('{End}')
  await waitFor(() => expect(document.activeElement).toHaveAttribute('aria-rowindex', '1001'))
  expect(focused()).toHaveFocus()
})

test.each(['inspector', 'grid'])(
  'a linked game is opened in the view %s, whatever hid it before',
  async (layout) => {
    localStorage.setItem('layout', layout)
    const { user, world } = await openApp()
    await screen.findByText(/^42 games/)
    await user.type(screen.getByRole('searchbox'), 'racing')
    await screen.findByText(/^12 games/)
    const game = world.games.find((game) => game.original.title === 'Wild River')!
    app.go({ name: 'attention' })
    app.openGame(game.id)
    await screen.findByText(/^42 games/)
    expect(screen.getByRole('searchbox')).toHaveValue('')
    const details = await screen.findByRole('complementary', { name: 'Game details' })
    expect(await within(details).findByRole('heading', { name: 'Wild River' })).toBeVisible()
  },
)

test('ticked games that a restored backup does not have are forgotten', async () => {
  const { user, api, world } = await openApp()
  await user.click(await screen.findByLabelText('Select Afterglow'))
  await user.click(screen.getByLabelText('Select Alpine Run'))
  world.games = world.games.filter((game) => game.original.title !== 'Afterglow')
  await app.setVault(await api.restoreBackup('/Volumes/Archive/Retro Vault', 'b1'))
  expect(await screen.findByText('1 selected')).toBeVisible()
  expect(screen.getByRole('button', { name: 'Export · 1' })).toBeVisible()
})

describe('a tag', () => {
  async function manage(tag: string) {
    const opened = await openApp()
    await opened.user.click(railItem(tag))
    await opened.user.click(await screen.findByRole('button', { name: `Manage the tag ${tag}` }))
    return opened
  }

  test('gets another name and stays open', async () => {
    const { user } = await manage('Travel')
    const rename = screen.getByRole('button', { name: 'Rename' })
    expect(rename).toBeDisabled()
    await user.clear(screen.getByLabelText('Name'))
    await user.type(screen.getByLabelText('Name'), 'Holiday')
    await user.click(rename)
    expect(await screen.findByRole('heading', { name: 'Holiday' })).toBeVisible()
    expect(railItem('Holiday')).toBeVisible()
  })

  test('with the name of another one becomes one with it, after saying so', async () => {
    const { user, world } = await manage('Travel')
    await user.clear(screen.getByLabelText('Name'))
    await user.type(screen.getByLabelText('Name'), 'Starter')
    expect(screen.getByText(/^There is already a tag Starter/)).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Rename' }))
    expect(await screen.findByRole('heading', { name: 'Starter' })).toBeVisible()
    expect(world.tags.map((tag) => tag.name)).not.toContain('Travel')
  })

  test('is deleted without its games, and comes back with Undo', async () => {
    const { user } = await manage('Travel')
    await user.click(screen.getByRole('button', { name: 'Delete tag' }))
    expect(await screen.findByText(/^42 games/)).toBeVisible()
    await waitFor(() => expect(screen.queryByRole('button', { name: /^Travel/ })).toBeNull())
    await user.click(await screen.findByRole('button', { name: 'Undo' }))
    await waitFor(() => expect(railItem('Travel')).toBeVisible())
  })
})

test('what was typed just before another list opens is not searched there', async () => {
  await openApp()
  await summary(/^42 games/)
  await fireEvent.input(search(), { target: { value: 'tide' } })
  await fireEvent.click(railItem('Super Nintendo'))
  await summary(/^8 games/)
  await new Promise((done) => setTimeout(done, 200))
  expect(await summary(/^8 games/)).toBeVisible()
  expect(search()).toHaveValue('')
})

test('Shift after sorting ticks no range from the order before', async () => {
  const { user } = await openApp()
  await summary(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.click(screen.getByRole('button', { name: 'Region' }))
  await waitFor(() => expect(titles()[1]).not.toBe('Afterglow'))
  await user.keyboard('{Shift>}')
  await user.click(screen.getByLabelText(`Select ${titles()[8]}`))
  await user.keyboard('{/Shift}')
  expect(await screen.findByText('2 selected')).toBeVisible()
})

test('clearing a search draws the rows in view, also far from the focused game', async () => {
  const { user } = await openApp({ games: manyGames(1_000) })
  await summary(/^1,000 games/)
  await user.keyboard('{End}')
  await waitFor(() => expect(document.activeElement).toHaveAttribute('aria-rowindex', '1001'))
  const scroller = document.querySelector('.scroller')!
  scroller.scrollTop = 0
  await fireEvent.scroll(scroller)
  await waitFor(() => expect(titles()[0]).toBe('Action Squad'))
  await user.type(search(), 'tide')
  await waitFor(() => expect(titles()[0]).toBe('Tidepool'))
  await user.clear(search())
  await summary(/^1,000 games/)
  await waitFor(() => expect(titles()[0]).toBe('Action Squad'))
})
