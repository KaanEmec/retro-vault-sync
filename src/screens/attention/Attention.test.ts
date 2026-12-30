import { screen, waitFor, within } from '@testing-library/svelte'
import { openApp, railItem } from '../../open-app'
import { app } from '../../lib/app.svelte'
import type { Question } from '../../lib/types'
import type { World } from '../../lib/mock'

async function openAttention(options?: Parameters<typeof openApp>[0]) {
  const opened = await openApp(options)
  await opened.user.click(railItem('Needs attention'))
  await screen.findByRole('region', { name: 'Problems' })
  return opened
}
const problems = () => screen.getByRole('region', { name: 'Problems' })
const questions = () => screen.getByRole('region', { name: 'Questions' })
const button = (name: string | RegExp, within_: HTMLElement = document.body) =>
  within(within_).getByRole('button', { name })

const covers = (world: World) => {
  world.games = world.games.map((game) => ({ ...game, status: 'verified' }))
  world.questions = Array.from({ length: 38 }, (_, i): Question => {
    const game = world.games[i]!
    return {
      id: 1000 + i,
      kind: 'media',
      game: { id: game.id, title: `Cover ${i}`, system: game.system },
      current: { text: 'Your cover', field: null, fileId: game.id * 10, source: null },
      incoming: { text: 'New cover', field: null, fileId: game.id * 10, source: 'OLD CARD' },
      evidence: 'The import brought another picture.',
      ignored: false,
    }
  })
}

const strayPictures = (world: World) => {
  world.questions = [0, 1].map((i): Question => {
    const incoming = { text: `stray ${i}.png`, field: null, fileId: 210, source: 'OLD CARD' }
    const evidence = 'Its name leads to no single game.'
    const kind = 'unmatched-media'
    return { id: 2000 + i, kind, game: null, current: null, incoming, evidence, ignored: false }
  })
}

test('problems and questions are two groups, and only problems are counted in the rail', async () => {
  await openAttention()
  const rows = within(problems()).getAllByRole('listitem')
  expect(rows).toHaveLength(5)
  expect(within(questions()).getAllByRole('listitem')).toHaveLength(2)
  expect(railItem('Needs attention')).toHaveAccessibleName('Needs attention 5')
})

test('one missing file used by 40 games is one row', async () => {
  await openAttention({
    arrange: (world) => {
      const europe = world.games.find((g) => g.system === 'psx' && g.region === 'Europe')!
      const game = { ...europe, status: 'verified' as const }
      world.games = Array.from({ length: 40 }, (_, i) => ({ ...game, id: i + 1 }))
    },
  })
  const rows = within(problems()).getAllByRole('listitem')
  expect(rows).toHaveLength(1)
  expect(rows[0]).toHaveAccessibleName('scph5502.bin')
  expect(rows[0]).toHaveTextContent(/40 games .+ and 37 more/)
  expect(rows[0]).toHaveTextContent('May not start in Beetle PSX.')
})

test('accepting 38 covers and pressing Undo brings back all 38 questions', async () => {
  const { user } = await openAttention({ arrange: covers })
  await user.click(button('Use all 38 new pictures'))
  await screen.findByText('No open questions.')
  await user.click(button('Undo last action'))
  await waitFor(() => expect(within(questions()).getAllByRole('listitem')).toHaveLength(38))
})

test('a cover is compared with the incoming one before it is used', async () => {
  const { user, world } = await openAttention({ arrange: covers })
  const row = within(questions()).getByRole('listitem', { name: 'Cover 0' })
  await user.click(button('Review', row))
  const dialog = screen.getByRole('dialog', { name: 'Cover 0' })
  expect(within(dialog).getAllByRole('img')).toHaveLength(2)
  await user.click(button('Keep mine', dialog))
  await waitFor(() => expect(within(questions()).getAllByRole('listitem')).toHaveLength(37))
  expect(world.answers.get('question-1000')).toBe('reject')
})

test('an ignored item is hidden until asked for, and can be restored', async () => {
  const { user } = await openAttention()
  await user.click(button('Ignore', within(problems()).getAllByRole('listitem')[0]!))
  await waitFor(() => expect(within(problems()).getAllByRole('listitem')).toHaveLength(4))
  await user.click(screen.getByRole('checkbox', { name: 'Show ignored · 1' }))
  await user.click(await screen.findByRole('button', { name: 'Stop ignoring' }))
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Stop ignoring' })).toBeNull())
  expect(within(problems()).getAllByRole('listitem')).toHaveLength(5)
})

test('a changed file is compared with the expected one and can be taken as it is', async () => {
  const { user } = await openAttention()
  const before = within(problems()).getAllByRole('listitem').length
  await user.click(screen.getAllByRole('button', { name: 'Compare' })[0]!)
  const dialog = screen.getByRole('dialog')
  expect(within(dialog).getByRole('region', { name: 'Expected' })).toHaveTextContent('a41c')
  expect(within(dialog).getByRole('region', { name: 'Current' })).toHaveTextContent('5e1f')
  await user.click(button('Use the current file', dialog))
  await waitFor(() => expect(within(problems()).getAllByRole('listitem')).toHaveLength(before - 1))
})

const nothingWrong = (world: World) => {
  world.games = world.games.map((game) => ({ ...game, status: 'verified', missingDisc: null }))
  world.located.add('scph5502.bin')
}

test('with nothing to do everything is in order', async () => {
  const { user } = await openApp({ arrange: nothingWrong })
  await user.click(railItem('Needs attention'))
  expect(await screen.findByText('Everything is in order')).toBeVisible()
})

test('files that could not be checked are not a clean result', async () => {
  const { user } = await openApp({
    arrange: (world) => {
      nothingWrong(world)
      world.lastCheck = {
        finishedAt: '2026-12-30T10:00:00Z',
        files: 168,
        missing: 0,
        changed: 0,
        unchecked: 12,
      }
    },
  })
  await user.click(railItem('Needs attention'))
  expect(await screen.findByText(/12 could not be checked/)).toBeVisible()
  expect(screen.queryByText('Everything is in order')).toBeNull()
})

test('ignored items are not a clean result', async () => {
  const { user } = await openApp({
    arrange: (world) => {
      nothingWrong(world)
      world.located.delete('scph5502.bin')
      world.answers.set('scph5502.bin', 'ignore')
    },
  })
  await user.click(railItem('Needs attention'))
  expect(await screen.findByText('Nothing left but 1 ignored item')).toBeVisible()
  expect(screen.queryByText('Everything is in order')).toBeNull()
})

test('Check files shows what it found', async () => {
  const { user } = await openAttention()
  await user.click(button('Check files'))
  expect(await screen.findByText(/^Last check/)).toBeVisible()
  expect(screen.getByText(/168 files in the vault/)).toBeVisible()
})

test('one problem opened from a game returns to the game once it is solved', async () => {
  const { user } = await openApp()
  app.go({ name: 'attention', item: 'game-7' })
  await screen.findByRole('button', { name: 'Back to the game' })
  expect(within(problems()).getAllByRole('listitem')).toHaveLength(1)
  await user.click(button('Compare'))
  await user.click(button('Use the current file'))
  await waitFor(() => expect(app.place.name).toBe('vault'))
})

test('ignoring the one item of a game also returns to the game', async () => {
  const { user } = await openApp()
  app.go({ name: 'attention', item: '13' })
  await screen.findByRole('button', { name: 'Back to the game' })
  await user.click(button('Ignore'))
  await waitFor(() => expect(app.place.name).toBe('vault'))
})

test('a game of a problem is opened from its line', async () => {
  const { user } = await openApp()
  await user.click(railItem('Needs attention'))
  const [link] = await screen.findAllByRole('button', { name: 'Blue Meridian' })
  await user.click(link!)
  expect(await screen.findByRole('heading', { name: 'Blue Meridian' })).toBeVisible()
})

test('a picture without a game is linked to the one that the person finds', async () => {
  const { user, api } = await openAttention({ arrange: strayPictures })
  const answer = vi.spyOn(api, 'answerQuestions')
  const group = within(questions()).getByRole('region', { name: 'Media without a certain game' })
  expect(within(group).getByRole('button', { name: 'Leave all of them out' })).toBeVisible()
  expect(within(group).queryByRole('button', { name: /^Link/ })).toBeNull()

  await user.click(within(group).getAllByRole('button', { name: 'Review' })[0]!)
  const link = await screen.findByRole('button', { name: 'Link to this game' })
  expect(link).toBeDisabled()
  await user.type(screen.getByRole('searchbox'), 'alpine')
  await user.click(await screen.findByRole('button', { name: /^Alpine Run/ }))
  expect(link).toBeEnabled()
  await user.click(link)
  expect(answer).toHaveBeenCalledWith([2000], 'accept', 21)
  await waitFor(() => expect(within(questions()).queryByText('stray 0.png')).toBeNull())
  expect(within(questions()).getAllByText('stray 1.png')[0]).toBeVisible()
})

test('of thousands of missing files a hundred are drawn at first', async () => {
  const { user } = await openAttention({
    arrange: (_, api) => {
      const ask = api.attention
      api.attention = async (ignored) => {
        const answer = await ask(ignored)
        const [first] = answer.problems
        const problems = Array.from({ length: 3000 }, (_, i) => ({ ...first!, id: `lost-${i}` }))
        return { ...answer, problems }
      }
    },
  })
  const rows = () => problems().querySelectorAll('ul > li').length
  expect(rows()).toBe(100)
  expect(problems()).toHaveTextContent('3,000')
  await user.click(button('Show 100 more of 3,000'))
  expect(rows()).toBe(200)
})

test('a check goes on while another place is open', async () => {
  const { user, world } = await openAttention()
  world.tick = 60
  await user.click(button('Check files'))
  await user.click(railItem('Settings'))
  await user.click(railItem('Needs attention'))
  expect(screen.getByRole('progressbar', { name: 'Checking files' })).toBeVisible()
  await user.click(button('Stop'))
  expect(await screen.findByRole('button', { name: 'Check files' })).toBeVisible()
})
