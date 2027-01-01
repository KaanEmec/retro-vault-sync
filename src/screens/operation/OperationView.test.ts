import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import type { Api } from '../../lib/api'
import type { World } from '../../lib/mock'
import type { Operation, Report } from '../../lib/types'
import { openApp } from '../../open-app'

const heading = (name: string | RegExp) => screen.findByRole('heading', { name })
const button = (name: string) => screen.getByRole('button', { name })
const value = (name: string) => screen.getByText(name).nextElementSibling

/** Starts an import of the invented card and looks at it. */
async function importing(tick = 5) {
  const opened = await openApp()
  opened.world.tick = 5
  const plan = await opened.api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  opened.world.tick = tick
  const { id } = await opened.api.startImport(plan.scanId, plan.choices)
  app.go({ name: 'operation', id })
  return { ...opened, id }
}

/** Opens the app with one more report, as it is after a restart. */
async function withReport(
  operation: Partial<Operation>,
  report: Partial<Report> = {},
  arrange?: (world: World, api: Api) => void,
) {
  const opened = await openApp({
    arrange(world, api) {
      const [earlier] = world.reports as [Report]
      world.reports.unshift({
        ...earlier,
        ...report,
        operation: {
          ...earlier.operation,
          id: 7,
          kind: 'import',
          state: 'partial',
          place: 'OLD CARD',
          games: 3,
          ...operation,
        },
      })
      arrange?.(world, api)
    },
  })
  app.go({ name: 'operation', id: 7 })
  return opened
}
const interrupted: Partial<Operation> = {
  state: 'interrupted',
  endedAt: null,
  doneBytes: 2 * 1024 ** 2,
  totalBytes: 10 * 1024 ** 2,
  stage: 'copying',
  system: 'snes',
  lastFile: 'games/snes/Sunward (USA).sfc',
}

test('a running copy shows place, system, checked amount and time left', async () => {
  await importing(60)
  await heading('Importing and checking')
  expect(
    await screen.findByText(/^OLD CARD · ES-DE\s*\/Volumes\/Archive\/Retro Vault$/),
  ).toBeVisible()
  expect(value('System')).toHaveTextContent('Super Nintendo')
  expect(await screen.findByText('Copying · under a minute left')).toBeVisible()
  await waitFor(() => expect(value('Checked')).toHaveTextContent(/^[1-9][\d.]* MB of 82\.5 MB$/))
})

test('the vault can be browsed during a copy, and the copy opened again', async () => {
  const { user } = await importing(60)
  await user.click(await screen.findByRole('button', { name: 'Browse vault' }))
  expect(await screen.findByText(/^42 games/)).toBeVisible()
  await user.click(button('Copying'))
  await heading('Importing and checking')
})

test('a finished import says what was added and leads to the games', async () => {
  const { user } = await importing()
  await heading('3 games imported and checked')
  expect(value('Games added')).toHaveTextContent('3')
  expect(screen.getByText('Original files are safe')).toBeVisible()
  await user.click(button('View imported games'))
  expect(await heading('Last import')).toBeVisible()
  expect(await screen.findByText(/^3 games/)).toBeVisible()
})

test('the report says how much artwork stayed behind and how much found its game', async () => {
  await withReport({ state: 'done' }, { artworkLeftOut: 2152, artworkLinked: 1 })
  expect(
    await screen.findByText('2,152 artwork files left out, because the game isn’t here'),
  ).toBeVisible()
  expect(screen.getByText('1 artwork file found a game in your vault')).toBeVisible()
})

test('the message about saved games comes again at the end', async () => {
  await importing()
  const message = '2 saved games from OLD CARD are in the vault now. Nothing there changed.'
  expect(await screen.findByText(message)).toBeVisible()
})

const saves = {
  files: 5,
  place: 'OLD CARD',
  inVault: 3,
  states: 2,
  statesLeft: 2,
  bytes: 24_576,
  leftOut: [] as string[],
}

test('save states that the person left behind are not taken for saves that failed', async () => {
  await withReport({ state: 'done' }, { saves })
  expect(await screen.findByText('Saved games are in the vault')).toBeVisible()
  const message = /^3 saved games from OLD CARD are in the vault now\. Nothing there changed\. 2 /
  expect(screen.getByText(message)).toBeVisible()
  expect(screen.queryByText(/couldn’t be copied/)).toBeNull()
})

test('a save that could not be copied says to keep the card', async () => {
  await withReport({ state: 'partial' }, { saves: { ...saves, inVault: 2 } })
  expect(await screen.findByText('Keep your original card')).toBeVisible()
  expect(
    screen.getByText(
      /^2 of 3 saved games from OLD CARD are in the vault now\. 1 isn’t: it couldn’t/,
    ),
  ).toBeVisible()
})

test('nothing says that saves are in the vault when only save states were found and left', async () => {
  await withReport({ state: 'done' }, { saves: { ...saves, files: 2, inVault: 0 } })
  expect(await screen.findByText('Keep your original card')).toBeVisible()
  expect(screen.queryByText('Saved games are in the vault')).toBeNull()
})

test('folders that were left out say to keep the card, though every other save is there', async () => {
  const leftOut = ['saves/psx/duckstation']
  await withReport({ state: 'done' }, { saves: { ...saves, leftOut } })
  expect(await screen.findByText('Keep your original card')).toBeVisible()
  expect(screen.getByText(/nothing was copied from them: saves\/psx\/duckstation\.$/)).toBeVisible()
  expect(screen.queryByText('Saved games are in the vault')).toBeNull()
})

test('undo of an import says that the copies of saves stay', async () => {
  await withReport({ state: 'done' }, { saves, undo: 'undone' })
  expect(await screen.findByText(/The copies of saved games .* stay in the vault\.$/)).toBeVisible()
  expect(screen.queryByText('Your vault is as it was before.')).toBeNull()
})

test('a copy that still compares files can be stopped', async () => {
  const { api } = await withReport({ state: 'running', stage: null })
  const stop = vi.spyOn(api, 'stopOperation')
  expect(await screen.findByText('Comparing files')).toBeVisible()
  button('Stop').click()
  await waitFor(() => expect(stop).toHaveBeenCalledOnce())
})

test('a copy can be stopped and finished later', async () => {
  const { user } = await importing(40)
  await user.click(await screen.findByRole('button', { name: 'Stop' }))
  await heading('Copy stopped')
  expect(screen.getByText('The same location will be checked again before copying.')).toBeVisible()
  await user.click(button('Continue'))
  await heading('Importing and checking')
  await heading('3 games imported and checked')
})

test('after a restart an interrupted copy shows its last checked file and what is left', async () => {
  const { user } = await withReport(interrupted)
  await heading('Copy stopped')
  expect(value('Last checked file')).toHaveTextContent('games/snes/Sunward (USA).sfc')
  expect(value('Still to copy')).toHaveTextContent('8 MB')
  await user.click(button('Continue'))
  await waitFor(() => expect(screen.queryByRole('heading', { name: 'Copy stopped' })).toBeNull())
})

test('Continue on another card is refused and the copy stays stopped', async () => {
  const { user } = await withReport(interrupted, {}, (_, api) => {
    api.continueOperation = () =>
      Promise.reject({ kind: 'refused', message: 'This is a different card.' })
  })
  await user.click(await screen.findByRole('button', { name: 'Continue' }))
  expect(await screen.findByRole('alert')).toHaveTextContent('This is a different card.')
  expect(await heading('Copy stopped')).toBeVisible()
  expect(button('Continue')).toBeEnabled()
})

test('discarding first says which temporary copies go', async () => {
  const { user } = await withReport(interrupted, { root: '/Volumes/Archive/Retro Vault' })
  await user.click(await screen.findByRole('button', { name: 'Discard unfinished work' }))
  const dialog = await screen.findByRole('dialog', { name: 'Discard unfinished work?' })
  expect(dialog).toHaveTextContent('3 temporary copies · 2 MB')
  expect(dialog).toHaveTextContent('/Volumes/Archive/Retro Vault/.unfinished')
  await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
  expect(await heading('Copy stopped')).toBeVisible()
  await user.click(button('Discard unfinished work'))
  await user.click(await screen.findByRole('button', { name: 'Discard' }))
  await heading('Unfinished work discarded')
  expect(screen.queryByText(/imported and checked/)).toBeNull()
})

test('a stopped export can be discarded without its card', async () => {
  const { user } = await withReport({ ...interrupted, kind: 'export' }, {}, (_, api) => {
    const places = ['/Volumes/LOST CARD']
    api.discardPreview = async () => ({ files: 0, bytes: 0, places, offline: true })
  })
  await user.click(await screen.findByRole('button', { name: 'Discard unfinished work' }))
  const dialog = await screen.findByRole('dialog', { name: 'Discard unfinished work?' })
  expect(dialog).toHaveTextContent('The destination is not connected')
  expect(dialog).toHaveTextContent('/Volumes/LOST CARD')
  await user.click(within(dialog).getByRole('button', { name: 'Discard' }))
  await heading('Unfinished work discarded')
})

test.each<[string, Partial<Operation>]>([
  ['partial', { state: 'partial' }],
  ['done with a failed file', { state: 'done' }],
])('an import that is %s is never shown as complete', async (_, operation) => {
  await withReport(operation, {
    gamesAdded: 2,
    failed: [{ name: 'Quiet Planet (USA).sfc', detail: 'The card was removed.' }],
  })
  await heading('Import only partly finished')
  expect(screen.getByText(/2 of 3 games are in your vault\./)).toBeVisible()
  expect(screen.getByText('1 file could not be copied')).toBeVisible()
  expect(screen.getByText('The card was removed.')).toBeVisible()
  expect(screen.queryByText(/imported and checked/)).toBeNull()
})

test('an earlier export opens with its folder, steps and help', async () => {
  await openApp()
  app.go({ name: 'operation', id: 1 })
  await heading('2 games exported and checked')
  expect(screen.getByText('/Games/Library')).toBeVisible()
  expect(screen.getByText('Open ES-DE again to refresh its catalog.')).toBeVisible()
  expect(screen.getByText('Games not showing up?')).toBeVisible()
  expect(document.body).not.toHaveTextContent(/ready to play/i)
})

test('skipped and renamed files are listed, and a long list is cut', async () => {
  const skipped = Array.from({ length: 130 }, (_, i) => ({ name: `File ${i}`, detail: 'known' }))
  await withReport({ state: 'done' }, { skipped, renamed: [{ name: 'A:B', detail: 'A B' }] })
  expect(await screen.findByText('Skipped · 130')).toBeVisible()
  expect(screen.getByText('File 99')).toBeInTheDocument()
  expect(screen.queryByText('File 100')).toBeNull()
  expect(screen.getByText('30 more are in the saved report.')).toBeInTheDocument()
  expect(screen.getByText('Renamed · 1')).toBeVisible()
})

test.each([
  [/^With names/, false],
  [/^Without names/, true],
])('a report is saved %s', async (choice, anonymous) => {
  const { user, api } = await withReport({ state: 'done' }, {}, (world) => {
    world.picks = ['/Desk/report.txt']
  })
  const saveReport = vi.spyOn(api, 'saveReport')
  const pickSaveFile = vi.spyOn(api, 'pickSaveFile')
  await user.click(await screen.findByRole('button', { name: 'Save report' }))
  await user.click(await screen.findByRole('button', { name: choice }))
  expect(await screen.findByText('Report saved')).toBeVisible()
  expect(saveReport).toHaveBeenCalledWith(7, '/Desk/report.txt', anonymous)
  // The suggested name must not give away what the shared copy leaves out.
  expect(pickSaveFile.mock.calls[0]![1]).toBe('import-report-2026-12-29.txt')
})

test('progress is announced every ten seconds and the result once', async () => {
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
  const { world, id } = await importing(1_000_000)
  await heading('Importing and checking')
  const status = screen.getByRole('status')
  const heard: string[] = []
  new MutationObserver(() => heard.push(status.textContent)).observe(status, {
    childList: true,
    characterData: true,
    subtree: true,
  })
  const { operation } = world.reports.find((report) => report.operation.id === id)!
  const step = async (percent: number) => {
    operation.doneBytes = (operation.totalBytes * percent) / 100
    world.emit('operation', { ...operation })
    await waitFor(() => expect(screen.getByText(`${percent}%`)).toBeVisible())
  }
  for (const percent of [10, 20, 30]) await step(percent)
  expect(heard).toEqual([])
  vi.advanceTimersByTime(10_000)
  await waitFor(() => expect(heard).toEqual(['30% checked']))
  Object.assign(operation, { state: 'done', endedAt: '2026-12-30T10:26:00Z' })
  world.emit('operation', { ...operation })
  await heading('3 games imported and checked')
  await waitFor(() => expect(heard).toEqual(['30% checked', '3 games imported and checked']))
  vi.useRealTimers()
})

/** What the window asks before it closes. */
async function closing() {
  let mayClose: () => boolean | Promise<boolean> = () => true
  const opened = await openApp({
    arrange(world, api) {
      world.tick = 60
      api.onClose = async (handler) => {
        mayClose = handler
        return () => {}
      }
    },
  })
  return { ...opened, close: () => mayClose() }
}

test('the window closes without a question when nothing is copied', async () => {
  const { close } = await closing()
  expect(await close()).toBe(true)
})

test('closing during a copy asks first, and stops the copy only after a yes', async () => {
  const { user, api, world, close } = await closing()
  const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  await api.startImport(plan.scanId, plan.choices)
  await screen.findByRole('button', { name: 'Copying' })

  const first = close()
  await user.click(await screen.findByRole('button', { name: 'Keep copying' }))
  expect(await first).toBe(false)
  expect(world.lastOperation!.state).toBe('running')

  const second = close()
  await user.click(await screen.findByRole('button', { name: 'Stop and close' }))
  expect(await second).toBe(true)
  expect(world.lastOperation!.state).toBe('interrupted')
})

test.each([
  [{ reason: 'person', detail: '' }, 'You stopped this copy', /Continue whenever/],
  [{ reason: 'disk_full', detail: 'x' }, 'The drive is full', /Free some space/],
  [
    { reason: 'drive_gone', detail: '/Volumes/OLD' },
    'A location is not connected',
    /\/Volumes\/OLD/,
  ],
  [{ reason: 'source_changed', detail: 'Gone.' }, 'The source can’t be read as before', /^Gone\./],
  [{ reason: 'other', detail: 'Odd.' }, 'Something did not work', /^Odd\. Continue to try again/],
  [null, 'This copy ended without notice', /The app was closed/],
] as const)('a stopped copy with %j says why and what to do', async (stopped, title, next) => {
  await withReport({ ...interrupted, stopped })
  expect(await screen.findByText(title)).toBeVisible()
  expect(screen.getByText(next)).toBeVisible()
})

test('a copy that ends while the vault is read again is not shown as running', async () => {
  const { api, world } = await openApp()
  const [report] = world.reports as [Report]
  // The end arrives while the window still asks for the last copy, and the answer is older.
  api.operations = async () => {
    world.emit('operation', { ...report.operation })
    return [{ ...report.operation, state: 'running' }]
  }
  world.emit('vault', world.vault)
  await waitFor(() => expect(button('Import')).toBeVisible())
  await new Promise((done) => setTimeout(done, 50))
  expect(screen.queryByRole('button', { name: 'Copying' })).toBeNull()
})

test('Undo says that the system files and settings of the import stay', async () => {
  const { user } = await importing()
  const undo = await screen.findByRole('button', { name: 'Undo this import' }, { timeout: 4000 })
  await user.click(undo)
  const dialog = await screen.findByRole('dialog', { name: 'Undo this import?' })
  expect(dialog).toHaveTextContent('1 system file or setting this import added stays.')
})

test('Undo names the games that end without a cover', async () => {
  const { user, api } = await importing()
  const asked = api.undoImportPreview
  api.undoImportPreview = async (id) => ({ ...(await asked(id)), leftWithout: ['Alpine Run'] })
  const undo = await screen.findByRole('button', { name: 'Undo this import' }, { timeout: 4000 })
  await user.click(undo)
  const dialog = await screen.findByRole('dialog', { name: 'Undo this import?' })
  expect(dialog).toHaveTextContent(/left without a cover.* Alpine Run/)
})
