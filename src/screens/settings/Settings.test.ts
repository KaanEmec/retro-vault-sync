import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import { openApp, railItem } from '../../open-app'

type Arrange = NonNullable<Parameters<typeof openApp>[0]>['arrange']

/** Opens Settings at one of its pages. */
async function openSettings(page?: string, arrange?: Arrange) {
  const app = await openApp({ arrange })
  await app.user.click(railItem('Settings'))
  await screen.findByText('86 GB available')
  if (page) await app.user.click(link(page))
  return app
}
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const link = (name: string) =>
  within(screen.getByRole('navigation', { name: 'Settings pages' })).getByRole('button', { name })
const pageTitles = () => screen.getAllByRole('heading', { level: 3 }).map((one) => one.textContent)
const dialog = () => screen.getByRole('dialog')
const noDialog = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())

/** Every page, with something that only it has. */
const pages = [
  ['Vault', 'Catalog backups'],
  ['Game databases', 'Fill in empty details'],
  ['Online sources', 'libretro thumbnails'],
  ['Appearance', 'Follows your computer’s appearance.'],
  ['Maintenance', 'Search index & thumbnails'],
  ['About & logs', 'Credits & licences'],
] as const

test('each of the six pages opens alone, with its heading in focus', async () => {
  const { user } = await openSettings()
  expect(link('Vault')).toHaveAttribute('aria-current', 'page')
  for (const [name, own] of [...pages].reverse()) {
    link(name).focus()
    await user.keyboard('{Enter}')
    expect(await screen.findByText(own)).toBeVisible()
    await waitFor(() => expect(screen.getByRole('heading', { name, level: 3 })).toHaveFocus())
    expect(pageTitles()).toEqual([name])
    expect(link(name)).toHaveAttribute('aria-current', 'page')
    expect(document.querySelectorAll('nav [aria-current]')).toHaveLength(2)
    for (const [other, theirs] of pages) {
      if (other !== name) expect(screen.queryByText(theirs), `${other} on ${name}`).toBeNull()
    }
  }
})

test('a narrow window has the same pages in a list, which keeps the focus', async () => {
  const { user } = await openSettings()
  const picker = screen.getByRole('combobox', { name: 'Page' })
  expect(
    within(picker)
      .getAllByRole('option')
      .map((one) => one.textContent),
  ).toEqual(pages.map(([name]) => name))
  picker.focus()
  await user.selectOptions(picker, 'Maintenance')
  expect(pageTitles()).toEqual(['Maintenance'])
  expect(picker).toHaveFocus()
})

test('Settings opens at Vault again, also from one of its other pages', async () => {
  const { user } = await openSettings('Appearance')
  expect(pageTitles()).toEqual(['Appearance'])
  await user.click(railItem('Settings'))
  expect(pageTitles()).toEqual(['Vault'])
})

test('going through the pages asks no site and looks nothing up', async () => {
  const asked: string[] = []
  const { user } = await openSettings(undefined, (_, api) => {
    const watched = [
      'checkDatabases',
      'databaseSources',
      'downloadGameDatabase',
      'checkNewVersion',
      'startLookup',
      'answerOnlineSource',
      'gameDatabase',
    ] as const
    for (const name of watched) {
      const call = api[name] as (...given: unknown[]) => Promise<unknown>
      Object.assign(api, {
        [name]: (...given: unknown[]) => {
          asked.push(name)
          return call(...given)
        },
      })
    }
  })
  expect(asked).toEqual([])
  for (let round = 0; round < 2; round++) {
    for (const [name, own] of pages) {
      await user.click(link(name))
      await screen.findByText(own)
    }
  }
  await user.click(link('Game databases'))
  await screen.findByRole('button', { name: 'Download · 48 MB' })
  // Only the size of the project's own download, once, where it is offered.
  expect(asked).toEqual(['gameDatabase'])
})

test('a download and the Undo of filled details outlive other pages and Needs attention', async () => {
  const { user, world } = await openSettings('Game databases')
  const before = world.games
  world.tick = 60
  await user.click(await screen.findByRole('button', { name: /^Download · / }))
  await screen.findByRole('progressbar', { name: 'Downloading the game database' })
  await user.click(link('Appearance'))
  expect(screen.queryByRole('progressbar')).toBeNull()
  await user.click(link('Game databases'))
  expect(await screen.findByRole('progressbar')).toBeVisible()
  await user.click(link('Maintenance'))
  await waitFor(() => expect(world.gameDatabase).toBe(true), { timeout: 3000 })
  world.tick = 5
  await user.click(link('Game databases'))
  expect(await screen.findByText('Retro Vault Sync game database added')).toBeVisible()

  await user.click(await screen.findByRole('button', { name: 'Fill gaps' }))
  await screen.findByText(/^Filled in \d+ details/)
  await user.click(link('Vault'))
  await user.click(railItem('Needs attention'))
  await user.click(railItem('Settings'))
  await user.click(link('Game databases'))
  await user.click(await screen.findByRole('button', { name: 'Undo' }))
  await waitFor(() => expect(world.games).toBe(before))
})

test('the vault shows its place, size by kind, free space, latest backup and what it protects', async () => {
  const { user } = await openSettings(undefined, (_, api) => {
    const GB = 1024 ** 3
    const { vaultStorage } = api
    api.vaultStorage = async () => ({
      ...(await vaultStorage()),
      bytes: 42 * GB,
      gameBytes: 29 * GB,
      mediaBytes: 12 * GB,
    })
  })
  expect(screen.getByText('/Volumes/Archive/Retro Vault')).toBeVisible()
  expect(screen.getByText('42 GB').parentElement).toHaveTextContent('42 GB used by this vault')
  expect(screen.getByText('86 GB').parentElement).toHaveTextContent('86 GB free')
  for (const part of ['Games · 29 GB', 'Media · 12 GB', 'Other · 1 GB']) {
    expect(screen.getByText(part)).toBeVisible()
  }
  expect(screen.getByText(/^Last backup · .*2026/)).toBeVisible()
  expect(screen.getByText(/^Catalog backups protect your edits\. Copy the entire/)).toBeVisible()
  await user.click(button('View steps'))
  expect(dialog()).toHaveTextContent('Copy the entire folder /Volumes/Archive/Retro Vault')
  await user.keyboard('{Escape}')
  await noDialog()
  expect(button('View steps')).toHaveFocus()
})

test('a vault that can’t be measured says so and keeps its other actions', async () => {
  const { user } = await openApp({
    arrange: (_, api) => {
      api.vaultStorage = () => Promise.reject({ kind: 'refused', message: 'No answer.' })
    },
  })
  await user.click(railItem('Settings'))
  expect(await screen.findByText('The space can’t be read now')).toBeVisible()
  expect(button('Show folder')).toBeEnabled()
  expect(button('View backups')).toBeDisabled()
})

test('the folder of the vault can be shown', async () => {
  const shown: string[] = []
  const { user } = await openSettings(undefined, (_, api) => {
    api.showFolder = async (path) => void shown.push(path)
  })
  await user.click(button('Show folder'))
  expect(shown).toEqual(['/Volumes/Archive/Retro Vault'])
})

test('another vault is chosen on the start screen', async () => {
  const { user, world } = await openSettings()
  await user.click(button('Open another vault'))
  world.picks = ['/Volumes/External/Second Vault']
  await user.click(button(/^Open a vault/))
  await waitFor(() => expect(screen.queryByRole('button', { name: /^Open a vault/ })).toBeNull())
  await user.click(railItem('Settings'))
  expect(await screen.findByText('/Volumes/External/Second Vault')).toBeVisible()
})

test('restoring a backup asks which one and then once more before it changes anything', async () => {
  const restored: string[] = []
  const { user } = await openSettings(undefined, (_, api) => {
    const restore = api.restoreBackup
    api.restoreBackup = (path, id) => {
      restored.push(id)
      return restore(path, id)
    }
  })
  await user.click(button('View backups'))
  await user.click(within(dialog()).getByRole('button', { name: /42 games/ }))
  expect(dialog()).toHaveTextContent('cannot bring back missing game or media files')
  await user.click(button('Cancel'))
  expect(restored).toEqual([])
  await user.click(button('View backups'))
  await user.click(within(dialog()).getByRole('button', { name: /41 games/ }))
  const { opened } = app
  await user.click(button('Restore backup'))
  await noDialog()
  expect(restored).toEqual(['b1'])
  expect(app.opened, 'what could be undone in the replaced catalog').not.toBe(opened)
})

test('rebuilding asks first, shows progress and changes no game', async () => {
  const { user, api, world } = await openSettings('Maintenance')
  const before = JSON.stringify(world.games)
  world.tick = 30
  await user.click(button('Rebuild…'))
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
  const { user, world } = await openSettings('Maintenance', (_, api) => {
    api.exportJson = async (path) => void saved.push(path)
  })
  await user.click(button('Export JSON…'))
  expect(dialog()).toHaveTextContent('without ROMs, media or system files')
  world.picks = [null]
  await user.click(button('Save file'))
  expect(saved).toEqual([])
  await user.click(button('Export JSON…'))
  await user.click(button('Save file'))
  expect(await screen.findByText('Game details saved')).toBeVisible()
  expect(saved).toEqual(['/Games/retro-vault.json'])
})

test('about names the version, licences, reference data and logs', async () => {
  let logs = 0
  const { user } = await openSettings('About & logs', (_, api) => {
    api.showLogs = async () => void logs++
  })
  expect(await screen.findByText('Version 0.1.0')).toBeVisible()
  expect(screen.getByText('Licence: GPL-3.0-only')).toBeVisible()
  await user.click(button('Show logs'))
  expect(logs).toBe(1)
  await user.click(button('View credits'))
  const data = await within(dialog()).findByRole('list', { name: 'Reference data' })
  expect(data).toHaveTextContent('Invented game list CC0-1.0')
  expect(within(dialog()).getByRole('list', { name: 'Libraries' })).toBeVisible()
  await user.keyboard('{Escape}')
  await noDialog()
})

test('a new version is looked for only on request, and only its page is opened', async () => {
  let asked = 0
  let opened = 0
  const { user } = await openSettings('About & logs', (_, api) => {
    api.checkNewVersion = async () => {
      asked++
      return { latest: '1.0.0', newer: true }
    }
    api.showNewVersion = async () => void opened++
  })
  await screen.findByText('Version 0.1.0')
  expect(asked).toBe(0)
  await user.click(button('Check for updates'))
  const notice = await screen.findByRole('status')
  expect(notice).toHaveTextContent('Version 1.0.0 is out')
  expect(notice).toHaveTextContent('doesn’t download or install anything by itself')
  await user.click(button('Open its page'))
  expect([asked, opened]).toEqual([1, 1])
})

test('checking says when this is the newest version, or none is published', async () => {
  let latest: string | null = '0.1.0'
  const { user } = await openSettings('About & logs', (_, api) => {
    api.checkNewVersion = async () => ({ latest, newer: false })
  })
  await user.click(button('Check for updates'))
  expect(await screen.findByRole('status')).toHaveTextContent('This is the newest version')
  expect(screen.queryByRole('button', { name: 'Open its page' })).toBeNull()
  latest = null
  await user.click(button('Check for updates'))
  await waitFor(() =>
    expect(screen.getByRole('status')).toHaveTextContent('No version has been published yet'),
  )
})

test('checking without a connection says so and leaves no error behind', async () => {
  let refused = false
  const { user } = await openSettings('About & logs', (_, api) => {
    api.checkNewVersion = async () => {
      throw refused
        ? { kind: 'refused', message: 'This copy of the app doesn’t know where.' }
        : { kind: 'invalid', message: 'could not download https://api.github.com/: dns' }
    }
  })
  await user.click(button('Check for updates'))
  const notice = await screen.findByRole('status')
  expect(notice).toHaveTextContent('GitHub can’t be reached')
  expect(notice).toHaveTextContent('Check the internet connection and try again.')
  expect(notice).not.toHaveTextContent('dns')
  refused = true
  await user.click(button('Check for updates'))
  await waitFor(() =>
    expect(screen.getByRole('status')).toHaveTextContent(
      'This copy of the app doesn’t know where.',
    ),
  )
  expect(screen.queryByRole('alert')).toBeNull()
})

test('the appearance can follow the system, or be light or dark', async () => {
  const { user } = await openSettings('Appearance')
  const theme = within(screen.getByRole('group', { name: 'Theme' }))
  const pressed = () =>
    theme.getAllByRole('button', { pressed: true }).map((one) => one.textContent!.trim())
  expect(pressed()).toEqual(['System'])
  await user.click(theme.getByRole('button', { name: 'Dark' }))
  expect(document.documentElement).toHaveAttribute('data-theme', 'dark')
  expect(pressed()).toEqual(['Dark'])
  expect(localStorage.getItem('theme')).toBe('dark')
  // The button in the top bar changes the same setting.
  await user.click(button('Switch appearance'))
  expect(pressed()).toEqual(['Light'])
  await user.click(theme.getByRole('button', { name: 'System' }))
  expect(document.documentElement).not.toHaveAttribute('data-theme')
})

test('after a restore the check of the files can be seen and stopped', async () => {
  const { user, world } = await openSettings()
  world.tick = 100
  await user.click(button('View backups'))
  await user.click(within(dialog()).getByRole('button', { name: /42 games/ }))
  await user.click(button('Restore backup'))
  await user.click(await screen.findByRole('button', { name: /^Needs attention/ }))
  expect(await screen.findByRole('progressbar', { name: 'Checking files' })).toBeVisible()
  await user.click(button('Stop'))
  expect(await screen.findByRole('button', { name: 'Check files' })).toBeVisible()
  expect(world.lastCheck).toBeNull()
})
