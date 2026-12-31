import { screen, waitFor, within } from '@testing-library/svelte'
import type { UserEvent } from '@testing-library/user-event'
import type { World } from '../../lib/mock'
import { openApp } from '../../open-app'
import { pickedOf } from './picked.svelte'

// Choosing among a game's pictures and values, and for ticked games (J22.8).

const ALPINE = 21
const panel = () => screen.getByRole('complementary', { name: 'Game details' })
const status = (text: string | RegExp) =>
  waitFor(() => expect(within(panel()).getByText(text)).toBeVisible())

async function go(user: UserEvent, name: string) {
  await user.click(await screen.findByRole('row', { name: new RegExp(`^${name},`) }))
  await within(panel()).findByRole('heading', { name })
}

async function openAlpine() {
  const opened = await openApp({
    arrange: (world: World) => {
      world.game(ALPINE).media = ['cover', 'screenshot']
    },
  })
  await opened.user.click(await screen.findByRole('row', { name: /^Alpine Run,/ }))
  await within(panel()).findByRole('heading', { name: 'Alpine Run' })
  return opened
}

test('one click uses another cover, and Undo uses the first one again', async () => {
  const { user } = await openAlpine()
  const strip = await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  const [own, cache] = within(strip)
    .getAllByRole('button', { pressed: undefined })
    .filter((button) => button.hasAttribute('aria-pressed')) as [HTMLElement, HTMLElement]
  expect(own).toHaveAccessibleName(/^Cover 1 of 2 · .* · OLD CARD · ES-DE · in use$/)
  expect(own).toHaveAttribute('aria-pressed', 'true')
  expect(cache).toHaveAccessibleName(/^Cover 2 of 2 · .*Made smaller by Skyscraper$/)
  expect(within(panel()).getByText(/^In use:/).parentElement).toHaveTextContent(/600|640/)

  await user.click(cache)
  await status(/^Cover 2 of 2 · .* is in use now\.$/)
  expect(cache).toHaveAttribute('aria-pressed', 'true')
  await user.click(within(panel()).getByRole('button', { name: /^Undo · Cover 2 of 2/ }))
  await status(/^Undone\. Cover 1 of 2 · .* is in use again\.$/)
  await waitFor(() => expect(document.activeElement).toHaveAttribute('aria-pressed', 'true'))
  expect(document.activeElement).toHaveAccessibleName(/^Cover 1 of 2/)
})

test('the arrows move between pictures, Delete removes one and focus goes to Undo', async () => {
  const { user } = await openAlpine()
  const strip = await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  const first = within(strip).getByRole('button', { name: /^Cover 1 of 2/ })
  expect(first).toHaveAttribute('aria-keyshortcuts', 'Delete')
  first.focus()
  await user.keyboard('{ArrowRight}')
  expect(document.activeElement).toHaveAccessibleName(/^Cover 2 of 2/)
  await user.keyboard('{Delete}')
  await status(/^Cover 2 of 2 · .* removed\.$/)
  expect(within(panel()).queryByRole('group', { name: /^Cover ·/ })).toBeNull()
  const undo = within(panel()).getByRole('button', { name: /^Undo · Cover 2 of 2/ })
  await waitFor(() => expect(document.activeElement).toBe(undo))
  await user.click(undo)
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
})

test('the bin removes the cover in use and says which one is used now', async () => {
  const { user } = await openAlpine()
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  await user.click(within(panel()).getByRole('button', { name: /^Remove cover 1 of 2/ }))
  await status(/^Cover 1 of 2 · .* removed\. Cover 1 of 1 · .* is in use now\.$/)
  expect(within(panel()).getByText(/computer’s bin/)).toBeVisible()
})

test('a detail with two values opens them, and one click or Delete works on each', async () => {
  const { user } = await openAlpine()
  const open = await within(panel()).findByRole('button', { name: 'Genre · 2 values · choose' })
  expect(open).toHaveAttribute('aria-expanded', 'false')
  await user.click(open)
  expect(open).toHaveAttribute('aria-expanded', 'true')
  const values = await within(panel()).findByRole('group', { name: 'Genre · 2 values' })
  const [sports, cache] = within(values)
    .getAllByRole('button')
    .filter((button) => button.hasAttribute('aria-pressed')) as [HTMLElement, HTMLElement]
  expect(sports).toHaveAccessibleName('Sports In use · OLD CARD · ES-DE')
  expect(cache).toHaveAccessibleName(/^Sports \(cache\) skyscraper · Skyscraper cache · mobygames$/)

  sports.focus()
  await user.keyboard('{ArrowDown}')
  expect(document.activeElement).toBe(cache)
  await user.keyboard('{Enter}')
  await status('Genre from skyscraper · Skyscraper cache · mobygames is in use now.')
  await user.keyboard('{ArrowUp}')
  expect(document.activeElement).toHaveAccessibleName(/^Sports OLD CARD/)
  await user.keyboard('{Delete}')
  await status('Genre from OLD CARD · ES-DE removed.')
  expect(within(panel()).queryByRole('group', { name: /^Genre ·/ })).toBeNull()
})

test('a removal can still be undone after other changes and on coming back to the game', async () => {
  const { user, api } = await openAlpine()
  const cover = { of: 'media', name: 'cover' } as const
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  await user.click(within(panel()).getByRole('button', { name: /^Remove cover 2 of 2/ }))
  await status(/^Cover 2 of 2 · .* removed\.$/)

  await user.click(screen.getByRole('row', { name: /^Afterglow,/ }))
  await within(panel()).findByRole('heading', { name: 'Afterglow' })
  expect(within(panel()).queryByText(/removed\.$/)).toBeNull()
  await api.setFavorite([ALPINE], true)
  await user.click(screen.getByRole('row', { name: /^Alpine Run,/ }))
  await status(/^Cover 2 of 2 · .* removed\.$/)
  await user.click(within(panel()).getByRole('button', { name: /^Undo · Cover 2 of 2/ }))
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  expect(await api.alternatives(ALPINE, cover)).toHaveLength(2)
})

test('the note and Undo go with what happened since the person came back', async () => {
  const { user, api } = await openAlpine()
  const cover = { of: 'media', name: 'cover' } as const
  const undo = () => within(panel()).queryAllByRole('button', { name: /^Undo · Cover/ })
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  // Only looked at, left and opened again.
  await go(user, 'Afterglow')
  await go(user, 'Alpine Run')
  await user.click(await within(panel()).findByRole('button', { name: /^Remove cover 2 of 2/ }))
  await status(/^Cover 2 of 2 · .* removed\.$/)
  await user.click(undo()[0]!)
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  expect(undo()).toEqual([])

  await user.click(within(panel()).getByRole('button', { name: /^Remove cover 1 of 2/ }))
  await status(/^Cover 1 of 2 · .* removed\./)
  await go(user, 'Afterglow')
  await go(user, 'Alpine Run')
  await status(/^Cover 1 of 2 · .* removed\./)
  await user.click(undo()[0]!)
  await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  expect(await api.alternatives(ALPINE, cover)).toHaveLength(2)
})

test('a removed value can be undone on coming back, although one value is left', async () => {
  const { user } = await openAlpine()
  const choose = { name: 'Genre · 2 values · choose' }
  await user.click(await within(panel()).findByRole('button', choose))
  await user.click(await within(panel()).findByRole('button', { name: /^Remove genre from sky/ }))
  await within(panel()).findByRole('button', { name: /^Undo · Genre/ })
  await go(user, 'Afterglow')
  await go(user, 'Alpine Run')
  await user.click(await within(panel()).findByRole('button', { name: 'Genre · undo a removal' }))
  await user.click(await within(panel()).findByRole('button', { name: /^Undo · Genre/ }))
  await within(panel()).findByRole('button', choose)
  expect(within(panel()).queryByRole('button', { name: 'Genre · undo a removal' })).toBeNull()
})

test('Undo of a removal outlives an unplugged drive, but not another vault', async () => {
  const { world } = await openAlpine()
  const open = world.vault as Extract<typeof world.vault, { state: 'open' }>
  const picked = () => pickedOf(ALPINE, { of: 'media', name: 'cover' })
  const before = picked()
  const { name, path, volume } = open.vault
  world.emit('vault', { state: 'drive_offline', name, path, volume })
  await screen.findByRole('button', { name: 'Retry' })
  world.emit('vault', { state: 'open', vault: { ...open.vault } })
  await screen.findByRole('row', { name: /^Alpine Run,/ })
  expect(picked()).toBe(before)
  world.emit('vault', { state: 'open', vault: { ...open.vault, id: 'another' } })
  await waitFor(() => expect(picked()).not.toBe(before))
})

test('several removals are undone one after the other, the last one first', async () => {
  const { api } = await openApp()
  const undone = vi.spyOn(api, 'undoAlternative').mockResolvedValue()
  const picked = pickedOf(ALPINE, { of: 'media', name: 'cover' })
  const made = (change: number) => Promise.resolve({ alternatives: [], change })
  const say = (name: string) => () => ({ said: name, detail: '', back: `${name} is back.` })
  await picked.remove(made(1), say('One'))
  await picked.remove(made(2), say('Two'))
  await picked.choose(made(3), say('Three'))
  await picked.undo()
  expect([picked.undone, picked.last?.said]).toEqual(['Undone. Three is back.', 'Two'])
  await picked.undo()
  await picked.undo()
  expect(undone.mock.calls).toEqual([[3], [2], [1]])
  expect(picked.last).toBeUndefined()
})

test('a removal ends Undo of the choice before it', async () => {
  const { user } = await openAlpine()
  const strip = await within(panel()).findByRole('group', { name: 'Cover · 2 pictures' })
  const first = within(strip).getByRole('button', { name: /^Cover 1 of 2/ })
  await user.click(within(strip).getByRole('button', { name: /^Cover 2 of 2/ }))
  await status(/^Cover 2 of 2 · .* is in use now\.$/)
  first.focus()
  await user.keyboard('{Delete}')
  await status(/^Cover 1 of 2 · .* removed\.$/)
  await user.click(within(panel()).getByRole('button', { name: /^Undo · Cover 1 of 2/ }))
  await status(/^Undone\. Cover 1 of 2 · .* is back\.$/)
  // The removal ended Undo of the choice before it.
  expect(within(panel()).queryByRole('button', { name: /^Undo · Cover/ })).toBeNull()
})

test('for ticked games it counts first, and Undo in the vault takes the choice back', async () => {
  const { user, api } = await openApp()
  await screen.findByText(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.click(screen.getByLabelText('Select Alpine Run'))
  await user.click(screen.getByRole('button', { name: 'More' }))
  await user.click(screen.getByRole('button', { name: /^Choose what is used/ }))
  const dialog = within(await screen.findByRole('dialog', { name: 'Choose what 2 games use' }))
  await user.selectOptions(
    await dialog.findByLabelText('Use the one from'),
    'skyscraper · Skyscraper cache',
  )
  await dialog.findByText(/^2 games · Afterglow, Alpine Run$|^2 games · Alpine Run, Afterglow$/)
  await user.click(dialog.getByRole('button', { name: 'Use it for 2 games' }))
  // The dialog is gone, and the vault says what it did.
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  const said = await screen.findByText(
    /^2 games now use the cover from skyscraper · Skyscraper cache\.$/,
  )
  expect(said).toHaveAttribute('role', 'status')
  await waitFor(() => expect(screen.getByRole('button', { name: 'More' })).toHaveFocus())
  const cover = { of: 'media', name: 'cover' } as const
  expect((await api.alternatives(ALPINE, cover))[1]!.current).toBe(true)
  const undo = screen.getByRole('button', { name: 'Undo' })
  undo.focus()
  await user.keyboard('{Enter}')
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Undo' })).toBeNull())
  expect((await api.alternatives(ALPINE, cover))[0]!.current).toBe(true)
  const back = screen.getByText('Back as it was. The ticked games use what they used before.')
  expect(back).toHaveAttribute('role', 'status')
  expect(screen.getByRole('button', { name: 'Close' })).toHaveFocus()
  await user.keyboard('{Enter}')
  expect(back.textContent).toBe('')
})

test('a change that changes nothing leaves the choice for ticked games and its line', async () => {
  const { user, api } = await openApp()
  await screen.findByText(/^42 games/)
  await user.click(screen.getByLabelText('Select Alpine Run'))
  await user.click(screen.getByRole('button', { name: 'More' }))
  await user.click(screen.getByRole('button', { name: /^Choose what is used/ }))
  const dialog = within(await screen.findByRole('dialog', { name: /^Choose what/ }))
  await user.selectOptions(
    await dialog.findByLabelText('Use the one from'),
    'skyscraper · Skyscraper cache',
  )
  await user.click(await dialog.findByRole('button', { name: 'Use it for 1 game' }))
  await screen.findByText(/^1 game now uses the cover/)
  // It is a favourite already, so the engine changes and remembers nothing.
  const favorite = vi.spyOn(api, 'setFavorite').mockResolvedValue()
  await user.click(screen.getByRole('button', { name: 'More' }))
  await user.click(screen.getByRole('button', { name: /^Mark as favourites/ }))
  await waitFor(() => expect(favorite).toHaveBeenCalled())
  expect(screen.getByText(/^1 game now uses the cover/)).toBeVisible()
})

test('the note in the vault counts the ticked games that stay as they are', async () => {
  const { user } = await openApp({
    arrange: (world: World) => {
      world.game(ALPINE).media = []
    },
  })
  await screen.findByText(/^42 games/)
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.click(screen.getByLabelText('Select Alpine Run'))
  await user.click(screen.getByRole('button', { name: 'More' }))
  await user.click(screen.getByRole('button', { name: /^Choose what is used/ }))
  const dialog = within(await screen.findByRole('dialog', { name: 'Choose what 2 games use' }))
  await user.selectOptions(
    await dialog.findByLabelText('Use the one from'),
    'skyscraper · Skyscraper cache',
  )
  await user.click(await dialog.findByRole('button', { name: 'Use it for 1 game' }))
  await screen.findByText(/^1 game now uses.* Unchanged: 1 game with none\.$/)
})
