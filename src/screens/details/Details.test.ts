import { cleanup, screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import { app } from '../../lib/app.svelte'
import { openApp } from '../../open-app'

type Options = Parameters<typeof openApp>[0]
type User = Awaited<ReturnType<typeof openApp>>['user']

const ALPINE = 21
const panel = () => screen.getByRole('complementary', { name: 'Game details' })
const button = (name: string | RegExp, inside = document.body) =>
  within(inside).getByRole('button', { name })
const row = (title: string) => screen.getByRole('row', { name: new RegExp(`^${title},`) })
const focusedRow = () =>
  screen.getAllByRole('row').find((row) => row.getAttribute('aria-current') === 'true')
const field = (label: string) => screen.getByLabelText<HTMLInputElement>(label)

/** Chooses a game in the list and waits for its details. */
async function openGame(title: string, options?: Options) {
  const opened = await openApp(options)
  await opened.user.click(await screen.findByRole('row', { name: new RegExp(`^${title},`) }))
  await within(panel()).findByRole('heading', { name: title })
  return opened
}
async function edit(title: string, options?: Options) {
  const opened = await openGame(title, options)
  await opened.user.click(button('Edit details', panel()))
  return opened
}
async function enter(user: User, label: string, value: string) {
  await user.clear(field(label))
  if (value) await user.type(field(label), value)
}

test('the panel shows a game with its status, tags and details', async () => {
  await openGame('Blue Meridian')
  expect(panel()).toHaveTextContent('PlayStation · USA · 382 MB')
  expect(within(panel()).getByText('Disc missing')).toBeVisible()
  expect(button('Remove Must play', panel())).toBeVisible()
  expect(within(panel()).getByText('Northstar Studio')).toBeVisible()
  // The source named no publisher.
  expect(within(panel()).getAllByText('4 / 5')[0]).toBeVisible()
  expect(within(panel()).getByText('Missing')).toBeVisible()
})

test('files are listed with names, paths, sizes and checks', async () => {
  const { user } = await openGame('Blue Meridian')
  await user.click(within(panel()).getByText('ROM files · 1 of 2 discs'))
  expect(within(panel()).getByText('Blue Meridian (USA) (Disc 1).chd')).toBeVisible()
  expect(within(panel()).getByText('games/psx/Blue Meridian (USA) (Disc 1).chd')).toBeVisible()
  expect(within(panel()).getByText(/^Checked 29 Dec/)).toBeVisible()
  expect(within(panel()).getByText('Not checked yet')).toBeVisible()
})

test('inspector shortcuts focus the section and open files without changing the game', async () => {
  const { user } = await openGame('Blue Meridian')
  await user.click(button('Files', panel()))
  const roms = button(/^ROM files/, panel())
  await waitFor(() => expect(roms).toHaveFocus())
  expect(roms).toHaveAttribute('aria-expanded', 'true')
  await user.click(button('Media', panel()))
  expect(document.activeElement).toContainElement(button('Manage', panel()))
  await user.click(button('Metadata', panel()))
  expect(document.activeElement).toHaveTextContent('Northstar Studio')
  expect(focusedRow()).toBe(row('Blue Meridian'))
})

test('a needed system file leads to its place', async () => {
  const { user } = await openGame('Blue Meridian')
  await user.click(within(panel()).getByText('Related system files'))
  await user.click(button(/^scph5502\.bin/, panel()))
  expect(app.place).toMatchObject({ name: 'system-files' })
})

test('an unknown field of a source is shown with the name of its source', async () => {
  const { user } = await openGame('Alpine Run')
  await user.click(within(panel()).getByText('More details'))
  expect(within(panel()).getByText('sourcenote')).toBeVisible()
  expect(within(panel()).getByText('From the attic box')).toBeVisible()
  // The source's name heads its details, apart from the names under the covers.
  expect(within(panel()).getByText('OLD CARD · ES-DE', { selector: '.source' })).toBeVisible()
})

test('a detail from a scraper’s cache says which site gave it and when', async () => {
  await openGame('Alpine Run')
  expect(within(panel()).getByText('From screenscraper, 15 Jan 2026')).toBeVisible()
})

test('a detail that a database filled in says which database, once', async () => {
  const { user } = await openGame('Blue Meridian', { arrange: (_, api) => void api.fillDetails() })
  const publisher = within(panel()).getByText('Invented House').closest('dd')!
  expect(publisher).toHaveTextContent('From libretro-database')
  expect(within(panel()).getAllByText('5 / 5')[0]).toBeVisible()
  await user.click(within(panel()).getByRole('button', { name: 'More details' }))
  const series = within(panel()).getByText('Invented Saga').closest('dl')!
  expect(series.previousElementSibling).toHaveTextContent(/^From libretro-database$/)
  const named = within(panel()).getAllByText(/libretro-database/)
  expect(named).toHaveLength(2)
})

test('each detail says where its value came from, also one that was accepted', async () => {
  await openGame('Alpine Run', {
    arrange: (world, api) => {
      world.wrongYears = 42
      const game = world.game(ALPINE)
      world.games = world.games.map((other) =>
        other === game ? { ...game, edits: { ...game.edits, players: '1-3' } } : other,
      )
      void api.findBetterDetails().then(() =>
        api.answerQuestions(
          world.questions.map(({ id }) => id),
          'accept',
        ),
      )
    },
  })
  const origin = (name: string) =>
    within(panel()).getByText(name, { selector: 'dt' }).closest('div')!
  await waitFor(() =>
    expect(origin('Released')).toHaveTextContent('From MAME arcade list, accepted by you'),
  )
  expect(origin('Players')).toHaveTextContent('Edited by you')
  expect(origin('Developer')).toHaveTextContent('From OLD CARD · ES-DE')
})

test('a file-derived title is a hint until it is typed, never an automatic edit', async () => {
  const { user } = await edit('Alpine Run', {
    arrange: (_, api) => {
      const read = api.gameDetails
      api.gameDetails = async (id) => {
        const game = await read(id)
        return { ...game, fields: game.fields.filter(({ field }) => field !== 'title') }
      }
    },
  })
  expect(field('Title')).toHaveAttribute('placeholder', 'Alpine Run')
  expect(field('Title')).toHaveValue('')
  await user.click(button('Cancel'))
  expect(screen.queryByRole('dialog')).toBeNull()
})

test('a new title is saved and the file keeps its name', async () => {
  const { user, api, world } = await edit('Alpine Run')
  const { files } = await api.gameDetails(ALPINE)
  expect(files[0]!.name).toBe('Alpine Run (Japan).sfc')
  expect(screen.getByText(/The file name stays Alpine Run \(Japan\)\.sfc\./)).toBeVisible()
  await enter(user, 'Title', 'Summit Run')
  await user.click(button('Save changes'))
  await within(panel()).findByRole('heading', { name: 'Summit Run' })
  expect(screen.queryByRole('dialog')).toBeNull()
  expect((await api.gameDetails(ALPINE)).files).toEqual(files)
  expect(world.game(ALPINE).original.title).toBe('Alpine Run')
  expect(button('Edited by you', panel())).toBeVisible()
})

test('the version stands beside the region and can be edited', async () => {
  const { user } = await edit('Blue Meridian')
  await user.click(screen.getByText('More fields'))
  await enter(user, 'Version', 'Rev 1')
  await user.click(button('Save changes'))
  await waitFor(() => expect(panel()).toHaveTextContent('PlayStation · USA · Rev 1 · 382 MB'))
  expect(row('Blue Meridian')).toHaveAccessibleName(/^Blue Meridian, Rev 1, PlayStation,/)
})

test('closing the dialog returns to the same row and the same button', async () => {
  const { user } = await edit('Copper Ridge')
  await user.keyboard('{Escape}')
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(focusedRow()).toBe(row('Copper Ridge'))
  expect(button('Edit details', panel())).toHaveFocus()
})

test('closing the details of the wide grid returns to the same row', async () => {
  const { user } = await openGame('Copper Ridge')
  await user.click(button('Wide grid'))
  await user.click(button(/^Cover.*Copper Ridge/))
  const details = await screen.findByRole('dialog', { name: 'Game details' })
  await within(details).findByRole('heading', { name: 'Copper Ridge' })
  await user.click(button('Edit details', details))
  await user.keyboard('{Escape}')
  // Only the inner dialog closes.
  expect(screen.getByRole('dialog', { name: 'Game details' })).toBeVisible()
  await user.keyboard('{Escape}')
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(focusedRow()).toBe(row('Copper Ridge'))
  expect(row('Copper Ridge')).toContainElement(document.activeElement as HTMLElement)
})

test('a renamed game stays open when it moves in the list', async () => {
  const { user } = await edit('Action Squad')
  await enter(user, 'Title', 'Zebra Squad')
  await user.click(button('Save changes'))
  await within(panel()).findByRole('heading', { name: 'Zebra Squad' })
  await waitFor(() =>
    expect(screen.queryByRole('row', { name: /^Action Squad,/ })).not.toBeInTheDocument(),
  )
  expect(within(panel()).getByRole('heading', { name: 'Zebra Squad' })).toBeVisible()
})

test.each(['Cancel', 'Close', '{Escape}'])(
  'leaving with %s asks before a draft is lost',
  async (way) => {
    const { user, world } = await edit('Alpine Run')
    const leave = () => (way === '{Escape}' ? user.keyboard(way) : user.click(button(way)))
    await enter(user, 'Genre', 'Snow')
    await leave()
    await user.click(button('Keep editing', screen.getByRole('dialog', { name: /^Discard/ })))
    expect(field('Genre')).toHaveValue('Snow')
    await leave()
    await user.click(button('Discard'))
    expect(screen.queryByRole('dialog')).toBeNull()
    expect(world.game(ALPINE).edits).toEqual({})
  },
)

/** Edits a game and gives what the window asks before it closes. */
async function editAndClose() {
  let mayClose: Parameters<Api['onClose']>[0] = () => true
  const opened = await edit('Alpine Run', {
    arrange: (_, api) => {
      api.onClose = async (guard) => {
        mayClose = guard
        return () => {}
      }
    },
  })
  return { ...opened, close: () => mayClose() }
}

test('closing the window with a draft asks first', async () => {
  const { user, close } = await editAndClose()
  expect(await close()).toBe(true)
  await enter(user, 'Genre', 'Snow')
  const first = close()
  await user.click(await screen.findByRole('button', { name: 'Keep editing' }))
  expect(await first).toBe(false)
  expect(field('Genre')).toHaveValue('Snow')
  const second = close()
  await user.click(await screen.findByRole('button', { name: 'Discard and close' }))
  expect(await second).toBe(true)
})

test('closing the window asks about a draft whose drive went offline', async () => {
  const { user, world, close } = await editAndClose()
  await enter(user, 'Genre', 'Snow')
  const place = { name: 'Retro Vault', path: '/Volumes/Archive/Retro Vault', volume: 'Archive' }
  world.emit('vault', { state: 'drive_offline', ...place })
  await screen.findByText('Drive offline')
  const closing = close()
  expect(await screen.findByRole('dialog')).toHaveTextContent('Alpine Run')
  await user.click(button('Keep editing'))
  expect(await closing).toBe(false)
})

test('each field shows the value of the source and goes back to it', async () => {
  const { user, world } = await openGame('Alpine Run', {
    arrange: (world) => {
      world.game(ALPINE).edits = { genre: 'Snow', developer: 'Someone' }
    },
  })
  await user.click(button('Edited by you', panel()))
  expect(field('Genre')).toHaveAccessibleDescription('Original: Sports · OLD CARD · ES-DE')
  await user.click(button('Use original for genre'))
  expect(field('Genre')).toHaveValue('Sports')
  expect(field('Genre')).toHaveFocus()
  await user.click(button('Save changes'))
  await waitFor(() => expect(world.game(ALPINE).edits).toEqual({ developer: 'Someone' }))
})

test('all fields go back to the source at once', async () => {
  const { user, world } = await openGame('Alpine Run', {
    arrange: (world) => {
      world.game(ALPINE).edits = { genre: 'Snow', publisher: null }
    },
  })
  await user.click(button('Edited by you', panel()))
  await user.click(button('Use original values'))
  await user.click(button('Save changes'))
  await waitFor(() => expect(world.game(ALPINE).edits).toEqual({}))
})

test('an emptied field is cleared and keeps its original', async () => {
  const { user, world } = await edit('Alpine Run')
  await enter(user, 'Genre', '')
  expect(field('Genre')).toHaveAccessibleDescription('Cleared. Original: Sports · OLD CARD · ES-DE')
  await user.click(button('Save changes'))
  expect(await within(panel()).findByText('Cleared')).toBeVisible()
  expect(world.game(ALPINE).edits).toEqual({ genre: null })
  expect(world.game(ALPINE).original.genre).toBe('Sports')
})

test.each([
  ['Title', '', 'Enter a title'],
  ['Released', '199', 'Enter a year such as 1998, or a date such as 1998-10-03'],
  ['Released', '1998-02-31', 'Enter a year such as 1998, or a date such as 1998-10-03'],
  ['Players', 'two', 'Enter a number such as 1, or a range such as 1-4'],
])('%s refuses "%s" and says what fits', async (label, value, reason) => {
  const { user, world } = await edit('Alpine Run')
  await enter(user, label, value)
  await user.click(button('Save changes'))
  expect(field(label)).toHaveAccessibleDescription(reason)
  await waitFor(() => expect(field(label)).toHaveFocus())
  expect(world.game(ALPINE).edits).toEqual({})
})

test('a draft stays when saving fails', async () => {
  const { user } = await edit('Alpine Run', {
    arrange: (_, api) =>
      Object.assign(api, {
        saveDetails: () => Promise.reject({ kind: 'io', message: 'The drive is full' }),
      }),
  })
  await enter(user, 'Genre', 'Snow')
  await user.click(button('Save changes'))
  expect(await screen.findByRole('alert')).toHaveTextContent('Your changes are not saved')
  expect(field('Genre')).toHaveValue('Snow')
})

test('a draft stays when the library changes meanwhile', async () => {
  const { user, api } = await edit('Alpine Run')
  await enter(user, 'Genre', 'Snow')
  await api.setFavorite([ALPINE], true)
  await within(panel()).findByRole('button', { name: 'Remove from favourites' })
  expect(field('Genre')).toHaveValue('Snow')
})

test('only selecting a different game returns the inspector to its heading', async () => {
  const { user, api } = await openGame('Alpine Run')
  panel().scrollTop = 180
  await api.setFavorite([ALPINE], true)
  await within(panel()).findByRole('button', { name: 'Remove from favourites' })
  expect(panel().scrollTop).toBe(180)

  await user.click(row('Blue Meridian'))
  await within(panel()).findByRole('heading', { name: 'Blue Meridian' })
  expect(panel().scrollTop).toBe(0)
})

test('favourite and tags change in the panel', async () => {
  const { user, world } = await openGame('Blue Meridian')
  await user.click(button('Remove from favourites', panel()))
  await within(panel()).findByRole('button', { name: 'Add to favourites' })
  await user.click(button('Remove Must play', panel()))
  await waitFor(() => expect(world.game(2).tags).toEqual(['Starter']))
  expect(world.game(2).favorite).toBe(false)
  await user.click(button('Add tag', panel()))
  expect(await screen.findByRole('dialog')).toHaveTextContent('Blue Meridian')
})

test('More shows the file in its folder', async () => {
  const showFile = vi.fn(async () => {})
  const { user } = await openGame('Alpine Run', {
    arrange: (_, api) => Object.assign(api, { showFile }),
  })
  await user.click(button('More for Alpine Run', panel()))
  await user.click(button(/^Show in folder/))
  expect(showFile).toHaveBeenCalledWith(ALPINE * 10 + 9)
})

test('one action stands beside a missing file', async () => {
  const { user } = await openGame('Blue Meridian')
  await user.click(button('Locate disc 2', panel()))
  expect(screen.getByRole('dialog')).toHaveTextContent('Blue Meridian (USA) (Disc 2).chd')
})

test.each([
  ['changed', 'Compare versions'],
  ['unknown', 'Review match'],
] as const)('a game with status %s leads to its question with %s', async (status, action) => {
  const { user } = await openGame('Alpine Run', {
    arrange: (world) => {
      world.game(ALPINE).status = status
    },
  })
  await user.click(button(action, panel()))
  expect(app.place).toMatchObject({ name: 'attention', item: expect.any(String) })
})

test('Export game starts an export of this game', async () => {
  const { user } = await openGame('Alpine Run')
  await user.click(button('Export game', panel()))
  expect(app.place).toMatchObject({ name: 'export', games: [ALPINE] })
})

test('without a game database the details say where the name comes from', async () => {
  const { user } = await openGame('Alpine Run')
  await user.click(button(/^ROM files/, panel()))
  expect(within(panel()).getByText('No game database installed')).toBeVisible()
  expect(panel()).not.toHaveTextContent('Known good copy')
})

test('a recognised game names the list, and only a verified one is a known good copy', async () => {
  const known = async (title: string) => {
    const { user } = await openGame(title, { arrange: (world) => (world.gameDatabase = true) })
    await user.click(button(/^ROM files/, panel()))
    const shown = panel().textContent
    cleanup()
    return shown
  }
  const good = await known('Alpine Run')
  expect(good).toContain('Known good copy')
  expect(good).toContain('No-Intro · Super Nintendo · 2026-12-01')
  const serial = await known('Arc Drift')
  expect(serial).toContain('Recognised by its serial number')
  expect(serial).not.toContain('Known good copy')
  expect(await known('Crystal Wing')).toContain('Recognised by its content')
})

test('an arcade game known by its name only says what differs and never that it is verified', async () => {
  const { user } = await openGame('Alpine Run', {
    arrange: (world) => {
      world.gameDatabase = true
      world.game(ALPINE).arcadeSet = 'name'
    },
  })
  expect(within(panel()).getByText('Known by name')).toBeVisible()
  expect(within(panel()).queryByText('Verified')).toBeNull()
  await user.click(button(/^ROM files/, panel()))
  expect(within(panel()).getByText('Known by its file name only')).toBeVisible()
  expect(panel()).toHaveTextContent('2 files missing: one.bin and two.bin')
  expect(panel()).toHaveTextContent('1 file with other content: sound.bin')
  expect(panel()).toHaveTextContent('Other files belong to its parent set, orbitk.zip')
  expect(panel()).not.toHaveTextContent('Known good copy')
  expect(within(panel()).queryByText('Verified')).toBeNull()
})

test('a title that the list has otherwise is shown and can be taken over', async () => {
  const { user, world } = await openGame('Alpine Race', {
    arrange: (world) => {
      world.gameDatabase = true
      world.game(ALPINE).edits = { title: 'Alpine Race' }
    },
  })
  await user.click(button(/^ROM files/, panel()))
  expect(within(panel()).getByText('Title in the list: Alpine Run')).toBeVisible()
  await user.click(button('Use this title', panel()))
  expect(await within(panel()).findByRole('heading', { name: 'Alpine Run' })).toBeVisible()
  expect(world.game(ALPINE).edits).toEqual({ title: 'Alpine Run' })
  expect(panel()).not.toHaveTextContent('in the list')
})

test('a draft survives a drive that drops out for a moment', async () => {
  const { user, world } = await edit('Alpine Run')
  await enter(user, 'Title', 'Alpine Run Deluxe')
  const opened = world.vault
  const place = { name: 'Retro Vault', path: '/Volumes/Archive/Retro Vault', volume: 'Archive' }
  world.emit('vault', { state: 'drive_offline', ...place })
  expect(await screen.findByText('Drive offline')).toBeVisible()
  world.emit('vault', opened)
  expect(await screen.findByLabelText('Title')).toHaveValue('Alpine Run Deluxe')
  await user.click(button('Cancel'))
  await user.click(button('Discard'))
  expect(screen.queryByRole('dialog')).toBeNull()
  await user.click(button('Edit details', panel()))
  expect(field('Title')).toHaveValue('Alpine Run')
})

test('the system of one game is changed from its own menu and taken back', async () => {
  const { user, world } = await openGame('Alpine Run')
  const system = () => world.games.find((game) => game.original.title === 'Alpine Run')!.system
  const before = system()
  await user.click(button('More for Alpine Run', panel()))
  await user.click(screen.getByRole('button', { name: /^Change system/ }))
  await screen.findByRole('option', { name: 'Dreamcast' })
  await user.selectOptions(screen.getByLabelText('New system'), 'Dreamcast')
  await user.click(button('Change system'))
  await waitFor(() => expect(system()).toBe('dreamcast'))
  await user.click(await screen.findByRole('button', { name: 'Undo' }))
  await waitFor(() => expect(system()).toBe(before))
})

test('one game is removed from its own menu, and other ticks stay', async () => {
  const { user, world } = await openGame('Alpine Run')
  await user.click(screen.getByLabelText('Select Afterglow'))
  await user.click(button('More for Alpine Run', panel()))
  await user.click(screen.getByRole('button', { name: /^Remove from vault/ }))
  const dialog = await screen.findByRole('dialog', { name: 'Remove 1 game?' })
  await within(dialog).findByText('Files to the bin')
  await user.click(within(dialog).getByRole('button', { name: 'Remove from vault' }))
  await waitFor(() =>
    expect(world.games.some((game) => game.original.title === 'Alpine Run')).toBe(false),
  )
  expect(await screen.findByText('1 selected')).toBeVisible()
  await waitFor(() => expect(screen.queryByLabelText('Select Alpine Run')).toBeNull())
  expect(screen.queryByRole('alert')).toBeNull()
})
