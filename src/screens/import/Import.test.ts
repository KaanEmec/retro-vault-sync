import { screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import type { World } from '../../lib/mock'
import type { ImportPlan } from '../../lib/types'
import { app } from '../../lib/app.svelte'
import { openApp, railItem } from '../../open-app'
import { wizard } from './wizard.svelte'

type User = Awaited<ReturnType<typeof openApp>>['user']

const heading = (name: string | RegExp) => screen.findByRole('heading', { name })
const button = (name: string | RegExp) => screen.getByRole('button', { name })
const start = () => button('Start import')
const next = () => button('Continue')
const what = (source: string) => heading(`What do you want from ${source}?`)
const dock = () => document.querySelector<HTMLElement>('.dock')!
const steps = () =>
  within(screen.getByRole('list', { name: 'Steps' }))
    .getAllByRole('listitem')
    .map((step) => step.textContent!.replace(/\d/g, '').trim())
const noVault = (world: World) => (world.vault = { state: 'none' })
const withDatabase = (world: World) => (world.gameDatabase = true)
/** The value beside a name in a list of facts, such as `System files`. */
const value = (name: string) => screen.getByText(name).nextElementSibling
/** The number beside a part of the collection bar, such as `New`. */
const part = (name: string) =>
  screen.getByText(name, { selector: '.split-bar li' }).querySelector('b')!.textContent

/** Opens Import and chooses a folder from the system's own dialog, which starts reading. */
async function read(path: string, arrange?: (world: World, api: Api) => void) {
  const opened = await openApp({
    arrange(world, api) {
      world.picks = [path]
      arrange?.(world, api)
    },
  })
  await opened.user.click(await screen.findByRole('button', { name: /^Import( my games|$)/ }))
  await opened.user.click(await screen.findByRole('button', { name: /^Local folder/ }))
  return opened
}
/** Reads a source and waits for the second page. */
async function arrive(path: string, arrange?: (world: World, api: Api) => void) {
  const opened = await read(path, arrange)
  await what(path.split('/').at(-1)!)
  return opened
}
const answer = (user: User, system: string) =>
  user.selectOptions(screen.getByLabelText('System of Family picks'), system)
/** Changes what the engine answers, for situations that the invented sources don't have. */
function changePlans(api: Api, change: (plan: ImportPlan) => Partial<ImportPlan>) {
  const { scanSource, planImport } = api
  const changed = (plan: ImportPlan) => ({ ...plan, ...change(plan) })
  api.scanSource = async (request) => changed(await scanSource(request))
  api.planImport = async (id, choices) => changed(await planImport(id, choices))
}
async function route(user: User, name: RegExp) {
  await user.click(screen.getByRole('radio', { name }))
  await waitFor(() => expect(screen.getByRole('radio', { name })).toBeChecked())
}
const rows = () => within(screen.getByRole('listbox')).getAllByRole('option')
async function choose(user: User) {
  await route(user, /^Only a part/)
  await user.click(next())
  await heading('Choose games')
}
/** The first answer of the engine leaves out the first game, as the last import did. */
function leaveOutFirst(api: Api) {
  const { scanSource } = api
  api.scanSource = async (request) => {
    const plan = await scanSource(request)
    const { games } = await api.importGames(plan.scanId, plan.choices.groups)
    return { ...plan, choices: { ...plan.choices, leftOut: [games[0]!.id] } }
  }
}
/** The engine's next answer fails. */
function failOnce(api: Api) {
  const { planImport } = api
  api.planImport = async () => {
    api.planImport = planImport
    throw { kind: 'refused', message: 'The engine stopped.' }
  }
}
/** Sets one rule for everything, on the page Import rules. */
async function rule(user: User, name: string) {
  await heading('Import rules')
  await user.selectOptions(screen.getByLabelText('Preset for media and details'), name)
}
/** The number on a tile of the review, such as `New games`. */
const stat = (name: string) =>
  within(document.querySelector<HTMLElement>('.stats')!).getByText(name).nextElementSibling!
    .textContent

describe('source', () => {
  test('connected cards, a folder and a file can be chosen, an offline share can not', async () => {
    const { user } = await openApp()
    await user.click(button('Import'))
    expect(await heading('Where are your games?')).toHaveFocus()
    expect(screen.getByText('Your originals are only read, never changed.')).toBeVisible()
    expect(button(/^RETRO/)).toBeVisible()
    expect(button(/^Game file/)).toBeVisible()
    expect(screen.queryByText('Studio NAS')).toBeNull()
    expect(screen.queryByRole('button', { name: /Continue|Start import/ })).toBeNull()
  })

  test('a single file and a separate media folder are read together', async () => {
    const { user, api } = await openApp({
      arrange: (world) => (world.picks = ['/Games/Covers', '/Games/Sunward (USA).sfc']),
    })
    const scanSource = vi.spyOn(api, 'scanSource')
    await user.click(button('Import'))
    await user.click(button('Add a separate media folder'))
    expect(await screen.findByText(/\/Games\/Covers/)).toBeVisible()
    await user.click(button(/^Game file/))
    await what('Sunward (USA).sfc')
    expect(scanSource).toHaveBeenCalledWith({
      path: '/Games/Sunward (USA).sfc',
      mediaPath: '/Games/Covers',
    })
    expect(screen.getByText('Uncertain matches go to Needs attention.')).toBeVisible()
  })

  test('going back keeps the reading, and cancelling the dialog keeps the source', async () => {
    const { user, world, api } = await arrive('/Volumes/OLD CARD')
    await user.click(button('Back'))
    await heading('Where are your games?')
    world.picks = [null]
    await user.click(button(/^Local folder/))
    expect(button(/^Local folder/)).toHaveTextContent('/Volumes/OLD CARD')
    const scanSource = vi.spyOn(api, 'scanSource')
    await user.click(next())
    await what('OLD CARD')
    expect(scanSource).not.toHaveBeenCalled()
  })

  test('a card with two launchers names the other one, and one click reads it instead', async () => {
    const { user, api } = await arrive('/Volumes/SHARED CARD')
    expect(screen.getByText('1 system, 3 games · ES-DE 3.4.0')).toBeVisible()
    const others = within(screen.getByRole('group', { name: 'Other launchers here' }))
    expect(others.getByText('Also recognised here: MinUI')).toBeVisible()
    // One that the app can't read is named and has nothing to click.
    expect(others.getByText('Also recognised here: RetroArch')).toBeVisible()
    expect(others.getAllByRole('button')).toHaveLength(1)

    const scanSource = vi.spyOn(api, 'scanSource')
    await user.click(others.getByRole('button', { name: 'Read MinUI instead' }))
    await screen.findByText('1 system, 1 game · MinUI')
    const library = { product: 'minui', root: '/Volumes/SHARED CARD' }
    const request = { path: '/Volumes/SHARED CARD', mediaPath: null, library }
    expect(scanSource).toHaveBeenLastCalledWith(request)
    expect(button('Read ES-DE instead')).toBeVisible()
    expect(screen.queryByText('Also recognised here: MinUI')).toBeNull()

    // Another reading of the same source keeps the launcher, and another source forgets it.
    wizard.setMediaPath('/Games/Covers')
    await user.click(button('Back'))
    wizard.setMediaPath(null)
    await screen.findByText('1 system, 1 game · MinUI')
    expect(scanSource).toHaveBeenLastCalledWith(request)
    wizard.choose('/Volumes/OLD CARD')
    await what('OLD CARD')
    expect(scanSource).toHaveBeenLastCalledWith({ path: '/Volumes/OLD CARD', mediaPath: null })
    expect(screen.queryByRole('group', { name: 'Other launchers here' })).toBeNull()
  })

  test('when the first launcher has a problem, the other one can still be read', async () => {
    const { user } = await read('/Volumes/SHARED CARD', (_, api) => {
      const { scanSource } = api
      const root = '/Volumes/SHARED CARD/Handheld'
      const other = { product: 'minui', name: 'MinUI', root, place: 'Handheld', canRead: true }
      api.scanSource = async (request) => {
        if (request.library) return scanSource(request)
        throw { kind: 'source_empty', message: 'Nothing.', others: [other] }
      }
    })
    await heading('Nothing found')
    await user.click(button('Read MinUI in Handheld instead'))
    await what('SHARED CARD')
    expect(screen.getByText('1 system, 1 game · MinUI')).toBeVisible()
  })

  test('when the chosen launcher is gone, the page says so and offers the one that is left', async () => {
    const message = 'MinUI is no longer in /Volumes/SHARED CARD.'
    const root = '/Volumes/SHARED CARD'
    const others = [{ product: 'es-de', name: 'ES-DE', root, place: null, canRead: true }]
    const { user } = await arrive(root, (_, api) => {
      const { scanSource } = api
      api.scanSource = async (request) => {
        if (request.library?.product === 'minui') throw { kind: 'source_changed', message, others }
        return scanSource(request)
      }
    })
    await user.click(button('Read MinUI instead'))
    await heading('This source has changed')
    expect(screen.getByText(new RegExp(message))).toBeVisible()
    await user.click(button('Read ES-DE instead'))
    await what('SHARED CARD')
    expect(screen.getByText('1 system, 3 games · ES-DE 3.4.0')).toBeVisible()
  })

  test('reading says what it found so far', async () => {
    await read('/Volumes/OLD CARD', (world) => (world.tick = 40))
    expect(await heading('Reading OLD CARD')).toHaveFocus()
    expect(await screen.findByText('1 system and 2 games found')).toBeVisible()
  })

  test('Cancel ends the reading at once and leads back to the source', async () => {
    const { user, api, world } = await read('/Volumes/OLD CARD', (world) => (world.tick = 60))
    const cancelTask = vi.spyOn(api, 'cancelTask')
    await user.click(await screen.findByRole('button', { name: 'Cancel' }))
    expect(await heading('Where are your games?')).toBeVisible()
    expect(cancelTask).toHaveBeenCalledOnce()
    // The ended reading changes nothing, and the next one works.
    world.tick = 5
    world.picks = ['/Volumes/OLD CARD']
    await user.click(button(/^Local folder/))
    await what('OLD CARD')
    expect(screen.queryByRole('alert')).toBeNull()
  })

  test('Escape ends the reading too', async () => {
    const { user, api } = await read('/Volumes/OLD CARD', (world) => (world.tick = 60))
    const cancelTask = vi.spyOn(api, 'cancelTask')
    await heading('Reading OLD CARD')
    await user.keyboard('{Escape}')
    expect(await heading('Where are your games?')).toBeVisible()
    expect(cancelTask).toHaveBeenCalledOnce()
  })

  test('leaving Import ends the reading', async () => {
    const { user, api } = await read('/Volumes/OLD CARD', (world) => (world.tick = 60))
    const cancelTask = vi.spyOn(api, 'cancelTask')
    await user.click(button('Back to vault'))
    expect(cancelTask).toHaveBeenCalledOnce()
  })

  test.each([
    ['/Games/Empty', 'Nothing found', false],
    ['/Games/Private', 'Cannot read this location', true],
    ['/Volumes/Archive/Retro Vault', 'This is the open vault', false],
  ])('%s gives the problem "%s"', async (path, title, retry) => {
    const { user } = await read(path)
    await heading(title)
    expect(screen.getByText(/Your files are unchanged\.$/)).toBeVisible()
    expect(screen.getByText(path)).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Retry' }) !== null).toBe(retry)
    await user.click(button('Choose another source'))
    await heading('Where are your games?')
  })

  test('a folder that the settings name and that is gone can be chosen', async () => {
    const { user, api, world } = await read('/Games/Moved')
    const scanSource = vi.spyOn(api, 'scanSource')
    await heading('Where is the artwork?')
    expect(screen.getByText(/name \/card\/media\./)).toBeVisible()
    world.picks = ['/Games/Covers']
    await user.click(button('Choose folder'))
    await what('Moved')
    expect(scanSource).toHaveBeenCalledWith({
      path: '/Games/Moved',
      mediaPath: null,
      folders: { '/card/media': '/Games/Covers' },
    })
  })

  test('an import goes on without artwork that is gone', async () => {
    const { user } = await read('/Games/Moved')
    await user.click(await screen.findByRole('button', { name: 'Go on without artwork' }))
    await what('Moved')
  })

  test('an import goes on without the games of a drive that is away', async () => {
    const { user, api } = await read('/Games/Drive away')
    const scanSource = vi.spyOn(api, 'scanSource')
    await heading('Where are the games?')
    expect(screen.getByText(/keeps 124 games in E:\\\./)).toBeVisible()
    await user.click(button('Go on without these games'))
    await what('Drive away')
    expect(scanSource).toHaveBeenCalledWith({
      path: '/Games/Drive away',
      mediaPath: null,
      folders: { 'E:\\': '' },
    })
  })

  test('games outside the chosen folder are read only after a yes', async () => {
    const { user, api } = await read('/Games/RetroArch')
    const scanSource = vi.spyOn(api, 'scanSource')
    await heading('Where are the games?')
    expect(screen.getByText(/keeps 31 games in D:\\Games\. That is outside/)).toBeVisible()
    expect(screen.getByText('It is a link to E:\\Collection\\Games')).toBeVisible()
    await user.click(button('Use this folder'))
    await what('RetroArch')
    expect(scanSource).toHaveBeenCalledWith({
      path: '/Games/RetroArch',
      mediaPath: null,
      folders: { 'D:\\Games': 'D:\\Games' },
    })
  })

  test('a library that has nothing without its games offers no way on without them', async () => {
    await read('/Games/Games moved')
    await heading('Where are the games?')
    expect(button('Choose folder')).toBeVisible()
    expect(screen.queryByRole('button', { name: /Go on without/ })).toBeNull()
  })

  test('a folder dropped on the window is read', async () => {
    const { world } = await openApp()
    world.emit('drop', ['/Volumes/OLD CARD'])
    await what('OLD CARD')
  })

  test('a folder dropped while another task is open changes nothing', async () => {
    const { user, world } = await openApp()
    await user.click(button('Export'))
    world.emit('drop', ['/Volumes/OLD CARD'])
    await heading('Export')
    expect(screen.queryByRole('heading', { name: /OLD CARD/ })).toBeNull()
  })

  test('a second dropped folder replaces the reading of the first', async () => {
    const { world } = await openApp({ arrange: (world) => (world.tick = 30) })
    world.emit('drop', ['/Volumes/OLD CARD'])
    await heading('Reading OLD CARD')
    world.emit('drop', ['/Games/Shelf'])
    await heading('Reading Shelf')
    await what('Shelf')
  })

  test('the game database is offered beside the source until it is there', async () => {
    const { user } = await openApp()
    await user.click(button('Import'))
    const offer = await screen.findByRole('region', { name: 'Game database' })
    expect(offer).toHaveTextContent('Add the game database?')
    expect(offer).toHaveTextContent('48 MB')
    await user.click(button('Not now'))
    expect(screen.queryByRole('region', { name: 'Game database' })).toBeNull()
  })

  test('with a game database nothing is offered', async () => {
    const { user } = await openApp({ arrange: withDatabase })
    await user.click(button('Import'))
    await heading('Where are your games?')
    expect(screen.queryByRole('button', { name: /^Download/ })).toBeNull()
  })
})

describe('what to import', () => {
  test('Everything is two steps: Start import is on the second page', async () => {
    const { user } = await arrive('/Volumes/OLD CARD')
    expect(steps()).toEqual(['Source', 'What to import'])
    expect(screen.getByRole('radio', { name: /^Everything/ })).toBeChecked()
    const saves = 'Saved games on OLD CARD are copied into the vault too. Nothing there changes.'
    expect(screen.getByText(saves)).toBeVisible()
    // The save state can stay there.
    const states = screen.getByRole('switch', { name: 'Copy the 1 save state too' })
    expect(states).toBeChecked()
    states.focus()
    await user.keyboard(' ')
    await waitFor(() => expect(states).not.toBeChecked())
    await user.click(start())
    await user.click(await screen.findByRole('button', { name: 'View imported games' }))
    expect(await screen.findByText(/^3 games ·/)).toBeVisible()
  })

  test('a known layout shows its format, and what it was recognised by', async () => {
    await arrive('/Volumes/OLD CARD')
    expect(screen.getByText(/ES-DE 3\.4\.0/)).toHaveTextContent('1 system, 3 games')
    expect(screen.getByText('Recognised by ES-DE/gamelists, ES-DE/downloaded_media')).toBeVisible()
  })

  test('the collection bar says what is new, in the vault and familiar', async () => {
    await arrive('/Volumes/BIG CARD')
    expect(screen.getByText(/^100 systems, 20,000 games, 6 game lists/)).toBeVisible()
    expect(part('New')).toBe('19,958')
    expect(part('In your vault')).toBe('36')
    expect(part('Look familiar')).toBe('6')
    expect(screen.getByRole('radio', { name: /^Everything/ })).toHaveAccessibleName(/19,964 games$/)
  })

  test('Playnite gives its games, and says that edits and artwork stay behind', async () => {
    await arrive('/Games/Playnite')
    expect(screen.getByText('Game files only')).toBeVisible()
    expect(screen.getByText(/Titles and other edits, Favourites and Artwork stay/)).toBeVisible()
  })

  test('an unknown folder keeps the import off until it has a system', async () => {
    const { user } = await arrive('/Games/Shelf')
    expect(screen.getByText('Which system is “Family picks”?')).toBeVisible()
    expect(screen.getByText(/Sunward \(USA\).*Golden Vista.*Quiet Planet/)).toBeVisible()
    expect(screen.getByText('Found: file type of one console')).toBeVisible()
    expect(start()).toBeDisabled()
    expect(dock()).toHaveTextContent('Answer the questions about your folders first.')
    await user.click(button('Use Super Nintendo'))
    await waitFor(() => expect(start()).toBeEnabled())
    // The question stays, so that the answer can change.
    await answer(user, 'PlayStation')
    await waitFor(() => expect(dock()).toHaveTextContent('990 MB of'))
  })

  test('a numbered artwork folder is asked for once, with pictures from it', async () => {
    const { user } = await arrive('/Volumes/OLD CARD', (_world, api) =>
      changePlans(api, (plan) => {
        const kind = plan.choices.artwork['MAME/Artwork1'] ?? null
        const examples = [
          { picture: 0, game: 'Sunward' },
          { picture: 16, game: 'Golden Vista' },
        ]
        return {
          artwork: [
            { id: 'MAME/Artwork1', folder: 'MAME', name: 'Artwork1', files: 2, examples, kind },
          ],
          blockers: kind ? plan.blockers : ['question'],
        }
      }),
    )
    expect(screen.getByText('What does Artwork1 of “MAME” show?')).toBeVisible()
    expect(screen.getByText('2 pictures. Your answer is for all of them.')).toBeVisible()
    expect(screen.getByRole('img', { name: 'Golden Vista' })).toHaveAttribute('src')
    expect(start()).toBeDisabled()
    const kind = screen.getByLabelText('Kind of Artwork1 of MAME')
    expect(within(kind).queryByRole('option', { name: 'Video' })).toBeNull()
    await user.selectOptions(kind, '3D box')
    await waitFor(() => expect(start()).toBeEnabled())
    expect(wizard.choices!.artwork).toEqual({ 'MAME/Artwork1': 'box_3d' })
    // The question stays, so that the answer can change.
    expect(screen.getByLabelText('Kind of Artwork1 of MAME')).toHaveDisplayValue('3D box')
  })

  test('an unknown folder can be left out', async () => {
    const { user } = await arrive('/Games/Shelf')
    await answer(user, 'Leave it out')
    await waitFor(() => expect(dock()).toHaveTextContent('There is nothing to import.'))
    expect(start()).toBeDisabled()
  })

  test('videos have their own size and can stay behind', async () => {
    const { user } = await arrive('/Volumes/OLD CARD')
    const videos = screen.getByRole('switch', { name: 'Videos' })
    expect(videos.closest('label')).toHaveTextContent('72 MB')
    expect(dock()).toHaveTextContent('82.5 MB of 2 TB free')
    await user.click(videos)
    await waitFor(() => expect(dock()).toHaveTextContent('10.5 MB of 2 TB free'))
    expect(videos.closest('label')).toHaveTextContent('Left out')
    await user.click(videos)
    await waitFor(() => expect(dock()).toHaveTextContent('82.5 MB of 2 TB free'))
  })

  test('artwork of missing games stays out unless one switch is turned on', async () => {
    const { user, api } = await arrive('/Volumes/OLD CARD')
    const artwork = screen.getByRole('switch', { name: 'Artwork of games that aren’t here' })
    expect(artwork).not.toBeChecked()
    expect(artwork.closest('label')).toHaveTextContent(/12 files\. .*3 MB/)
    expect(dock()).toHaveTextContent('82.5 MB of 2 TB free')
    await user.click(artwork)
    await waitFor(() => expect(dock()).toHaveTextContent('85.5 MB of 2 TB free'))
    const startImport = vi.spyOn(api, 'startImport')
    await user.click(start())
    await waitFor(() => expect(startImport).toHaveBeenCalledOnce())
    expect(startImport.mock.calls[0]![1].keepUnmatched).toBe(true)
  })

  test('a collection whose artwork all has a game has no line for it', async () => {
    await arrive('/Games/Shelf')
    expect(screen.queryByRole('switch', { name: /^Artwork of games/ })).toBeNull()
  })

  test('a collection without videos has no line for them', async () => {
    await arrive('/Games/Shelf')
    expect(screen.queryByRole('switch', { name: 'Videos' })).toBeNull()
  })

  test('settings, system files and excluded files are named', async () => {
    const { user } = await arrive('/Volumes/OLD CARD', (_, api) =>
      changePlans(api, () => ({
        systemFiles: ['one.bin', 'two.bin', 'three.bin', 'four.bin', 'five.bin'],
      })),
    )
    expect(screen.getByText(/5 system files · 1 emulator setting · 1 file stays/)).toBeVisible()
    await user.click(button('Show'))
    await screen.findByRole('dialog', { name: 'Other files' })
    expect(value('System files')).toHaveTextContent('one.bin, two.bin, three.bin and 2 more')
    expect(value('Emulator settings')).toHaveTextContent('snes9x.opt')
    expect(value('Can hold a login')).toHaveTextContent('es_settings.xml')
  })

  test('the first import asks for the folder of the vault and opens it', async () => {
    const { user, world } = await arrive('/Volumes/OLD CARD', noVault)
    expect(start()).toBeDisabled()
    expect(dock()).toHaveTextContent('Choose a folder for your vault first.')
    world.picks = ['/Volumes/External/New Vault']
    await user.click(button('Choose vault folder'))
    expect(await screen.findByText('/Volumes/External/New Vault')).toBeVisible()
    await waitFor(() => expect(start()).toBeEnabled())
    await user.click(start())
    await user.click(await screen.findByRole('button', { name: 'View imported games' }))
    expect(await screen.findByText(/^3 games ·/)).toBeVisible()
  })

  test('too little space offers another drive the first time', async () => {
    const { user, world } = await arrive('/Volumes/OLD CARD', noVault)
    world.picks = ['/Volumes/USB/New Vault', '/Volumes/External/New Vault']
    await user.click(button('Choose vault folder'))
    await waitFor(() =>
      expect(dock()).toHaveTextContent('Not enough space. Choose a vault folder on another drive.'),
    )
    expect(dock()).toHaveTextContent('82.5 MB needed, 78.5 MB too much')
    expect(start()).toBeDisabled()
    await user.click(button('Choose another folder'))
    await waitFor(() => expect(start()).toBeEnabled())
  })

  test('too little space offers fewer systems when there is a vault', async () => {
    await arrive('/Volumes/OLD CARD', (_, api) =>
      changePlans(api, ({ neededBytes }) => ({
        freeBytes: neededBytes - 1024 ** 2,
        blockers: ['space'],
      })),
    )
    expect(dock()).toHaveTextContent(
      'Not enough space. Choose Only a part, or leave out the videos.',
    )
    expect(screen.queryByRole('button', { name: /vault folder|another folder/ })).toBeNull()
  })

  test('a collection that was imported before brings only media', async () => {
    const { user, world } = await arrive('/Volumes/OLD CARD')
    await user.click(start())
    await user.click(await screen.findByRole('button', { name: 'View imported games' }))
    world.emit('drop', ['/Volumes/OLD CARD'])
    await what('OLD CARD')
    expect(screen.queryByRole('radio', { name: /^Everything/ })).toBeNull()
    expect(screen.getByRole('radio', { name: /^Media and details/ })).toBeChecked()
    expect(part('In your vault')).toBe('3')
    // Its saves may have changed since, so they come again and are named here too.
    expect(screen.getByText(/^Saved games on OLD CARD are copied into the vault/)).toBeVisible()
    expect(next()).toBeEnabled()
  })

  test('a collection that brings back lost files says how many', async () => {
    await arrive('/Volumes/OLD CARD', (_, api) => changePlans(api, () => ({ restoredFiles: 2 })))
    expect(screen.getByText('2 files to put back')).toBeVisible()
  })

  test('a refused start says why and stays on the page', async () => {
    const { user } = await arrive('/Volumes/OLD CARD', (_, api) => {
      api.startImport = () => Promise.reject({ kind: 'refused', message: 'The card was changed.' })
    })
    await user.click(start())
    expect(await screen.findByRole('alert')).toHaveTextContent('The card was changed.')
    await waitFor(() => expect(start()).toBeEnabled())
  })

  test('an arcade list is read with the source at once, and the choices stay', async () => {
    const { user, world, api } = await arrive('/Games/Cabinet', noVault)
    world.picks = ['/Games/Vault', '/Games/sets.dat']
    await user.click(button('Choose vault folder'))
    await screen.findByText('/Games/Vault')
    const scanSource = vi.spyOn(api, 'scanSource')
    await user.click(button('Choose arcade list'))
    expect(await screen.findByText('/Games/sets.dat')).toBeVisible()
    expect(scanSource).not.toHaveBeenCalled()
    expect(screen.getByText('/Games/Vault')).toBeVisible()
    await user.click(button('Go on without a list'))
    expect(await screen.findByText('No arcade list chosen')).toBeVisible()
  })
})

describe('when something changes', () => {
  test('a failed answer goes back to the last one the engine took', async () => {
    const { user, api } = await arrive('/Volumes/OLD CARD')
    failOnce(api)
    await user.click(screen.getByRole('switch', { name: 'Videos' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('The engine stopped.')
    expect(screen.getByRole('switch', { name: 'Videos' })).toBeChecked()
    await waitFor(() => expect(start()).toBeEnabled())
  })

  test('a failed answer takes back the ticks too', async () => {
    const { user, api } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    await user.click(screen.getByRole('checkbox', { name: 'Select Game Boy' }))
    await waitFor(() => expect(next()).toBeEnabled())
    failOnce(api)
    await user.click(screen.getByRole('checkbox', { name: 'Select Game Gear' }))
    await screen.findByRole('alert')
    await waitFor(() => expect(dock()).toHaveTextContent('720 games selected'))
    expect(screen.getByRole('checkbox', { name: 'Select Game Gear' })).not.toBeChecked()
    await waitFor(() => expect(next()).toBeEnabled())
  })

  test('a limited import whose first answer fails stops at the source', async () => {
    const { user, world, api } = await openApp()
    await user.click(railItem('Super Nintendo'))
    await user.click(await screen.findByRole('button', { name: 'Add media to Super Nintendo' }))
    failOnce(api)
    world.picks = ['/Volumes/BIG CARD']
    await user.click(await screen.findByRole('button', { name: /^Local folder/ }))
    expect(await screen.findByRole('button', { name: 'Choose another source' })).toBeVisible()
    expect(screen.queryByRole('heading', { name: /What do you want/ })).toBeNull()
  })

  test('another media folder reads the source again', async () => {
    const { user, world, api } = await arrive('/Volumes/OLD CARD')
    await user.click(button('Back'))
    const scanSource = vi.spyOn(api, 'scanSource')
    world.picks = ['/Games/Covers']
    await user.click(await screen.findByRole('button', { name: 'Add a separate media folder' }))
    await what('OLD CARD')
    expect(scanSource).toHaveBeenCalledWith({
      path: '/Volumes/OLD CARD',
      mediaPath: '/Games/Covers',
    })
  })

  test('the game database installed after reading reads the source again', async () => {
    const { user, api } = await arrive('/Volumes/BIG CARD')
    await user.click(button('Back'))
    const scanSource = vi.spyOn(api, 'scanSource')
    await user.click(await screen.findByRole('button', { name: /^Download/ }))
    await what('BIG CARD')
    expect(scanSource).toHaveBeenCalledOnce()
  })
})

describe('a game database that arrives later', () => {
  /** The download ends when the test says so. */
  function slowDownload(world: World, api: Api) {
    let finish = () => {}
    api.downloadGameDatabase = () =>
      new Promise<void>((resolve) => {
        finish = () => {
          world.gameDatabase = true
          resolve()
        }
      })
    return () => finish()
  }

  test('after the reading, What to import offers to read again and keeps every answer', async () => {
    let finish = () => {}
    const { user, api } = await openApp({
      arrange: (world, api) => {
        world.picks = ['/Volumes/OLD CARD']
        finish = slowDownload(world, api)
      },
    })
    await user.click(button('Import'))
    await user.click(await screen.findByRole('button', { name: /^Download/ }))
    await user.click(button(/^Local folder/))
    await what('OLD CARD')
    await user.click(screen.getByRole('switch', { name: 'Videos' }))
    const scanSource = vi.spyOn(api, 'scanSource')
    finish()
    expect(await screen.findByText('The game database is ready')).toBeVisible()
    expect(scanSource).not.toHaveBeenCalled()
    expect(screen.getByRole('switch', { name: 'Videos' })).not.toBeChecked()
    await user.click(button('Read again with the game database'))
    await what('OLD CARD')
    expect(scanSource).toHaveBeenCalledOnce()
    expect(screen.queryByText('The game database is ready')).toBeNull()
  })

  test('during a reading, What to import offers to read again', async () => {
    let finish = () => {}
    const { user, world } = await openApp({
      arrange: (world, api) => {
        world.picks = ['/Volumes/OLD CARD']
        finish = slowDownload(world, api)
      },
    })
    await user.click(button('Import'))
    await user.click(await screen.findByRole('button', { name: /^Download/ }))
    world.tick = 60
    await user.click(button(/^Local folder/))
    await heading('Reading OLD CARD')
    finish()
    world.tick = 5
    await what('OLD CARD')
    expect(screen.getByText('The game database is ready')).toBeVisible()
  })
})

describe('import rules from What to import', () => {
  test('the line says the rules, and the page is a step of its own', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    expect(steps()).toEqual(['Source', 'What to import'])
    expect(screen.getByText('Fill gaps only')).toBeVisible()
    await user.click(button('Edit rules'))
    expect(await heading('Import rules')).toHaveFocus()
    expect(steps()).toEqual(['Source', 'What to import', 'Import rules', 'Review import'])
    // With the usual rules Everything stays two steps.
    await user.click(button('Back'))
    await what('BIG CARD')
    expect(steps()).toEqual(['Source', 'What to import'])
    expect(start()).toBeEnabled()
  })

  test('Ask me adds Compare to the steps', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await user.click(button('Edit rules'))
    await rule(user, 'Ask me each time')
    expect(await screen.findByRole('button', { name: /^Compare \d+$/ })).toBeEnabled()
    expect(steps()).toEqual([
      'Source',
      'What to import',
      'Import rules',
      'Compare',
      'Review import',
    ])
  })

  test('the switch for videos and the row Video say the same', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    const videos = () => screen.getByRole('switch', { name: 'Videos' })
    await user.click(videos())
    await waitFor(() => expect(videos().closest('label')).toHaveTextContent('Left out'))
    await user.click(button('Edit rules'))
    await heading('Import rules')
    const row = within(screen.getByRole('radiogroup', { name: 'Video' }))
    expect(row.getByRole('radio', { name: 'Skip' })).toBeChecked()
    await user.click(row.getByRole('radio', { name: 'Overwrite' }))
    await user.click(button('Back'))
    await what('BIG CARD')
    expect(videos()).toBeChecked()
    expect(screen.getByText('Custom rules')).toBeVisible()
    await user.click(videos())
    await user.click(videos())
    await waitFor(() => expect(screen.getByText('Fill gaps only')).toBeVisible())
  })
})

describe('only a part', () => {
  test('systems, lists and games are three views of one selection', async () => {
    const { user, api } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    expect(screen.getByRole('heading', { name: 'Choose games' })).toHaveFocus()
    expect(next()).toBeDisabled()
    expect(dock()).toHaveTextContent('Nothing selected')
    await user.click(screen.getByRole('checkbox', { name: 'Select Game Boy' }))
    expect(dock()).toHaveTextContent('720 games selected')

    await user.click(screen.getByRole('button', { name: 'Lists' }))
    const favourites = screen.getByRole('checkbox', { name: 'Select Favourites' })
    // Some favourites are Game Boy games: the list is partly ticked.
    expect(favourites).toBePartiallyChecked()
    await user.click(favourites)
    expect(favourites).toBeChecked()
    const picked = Number(
      dock()
        .textContent!.match(/([\d,]+) games selected/)![1]!
        .replace(',', ''),
    )
    expect(picked).toBeGreaterThan(720)
    expect(picked).toBeLessThan(720 + 212)

    await user.click(screen.getByRole('button', { name: 'Games' }))
    await user.type(screen.getByRole('searchbox', { name: 'Search' }), 'Night Ferry')
    expect(screen.getByText('1 game shown')).toBeVisible()
    await user.click(screen.getByRole('checkbox', { name: 'Select all 1 shown' }))
    const selected = `${(picked + 1).toLocaleString('en')} games selected`
    expect(dock()).toHaveTextContent(selected)

    const scanSource = vi.spyOn(api, 'scanSource')
    await user.click(next())
    await heading('Review import')
    expect(screen.getByText(/Only a part · Nothing is copied yet\.$/)).toBeVisible()
    // Back keeps every answer.
    await user.click(button('Change the selection'))
    await heading('Choose games')
    expect(dock()).toHaveTextContent(selected)
    expect(scanSource).not.toHaveBeenCalled()
  })

  test('a system that was guessed wrong can be changed before copying', async () => {
    const { user, api } = await arrive('/Volumes/BIG CARD')
    const [games, matches] = [vi.spyOn(api, 'importGames'), vi.spyOn(api, 'importMatches')]
    await choose(user)
    await user.click(button('Change system of snes'))
    await user.click(button('Change system of gb'))
    await user.keyboard('{Escape}')
    expect(screen.queryByLabelText('System of gb')).toBeNull()
    await user.click(button('Change system of snes'))
    await user.selectOptions(screen.getByLabelText('System of snes'), 'Game Boy')
    await waitFor(() =>
      expect(screen.getAllByRole('checkbox', { name: 'Select Game Boy' })).toHaveLength(2),
    )
    expect(screen.queryByLabelText('System of snes')).toBeNull()
    expect(screen.queryByRole('checkbox', { name: 'Select Super Nintendo' })).toBeNull()
    // Its games and matches are looked at again with the new system.
    const moved = expect.arrayContaining([expect.objectContaining({ id: 'snes', system: 'gb' })])
    expect(games).toHaveBeenLastCalledWith(expect.any(String), moved)
    expect(matches).toHaveBeenLastCalledWith(expect.any(String), moved)
  })

  test('a second Change system keeps the first while the engine still reads', async () => {
    const { user, api } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    const { importMatches } = api
    let answer = () => {}
    const held = new Promise<void>((done) => (answer = done))
    api.importMatches = async (id, groups) => {
      api.importMatches = importMatches
      await held
      return importMatches(id, groups)
    }
    const plans = vi.spyOn(api, 'planImport')
    await user.click(button('Change system of snes'))
    await user.selectOptions(screen.getByLabelText('System of snes'), 'Game Boy')
    // Start waits until the plan for the new systems is there.
    expect(wizard.waiting).toBe(true)
    await user.click(button('Change system of gb'))
    await user.selectOptions(screen.getByLabelText('System of gb'), 'Super Nintendo')
    answer()
    const both = expect.arrayContaining([
      expect.objectContaining({ id: 'snes', system: 'gb' }),
      expect.objectContaining({ id: 'gb', system: 'snes' }),
    ])
    await waitFor(() =>
      expect(plans).toHaveBeenLastCalledWith(
        expect.any(String),
        expect.objectContaining({ groups: both }),
      ),
    )
    await waitFor(() => expect(wizard.waiting).toBe(false))
    expect(wizard.choices!.groups).toEqual(both)
  })

  test('games that a chosen game needs come along', async () => {
    const { user } = await arrive('/Games/Cabinet')
    await choose(user)
    await user.click(screen.getByRole('checkbox', { name: 'Select Arcade' }))
    await waitFor(() => expect(dock()).toHaveTextContent(/come along, because a chosen game/))
    await user.click(next())
    await heading('Review import')
    expect(stat('New games')).toBe('3')
    expect(screen.getByText(/^Arcade BIOS/)).toBeVisible()
  })

  test('Only a part starts without what the last import left out', async () => {
    const { user } = await arrive('/Volumes/OLD CARD', (_, api) => leaveOutFirst(api))
    await choose(user)
    expect(dock()).toHaveTextContent('2 games selected')
  })

  test('Everything takes what the last import left out', async () => {
    const { user, api } = await arrive('/Volumes/OLD CARD', (_, api) => leaveOutFirst(api))
    const startImport = vi.spyOn(api, 'startImport')
    await user.click(start())
    expect(startImport.mock.calls[0]![1]).toMatchObject({ route: 'everything', picked: null })
    expect(startImport.mock.calls[0]![1].leftOut).toHaveLength(1)
  })

  test('search finds every word in any order, and New only leaves familiar games out', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    await user.click(screen.getByRole('button', { name: 'Games' }))
    await user.type(screen.getByRole('searchbox', { name: 'Search' }), 'ferry night')
    expect(screen.getByText('1 game shown')).toBeVisible()
    await user.click(screen.getByRole('checkbox', { name: 'New only' }))
    expect(screen.getByText('No game matches.')).toBeVisible()
    // Escape empties the search, then the filters, then goes back.
    await user.keyboard('{Escape}')
    expect(screen.getByRole('searchbox', { name: 'Search' })).toHaveValue('')
    await user.keyboard('{Escape}')
    expect(screen.getByRole('checkbox', { name: 'New only' })).not.toBeChecked()
    expect(screen.getByRole('heading', { name: 'Choose games' })).toBeVisible()
    await user.keyboard('{Escape}')
    await what('BIG CARD')
  })

  test('the reason Continue is off shows in every view', async () => {
    const { user } = await arrive('/Games/Attic')
    await choose(user)
    await user.click(screen.getByRole('checkbox', { name: 'Select Family picks' }))
    await user.click(screen.getByRole('button', { name: 'Games' }))
    await waitFor(() =>
      expect(dock()).toHaveTextContent('Answer the questions about your folders first.'),
    )
    expect(next()).toBeDisabled()
  })

  test('20,000 games are one list that draws only the rows in view', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    await user.click(screen.getByRole('button', { name: 'Games' }))
    expect(screen.getByText('20,000 games shown')).toBeVisible()
    expect(rows().length).toBeLessThan(100)
    expect(rows()[0]).toHaveAttribute('aria-setsize', '20000')
    expect(rows()[1]).toHaveAttribute('aria-posinset', '2')
    await user.click(screen.getByRole('checkbox', { name: 'Select all 20,000 shown' }))
    expect(dock()).toHaveTextContent('20,000 games selected')
  })

  test('filters narrow the list, and selecting all shown adds only those', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    await user.click(screen.getByRole('button', { name: 'Games' }))
    await user.selectOptions(screen.getByRole('combobox', { name: 'System' }), 'PlayStation')
    expect(screen.getByText('980 games shown')).toBeVisible()
    await user.click(screen.getByRole('checkbox', { name: 'New only' }))
    expect(screen.getByText(/^97\d games shown/)).toBeVisible()
    await user.selectOptions(screen.getByRole('combobox', { name: 'List' }), 'Weekend')
    const shown = rows().length
    expect(shown).toBeLessThan(18)
    await user.click(screen.getByRole('checkbox', { name: `Select all ${shown} shown` }))
    expect(dock()).toHaveTextContent(`${shown} game`)
    expect(rows().every((row) => row.getAttribute('aria-selected') === 'true')).toBe(true)
  })

  test('the list works with the keyboard, and Shift ticks a range', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await choose(user)
    await user.click(screen.getByRole('button', { name: 'Games' }))
    const list = screen.getByRole('listbox')
    list.focus()
    await user.keyboard(' ')
    expect(rows()[0]).toHaveAttribute('aria-selected', 'true')
    await user.keyboard('{ArrowDown}{ArrowDown}{ArrowDown}{Shift>} {/Shift}')
    expect(dock()).toHaveTextContent('4 games selected')
    expect(list).toHaveAttribute('aria-activedescendant', rows()[3]!.id)
    await user.click(rows()[3]!)
    expect(dock()).toHaveTextContent('3 games selected')
    await user.keyboard('{Shift>}')
    await user.click(rows()[6]!)
    await user.keyboard('{/Shift}')
    // The range takes the state of the game clicked before.
    expect(dock()).toHaveTextContent('3 games selected')
  })

  test('a part asks about numbered artwork beside its games', async () => {
    const { user } = await arrive('/Volumes/BIG CARD', (_world, api) =>
      changePlans(api, (plan) => {
        const kind = plan.choices.artwork['MAME/Artwork1'] ?? null
        const row = {
          id: 'MAME/Artwork1',
          folder: 'MAME',
          name: 'Artwork1',
          files: 1,
          examples: [],
        }
        return plan.choices.picked?.length
          ? { artwork: [{ ...row, kind }], blockers: kind ? [] : ['question'] }
          : {}
      }),
    )
    await choose(user)
    await user.click(screen.getAllByRole('checkbox', { name: /^Select / })[0]!)
    expect(await screen.findByText('What does Artwork1 of “MAME” show?')).toBeVisible()
    await waitFor(() => expect(next()).toBeDisabled())
    await user.click(button('Lists'))
    expect(screen.getByText('What does Artwork1 of “MAME” show?')).toBeVisible()
    expect(next()).toBeDisabled()
    await user.selectOptions(screen.getByLabelText('Kind of Artwork1 of MAME'), 'Cover')
    await waitFor(() => expect(next()).toBeEnabled())
  })

  test('an unknown folder is asked for only when its games are chosen', async () => {
    const { user } = await arrive('/Games/Attic')
    await route(user, /^Only a part/)
    expect(screen.queryByText('Which system is “Family picks”?')).toBeNull()
    await user.click(next())
    await heading('Choose games')
    expect(screen.queryByText('Which system is “Family picks”?')).toBeNull()
    expect(screen.queryByRole('button', { name: 'Lists' })).toBeNull()
    await user.click(screen.getByRole('checkbox', { name: 'Select Family picks' }))
    expect(await screen.findByText('Which system is “Family picks”?')).toBeVisible()
    await waitFor(() => expect(next()).toBeDisabled())
    await user.click(button('Games'))
    expect(screen.getByText('Which system is “Family picks”?')).toBeVisible()
    expect(next()).toBeDisabled()
    await user.click(button('Use Super Nintendo'))
    await waitFor(() => expect(next()).toBeEnabled())
  })
})

describe('media and details for games I have', () => {
  /** BIG CARD with the game database, on the third route. */
  async function matches() {
    const opened = await arrive('/Volumes/BIG CARD', withDatabase)
    await route(opened.user, /^Media and details/)
    await opened.user.click(next())
    await heading('Are these the same games?')
    return opened
  }

  test('matches come in lines by verdict, and only some may be accepted all at once', async () => {
    const { user } = await matches()
    // The same contents under another name: all its details come.
    const same = screen.getByRole('region', { name: 'Same file' })
    expect(within(same).getByRole('button', { name: 'Accept 1 on Game Boy Advance' })).toBeVisible()
    const edition = screen.getByRole('region', { name: 'Another edition' })
    expect(within(edition).getByText('PlayStation')).toBeVisible()
    const cantTell = screen.getByRole('region', { name: 'Can’t tell' })
    expect(
      within(cantTell).getByRole('button', { name: 'Accept 2 on Game Boy Advance' }),
    ).toBeVisible()
    // Only the title: one by one.
    const titleOnly = within(cantTell)
      .getByText('Only the title matches')
      .closest<HTMLElement>('.line-row')!
    expect(within(titleOnly).queryByRole('button', { name: /^Accept/ })).toBeNull()
    expect(within(titleOnly).getByRole('button', { name: 'Review' })).toBeVisible()
    const different = screen.getByRole('region', { name: 'Different games' })
    expect(within(different).queryByRole('button', { name: /^Accept|Review/ })).toBeNull()
    expect(dock()).toHaveTextContent('5 open ones can wait in Needs attention')

    await user.click(within(edition).getByRole('button', { name: 'Accept 1 on PlayStation' }))
    expect(await within(edition).findByText('Accepted')).toBeVisible()
    expect(dock()).toHaveTextContent('4 open ones')
    await user.click(within(edition).getByRole('button', { name: 'Undo' }))
    expect(await within(edition).findByRole('button', { name: 'Review' })).toBeVisible()
  })

  test('a match is reviewed side by side, and keys 1 and 2 answer', async () => {
    const { user } = await matches()
    const cantTell = screen.getByRole('region', { name: 'Can’t tell' })
    await user.click(within(cantTell).getAllByRole('button', { name: 'Review' })[0]!)
    expect(await heading('Is this the same game?')).toHaveFocus()
    expect(screen.getAllByText('Yours')[0]).toBeVisible()
    expect(dock()).toHaveTextContent('1 of 2')
    expect(screen.getByRole('img', { name: 'Cover: BIG CARD' })).toBeVisible()
    await user.keyboard('1')
    expect(dock()).toHaveTextContent('2 of 2')
    await user.keyboard('{ArrowUp}')
    expect(button('Same game')).toHaveAttribute('aria-pressed', 'true')
    await user.keyboard('{ArrowDown}2')
    // After the last open one, back to the list.
    await heading('Are these the same games?')
    expect(
      within(screen.getByRole('region', { name: 'Can’t tell' })).getByText('1 accepted'),
    ).toBeVisible()
  })

  test('Accept all keeps an earlier Not the same', async () => {
    const { user } = await matches()
    const cantTell = screen.getByRole('region', { name: 'Can’t tell' })
    await user.click(within(cantTell).getAllByRole('button', { name: 'Review' })[0]!)
    await heading('Is this the same game?')
    await user.keyboard('2')
    await user.keyboard('{Escape}')
    await heading('Are these the same games?')
    const again = () => screen.getByRole('region', { name: 'Can’t tell' })
    await user.click(within(again()).getByRole('button', { name: 'Accept 1 on Game Boy Advance' }))
    expect(await within(again()).findByText('1 accepted')).toBeVisible()
    expect(Object.keys(wizard.choices!.notSame)).toHaveLength(1)
    expect(Object.keys(wizard.choices!.matched)).toHaveLength(1)
  })

  test('a new vault takes no answers about the games of the open one', async () => {
    const { user, world } = await matches()
    const cantTell = screen.getByRole('region', { name: 'Can’t tell' })
    await user.click(within(cantTell).getAllByRole('button', { name: 'Review' })[0]!)
    await heading('Is this the same game?')
    await user.keyboard('1')
    await user.keyboard('2')
    await heading('Are these the same games?')
    expect(Object.keys(wizard.choices!.matched)).toHaveLength(1)
    expect(Object.keys(wizard.choices!.notSame)).toHaveLength(1)
    // The vault went away meanwhile, and What to import asks for the folder of a new one.
    app.vault = { state: 'none' }
    wizard.go('what')
    world.picks = ['/Volumes/External/New Vault']
    await user.click(await screen.findByRole('button', { name: 'Choose vault folder' }))
    await waitFor(() => expect(wizard.choices!.newVaultPath).toBe('/Volumes/External/New Vault'))
    expect(wizard.choices!.matched).toEqual({})
    expect(wizard.choices!.notSame).toEqual({})
  })

  test('different games say why they stay out and cannot be accepted', async () => {
    const { user } = await matches()
    await user.click(button('See why'))
    expect(await heading('Why they stay out')).toBeVisible()
    expect(screen.queryByRole('button', { name: 'Same game' })).toBeNull()
    await user.keyboard('1')
    expect(screen.getByText('The game database lists two games with this name.')).toBeVisible()
    await user.keyboard('{ArrowDown}')
    expect(
      screen.getByText('Yours is for Super Nintendo, this one is for Mega Drive.'),
    ).toBeVisible()
    await user.click(button('Back to the list'))
    await heading('Are these the same games?')
  })

  test('the summary lists what changes and where to change it', async () => {
    const { user } = await matches()
    await user.click(button('Accept 1 on PlayStation'))
    await user.click(next())
    await heading('Import rules')
    await user.click(button('Review import'))
    expect(await heading('Review import')).toHaveFocus()
    expect(screen.getByText(/games? you already have$/)).toBeVisible()
    expect(stat('New games')).toBe('0')
    expect(screen.getByText('No game is added.')).toBeVisible()
    expect(screen.getByText('1 match confirmed')).toBeVisible()
    expect(screen.getByText(/aren’t in your vault/)).toBeVisible()
    expect(screen.getByText(/questions? for later/)).toBeVisible()
    await user.click(button('Change matches'))
    await heading('Are these the same games?')
    expect(screen.getByRole('region', { name: 'Another edition' })).toHaveTextContent('Accepted')
  })

  test('the summary lists media per kind, the second page one total', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    expect(screen.queryByText('Cover')).toBeNull()
    expect(dock()).toHaveTextContent(/^[\d.]+ [MGT]B of 2 TB free/)
    expect(screen.getByRole('switch', { name: 'Videos' }).closest('label')).toHaveTextContent(
      /[\d.]+ GB/,
    )
    await choose(user)
    await user.click(screen.getByRole('checkbox', { name: 'Select Game Boy' }))
    await user.click(next())
    await heading('Review import')
    const row = (name: string) => screen.getByText(name).closest('li')
    expect(row('Cover')).toHaveTextContent(/Fill gaps\s*[\d,]+ files · /)
    expect(row('Video')).toHaveTextContent(/ files · [\d.]+ [MG]B$/)
    const all = wizard.plan!.kinds.filter((one) => one.bytes).reduce((n, one) => n + one.planned, 0)
    expect(stat('Media files')).toBe(all.toLocaleString('en'))
  })

  test('games that are not in the vault can still be chosen', async () => {
    const { user } = await matches()
    await user.click(next())
    await user.click(await screen.findByRole('button', { name: 'Review import' }))
    await user.click(await screen.findByRole('button', { name: 'Choose from them' }))
    expect(await heading('Choose games')).toBeVisible()
  })

  test('without the game database every match by name is can’t tell', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await route(user, /^Media and details/)
    await user.click(next())
    await heading('Are these the same games?')
    expect(screen.getByText(/Without the game database every match by name/)).toBeVisible()
    expect(screen.queryByRole('region', { name: 'Another edition' })).toBeNull()
  })

  test('a collection without game files offers only media', async () => {
    const { user } = await arrive('/Games/Media collection')
    expect(screen.queryByRole('radio', { name: /^Everything|^Only a part/ })).toBeNull()
    expect(screen.getByRole('radio', { name: /^Media and details/ })).toBeChecked()
    expect(screen.getByText('Not in your vault')).toBeVisible()
    await user.click(next())
    await heading('Are these the same games?')
  })

  test('Skyscraper’s cache is offered, brings only media and details, and says why', async () => {
    const { user } = await openApp()
    await user.click(button('Import'))
    await user.click(await screen.findByRole('button', { name: /^Skyscraper cache/ }))
    await what('cache')
    expect(screen.queryByRole('radio', { name: /^Everything|^Only a part/ })).toBeNull()
    expect(screen.getByRole('radio', { name: /^Media and details/ })).toBeChecked()
    expect(screen.getByText(/only the very same file is taken without asking/)).toBeVisible()
    expect(screen.getByText(/They never replace a picture you have/)).toBeVisible()
    await user.click(next())
    await heading('Are these the same games?')
    expect(screen.getByText(/a name alone is never taken as sure/)).toBeVisible()
  })

  test('without Skyscraper’s cache the source page doesn’t name it', async () => {
    const { user } = await openApp({ arrange: (world) => (world.skyscraperCache = null) })
    await user.click(button('Import'))
    // The cards come with the same answer.
    await screen.findByRole('button', { name: /^RETRO/ })
    expect(screen.queryByRole('button', { name: /^Skyscraper cache/ })).toBeNull()
  })

  test('familiar games can be checked from the second page', async () => {
    const { user } = await arrive('/Volumes/BIG CARD', withDatabase)
    await user.click(button('Check them'))
    expect(await heading('Do you have these already?')).toBeVisible()
    await user.click(button('Accept 1 on PlayStation'))
    await user.click(button('Done'))
    await what('BIG CARD')
    await waitFor(() => expect(screen.getByText('4 games look familiar')).toBeVisible())
  })
})

describe('compare', () => {
  async function compare(arrange?: (world: World) => void) {
    const opened = await arrive('/Volumes/BIG CARD', arrange)
    const { user } = opened
    await route(user, /^Media and details/)
    await user.click(next())
    await heading('Are these the same games?')
    await user.click(next())
    await rule(user, 'Ask me each time')
    await user.click(await screen.findByRole('button', { name: /^Compare \d+$/ }))
    await waitFor(() => expect(answered()).toBe(0))
    return opened
  }
  const answered = () => Number(dock().textContent!.match(/(\d+) of \d+ answered/)![1])

  test('old and new side by side, keys 1, 2 and 3 answer', async () => {
    const { user } = await compare()
    await user.keyboard('1')
    await waitFor(() => expect(answered()).toBe(1))
    await user.keyboard('2')
    await waitFor(() => expect(answered()).toBe(2))
    await user.keyboard('{ArrowLeft}')
    expect(button(/Take incoming/)).toHaveAttribute('aria-pressed', 'true')
    expect(button('Defer remaining')).toBeVisible()
  })

  test('the title is the game, and Keep both leaves the main one', async () => {
    const { user } = await compare()
    const at = wizard.questions.findIndex((one) => one.kind === 'cover')
    const cover = wizard.questions[at]!
    await user.click(
      within(screen.getByRole('navigation', { name: 'Kinds' })).getByRole('button', {
        name: /^Cover/,
      }),
    )
    expect(await heading(cover.vaultGame.title)).toBeVisible()
    expect(screen.getByText(/^Cover · 1 of \d+$/)).toBeVisible()
    const replaced = wizard.plan!.replaced
    await user.keyboard('3')
    await waitFor(() => expect(answered()).toBe(1))
    await waitFor(() => expect(wizard.waiting).toBe(false))
    expect(wizard.answerOf(cover)).toBe('both')
    expect(wizard.plan!.replaced).toBe(replaced)
  })

  test('taking the new one for an own edit is asked about', async () => {
    const { user } = await compare((world) => {
      world.games.find((game) => game.base === 'Arc Drift (Japan)')!.edits = { genre: 'Racing' }
    })
    const edited = wizard.questions.find((one) => one.edited && one.kind === 'genre')!
    for (let i = 0; i < wizard.questions.indexOf(edited); i++) await user.keyboard('{ArrowRight}')
    expect(screen.getByText('Your personal choice')).toBeVisible()
    await user.keyboard('2')
    const dialog = await screen.findByRole('dialog', { name: 'Replace your personal choice?' })
    await user.click(within(dialog).getByRole('button', { name: 'Keep mine' }))
    expect(wizard.answerOf(edited)).toBeUndefined()
    await user.keyboard('2')
    await user.click(
      within(await screen.findByRole('dialog')).getByRole('button', { name: 'Take incoming' }),
    )
    expect(wizard.answerOf(edited)).toBe('new')
  })

  test('Decide later takes one question out of an answer for all of its kind', async () => {
    const { user } = await compare()
    const same = wizard.questions.filter((one) => one.kind === wizard.questions[0]!.kind)
    // Each kind is one run, so that the arrows and "1 of 9" stay within it.
    expect(wizard.questions.slice(0, same.length)).toEqual(same)
    await user.click(screen.getByRole('checkbox', { name: /^Same answer for \d+ more of/ }))
    await user.keyboard('1')
    await user.click(
      within(screen.getByRole('navigation', { name: 'Kinds' })).getAllByRole('button')[0]!,
    )
    await user.keyboard('{ArrowRight}')
    await user.click(button('Decide later'))
    const open = same.filter((one) => !one.edited && !wizard.answerOf(one))
    expect(open).toEqual([same[1]])
    await user.click(button('Defer remaining'))
    await heading('Review import')
    expect(screen.getByText(/questions? for later/)).toBeVisible()
  })

  test('the compared games that were answered stay so after a stop in between', async () => {
    const { user } = await compare()
    await user.keyboard('1')
    await user.keyboard('1')
    await user.click(button('Back'))
    await heading('Import rules')
    await user.click(await screen.findByRole('button', { name: /^Compare \d+$/ }))
    await waitFor(() => expect(answered()).toBe(2))
    // It opens at the first one that is still open.
    expect(screen.getByText(/ · 3 of \d+$/)).toBeVisible()
  })

  test('one answer can settle the rest of a kind', async () => {
    const { user } = await compare()
    const kinds = within(screen.getByRole('navigation', { name: 'Kinds' }))
    const first = kinds.getAllByRole('button')[0]!
    await user.click(screen.getByRole('checkbox', { name: /^Same answer for \d+ more of/ }))
    await user.keyboard('2')
    await waitFor(() => expect(first.querySelector('em')).toBeNull())
  })

  test('the same answer for the rest never answers an own edit', async () => {
    // The genre of Arc Drift is an own edit.
    await compare((world) => {
      world.games.find((game) => game.base === 'Arc Drift (Japan)')!.edits = { genre: 'Racing' }
    })
    const questions = wizard.questions
    const edited = questions.find(
      (one) =>
        one.edited &&
        questions.some((other) => other.kind === one.kind && !other.edited && other !== one),
    )!
    expect(edited).toBeDefined()
    const other = questions.find((one) => one.kind === edited.kind && !one.edited)!
    wizard.answer(other, 'new', true)
    const rest = questions.filter((one) => one.kind === edited.kind && !one.edited)
    expect(rest.every((one) => wizard.answerOf(one) === 'new')).toBe(true)
    expect(wizard.answerOf(edited)).toBeUndefined()
  })

  test('decide later goes on to the summary, and the questions wait', async () => {
    const { user } = await compare()
    await user.click(button('Defer remaining'))
    await heading('Review import')
    expect(screen.getByText(/questions? for later/)).toBeVisible()
    await user.click(button('Back'))
    expect(await screen.findByRole('navigation', { name: 'Kinds' })).toBeVisible()
  })
})

describe('moving between steps', () => {
  test('Back and Escape go one step back and keep every answer', async () => {
    const { user } = await arrive('/Volumes/BIG CARD')
    await route(user, /^Only a part/)
    await user.click(screen.getByRole('switch', { name: 'Videos' }))
    await user.click(next())
    await user.click(await screen.findByRole('checkbox', { name: 'Select Game Boy' }))
    await user.click(next())
    await heading('Review import')
    expect(stat('New games')).toMatch(/^71\d$/)
    await user.keyboard('{Escape}')
    await heading('Choose games')
    expect(dock()).toHaveTextContent('720 games selected')
    await user.keyboard('{Escape}')
    await what('BIG CARD')
    expect(screen.getByRole('radio', { name: /^Only a part/ })).toBeChecked()
    expect(screen.getByRole('switch', { name: 'Videos' })).not.toBeChecked()
    // An earlier step can be opened from the steps above.
    await user.click(button('Source'))
    await heading('Where are your games?')
    await user.click(next())
    await user.click(next())
    await user.click(next())
    await heading('Review import')
    expect(stat('New games')).toMatch(/^71\d$/)
  })

  test('nothing is copied before Start import', async () => {
    const { user, api } = await arrive('/Volumes/BIG CARD')
    const startImport = vi.spyOn(api, 'startImport')
    await choose(user)
    await user.click(screen.getByRole('checkbox', { name: 'Select Game Boy' }))
    await user.click(next())
    await heading('Review import')
    expect(stat('New games')).toMatch(/^71\d$/)
    expect(startImport).not.toHaveBeenCalled()
    await user.click(start())
    expect(startImport).toHaveBeenCalledOnce()
    expect(startImport.mock.calls[0]![1]).toMatchObject({ route: 'part' })
    expect(startImport.mock.calls[0]![1].picked).toHaveLength(720)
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
    for (const name of ['Import', /^Local folder/, 'Start import']) await press(name)
    await press('View imported games')
    expect(within(await screen.findByRole('grid')).getAllByRole('row')).toHaveLength(4)
  })
})

describe('opened from the vault', () => {
  test('a system asks only for its media', async () => {
    const { user, world } = await openApp()
    await user.click(railItem('Super Nintendo'))
    await user.click(await screen.findByRole('button', { name: 'Add media to Super Nintendo' }))
    expect(await heading('Where is the media for Super Nintendo?')).toBeVisible()
    world.picks = ['/Volumes/BIG CARD']
    await user.click(button(/^Local folder/))
    await what('BIG CARD')
    expect(screen.getByText('Only for Super Nintendo.')).toBeVisible()
    expect(screen.getByRole('radio', { name: /^Media and details/ })).toBeChecked()
    expect(part('In your vault')).toBe('7')
    await user.click(button('Import for the whole vault instead'))
    await waitFor(() => expect(screen.getByRole('radio', { name: /^Everything/ })).toBeChecked())
    expect(screen.queryByText('Only for Super Nintendo.')).toBeNull()
  })

  test('a limited import sends its route and limit, and its games stay inside', async () => {
    const { user, world, api } = await openApp()
    await user.click(railItem('Super Nintendo'))
    await user.click(await screen.findByRole('button', { name: 'Add media to Super Nintendo' }))
    const planImport = vi.spyOn(api, 'planImport')
    world.picks = ['/Volumes/BIG CARD']
    await user.click(await screen.findByRole('button', { name: /^Local folder/ }))
    await what('BIG CARD')
    expect(planImport.mock.calls.at(-1)![1]).toMatchObject({
      route: 'media',
      limit: { system: 'snes' },
      picked: null,
    })
    await choose(user)
    expect(
      screen
        .getAllByRole('checkbox', { name: /^Select / })
        .map((box) => box.getAttribute('aria-label')),
    ).toEqual(['Select Super Nintendo'])
    await user.click(screen.getByRole('button', { name: 'Games' }))
    expect(screen.getByText('1,120 games shown')).toBeVisible()
    await user.click(screen.getByRole('checkbox', { name: 'Select all 1,120 shown' }))
    const startImport = vi.spyOn(api, 'startImport')
    await user.click(next())
    await heading('Review import')
    await user.click(start())
    expect(startImport.mock.calls[0]![1]).toMatchObject({
      route: 'part',
      limit: { system: 'snes' },
    })
    expect(startImport.mock.calls[0]![1].picked).toHaveLength(1120)
  })

  test('selected games ask only for their media', async () => {
    const { user, world } = await openApp()
    const grid = await screen.findByRole('grid')
    const boxes = within(grid).getAllByRole('checkbox')
    await user.click(boxes[1]!)
    await user.click(boxes[2]!)
    await user.click(button('Add media'))
    world.picks = ['/Volumes/BIG CARD']
    await user.click(await screen.findByRole('button', { name: /^Local folder/ }))
    await what('BIG CARD')
    expect(screen.getByText('Only for 2 selected games.')).toBeVisible()
    expect(screen.queryByRole('radio', { name: /^Everything/ })).toBeNull()
  })
})

describe('copy and report', () => {
  test('the report of an import can undo it', async () => {
    const { user, world } = await arrive('/Games/Attic')
    const before = world.games.length
    await answer(user, 'Leave it out')
    await waitFor(() => expect(start()).toBeEnabled())
    await user.click(start())
    const undo = await screen.findByRole('button', { name: 'Undo this import' }, { timeout: 4000 })
    expect(screen.getByText('Changed your mind?')).toBeVisible()
    // A game edited since the import is named before it goes.
    const operation = world.reports[0]!.operation.id
    const edited = world.games.find((game) => game.importId === operation)!
    edited.edits = { title: 'Grandpa Fishing Deluxe' }
    await user.click(undo)
    const dialog = await screen.findByRole('dialog', { name: 'Undo this import?' })
    expect(dialog).toHaveTextContent('200 new games leave the vault.')
    expect(dialog).toHaveTextContent('You edited these since the import.')
    expect(within(dialog).getByRole('listitem')).toHaveTextContent('Grandpa Fishing Deluxe')
    await user.click(within(dialog).getByRole('button', { name: 'Undo import' }))
    expect(await heading('Import undone')).toBeVisible()
    expect(world.games).toHaveLength(before)
    expect(screen.queryByRole('button', { name: 'Undo this import' })).toBeNull()
  })
})
