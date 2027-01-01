import { screen, waitFor, within } from '@testing-library/svelte'
import type { ExportBlocker, ExportPlan, ExportWarning } from '../../lib/types'
import {
  changePlans,
  chooseLibrary,
  headline,
  openExport,
  openReview,
  startButton,
  summary,
} from './open-export'

const tick = (name: string) => screen.getByRole('checkbox', { name })
const button = (name: string) => screen.getByRole('button', { name })
const bitstream = 'ES-DE/downloaded_media/gba/covers/Bitstream (USA).png'

/** The review of a MinUI export whose plans say something else. */
const planned = (change: (plan: ExportPlan) => Partial<ExportPlan>) =>
  openReview('MinUI', undefined, { arrange: (_, api) => changePlans(api, change) })

test('nothing is written before Export is pressed', async () => {
  const { user, api } = await openReview('MinUI')
  const start = vi.spyOn(api, 'startExport')
  expect(headline()).toHaveTextContent('Ready with warnings')
  expect(screen.getByText('MinUI → /Games/Library')).toBeVisible()
  await user.click(button('Ready with warnings'))
  expect(summary()).toHaveFocus()
  await user.click(tick('Game Boy'))
  await waitFor(() => expect(startButton()).toHaveTextContent('Export 30 games'))
  expect(start).not.toHaveBeenCalled()
  await user.click(startButton())
  expect(await screen.findByText('30 games exported and checked', { selector: 'h2' })).toBeVisible()
  expect(start).toHaveBeenCalledOnce()
})

test('a plan without a loss or a warning is ready', async () => {
  await planned(() => ({ outcome: 'ready', warnings: [], losses: [] }))
  expect(headline()).toHaveTextContent('Ready to export')
  expect(startButton()).toBeEnabled()
})

test('the same export again is already up to date', async () => {
  const { user } = await openReview('MinUI')
  await user.click(startButton())
  await user.click(await screen.findByRole('button', { name: 'Done' }))
  await user.click(await screen.findByRole('button', { name: 'Export' }))
  await chooseLibrary(user, 'MinUI')
  await waitFor(() => expect(headline()).toHaveTextContent('Already up to date'))
  expect(startButton()).toBeDisabled()
})

test('lost edits stand above other losses, with both values', async () => {
  const { user } = await openReview('MinUI', undefined, {
    arrange: (world) => (world.game(12).edits = { title: 'Bitstream Deluxe' }),
  })
  const inSummary = within(summary())
  expect(inSummary.getByText('Edited titles stay in the vault')).toBeVisible()
  expect(inSummary.getByText('1 game · Bitstream Deluxe → Bitstream (USA)')).toBeVisible()
  await user.click(button('Review files'))
  const omissions = within(screen.getByRole('dialog')).getByText('Stays in the vault').parentElement
  expect(omissions).toHaveTextContent(
    /^Stays in the vault Your edit · Title 1 game Bitstream Deluxe → Bitstream \(USA\)\s*Cover/,
  )
})

test('a missing BIOS is one row, and goes away with the right file', async () => {
  const { user } = await openReview('ES-DE', 'Linux', {
    arrange: (world) => (world.picks = ['/Games/Library', '/Volumes/OLD CARD/BIOS/scph5502.bin']),
  })
  expect(headline()).toHaveTextContent('Review before exporting')
  expect(screen.getByText('System file missing · 2 games')).toBeVisible()
  expect(screen.getByText('Echo Run, Solar Crest')).toBeVisible()
  await user.click(button('Locate file'))
  await user.click(await screen.findByRole('button', { name: 'Choose file' }))
  await waitFor(() => expect(button('Import file')).toBeEnabled())
  await user.click(button('Import file'))
  await waitFor(() => expect(screen.queryByText(/^System file missing/)).toBeNull())
  expect(screen.queryByRole('dialog')).toBeNull()
})

test('a missing BIOS is shown in System files, and the review waits', async () => {
  const { user, api } = await openReview('ES-DE', 'Linux')
  const files = vi.spyOn(api, 'systemFiles')
  await user.selectOptions(screen.getByLabelText(bitstream), 'Keep')
  await user.click(tick('Game Boy'))
  await user.click(button('Show in System files'))
  expect(await screen.findByRole('complementary', { name: 'scph5502.bin' })).toBeVisible()
  expect(screen.getByLabelText('System')).toHaveDisplayValue('PlayStation')
  // The last export may have needed other files.
  expect(files).toHaveBeenLastCalledWith('es-de-linux')
  await user.click(button('Back to the export'))
  expect(await screen.findByText(/→ \/Games\/Library$/)).toBeVisible()
  expect(screen.getByLabelText(bitstream)).toHaveDisplayValue('Keep')
  expect(tick('Game Boy')).not.toBeChecked()
})

test('a missing BIOS can be accepted, or its games left out', async () => {
  const { user } = await openReview('ES-DE', 'Linux')
  await user.selectOptions(screen.getByLabelText(bitstream), 'Keep')
  await user.click(tick('Continue without this file'))
  await waitFor(() => expect(startButton()).toBeEnabled())
  await user.click(tick('Continue without this file'))
  await waitFor(() => expect(startButton()).toBeDisabled())
  await user.click(button('Leave games out'))
  await waitFor(() => expect(startButton()).toBeEnabled())
  expect(screen.queryByText(/^System file missing/)).toBeNull()
  expect(screen.getByText(/^8 of 10/)).toBeVisible()
})

test('an open launcher blocks until it is closed and checked again', async () => {
  let isOpen = true
  const { user } = await planned(() =>
    isOpen ? { outcome: 'blocked', blockers: [{ cause: 'program_open', name: 'ES-DE' }] } : {},
  )
  expect(headline()).toHaveTextContent('Close ES-DE first')
  expect(startButton()).toBeDisabled()
  isOpen = false
  await user.click(button('Check again'))
  await waitFor(() => expect(headline()).toHaveTextContent('Ready with warnings'))
  expect(startButton()).toBeEnabled()
})

test.each<[ExportBlocker, string, string]>([
  [{ cause: 'busy' }, 'Another copy is still open', 'Finish or discard it'],
  [{ cause: 'file_too_large', name: 'Voyage.iso' }, 'A file is too large', 'Voyage.iso. Leave'],
  [
    { cause: 'space', missingBytes: 2048 },
    'You need 2 KB more space',
    'Choose a larger destination',
  ],
])('the blocker %j says what to do first', async (blocker, title, fix) => {
  // The first fix comes first, whatever the order of the answer.
  const blockers: ExportBlocker[] = [{ cause: 'conflicts', files: 1 }, blocker]
  await planned(() => ({ outcome: 'blocked', blockers }))
  expect(headline()).toHaveTextContent(title)
  expect(summary()).toHaveTextContent(fix)
  expect(startButton()).toBeDisabled()
})

test('lists with full paths ask where the device sees the folder', async () => {
  const example = '/storage/emulated/0/RetroArch'
  const roots: (string | undefined)[] = []
  const { user } = await planned(({ request }) => {
    roots.push(request.deviceRoot)
    if (request.deviceRoot) return {}
    return { outcome: 'blocked', blockers: [{ cause: 'device_root', example }] }
  })
  expect(summary()).toHaveTextContent(`For example ${example}`)
  await user.type(screen.getByRole('textbox'), '/storage/1A2B-3C4D{Enter}')
  await waitFor(() => expect(startButton()).toBeEnabled())
  expect(roots.at(-1)).toBe('/storage/1A2B-3C4D')
})

test('a launcher asks for the command that starts a game when none is known', async () => {
  const example = '/usr/bin/retroarch -L {core} {file}'
  const commands: (string | undefined)[] = []
  const { user } = await planned(({ request }) => {
    commands.push(request.launchCommand)
    if (request.launchCommand === '/usr/bin/mednafen') return {}
    const why = request.launchCommand ? "The program can't hold a quote." : undefined
    return { outcome: 'blocked', blockers: [{ cause: 'launch_command', example, why }] }
  })
  expect(summary()).toHaveTextContent('How is a game started?')
  expect(summary()).toHaveTextContent(`For example ${example}`)
  expect(startButton()).toBeDisabled()
  await user.type(screen.getByRole('textbox'), '/usr/bin/"x')
  await user.click(button('Use this command'))
  await waitFor(() => expect(summary()).toHaveTextContent("The program can't hold a quote."))
  await user.clear(screen.getByRole('textbox'))
  await user.type(screen.getByRole('textbox'), '/usr/bin/mednafen')
  await user.click(button('Use this command'))
  await waitFor(() => expect(startButton()).toBeEnabled())
  expect(commands.at(-1)).toBe('/usr/bin/mednafen')
})

test('a file someone else put there is kept or replaced by choice', async () => {
  const { user } = await openReview('ES-DE', 'Linux')
  await user.click(tick('Continue without this file'))
  expect(screen.getByText('1 different file already there')).toBeVisible()
  expect(screen.getByText('Someone else wrote or changed this file.')).toBeVisible()
  expect(startButton()).toBeDisabled()
  await user.selectOptions(screen.getByLabelText(bitstream), 'Replace')
  await waitFor(() => expect(startButton()).toBeEnabled())
  expect(screen.getByLabelText(bitstream)).toHaveDisplayValue('Replace')
})

test('a folder with the name of a file is named, and the file can only be left out', async () => {
  const reason = 'A folder with this name is there.'
  const { user } = await planned(({ conflicts, request }) => {
    const answer = request.answers[0]?.action ?? null
    const place = 'ROMs/gba/Orbit.gba'
    const conflict = { path: place, place, title: 'Orbit', vaultBytes: 1 }
    conflicts = [{ ...conflict, destinationBytes: 0, reason, shown: null, answer }]
    if (answer) return { conflicts }
    return { conflicts, outcome: 'blocked', blockers: [{ cause: 'conflicts', files: 1 }] }
  })
  expect(summary()).toHaveTextContent(reason)
  const choice = screen.getByLabelText<HTMLSelectElement>('ROMs/gba/Orbit.gba')
  expect([...choice.options].map((option) => option.text)).toEqual(['Choose', 'Keep'])
  await user.selectOptions(choice, 'Keep')
  await waitFor(() => expect(startButton()).toBeEnabled())
})

test('another destination clears every earlier answer and accepted risk', async () => {
  const { user } = await openReview('ES-DE', 'Linux')
  await user.click(tick('Continue without this file'))
  await user.selectOptions(screen.getByLabelText(bitstream), 'Keep')
  await waitFor(() => expect(startButton()).toBeEnabled())

  // Only looking keeps them.
  await user.click(button('Change destination'))
  await user.click(button('Review export'))
  await waitFor(() => expect(startButton()).toBeEnabled())

  await user.click(button('Change destination'))
  await user.click(screen.getByRole('button', { name: /RETRO/ }))
  await chooseLibrary(user, 'ES-DE', 'Linux')
  expect(screen.getByLabelText(bitstream)).toHaveDisplayValue('Choose')
  expect(tick('Continue without this file')).not.toBeChecked()
  expect(startButton()).toBeDisabled()
})

test('files are listed by state with their paths', async () => {
  const { user } = await openReview('ES-DE', 'Linux')
  await user.click(button('Review files'))
  const dialog = within(screen.getByRole('dialog'))
  expect(await dialog.findByText('ROMs/psx/Arc Drift (Japan).chd')).toBeVisible()
  expect(dialog.getByText('scph5501.bin, scph5500.bin')).toBeVisible()
  await user.click(dialog.getByRole('button', { name: /^Updated/ }))
  expect(await dialog.findByText('ES-DE/gamelists/snes/gamelist.xml')).toBeVisible()
  expect(dialog.getByText('Before 3 KB, after 4 KB')).toBeVisible()
  await user.click(dialog.getByRole('button', { name: /^Different/ }))
  expect(await dialog.findByText('A different file is already there.')).toBeVisible()
  await user.click(dialog.getByRole('button', { name: /^Identical/ }))
  expect(await dialog.findByText('No files')).toBeVisible()
})

test('excluded games are listed with the reason', async () => {
  const { user } = await openReview('MinUI')
  await user.click(button('6 games left out · Review'))
  const dialog = within(screen.getByRole('dialog', { name: 'Games left out' }))
  expect(await dialog.findByText('Blue Meridian')).toBeVisible()
  expect(dialog.getAllByText('Its file is not verified.')).toHaveLength(6)
})

test('two files with one name are both listed as left out', async () => {
  const { user } = await openReview('MinUI', undefined, {
    arrange: (_, api) => {
      const file = {
        path: 'Roms/A/patch.bps',
        state: 'excluded',
        bytes: 1,
        title: null,
        bytesBefore: null,
      } as const
      const rows = ['first', 'second'].map((reason) => ({ ...file, reason }))
      api.plannedFiles = async () => ({ total: 2, rows })
    },
  })
  await user.click(button('6 games left out · Review'))
  expect(await screen.findByText('first')).toBeVisible()
  expect(screen.getByText('second')).toBeVisible()
})

test('a missing file is looked for with the target of the reviewed export', async () => {
  const { user, api } = await openReview('ES-DE', 'Linux')
  const details = vi.spyOn(api, 'systemFileDetails')
  const check = vi.spyOn(api, 'checkFile')
  await user.click(button('Locate file'))
  await user.click(await screen.findByRole('button', { name: 'Choose file' }))
  await waitFor(() => expect(check).toHaveBeenCalledOnce())
  expect(check.mock.lastCall![2]).toBe('es-de-linux')
  expect(details).toHaveBeenCalledWith('scph5502.bin', 'es-de-linux')
})

test('a warning names its cause, games and fix, and advice about the card is shown', async () => {
  const warning: ExportWarning = {
    id: 'arcade_set/arcade/clone',
    cause: 'arcade_set',
    text: 'orbit2.zip needs orbit.zip.',
    games: 7,
    examples: [{ id: 1, title: 'Orbit Two', system: 'arcade' }],
    locate: null,
    needsAnswer: false,
  }
  await planned(() => ({ warnings: [warning], notices: ['POCKET is a card of the same system.'] }))
  expect(screen.getByText('Arcade set may not match · 7 games')).toBeVisible()
  expect(screen.getByText('Orbit Two and 6 more')).toBeVisible()
  expect(screen.queryByRole('button', { name: 'Locate file' })).toBeNull()
  expect(button('Leave games out')).toBeVisible()
  expect(screen.getByText('POCKET is a card of the same system.')).toBeVisible()
})

test('an untried target is named as such again', async () => {
  await openReview('MinUI')
  expect(summary()).toHaveTextContent('Not tried on a real device yet. Saves are untouched.')
})

test.each([
  ['linux', true],
  ['server', false],
  ['card', false],
])('a launcher that runs on %s is to be closed first: %s', async (system, isClosed) => {
  await planned((plan) => ({ target: { ...plan.target, runsOn: [system] } }))
  expect(summary()).toHaveTextContent('Saves are untouched.')
  const text = summary().textContent
  expect(text.includes('Close MinUI before exporting.')).toBe(isClosed)
})

test('a place that went away can be checked again', async () => {
  const { user, api } = await openReview('MinUI')
  const away = { kind: 'destination_offline', message: '/Games is not connected' }
  vi.spyOn(api, 'planExport').mockRejectedValueOnce(away)
  await user.click(tick('Game Boy'))
  expect(await screen.findByText('/Games is not connected')).toBeVisible()
  expect(screen.queryByRole('complementary')).toBeNull()
  await user.click(button('Check again'))
  await screen.findByRole('complementary')
  expect(startButton()).toBeEnabled()
})

test('a plan that no longer holds is made again instead of starting', async () => {
  const { user, api } = await openReview('MinUI')
  const changed = { kind: 'refused', message: 'The card was changed.' }
  vi.spyOn(api, 'startExport').mockRejectedValueOnce(changed)
  const plan = vi.spyOn(api, 'planExport')
  await user.click(startButton())
  expect(await screen.findByRole('alert')).toHaveTextContent('The card was changed.')
  expect(plan).toHaveBeenCalledOnce()
  await waitFor(() => expect(startButton()).toBeEnabled())
})

test('the keyboard alone leads from the destination to the start', async () => {
  const { user } = await openExport()
  expect(headline()).toHaveFocus()
  const goTo = async (name: string | RegExp) => {
    const wanted = screen.getByRole('button', { name })
    for (let i = 0; i < 60 && document.activeElement !== wanted; i++) await user.tab()
    expect(wanted).toHaveFocus()
    await user.keyboard('{Enter}')
  }
  await goTo(/POCKET/)
  await user.selectOptions(screen.getByLabelText('Format'), 'MinUI')
  await waitFor(() => expect(button('Review export')).toBeEnabled())
  await goTo('Review export')
  expect(headline()).toHaveFocus()
  await user.click(tick('PlayStation'))
  await waitFor(() => expect(startButton()).toBeEnabled())
  await goTo(/^Export \d+ games$/)
  expect(await screen.findByText(/exported and checked$/, { selector: 'h2' })).toBeVisible()
})

test('chosen covers and what nobody knows are in the list of files, not among the warnings', async () => {
  const { user } = await planned(() => ({
    covers: {
      total: 3,
      rows: [
        { game: 'Bitstream', cover: 'Bitstream (USA) back.png', chosen: true },
        { game: 'Iris Bay', cover: 'Iris Bay (USA).png', chosen: false },
      ],
    },
    notKnown: [{ text: 'PlayStation games may need boot.bin.', games: 4 }],
  }))
  expect(summary()).not.toHaveTextContent('boot.bin')
  await user.click(button('Review files'))
  const dialog = screen.getByRole('dialog')
  expect(dialog).toHaveTextContent('PlayStation games may need boot.bin. · 4 games')
  expect(dialog).toHaveTextContent('Bitstream (USA) back.png Chosen by you')
  expect(dialog).toHaveTextContent('Iris Bay (USA).png The main cover is missing or can’t be used')
  expect(dialog).toHaveTextContent('and 1 more game')
})

test('an arcade list is asked for only with arcade games, and planned with at once', async () => {
  const { user, world } = await openReview('MinUI', undefined, {
    arrange: (world) => {
      const [first, ...others] = world.games
      world.games = [{ ...first!, system: 'arcade', status: 'verified' }, ...others]
      world.picks = ['/Games/Library', '/Games/notes.txt', '/Games/sets.dat']
    },
  })
  const choose = button('Choose arcade list')
  await user.click(choose)
  expect(await screen.findByRole('alert')).toHaveTextContent('is not a list of arcade sets')
  await user.click(button('Choose arcade list'))
  expect(await screen.findByText('/Games/sets.dat')).toBeVisible()
  world.arcadeList = { path: '/Games/sets.dat', readable: false }
  world.changed()
  expect(await screen.findByText('The arcade list can’t be read')).toBeVisible()
  await user.click(tick('Arcade'))
  await waitFor(() => expect(screen.queryByText('/Games/sets.dat')).toBeNull())
})

test('a game list names the games that will be there and offers the others', async () => {
  const { user, api } = await openReview('ES-DE', 'Linux')
  const plan = vi.spyOn(api, 'planExport')
  await user.click(tick('Game Boy Advance'))
  await user.click(tick('Weekend'))
  await waitFor(() =>
    expect(screen.getByText(/^2 games → ES-DE\/collections\/custom-Weekend.cfg/)).toBeVisible(),
  )
  expect(screen.getByText(/Bitstream isn't in this export\./)).toBeVisible()
  await user.click(button('Export it too'))
  await waitFor(() => expect(screen.getByText(/^3 games → /)).toBeVisible())
  expect(screen.queryByText(/isn't in this export/)).toBeNull()
  expect(plan.mock.lastCall![0].gameLists).toEqual([1])
})

test('switching a list on in ES-DE is a yes of its own', async () => {
  const { user, api } = await openReview('ES-DE', 'Linux')
  const plan = vi.spyOn(api, 'planExport')
  expect(screen.queryByRole('checkbox', { name: /^Switch/ })).toBeNull()
  await user.click(tick('Weekend'))
  const yes = await screen.findByRole('checkbox', { name: 'Switch Weekend on in ES-DE' })
  expect(yes).not.toBeChecked()
  expect(plan.mock.lastCall![0].switchOnLists).toBe(false)
  expect(
    screen.getByText(/changes the launcher's settings in ES-DE\/settings\/es_settings.xml/),
  ).toBeVisible()
  await user.click(yes)
  await waitFor(() => expect(plan.mock.lastCall![0].switchOnLists).toBe(true))
  expect(tick('Switch Weekend on in ES-DE')).toBeChecked()
})

test('a target without lists says why', async () => {
  const { user } = await openReview('Plain folders')
  await user.click(tick('Racing'))
  expect(await screen.findByText('A plain folder has no lists.')).toBeVisible()
})

test('an update says what came back from the destination and what could not', async () => {
  const update = {
    destination: 'Handheld',
    addedGames: 0,
    changedGames: 0,
    leftOver: [],
    changesBack: {
      favourites: 2,
      played: 1,
      questions: 1,
      cannot: ['play_time' as const],
      unreadable: ['/Games/Library/roms/gba/gamelist.xml'],
      change: 1,
    },
  }
  await planned(() => ({ update }))
  const back = within(screen.getByText('Back from Handheld').parentElement!)
  expect(back.getByText('2 games with a changed favourite mark')).toBeVisible()
  expect(back.getByText('1 game played there')).toBeVisible()
  expect(back.getByText('1 change to look at in Needs attention')).toBeVisible()
  const list = '/Games/Library/roms/gba/gamelist.xml'
  expect(back.getByText(`${list} can’t be read, so nothing came back from it.`)).toBeVisible()
  expect(back.getByText('Handheld can’t give back: time played')).toBeVisible()
})

test('the review of a later app of a destination shows nothing about what came back', async () => {
  const update = { destination: 'Handheld', addedGames: 0, changedGames: 0, leftOver: [] }
  await planned(() => ({ update }))
  expect(screen.getByText('MinUI → /Games/Library')).toBeVisible()
  expect(screen.queryByText('Back from Handheld')).toBeNull()
})

test('names from the game database are offered where the launcher looks for artwork', async () => {
  const { user, api } = await openReview('RetroFrame')
  const plan = vi.spyOn(api, 'planExport')
  expect(within(summary()).getByText('Titles and artwork stay in your vault.')).toBeVisible()
  const names = tick('Use the names from the game database')
  expect(names).not.toBeChecked()
  await user.click(names)
  await waitFor(() => expect(plan.mock.lastCall![0].databaseNames).toBe(true))
  expect(names).toBeChecked()
})

test('other targets offer no names from the game database', async () => {
  await openReview('MinUI')
  expect(
    screen.queryByRole('checkbox', { name: 'Use the names from the game database' }),
  ).not.toBeInTheDocument()
})
