import { screen, within } from '@testing-library/svelte'
import type { SaveCopy } from '../../lib/types'
import { openApp } from '../../open-app'

const panel = () => screen.getByRole('complementary', { name: 'Game details' })

const copy = (id: number, cameFrom: string, newest: boolean, asked = false): SaveCopy => ({
  id,
  release: null,
  system: 'snes',
  kind: 'save',
  name: `Alpine Run ${id}.srm`,
  foundAt: `.config/retroarch/saves/${id === 2 ? 'mGBA' : 'gpSP'}/Alpine Run.srm`,
  cameFrom,
  broughtAt: '2026-12-30T10:00:00Z',
  backup: id,
  size: 8192,
  path: `saves/${id}a/${id}a`,
  newest,
  asked,
})

test('Game details lists the copies of a game’s saves, and one is removed with the keyboard', async () => {
  let copies = [copy(2, 'Deck', false, true), copy(1, 'Handheld', true)]
  const removed: number[] = []
  const { user } = await openApp({
    arrange: (_, api) => {
      const details = api.gameDetails
      api.gameDetails = async (id) => ({ ...(await details(id)), saves: copies })
      api.removeSaveCopy = async (id) => {
        removed.push(id)
        copies = copies.filter((one) => one.id !== id)
      }
    },
  })
  await user.click(await screen.findByRole('row', { name: /^Alpine Run,/ }))
  await within(panel()).findByRole('heading', { name: 'Alpine Run' })
  await user.click(within(panel()).getByRole('button', { name: 'Saves' }))
  const saves = within(panel()).getByRole('button', { name: 'Saves · 2' })
  expect(saves).toHaveFocus()
  expect(saves).toHaveAttribute('aria-expanded', 'true')
  await user.click(saves)
  expect(saves).toHaveAttribute('aria-expanded', 'false')
  await user.click(saves)
  expect(within(panel()).getByText('Save · 8 KB · Newest')).toBeVisible()
  expect(within(panel()).getByText('Asked in Needs attention')).toBeVisible()
  expect(within(panel()).getByText(/^From Deck ·/)).toBeVisible()
  expect(within(panel()).getByText('.config/retroarch/saves/mGBA/Alpine Run.srm')).toBeVisible()
  expect(within(panel()).getByText('In the vault: saves/2a/2a')).toBeVisible()

  // Asked first: Keep it changes nothing.
  within(panel()).getByRole('button', { name: 'Remove Alpine Run 2.srm' }).focus()
  await user.keyboard('{Enter}')
  let dialog = screen.getByRole('dialog', { name: 'Remove this copy of Alpine Run 2.srm?' })
  expect(within(dialog).getByText(/The other copies stay/)).toBeVisible()
  await user.click(within(dialog).getByRole('button', { name: 'Keep it' }))
  expect(removed).toEqual([])

  within(panel()).getByRole('button', { name: 'Remove Alpine Run 2.srm' }).focus()
  await user.keyboard('{Enter}')
  dialog = screen.getByRole('dialog', { name: 'Remove this copy of Alpine Run 2.srm?' })
  await user.click(within(dialog).getByRole('button', { name: 'Remove copy' }))
  expect(await within(panel()).findByRole('button', { name: 'Saves · 1' })).toBeVisible()
  expect(removed).toEqual([2])

  // The last copy says so.
  await user.click(within(panel()).getByRole('button', { name: 'Remove Alpine Run 1.srm' }))
  dialog = screen.getByRole('dialog', { name: 'Remove this copy of Alpine Run 1.srm?' })
  expect(within(dialog).getByText(/only copy of this save/)).toBeVisible()
})
