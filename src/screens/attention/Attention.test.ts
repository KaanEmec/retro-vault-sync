import { screen, waitFor, within } from '@testing-library/svelte'
import { openApp, railItem } from '../../open-app'
import { app } from '../../lib/app.svelte'
import type { Question } from '../../lib/types'
import type { World } from '../../lib/mock'

async function openAttention(options?: Parameters<typeof openApp>[0]) {
  const opened = await openApp(options)
  await opened.user.click(railItem('Needs attention'))
  await screen.findByRole('table')
  return opened
}
const table = () => screen.getByRole('table', { name: 'Files and questions' })
/** The lines in view, without the heading. */
const lines = () => within(table()).getAllByRole('row').slice(1)
const names = () => lines().map((line) => line.getAttribute('aria-label'))
const line = (name: string) => within(table()).getByRole('row', { name })
/** All lines, also those out of view. */
const total = () => Number(table().getAttribute('aria-rowcount')) - 1
const bulk = () => screen.getByRole('group', { name: 'Answers for the selection' })
const tick = (name: string) => screen.getByRole('checkbox', { name: `Select ${name}` })
const everything = () => screen.getByRole('checkbox', { name: 'Select everything in this list' })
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
      shows: 'cover',
      about: null,
      current: { text: 'Your cover', field: null, fileId: game.id * 10, source: null },
      incoming: { text: 'New cover', field: null, fileId: game.id * 10, source: 'OLD CARD' },
      evidence: 'The import brought another picture.',
      ignored: false,
    }
  })
}

/** Artwork of two games that the vault doesn't have: three files of one, one of the other. */
const strayPictures = (world: World) => {
  const files = [
    ['kof94', 'cover', 'kof94-thumb.png'],
    ['kof94', 'logo', 'kof94-marquee.png'],
    ['kof94', 'video', 'kof94-video.mp4'],
    ['sf2', 'cover', 'sf2-thumb.png'],
  ] as const
  world.questions = files.map(([about, shows, name], i): Question => {
    const incoming = { text: name, field: null, fileId: 210, source: 'OLD CARD' }
    const evidence = 'Its name leads to no single game.'
    const kind = 'unmatched-media'
    const rest = { current: null, incoming, evidence, ignored: false }
    return { id: 2000 + i, kind, game: null, about, shows, ...rest }
  })
}

test('problems and questions are one list, and only problems are counted in the rail', async () => {
  await openAttention()
  expect(total()).toBe(7)
  expect(screen.getByText('7 lines')).toBeVisible()
  expect(railItem('Needs attention')).toHaveAccessibleName('Needs attention 5')
})

test('one missing file used by 40 games is one line', async () => {
  await openAttention({
    arrange: (world) => {
      const europe = world.games.find((g) => g.system === 'psx' && g.region === 'Europe')!
      const game = { ...europe, status: 'verified' as const }
      world.games = Array.from({ length: 40 }, (_, i) => ({ ...game, id: i + 1 }))
    },
  })
  expect(names()).toEqual(['scph5502.bin'])
  expect(lines()[0]).toHaveTextContent('and 39 other games')
  expect(lines()[0]).toHaveTextContent('May not start in Beetle PSX.')
})

test('accepting 38 covers and pressing Undo brings back all 38 questions', async () => {
  const { user } = await openAttention({ arrange: covers })
  await user.selectOptions(screen.getByLabelText('Type'), 'Incoming pictures · 38')
  await user.click(everything())
  expect(within(bulk()).getByText('38 selected')).toBeVisible()
  await user.click(button('Use new picture · 38'))
  await screen.findByRole('button', { name: 'Undo last action' })
  await waitFor(() => expect(screen.queryByText('Cover 0')).toBeNull())
  await user.click(button('Undo last action'))
  await user.selectOptions(screen.getByLabelText('Type'), 'Incoming pictures · 38')
  await waitFor(() => expect(total()).toBe(38))
})

/** A vault of 800 games, of which 17 have another year than the databases. */
async function openBetter() {
  const opened = await openApp({
    arrange: (world) => {
      nothingWrong(world)
      const [game] = world.games
      world.games = Array.from({ length: 800 }, (_, i) => ({
        ...game!,
        id: i + 1,
        system: i % 2 ? 'psx' : 'snes',
        original: { title: `Game ${i}`, release_date: '1994' },
        edits: {},
      }))
      world.wrongYears = 17
    },
  })
  await opened.api.findBetterDetails()
  app.go({ name: 'attention', type: 'better-detail' })
  await screen.findByRole('table')
  return opened
}

test('a narrow table keeps the system and proposed change with each game name', async () => {
  const width = vi.spyOn(Element.prototype, 'clientWidth', 'get').mockReturnValue(420)
  try {
    await openBetter()
    const game = within(line('Game 1')).getByText('Game 1')
    expect(game).toHaveTextContent('PlayStation')
    expect(game).toHaveTextContent('Released: 1994 → 1993')
  } finally {
    width.mockRestore()
  }
})

test('a review of 800 games with 17 different years is two clicks, and Undo brings all back', async () => {
  const { user, world, api } = await openBetter()
  const years = () => world.games.map((game) => game.edits.release_date ?? '1994')
  const answers = vi.spyOn(api, 'answerQuestions')
  expect(total()).toBe(17)
  expect(line('Game 0')).toHaveTextContent('Released: 1994 → 1993')
  expect(line('Game 0')).toHaveTextContent('MAME arcade list')

  await user.click(everything())
  await user.click(button('Use better details · 17'))
  await screen.findByText('Everything is in order')
  expect(answers, 'one change').toHaveBeenCalledTimes(1)
  expect(years().filter((year) => year === '1993')).toHaveLength(17)

  await user.click(button('Undo last action'))
  await waitFor(() => expect(total()).toBe(17))
  expect(years().every((year) => year === '1994')).toBe(true)
})

test('better details are kept out for one console or one detail, and not asked again', async () => {
  const { user, world, api } = await openBetter()
  world.questions.push({
    ...world.questions[0]!,
    id: 9000,
    current: { text: '1', field: 'players', fileId: null, source: 'OLD CARD' },
    incoming: { text: '1-2', field: 'players', fileId: null, source: 'NPlayers' },
  })
  world.changed()
  await waitFor(() => expect(total()).toBe(18))
  expect(lines()[0], 'one detail stands together').toHaveTextContent('Players')
  await user.selectOptions(screen.getByLabelText('Detail'), 'Players · 1')
  await user.click(everything())
  await user.click(button('Use better details · 1'))
  await screen.findByText('Nothing fits this search.')
  await user.selectOptions(screen.getByLabelText('Detail'), 'Every detail')
  await user.selectOptions(screen.getByLabelText('Console'), 'PlayStation')
  await waitFor(() => expect(total()).toBe(8))
  await user.click(everything())
  await user.click(button('Keep mine · 8'))
  await screen.findByText('Nothing fits this search.')
  expect(world.games.every((game) => !('release_date' in game.edits))).toBe(true)
  expect(await api.findBetterDetails()).toEqual({ games: 9, details: 9 })
})

test('a cover is compared with the incoming one before it is used', async () => {
  const { user, world } = await openAttention({ arrange: covers })
  await user.type(screen.getByRole('searchbox'), 'Cover 7')
  await user.click(button('Review', line('Cover 7')))
  const dialog = screen.getByRole('dialog', { name: 'Cover 7' })
  expect(within(dialog).getAllByRole('img')).toHaveLength(2)
  await user.click(button('Keep mine', dialog))
  await screen.findByText('Nothing fits this search.')
  expect(world.answers.get('question-1007')).toBe('reject')
})

test('an ignored item is hidden until asked for, and can be restored', async () => {
  const { user } = await openAttention()
  await user.click(button('Ignore', line('scph5502.bin')))
  await waitFor(() => expect(total()).toBe(6))
  await user.click(screen.getByRole('checkbox', { name: 'Show ignored · 1' }))
  await user.click(await screen.findByRole('button', { name: 'Stop ignoring' }))
  await waitFor(() => expect(screen.queryByRole('button', { name: 'Stop ignoring' })).toBeNull())
  expect(total()).toBe(7)
})

test('files and questions are ignored and restored together', async () => {
  const { user, api } = await openAttention()
  const questions = vi.spyOn(api, 'answerQuestions')
  const problems = vi.spyOn(api, 'answerProblems')
  await user.click(everything())
  await user.click(button('Ignore 7'))
  await screen.findByText('Nothing left but 7 ignored items')
  expect(problems.mock.calls.map(([ids]) => ids.length)).toEqual([5])
  expect(questions.mock.calls.map(([ids]) => ids.length)).toEqual([2])
  await user.click(screen.getByRole('checkbox', { name: 'Show ignored · 7' }))
  await user.click(await screen.findByRole('checkbox', { name: 'Select everything in this list' }))
  await user.click(button('Stop ignoring 7'))
  await screen.findByRole('checkbox', { name: 'Show ignored · 0' })
  expect(total()).toBe(7)
})

test('a changed file is compared with the expected one and can be taken as it is', async () => {
  const { user } = await openAttention()
  await user.click(screen.getAllByRole('button', { name: 'Compare' })[0]!)
  const dialog = screen.getByRole('dialog')
  expect(within(dialog).getByRole('region', { name: 'Expected' })).toHaveTextContent('a41c')
  expect(within(dialog).getByRole('region', { name: 'Current' })).toHaveTextContent('5e1f')
  await user.click(button('Use the current file', dialog))
  await waitFor(() => expect(total()).toBe(6))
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
  expect(total()).toBe(1)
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

test('all artwork of an unknown game is one line, and one game takes all of it', async () => {
  const { user, api } = await openAttention({ arrange: strayPictures })
  const answer = vi.spyOn(api, 'answerQuestions')
  await user.selectOptions(screen.getByLabelText('Type'), 'Artwork without a game · 4')
  expect(names()).toEqual(['kof94', 'sf2'])
  expect(line('kof94')).toHaveTextContent('Cover, Logo, Video')
  expect(screen.getByText('2 lines, 4 items')).toBeVisible()

  await user.click(button('Review', line('kof94')))
  const link = await screen.findByRole('button', { name: 'Link to this game' })
  expect(link).toBeDisabled()
  const dialog = screen.getByRole('dialog', { name: 'kof94' })
  expect(within(dialog).getAllByRole('img'), 'a video is no picture').toHaveLength(2)
  await user.type(within(dialog).getByRole('searchbox'), 'alpine')
  await user.click(await screen.findByRole('button', { name: /^Alpine Run/ }))
  await user.click(link)
  expect(answer).toHaveBeenCalledWith([2000, 2001, 2002], 'accept', 21)
  await waitFor(() => expect(names()).toEqual(['sf2']))
})

test('artwork of games that are not here is deleted at once, after a look at what goes', async () => {
  const { user, api } = await openAttention({ arrange: strayPictures })
  const gone = vi.spyOn(api, 'deleteArtwork')
  await user.selectOptions(screen.getByLabelText('What it shows'), 'Logo')
  expect(names()).toEqual(['kof94'])
  await user.selectOptions(screen.getByLabelText('What it shows'), 'Any picture or video')
  await user.selectOptions(screen.getByLabelText('Type'), 'Artwork without a game · 4')
  await user.click(everything())
  expect(button('Link to a game')).toBeVisible()
  expect(screen.queryByRole('button', { name: /^Accept/ }), 'each needs a game').toBeNull()
  await user.click(button('Delete 4 files'))
  const dialog = await screen.findByRole('dialog', { name: 'Delete 4 files without a game?' })
  expect(await within(dialog).findByText('4 · 2.7 MB')).toBeVisible()
  await user.click(button('Cancel', dialog))
  expect(gone).not.toHaveBeenCalled()

  await user.click(button('Delete 4 files'))
  await waitFor(() => expect(button('Delete', screen.getByRole('dialog'))).toBeEnabled())
  await user.click(button('Delete', screen.getByRole('dialog')))
  expect(gone).toHaveBeenCalledWith([2000, 2001, 2002, 2003])
  await waitFor(() => expect(screen.queryByText('kof94')).toBeNull())
})

test('with a filter for logos only the logos are deleted', async () => {
  const { user, api } = await openAttention({ arrange: strayPictures })
  const gone = vi.spyOn(api, 'deleteArtwork')
  await user.selectOptions(screen.getByLabelText('What it shows'), 'Logo')
  await user.click(everything())
  await user.click(button('Delete 1 file'))
  const dialog = await screen.findByRole('dialog', { name: 'Delete 1 file without a game?' })
  await waitFor(() => expect(button('Delete', dialog)).toBeEnabled())
  await user.click(button('Delete', dialog))
  expect(gone).toHaveBeenCalledWith([2001])
  await user.selectOptions(screen.getByLabelText('What it shows'), 'Any picture or video')
  await waitFor(() => expect(names()).toEqual(expect.arrayContaining(['kof94', 'sf2'])))
})

test('ignored artwork is not offered for deletion before it is asked about again', async () => {
  const { user, api } = await openAttention({ arrange: strayPictures })
  await api.answerQuestions([2003], 'ignore')
  await user.click(screen.getByRole('checkbox', { name: /^Show ignored/ }))
  await user.click(button('Review', await waitFor(() => line('sf2'))))
  const dialog = await screen.findByRole('dialog')
  expect(button('Stop ignoring', dialog)).toBeVisible()
  expect(within(dialog).queryByRole('button', { name: 'Delete' })).toBeNull()
})

test('the artwork of one unknown game is deleted from its review', async () => {
  const { user, api } = await openAttention({ arrange: strayPictures })
  const gone = vi.spyOn(api, 'deleteArtwork')
  await user.click(button('Review', line('sf2')))
  await user.click(button('Delete', await screen.findByRole('dialog')))
  const dialog = await screen.findByRole('dialog', { name: 'Delete 1 file without a game?' })
  await waitFor(() => expect(button('Delete', dialog)).toBeEnabled())
  await user.click(button('Delete', dialog))
  expect(gone).toHaveBeenCalledWith([2003])
  await waitFor(() => expect(names()).not.toContain('sf2'))
})

test('the app answers what it can tell by itself, and Undo takes it back', async () => {
  const { user } = await openAttention({
    arrange: (world) => {
      strayPictures(world)
      world.certain = new Set([2003])
    },
  })
  expect(screen.getByText('The app can answer 1 question for you')).toBeVisible()
  await user.click(button('Answer 1'))
  await waitFor(() => expect(screen.queryByText('sf2')).toBeNull())
  expect(screen.queryByText(/The app can answer/)).toBeNull()
  await user.click(button('Undo last action'))
  expect(await screen.findByText('The app can answer 1 question for you')).toBeVisible()
})

test('the heading sorts, and Shift ticks everything between two lines', async () => {
  const { user } = await openAttention({ arrange: covers })
  await user.type(screen.getByRole('searchbox'), 'Cover')
  await user.click(screen.getByRole('button', { name: 'Name' }))
  expect(names().slice(0, 3)).toEqual(['Cover 0', 'Cover 1', 'Cover 2'])
  await user.click(tick('Cover 2'))
  await user.keyboard('{Shift>}')
  await user.click(tick('Cover 6'))
  await user.keyboard('{/Shift}')
  expect(within(bulk()).getByText('5 selected')).toBeVisible()
  await user.click(screen.getByRole('button', { name: 'Name' }))
  expect(names()[0]).toBe('Cover 37')
  expect(screen.getByRole('columnheader', { name: 'Name' })).toHaveAttribute(
    'aria-sort',
    'descending',
  )
})

test('an answer never touches a ticked line that a filter hides', async () => {
  const { user, api } = await openAttention({ arrange: covers })
  const answer = vi.spyOn(api, 'answerQuestions')
  await user.type(screen.getByRole('searchbox'), 'Cover')
  await user.click(everything())
  await user.type(screen.getByRole('searchbox'), ' 12')
  await user.click(button('Keep mine · 1'))
  expect(answer).toHaveBeenCalledWith([1012], 'reject', undefined)
})

test('of thousands of missing files only those in view are drawn', async () => {
  await openAttention({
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
  expect(total()).toBe(3002)
  expect(lines().length).toBeLessThan(100)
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
