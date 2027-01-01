import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import { openApp, railItem } from '../../open-app'

type Arrange = NonNullable<Parameters<typeof openApp>[0]>['arrange']

async function openSettings(arrange?: Arrange) {
  const app = await openApp({ arrange })
  await app.user.click(railItem('Settings'))
  await screen.findByText('86 GB')
  return app
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const row = (title: string) => button(new RegExp(`^${title}`))
const dialog = () => screen.getByRole('dialog')
const noDialog = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())

test('the settings shortcuts move keyboard focus to their section', async () => {
  const { user } = await openSettings()
  for (const name of ['Game databases', 'Online sources', 'Maintenance', 'Appearance', 'Vault']) {
    const heading = screen.getByRole('heading', { name })
    heading.scrollIntoView = vi.fn()
    await user.click(button(name))
    expect(heading).toHaveFocus()
    expect(heading.scrollIntoView).toHaveBeenCalled()
  }
})

test('the vault shows its place, size, free space, latest backup and what it protects', async () => {
  const { api, user } = await openSettings()
  const storage = await api.vaultStorage()
  expect(screen.getByText('Retro Vault · /Volumes/Archive/Retro Vault')).toBeVisible()
  expect(screen.getByText('Vault size').nextElementSibling).toHaveTextContent(/[KMG]B$/)
  expect(storage.backups.length).toBeGreaterThan(0)
  expect(screen.getByText('Last catalog backup').nextElementSibling).toHaveTextContent(/2026/)
  expect(screen.getByText('Catalog backups protect your edits')).toBeVisible()
  expect(screen.getByText(/separately to protect ROMs, BIOS files and media/)).toBeVisible()
  await user.click(row('Move or back up the vault'))
  expect(dialog()).toHaveTextContent('Close the app. Copy /Volumes/Archive/Retro Vault')
})

test('the folder of the vault can be shown', async () => {
  const shown: string[] = []
  const { user } = await openSettings((_, api) => {
    api.showFolder = async (path) => void shown.push(path)
  })
  await user.click(row('Show folder'))
  expect(shown).toEqual(['/Volumes/Archive/Retro Vault'])
})

test('another vault is chosen on the start screen', async () => {
  const { user, world } = await openSettings()
  await user.click(button('Open another vault'))
  world.picks = ['/Volumes/External/Second Vault']
  await user.click(row('Open a vault'))
  await waitFor(() => expect(screen.queryByRole('button', { name: /^Open a vault/ })).toBeNull())
  await user.click(railItem('Settings'))
  expect(await screen.findByText('Second Vault · /Volumes/External/Second Vault')).toBeVisible()
})

test('restoring a backup asks which one and then once more before it changes anything', async () => {
  const restored: string[] = []
  const { user } = await openSettings((_, api) => {
    const restore = api.restoreBackup
    api.restoreBackup = (path, id) => {
      restored.push(id)
      return restore(path, id)
    }
  })
  await user.click(row('Restore catalog backup'))
  await user.click(within(dialog()).getByRole('button', { name: /42 games/ }))
  expect(dialog()).toHaveTextContent('cannot bring back missing game or media files')
  await user.click(button('Cancel'))
  expect(restored).toEqual([])
  await user.click(row('Restore catalog backup'))
  await user.click(within(dialog()).getByRole('button', { name: /41 games/ }))
  const { opened } = app
  await user.click(button('Restore backup'))
  await noDialog()
  expect(restored).toEqual(['b1'])
  expect(app.opened, 'what could be undone in the replaced catalog').not.toBe(opened)
})

test('rebuilding asks first, shows progress and changes no game', async () => {
  const { user, api, world } = await openSettings()
  const before = JSON.stringify(world.games)
  world.tick = 30
  await user.click(row('Rebuild search and thumbnails'))
  expect(dialog()).toHaveTextContent('No files or personal edits will change.')
  await user.click(button('Rebuild'))
  expect(
    screen.getByRole('progressbar', { name: 'Rebuilding search and thumbnails' }),
  ).toBeVisible()
  expect(await screen.findByText('Search and thumbnails rebuilt')).toBeVisible()
  await noDialog()
  expect(JSON.stringify(world.games)).toBe(before)
  expect((await api.librarySummary()).games).toBe(42)
})

test('game details are saved as JSON where the person chooses', async () => {
  const saved: string[] = []
  const { user, world } = await openSettings((_, api) => {
    api.exportJson = async (path) => void saved.push(path)
  })
  await user.click(row('Save game details'))
  expect(dialog()).toHaveTextContent('without ROMs, media or system files')
  world.picks = [null]
  await user.click(button('Save file'))
  expect(saved).toEqual([])
  await user.click(row('Save game details'))
  await user.click(button('Save file'))
  expect(await screen.findByText('Game details saved')).toBeVisible()
  expect(saved).toEqual(['/Games/retro-vault.json'])
})

test('about names the version, licences, reference data and logs', async () => {
  let logs = 0
  const { user } = await openSettings((_, api) => {
    api.showLogs = async () => void logs++
  })
  await user.click(row('About and logs'))
  expect(await within(dialog()).findByText('Version 0.1.0')).toBeVisible()
  expect(dialog()).toHaveTextContent('GPL-3.0-only')
  const data = await within(dialog()).findByRole('list', { name: 'Reference data' })
  expect(data).toHaveTextContent('Invented game list CC0-1.0')
  expect(within(dialog()).getByRole('list', { name: 'Libraries' })).toBeVisible()
  await user.click(button('Show logs'))
  expect(logs).toBe(1)
  await user.keyboard('{Escape}')
  await noDialog()
})

test('a new version is looked for only on request, and only its page is opened', async () => {
  let asked = 0
  let opened = 0
  const { user } = await openSettings((_, api) => {
    api.checkNewVersion = async () => {
      asked++
      return { latest: '1.0.0', newer: true }
    }
    api.showNewVersion = async () => void opened++
  })
  await user.click(row('About and logs'))
  await within(dialog()).findByText('Version 0.1.0')
  expect(asked).toBe(0)
  await user.click(button('Check for a new version'))
  const notice = await within(dialog()).findByRole('status')
  expect(notice).toHaveTextContent('Version 1.0.0 is out')
  expect(notice).toHaveTextContent('doesn’t download or install anything by itself')
  await user.click(button('Open its page'))
  expect([asked, opened]).toEqual([1, 1])
})

test('checking says when this is the newest version, or none is published', async () => {
  let latest: string | null = '0.1.0'
  const { user } = await openSettings((_, api) => {
    api.checkNewVersion = async () => ({ latest, newer: false })
  })
  await user.click(row('About and logs'))
  await user.click(button('Check for a new version'))
  expect(await within(dialog()).findByRole('status')).toHaveTextContent(
    'This is the newest version',
  )
  expect(screen.queryByRole('button', { name: 'Open its page' })).toBeNull()
  latest = null
  await user.click(button('Check for a new version'))
  await waitFor(() =>
    expect(within(dialog()).getByRole('status')).toHaveTextContent(
      'No version has been published yet',
    ),
  )
})

test('checking without a connection says so and leaves no error behind', async () => {
  let refused = false
  const { user } = await openSettings((_, api) => {
    api.checkNewVersion = async () => {
      throw refused
        ? { kind: 'refused', message: 'This copy of the app doesn’t know where.' }
        : { kind: 'invalid', message: 'could not download https://api.github.com/: dns' }
    }
  })
  await user.click(row('About and logs'))
  await user.click(button('Check for a new version'))
  const notice = await within(dialog()).findByRole('status')
  expect(notice).toHaveTextContent('GitHub can’t be reached')
  expect(notice).toHaveTextContent('Check the internet connection and try again.')
  expect(notice).not.toHaveTextContent('dns')
  refused = true
  await user.click(button('Check for a new version'))
  await waitFor(() =>
    expect(within(dialog()).getByRole('status')).toHaveTextContent(
      'This copy of the app doesn’t know where.',
    ),
  )
  expect(screen.queryByRole('alert')).toBeNull()
})

test('the appearance can follow the system, or be light or dark', async () => {
  const { user } = await openSettings()
  const theme = screen.getByRole('combobox', { name: 'Theme' })
  await user.selectOptions(theme, 'Dark')
  expect(document.documentElement).toHaveAttribute('data-theme', 'dark')
  await user.selectOptions(theme, 'Same as the computer')
  expect(document.documentElement).not.toHaveAttribute('data-theme')
})

test('after a restore the check of the files can be seen and stopped', async () => {
  const { user, world } = await openSettings()
  world.tick = 100
  await user.click(await screen.findByRole('button', { name: /^Restore/ }))
  await user.click(within(dialog()).getByRole('button', { name: /42 games/ }))
  await user.click(button('Restore backup'))
  await user.click(await screen.findByRole('button', { name: /^Needs attention/ }))
  expect(await screen.findByRole('progressbar', { name: 'Checking files' })).toBeVisible()
  await user.click(button('Stop'))
  expect(await screen.findByRole('button', { name: 'Check files' })).toBeVisible()
  expect(world.lastCheck).toBeNull()
})
