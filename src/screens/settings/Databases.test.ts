import { render, screen, waitFor, within } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { useApi } from '../../lib/api'
import { text } from '../../lib/text'
import { createMock, type World } from '../../lib/mock'
import type { Database } from '../../lib/types'
import { openApp, railItem } from '../../open-app'
import GameDatabase from '../../parts/GameDatabase.svelte'

type Arrange = NonNullable<Parameters<typeof openApp>[0]>['arrange']

async function openSettings(arrange?: Arrange) {
  const app = await openApp({ arrange })
  await app.user.click(railItem('Settings'))
  await app.user.click(await screen.findByRole('button', { name: 'Game databases' }))
  return app
}
/** Opens the version, licence and actions of a database. */
const open = (user: Awaited<ReturnType<typeof openApp>>['user'], name: string) =>
  user.click(button(name))
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const dialog = () => screen.getByRole('dialog')
const part = () => screen.findByRole('region', { name: 'Game databases' })
const list = () => screen.findByRole('list', { name: 'Game databases, first wins' })
/** Three, where the tests arrange three. */
const rows = async () =>
  within(await list()).getAllByRole('listitem') as [HTMLElement, HTMLElement, HTMLElement]
const noDialog = () => waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())

const redump: Database = {
  id: '0001',
  name: 'Disc Preservation List',
  kind: 'download',
  source: 'redump',
  consoles: 1,
  games: 1320,
  bytes: 400 * 1024,
  version: '20 Dec 2026',
  licence: 'Public domain',
  credit: 'discs.example, whose site calls the data public domain.',
  fields: [],
  readAgain: false,
  newer: null,
  size: 'About 0.1 MB per console',
  unreachable: false,
}
const pack: Database = {
  ...redump,
  id: '0002',
  name: 'Home Computer Collection.zip',
  kind: 'file',
  source: null,
  consoles: 9,
  games: 31200,
  licence: null,
  credit: 'Added by you from Home Computer Collection.zip',
  size: null,
}

/** The project's database, a download and a file of the person's. */
function three(world: World) {
  world.gameDatabase = true
  world.addedDatabases = [{ ...redump }, { ...pack }]
}

test('without a database the project’s is offered with size, source and what is sent', async () => {
  let downloads = 0
  const { user } = await openSettings((_, api) => {
    const download = api.downloadGameDatabase
    api.downloadGameDatabase = () => {
      downloads++
      return download()
    }
  })
  const databases = await part()
  await screen.findByRole('button', { name: 'Download · 48 MB' })
  expect(databases).toHaveTextContent('No game database')
  expect(databases).toHaveTextContent('https://example.org/games.sqlite.gz')
  expect(databases).toHaveTextContent('Nothing about your games is sent.')
  expect(downloads).toBe(0)
  await user.click(button('Download · 48 MB'))
  expect(await within(await list()).findByText('Retro Vault Sync game database')).toBeVisible()
  expect(downloads).toBe(1)
  // A first database is no update: nothing to ask.
  expect(await screen.findByText('Retro Vault Sync game database added')).toBeVisible()
  expect(databases).toHaveTextContent('No game in your vault gets a different match.')
})

test('a stopped download can be continued', async () => {
  const { user, world } = await openSettings()
  await part()
  world.tick = 30
  await user.click(await screen.findByRole('button', { name: 'Download · 48 MB' }))
  expect(screen.getByRole('progressbar', { name: 'Downloading the game database' })).toBeVisible()
  await user.click(button('Stop'))
  await screen.findByRole('button', { name: 'Continue download' })
  expect(screen.queryByRole('alert')).toBeNull()
  world.tick = 5
  await user.click(button('Continue download'))
  expect(await within(await list()).findByText('Retro Vault Sync game database')).toBeVisible()
})

test('without an offered download the screen says so and takes a file', async () => {
  const { user, world } = await openSettings((world, api) => {
    api.gameDatabase = async () => ({ installed: null, offer: null })
    api.useGameDatabaseFile = async () => void (world.gameDatabase = true)
  })
  await waitFor(async () => expect(await part()).toHaveTextContent('No download is offered yet.'))
  expect(screen.queryByRole('button', { name: /^Download/ })).toBeNull()
  await user.click(button('Use a downloaded file'))
  expect(await within(await list()).findByText('Retro Vault Sync game database')).toBeVisible()
  expect(world.gameDatabase).toBe(true)
})

test('the offer beside an import is made while no database is installed', async () => {
  const { api, world } = createMock()
  useApi(api)
  let later = 0
  const offer = render(GameDatabase, { onlater: () => later++ })
  const user = userEvent.setup()
  expect(await screen.findByRole('region', { name: 'Game database' })).toHaveTextContent('48 MB')
  await user.click(screen.getByRole('button', { name: 'Not now' }))
  expect(later).toBe(1)
  offer.unmount()
  world.gameDatabase = true
  render(GameDatabase, {})
  await new Promise((done) => setTimeout(done))
  expect(screen.queryByRole('region')).toBeNull()
})

test('the list says what each database holds and asks no site before Check for updates', async () => {
  let checks = 0
  const { user } = await openSettings((world, api) => {
    three(world)
    const check = api.checkDatabases
    api.checkDatabases = () => {
      checks++
      return check()
    }
  })
  const [project, disc, home] = await rows()
  expect(project).toHaveTextContent('Retro Vault Sync game database')
  expect(project).toHaveTextContent('Download · 48 MB')
  expect(project).not.toHaveTextContent('Licence')
  await open(user, 'Retro Vault Sync game database')
  expect(button('Retro Vault Sync game database')).toHaveAttribute('aria-expanded', 'true')
  expect(project).toHaveTextContent('52 consoles · 61,400 games')
  expect(project).toHaveTextContent('Version 2026.12')
  expect(project).toHaveTextContent('Licence: Each source’s own terms')
  await open(user, 'Disc Preservation List')
  expect(project).not.toHaveTextContent('Licence')
  expect(disc).toHaveTextContent('1 console · 1,320 games')
  expect(disc).toHaveTextContent('Licence: Public domain')
  expect(disc).toHaveTextContent('Downloaded by the app from the site of Disc Preservation List')
  expect(home).toHaveTextContent('Local file · 400 KB')
  await open(user, 'Home Computer Collection.zip')
  expect(home).toHaveTextContent('Added by you from a file')
  expect(home).toHaveTextContent('Licence: not stated in the file')
  expect(within(home).getByRole('button', { name: /^Choose a newer file/ })).toBeVisible()
  // Every status has words beside its icon.
  expect(project).toHaveTextContent('Not checked')
  expect(checks).toBe(0)

  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  await waitFor(() => expect(project).toHaveTextContent('Up to date'))
  expect(disc).toHaveTextContent('Up to date')
  expect(await part()).toHaveTextContent(/Checked at /)
  expect(await part()).not.toHaveTextContent('can be updated')
  expect(within(project).queryByRole('button', { name: /^Update/ })).toBeNull()
  expect(checks).toBe(1)
})

test('a newer version is only named after Check for updates, and nothing is downloaded', async () => {
  let downloads = 0
  const { user } = await openSettings((world, api) => {
    three(world)
    world.newerOnSite = ['project', '0001']
    api.downloadGameDatabase = async () => void downloads++
  })
  const [project] = await rows()
  expect(within(project).queryByRole('button', { name: /^Update/ })).toBeNull()
  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  const notice = await screen.findByText('2 databases can be updated')
  expect(notice.parentElement).toHaveTextContent(
    'Only their dates were asked for. Nothing was downloaded.',
  )
  expect(button('Update Retro Vault Sync game database · 48 MB')).toBeVisible()
  expect(button('Update Disc Preservation List · About 0.1 MB per console')).toBeVisible()
  expect(downloads).toBe(0)
})

test('an update asks before it changes a match, every game ticked, and Undo puts all back', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.newerOnSite = ['project']
  })
  const [first, second] = world.games
  const titles = () => world.games.slice(0, 2).map((game) => game.original.title)
  const before = titles()
  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  await user.click(await screen.findByRole('button', { name: /^Update Retro Vault Sync/ }))
  expect(await screen.findByRole('dialog')).toHaveTextContent('2 games would get a different match')
  expect(dialog()).toHaveTextContent('Nothing changes before you choose.')
  expect(dialog()).toHaveTextContent(`title becomes ${first!.original.title} Deluxe`)
  expect(dialog()).toHaveTextContent(`Now: unmatched · ${first!.base}`)
  const ticks = within(dialog()).getAllByRole('checkbox')
  expect(ticks.map((tick) => (tick as HTMLInputElement).checked)).toEqual([true, true])
  expect(titles()).toEqual(before)

  // The second one keeps its match.
  await user.click(
    within(dialog()).getByRole('checkbox', { name: new RegExp(`^${second!.original.title}:`) }),
  )
  await user.click(within(dialog()).getByRole('button', { name: 'Change 1 match' }))
  await noDialog()
  expect(await screen.findByText('1 match changed')).toBeVisible()
  expect(titles()).toEqual([`${before[0]} Deluxe`, before[1]])
  expect(world.databaseChanges).toEqual([])

  await user.click(within(await part()).getByRole('button', { name: 'Undo' }))
  expect(await screen.findByText('Matches are back as they were')).toBeVisible()
  expect(titles()).toEqual(before)
})

test('a match the person chose is asked about too, unticked and marked', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.newerOnSite = ['project']
    const [first, second] = world.games
    const change = (game: typeof first, questionId: number, chosen: boolean) => ({
      questionId,
      game: { id: game!.id, title: game!.original.title ?? '', system: game!.system },
      now: `${game!.original.title} (Europe)`,
      file: `${game!.base}.${game!.extension}`,
      after: `${game!.original.title} (USA)`,
      title: `${game!.original.title} USA`,
      edited: false,
      chosen,
    })
    world.changesOnUpdate = [change(first, 1, false), change(second, 2, true)]
  })
  const [first, second] = world.games
  const before = world.games.slice(0, 2).map((game) => game.original.title)
  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  await user.click(await screen.findByRole('button', { name: /^Update Retro Vault Sync/ }))
  expect(await screen.findByRole('dialog')).toHaveTextContent('2 games would get a different match')
  const tick = (game: typeof first) =>
    within(dialog()).getByRole('checkbox', {
      name: new RegExp(`^${game!.original.title}:`),
    }) as HTMLInputElement
  expect([tick(first).checked, tick(second).checked]).toEqual([true, false])
  const marked = within(dialog()).getAllByText('You chose this match')
  expect(marked).toHaveLength(1)
  expect(marked[0]!.closest('li')).toHaveTextContent(second!.original.title!)
  await user.click(within(dialog()).getByRole('button', { name: 'Change 1 match' }))
  await noDialog()
  const titles = world.games.slice(0, 2).map((game) => game.original.title)
  expect(titles).toEqual([`${before[0]} USA`, before[1]])
  expect(world.databaseChanges).toEqual([])
})

test('keeping all changes nothing and leaves nothing in Needs attention (D-103)', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.newerOnSite = ['project']
  })
  const before = JSON.stringify(world.games)
  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  await user.click(await screen.findByRole('button', { name: /^Update Retro Vault Sync/ }))
  await screen.findByRole('dialog')
  // Closing changes nothing, and the question waits in Settings.
  await user.keyboard('{Escape}')
  await noDialog()
  await user.click(await screen.findByRole('button', { name: 'Review' }))
  await user.click(within(dialog()).getByRole('button', { name: 'Keep all as they are' }))
  await noDialog()
  expect(await screen.findByText('Matches kept')).toBeVisible()
  expect(JSON.stringify(world.games)).toBe(before)
  expect(world.databaseChanges).toEqual([])
  expect(screen.queryByRole('button', { name: 'Review' })).toBeNull()
})

test('without a connection the databases keep working and Check again asks again', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.offline = true
  })
  const [project, disc, home] = await rows()
  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  const notice = await screen.findByText('No connection')
  expect(notice.parentElement).toHaveTextContent('Your databases keep working.')
  expect(project).toHaveTextContent('Not checked')
  expect(disc).toHaveTextContent('Not checked')
  expect(home).toHaveTextContent('Local file')
  expect(screen.queryByRole('button', { name: 'Check for updates' })).toBeNull()
  expect(screen.queryByRole('alert')).toBeNull()

  world.offline = false
  await user.click(button('Check again'))
  await waitFor(() => expect(project).toHaveTextContent('Up to date'))
  expect(screen.queryByText('No connection')).toBeNull()
})

test('a site that can’t be reached is named, and the other answers stand', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.unreachable = ['0001']
    world.newerOnSite = ['project']
  })
  const [project, disc] = await rows()
  await user.click(await screen.findByRole('button', { name: 'Check for updates' }))
  const notice = await screen.findByText('Disc Preservation List can’t be reached')
  expect(notice.parentElement).toHaveTextContent('The other answers stand.')
  expect(screen.queryByText('No connection')).toBeNull()
  expect(await screen.findByText('1 database can be updated')).toBeVisible()
  expect(within(project).getByRole('button', { name: /^Update/ })).toBeVisible()
  expect(disc).toHaveTextContent('Not checked')
  expect(within(disc).queryByRole('button', { name: /^Update/ })).toBeNull()

  world.unreachable = []
  await user.click(button('Check again'))
  await waitFor(() => expect(disc).toHaveTextContent('Up to date'))
  expect(screen.queryByText('Disc Preservation List can’t be reached')).toBeNull()
})

test('the vaults that still wait for their copies of earlier databases are named', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.waitingVaults = [
      { id: 'a', name: 'Old Vault' },
      { id: 'b', name: 'Travel Vault' },
    ]
  })
  const notice = await screen.findByText('Waiting for Old Vault and Travel Vault')
  expect(notice.parentElement).toHaveTextContent('Open each one once.')
  // A vault that was deleted can't be opened.
  await user.click(button('Don’t wait for Old Vault'))
  expect(await screen.findByText('Waiting for Travel Vault')).toBeVisible()
  expect(world.waitingVaults.map((vault) => vault.id)).toEqual(['b'])
  await user.click(button('Don’t wait for Travel Vault'))
  await waitFor(() => expect(screen.queryByText(/^Waiting for/)).toBeNull())
})

test('nothing is said about earlier databases while no vault waits', async () => {
  await openSettings(three)
  await rows()
  expect(await part()).not.toHaveTextContent('Waiting for')
})

test('the order changes with the keyboard and is read aloud', async () => {
  const { user, world } = await openSettings(three)
  const names = async () => (await rows()).map((row) => row.querySelector('b')?.textContent ?? '')
  await rows()
  const up = button('Move Retro Vault Sync game database up')
  expect(up).toHaveAttribute('aria-disabled', 'true')
  await user.click(up)
  expect(world.databaseOrder).toEqual([])

  button('Move Retro Vault Sync game database down').focus()
  await user.keyboard('{Enter}')
  await waitFor(async () =>
    expect(await names()).toEqual([
      'Disc Preservation List',
      'Retro Vault Sync game database',
      'Home Computer Collection.zip',
    ]),
  )
  expect(world.databaseOrder).toEqual(['0001', 'project', '0002'])
  expect(within(await part()).getByText(/moved to place/)).toHaveTextContent(
    'Retro Vault Sync game database moved to place 2 of 3.',
  )
  // The focus stays on the button for the next press.
  expect(button('Move Retro Vault Sync game database down')).toHaveFocus()
  await user.keyboard('{Enter}')
  await waitFor(() => expect(world.databaseOrder).toEqual(['0001', '0002', 'project']))
  expect(button('Move Retro Vault Sync game database down')).toHaveAttribute(
    'aria-disabled',
    'true',
  )
})

test('a newer file of the person’s takes the place of the old one', async () => {
  const added: (string | null)[] = []
  const { user, world } = await openSettings((world, api) => {
    three(world)
    world.changesOnUpdate = []
    const add = api.addDatabaseFile
    api.addDatabaseFile = (systems, replaces) => {
      added.push(replaces)
      return add(systems, replaces)
    }
  })
  world.picks = ['/Downloads/Home Computer Collection (2026-12-30).zip']
  await rows()
  await open(user, 'Home Computer Collection.zip')
  await user.click(button('Choose a newer file for Home Computer Collection.zip'))
  expect(await screen.findByRole('dialog', { name: 'Use this newer file?' })).toBeVisible()
  expect(await within(dialog()).findByText('3,020 games for 2 systems')).toBeVisible()
  await user.click(within(dialog()).getByRole('button', { name: 'Use this file' }))
  await noDialog()
  expect(added).toEqual(['0002'])
  expect(await screen.findByText('Home Computer Collection.zip updated')).toBeVisible()
  expect((await rows()).length).toBe(3)
})

test('removing a database asks first and keeps the games', async () => {
  const { user, world } = await openSettings(three)
  const before = JSON.stringify(world.games)
  await rows()
  await open(user, 'Disc Preservation List')
  await user.click(button('Remove Disc Preservation List'))
  expect(dialog()).toHaveTextContent('Games keep their titles, matches and details.')
  await user.click(within(dialog()).getByRole('button', { name: 'Remove' }))
  expect(await screen.findByText('Disc Preservation List removed')).toBeVisible()
  expect((await rows()).length).toBe(2)
  expect(JSON.stringify(world.games)).toBe(before)
})

test('every database in use is credited in About with its version and licence', async () => {
  const { user } = await openSettings(three)
  await user.click(button('About & logs'))
  await user.click(button('View credits'))
  const credits = await within(dialog()).findByRole('list', { name: 'Game databases in use' })
  const [project, disc, home] = within(credits).getAllByRole('listitem')
  expect(project).toHaveTextContent('Retro Vault Sync game database 2026.12 · Licence: Each')
  expect(disc).toHaveTextContent('20 Dec 2026 · Licence: Public domain')
  expect(disc).toHaveTextContent('whose site calls the data public domain.')
  expect(home).toHaveTextContent('Added by you from Home Computer Collection.zip')
})

test('a list file shows what it brings, asks for an unknown system and is added', async () => {
  let release = () => {}
  const { user, world } = await openSettings((_, api) => {
    const add = api.addDatabaseFile
    api.addDatabaseFile = async (systems, replaces) => {
      await new Promise<void>((done) => (release = done))
      return add(systems, replaces)
    }
  })
  world.tick = 5
  await part()
  world.picks = ['/Downloads/TOSEC pack.zip']
  await user.click(button('Add database'))
  await user.click(await within(dialog()).findByRole('button', { name: 'Choose a file' }))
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
  expect(await within(await list()).findByText('TOSEC pack.zip')).toBeVisible()
  expect(await screen.findByText('TOSEC pack.zip added')).toBeVisible()
})

test('a list file dropped on another page of Settings opens Game databases', async () => {
  const { user, world } = await openSettings(three)
  await user.click(button('Appearance'))
  world.emit('drop', ['/Downloads/arcade.xml'])
  expect(await screen.findByText('arcade.xml')).toBeVisible()
  await rows()
  await user.click(within(dialog()).getByRole('button', { name: 'Cancel' }))
  await noDialog()
  expect(world.databaseFiles).toEqual([])
})

test('a dropped list file opens in Settings, and cancelling adds nothing', async () => {
  const { user, world } = await openApp()
  world.tick = 5
  world.emit('drop', ['/Downloads/nplayers.ini'])
  expect(await screen.findByText('nplayers.ini')).toBeVisible()
  await part()
  await user.click(within(dialog()).getByRole('button', { name: 'Cancel' }))
  await noDialog()
  expect(world.databaseFiles).toEqual([])
})

test('a database is downloaded only after a yes, added like a file, and not offered twice', async () => {
  let checks = 0
  const { user, world } = await openSettings((world, api) => {
    world.gameDatabase = true
    api.checkDatabases = async () => {
      checks++
      return []
    }
  })
  world.tick = 5
  await user.click(await screen.findByRole('button', { name: 'Add database' }))
  const list = await screen.findByRole('list', { name: 'Download' })
  expect(list).toHaveTextContent('Disc Preservation List')
  expect(list).toHaveTextContent('About 0.1 MB per console · Public domain · discs.example')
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
  const [, disc] = await rows()
  expect(disc).toHaveTextContent('Disc Preservation List')
  expect(disc).toHaveTextContent('Up to date')

  await user.click(button('Add database'))
  const again = await screen.findByRole('list', { name: 'Download' })
  expect(again).not.toHaveTextContent('Disc Preservation List')
  expect(checks).toBe(0)
})

test('a site that refuses apps opens in the browser and the person chooses the file', async () => {
  const { user, world } = await openSettings()
  world.tick = 5
  await part()
  await user.click(button('Add database'))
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
  // The app would offer the file to the next test too.
  await user.click(within(dialog()).getByRole('button', { name: 'Cancel' }))
  await noDialog()
})

test('empty details are filled in from the databases, and the run is undone as one', async () => {
  const { user, world } = await openSettings(three)
  await rows()
  const before = world.games
  const databases = within(await part())
  const fill = () => user.click(databases.getByRole('button', { name: 'Fill gaps' }))
  await fill()
  const said = () => databases.getByText(/Filled in|No database|taken out/)
  await waitFor(() => expect(said()).toHaveTextContent(/^Filled in \d+ details of \d+ games\.$/))
  expect(world.games.some((game) => game.filledBy)).toBe(true)
  await user.click(databases.getByRole('button', { name: 'Undo' }))
  await waitFor(() =>
    expect(said()).toHaveTextContent('The filled-in details were taken out again.'),
  )
  expect(world.games).toBe(before)

  expect(databases.queryByRole('button', { name: 'Undo' })).toBeNull()

  // A second run that fills nothing leaves the Undo of the first one.
  await fill()
  await waitFor(() => expect(world.games).not.toBe(before))
  await fill()
  await waitFor(() => expect(said()).toHaveTextContent('No database knows more about the games.'))
  await user.click(databases.getByRole('button', { name: 'Undo' }))
  await waitFor(() => expect(world.games).toBe(before))
})

test('better details are looked for on request, and reviewed in Needs attention', async () => {
  const { user, world } = await openSettings(three)
  await rows()
  const before = world.games
  const databases = within(await part())
  const find = () => user.click(databases.getByRole('button', { name: 'Compare' }))
  world.wrongYears = 0
  await find()
  expect(await databases.findByText('The databases know nothing better.')).toBeVisible()
  expect(databases.queryByRole('button', { name: 'Review' })).toBeNull()
  world.wrongYears = 3
  await find()
  expect(
    await databases.findByText('3 better details of 3 games in Needs attention.'),
  ).toBeVisible()
  expect(world.games, 'nothing changes before the review').toBe(before)
  await user.click(databases.getByRole('button', { name: 'Review' }))
  const table = await screen.findByRole('table', { name: 'Files and questions' })
  expect(table).toHaveAttribute('aria-rowcount', '4')
  expect(screen.getByLabelText('Type')).toHaveDisplayValue('Better details · 3')
})

test('titles that arcade lists have for other games are named after a run', () => {
  const words = text.gameDatabase
  expect(words.filled(3, 2, 0)).toBe('Filled in 3 details of 2 games.')
  expect(words.filled(3, 2, 1)).toBe(
    'Filled in 3 details of 2 games. 1 other title for arcade games in Needs attention.',
  )
  expect(words.filled(0, 0, 2)).toBe('2 other titles for arcade games in Needs attention.')
  expect(words.filled(0, 0, 0)).toBe('No database knows more about the games.')
})

test('after a database is added it says what it knows, and one press fills the details', async () => {
  const { user, world } = await openSettings((world) => three(world))
  const before = world.games
  world.tick = 5
  await user.click(await screen.findByRole('button', { name: 'Add database' }))
  await screen.findByRole('list', { name: 'Download' })
  await user.click(button('Download Players list?'))
  await user.click(within(dialog()).getByRole('button', { name: 'Download' }))
  await waitFor(() => expect(within(dialog()).getByRole('button', { name: 'Add' })).toBeEnabled())
  await user.click(within(dialog()).getByRole('button', { name: 'Add' }))
  await noDialog()
  const databases = await part()
  expect(await within(databases).findByText(/knows 284 of your games$/)).toBeVisible()
  expect(databases).toHaveTextContent(
    '201 by their content and 83 by their file name only. ' +
      'It can fill in 57 empty details of 30 games.',
  )
  expect(world.games, 'nothing is filled before the press').toBe(before)
  await user.click(button('Fill in details'))
  expect(await within(databases).findByText(/^Filled in \d+ details/)).toBeVisible()
  expect(world.games).not.toBe(before)
  expect(databases).not.toHaveTextContent('knows 284')
  await user.click(within(databases).getByRole('button', { name: 'Undo' }))
  expect(
    await within(databases).findByText('The filled-in details were taken out again.'),
  ).toBeVisible()
  expect(world.games).toBe(before)
})

test('the list says what each database gives, and offers to read an arcade list again', async () => {
  const { user, world } = await openSettings((world) => {
    three(world)
    world.addedDatabases = [
      { ...redump, fields: ['release_date', 'players', 'developer', 'publisher'], readAgain: true },
      { ...pack, games: 0, fields: ['genre'] },
    ]
  })
  const [project, arcade, support] = await rows()
  await open(user, 'Retro Vault Sync game database')
  expect(project).toHaveTextContent('Gives names and checksums')
  await open(user, 'Disc Preservation List')
  expect(arcade).toHaveTextContent('Gives names, checksums, years, players and makers')
  await open(user, 'Home Computer Collection.zip')
  expect(support).toHaveTextContent('Gives genres')
  expect(await part()).toHaveTextContent('Read Disc Preservation List once more')
  world.tick = 5
  await user.click(button(/^Read Disc Preservation List again/))
  await waitFor(() =>
    expect(within(dialog()).getByRole('button', { name: 'Use this file' })).toBeEnabled(),
  )
  await user.click(within(dialog()).getByRole('button', { name: 'Use this file' }))
  await waitFor(() => expect(world.addedDatabases[0]!.readAgain).toBe(false))
})

test('Undo of filled-in details takes back nothing newer', async () => {
  const { user, world, api } = await openSettings(three)
  await rows()
  const databases = within(await part())
  await user.click(databases.getByRole('button', { name: 'Fill gaps' }))
  await waitFor(() => expect(databases.getByRole('button', { name: 'Undo' })).toBeVisible())
  const first = world.games[0]!.id
  await api.setFavorite([first], true)
  const newer = world.undo
  await user.click(databases.getByRole('button', { name: 'Undo' }))
  expect(await screen.findByText('This change can no longer be undone.')).toBeVisible()
  expect(world.undo).toBe(newer)
  expect(world.game(first).favorite).toBe(true)
  expect(world.games.some((game) => game.filledBy)).toBe(true)
})
