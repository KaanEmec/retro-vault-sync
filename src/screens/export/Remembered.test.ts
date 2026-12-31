import { screen, waitFor, within } from '@testing-library/svelte'
import { vi, type MockInstance } from 'vitest'
import { app } from '../../lib/app.svelte'
import { titleOf } from '../../lib/mock/games'
import { savesOf } from '../../lib/mock/saves'
import type { MockDestination, World } from '../../lib/mock/world'
import { openApp } from '../../open-app'
import { openExport } from './open-export'

const button = (name: string | RegExp) => screen.getByRole('button', { name })
const row = (name: RegExp) => screen.getByRole('button', { name })
const panel = () => screen.getByRole('complementary')
const ids = (world: World, system: string) =>
  world.games.filter((game) => game.system === system).map((game) => game.id)

/** Handheld on RETRO takes every Game Boy game: one is new since its last export, one is no
 *  longer chosen, and two changed. */
function handheld(world: World, change: Partial<MockDestination> = {}) {
  const gb = ids(world, 'gb')
  const gone = ids(world, 'gba')[0]!
  world.destinations.push({
    id: 1,
    name: 'Handheld',
    path: '/Volumes/RETRO',
    apps: ['es-de-linux'],
    otherMark: false,
    scope: { systems: ['gb'], added: [], removed: [] },
    there: [...gb.slice(1), gone],
    changed: gb.slice(1, 3),
    back: { favourites: 2, played: 5, questions: 1, cannot: [], unreadable: [] },
    ...change,
  })
}

test('none remembered says where remembered destinations come from', async () => {
  const { user } = await openApp()
  await user.click(screen.getByRole('button', { name: /^Export$/ }))
  expect(await screen.findByText('Remembered')).toBeVisible()
  expect(screen.getByText(/^None yet\. After an export, its report offers/)).toBeVisible()
})

test('changes waiting are counted from the vault, in words, and the header counts them', async () => {
  let cards: MockInstance | undefined
  const { user, api, world } = await openApp({
    arrange: (world, api) => {
      handheld(world)
      cards = vi.spyOn(api, 'rememberedDestinations')
    },
  })
  // D-114: the header counts after every change, from the vault alone, and reads no card.
  await screen.findByRole('button', { name: 'Export · 1 waiting' })
  const counted = vi.spyOn(api, 'destinationsWaiting')
  cards!.mockClear()
  world.changed()
  await waitFor(() => expect(counted).toHaveBeenCalled())
  expect(cards).not.toHaveBeenCalled()
  await user.click(screen.getByRole('button', { name: 'Export · 1 waiting' }))
  const handheldRow = await screen.findByRole('button', { name: /^Handheld/ })
  expect(handheldRow).toHaveTextContent(
    'Handheld SD card · RETRO · ES-DE Changes waiting · 1 to add · 1 no longer chosen · 2 changed',
  )
  expect(handheldRow).toHaveAttribute('aria-pressed', 'false')
  // Tab reaches the remembered rows before the locations.
  const first = row(/^SD card RETRO/)
  expect(handheldRow.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()

  await user.click(handheldRow)
  expect(handheldRow).toHaveAttribute('aria-pressed', 'true')
  const well = within(panel())
  expect(well.getByRole('heading', { name: 'Handheld' })).toBeVisible()
  expect(well.getByText('All of Game Boy')).toBeVisible()
  expect(well.getByText('1 to add · 1 no longer chosen · 2 changed')).toBeVisible()
  expect(well.getByRole('button', { name: 'Forget' })).toBeEnabled()
  expect(well.getByRole('button', { name: 'Review update' })).toBeEnabled()
})

test('the header counts once after several changes, and one count at a time', async () => {
  const { api, world } = await openApp({ arrange: (world) => handheld(world) })
  await screen.findByRole('button', { name: 'Export · 1 waiting' })
  let answer = (_: number) => {}
  const counted = vi
    .spyOn(api, 'destinationsWaiting')
    .mockImplementation(() => new Promise((resolve) => (answer = resolve)))
  for (let change = 0; change < 5; change++) world.changed()
  await waitFor(() => expect(counted).toHaveBeenCalled())
  expect(counted).toHaveBeenCalledTimes(1)

  // A change while it counts waits for that count to end.
  world.changed()
  await new Promise((resolve) => setTimeout(resolve, 500))
  expect(counted).toHaveBeenCalledTimes(1)
  answer(2)
  await waitFor(() => expect(counted).toHaveBeenCalledTimes(2))
  answer(3)
  expect(await screen.findByRole('button', { name: 'Export · 3 waiting' })).toBeVisible()
})

test('the header counts again after Forget, and keeps its number when a count fails', async () => {
  const { user, api, world } = await openApp({ arrange: (world) => handheld(world) })
  const waiting = () => screen.findByRole('button', { name: 'Export · 1 waiting' })
  await waiting()
  const failed = vi.spyOn(api, 'destinationsWaiting').mockRejectedValueOnce({ kind: 'io' })
  world.changed()
  await waitFor(() => expect(failed).toHaveBeenCalled())
  await new Promise((resolve) => setTimeout(resolve, 100))
  await user.click(await waiting())
  await user.click(await screen.findByRole('button', { name: /^Handheld/ }))
  await user.click(button('Forget'))
  await user.click(await screen.findByRole('button', { name: 'Forget Handheld' }))
  await screen.findByText(/^Handheld forgotten/)
  app.backToVault()
  expect(await screen.findByRole('button', { name: 'Export' })).toBeVisible()
})

test('an up-to-date destination with two apps still brings back favourites and plays', async () => {
  const { user } = await openExport({
    arrange: (world) => {
      const there = ids(world, 'megadrive')
      world.destinations.push({
        id: 2,
        name: 'Living room',
        path: '/Games/Library',
        apps: ['es-de-linux', 'retroarch-linux'],
        otherMark: false,
        scope: { systems: ['megadrive'], added: [], removed: [] },
        there,
      })
    },
  })
  const living = row(/^Living room/)
  expect(living).toHaveTextContent('/Games/Library · ES-DE + RetroArch Up to date')
  await user.click(living)
  expect(within(panel()).getByText('Nothing to write')).toBeVisible()
  expect(within(panel()).getByText(/Files they share are written once\./)).toBeVisible()

  await user.click(button('Review update'))
  await screen.findByText(
    'Each update writes ES-DE + RetroArch. Files they share are written once.',
  )
  expect(await screen.findByRole('button', { name: 'Update Living room' })).toBeVisible()
})

test('a destination that is not connected can not be updated, and says why first', async () => {
  const { user, world, api } = await openExport({
    arrange: (world) =>
      handheld(world, { id: 3, name: 'Travel', path: '/Volumes/TRAVEL', apps: ['minui'] }),
  })
  const travel = row(/^Travel/)
  expect(travel).toHaveTextContent(
    'Not connected · waiting: 1 to add · 1 no longer chosen · 2 changed',
  )
  await user.click(travel)
  const well = within(panel())
  expect(well.getByText('TRAVEL is not connected')).toBeVisible()
  expect(well.getByRole('button', { name: 'Review update' })).toBeDisabled()

  // It's on another card now: places remembered already aren't offered.
  const move = vi.spyOn(api, 'moveDestinationHere')
  await user.click(well.getByRole('button', { name: 'It’s on another card now' }))
  const dialog = within(await screen.findByRole('dialog', { name: 'Where is Travel now?' }))
  expect(dialog.getByRole('button', { name: 'Close' })).toHaveFocus()
  expect(dialog.queryByRole('button', { name: /Studio NAS/ })).toBeNull()
  expect(dialog.getByRole('button', { name: 'This is the card' })).toBeDisabled()
  await user.click(dialog.getByRole('button', { name: /^SD card POCKET/ }))
  expect(dialog.getByText(/Travel is updated at \/Volumes\/POCKET from now on\./)).toBeVisible()
  await user.click(dialog.getByRole('button', { name: 'This is the card' }))
  expect(move).toHaveBeenCalledWith(3, '/Volumes/POCKET')
  const moved = await screen.findByText('Travel is now at POCKET.')
  expect(moved.closest('[aria-live]')).not.toBeNull()
  expect(world.destinations[0]!.path).toBe('/Volumes/POCKET')
  expect(screen.queryByRole('dialog')).toBeNull()
})

test('D-115: choosing a remembered place opens its update, and another app goes there once', async () => {
  const { user } = await openExport({ arrange: (world) => handheld(world) })
  await user.click(row(/^SD card RETRO/))
  expect(row(/^Handheld/)).toHaveAttribute('aria-pressed', 'true')
  expect(within(panel()).getByRole('button', { name: 'Review update' })).toBeVisible()

  await user.click(within(panel()).getByRole('button', { name: 'Export another app here' }))
  await screen.findByText('ES-DE 3.4.0 detected on RETRO. You can change the format.')
  expect(row(/^SD card RETRO/)).toHaveAttribute('aria-pressed', 'true')
  expect(screen.getByText('Handheld has ES-DE already. Choose Handheld above to update it.'))
  expect(button('Review export')).toBeDisabled()
  await user.selectOptions(screen.getByLabelText('Format'), 'MinUI')
  expect(screen.getByText(/An export of another app here can be added to Handheld/)).toBeVisible()
  expect(button('Review export')).toBeEnabled()
})

test('D-115: a card with the mark of a destination opens its update at a new place', async () => {
  const { user, world } = await openExport({
    arrange: (world) => handheld(world, { path: '/Volumes/OLD', mountedAt: '/Volumes/POCKET' }),
  })
  await user.click(row(/^SD card POCKET/))
  await waitFor(() => expect(row(/^Handheld/)).toHaveAttribute('aria-pressed', 'true'))
  expect(await screen.findByText('Handheld is now at POCKET.')).toBeVisible()
  expect(world.destinations[0]!.path).toBe('/Volumes/POCKET')
  expect(within(panel()).getByRole('button', { name: 'Review update' })).toBeEnabled()
})

test('a card at a new place names the folders that stayed behind', async () => {
  const { user, api } = await openExport({
    arrange: (world) => handheld(world, { path: '/Volumes/OLD', mountedAt: '/Volumes/POCKET' }),
  })
  vi.spyOn(api, 'moveDestinationHere').mockResolvedValue(['/Volumes/OLD/pictures'])
  await user.click(row(/^SD card POCKET/))
  expect(
    await screen.findByText(/These folders stayed where they were.*\/Volumes\/OLD\/pictures$/),
  ).toBeVisible()
})

test('a copy at the place of its card is asked about, and nothing is written before', async () => {
  const { user, api } = await openExport({ arrange: (world) => handheld(world, { isTwin: true }) })
  const plan = vi.spyOn(api, 'planUpdate')
  expect(row(/^Handheld/)).toHaveTextContent('Another drive at its place')
  const asked = () => screen.findByRole('dialog', { name: 'Is this the card of Handheld?' })
  for (const first of [
    () => user.click(row(/^SD card RETRO/)),
    () => user.click(button('Review update')),
  ]) {
    await first()
    const dialog = within(await asked())
    expect(dialog.getByText(/it is another drive than at the last update/)).toBeVisible()
    expect(dialog.queryByRole('button', { name: /^It’s a copy/ })).toBeNull()
    await user.click(dialog.getByRole('button', { name: /^Not now/ }))
  }
  expect(plan).not.toHaveBeenCalled()
  await user.click(button('Review update'))
  await user.click(within(await asked()).getByRole('button', { name: /^This is the card/ }))
  expect(await screen.findByText('Back from Handheld')).toBeVisible()
})

test('a mark on another drive moves nothing before the answer that it is the card', async () => {
  const { user, api, world } = await openExport({
    arrange: (world) =>
      handheld(world, { path: '/Volumes/OLD', mountedAt: '/Volumes/POCKET', isTwin: true }),
  })
  const move = vi.spyOn(api, 'moveDestinationHere')
  await user.click(row(/^SD card POCKET/))
  const asked = () => screen.findByRole('dialog', { name: 'Is this the card of Handheld?' })
  const dialog = within(await asked())
  // It may also be a copy in a folder of the same drive.
  expect(
    dialog.getByText(
      'POCKET carries the mark of Handheld, but Handheld was at /Volumes/OLD before. Nothing was written.',
    ),
  ).toBeVisible()
  await user.click(dialog.getByRole('button', { name: /^Not now/ }))
  expect(move).not.toHaveBeenCalled()
  expect(world.destinations[0]!.path).toBe('/Volumes/OLD')

  // A copy gets an export once, like any other card.
  await user.click(row(/^SD card POCKET/))
  await user.click(within(await asked()).getByRole('button', { name: /^It’s a copy/ }))
  await waitFor(() => expect(row(/^SD card POCKET/)).toHaveAttribute('aria-pressed', 'true'))
  expect(row(/^Handheld/)).toHaveAttribute('aria-pressed', 'false')
  expect(move).not.toHaveBeenCalled()

  await user.click(row(/^SD card POCKET/))
  await user.click(within(await asked()).getByRole('button', { name: /^This is the card/ }))
  expect(move).toHaveBeenCalledWith(1, '/Volumes/POCKET')
  expect(await screen.findByText('Handheld is now at POCKET.')).toBeVisible()
})

test('D-115: a card without a record at a remembered place is exported once, with a note', async () => {
  const { user } = await openExport({ arrange: (world) => handheld(world, { blank: true }) })
  expect(row(/^Handheld/)).toHaveTextContent('Another card at its place')
  await user.click(row(/^Handheld/))
  expect(within(panel()).getByText('RETRO has no record of this vault')).toBeVisible()
  expect(within(panel()).getByRole('button', { name: 'Review update' })).toBeDisabled()

  await user.click(row(/^SD card RETRO/))
  await screen.findByText('ES-DE 3.4.0 detected on RETRO. You can change the format.')
  expect(row(/^Handheld/)).toHaveAttribute('aria-pressed', 'false')
  expect(
    screen.getByText(/^RETRO has no record of Handheld, so this export goes there once\./),
  ).toBeVisible()
  await waitFor(() => expect(button('Review export')).toBeEnabled())
})

test('Undo takes back only what came back, and is refused after another change', async () => {
  const { user, api, world } = await openExport({ arrange: (world) => handheld(world) })
  const undo = vi.spyOn(api, 'undoChangesBack')
  await user.click(row(/^Handheld/))
  await user.click(button('Review update'))
  const back = within((await screen.findByText('Back from Handheld')).parentElement!)
  // Another change after it.
  await api.setFavorite([world.games[0]!.id], true)
  await user.click(back.getByRole('button', { name: 'Undo' }))
  expect(undo).toHaveBeenCalledWith(world.fills)
  expect(await screen.findByText('This change can no longer be undone.')).toBeVisible()
  expect(back.queryByText(/was undone/)).toBeNull()
})

test('an update reviews what came back first, removes only what is ticked, and keeps the ticks', async () => {
  const { user, api, world } = await openExport({ arrange: (world) => handheld(world) })
  const plan = vi.spyOn(api, 'planExport')
  await user.click(row(/^Handheld/))
  await user.click(button('Review update'))
  const back = await screen.findByText('Back from Handheld')
  const systems = screen.getByText(/^Games · /)
  expect(back.compareDocumentPosition(systems) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy()
  const came = within(back.parentElement!)
  expect(came.getByText('2 games with a changed favourite mark')).toBeVisible()
  expect(came.getByText('5 games played there')).toBeVisible()
  expect(came.getByRole('button', { name: 'Undo' })).toBeVisible()
  await user.click(came.getByRole('button', { name: 'Undo' }))
  expect(await came.findByText('What came back was undone. It isn’t offered again.')).toBeVisible()

  const gone = world.games.find((game) => game.system === 'gba')!
  const remove = screen.getByRole('checkbox', { name: /^Remove .+ from RETRO$/ })
  expect(screen.getByText('No longer chosen · 1')).toBeVisible()
  expect(remove).not.toBeChecked()
  await user.click(remove)
  await waitFor(() =>
    expect(plan.mock.lastCall![0].update).toEqual({ destination: 1, remove: [gone.id] }),
  )
  expect(remove).toBeChecked()

  // D-116: a game taken out now stays out of later updates.
  const first = world.games.find((game) => game.system === 'gb')!
  await user.click(button('Choose games for Game Boy'))
  await user.click(await screen.findByRole('checkbox', { name: titleOf(first) }))
  const scope = { systems: ['gb'], added: [], removed: [first.id] }
  await waitFor(() => expect(plan.mock.lastCall![0].scope).toEqual(scope))
  const update = await screen.findByRole('button', { name: 'Update Handheld' })
  await waitFor(() => expect(update).toBeEnabled())
  await user.click(update)
  await waitFor(() => expect(world.destinations[0]!.scope).toEqual(scope))
  expect(await screen.findByText('Handheld is up to date', {}, { timeout: 5000 })).toBeVisible()
  await waitFor(() => expect(world.destinations[0]!.there).not.toContain(first.id))
})

test('Escape and Change destination return to step 1 from the review of an update', async () => {
  const { user } = await openExport({ arrange: (world) => handheld(world) })
  await user.click(row(/^Handheld/))
  await user.click(button('Review update'))
  await screen.findByText('Back from Handheld')
  await user.keyboard('{Escape}')
  expect(await screen.findByRole('button', { name: 'Review update' })).toBeVisible()
  expect(row(/^Handheld/)).toHaveAttribute('aria-pressed', 'true')
})

test('forgetting a destination changes nothing at its place and says so', async () => {
  const { user, world, api } = await openExport({ arrange: (world) => handheld(world) })
  const forget = vi.spyOn(api, 'forgetDestination')
  await user.click(row(/^Handheld/))
  await user.click(within(panel()).getByRole('button', { name: 'Forget' }))
  const dialog = within(await screen.findByRole('dialog', { name: 'Forget Handheld?' }))
  expect(dialog.getByText('Nothing on RETRO changes')).toBeVisible()
  // Focus starts on Close, so the explanation is read before the choice.
  expect(dialog.getByRole('button', { name: 'Close' })).toHaveFocus()
  // Escape changes nothing, and focus goes back to Forget.
  await user.keyboard('{Escape}')
  expect(world.destinations).toHaveLength(1)
  expect(within(panel()).getByRole('button', { name: 'Forget' })).toHaveFocus()
  await user.click(within(panel()).getByRole('button', { name: 'Forget' }))
  await user.click(await screen.findByRole('button', { name: 'Forget Handheld' }))
  expect(forget).toHaveBeenCalledWith(1)
  const said = await screen.findByText('Handheld forgotten. Nothing on RETRO changed.')
  expect(said.closest('[aria-live]')).not.toBeNull()
  expect(world.destinations).toEqual([])
  // None is left, so focus is on the first location.
  await waitFor(() => expect(row(/^SD card RETRO/)).toHaveFocus())
})

test('a card with another mark is asked about before its update', async () => {
  const { user, api } = await openExport({
    arrange: (world) => handheld(world, { otherMark: true }),
  })
  const move = vi.spyOn(api, 'moveDestinationHere')
  expect(row(/^Handheld/)).toHaveTextContent('Another mark on the card')
  await user.click(row(/^Handheld/))
  await user.click(button('Review update'))
  const dialog = within(
    await screen.findByRole('dialog', { name: 'Is this the card of Handheld?' }),
  )
  expect(dialog.getByRole('button', { name: 'Close' })).toHaveFocus()
  expect(dialog.getByText(/a copy of Handheld made before its last update/)).toBeVisible()
  await user.click(dialog.getByRole('button', { name: /^Not now/ }))
  expect(move).not.toHaveBeenCalled()
  await user.click(button('Review update'))
  await user.click(await screen.findByRole('button', { name: /^This is the card/ }))
  expect(move).toHaveBeenCalledWith(1, '/Volumes/RETRO')
  expect(await screen.findByText('Back from Handheld')).toBeVisible()
})

test('a card without a mark is exported once, and its report asks whether it is the card', async () => {
  const { user, api, world } = await openExport({
    arrange: (world) => handheld(world, { noMark: true }),
  })
  const move = vi.spyOn(api, 'moveDestinationToExport')
  await user.click(row(/^Handheld/))
  expect(within(panel()).getByText('This card has no mark yet')).toBeVisible()
  await user.click(button('Export once'))
  await screen.findByText(/An export of another app here can be added to Handheld/)
  await user.click(button('Review export'))
  await user.click(await screen.findByRole('button', { name: 'None' }))
  await user.click(screen.getByRole('checkbox', { name: 'Game Boy' }))
  const start = await screen.findByRole('button', { name: /^Export [\d,]+ games?$/ })
  await waitFor(() => expect(start).toBeEnabled())
  await user.click(start)
  const isCard = await screen.findByRole('button', { name: 'This is the card' }, { timeout: 5000 })
  expect(screen.getByText(/RETRO now carries the mark of this export\./)).toBeVisible()
  await user.click(isCard)
  // The mark of this export, whatever card is at the place by now.
  expect(move).toHaveBeenCalledWith(1, world.lastOperation!.id)
  expect(await screen.findByText('From now on Handheld is updated on RETRO.')).toBeVisible()
})

test('the report of an export remembers its destination by name', async () => {
  const { user, world } = await openApp()
  app.go({ name: 'operation', id: 1 })
  const name = await screen.findByRole('textbox', { name: 'Name of this destination' })
  expect(name).toHaveValue('Library')
  expect(screen.getByText('All of Super Nintendo')).toBeVisible()
  await user.clear(name)
  await user.type(name, 'Living room')
  // The region is there before its text, so that screen readers say it.
  const regions = [...document.querySelectorAll('[aria-live]')]
  const region = regions.find((one) => !one.textContent?.trim())
  expect(region).toBeDefined()
  await user.click(button('Remember'))
  await waitFor(() => expect(region).toHaveTextContent('Remembered as Living room'))
  await waitFor(() => expect(button('Show in Export')).toHaveFocus())
  expect(world.destinations.map((one) => [one.name, one.path, one.apps])).toEqual([
    ['Living room', '/Games/Library', ['es-de-linux']],
  ])
  await user.click(button('Show in Export'))
  expect(await screen.findByRole('button', { name: /^Living room/ })).toHaveTextContent(
    'Up to date',
  )
})

test('the report of an update with a failed file says what still waits', async () => {
  await openApp({
    arrange: (world) => {
      handheld(world)
      const report = world.reports.find(({ operation }) => operation.id === 1)!
      Object.assign(report, { updated: 1 })
      report.operation.state = 'partial'
    },
  })
  app.go({ name: 'operation', id: 1 })
  await screen.findByText('Waiting for Handheld · 1 to add · 1 no longer chosen · 2 changed')
  expect(screen.queryByText('Handheld is up to date')).toBeNull()
})

test('the report of an update with a failed file says so when nothing waits', async () => {
  await openApp({
    arrange: (world) => {
      handheld(world, { there: ids(world, 'gb'), changed: [] })
      const report = world.reports.find(({ operation }) => operation.id === 1)!
      Object.assign(report, { updated: 1 })
      report.operation.state = 'partial'
    },
  })
  app.go({ name: 'operation', id: 1 })
  expect(await screen.findByText('Not every file reached Handheld')).toBeVisible()
  expect(screen.queryByText('Handheld is up to date')).toBeNull()
})

test('the report of another app at a remembered place offers to add it', async () => {
  const { user, world } = await openApp({
    arrange: (world) =>
      world.destinations.push({
        id: 4,
        name: 'Library',
        path: '/Games/Library',
        apps: ['minui'],
        otherMark: false,
      }),
  })
  app.go({ name: 'operation', id: 1 })
  await user.click(await screen.findByRole('button', { name: 'Add ES-DE' }))
  const said = await screen.findByText('ES-DE was added to Library.')
  expect(said.closest('[aria-live]')).not.toBeNull()
  expect(world.destinations[0]!.apps).toEqual(['minui', 'es-de-linux'])
})

test('an update with only new saves shows them, and keeps them when a tick plans it again', async () => {
  const { user, world, api } = await openExport({
    arrange: (world) =>
      world.destinations.push({
        id: 2,
        name: 'Living room',
        path: '/Games/Library',
        apps: ['es-de-linux', 'retroarch-linux'],
        otherMark: false,
        scope: { systems: ['megadrive'], added: [], removed: [] },
        there: ids(world, 'megadrive'),
      }),
  })
  await user.click(row(/^Living room/))
  await user.click(button('Review update'))
  const saves = () => screen.findByRole('region', { name: 'Saves from Living room' })
  expect(within(await saves()).getByText('1 save copied into the vault')).toBeVisible()
  expect(screen.getAllByRole('region', { name: 'Saves from Living room' })).toHaveLength(1)

  const planned = vi.spyOn(api, 'planExport')
  const states = { name: 'Back up save states too' }
  await user.click(within(await saves()).getByRole('checkbox', states))
  await user.click(screen.getByRole('checkbox', { name: 'Cover' }))
  await waitFor(() => expect(planned).toHaveBeenCalled())
  expect(within(await saves()).getByText('1 save copied into the vault')).toBeVisible()
  expect(within(await saves()).getByRole('checkbox', states)).not.toBeChecked()

  await user.click(within(await saves()).getByRole('button', { name: 'Undo this backup' }))
  expect(await within(await saves()).findByText(/^The backup was taken back/)).toBeVisible()
  expect(savesOf(world, world.games[0]!.id)).toEqual([])
})
