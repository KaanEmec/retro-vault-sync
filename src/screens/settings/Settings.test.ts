import { render, screen, waitFor, within } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { useApi } from '../../lib/api'
import { createMock } from '../../lib/mock'
import { openApp, railItem } from '../../open-app'
import GameDatabase from '../../parts/GameDatabase.svelte'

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
const database = () => screen.findByRole('region', { name: 'Game database' })
const noDialog = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())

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
  await user.click(button('Restore backup'))
  await noDialog()
  expect(restored).toEqual(['b1'])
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

test('the database is offered with size, source and what is sent, and waits for a yes', async () => {
  let downloads = 0
  const { user } = await openSettings((_, api) => {
    const download = api.downloadGameDatabase
    api.downloadGameDatabase = () => {
      downloads++
      return download()
    }
  })
  const part = await database()
  expect(part).toHaveTextContent('48 MB')
  expect(part).toHaveTextContent('https://example.org/games.sqlite.gz')
  expect(part).toHaveTextContent('Nothing about your games is sent.')
  expect(downloads).toBe(0)
  await user.click(button('Download'))
  expect(await screen.findByText('2026.12 · 48 MB')).toBeVisible()
  expect(downloads).toBe(1)
})

test('a stopped download can be continued', async () => {
  const { user, world } = await openSettings()
  await database()
  world.tick = 30
  await user.click(button('Download'))
  expect(screen.getByRole('progressbar', { name: 'Downloading the game database' })).toBeVisible()
  await user.click(button('Stop'))
  await screen.findByRole('button', { name: 'Continue download' })
  expect(screen.queryByRole('alert')).toBeNull()
  world.tick = 5
  await user.click(button('Continue download'))
  expect(await screen.findByText('2026.12 · 48 MB')).toBeVisible()
})

test('a downloaded file is used, and removing the database keeps the games', async () => {
  const { user, world } = await openSettings()
  await database()
  const before = JSON.stringify(world.games)
  await user.click(button('Use a downloaded file'))
  expect(await screen.findByText('2026.12 · 48 MB')).toBeVisible()
  await user.click(button('Remove'))
  expect(dialog()).toHaveTextContent('Games keep their titles and matches.')
  await user.click(within(dialog()).getByRole('button', { name: 'Remove' }))
  expect(await screen.findByRole('button', { name: 'Download' })).toBeVisible()
  expect(JSON.stringify(world.games)).toBe(before)
})

test('without an offered download the screen says so and takes a file', async () => {
  const { user } = await openSettings((_, api) => {
    let installed: { version: string; bytes: number } | null = null
    api.gameDatabase = async () => ({ installed, offer: null })
    api.useGameDatabaseFile = async () => void (installed = { version: '1', bytes: 1024 })
  })
  expect(await database()).toHaveTextContent('No download is offered yet.')
  expect(screen.queryByRole('button', { name: 'Download' })).toBeNull()
  await user.click(button('Use a downloaded file'))
  expect(await screen.findByText('1 · 1 KB')).toBeVisible()
})

test('the offer beside an import is made while no database is installed', async () => {
  const { api, world } = createMock()
  useApi(api)
  let later = 0
  const offer = render(GameDatabase, { offer: true, onlater: () => later++ })
  const user = userEvent.setup()
  expect(await screen.findByRole('region', { name: 'Game database' })).toHaveTextContent('48 MB')
  await user.click(screen.getByRole('button', { name: 'Not now' }))
  expect(later).toBe(1)
  offer.unmount()
  world.gameDatabase = true
  render(GameDatabase, { offer: true })
  await new Promise((done) => setTimeout(done))
  expect(screen.queryByRole('region')).toBeNull()
})

test('a newer database is offered beside the installed one', async () => {
  await openSettings((_, api) => {
    const offer = { version: '2027.01', bytes: 2048, source: 'example.org' }
    api.gameDatabase = async () => ({ installed: { version: '2026.12', bytes: 1024 }, offer })
  })
  expect(await database()).toHaveTextContent('2026.12 · 1 KB')
  expect(await database()).toHaveTextContent('Newer version 2027.01 · 2 KB')
  expect(button('Download')).toBeVisible()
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

test('a list file shows what it brings, asks for an unknown system and is added', async () => {
  let release = () => {}
  const { user, world } = await openSettings((_, api) => {
    const add = api.addDatabaseFile
    api.addDatabaseFile = async (systems) => {
      await new Promise<void>((done) => (release = done))
      return add(systems)
    }
  })
  world.tick = 5
  await database()
  world.picks = ['/Downloads/TOSEC pack.zip']
  await user.click(button('Add a list file'))
  expect(await screen.findByText('TOSEC pack.zip')).toBeVisible()
  // The unknown one is left out until it gets a system.
  expect(dialog()).toHaveTextContent('3,020 games for 2 systems')
  expect(dialog()).toHaveTextContent('Which system is this?')
  expect(dialog()).toHaveTextContent('catver.ini: details of 48,210 sets')
  expect(dialog()).toHaveTextContent('1 file skipped')
  const gizmo = within(dialog()).getByRole('combobox', { name: 'System of Invented Gizmo 2000' })
  await user.selectOptions(gizmo, 'Mega Drive')
  expect(dialog()).toHaveTextContent('3,051 games for 2 systems')
  const famicom = 'System of Nintendo Famicom & Entertainment System'
  await user.selectOptions(
    within(dialog()).getByRole('combobox', { name: famicom }),
    'Leave it out',
  )
  expect(dialog()).toHaveTextContent('2,171 games for 1 system')
  await user.click(within(dialog()).getByRole('button', { name: 'Add' }))
  expect(within(dialog()).getByText('Adding TOSEC pack.zip…')).toHaveRole('status')
  expect(within(dialog()).getByRole('button', { name: 'Add' })).toBeDisabled()
  release()
  await noDialog()
  expect(world.databaseFiles).toEqual([
    {
      'Invented Gizmo 2000': 'megadrive',
      'Nintendo Famicom & Entertainment System': null,
      'Sega Mega Drive & Genesis': 'megadrive',
    },
  ])
})

test('a dropped list file opens in Settings, and cancelling adds nothing', async () => {
  const { user, world } = await openApp()
  world.tick = 5
  world.emit('drop', ['/Downloads/nplayers.ini'])
  expect(await screen.findByText('nplayers.ini')).toBeVisible()
  await database()
  await user.click(within(dialog()).getByRole('button', { name: 'Cancel' }))
  await noDialog()
  expect(world.databaseFiles).toEqual([])
})

test('a database is downloaded only after a yes and added like a file', async () => {
  let answer = () => {}
  const sites = new Promise<void>((done) => (answer = done))
  const { user, world } = await openSettings((_, api) => {
    const check = api.checkDatabase
    api.checkDatabase = async (source) => {
      await sites
      return check(source)
    }
  })
  world.tick = 5
  await database()
  await user.click(button('Download a database'))
  // The list shows at once, and whether a list changed follows when the sites answer.
  const list = await screen.findByRole('list', { name: 'Download' })
  expect(list).toHaveTextContent('Disc Preservation List')
  expect(list).toHaveTextContent('About 0.1 MB per console · Public domain · discs.example')
  expect(list).not.toHaveTextContent('A newer version is on its site.')
  answer()
  expect(await within(list).findByText('A newer version is on its site.')).toBeVisible()
  await user.click(button('Download Disc Preservation List?'))
  expect(dialog()).toHaveTextContent('Licence')
  expect(dialog()).toHaveTextContent('The request names only the app and its version.')
  expect(world.downloads).toEqual([])
  await user.click(within(dialog()).getByRole('button', { name: 'Cancel' }))
  await user.click(button('Download Disc Preservation List?'))
  expect(world.downloads).toEqual([])
  await user.click(within(dialog()).getByRole('button', { name: 'Download' }))
  expect(await screen.findByText('1,320 games for 1 system')).toBeVisible()
  expect(world.downloads).toEqual(['redump'])
  await user.click(within(dialog()).getByRole('button', { name: 'Add' }))
  await noDialog()
  expect(world.databaseFiles).toEqual([{ 'Sony - PlayStation': 'psx' }])
})

test('empty details are filled in from the databases, and the run is undone as one', async () => {
  const { user, world } = await openSettings()
  const before = world.games
  const part = within(await database())
  const fill = () => user.click(part.getByRole('button', { name: 'Fill in empty details' }))
  await fill()
  await waitFor(() =>
    expect(part.getByRole('status')).toHaveTextContent(/^Filled in \d+ details of \d+ games\.$/),
  )
  expect(world.games.some((game) => game.filledBy)).toBe(true)
  await user.click(part.getByRole('button', { name: 'Undo' }))
  await waitFor(() =>
    expect(part.getByRole('status')).toHaveTextContent(
      'The filled-in details were taken out again.',
    ),
  )
  expect(world.games).toBe(before)

  expect(part.queryByRole('button', { name: 'Undo' })).toBeNull()

  // A second run that fills nothing leaves the Undo of the first one.
  await fill()
  await waitFor(() => expect(world.games).not.toBe(before))
  await fill()
  await waitFor(() =>
    expect(part.getByRole('status')).toHaveTextContent('No database knows more about the games.'),
  )
  await user.click(part.getByRole('button', { name: 'Undo' }))
  await waitFor(() => expect(world.games).toBe(before))
})

test('Undo of filled-in details takes back nothing newer', async () => {
  const { user, world, api } = await openSettings()
  const part = within(await database())
  await user.click(part.getByRole('button', { name: 'Fill in empty details' }))
  await waitFor(() => expect(part.getByRole('button', { name: 'Undo' })).toBeVisible())
  const first = world.games[0]!.id
  await api.setFavorite([first], true)
  const newer = world.undo
  await user.click(part.getByRole('button', { name: 'Undo' }))
  expect(await screen.findByText('This change can no longer be undone.')).toBeVisible()
  expect(world.undo).toBe(newer)
  expect(world.game(first).favorite).toBe(true)
  expect(world.games.some((game) => game.filledBy)).toBe(true)
})

test('a site that refuses apps opens in the browser and the person chooses the file', async () => {
  const { user, world } = await openSettings()
  world.tick = 5
  await database()
  await user.click(button('Download a database'))
  const site = await screen.findByRole('list', { name: 'From its own site' })
  expect(site).toHaveTextContent('Cartridge Archive')
  expect(within(site).queryByRole('button', { name: /^Download/ })).toBeNull()
  await user.click(button('Open cartridges.example in the browser'))
  expect(await within(site).findByText('Opened in your browser.')).toHaveRole('status')
  expect(world.opened).toEqual(['no-intro'])
  world.picks = ['/Downloads/Cartridge Archive (2026-12-30).zip']
  await user.click(button('Choose the downloaded file'))
  expect(await screen.findByText('Cartridge Archive (2026-12-30).zip')).toBeVisible()
  expect(world.downloads).toEqual([])
})
