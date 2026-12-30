import { screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import type { World } from '../../lib/mock'
import type { ImportPlan } from '../../lib/types'
import { openApp } from '../../open-app'

type User = Awaited<ReturnType<typeof openApp>>['user']

const heading = (name: string | RegExp) => screen.findByRole('heading', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const start = () => button('Start import')
/** The value beside a name, such as `New games`. */
const value = (name: string) => screen.getByText(name).nextElementSibling

/** Opens Import with one source chosen from the system's own dialog. */
async function choose(path: string, arrange?: (world: World, api: Api) => void) {
  const opened = await openApp({
    arrange(world, api) {
      world.picks = [path]
      arrange?.(world, api)
    },
  })
  const { user } = opened
  await user.click(await screen.findByRole('button', { name: /^Import( my games|$)/ }))
  await user.click(await screen.findByRole('button', { name: /^Local folder/ }))
  return opened
}
async function scan(path: string, arrange?: (world: World, api: Api) => void) {
  const opened = await choose(path, arrange)
  await opened.user.click(button('Scan source'))
  return opened
}
const answer = (user: User, system: string) =>
  user.selectOptions(screen.getByLabelText('System of Family picks'), system)
const noVault = (world: World) => (world.vault = { state: 'none' })
/** Changes what the engine answers, for situations that the invented sources don't have. */
function changePlans(api: Api, change: (plan: ImportPlan) => Partial<ImportPlan>) {
  const { scanSource, planImport } = api
  const changed = (plan: ImportPlan) => ({ ...plan, ...change(plan) })
  api.scanSource = async (request) => changed(await scanSource(request))
  api.planImport = async (id, choices) => changed(await planImport(id, choices))
}

test('nothing can be scanned before a source is chosen', async () => {
  const { user } = await openApp()
  await user.click(button('Import'))
  expect(await heading('Where are your games?')).toHaveFocus()
  expect(screen.getByText('Originals stay untouched')).toBeVisible()
  expect(button('Scan source')).toBeDisabled()
})

test('a connected card can be chosen, an offline share can not', async () => {
  const { user } = await openApp()
  await user.click(button('Import'))
  const card = await screen.findByRole('button', { name: /^RETRO/ })
  await user.click(card)
  expect(card).toHaveAttribute('aria-pressed', 'true')
  expect(button('Scan source')).toBeEnabled()
  expect(screen.queryByText('Studio NAS')).toBeNull()
})

test('a single file and a separate media folder are scanned together', async () => {
  const { user, api } = await openApp({
    arrange: (world) => (world.picks = ['/Games/Sunward (USA).sfc', '/Games/Covers']),
  })
  const scanSource = vi.spyOn(api, 'scanSource')
  await user.click(button('Import'))
  await user.click(button(/^Game file/))
  await user.click(button('Add a separate media folder'))
  expect(await screen.findByText('/Games/Covers')).toBeVisible()
  await user.click(button('Scan source'))
  await heading('1 game ready to import')
  expect(scanSource).toHaveBeenCalledWith({
    path: '/Games/Sunward (USA).sfc',
    mediaPath: '/Games/Covers',
  })
  expect(screen.getByText('Uncertain matches go to Needs attention.')).toBeVisible()
})

test('cancelling the system dialog keeps the source', async () => {
  const { user, world } = await choose('/Volumes/OLD CARD')
  world.picks = [null]
  await user.click(button(/^Local folder/))
  expect(screen.getByRole('heading', { name: 'OLD CARD' })).toBeVisible()
})

test('the scan says what it found so far', async () => {
  await scan('/Volumes/OLD CARD', (world) => (world.tick = 40))
  expect(await heading('Scanning OLD CARD')).toHaveFocus()
  expect(await screen.findByText('1 system · 2 games found so far')).toBeVisible()
})

test('Cancel ends the scan at once and leads back to the source', async () => {
  const { user, api, world } = await scan('/Volumes/OLD CARD', (world) => (world.tick = 60))
  const cancelTask = vi.spyOn(api, 'cancelTask')
  await user.click(await screen.findByRole('button', { name: 'Cancel scan' }))
  expect(await heading('Where are your games?')).toBeVisible()
  expect(cancelTask).toHaveBeenCalledOnce()
  // The ended scan changes nothing, and the next one works.
  world.tick = 5
  await user.click(button('Scan source'))
  await heading('3 games ready to import')
  expect(screen.queryByRole('alert')).toBeNull()
  expect(world.reports).toHaveLength(1)
})

test('leaving Import ends the scan', async () => {
  const { user, api } = await scan('/Volumes/OLD CARD', (world) => (world.tick = 60))
  const cancelTask = vi.spyOn(api, 'cancelTask')
  await user.click(button('Back to vault'))
  expect(cancelTask).toHaveBeenCalledOnce()
})

test.each([
  ['/Games/Empty', 'Nothing found', false],
  ['/Games/Private', 'Cannot read this location', true],
  ['/Volumes/Archive/Retro Vault', 'This is the open vault', false],
])('%s gives the problem "%s"', async (path, title, retry) => {
  const { user } = await scan(path)
  await heading(title)
  expect(screen.getByText(/Your files are unchanged\.$/)).toBeVisible()
  expect(screen.getByText(path)).toBeVisible()
  expect(screen.queryByRole('button', { name: 'Retry' }) !== null).toBe(retry)
  await user.click(button('Choose another source'))
  await heading('Where are your games?')
})

test('a folder that the settings name and that is gone can be chosen', async () => {
  const { user, api, world } = await scan('/Games/Moved')
  const scanSource = vi.spyOn(api, 'scanSource')
  await heading('Where is the artwork?')
  expect(screen.getByText(/name \/card\/media\./)).toBeVisible()
  world.picks = ['/Games/Covers']
  await user.click(button('Choose folder'))
  await heading('Which system is this?')
  expect(scanSource).toHaveBeenCalledWith({
    path: '/Games/Moved',
    mediaPath: null,
    folders: { '/card/media': '/Games/Covers' },
  })
})

test('an import goes on without artwork that is gone', async () => {
  const { user } = await scan('/Games/Moved')
  await user.click(await screen.findByRole('button', { name: 'Go on without artwork' }))
  await heading('Which system is this?')
})

test('a folder dropped on the window is scanned', async () => {
  const { world } = await openApp()
  world.emit('drop', ['/Volumes/OLD CARD'])
  await heading('3 games ready to import')
})

test('a folder dropped while another task is open changes nothing', async () => {
  const { user, world } = await openApp()
  await user.click(button('Export'))
  world.emit('drop', ['/Volumes/OLD CARD'])
  await heading('Export')
  expect(screen.queryByRole('heading', { name: /OLD CARD/ })).toBeNull()
})

test('a second dropped folder replaces the scan of the first', async () => {
  const { world } = await openApp({ arrange: (world) => (world.tick = 30) })
  world.emit('drop', ['/Volumes/OLD CARD'])
  await heading('Scanning OLD CARD')
  world.emit('drop', ['/Games/Shelf'])
  await heading('Scanning Shelf')
  await heading('Which system is this?')
})

test('a known layout shows its evidence', async () => {
  await scan('/Volumes/OLD CARD')
  await heading('3 games ready to import')
  expect(value('Format')).toHaveTextContent('ES-DE 3.4.0')
  expect(value('Recognised by')).toHaveTextContent('ES-DE/gamelists, ES-DE/downloaded_media')
})

test('LaunchBox gives its games, and says that edits and artwork stay behind', async () => {
  await scan('/Games/LaunchBox')
  await heading('3 games ready to import')
  expect(screen.getByText('Game files only')).toBeVisible()
  const items = screen.getAllByRole('listitem').map((item) => item.textContent)
  expect(items).toEqual(expect.arrayContaining(['Titles and other edits', 'Favourites', 'Artwork']))
})

test('an unknown folder keeps the import off until it has a system', async () => {
  const { user } = await scan('/Games/Shelf')
  await heading('Which system is this?')
  expect(screen.getByText(/Sunward \(USA\).*Golden Vista.*Quiet Planet/)).toBeVisible()
  expect(screen.getByText('Found: file type of one console')).toBeVisible()
  expect(start()).toBeDisabled()
  await user.click(button('Use Super Nintendo'))
  await heading('3 games ready to import')
  expect(start()).toBeEnabled()
  await answer(user, 'PlayStation')
  await waitFor(() => expect(value('Space needed')).toHaveTextContent('990 MB'))
})

test('an unknown folder can be left out', async () => {
  const { user } = await scan('/Games/Shelf')
  await heading('Which system is this?')
  await answer(user, 'Leave out')
  await heading('No games to import')
  expect(screen.getByLabelText('Family picks · 3 games')).not.toBeChecked()
  expect(value('Left out')).toHaveTextContent('3')
  expect(start()).toBeDisabled()
  await user.click(screen.getByLabelText('Family picks · 3 games'))
  await heading('Which system is this?')
})

test('questions come before the folders that are clear', async () => {
  await scan('/Games/Shelf', (_, api) =>
    changePlans(api, ({ groups, choices }) => ({
      groups: [{ ...groups[0]!, id: 'gba', folder: 'gba', system: 'gba' }, ...groups],
      choices: {
        ...choices,
        groups: [{ id: 'gba', system: 'gba', included: true }, ...choices.groups],
      },
    })),
  )
  await heading('Which system is this?')
  const folders = screen.getAllByRole('checkbox').map((box) => box.parentElement!.textContent)
  expect(folders).toEqual(['Family picks · 3 games', 'Game Boy Advance · 3 games'])
})

test('a recognised system can be corrected', async () => {
  const { user } = await scan('/Volumes/OLD CARD')
  await user.click(await screen.findByRole('button', { name: 'Change system of snes' }))
  await user.selectOptions(screen.getByLabelText('System of snes'), 'Game Boy')
  expect(await screen.findByLabelText('Game Boy · 3 games')).toBeChecked()
})

test('videos have their own size and can stay behind', async () => {
  const { user } = await scan('/Volumes/OLD CARD')
  await heading('3 games ready to import')
  expect(screen.getByText('3 files · 72 MB')).toBeVisible()
  expect(value('Cover')).toHaveTextContent('3 files · 3 MB')
  expect(value('Space needed')).toHaveTextContent('82.5 MB')
  await user.click(screen.getByLabelText('Videos'))
  await waitFor(() => expect(value('Space needed')).toHaveTextContent('10.5 MB'))
  await user.click(screen.getByLabelText('Videos'))
  await waitFor(() => expect(value('Space needed')).toHaveTextContent('82.5 MB'))
})

test('settings, system files and excluded files are named', async () => {
  await scan('/Volumes/OLD CARD', (_, api) =>
    changePlans(api, () => ({
      systemFiles: ['one.bin', 'two.bin', 'three.bin', 'four.bin', 'five.bin'],
    })),
  )
  await heading('3 games ready to import')
  expect(value('System files')).toHaveTextContent('one.bin, two.bin, three.bin and 2 more')
  expect(value('Emulator settings')).toHaveTextContent('snes9x.opt')
  expect(value('Can hold a login')).toHaveTextContent('es_settings.xml')
})

test('saved games are said to stay on the card before anything is copied', async () => {
  await scan('/Volumes/OLD CARD')
  await screen.findByText('Keep your original card')
  expect(screen.getByText(/They stay on OLD CARD and will not be copied/)).toBeVisible()
})

test('the first import asks for the folder of the vault and opens it', async () => {
  const { user, world } = await scan('/Volumes/OLD CARD', noVault)
  await heading('3 games ready to import')
  expect(start()).toBeDisabled()
  expect(screen.getByRole('status')).toHaveTextContent('Choose a folder for your vault first.')
  world.picks = ['/Volumes/External/New Vault']
  await user.click(button('Choose vault folder'))
  expect(await screen.findByText('/Volumes/External/New Vault')).toBeVisible()
  await waitFor(() => expect(start()).toBeEnabled())
  await user.click(start())
  await user.click(await screen.findByRole('button', { name: 'View imported games' }))
  expect(await screen.findByText(/^3 games ·/)).toBeVisible()
})

test('too little space offers another drive the first time', async () => {
  const { user, world } = await scan('/Volumes/OLD CARD', noVault)
  await heading('3 games ready to import')
  world.picks = ['/Volumes/USB/New Vault', '/Volumes/External/New Vault']
  await user.click(button('Choose vault folder'))
  await heading('You need 78.5 MB more space')
  expect(screen.getByText('Choose a vault folder on another drive.')).toBeVisible()
  expect(start()).toBeDisabled()
  await user.click(button('Choose another folder'))
  await heading('3 games ready to import')
})

test('too little space offers fewer systems when there is a vault', async () => {
  await scan('/Volumes/OLD CARD', (_, api) =>
    changePlans(api, ({ neededBytes }) => ({
      freeBytes: neededBytes - 1024 ** 2,
      blockers: ['space'],
    })),
  )
  await heading('You need 1 MB more space')
  expect(screen.getByText('Leave out some systems or the videos.')).toBeVisible()
  expect(screen.queryByRole('button', { name: /vault folder|another folder/ })).toBeNull()
})

test('a library that was imported before has nothing new', async () => {
  const { user, world } = await scan('/Volumes/OLD CARD')
  await heading('3 games ready to import')
  await user.click(start())
  await user.click(await screen.findByRole('button', { name: 'View imported games' }))
  world.emit('drop', ['/Volumes/OLD CARD'])
  await heading('Already in your vault')
  expect(value('Already here')).toHaveTextContent('3')
  expect(start()).toBeDisabled()
})

test('an import can be stopped while it still compares files', async () => {
  let refuse = (_: unknown) => {}
  const cancel = vi.fn(async () => refuse({ kind: 'cancelled', message: 'stopped' }))
  const { user } = await scan('/Volumes/OLD CARD', (_, api) => {
    api.startImport = () => new Promise((_, reject) => (refuse = reject))
    api.cancelTask = cancel
  })
  await heading('3 games ready to import')
  await user.click(start())
  await user.click(button('Stop'))
  expect(cancel).toHaveBeenCalledWith('copy')
  await waitFor(() => expect(start()).toBeEnabled())
  expect(screen.queryByRole('button', { name: 'Stop' })).toBeNull()
  expect(screen.queryByRole('alert')).toBeNull()
})

test('a library that brings back lost files says how many', async () => {
  await scan('/Volumes/OLD CARD', (_, api) =>
    changePlans(api, () => ({ newGames: 0, existingGames: 3, restoredFiles: 2, blockers: [] })),
  )
  expect(await heading('2 files to put back')).toHaveFocus()
  expect(value('Files put back')).toHaveTextContent('2')
  expect(start()).toBeEnabled()
})

test('a refused start says why and stays on the review', async () => {
  const { user } = await scan('/Volumes/OLD CARD', (_, api) => {
    api.startImport = () => Promise.reject({ kind: 'refused', message: 'The card was changed.' })
  })
  await heading('3 games ready to import')
  await user.click(start())
  expect(await screen.findByRole('alert')).toHaveTextContent('The card was changed.')
  await waitFor(() => expect(start()).toBeEnabled())
})

test('the whole import works with the keyboard', async () => {
  const { user, world } = await openApp()
  world.picks = ['/Volumes/OLD CARD']
  const press = async (name: string | RegExp) => {
    const target = await screen.findByRole('button', { name })
    await waitFor(() => expect(target).toBeEnabled())
    for (let i = 0; i < 60 && document.activeElement !== target; i++) await user.tab()
    expect(target).toHaveFocus()
    await user.keyboard('{Enter}')
  }
  for (const name of ['Import', /^Local folder/, 'Scan source', 'Start import']) await press(name)
  await press('View imported games')
  expect(within(await screen.findByRole('grid')).getAllByRole('row')).toHaveLength(4)
})

test('the first import offers the game database, and goes on without it', async () => {
  const { user } = await choose('/Volumes/OLD CARD', noVault)
  expect(await screen.findByRole('region', { name: 'Game database' })).toHaveTextContent('48 MB')
  await user.click(button('Not now'))
  expect(screen.queryByRole('region', { name: 'Game database' })).toBeNull()
  await user.click(button('Scan source'))
  await heading('3 games ready to import')
})

test('a later import does not offer the game database', async () => {
  await choose('/Volumes/OLD CARD')
  expect(await heading('OLD CARD')).toBeVisible()
  expect(screen.queryByRole('region', { name: 'Game database' })).toBeNull()
})

test('without a game database the review says where names come from', async () => {
  await scan('/Volumes/OLD CARD')
  await heading('3 games ready to import')
  expect(screen.getByText('No game database installed')).toBeVisible()
})

test('with a game database the review says nothing about it', async () => {
  await scan('/Volumes/OLD CARD', (world) => (world.gameDatabase = true))
  await heading('3 games ready to import')
  expect(screen.queryByText('No game database installed')).toBeNull()
})

test('an arcade list is read with the source at once, and the choices stay', async () => {
  const { user, world, api } = await scan('/Games/Cabinet', noVault)
  await heading('3 games ready to import')
  world.picks = ['/Games/Vault', '/Games/sets.dat']
  await user.click(button('Choose vault folder'))
  await screen.findByText('/Games/Vault')
  const scanSource = vi.spyOn(api, 'scanSource')
  await user.click(button('Choose arcade list'))
  expect(await screen.findByText('/Games/sets.dat')).toBeVisible()
  expect(scanSource).toHaveBeenCalledOnce()
  expect(screen.getByText('/Games/Vault')).toBeVisible()
  await user.click(button('Go on without a list'))
  expect(await screen.findByText('No arcade list chosen')).toBeVisible()
})
