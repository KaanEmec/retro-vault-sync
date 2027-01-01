// The automatic accessibility check of every screen, view and dialog. It can't see colours here:
// contrast.test.ts covers them.

import axe from 'axe-core'
import { screen, waitFor, within } from '@testing-library/svelte'
import index from '../index.html?raw'
import { app, type Layout } from './lib/app.svelte'
import type { Api } from './lib/api'
import type { World } from './lib/mock'
import type { ExportPlan, Operation, VaultState } from './lib/types'
import { openApp } from './open-app'
import { changePlans, chooseLibrary, openExport, openReview } from './screens/export/open-export'

type User = Awaited<ReturnType<typeof openApp>>['user']

beforeAll(() => {
  const page = new DOMParser().parseFromString(index, 'text/html')
  document.documentElement.lang = page.documentElement.lang
  document.title = page.title
  // axe asks for one to look at fonts, and goes on without.
  HTMLCanvasElement.prototype.getContext = () => null
})

async function expectClean(what: string) {
  const { violations } = await axe.run(document, {
    rules: { 'color-contrast': { enabled: false } },
  })
  const found = violations.flatMap(({ id, nodes }) => nodes.map((node) => `${id}: ${node.html}`))
  expect(found, what).toEqual([])
}

const button = (name: string | RegExp) => screen.getByRole('button', { name })
const click = async (user: User, name: string | RegExp) =>
  user.click(await screen.findByRole('button', { name }))
const heading = (name: string | RegExp) => screen.findByRole('heading', { name })
const goTo = (user: User, name: string) =>
  user.click(
    within(screen.getByRole('navigation')).getByRole('button', { name: new RegExp(`^${name}`) }),
  )
const dialog = () => screen.findByRole('dialog')
async function closeDialog(user: User) {
  await user.keyboard('{Escape}')
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
}
async function openVault(layout: Layout = 'inspector') {
  localStorage.setItem('layout', layout)
  const opened = await openApp()
  await screen.findByText(/^42 games/)
  if (layout !== 'grid') await screen.findByRole('complementary', { name: 'Game details' })
  return opened
}

describe('the vault', () => {
  test.each<Layout>(['inspector', 'panel', 'grid'])('in the view %s', async (layout) => {
    const { user } = await openVault(layout)
    await expectClean('all games')
    await user.click(button('Filters'))
    await expectClean('filters')
    await goTo(user, 'PlayStation')
    await screen.findByText(/^10 games/)
    await expectClean('one system')
    if (layout !== 'grid') return
    await user.click(screen.getByRole('row', { name: /^Arc Drift,/ }))
    await within(await dialog()).findByRole('heading', { name: 'Arc Drift' })
    await expectClean('details')
  })

  test('without a match, and without any game', async () => {
    const { user, world } = await openVault()
    await user.type(screen.getByRole('searchbox'), 'nothing like this')
    await screen.findByText('No matching games')
    await expectClean('no match')
    await user.keyboard('{Escape}')
    world.games = []
    world.changed()
    await screen.findByText('Your vault is empty')
    await expectClean('empty')
  })

  test('of one tag, and the dialog to manage it', async () => {
    const { user } = await openVault()
    await goTo(user, 'Travel')
    await click(user, 'Manage the tag Travel')
    await user.clear(screen.getByLabelText('Name'))
    await user.type(screen.getByLabelText('Name'), 'Starter')
    await expectClean('manage a tag')
  })

  test('with ticked games and their dialogs', async () => {
    const { user } = await openVault()
    await user.click(screen.getByLabelText('Select Afterglow'))
    await expectClean('ticked')
    await click(user, 'Tag')
    await screen.findByLabelText('Travel')
    await expectClean('tags')
    await user.click(screen.getByLabelText('Travel'))
    await click(user, 'Apply tags')
    await screen.findByText('Tags changed for 1 game')
    await expectClean('undo')
    for (const [action, sign] of [
      ['Change system', 'New system'],
      ['Choose what is used', 'Use the one from'],
      ['Remove from vault', 'Files to the bin'],
    ] as const) {
      await click(user, 'More')
      await expectClean('more')
      await user.click(
        within(await dialog()).getByRole('button', { name: new RegExp(`^${action}`) }),
      )
      await screen.findByText(sign)
      await expectClean(action)
      await closeDialog(user)
    }
  })
})

/** The vault with this game's details open. */
async function openGame(title: string) {
  const { user } = await openVault()
  await user.click(screen.getByRole('row', { name: new RegExp(`^${title},`) }))
  await heading(title)
  return user
}

test('the details of a game, and editing them', async () => {
  const user = await openGame('Alpine Run')
  for (const more of [/^More details/, /^ROM files/]) await click(user, more)
  await expectClean('open parts')

  await click(user, 'Edit details')
  await click(user, 'More fields')
  await user.clear(screen.getByLabelText('Title'))
  await click(user, 'Save changes')
  await screen.findByText(/^Enter a title/)
  await expectClean('edit, with an error')
  await user.keyboard('{Escape}')
  await screen.findByText('Discard changes?')
  await expectClean('discard')
})

test('the pictures and values of a game to choose from', async () => {
  const user = await openGame('Alpine Run')
  await screen.findByRole('group', { name: 'Cover · 2 pictures' })
  await click(user, 'Genre · 2 values · choose')
  await screen.findByRole('group', { name: 'Genre · 2 values' })
  await expectClean('side by side')
  await click(user, /^Remove cover 2 of 2/)
  await click(user, /^Remove genre from skyscraper/)
  await screen.findByRole('button', { name: /^Undo · Genre/ })
  await expectClean('removed, with Undo')
})

test('the media of a game and their dialogs', async () => {
  const user = await openGame('Alpine Run')
  await click(user, 'Open cover')
  await dialog()
  await expectClean('picture')
  await closeDialog(user)
  await click(user, 'Manage')
  await expectClean('manage media')
  await click(user, /^Add a file/)
  await expectClean('refused file')
  await closeDialog(user)
  await click(user, /^More for/)
  await expectClean('more')
})

test('the video of a game', async () => {
  const user = await openGame('Blue Meridian')
  await click(user, 'Preview video')
  await expectClean('video')
  await click(user, /^Related system files/)
  await expectClean('system files of a game')
})

test('the window closes with unsaved details', async () => {
  let close = (): unknown => undefined
  const { user } = await openApp({
    arrange: (_, api) => {
      api.onClose = async (ask) => {
        close = ask
        return () => {}
      }
    },
  })
  await click(user, 'Edit details')
  await user.type(await screen.findByLabelText('Title'), ' Deluxe')
  close()
  await screen.findByRole('button', { name: 'Discard and close' })
  await expectClean('close')
})

test('a game that a list has otherwise', async () => {
  const { user } = await openApp({
    arrange: (world) => {
      world.gameDatabase = true
      world.games[0]!.edits = { title: 'A race' }
    },
  })
  await user.click(await screen.findByRole('row', { name: /^A race,/ }))
  await heading('A race')
  await click(user, /^ROM files/)
  await screen.findByRole('button', { name: 'Use this title' })
  await expectClean('title in the list')
})

test('locating a file or a folder of files', async () => {
  const { user } = await openVault()
  await goTo(user, 'System files')
  await click(user, 'Locate file')
  await click(user, 'Choose file')
  await screen.findByText('Contents match')
  await expectClean('one file')
  await closeDialog(user)
  await click(user, 'Look through a folder')
  await user.click(within(await dialog()).getByRole('button', { name: 'Look through a folder' }))
  await screen.findByRole('checkbox', { name: /Disc 2/ })
  await expectClean('a folder')
})

test('system files', async () => {
  const { user, api } = await openVault()
  await goTo(user, 'System files')
  const details = api.systemFileDetails
  const files = await api.systemFiles()
  for (const { name } of files) {
    await click(user, new RegExp(`^${name.replace('.', '\\.')}`))
    await screen.findByRole('complementary', { name })
    await expectClean(name)
  }
  api.systemFileGames = async () => [{ id: 1, title: 'Alpine Run', system: 'snes' }]
  api.systemFileDetails = async () => ({
    ...(await details(files[0]!.id)),
    games: 40,
    examples: [{ id: 1, title: 'Alpine Run', system: 'snes' }],
  })
  app.go({ name: 'system-files', file: files[0]!.id, exportTarget: 'es-de' })
  await click(user, 'Show all 40 games')
  await expectClean('all games, on the way of an export')
  await click(user, 'Check files')
  await screen.findByText('Check complete')
  await user.selectOptions(screen.getByLabelText('File type'), 'Firmware')
  await user.selectOptions(screen.getByLabelText('Condition'), 'Missing')
  await screen.findByText('No matching files')
  await expectClean('no match')
})

test('needs attention', async () => {
  const { user, world, api } = await openVault()
  await goTo(user, 'Needs attention')
  await click(user, 'Check files')
  await screen.findByText(/^Last check/)
  await expectClean('list')
  await user.click(screen.getAllByRole('button', { name: 'Ignore' })[0]!)
  await screen.findByRole('button', { name: 'Undo last action' })
  await user.click(screen.getByRole('checkbox', { name: /^Show ignored/ }))
  await screen.findByRole('button', { name: 'Stop ignoring' })
  await user.click(screen.getByRole('checkbox', { name: 'Select everything in this list' }))
  await expectClean('ignored, with a selection')
  await user.click(screen.getAllByRole('button', { name: 'Compare' })[0]!)
  await dialog()
  await expectClean('compare')
  await closeDialog(user)
  await user.click(screen.getAllByRole('button', { name: 'Review' })[0]!)
  await dialog()
  await expectClean('question')
  await closeDialog(user)
  await api.findBetterDetails()
  await user.selectOptions(await screen.findByLabelText('Detail'), 'Released · 3')
  await expectClean('better details')
  api.attention = async () => ({
    problems: [],
    questions: [],
    ignored: 0,
    certain: 0,
    canUndo: false,
    lastCheck: null,
  })
  world.changed()
  await screen.findByText('Everything is in order')
  await expectClean('in order')
})

test('find artwork and details', async () => {
  const { user, world } = await openApp({
    arrange: (world) => {
      world.gameDatabase = true
      world.siteWait = '2026-12-31T18:00:00Z'
    },
  })
  app.go({ name: 'find', games: [3, 5, 7, 8, 26], scope: 'ticked' })
  await heading('What should be looked up?')
  await expectClean('what to look for')
  await click(user, 'Start looking up')
  await dialog()
  await expectClean('what is sent')
  await click(user, 'Allow')
  await heading('Waiting for libretro thumbnails')
  await expectClean('a site asked to wait')
  await click(user, 'Stop')
  await heading('Lookup stopped')
  await expectClean('stopped')
  world.siteWait = null
  await click(user, 'Continue')
  await heading('5 games looked up')
  for (const title of ['Echo Run', 'Ion Racer', 'Night Ferry', 'Moon Glider']) {
    await click(user, new RegExp(`^${title}`))
    await screen.findByRole('region', { name: title })
    await expectClean(title)
  }
  await click(user, 'Undo this lookup')
  await screen.findByText('Lookup undone', { selector: 'b' })
  await expectClean('undone')
})

test('a picture that fits no game', async () => {
  const side = { text: 'stray.png', field: null, fileId: 210, source: 'OLD CARD' }
  const { user } = await openApp({
    arrange: (world) => {
      const about = {
        game: null,
        shows: 'cover' as const,
        about: 'stray',
        current: null,
        incoming: side,
        evidence: '',
        ignored: false,
      }
      world.questions = [{ id: 2000, kind: 'unmatched-media', ...about }]
    },
  })
  app.go({ name: 'attention', item: '2000' })
  await click(user, 'Review')
  await user.type(within(await dialog()).getByRole('searchbox'), 'alpine')
  await click(user, /^Alpine Run/)
  await expectClean('pick a game')
})

async function choose(path: string, arrange?: (world: World, api: Api) => void) {
  const opened = await openApp({
    arrange(world, api) {
      world.picks = [path]
      arrange?.(world, api)
    },
  })
  await click(opened.user, /^Import( my games|$)/)
  await click(opened.user, /^Local folder/)
  return opened
}

describe('import', () => {
  const what = (source: string) => heading(`What do you want from ${source}?`)
  const radio = (user: User, name: RegExp) => user.click(screen.getByRole('radio', { name }))

  test('the first one, from the source to the question', async () => {
    const { user, world } = await openApp({
      arrange: (world) => {
        world.vault = { state: 'none' }
        world.tick = 60
        world.picks = ['/Games/Shelf']
      },
    })
    await click(user, /^Import( my games|$)/)
    await screen.findByRole('region', { name: 'Game database' })
    await expectClean('source')
    await click(user, /^Local folder/)
    await heading('Reading Shelf')
    await expectClean('reading')
    world.tick = 5
    await what('Shelf')
    await expectClean('question')
  })

  test('of a card with everything on it, and what stays behind', async () => {
    const { user } = await choose('/Volumes/OLD CARD')
    await what('OLD CARD')
    await expectClean('what')
    await click(user, 'Show')
    await dialog()
    await expectClean('other files')
  })

  test.each([
    ['/Games/Private', 'Cannot read this location'],
    ['/Games/Playnite', 'What do you want from Playnite?'],
    ['/Games/Cabinet', 'What do you want from Cabinet?'],
    ['/Games/Media collection', 'What do you want from Media collection?'],
    ['/Volumes/SHARED CARD', 'What do you want from SHARED CARD?'],
  ])('of %s', async (path, title) => {
    await choose(path)
    await heading(title)
    await expectClean(title)
  })

  test('the rules, the guide, a comparison and the review', async () => {
    const { user } = await choose('/Volumes/BIG CARD')
    await what('BIG CARD')
    await click(user, 'Edit rules')
    await heading('Import rules')
    await expectClean('rules')
    await click(user, 'Rule guide')
    await dialog()
    await expectClean('guide')
    await closeDialog(user)
    await user.click(
      within(screen.getByRole('radiogroup', { name: 'Cover' })).getByRole('radio', {
        name: 'Ask me',
      }),
    )
    await expectClean('mixed rules')
    await click(user, /^Details/)
    await expectClean('rules for details')
    await user.click(await screen.findByRole('button', { name: /^Compare \d+$/ }))
    await screen.findByRole('navigation', { name: 'Kinds' })
    await expectClean('compare')
    await click(user, 'Defer remaining')
    await heading('Review import')
    await expectClean('review')
  })

  test('a part, as systems, lists and games', async () => {
    const { user } = await choose('/Volumes/BIG CARD')
    await what('BIG CARD')
    await radio(user, /^Only a part/)
    await waitFor(() => expect(button('Continue')).toBeEnabled())
    await click(user, 'Continue')
    await heading('Choose games')
    await user.click(screen.getByRole('checkbox', { name: 'Select Game Boy' }))
    await click(user, 'Change system of gb')
    await screen.findByLabelText('System of gb')
    await expectClean('systems')
    await user.click(screen.getByRole('button', { name: 'Lists' }))
    await expectClean('lists')
    await user.click(screen.getByRole('button', { name: 'Games' }))
    await screen.findByRole('listbox')
    await expectClean('games')
    await click(user, 'Continue')
    await heading('Review import')
    await expectClean('summary')
  })

  test('matches, a review and a comparison', async () => {
    const { user } = await choose('/Volumes/BIG CARD', (world) => (world.gameDatabase = true))
    await what('BIG CARD')
    await radio(user, /^Media and details/)
    await waitFor(() => expect(button('Continue')).toBeEnabled())
    await click(user, 'Continue')
    await heading('Are these the same games?')
    await expectClean('matches')
    await click(user, 'Accept 1 on PlayStation')
    await user.click(screen.getAllByRole('button', { name: 'Review' })[0]!)
    await heading('Is this the same game?')
    await expectClean('review')
    await click(user, 'Back')
    await click(user, 'See why')
    await heading('Why they stay out')
    await expectClean('different')
    await click(user, 'Back to the list')
    await click(user, 'Continue')
    await heading('Import rules')
    await user.selectOptions(
      screen.getByLabelText('Preset for media and details'),
      'Ask me each time',
    )
    await user.click(await screen.findByRole('button', { name: /^Compare \d+$/ }))
    await screen.findByRole('navigation', { name: 'Kinds' })
    await expectClean('compare')
    await click(user, 'Defer remaining')
    await heading('Review import')
    await expectClean('media summary')
  })

  test('the report of an import that can be undone', async () => {
    const { user } = await choose('/Volumes/OLD CARD')
    await what('OLD CARD')
    await click(user, 'Start import')
    await click(user, 'Undo this import')
    await dialog()
    await expectClean('undo')
    await click(user, 'Undo import')
    await heading('Import undone')
    await expectClean('undone')
  })
})

describe('export', () => {
  test('the destination', async () => {
    const opened = await openExport()
    const { user } = opened
    await click(user, /RETRO/)
    await screen.findByText(/^ES-DE 3\.4\.0 detected/)
    await screen.findByText('Folders')
    await expectClean('a prepared card')
    opened.world.picks = ['/Volumes/SHARED CARD']
    await click(user, /^Local folder/)
    await screen.findByText(/^Also recognised here/)
    await expectClean('a card with several launchers')
    await click(user, /RETRO/)
    await screen.findByText(/detected on RETRO/)
    await screen.findByText('Folders')
    opened.world.picks = ['/Volumes/Studio/Retro/media']
    await click(user, 'Change the folder: Media')
    await screen.findByText(/Connect its drive/)
    await expectClean('a folder that is away')
    await click(user, 'I’m not sure')
    await expectClean('not sure')
    await closeDialog(user)
    await click(user, /Studio NAS/)
    await screen.findByText('Location unavailable')
    await expectClean('offline')
  })

  test('the review with questions, and its dialogs', async () => {
    const { user } = await openReview('ES-DE', 'Linux')
    await user.click(button('Choose games for Mega Drive'))
    await screen.findByLabelText('Afterglow')
    await expectClean('conflicts and risks')
    await user.click(button('Review files'))
    await dialog()
    await expectClean('files')
    await closeDialog(user)
    await user.click(button(/left out · Review$/))
    await dialog()
    await expectClean('excluded')
  })

  const problems: Partial<ExportPlan>[] = [
    {
      blockers: [
        { cause: 'device_root', example: '/storage/1A2B-3C4D' },
        { cause: 'space', missingBytes: 1024 ** 3 },
        { cause: 'file_too_large', name: 'Sunward.iso' },
      ],
    },
    { blockers: [{ cause: 'program_open', name: 'ES-DE' }, { cause: 'busy' }] },
    { blockers: [{ cause: 'other_folder', text: 'The games are on another partition.' }] },
    { notices: ['This handheld has a second card.'] },
    { arcadeList: { path: '/Games/sets.dat', readable: false } },
  ]
  test.each(problems)('the review with %j', async (change) => {
    await openReview('MinUI', undefined, {
      arrange: (_, api) =>
        changePlans(api, () => ({ ...change, outcome: change.blockers ? 'blocked' : 'warnings' })),
    })
    await expectClean('review')
  })
})

test('remembered destinations, their dialogs, an update and remembering one', async () => {
  const gb = (world: World) => world.games.filter((g) => g.system === 'gb').map((g) => g.id)
  const destination = { otherMark: false, apps: ['es-de-linux'] }
  const { user } = await openExport({
    arrange: (world) =>
      world.destinations.push(
        { ...destination, id: 1, name: 'Handheld', path: '/Volumes/RETRO', there: gb(world) },
        {
          ...destination,
          id: 2,
          name: 'Travel',
          path: '/Volumes/TRAVEL',
          there: [],
          mountedAt: '/Volumes/POCKET',
          isTwin: true,
        },
      ),
  })
  await expectClean('remembered')
  await click(user, /^Handheld/)
  await expectClean('a remembered destination')
  await click(user, 'Forget')
  await dialog()
  await expectClean('forget')
  await closeDialog(user)
  await click(user, /^Travel/)
  await click(user, 'It’s on another card now')
  await user.click(within(await dialog()).getByRole('button', { name: /^SD card POCKET/ }))
  await expectClean('where is it now')
  await closeDialog(user)
  await click(user, /^SD card POCKET/)
  await dialog()
  await expectClean('the mark on another drive')
  await closeDialog(user)
  await click(user, /^Handheld/)
  await click(user, 'Review update')
  await screen.findByText('Back from Handheld')
  await expectClean('update')
  app.go({ name: 'operation', id: 1 })
  await screen.findByRole('textbox', { name: 'Name of this destination' })
  await expectClean('remember')
})

describe('game lists', () => {
  test('the screen, a list by hand and its dialogs', async () => {
    const { user } = await openVault()
    await goTo(user, 'Game lists')
    await screen.findByRole('complementary', { name: 'Racing' })
    await screen.findByRole('region', { name: 'From your imports' })
    await expectClean('lists')
    await user.click(screen.getAllByRole('listitem')[0]!)
    await click(user, 'Move Echo Run down')
    await expectClean('moved')
    await click(user, 'Add to list')
    await screen.findByRole('checkbox', { name: 'Echo Run' })
    await expectClean('add games')
    await closeDialog(user)
    await click(user, 'Rename or delete Racing')
    await user.clear(screen.getByLabelText('Name'))
    await user.type(screen.getByLabelText('Name'), 'Weekend')
    await click(user, 'Rename')
    await screen.findByText('another list is called Weekend')
    await expectClean('a name that is taken')
    await closeDialog(user)
    await click(user, /^Couch/)
    await dialog()
    await expectClean('an offer')
    await closeDialog(user)
  })

  test('a new list by rule with its games, and an empty list', async () => {
    const { user } = await openApp({ arrange: (world) => (world.gameLists = []) })
    await goTo(user, 'Game lists')
    await screen.findByText(/^No lists yet/)
    await expectClean('no lists')
    await click(user, 'New list')
    await user.click(screen.getByRole('radio', { name: /^By a rule/ }))
    await user.click(screen.getByRole('checkbox', { name: 'Favourites only' }))
    await screen.findByText('8 games match now')
    await expectClean('a rule')
    await user.click(screen.getByRole('radio', { name: /^Chosen by hand/ }))
    await user.type(screen.getByLabelText('Name'), 'Empty')
    await click(user, 'Make list')
    await screen.findByText(/^No games yet/)
    await expectClean('an empty list')
  })

  test.each([
    ['ES-DE', 'Linux'],
    ['Plain folders', undefined],
  ])('the export of a list as %s', async (format, platform) => {
    const { user } = await openApp()
    await goTo(user, 'Game lists')
    await click(user, 'Export list')
    await screen.findByRole('heading', { name: 'Export game list Racing' })
    await expectClean('destination')
    await chooseLibrary(user, format, platform)
    await screen.findByRole('region', { name: 'Game list Racing' })
    await expectClean('review')
  })
})

describe('a copy', () => {
  async function withOperation(change: Partial<Operation>) {
    const opened = await openApp({
      arrange(world) {
        const [report] = world.reports
        const item = { name: 'Sunward (USA).sfc', detail: 'The card was removed.' }
        const losses = [
          {
            kind: 'field',
            field: 'genre',
            mediaKind: null,
            games: 3,
            example: null,
            detail: null,
          } as const,
        ]
        world.reports.unshift({
          ...report!,
          failed: [item],
          skipped: [item],
          renamed: [item],
          losses,
          saves: {
            files: 2,
            place: 'OLD CARD',
            inVault: 2,
            states: 0,
            statesLeft: 0,
            bytes: 0,
            leftOut: [],
          },
          help: ['Check the game folder.'],
          steps: ['Open ES-DE.'],
          operation: { ...report!.operation, id: 7, place: 'OLD CARD', games: 3, ...change },
        })
      },
    })
    app.go({ name: 'operation', id: 7 })
    return opened
  }

  test('that was stopped, and its dialog', async () => {
    const { user } = await withOperation({
      state: 'interrupted',
      endedAt: null,
      doneBytes: 2,
      totalBytes: 10,
      lastFile: 'Sunward (USA).sfc',
    })
    await heading('Copy stopped')
    await expectClean('stopped')
    await click(user, 'Discard unfinished work')
    await dialog()
    await expectClean('discard')
    await closeDialog(user)
    await click(user, 'Browse vault')
    await screen.findByText(/^Copy stopped/)
    await expectClean('strip')
  })

  test.each(['import', 'export'] as const)('and the report of an %s', async (kind) => {
    const { user } = await withOperation({ kind, state: 'partial' })
    await heading(/only partly finished$/)
    for (const details of document.querySelectorAll('details')) details.open = true
    await expectClean('report')
    await click(user, 'Save report')
    await expectClean('save')
  })

  test('while the window closes', async () => {
    let close = (): unknown => undefined
    const { world, api } = await openApp({
      arrange: (_, api) => {
        api.onClose = async (ask) => {
          close = ask
          return () => {}
        }
      },
    })
    const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
    world.tick = 60
    const { id } = await api.startImport(plan.scanId, plan.choices)
    app.go({ name: 'operation', id })
    await heading('Importing and checking')
    await expectClean('running')
    close()
    await dialog()
    await expectClean('close')
  })
})

test('activity and settings with their dialogs', async () => {
  const { user } = await openVault()
  await goTo(user, 'Activity')
  await screen.findByRole('region', { name: 'Reports' })
  await expectClean('activity')
  await goTo(user, 'Settings')
  await screen.findByText('86 GB available')
  for (const [page, ...names] of [
    ['Vault', 'View backups', 'View steps'],
    ['Online sources', 'What libretro thumbnails is sent', 'Allow libretro thumbnails'],
    ['Appearance'],
    ['Maintenance', 'Rebuild…', 'Export JSON…'],
    ['About & logs', 'View credits'],
  ]) {
    await click(user, page!)
    await screen.findByRole('heading', { name: page!, level: 3 })
    if (names[0]) await screen.findByRole('button', { name: names[0] })
    await expectClean(page!)
    for (const name of names) {
      await click(user, name)
      await dialog()
      await expectClean(name)
      await closeDialog(user)
    }
  }
  await click(user, 'Game databases')
  await screen.findByRole('button', { name: /^Download · / })
  await expectClean('no databases')
  await click(user, 'Use a downloaded file')
  await screen.findByRole('list', { name: 'Game databases, first wins' })
  await click(user, 'Compare')
  await screen.findByRole('button', { name: 'Review' })
  await click(user, 'Retro Vault Sync game database')
  await expectClean('databases')
  await click(user, 'Add database')
  await dialog()
  await expectClean('add a database')
  await closeDialog(user)
  await click(user, 'Remove Retro Vault Sync game database')
  await dialog()
  await expectClean('remove the database')
})

describe('without an open vault', () => {
  const place = { name: 'Retro Vault', path: '/Volumes/Archive/Retro Vault' }
  const backups = [
    { id: 'b', madeAt: '2026-12-30T10:12:00Z', games: 42, later: null, beforeRestore: false },
  ]
  const states: VaultState[] = [
    { state: 'none' },
    { state: 'drive_offline', volume: 'Archive', ...place },
    { state: 'folder_moved', ...place },
    { state: 'catalog_damaged', ...place, backups },
    { state: 'catalog_damaged', ...place, backups: [] },
    { state: 'newer_vault', ...place, schema: 7 },
    { state: 'already_open', ...place },
  ]
  test.each(states)('in the state $state', async (vault) => {
    const { user } = await openApp({ arrange: (world) => (world.vault = vault) })
    await screen.findByText(/^Version/)
    await expectClean(vault.state)
    if (vault.state !== 'catalog_damaged' || !vault.backups.length) return
    await click(user, /later changes/)
    await dialog()
    await expectClean('restore')
  })
})

test('an error over the window', async () => {
  await openApp()
  app.fail({ kind: 'io', message: 'games/x.sfc: denied' })
  await screen.findByRole('alert')
  await expectClean('error')
  app.fail({ kind: 'catalog', message: 'busy' }, () => {})
  await screen.findByRole('button', { name: 'Try again' })
  await expectClean('error with a retry')
})
