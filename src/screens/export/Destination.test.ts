import { screen, waitFor, within } from '@testing-library/svelte'
import type { Api } from '../../lib/api'
import type { Destination, DestinationProblem, ExportTarget } from '../../lib/types'
import { chooseLibrary, openExport, startButton } from './open-export'

const next = () => screen.getByRole('button', { name: 'Review export' })
const format = () => screen.getByLabelText<HTMLSelectElement>('Format')
const row = (name: RegExp) => screen.getByRole('button', { name })

/** Changes what the engine sees at every place. */
function see(api: Api, seen: Partial<Destination>) {
  const inspect = api.inspectDestination
  api.inspectDestination = async (path) => ({ ...(await inspect(path)), ...seen })
}
const onion: ExportTarget = {
  id: 'onion',
  name: 'Onion',
  product: 'onion',
  productName: 'Onion',
  runsOn: ['card'],
  nameFromDatabase: false,
  tried: null,
}
function addOnion(api: Api) {
  const targets = api.exportTargets
  api.exportTargets = async () => [...(await targets()), onion]
}

test('every place shows its name, file system and free space', async () => {
  await openExport()
  expect(row(/RETRO/)).toHaveTextContent('SD card RETRO · exFAT 6.64 GB free')
  expect(row(/POCKET/)).toHaveTextContent('POCKET · FAT32 512 MB free')
  expect(row(/^Local folder/)).toBeVisible()
  expect(row(/^Network location/)).toBeVisible()
  expect(next()).toBeDisabled()
})

test('an offline share shows no free space and says how to connect it', async () => {
  const { user, api } = await openExport()
  expect(row(/Studio NAS/)).toHaveTextContent(/Offline$/)
  await user.click(row(/Studio NAS/))
  const notice = await screen.findByRole('status')
  expect(notice).toHaveTextContent('Location unavailable')
  expect(notice).toHaveTextContent('In Finder, choose Go and then Connect to Server.')
  expect(notice).toHaveTextContent('This app never asks for the password.')
  expect(screen.queryByLabelText(/password/i)).toBeNull()
  expect(next()).toBeDisabled()

  const back = { online: true, freeBytes: 1024 ** 3 }
  see(api, { ...back, problem: null })
  const drives = await api.drives()
  api.drives = async () => drives.map((drive) => ({ ...drive, ...back }))
  await user.click(screen.getByRole('button', { name: 'Retry' }))
  await waitFor(() => expect(row(/Studio NAS/)).toHaveTextContent('1 GB free'))
  expect(screen.queryByText('Location unavailable')).toBeNull()
})

test('a share that the folder dialog does not offer is explained', async () => {
  const { user } = await openExport({ arrange: (world) => (world.picks = [null]) })
  await user.click(row(/^Network location/))
  expect(await screen.findByRole('status')).toHaveTextContent('Is the share not in the list?')
})

test('recognised software is chosen with its evidence and can be corrected', async () => {
  const { user } = await openExport()
  await user.click(row(/RETRO/))
  await screen.findByText('ES-DE 3.4.0 detected on RETRO. You can change the format.')
  expect(screen.getByText('Found: ES-DE/gamelists, ROMs')).toBeVisible()
  expect(screen.getByLabelText('Target platform')).toHaveDisplayValue('Linux')
  expect(next()).toBeEnabled()
  await user.selectOptions(format(), 'MinUI')
  expect(screen.queryByLabelText('Target platform')).toBeNull()
  expect(next()).toBeEnabled()
})

test('a card with several launchers names the others beside the proposal', async () => {
  const { user } = await openExport({
    arrange: (world) => (world.picks = ['/Volumes/SHARED CARD']),
  })
  await user.click(row(/RETRO/))
  await screen.findByText(/^ES-DE 3\.4\.0 detected on RETRO/)
  expect(screen.queryByText(/^Also recognised here/)).toBeNull()
  await user.click(row(/^Local folder/))
  await screen.findByText('ES-DE 3.4.0 detected on SHARED CARD. You can change the format.')
  const others = 'Also recognised here: MinUI and RetroArch.'
  expect(screen.getByText(new RegExp(`^${others}`))).toBeVisible()
  await user.selectOptions(format(), 'MinUI')
  expect(next()).toBeEnabled()
})

test('an Onion card is recognised without a question', async () => {
  const evidence = ['.tmp_update/onionVersion']
  const { user } = await openExport({
    arrange: (_, api) => {
      addOnion(api)
      see(api, {
        detected: {
          targetId: 'onion',
          product: 'onion',
          name: 'Onion',
          version: '4.3.1',
          evidence,
          others: [],
        },
      })
    },
  })
  await user.click(row(/POCKET/))
  await waitFor(() => expect(format()).toHaveDisplayValue('Onion'))
  expect(next()).toBeEnabled()
  expect(screen.queryByText('This card is not set up yet')).toBeNull()
})

test('a version that the card does not tell is asked for', async () => {
  const versions = ['9', '10.0'].map((version) => ({
    ...onion,
    id: `recalbox-${version}`,
    name: `Recalbox ${version}`,
    product: 'recalbox',
    productName: 'Recalbox',
  }))
  const evidence = ['system/recalbox.conf']
  const { user } = await openExport({
    arrange: (_, api) => {
      const targets = api.exportTargets
      api.exportTargets = async () => [...(await targets()), ...versions]
      const open = { targetId: null, product: 'recalbox', name: 'Recalbox', version: null }
      see(api, { detected: { ...open, evidence, others: [] } })
    },
  })
  await user.click(row(/POCKET/))
  await screen.findByText('Recalbox detected on POCKET. Choose the version that will open it.')
  expect(format()).toHaveDisplayValue('Recalbox')
  expect(screen.getByLabelText('Version')).toHaveDisplayValue('Choose')
  expect(next()).toBeDisabled()
  await user.selectOptions(screen.getByLabelText('Version'), '9')
  await waitFor(() => expect(next()).toBeEnabled())
})

test('a card without files of its handheld gives the advice to start it there once', async () => {
  const { user } = await openExport({ arrange: (_, api) => addOnion(api) })
  await user.click(row(/POCKET/))
  await user.selectOptions(format(), 'Onion')
  expect(await screen.findByRole('status')).toHaveTextContent('Start the handheld once')
  expect(next()).toBeEnabled()
  await user.selectOptions(format(), 'ES-DE')
  expect(screen.queryByText('This card is not set up yet')).toBeNull()
})

test('an empty place asks for software and platform', async () => {
  const { user } = await openExport()
  await user.click(row(/^Local folder/))
  expect(await screen.findByText('/Games/Library', { selector: 'b' })).toBeVisible()
  expect(screen.getByText('Choose the software that will open this folder.')).toBeVisible()
  expect(format()).toHaveDisplayValue('Choose')
  await user.selectOptions(format(), 'ES-DE')
  expect(next()).toBeDisabled()
  await user.selectOptions(screen.getByLabelText('Target platform'), 'Android')
  expect(next()).toBeEnabled()
})

test('a target moves up when somebody has tried it', async () => {
  const groups = () =>
    [...format().querySelectorAll('optgroup')].map((group) => [
      group.label,
      ...[...group.querySelectorAll('option')].map((option) => option.label),
    ])
  const { user, api } = await openExport()
  expect(groups()).toEqual([
    [
      'Not tried on a real device yet',
      'ES-DE',
      'RetroArch',
      'MinUI',
      'Plain folders',
      'RetroFrame',
    ],
  ])
  const targets = await api.exportTargets()
  const tried = { version: '20260101', device: 'Test Handheld', date: '2026-12-01' }
  api.exportTargets = async () =>
    targets.map((target) => (target.id === 'minui' ? { ...target, tried } : target))
  await user.click(screen.getByRole('button', { name: 'Look again' }))
  await waitFor(() =>
    expect(groups()).toEqual([
      ['Tried on a real device', 'MinUI'],
      ['Not tried on a real device yet', 'ES-DE', 'RetroArch', 'Plain folders', 'RetroFrame'],
    ]),
  )
  await user.selectOptions(format(), 'MinUI')
  expect(screen.getByText('Tried with version 20260101 on Test Handheld')).toBeVisible()
})

test('someone who is not sure can choose by the name on the screen', async () => {
  const { user } = await openExport()
  await user.click(row(/POCKET/))
  await user.click(screen.getByRole('button', { name: 'I’m not sure' }))
  const dialog = within(screen.getByRole('dialog', { name: 'Which software is on the card?' }))
  expect(dialog.getByText('Still unsure?')).toBeVisible()
  await user.click(dialog.getByRole('button', { name: /MinUI/ }))
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(format()).toHaveDisplayValue('MinUI')
})

test.each<[DestinationProblem, string]>([
  ['read_only', 'This location is read-only'],
  ['in_vault', 'This folder overlaps your vault'],
  ['in_source', 'Games were imported from this folder'],
  ['ready_made', 'This is a ready-made pack'],
  ['unsupported', 'This library cannot be written yet'],
])('the problem %s is explained and stops the way on', async (problem, title) => {
  const { user } = await openExport({ arrange: (_, api) => see(api, { problem }) })
  await user.click(row(/RETRO/))
  expect(await screen.findByRole('status')).toHaveTextContent(title)
  expect(next()).toBeDisabled()
})

test('the same folder can take an ES-DE and a RetroArch library', async () => {
  const { user, api, world } = await openExport()
  const formats: string[] = []
  const start = api.startExport
  api.startExport = async (plan) => {
    const operation = await start(plan)
    formats.push(`${operation.productName} in ${world.reports[0]!.root}`)
    return operation
  }
  for (const product of ['ES-DE', 'RetroArch']) {
    // The missing BIOS and the conflict of ES-DE have their own tests.
    await chooseLibrary(user, product, product === 'ES-DE' ? 'Linux' : undefined)
    await user.click(screen.getByRole('button', { name: 'Leave games out' }))
    const conflict = screen.queryByLabelText(/Bitstream/)
    if (conflict) await user.selectOptions(conflict, 'Keep')
    await waitFor(() => expect(startButton()).toBeEnabled())
    await user.click(startButton())
    await waitFor(() => expect(world.lastOperation?.state).toBe('done'))
    await user.click(await screen.findByRole('button', { name: 'Done' }))
    await user.click(await screen.findByRole('button', { name: 'Export' }))
    await screen.findByRole('button', { name: /RETRO/ })
  }
  expect(formats).toEqual([
    'ES-DE on Linux in /Games/Library',
    'RetroArch on Linux in /Games/Library',
  ])
})

test('a card that is plugged in shows up by itself, and polling ends with the screen', async () => {
  vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
  try {
    const { user, world, api } = await openExport()
    const card = { ...world.drives[0]!, path: '/Volumes/NEW', name: 'NEW' }
    world.drives = [...world.drives, card]
    vi.advanceTimersByTime(3000)
    expect(await screen.findByRole('button', { name: /NEW/ })).toBeVisible()
    await user.click(screen.getByRole('button', { name: 'Back to vault' }))
    const drives = vi.spyOn(api, 'drives')
    vi.advanceTimersByTime(9000)
    expect(drives).not.toHaveBeenCalled()
  } finally {
    vi.useRealTimers()
  }
})

const folderRow = (part: string) =>
  screen.getByRole('button', { name: `Change the folder: ${part}` }).closest('li')!

test('a launcher with everything in one place asks for one folder only', async () => {
  const { user } = await openExport()
  await user.click(row(/POCKET/))
  await user.selectOptions(format(), 'MinUI')
  await waitFor(() => expect(next()).toBeEnabled())
  expect(screen.queryByText('Folders')).toBeNull()
  await user.selectOptions(format(), 'RetroArch')
  expect(await screen.findByText('Folders')).toBeVisible()
  expect(folderRow('Media')).toHaveTextContent('/Volumes/POCKET/thumbnails')
  expect(folderRow('Game lists')).toHaveTextContent('/Volumes/POCKET/playlists')
  expect(screen.queryByRole('button', { name: /Use the usual folder/ })).toBeNull()
})

test('media go to a folder of their own, which the review and the report name', async () => {
  const { user, api } = await openExport({
    arrange: (world) => (world.picks = ['/Volumes/POCKET/media', '/Volumes/POCKET/media']),
  })
  const planned = vi.spyOn(api, 'planExport')
  await user.click(row(/RETRO/))
  await screen.findByText('Folders')
  await user.click(screen.getByRole('button', { name: 'Change the folder: Media' }))
  await waitFor(() => expect(folderRow('Media')).toHaveTextContent('/Volumes/POCKET/media'))
  expect(folderRow('Media')).toHaveTextContent('512 MB free')
  expect(screen.getByText('Files outside the chosen folders stay untouched.')).toBeVisible()

  await user.click(screen.getByRole('button', { name: 'Use the usual folder: Media' }))
  await waitFor(() => expect(folderRow('Media')).toHaveTextContent('/RETRO/ES-DE/downloaded_media'))
  await user.click(screen.getByRole('button', { name: 'Change the folder: Media' }))
  await waitFor(() => expect(folderRow('Media')).toHaveTextContent('/Volumes/POCKET/media'))

  await user.click(next())
  const summary = await screen.findByRole('complementary')
  expect(planned.mock.lastCall![0].folders).toEqual({ pictures: '/Volumes/POCKET/media' })
  expect(screen.getByText(/Media → \/Volumes\/POCKET\/media/)).toBeVisible()
  expect(within(summary).getByLabelText(/Space.*: \/Volumes\/RETRO$/)).toBeVisible()
  expect(within(summary).getByLabelText(/Space.*: \/Volumes\/POCKET\/media$/)).toBeVisible()
})

test('a folder on a drive that is away stops the export before the review', async () => {
  const { user } = await openExport({
    arrange: (world) => (world.picks = ['/Volumes/Studio/Retro/lists']),
  })
  await user.click(row(/RETRO/))
  await screen.findByText('Folders')
  expect(next()).toBeEnabled()
  await user.click(screen.getByRole('button', { name: 'Change the folder: Game lists' }))
  expect(await screen.findByRole('status')).toHaveTextContent(
    'Location unavailable. Connect its drive, or choose a folder that exists.',
  )
  expect(next()).toBeDisabled()
})

test('a folder that nobody knows is asked for and stops nothing', async () => {
  const { user } = await openExport({
    arrange: (_, api) => {
      const folders = api.exportFolders
      api.exportFolders = async (...args) =>
        (await folders(...args)).map((one) => (one.part === 'lists' ? { ...one, path: null } : one))
    },
  })
  await user.click(row(/RETRO/))
  await screen.findByText('Folders')
  expect(folderRow('Game lists')).toHaveTextContent('The launcher keeps these in another folder.')
  expect(next()).toBeEnabled()
})

test('folders that are picked quickly are all kept, and the review waits for them', async () => {
  const { user, api } = await openExport({
    arrange: (world) => (world.picks = ['/Volumes/POCKET/media', '/Volumes/POCKET/lists']),
  })
  // The engine takes a while to look at a folder.
  const look = api.exportFolders
  const answers: (() => void)[] = []
  api.exportFolders = async (...args) => {
    if (args[2]) await new Promise<void>((done) => answers.push(done))
    return look(...args)
  }
  const planned = vi.spyOn(api, 'planExport')
  await user.click(row(/RETRO/))
  await screen.findByText('Folders')
  expect(next()).toBeEnabled()
  for (const part of ['Media', 'Game lists']) {
    await user.click(screen.getByRole('button', { name: `Change the folder: ${part}` }))
    await waitFor(() => expect(next()).toBeDisabled())
  }
  answers[0]!()
  await user.click(next())
  expect(planned).not.toHaveBeenCalled()
  answers[1]!()
  await waitFor(() => expect(next()).toBeEnabled())
  expect(folderRow('Media')).toHaveTextContent('/Volumes/POCKET/media')
  expect(folderRow('Game lists')).toHaveTextContent('/Volumes/POCKET/lists')
  await user.click(next())
  await screen.findByRole('complementary')
  expect(planned.mock.lastCall![0].folders).toEqual({
    pictures: '/Volumes/POCKET/media',
    lists: '/Volumes/POCKET/lists',
  })
})
