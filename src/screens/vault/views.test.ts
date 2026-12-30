import { cleanup, fireEvent, screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import { manyGames, type World } from '../../lib/mock'
import { openApp, railItem } from '../../open-app'

const rows = () => screen.queryAllByRole('row').slice(1)
const titles = () => rows().map((row) => row.getAttribute('aria-label')!.split(',')[0])
const row = (title: string) => screen.getByRole('row', { name: new RegExp(`^${title},`) })
const focused = () => rows().find((row) => row.getAttribute('aria-current'))
const view = (name: string) => screen.getByRole('button', { name })

async function openGrid(arrange?: (world: World, api: Api) => void) {
  localStorage.setItem('layout', 'grid')
  const opened = await openApp({ arrange })
  await screen.findByText(/^42 games/)
  return opened
}

test('another view keeps the search, the filter, the ticks and the focused game', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  await user.type(screen.getByRole('searchbox'), 'racing')
  await screen.findByText(/^12 games/)
  await user.click(screen.getByRole('button', { name: 'Filters' }))
  await user.selectOptions(screen.getByLabelText('Region'), 'USA')
  await waitFor(() => expect(titles()).not.toContain('Arc Drift'))
  const before = titles()
  await user.click(within(rows()[0]!).getByRole('checkbox'))
  await user.click(within(rows()[2]!).getByRole('checkbox'))
  await user.click(rows()[1]!)

  for (const name of ['Bottom panel', 'Wide grid', 'Inspector']) {
    await user.click(view(name))
    expect(view(name)).toHaveAttribute('aria-pressed', 'true')
    expect(titles()).toEqual(before)
    expect(screen.getByRole('searchbox')).toHaveValue('racing')
    expect(screen.getByLabelText('Region')).toHaveDisplayValue('USA')
    expect(screen.getByText('2 selected')).toBeVisible()
    expect(focused()).toBe(rows()[1])
  }
})

// A test has no layout. The narrow window takes this height for the list.
test('with the details under it the list keeps room for ten games, or for fewer', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  const room = () => screen.getByRole('grid').style.getPropertyValue('--page')
  expect(room()).toBe('576px')
  await user.type(screen.getByRole('searchbox'), 'alpine')
  await waitFor(() => expect(room()).toBe('90px'))
})

test('the chosen view is there again after a restart', async () => {
  const { user } = await openApp()
  await user.click(view('Bottom panel'))
  expect(localStorage.getItem('layout')).toBe('panel')
  cleanup()
  await openApp()
  expect(view('Bottom panel')).toHaveAttribute('aria-pressed', 'true')
})

test('the filter for missing videos lists the games whose video mark is outlined', async () => {
  const { user } = await openGrid()
  const outlined = rows()
    .filter((row) => within(row).queryByRole('button', { name: /^Video missing/ }))
    .map((row) => row.getAttribute('aria-label'))
  await user.click(screen.getByRole('button', { name: 'Filters' }))
  await user.selectOptions(screen.getByLabelText('Media'), 'Missing video')
  await waitFor(() => expect(rows().length).toBeLessThan(20))
  const listed = rows().map((row) => row.getAttribute('aria-label'))
  // Only the rows in view are drawn, so the list goes on after the first ones.
  expect(listed.slice(0, outlined.length)).toEqual(outlined)
  for (const row of rows()) {
    expect(within(row).getByRole('button', { name: /^Video missing/ })).not.toHaveClass('present')
  }
})

test('every mark gives its name and state, in a fixed order', async () => {
  await openGrid()
  const marks = (title: string) =>
    within(row(title))
      .getAllByRole('button')
      .map((mark) => mark.getAttribute('aria-label'))
  expect(marks('Blue Meridian')).toEqual([
    'Cover present · Blue Meridian',
    'Disc art present · Blue Meridian',
    'Screenshot present · Blue Meridian',
    'Video present · Blue Meridian',
    'Manual missing · Blue Meridian',
  ])
  expect(marks('Alpine Run')[1]).toBe('Cart art present · Alpine Run')
})

test('the grid draws no picture and asks for none', async () => {
  const asked = vi.fn(() => '')
  await openGrid((_, api) => (api.pictureUrl = asked))
  expect(within(rows()[0]!).getAllByRole('button')).toHaveLength(5)
  expect(asked).not.toHaveBeenCalled()
  expect(document.querySelector('.table :is(img, video)')).toBeNull()
})

test('a mark opens the details with that kind of media, and Escape returns to the mark', async () => {
  const { user } = await openGrid()
  expect(screen.queryByRole('complementary')).toBeNull()
  const mark = within(row('Alpine Run')).getByRole('button', { name: /^Video missing/ })
  await user.click(mark)
  const dialog = screen.getByRole('dialog', { name: 'Game details' })
  expect(await within(dialog).findByRole('heading', { name: 'Alpine Run' })).toBeVisible()
  expect(within(dialog).getByText('Video')).toBeVisible()
  expect(focused()).toBe(row('Alpine Run'))
  await fireEvent.keyDown(dialog, { key: 'Escape' })
  expect(screen.queryByRole('dialog')).toBeNull()
})

test('the keyboard alone reaches the marks and opens details from the grid', async () => {
  const { user } = await openGrid()
  await user.keyboard('{ArrowDown}')
  await waitFor(() => expect(row('Afterglow')).toHaveFocus())
  await user.tab()
  expect(document.activeElement).toHaveAccessibleName('Cover present · Afterglow')
  await user.keyboard('{ArrowDown}')
  await waitFor(() => expect(row('Alpine Run')).toHaveFocus())
  await user.keyboard('{Enter}')
  expect(screen.getByRole('dialog', { name: 'Game details' })).toBeVisible()
})

test('one system in the wide grid has a genre column and no system column', async () => {
  const { user } = await openGrid()
  await user.click(railItem('PlayStation'))
  await screen.findByText(/^10 games/)
  const heads = screen.getAllByRole('columnheader').map((head) => head.textContent!.trim())
  expect(heads).toEqual(['', 'Genre', 'Name', 'Region', 'Size', 'Status', 'Media'])
})

test.each(['inspector', 'panel', 'grid'])(
  'with 100,000 games the view %s draws only the rows in view',
  async (layout) => {
    localStorage.setItem('layout', layout)
    await openApp({ games: manyGames(100_000) })
    await screen.findByText(/^100,000 games/)
    expect(rows().length).toBeLessThan(40)
  },
)
