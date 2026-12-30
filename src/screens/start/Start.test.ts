import { cleanup, screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import { app } from '../../lib/app.svelte'
import type { World } from '../../lib/mock'
import type { Backup, VaultState } from '../../lib/types'
import { openApp, railItem } from '../../open-app'

const place = { name: 'Retro Vault', path: '/Volumes/Archive/Retro Vault' }
const offline: VaultState = { state: 'drive_offline', volume: 'Archive', ...place }
const backups: Backup[] = [
  {
    id: 'new',
    madeAt: '2026-12-30T10:12:00Z',
    games: 42,
    later: { changes: 3, games: 12, pictures: 40, systemFiles: 0 },
    beforeRestore: false,
  },
  { id: 'old', madeAt: '2026-12-28T10:12:00Z', games: 41, later: null, beforeRestore: false },
  {
    id: 'undo',
    madeAt: '2026-12-27T10:12:00Z',
    games: 40,
    later: { changes: 0, games: 0, pictures: 0, systemFiles: 0 },
    beforeRestore: true,
  },
]
const damaged = (backups: Backup[]): VaultState => ({ state: 'catalog_damaged', ...place, backups })

async function open(vault: VaultState, arrange?: (world: World, api: Api) => void) {
  const opened = await openApp({
    arrange: (world, api) => {
      world.vault = vault
      arrange?.(world, api)
    },
  })
  await screen.findByRole('heading', { level: 2 })
  return opened
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const theGames = () => screen.findByText(/^42 games/)

test('the first opening leads to Import', async () => {
  const { user } = await open({ state: 'none' })
  await user.click(button(/^Import my games/))
  expect(screen.getByRole('heading', { name: 'Import' })).toBeVisible()
})

test('the first opening opens a vault that exists', async () => {
  const { user, world } = await open({ state: 'none' })
  world.picks = ['/Games/Old Vault']
  await user.click(button(/^Open a vault/))
  await theGames()
  expect(world.vault).toMatchObject({ vault: { path: '/Games/Old Vault' } })
})

test('cancelling the folder dialog changes nothing', async () => {
  const { user, world } = await open({ state: 'none' })
  world.picks = [null]
  await user.click(button(/^Open a vault/))
  expect(await screen.findByText('Bring your games together')).toBeVisible()
  expect(screen.queryByRole('alert')).toBeNull()
})

test('a folder without a vault is named as the problem', async () => {
  const { user } = await open({ state: 'none' }, (_, api) => {
    api.openVault = () => Promise.reject({ kind: 'vault_missing', message: '/Games/Empty' })
  })
  await user.click(button(/^Open a vault/))
  expect(await screen.findByRole('alert')).toHaveTextContent('There is no vault in this folder')
})

test('a new empty vault offers Import and another vault', async () => {
  const { user } = await open({ state: 'none' })
  await user.click(button('Create an empty vault'))
  expect(await screen.findByText('Your vault is empty')).toBeVisible()
  expect(button('Import games')).toBeVisible()
  await user.click(button('Open another vault'))
  await user.click(await screen.findByRole('button', { name: /^Second Vault/ }))
  await waitFor(() => expect(screen.getByRole('banner')).toHaveTextContent('Second Vault'))
})

test('an offline drive is named, no game counts as missing, and Retry works', async () => {
  let connected = false
  const { user } = await open(offline, (_, api) => {
    const { openVault } = api
    api.openVault = async (path) => (connected ? openVault(path) : offline)
  })
  expect(await screen.findByRole('alert')).toHaveTextContent('Reconnect Archive')
  expect(screen.getByText(place.path)).toBeVisible()
  expect(screen.queryByText('Missing')).toBeNull()
  expect(screen.queryByRole('grid')).toBeNull()

  await user.click(button('Retry'))
  expect(await screen.findByText('The drive is still not connected.')).toBeVisible()
  connected = true
  await user.click(button('Retry'))
  await theGames()
})

test('a drive that goes away and comes back returns to the same games and ticks', async () => {
  const { user, world } = await openApp()
  await user.click(railItem('Game Boy'))
  await screen.findByText(/^7 games/)
  await user.click(screen.getByLabelText('Select Boulder Bay'))
  const opened = world.vault
  world.emit('vault', offline)
  expect(await screen.findByText('Drive offline')).toBeVisible()
  world.emit('vault', opened)
  await screen.findByText(/^7 games/)
  expect(screen.getByText('1 selected')).toBeVisible()
})

test('a moved vault is located, and another vault is refused', async () => {
  const { user, world } = await open({ state: 'folder_moved', ...place })
  expect(await screen.findByRole('alert')).toHaveTextContent('Folder moved')
  world.picks = ['/Games/Other', '/Games/Retro Vault']
  await user.click(button(/^Locate the whole vault/))
  expect(await screen.findByText('This is a different vault.')).toBeVisible()
  expect(world.vault.state).toBe('folder_moved')
  await user.click(button(/^Locate the whole vault/))
  await theGames()
  expect(screen.queryByText('This is a different vault.')).toBeNull()
})

test('a damaged catalog shows its backups and opens after a confirmed restore', async () => {
  const restored: string[] = []
  const { user } = await open(damaged(backups), (_, api) => {
    const { restoreBackup } = api
    api.restoreBackup = (path, id) => {
      restored.push(id)
      return restoreBackup(path, id)
    }
  })
  expect(
    await screen.findByText('42 games · 3 later changes, 12 games and 40 media files not in it'),
  ).toBeVisible()
  expect(screen.getByText('41 games · later changes unknown')).toBeVisible()
  const undo = 'Before a restore · 40 games · nothing added or edited since'
  expect(screen.getByText(undo)).toBeVisible()

  await user.click(button(/^30 Dec 2026/))
  const dialog = within(screen.getByRole('dialog', { name: 'Restore this backup?' }))
  expect(dialog.getByText(/^30 Dec 2026/)).toBeVisible()
  const loss =
    /^3 later edits and answers will be lost\. Added since .*: 12 games and 40 media files\./
  expect(dialog.getByText(loss)).toBeVisible()
  await user.click(dialog.getByRole('button', { name: 'Cancel' }))
  expect(restored).toEqual([])

  await user.click(button(/^30 Dec 2026/))
  await user.click(button('Restore backup'))
  await theGames()
  expect(restored).toEqual(['new'])
})

test('without a backup nothing promises that a scan brings edits back', async () => {
  const { user } = await open(damaged([]))
  const alert = await screen.findByRole('alert')
  expect(alert).toHaveTextContent('No usable backup')
  expect(alert).toHaveTextContent('Adding the games again does not bring them back.')
  expect(screen.queryByRole('button', { name: /restore|scan/i })).toBeNull()
  await user.click(button(/^Locate a full backup/))
  await theGames()
})

test('a newer vault asks for an update and stays closed', async () => {
  const changed = vi.fn()
  await open({ state: 'newer_vault', ...place, schema: 7 }, (_, api) => {
    api.openVault = api.restoreBackup = api.createVault = changed
  })
  const alert = await screen.findByRole('alert')
  expect(alert).toHaveTextContent('Update Retro Vault Sync before opening Retro Vault')
  expect(alert).toHaveTextContent('version 7')
  expect(screen.queryByRole('button', { name: 'Retry' })).toBeNull()
  expect(changed).not.toHaveBeenCalled()
})

test('a vault in use can be tried again', async () => {
  const { user } = await open({ state: 'already_open', ...place })
  expect(await screen.findByRole('alert')).toHaveTextContent('Vault in use')
  await user.click(button('Retry'))
  await theGames()
})

test('a vault opens with the games that were shown last', async () => {
  const { user } = await openApp()
  await user.click(railItem('Game Boy'))
  await screen.findByText(/^7 games/)
  cleanup()
  await openApp()
  expect(await screen.findByText(/^7 games/)).toBeVisible()
  expect(screen.getByRole('heading', { name: 'Game Boy' })).toBeVisible()
})

test('last shown games that are gone open all games', async () => {
  localStorage.setItem(
    `games:vault-${place.path}`,
    JSON.stringify({ kind: 'system', system: 'dreamcast' }),
  )
  await openApp()
  await theGames()
})

test('another vault starts without the ticks of the first', async () => {
  const { user } = await openApp()
  await theGames()
  await user.click(screen.getByLabelText('Select Afterglow'))
  app.go({ name: 'start' })
  await user.click(await screen.findByRole('button', { name: /^Second Vault/ }))
  await theGames()
  expect(screen.queryByText('1 selected')).toBeNull()
})
