import { screen, waitFor, within } from '@testing-library/svelte'
import type { World } from '../../lib/mock'
import { openApp } from '../../open-app'

// Choosing among a game's pictures and values, and for ticked games (J22.8).

const ALPINE = 21
const panel = () => screen.getByRole('complementary', { name: 'Game details' })
const status = (text: string | RegExp) =>
  waitFor(() => expect(within(panel()).getByText(text)).toBeVisible())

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

test('for ticked games it counts first, uses the choice and Undo takes it back', async () => {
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
  await dialog.findByText(/^2 games now use the cover from skyscraper · Skyscraper cache\./)
  const cover = { of: 'media', name: 'cover' } as const
  expect((await api.alternatives(ALPINE, cover))[1]!.current).toBe(true)
  await user.click(dialog.getByRole('button', { name: 'Undo' }))
  await dialog.findByText(/^Back as it was/)
  expect((await api.alternatives(ALPINE, cover))[0]!.current).toBe(true)
})
