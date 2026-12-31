import { screen, waitFor, within } from '@testing-library/svelte'
import { vi } from 'vitest'
import { app } from '../../lib/app.svelte'
import { titleOf } from '../../lib/mock/games'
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
  const { user } = await openApp({ arrange: (world) => handheld(world) })
  // D-114
  await user.click(await screen.findByRole('button', { name: 'Export · 1 waiting' }))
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
  expect(await screen.findByRole('status')).toHaveTextContent('Travel is now at POCKET.')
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
  expect(await screen.findByRole('status')).toHaveTextContent(
    'Handheld forgotten. Nothing on RETRO changed.',
  )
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
  const { user, api } = await openExport({
    arrange: (world) => handheld(world, { noMark: true }),
  })
  const move = vi.spyOn(api, 'moveDestinationHere')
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
  expect(move).toHaveBeenCalledWith(1, '/Volumes/RETRO')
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
  await user.click(button('Remember'))
  const said = await screen.findByText('Remembered as Living room')
  expect(said.closest('[role=status]')).not.toBeNull()
  await waitFor(() => expect(button('Show in Export')).toHaveFocus())
  expect(world.destinations.map((one) => [one.name, one.path, one.apps])).toEqual([
    ['Living room', '/Games/Library', ['es-de-linux']],
  ])
  await user.click(button('Show in Export'))
  expect(await screen.findByRole('button', { name: /^Living room/ })).toHaveTextContent(
    'Up to date',
  )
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
  expect(said.closest('[role=status]')).not.toBeNull()
  expect(world.destinations[0]!.apps).toEqual(['minui', 'es-de-linux'])
})
