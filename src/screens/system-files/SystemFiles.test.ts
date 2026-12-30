import { fireEvent, screen, waitFor, within } from '@testing-library/svelte'
import { openApp, railItem } from '../../open-app'
import { app } from '../../lib/app.svelte'
import { manyGames } from '../../lib/mock'
import type { SystemFileCondition, SystemFileRow } from '../../lib/types'

const file = (name: string) => screen.queryByRole('button', { name: new RegExp(`^${name}`) })
const details = (name: string) => screen.getByRole('complementary', { name })

async function openFiles(options?: Parameters<typeof openApp>[0]) {
  const opened = await openApp(options)
  // The narrow window's link has the same name as the one in the rail.
  const rail = screen.getByRole('navigation', { name: 'Main' })
  await opened.user.click(within(rail).getByRole('button', { name: 'System files' }))
  await screen.findByRole('region', { name: 'BIOS' })
  return opened
}

const row = (id: string, more: Partial<SystemFileRow> = {}): SystemFileRow => ({
  id,
  group: 'bios',
  name: `${id}.bin`,
  systems: ['psx'],
  usedBy: 'Core · Europe',
  condition: 'verified',
  games: 1,
  ...more,
})

test('files are grouped and every condition is shown as its own', async () => {
  const conditions: SystemFileCondition[] = [
    'verified',
    'missing',
    'changed',
    'optional',
    'unknown',
    'installation_needed',
  ]
  const { user } = await openFiles({
    arrange: (_, api) => {
      api.systemFiles = async () => conditions.map((condition) => row(condition, { condition }))
    },
  })
  for (const label of ['Verified', 'Missing', 'Changed', 'Optional', 'Unknown']) {
    expect(file(`${label.toLowerCase()}.bin`)).toHaveTextContent(label)
  }
  expect(file('installation_needed.bin')).toHaveTextContent('Installation needed')
  for (const condition of conditions) {
    await user.selectOptions(
      screen.getByLabelText('Condition'),
      condition === 'installation_needed'
        ? 'Installation needed'
        : condition[0]!.toUpperCase() + condition.slice(1),
    )
    expect(screen.getByText('1 entry')).toBeVisible()
    expect(file(`${condition}.bin`)).not.toBeNull()
  }
})

test('the list is filtered by console and by file type', async () => {
  const { user } = await openFiles()
  await user.selectOptions(screen.getByLabelText('System'), 'Game Boy Advance')
  expect(screen.getByText('1 entry')).toBeVisible()
  await user.selectOptions(screen.getByLabelText('File type'), 'BIOS')
  expect(screen.getByText('No matching files')).toBeVisible()
  await user.click(screen.getByRole('button', { name: 'Clear filters' }))
  expect(screen.getByText('9 entries')).toBeVisible()
  await user.selectOptions(screen.getByLabelText('File type'), 'Settings')
  expect(screen.getByText('2 entries')).toBeVisible()
})

test('a file of several systems is listed under each of them and stays one file', async () => {
  const { user } = await openFiles({
    arrange: (_, api) => {
      api.systemFiles = async () => [
        row('shared', { systems: ['gb', 'gba'], usedBy: 'Core' }),
        row('stored', { systems: ['snes'], usedBy: 'Super Nintendo' }),
      ]
    },
  })
  expect(screen.getByText('2 entries')).toBeVisible()
  expect(file('shared.bin')).toHaveTextContent('Game Boy, Game Boy Advance · Core')
  expect(screen.getAllByText('Super Nintendo', { selector: 'small' })).toHaveLength(1)
  for (const system of ['Game Boy', 'Game Boy Advance']) {
    await user.selectOptions(screen.getByLabelText('System'), system)
    expect(screen.getByText('1 entry')).toBeVisible()
    expect(file('shared.bin')).not.toBeNull()
  }
})

test('two files with the same name are both listed', async () => {
  await openFiles({
    arrange: (_, api) => {
      api.systemFiles = async () => [
        row('a', { name: 'same.bin' }),
        row('b', { name: 'same.bin', usedBy: 'Core · USA' }),
      ]
    },
  })
  expect(screen.getAllByRole('button', { name: /^same\.bin/ })).toHaveLength(2)
})

test('one file with two uses is one file with two requirements', async () => {
  await openFiles({
    arrange: (_, api) => {
      const real = api.systemFileDetails
      api.systemFileDetails = async (id) => {
        const answer = await real(id)
        const use = answer.uses[0]!
        const other = { ...use, emulator: 'Another core', names: ['scph5502.bin', 'boot.bin'] }
        return { ...answer, uses: [use, other] }
      }
    },
  })
  const panel = details('scph5502.bin')
  await waitFor(() =>
    expect(within(panel).getAllByRole('heading', { name: 'Requirement' })).toHaveLength(2),
  )
  expect(screen.getAllByRole('button', { name: /^scph5502\.bin/ })).toHaveLength(1)
  // Only where there is a choice.
  expect(within(panel).getAllByText('Accepted files')).toHaveLength(1)
  expect(within(panel).getByText('scph5502.bin, boot.bin')).toBeVisible()
})

test('a missing optional boot ROM is not counted as a problem', async () => {
  const { api } = await openFiles()
  expect(file('gba_bios.bin')).toHaveTextContent('Optional')
  const { problems } = await api.attention(false)
  expect(problems.map((problem) => problem.name)).not.toContain('gba_bios.bin')
  expect(railItem('Needs attention')).toHaveAccessibleName(`Needs attention ${problems.length}`)
})

test('a settings file that was left out is named without its contents', async () => {
  const { user } = await openFiles()
  await user.click(file('snes9x.opt')!)
  expect(
    await screen.findByText(/^Left out of imports, because it can hold a login$/),
  ).toBeVisible()
  expect(await screen.findByText('retroarch.cfg')).toBeVisible()
})

test('a system heading or a warning opens the list filtered or at one file', async () => {
  await openApp()
  app.go({ name: 'system-files', system: 'snes' })
  await screen.findByRole('region', { name: 'Settings' })
  expect(screen.getByText('2 entries')).toBeVisible()
  app.go({ name: 'system-files', file: 'gba_bios.bin' })
  expect(await screen.findByRole('complementary', { name: 'gba_bios.bin' })).toBeVisible()
})

test('a wrong file changes nothing and says why', async () => {
  const { user, world } = await openFiles()
  world.picks = ['/Downloads/boot-copy.bin']
  await user.click(await screen.findByRole('button', { name: 'Locate file' }))
  const dialog = screen.getByRole('dialog', { name: 'Locate scph5502.bin' })
  await user.click(within(dialog).getByRole('button', { name: 'Choose file' }))
  expect(await within(dialog).findByText('Different file')).toBeVisible()
  expect(dialog).toHaveTextContent('The contents do not match this requirement.')
  expect(within(dialog).getByRole('button', { name: 'Import file' })).toBeDisabled()
  expect(world.located.size).toBe(0)
})

test('the right file is shown first and then updates the file and its games', async () => {
  const { user, world } = await openFiles()
  await user.click(await screen.findByRole('button', { name: 'Locate file' }))
  const dialog = screen.getByRole('dialog')
  await user.click(within(dialog).getByRole('button', { name: 'Choose file' }))
  expect(await within(dialog).findByText('Contents match')).toBeVisible()
  expect(world.located.size).toBe(0)
  await user.click(within(dialog).getByRole('button', { name: 'Import file' }))
  await waitFor(() => expect(file('scph5502.bin')).toHaveTextContent('Verified'))
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(railItem('Needs attention')).toHaveAccessibleName('Needs attention 4')
})

test('looking through a folder imports only the ticked files', async () => {
  const { user, world } = await openFiles()
  await user.click(screen.getByRole('button', { name: 'Look through a folder' }))
  const dialog = screen.getByRole('dialog', { name: 'Look through a folder' })
  await user.click(within(dialog).getByRole('button', { name: 'Look through a folder' }))
  await user.click(await within(dialog).findByRole('checkbox', { name: /Disc 2/ }))
  await user.click(within(dialog).getByRole('button', { name: 'Import file' }))
  await waitFor(() => expect(world.located.has('scph5502.bin')).toBe(true))
  expect(world.game(2).missingDisc).toBe(2)
})

test('a check of all files reports its result', async () => {
  const { user } = await openFiles()
  await user.click(screen.getByRole('button', { name: 'Check files' }))
  expect(await screen.findByText('Check complete')).toBeVisible()
})

test('a linked game is opened in the vault', async () => {
  const { user } = await openFiles()
  const details = await screen.findByRole('complementary', { name: 'scph5502.bin' })
  const [link] = await within(details).findAllByRole('listitem')
  const title = link!.textContent!.trim()
  await user.click(within(link!).getByRole('button'))
  expect(await screen.findByRole('heading', { name: title })).toBeVisible()
  await waitFor(() =>
    expect(screen.getByRole('row', { name: new RegExp(`^${title},`) })).toHaveFocus(),
  )
})

test('every linked game can be shown', async () => {
  const { user } = await openFiles({
    games: manyGames(400).map((game) => ({ ...game, system: 'psx', region: 'Europe' })),
  })
  const panel = await screen.findByRole('complementary', { name: 'scph5502.bin' })
  expect(await within(panel).findAllByRole('listitem')).toHaveLength(12)
  await user.click(within(panel).getByRole('button', { name: 'Show all 400 games' }))
  await waitFor(() => expect(within(panel).queryByRole('listitem')).toBeNull())
  const scroller = panel.querySelector('.scroller')!
  const games = () => [...scroller.querySelectorAll('button')]
  // Only what is in view is drawn.
  expect(games().length).toBeLessThan(100)
  scroller.scrollTop = 400 * 28
  await fireEvent.scroll(scroller)
  const last = games().at(-1)!
  const title = last.textContent!.trim()
  await user.click(last)
  expect(await screen.findByRole('heading', { name: title })).toBeVisible()
})

test('closing the dialog ends a search through a folder, which shows how far it is', async () => {
  const { user, world, api } = await openFiles()
  world.tick = 5000
  const cancel = vi.spyOn(api, 'cancelTask')
  await user.click(screen.getByRole('button', { name: 'Look through a folder' }))
  const dialog = screen.getByRole('dialog', { name: 'Look through a folder' })
  await user.click(within(dialog).getByRole('button', { name: 'Look through a folder' }))
  expect(await within(dialog).findByRole('progressbar')).toBeVisible()
  expect(cancel).not.toHaveBeenCalled()
  await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
  expect(cancel).toHaveBeenCalledExactlyOnceWith('scan')
  expect(world.tasks.size).toBe(0)
})
