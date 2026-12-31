import { screen, waitFor, within } from '@testing-library/svelte'
import type { World } from '../../lib/mock'
import { openApp, railItem } from '../../open-app'

/** A save that changed on two devices since the last backup. */
const changedTwice = (world: World) => {
  const game = world.games[0]!
  world.questions = [
    {
      id: 3000,
      kind: 'save',
      game: { id: game.id, title: 'Orbit', system: game.system },
      current: { text: 'Orbit.srm, 2026-12-30', field: null, fileId: null, source: 'Handheld' },
      incoming: { text: 'Orbit.srm, 2026-12-31', field: null, fileId: null, source: 'Deck' },
      evidence:
        'This copy may not be the newer one: the save changed at another place too, or it was put back, deleted or started over. Both copies stay in the vault.',
      ignored: false,
    },
  ]
}

test('a save changed at two places is a question, and both copies are shown', async () => {
  const { user, world } = await openApp({ arrange: changedTwice })
  await user.click(railItem('Needs attention'))
  const questions = await screen.findByRole('region', { name: 'Questions' })
  const row = within(questions).getByRole('listitem', { name: 'Orbit' })
  expect(within(row).getByRole('button', { name: 'Keep the newest as it is' })).toBeVisible()
  await user.click(within(row).getByRole('button', { name: 'Review' }))
  const dialog = screen.getByRole('dialog', { name: 'Orbit' })
  expect(within(dialog).getByText('Handheld')).toBeVisible()
  expect(within(dialog).getByText('Deck')).toBeVisible()
  await user.click(within(dialog).getByRole('button', { name: 'This copy is newer' }))
  await waitFor(() => expect(world.answers.get('question-3000')).toBe('accept'))
})
