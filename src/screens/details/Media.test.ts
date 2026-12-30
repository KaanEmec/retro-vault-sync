import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import type { World } from '../../lib/mock'
import type { MediaType } from '../../lib/types'
import { openApp } from '../../open-app'
import GameDetails from './GameDetails.svelte'

const ALPINE = 21
const panel = () => screen.getByRole('complementary', { name: 'Game details' })
const button = (name: string | RegExp, inside = document.body) =>
  within(inside).getByRole('button', { name })
const dialog = () => screen.getByRole('dialog')

const has =
  (...media: MediaType[]) =>
  (world: World) => {
    world.game(ALPINE).media = media
  }
async function openGame(arrange: (world: World, api: Api) => void) {
  const opened = await openApp({ arrange })
  await opened.user.click(await screen.findByRole('row', { name: /^Alpine Run,/ }))
  await within(panel()).findByRole('heading', { name: 'Alpine Run' })
  const covers = async () =>
    (await opened.api.gameDetails(ALPINE)).media.filter((file) => file.kind === 'cover')
  return { ...opened, covers }
}

test('a game without a cover still shows its video, screenshot and manual', async () => {
  const { user } = await openGame(has('screenshot', 'video', 'manual'))
  expect(within(panel()).getByText('Cover missing')).toBeVisible()
  await user.click(button('Preview screenshot', panel()))
  expect(button('Open screenshot', panel())).toBeVisible()
  await user.click(button('Preview video', panel()))
  expect(button('Play video', panel())).toBeVisible()
  await user.click(button('Preview manual', panel()))
  expect(button('Open manual', panel())).toBeVisible()
})

test('the arrows step through all kinds and around', async () => {
  const { user } = await openGame(has('cover'))
  await user.click(button('Previous media', panel()))
  expect(within(panel()).getByText('Manual missing')).toBeVisible()
  await user.click(button('Next media', panel()))
  expect(button('Open cover', panel())).toBeVisible()
})

test('the screenshot becomes the cover and both pictures stay', async () => {
  const { user, covers } = await openGame(has('cover', 'screenshot'))
  const before = (await covers())[0]!
  await user.click(button('Manage', panel()))
  await user.click(button(/^Use screenshot as cover/))
  await waitFor(async () => expect(await covers()).toHaveLength(2))
  const [old, chosen] = await covers()
  expect(old).toEqual({ ...before, main: false })
  expect(chosen).toMatchObject({ main: true, fileId: ALPINE * 10 + 2 })
  await waitFor(() =>
    expect(screen.queryByRole('button', { name: /^Use screenshot as cover/ })).toBeNull(),
  )
})

test('another cover is chosen as the main one', async () => {
  const { user, covers, api } = await openGame(has('cover', 'screenshot'))
  await api.setMainMedia(ALPINE * 10 + 2, 'cover')
  await within(panel()).findByRole('button', { name: 'Preview cover · 2' })
  await user.click(button('Manage', panel()))
  const [first, second] = within(dialog()).getAllByRole('button', { name: /^Alpine Run/ })
  expect(second).toHaveAttribute('aria-pressed', 'true')
  await user.click(first!)
  await waitFor(() => expect(first).toHaveAttribute('aria-pressed', 'true'))
  expect(first).toHaveFocus()
  expect((await covers()).map((file) => file.main)).toEqual([true, false])
})

test('an added file joins the others of its kind', async () => {
  const { user, covers } = await openGame((world) => {
    has('cover')(world)
    world.picks = ['/Pictures/alpine-poster.png']
  })
  await user.click(button('Manage', panel()))
  await user.click(button(/^Add a file/))
  expect(await screen.findByText('Added to the vault')).toBeVisible()
  expect(within(dialog()).getByText('alpine-poster.png')).toBeVisible()
  expect((await covers()).map((file) => file.main)).toEqual([true, false])
})

test('a kind the game lacks gets its first file from the placeholder', async () => {
  const { user, covers } = await openGame((world) => {
    has('video')(world)
    world.picks = ['/Pictures/alpine-poster.png']
  })
  await user.click(button('Add file', panel()))
  await user.click(button(/^Add a file/))
  await waitFor(async () => expect((await covers())[0]).toMatchObject({ main: true }))
})

test('a text file named .png is refused with a reason and another try', async () => {
  const reason = 'notes.png is a text file and not a picture'
  const addMedia = vi.fn(() => Promise.reject({ kind: 'refused', message: reason }))
  const { user, covers } = await openGame((world, api) => {
    has('cover')(world)
    world.picks = ['/Pictures/notes.png', null]
    Object.assign(api, { addMedia })
  })
  await user.click(button('Manage', panel()))
  await user.click(button(/^Add a file/))
  const alert = await screen.findByRole('alert')
  expect(alert).toHaveTextContent('This file can’t be used')
  expect(alert).toHaveTextContent(reason)
  expect(await covers()).toHaveLength(1)
  // Closing the choice of files changes nothing.
  await user.click(button('Choose another file'))
  expect(addMedia).toHaveBeenCalledOnce()
})

test('the full view steps through the original pictures', async () => {
  const { user } = await openGame(has('cover', 'screenshot', 'video'))
  await user.click(button('Open cover', panel()))
  expect(dialog()).toHaveAccessibleName('Cover · Alpine Run')
  expect(within(dialog()).getByText('1 of 2')).toBeVisible()
  await user.keyboard('{ArrowRight}')
  expect(dialog()).toHaveAccessibleName('Screenshot · Alpine Run')
  await user.click(button('Use as cover'))
  await waitFor(() => expect(button('Previous picture')).toHaveFocus())
  expect(screen.queryByRole('button', { name: 'Use as cover' })).toBeNull()
  await user.keyboard('{Escape}')
  expect(screen.queryByRole('dialog')).toBeNull()
})

test('a picture that cannot be drawn says so', async () => {
  await openGame(has('cover'))
  await fireEvent.error(button('Open cover', panel()).querySelector('img')!)
  expect(within(panel()).getByText('Cover can’t be shown')).toBeVisible()
})

const video = () => document.querySelector('video')

test('a video waits for Play and shows how long it is', async () => {
  const { user } = await openGame(has('cover', 'video'))
  await user.click(button('Preview video', panel()))
  expect(video()).not.toBeVisible()
  expect(video()).toHaveAttribute('preload', 'metadata')
  expect(video()).not.toHaveAttribute('autoplay')
  Object.defineProperty(video(), 'duration', { value: 72 })
  await fireEvent.loadedMetadata(video()!)
  expect(within(panel()).getByText(/^1:12 · /)).toBeVisible()
  await user.click(button('Play video', panel()))
  expect(video()).toHaveAttribute('autoplay')
  // Another kind stops it.
  await user.click(button('Preview cover', panel()))
  expect(video()).toBeNull()
})

test('a video that cannot play here opens in the own player', async () => {
  const openFile = vi.fn(async () => {})
  const { user } = await openGame((world, api) => {
    has('video')(world)
    Object.assign(api, { openFile })
  })
  await user.click(button('Preview video', panel()))
  await user.click(button('Play video', panel()))
  await fireEvent.error(document.querySelector('video')!)
  const failed = screen.getByText('This video can’t be played here').parentElement!
  await user.click(button('Open in your player', failed))
  expect(openFile).toHaveBeenCalledWith(ALPINE * 10 + 3)
})

test('a manual opens in the own reader', async () => {
  const openFile = vi.fn(async () => {})
  const { user } = await openGame((world, api) => {
    has('manual')(world)
    Object.assign(api, { openFile })
  })
  await user.click(button('Preview manual', panel()))
  await user.click(button('Open manual', panel()))
  expect(openFile).toHaveBeenCalledWith(ALPINE * 10 + 4)
})

test('the details open with the asked kind, also when the game lacks it', async () => {
  await openApp({ arrange: has('cover') })
  const { container } = render(GameDetails, { gameId: ALPINE, layout: 'dialog', media: 'video' })
  expect(await within(container).findByText('Video missing')).toBeVisible()
  expect(button('Add file', container)).toBeVisible()
})

test('the choice of a manual offers only what the vault takes', async () => {
  const pickFile = vi.fn(async () => null)
  const { user } = await openGame((world, api) => {
    has('manual')(world)
    Object.assign(api, { pickFile })
  })
  await user.click(button('Preview manual', panel()))
  await user.click(button('Manage', panel()))
  await user.click(button(/^Add a file|^Choose another file/))
  expect(pickFile).toHaveBeenCalledWith(expect.any(String), ['pdf', 'cbz'])
})
