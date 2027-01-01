import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import { shown } from '../../lib/mock/games'
import { openApp, railItem } from '../../open-app'

type Arrange = NonNullable<Parameters<typeof openApp>[0]>['arrange']

const ECHO_RUN = 3
const ION_RACER = 5
const NIGHT_FERRY = 7
const SOLAR_CREST = 8
const COPPER_RIDGE = 23
const MOON_GLIDER = 26

const button = (name: string | RegExp, inside: HTMLElement = document.body) =>
  within(inside).getByRole('button', { name })
const heading = (name: string | RegExp) => screen.findByRole('heading', { name })
const results = (games: number) => heading(`${games} game${games === 1 ? '' : 's'} looked up`)
const status = () => screen.getAllByRole('status').find((one) => one.classList.contains('sr-only'))!

/** Opens Find for games, as the bulk bar does, with the site and a game database ready. */
async function lookUp(games: number[], arrange?: Arrange) {
  const opened = await openApp({
    arrange: (world, api) => {
      world.thumbnailsAllowed = true
      world.gameDatabase = true
      arrange?.(world, api)
    },
  })
  app.go({ name: 'find', games, scope: 'ticked' })
  await heading('What should be looked up?')
  return opened
}

test('Game details looks up one game, asks once what is sent, and after Not now only Settings asks', async () => {
  const { user, world } = await openApp({ arrange: (world) => (world.gameDatabase = true) })
  await user.click(await screen.findByRole('row', { name: /^Alpine Run,/ }))
  const panel = screen.getByRole('complementary', { name: 'Game details' })
  await user.click(await within(panel).findByRole('button', { name: 'Find artwork and details' }))
  await heading('What should be looked up?')
  expect(screen.getByText('One game · from Game details')).toBeVisible()
  expect(screen.getByText(/Missing: title screen, logo, details/)).toBeVisible()
  expect(screen.getByText('Asks first')).toBeVisible()

  await user.click(button('Start looking up'))
  const dialog = screen.getByRole('dialog', { name: 'Allow libretro thumbnails?' })
  expect(dialog).toHaveTextContent('The name of each game')
  expect(dialog).toHaveTextContent('thumbnails.libretro.com/snes/Named_Boxarts/Alpine Run.png')
  expect(dialog).toHaveTextContent('Paths, folders, your user name')
  await user.click(button('Not now', dialog))
  expect(world.thumbnailsAllowed).toBe(false)
  // The databases still fill in, and the site is left out.
  await results(1)
  expect(world.lookup!.thumbnails).toBe(false)

  // Another game with empty details: the site isn't asked about again.
  app.go({ name: 'find', games: [ION_RACER], scope: 'one' })
  await heading('What should be looked up?')
  expect(screen.getByText('Not allowed')).toBeVisible()
  await user.click(button('Start looking up'))
  expect(screen.queryByRole('dialog')).toBeNull()
  await results(1)

  await user.click(button('Done'))
  await user.click(railItem('Settings'))
  await user.click(button('Online sources'))
  const part = await screen.findByRole('region', { name: 'libretro thumbnails' })
  expect(part).toHaveTextContent('Not allowed')
  // What is sent comes before the yes, and Not now leaves the answer as it was.
  await user.click(button('Allow libretro thumbnails'))
  const consent = screen.getByRole('dialog', { name: 'Allow libretro thumbnails?' })
  expect(consent).toHaveTextContent('The name of each game')
  expect(consent).toHaveTextContent('Never sent')
  expect(world.thumbnailsAllowed).toBe(false)
  await user.click(button('Not now', consent))
  expect(part).toHaveTextContent('Not allowed')
  await user.click(button('Allow libretro thumbnails'))
  await user.click(button('Allow', screen.getByRole('dialog')))
  await waitFor(() => expect(world.thumbnailsAllowed).toBe(true))
  await user.click(button('Stop allowing libretro thumbnails'))
  await waitFor(() => expect(world.thumbnailsAllowed).toBe(false))
})

test('the lookup shows how far it is, and Stop keeps the queue for Continue', async () => {
  const { user, world } = await lookUp([ECHO_RUN, ION_RACER, NIGHT_FERRY], (world) => {
    world.tick = 300
    world.recognising = true
  })
  await user.click(button('Start looking up'))
  await heading('Looking up 3 games')
  await waitFor(() => expect(screen.getAllByText('1 of 3 asked')).toHaveLength(2))
  expect(screen.getByText('33%')).toHaveAttribute('aria-live', 'polite')
  expect(screen.getByText('No site that the app asks now has a daily limit.')).toBeVisible()
  expect(screen.getByText('Your games are still being recognised')).toBeVisible()
  await user.click(button('Stop'))
  await heading('Lookup stopped')
  expect(screen.queryByText('Your games are still being recognised')).toBeNull()
  // A new one says that it takes the place of this one.
  app.go({ name: 'find', games: [ECHO_RUN], scope: 'one' })
  await heading('What should be looked up?')
  expect(screen.getByText('This replaces the unfinished lookup')).toBeVisible()
  app.go({ name: 'find' })
  await heading('Lookup stopped')
  const asked = world.lookup!.asked
  world.tick = 5
  await user.click(button('Continue'))
  await results(3)
  expect(world.lookup!.found.size).toBe(3)
  expect(asked).toBeLessThan(3)
})

test('a site that asks to wait shows until when, and the lookup goes on after it', async () => {
  const { user, world } = await lookUp([SOLAR_CREST], (world) => {
    world.siteWait = '2026-12-31T18:00:00Z'
  })
  await user.click(button('Start looking up'))
  await heading('Waiting for libretro thumbnails')
  expect(screen.getByText('libretro thumbnails asked to wait')).toBeVisible()
  expect(screen.getByText(/ask again at .*2026/)).toBeVisible()
  await user.click(button('Back to vault'))
  await user.click(await screen.findByRole('button', { name: 'Lookup waiting' }))
  world.siteWait = null
  await results(1)
})

test('a lookup that ran when the app closed continues where it stopped', async () => {
  const games = [ION_RACER, NIGHT_FERRY, SOLAR_CREST, COPPER_RIDGE, MOON_GLIDER]
  const { user, world } = await openApp({
    arrange: (world, api) => {
      world.thumbnailsAllowed = true
      void api.startLookup({ games, kinds: ['cover'], details: false, scope: 'ticked' })
      // Two games were asked when the app closed.
      world.lookup!.running = false
      world.lookup!.asked = 2
    },
  })
  await user.click(await screen.findByRole('button', { name: 'Lookup stopped' }))
  await heading('Stopped when the app closed')
  expect(screen.getByText('The app closed after 2 of 5 games.', { exact: false })).toBeVisible()
  await user.click(button('Continue'))
  await results(5)
  // Only the three that were left were asked.
  expect([...world.lookup!.found.keys()]).toEqual([SOLAR_CREST, COPPER_RIDGE, MOON_GLIDER])
})

test('results group the games, and a match by name waits for Same game or Not the same', async () => {
  const { user, world } = await lookUp([
    ECHO_RUN,
    SOLAR_CREST,
    COPPER_RIDGE,
    NIGHT_FERRY,
    MOON_GLIDER,
  ])
  await user.click(button('Start looking up'))
  await results(5)
  expect(button('Can’t tell 3')).toBeVisible()
  expect(screen.getByText('3 questions open')).toBeVisible()
  expect(screen.getByRole('heading', { name: 'Can’t tell · same full name · PlayStation · 1' }))
  expect(screen.getByRole('heading', { name: 'Nothing found · 1' }))

  // Found by checksum: the missing cover came in as the main one.
  await user.click(button(/^Solar Crest/))
  const found = screen.getByRole('region', { name: 'Solar Crest' })
  expect(found).toHaveTextContent('Same file')
  expect(found).toHaveTextContent('libretro thumbnails · Added as main')
  expect(world.game(SOLAR_CREST).added?.some((file) => file.kind === 'cover')).toBe(true)

  // Keys answer: 1 for Same game, the arrows for another game.
  await user.click(button(/^Echo Run/))
  const review = screen.getByRole('region', { name: 'Echo Run' })
  review.scrollTop = 120
  await user.keyboard('{ArrowDown}')
  expect(button(/^Copper Ridge/)).toHaveFocus()
  expect(review.scrollTop).toBe(0)
  await user.keyboard('{ArrowUp}')
  expect(button(/^Echo Run/)).toHaveFocus()
  expect(screen.getByRole('region', { name: 'Echo Run' })).toHaveTextContent('Waits in the cache')
  expect(world.game(ECHO_RUN).added ?? []).toEqual([])
  await user.keyboard('1')
  await waitFor(() => expect(status()).toHaveTextContent('Echo Run: Same game'))
  expect(screen.getByRole('region', { name: 'Echo Run' })).toHaveTextContent(
    'Its missing pictures came in.',
  )
  expect(world.game(ECHO_RUN).added!.map((file) => file.kind)).toEqual(['title_screen', 'logo'])

  await user.click(button(/^Copper Ridge/))
  await user.click(button('Not the same'))
  await waitFor(() => expect(status()).toHaveTextContent('Copper Ridge: Not the same'))
  expect(world.game(COPPER_RIDGE).added ?? []).toEqual([])
  expect(screen.getByText('1 question open')).toBeVisible()

  await user.keyboard('{ArrowDown}')
  expect(screen.getByRole('region', { name: 'Night Ferry' })).toHaveTextContent(
    'Only the title matches',
  )
  expect(status()).toHaveTextContent('Night Ferry: Can’t tell · only the title matches')
})

test('Accept all answers every match by name of a console at once', async () => {
  const BLUE_MERIDIAN = 2
  const { user, world } = await lookUp([ECHO_RUN, BLUE_MERIDIAN], (world) => {
    world.verdicts[BLUE_MERIDIAN] = 'same_name'
  })
  await user.click(button('Start looking up'))
  await results(2)
  await user.click(button('Accept all 2 on PlayStation'))
  await waitFor(() => expect(screen.getByText('All answered')).toBeVisible())
  expect(world.lookup!.found.get(ECHO_RUN)!.answer).toBe('yes')
})

test('an edited title changes only when the person takes the new one', async () => {
  const { user, world } = await lookUp([ION_RACER], (world) => {
    world.thumbnailsAllowed = false
    world.games = world.games.map((game) =>
      game.id === ION_RACER ? { ...game, edits: { title: 'Ion Racer DX' } } : game,
    )
  })
  await user.click(button('Start looking up'))
  await results(1)
  const title = screen.getByRole('group', { name: 'Title' })
  expect(button('Keep my edit', title)).toHaveAttribute('aria-pressed', 'true')
  expect(
    screen.getByText('Your own edit. It changes only if you choose the new one.'),
  ).toBeVisible()
  expect(shown(world.game(ION_RACER), 'title')).toBe('Ion Racer DX')
  // What was empty was filled in, and can be taken out again.
  expect(shown(world.game(ION_RACER), 'players')).toBe('1-2')

  await user.click(button('Take the new one', title))
  await waitFor(() => expect(shown(world.game(ION_RACER), 'title')).toBe('Ion Racer'))
  await user.click(button('Keep my edit', screen.getByRole('group', { name: 'Title' })))
  await waitFor(() => expect(shown(world.game(ION_RACER), 'title')).toBe('Ion Racer DX'))
  await user.click(button('Undo: Players'))
  await waitFor(() => expect(shown(world.game(ION_RACER), 'players')).toBeNull())
  expect(await screen.findByRole('button', { name: 'Fill in: Players' })).toBeVisible()
})

test('a detail that an import brought after the lookup is compared, not shown as empty', async () => {
  const { user, world } = await lookUp([ION_RACER])
  await user.click(button('Start looking up'))
  await results(1)
  world.lookup!.found.get(ION_RACER)!.fields.find((one) => one.field === 'players')!.mine = '1-4'
  await user.click(button('Undo: Players'))
  const players = await screen.findByRole('group', { name: 'Players' })
  expect(screen.getByRole('cell', { name: '1-4' })).toBeVisible()
  expect(button('Keep mine', players)).toHaveAttribute('aria-pressed', 'true')
  await user.click(button('Take the new one', players))
  await waitFor(() => expect(shown(world.game(ION_RACER), 'players')).toBe('1-2'))
})

test('a game known by its set name says so, not that its checksum is known', async () => {
  const { user } = await lookUp([ION_RACER, SOLAR_CREST], (world) => {
    world.verdicts[ION_RACER] = 'known'
  })
  await user.click(button('Start looking up'))
  await results(2)
  await user.click(button('Known 1'))
  const found = screen.getByRole('region', { name: 'Ion Racer' })
  expect(found).toHaveTextContent('Known to the game databases')
  expect(found).toHaveTextContent('not by its checksum')
  expect(within(found).getByRole('button', { name: 'Undo: Players' })).toBeVisible()
})

test('a different cover found by checksum comes beside the game’s own, which stays main', async () => {
  const { user, world } = await lookUp([ION_RACER])
  await user.click(button('Start looking up'))
  await results(1)
  const choice = screen.getByRole('group', { name: 'Cover · a different one' })
  expect(button('Add beside', choice)).toHaveAttribute('aria-pressed', 'true')
  expect(world.game(ION_RACER).main?.cover).toBeUndefined()
  await user.click(button('Use as main', choice))
  await waitFor(() => expect(world.game(ION_RACER).main?.cover).toBeGreaterThan(1e9))
  await user.click(
    button('Leave it', screen.getByRole('group', { name: 'Cover · a different one' })),
  )
  await waitFor(() =>
    expect(world.game(ION_RACER).added?.some((f) => f.kind === 'cover')).toBe(false),
  )
  expect(world.game(ION_RACER).main?.cover).toBeUndefined()
})

test('Undo this lookup takes out what it added', async () => {
  const { user, world } = await lookUp([SOLAR_CREST])
  await user.click(button('Start looking up'))
  await results(1)
  expect(world.game(SOLAR_CREST).added?.length).toBeGreaterThan(0)
  await user.click(button('Undo this lookup'))
  await waitFor(() => expect(status()).toHaveTextContent('Lookup undone'))
  expect(world.game(SOLAR_CREST).added ?? []).toEqual([])
  expect(screen.queryByRole('button', { name: 'Undo this lookup' })).toBeNull()
})

test('the filter for missing covers looks up exactly those games', async () => {
  const { user, world } = await openApp({ arrange: (world) => (world.thumbnailsAllowed = true) })
  await user.click(await screen.findByRole('button', { name: /^Filters/ }))
  await user.selectOptions(screen.getByLabelText('Media'), 'Missing cover')
  await user.click(await screen.findByRole('button', { name: /^Find cover online · \d+ games$/ }))
  await heading('What should be looked up?')
  expect(screen.getByText(/filter: missing cover/)).toBeVisible()
  expect(screen.getByRole('checkbox', { name: 'Cover' })).toBeChecked()
  expect(screen.getByRole('checkbox', { name: 'Screenshot' })).not.toBeChecked()
  await user.click(button('Start looking up'))
  await waitFor(() => expect(world.lookup!.request.kinds).toEqual(['cover']))
  const games = world.lookup!.request.games.map((id) => world.game(id))
  expect(games.every((game) => !game.media.includes('cover'))).toBe(true)
})

test('a blocked site leads to Online sources and back, with the ticks as they were', async () => {
  const { user, world } = await lookUp([SOLAR_CREST, ECHO_RUN], (world) => {
    world.thumbnailsAllowed = false
  })
  await user.click(await screen.findByRole('checkbox', { name: 'Logo' }))
  const ticks = () =>
    screen
      .getAllByRole('checkbox')
      .filter((one) => (one as HTMLInputElement).checked)
      .map((one) => one.getAttribute('aria-label') ?? one.closest('label')?.textContent?.trim())
  const before = ticks()
  await user.click(screen.getAllByRole('button', { name: 'Open Settings' })[0]!)
  await waitFor(() =>
    expect(screen.getByRole('heading', { name: 'Online sources', level: 3 })).toHaveFocus(),
  )
  await user.click(await screen.findByRole('button', { name: 'Allow libretro thumbnails' }))
  await user.click(button('Allow', screen.getByRole('dialog')))
  await waitFor(() => expect(world.thumbnailsAllowed).toBe(true))
  // The way back stays, also from another page.
  await user.click(button('Maintenance'))
  await user.click(button('Back to Find artwork'))
  await heading('What should be looked up?')
  await screen.findByText('Allowed')
  expect(ticks()).toEqual([...before, 'libretro thumbnails'])
})

test('details without a database lead to Game databases', async () => {
  const { user } = await lookUp([ION_RACER], (world) => (world.gameDatabase = false))
  await screen.findByText('Details need a game database')
  await user.click(button('Open Settings'))
  expect(await heading('Game databases')).toBeVisible()
  await user.click(button('Back to Find artwork'))
  await heading('What should be looked up?')
})
