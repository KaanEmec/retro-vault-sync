import { fireEvent, render, screen, waitFor } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import type { MockInstance } from 'vitest'
import App from './App.svelte'
import { useApi } from './lib/api'
import { app } from './lib/app.svelte'
import { createMock } from './lib/mock'
import { openApp, railItem } from './open-app'

test('the rail leads to every place', async () => {
  const { user } = await openApp()
  for (const place of ['Needs attention', 'System files', 'Activity', 'Settings']) {
    await user.click(railItem(place))
    expect(screen.getByRole('heading', { name: place, level: 2 })).toBeVisible()
    expect(railItem(place)).toHaveAttribute('aria-current', 'page')
  }
  await user.click(railItem('All games'))
  expect(await screen.findByText(/^42 games/)).toBeVisible()
})

test('the window says that it is loading until the vault is there', async () => {
  const { api } = createMock()
  let answer = () => {}
  const open = api.openLastVault
  api.openLastVault = () => new Promise((resolve) => (answer = () => resolve(open())))
  useApi(api)
  render(App)
  await waitFor(() => expect(screen.getByText('Loading')).not.toHaveClass('sr-only'))
  expect(screen.getByRole('status')).toHaveTextContent('Loading')
  answer()
  expect(await screen.findByText(/^42 games/)).toBeVisible()
  expect(screen.queryByText('Loading')).toBeNull()
})

test('a list that failed to load is loaded again', async () => {
  const refused = { kind: 'catalog', message: 'busy' }
  let failing: MockInstance
  const { user, api } = await openApp({
    arrange: (_, api) => (failing = vi.spyOn(api, 'listGames').mockRejectedValue(refused)),
  })
  const retry = async () => {
    const button = await screen.findByRole('button', { name: 'Try again' })
    failing.mockRestore()
    await user.click(button)
  }
  await retry()
  expect(await screen.findByText(/^42 games/)).toBeVisible()
  expect(screen.queryByRole('alert')).toBeNull()

  for (const [command, name, shown] of [
    ['systemFiles', 'system-files', '9 entries'],
    ['attention', 'attention', 'scph5502.bin'],
    ['operations', 'activity', 'Reports'],
  ] as const) {
    failing = vi.spyOn(api, command).mockRejectedValue(refused)
    app.go({ name })
    await retry()
    expect(await screen.findByText(shown)).toBeVisible()
  }
})

test('an error that nothing can load again has no such button', async () => {
  await openApp()
  app.fail({ kind: 'io', message: 'denied' })
  expect(await screen.findByRole('alert')).toBeVisible()
  expect(screen.queryByRole('button', { name: 'Try again' })).toBeNull()
})

test('game lists stay above the system filters and open a dedicated workspace', async () => {
  const { user } = await openApp()
  const lists = railItem('Game lists')
  const systems = screen.getByRole('heading', { name: 'Systems' })
  const tags = screen.getByRole('heading', { name: 'Tags' })
  expect(lists.compareDocumentPosition(systems)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
  expect(systems.compareDocumentPosition(tags)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
  await user.click(lists)
  expect(lists).toHaveAttribute('aria-current', 'page')
  expect(systems).not.toBeInTheDocument()
  expect(await screen.findByRole('button', { name: 'New list' })).toBeVisible()
  await user.click(railItem('All games'))
  expect(screen.getByRole('heading', { name: 'Systems' })).toBeVisible()
})

test('the keyboard alone reaches the places and opens one', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  const reached = new Set<string>()
  for (let i = 0; i < 40; i++) {
    await user.tab()
    reached.add(document.activeElement?.textContent?.trim() ?? '')
  }
  for (const name of ['Import', 'Export', 'Filters']) expect(reached).toContain(name)
  railItem('Settings').focus()
  await user.keyboard('{Enter}')
  expect(screen.getByRole('heading', { name: 'Settings', level: 2 })).toBeVisible()
})

test('slash goes to the search, and is typed inside it', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  await user.keyboard('/')
  expect(screen.getByRole('searchbox')).toHaveFocus()
  expect(screen.getByRole('searchbox')).toHaveValue('')
  await user.keyboard('a/b')
  expect(screen.getByRole('searchbox')).toHaveValue('a/b')
})

test('the strip follows a copy while another place is open', async () => {
  const { user, api, world } = await openApp()
  world.tick = 40
  const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  await api.startImport(plan.scanId, plan.choices)
  await user.click(railItem('Settings'))
  const bar = await screen.findByRole('progressbar', { name: 'Importing from OLD CARD' })
  const before = Number(bar.getAttribute('aria-valuenow'))
  await waitFor(() => expect(Number(bar.getAttribute('aria-valuenow'))).toBeGreaterThan(before))
  expect(screen.getByRole('heading', { name: 'Settings', level: 2 })).toBeVisible()
  await user.click(screen.getByRole('button', { name: 'Stop' }))
  expect(await screen.findByText('Copy stopped · OLD CARD')).toBeVisible()
})

test('a stopped copy shows when a vault opens, also while the last lookup is still read', async () => {
  const { user, api, world } = await openApp()
  world.tick = 40
  const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  await api.startImport(plan.scanId, plan.choices)
  await user.click(await screen.findByRole('button', { name: 'Stop' }))
  await screen.findByText('Copy stopped · OLD CARD')
  api.lookupStatus = () => new Promise(() => {})
  app.operation = null
  await waitFor(() => expect(screen.queryByText('Copy stopped · OLD CARD')).toBeNull())
  void app.setVault(await api.openLastVault())
  expect(await screen.findByText('Copy stopped · OLD CARD')).toBeVisible()
})

test('new games appear in the rail when an import is done', async () => {
  const { api } = await openApp()
  const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  await api.startImport(plan.scanId, plan.choices)
  await waitFor(() => expect(railItem('All games')).toHaveTextContent('45'))
  expect(screen.queryByRole('progressbar')).toBeNull()
})

test('without a vault the first opening is shown', async () => {
  await openApp({ arrange: (world) => (world.vault = { state: 'none' }) })
  expect(await screen.findByText('Bring your games together')).toBeVisible()
  expect(screen.queryByRole('navigation')).toBeNull()
  expect(await screen.findByText(/^Version \d/)).toBeVisible()
})

test('a last vault that fails to open leaves a way to another one', async () => {
  const { user, world } = await openApp({
    arrange: (world, api) => {
      world.vault = { state: 'none' }
      api.openLastVault = () => Promise.reject({ kind: 'io', message: 'library.sqlite: read-only' })
    },
  })
  expect(await screen.findByRole('alert')).toHaveTextContent('library.sqlite: read-only')
  world.picks = ['/Volumes/External/Second Vault']
  await user.click(await screen.findByRole('button', { name: /^Open a vault/ }))
  expect(await screen.findByText(/^42 games/)).toBeVisible()
  expect(screen.queryByRole('alert')).toBeNull()
})

test('a stopped copy stays with its vault', async () => {
  const { user, api, world } = await openApp()
  world.tick = 40
  const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  await api.startImport(plan.scanId, plan.choices)
  await user.click(await screen.findByRole('button', { name: 'Stop' }))
  expect(await screen.findByText('Copy stopped · OLD CARD')).toBeVisible()
  world.reports = []
  const path = '/Games/Other'
  world.vault = { state: 'open', vault: { id: 'other', name: 'Other', path, volume: '' } }
  world.emit('vault', world.vault)
  await waitFor(() => expect(screen.queryByText('Copy stopped · OLD CARD')).toBeNull())
  expect(screen.getByRole('button', { name: 'Import' })).toBeVisible()
})

test('a vault that comes back and cannot be read says why', async () => {
  const { api, world } = await openApp()
  const opened = world.vault
  const place = { name: 'Retro Vault', path: '/Volumes/Archive/Retro Vault', volume: 'Archive' }
  world.emit('vault', { state: 'drive_offline', ...place })
  await screen.findByText('Drive offline')
  api.librarySummary = () => Promise.reject({ kind: 'catalog', message: 'the catalog is busy' })
  world.emit('vault', opened)
  expect(await screen.findByText('the catalog is busy')).toBeVisible()
})

test('a failing command is shown with its reason and can be closed', async () => {
  const { user } = await openApp({
    arrange: (_, api) => {
      api.gameDetails = () => Promise.reject({ kind: 'io', message: 'games/x.sfc: denied' })
    },
  })
  const alert = await screen.findByRole('alert')
  expect(alert).toHaveTextContent('A file could not be read or written')
  expect(alert).toHaveTextContent('games/x.sfc: denied')
  await user.click(screen.getByRole('button', { name: 'Close' }))
  expect(screen.queryByRole('alert')).toBeNull()
})

test('the chosen appearance is kept for the next start', async () => {
  const { user } = await openApp()
  await user.click(screen.getByRole('button', { name: 'Switch appearance' }))
  expect(document.documentElement).toHaveAttribute('data-theme', 'dark')
  await user.click(screen.getByRole('button', { name: 'Switch appearance' }))
  expect(document.documentElement).toHaveAttribute('data-theme', 'light')
  expect(localStorage.getItem('theme')).toBe('light')
})

test('Escape closes the navigation of a narrow window before it clears a search', async () => {
  const { user } = await openApp()
  await screen.findByText(/^42 games/)
  await user.type(screen.getByRole('searchbox'), 'tide')
  await screen.findByText(/^1 game /)
  const toggle = screen.getByRole('button', { name: 'Navigation' })
  await user.click(toggle)
  expect(toggle).toHaveAttribute('aria-expanded', 'true')
  await fireEvent.keyDown(toggle, { key: 'Escape' })
  expect(toggle).toHaveAttribute('aria-expanded', 'false')
  expect(screen.getByRole('searchbox')).toHaveValue('tide')
})

test('the window says that it loads until the engine answers', async () => {
  const { api } = createMock()
  api.openLastVault = () => new Promise(() => {})
  useApi(api)
  render(App)
  expect(screen.getByRole('status')).toHaveTextContent('Loading')
  await userEvent.keyboard('/')
})
