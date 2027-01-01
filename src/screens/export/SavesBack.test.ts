import { screen, within } from '@testing-library/svelte'
import type { ExportUpdate, SavesBackup } from '../../lib/types'
import { changePlans, openReview } from './open-export'

const saves: SavesBackup = {
  destinationId: 4,
  backupId: 9,
  copies: [
    { id: 1, gameId: 21, title: 'Alpine Rush', name: 'Alpine Rush.srm', kind: 'save' },
    { id: 2, gameId: 21, title: 'Alpine Rush', name: 'Alpine Rush.state1', kind: 'state' },
    { id: 3, gameId: null, title: null, name: 'Mcd001.ps2', kind: 'save' },
  ],
  asked: [{ id: 1, gameId: 21, title: 'Alpine Rush', name: 'Alpine Rush.srm', kind: 'save' }],
  found: 4,
  inVault: 4,
  states: true,
  statesLeft: 0,
  unreadable: ['saves/gba/Broken.srm'],
  missingBytes: 0,
  renamed: [{ gameId: 22, title: 'Orbit', save: 'roms/gba/Orbit (old).srm' }],
  leftOut: ['saves/psx/duckstation'],
  noPlace: false,
  links: ['Emulation/saves/retroarch'],
  keys: ['saves/switch/prod.keys'],
}

const update = (saves: SavesBackup): ExportUpdate => ({
  destination: 'Handheld',
  addedGames: 0,
  changedGames: 0,
  leftOver: [],
  saves,
})

async function review(backup = saves) {
  const calls: string[] = []
  const opened = await openReview('MinUI', undefined, {
    arrange: (_, api) => {
      changePlans(api, () => ({ update: update(backup) }))
      api.undoSaveBackup = async (id) => void calls.push(`undo ${id}`)
      api.setSaveStates = async (id, on) => void calls.push(`states ${id} ${on}`)
    },
  })
  const part = within(screen.getByRole('region', { name: 'Saves from Handheld' }))
  return { ...opened, calls, part }
}

test('an update review lists the saves that came into the vault, and what it left out', async () => {
  const { part } = await review()
  expect(part.getByText('3 saves copied into the vault')).toBeVisible()
  expect(part.getByText('Alpine Rush · Alpine Rush.srm')).toBeVisible()
  expect(part.getByText('Alpine Rush · Alpine Rush.state1 (save state)')).toBeVisible()
  expect(part.getByText('Mcd001.ps2 (memory card or save of no single game)')).toBeVisible()
  expect(part.getByText(/^Alpine Rush: this copy may not be the newer one/)).toBeVisible()
  expect(part.getByText(/^This update renames Orbit\. Its save roms\/gba\/Orbit/)).toBeVisible()
  expect(
    part.getByText(
      'saves/gba/Broken.srm couldn’t be read or copied into the vault. The next update tries again.',
    ),
  ).toBeVisible()
  expect(part.getByText(/^saves\/psx\/duckstation is left out/)).toBeVisible()
  expect(part.getByText(/^Emulation\/saves\/retroarch is a link to another place/)).toBeVisible()
  expect(part.getByText('Key files are never copied: saves/switch/prod.keys')).toBeVisible()
  expect(part.getByText(/^Nothing is written to the device/)).toBeVisible()
})

test('a backup is undone, and save states are switched off, with the keyboard alone', async () => {
  const { part, user, calls } = await review()
  part.getByRole('checkbox', { name: 'Back up save states too' }).focus()
  await user.keyboard(' ')
  expect(part.getByRole('checkbox', { name: 'Back up save states too' })).not.toBeChecked()
  part.getByRole('button', { name: 'Undo this backup' }).focus()
  await user.keyboard('{Enter}')
  expect(await part.findByRole('status')).toHaveTextContent('The backup was taken back.')
  expect(part.queryByRole('button', { name: 'Undo this backup' })).toBeNull()
  expect(calls).toEqual(['states 4 false', 'undo 9'])
})

test('a backup that brought nothing new has nothing to undo', async () => {
  const nothing = { ...saves, backupId: null, copies: [], asked: [], renamed: [], unreadable: [] }
  const { part } = await review({ ...nothing, leftOut: [] })
  expect(part.getByText('Nothing new. The vault has copies of all 4 saves.')).toBeVisible()
  expect(part.queryByRole('button', { name: 'Undo this backup' })).toBeNull()
})

test('a launcher whose saves the app can’t find is never said to have none', async () => {
  const nothing = { ...saves, backupId: null, copies: [], asked: [], renamed: [], unreadable: [] }
  const { part } = await review({ ...nothing, found: 0, inVault: 0, noPlace: true })
  expect(part.getByText(/^The app doesn’t know where the emulators used there/)).toBeVisible()
  expect(part.queryByText('No saves there.')).toBeNull()
})

test('saves that the vault lacks are never said to be there', async () => {
  const nothing = { ...saves, backupId: null, copies: [], asked: [], renamed: [], unreadable: [] }
  const { part } = await review({ ...nothing, inVault: 3 })
  expect(part.getByText('Nothing new.')).toBeVisible()
  expect(part.getByText(/^1 of 4 saves there isn’t in the vault/)).toBeVisible()
  expect(part.queryByText(/The vault has copies of all/)).toBeNull()
})

test('saves that don’t fit on the vault’s drive are named, and none was copied', async () => {
  const full = { ...saves, backupId: null, copies: [], asked: [], renamed: [], leftOut: [] }
  const { part } = await review({ ...full, missingBytes: 3 << 20 })
  expect(
    part.getByText('The vault’s drive needs 3 MB more for the changed saves, so none was copied.'),
  ).toBeVisible()
  // Not that the vault has them all.
  expect(part.getByText('No save was copied.')).toBeVisible()
  expect(part.queryByText(/^Nothing new/)).toBeNull()
})

test('a first backup of thousands of saves shows the first ones and how many more came', async () => {
  const copies = Array.from({ length: 1200 }, (_, id) => ({
    ...saves.copies[0]!,
    id,
    name: `Save ${id}.srm`,
  }))
  const { part } = await review({ ...saves, copies, asked: [] })
  expect(part.getByText('1,200 saves copied into the vault')).toBeVisible()
  expect(part.getAllByRole('listitem')).toHaveLength(50)
  expect(part.getByText('and 1,150 more')).toBeVisible()
})
