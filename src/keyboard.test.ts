// Both tasks from the vault to the report without a mouse, and the focus on the way.

import { screen, waitFor, within } from '@testing-library/svelte'
import { app, type Layout } from './lib/app.svelte'
import { openApp } from './open-app'

type Opened = Awaited<ReturnType<typeof openApp>>
type User = Opened['user']

/** Goes on with Tab until the control has the focus, as a person would. */
async function tabTo(user: User, name: string | RegExp, role = 'button') {
  const target = await screen.findByRole(role, { name })
  for (let i = 0; i < 150 && document.activeElement !== target; i++) await user.tab()
  expect(target).toHaveFocus()
}
async function press(user: User, name: string | RegExp) {
  await tabTo(user, name)
  await user.keyboard('{Enter}')
}
const arrived = async (name: string | RegExp) =>
  waitFor(() => expect(screen.getByRole('heading', { name })).toHaveFocus())
const row = (name: RegExp) => screen.getByRole('row', { name })

async function openVault(layout: Layout, picks: string[] = []): Promise<Opened> {
  localStorage.setItem('layout', layout)
  const opened = await openApp({ arrange: (world) => (world.picks = picks) })
  await screen.findByText(/^42 games/)
  return opened
}

describe.each<Layout>(['inspector', 'panel', 'grid'])('in the view %s', (layout) => {
  test('a card is imported and its games are opened', async () => {
    const { user } = await openVault(layout, ['/Volumes/OLD CARD'])
    await press(user, 'Import')
    await arrived('Where are your games?')
    await press(user, /^Local folder/)
    await waitFor(() => expect(screen.getByRole('button', { name: 'Scan source' })).toBeEnabled())
    await press(user, 'Scan source')
    await arrived('3 games ready to import')
    await press(user, 'Start import')
    await arrived('3 games imported and checked')
    await press(user, 'View imported games')
    await arrived('Last import')
    await screen.findByText(/^3 games/)
    await user.keyboard('{ArrowDown}')
    await waitFor(() => expect(row(/^Quiet Planet,/)).toHaveFocus())
    if (layout === 'grid') await user.keyboard('{Enter}')
    expect(await screen.findByRole('complementary', { name: 'Game details' })).toHaveTextContent(
      'Quiet Planet',
    )
  })

  test('ticked games are exported, and the list is as it was', async () => {
    const { user } = await openVault(layout)
    await user.keyboard('{ArrowDown}')
    await waitFor(() => expect(row(/^Afterglow,/)).toHaveFocus())
    await user.keyboard(' {ArrowDown}')
    await waitFor(() => expect(row(/^Alpine Run,/)).toHaveFocus())
    await user.keyboard(' ')
    await press(user, 'Export · 2')
    await arrived('Where should the files go?')
    await press(user, /RETRO/)
    await screen.findByText(/^ES-DE 3\.4\.0 detected/)
    await press(user, 'Review export')
    await arrived('Ready to export')
    await press(user, 'Export 2 games')
    await arrived('2 games exported and checked')
    await press(user, 'Done')
    await waitFor(() => expect(row(/^Alpine Run,/)).toHaveFocus())
    expect([...app.selected]).toHaveLength(2)
  })
})

test('a question, a conflict and a risk are answered on the way', async () => {
  const { user } = await openVault('inspector', ['/Games/Shelf', '/Games/Library'])
  await press(user, 'Import')
  await press(user, /^Local folder/)
  await waitFor(() => expect(screen.getByRole('button', { name: 'Scan source' })).toBeEnabled())
  await press(user, 'Scan source')
  await arrived('Which system is this?')
  // The button is gone after the answer, and the headline says what it changed.
  await press(user, 'Use Super Nintendo')
  await arrived('3 games ready to import')
  await press(user, 'Back to vault')

  await press(user, 'Export')
  await press(user, /^Local folder/)
  await screen.findByText('/Games/Library', { selector: 'b' })
  await tabTo(user, 'Format', 'combobox')
  await user.selectOptions(document.activeElement!, 'ES-DE')
  await tabTo(user, 'Target platform', 'combobox')
  await user.selectOptions(document.activeElement!, 'Linux')
  await press(user, 'Review export')
  await arrived('Review before exporting')
  await tabTo(user, /covers\/Bitstream/, 'combobox')
  await user.selectOptions(document.activeElement!, 'Keep')
  await tabTo(user, 'Continue without this file', 'checkbox')
  await user.keyboard(' ')
  await waitFor(() =>
    expect(screen.getByRole('button', { name: /^Export \d+ games/ })).toBeEnabled(),
  )
  expect(screen.getByRole('checkbox', { name: 'Continue without this file' })).toHaveFocus()
  await press(user, /^Export \d+ games/)
  await arrived(/^\d+ games exported and checked$/)
})

test('a copy that is stopped and continued keeps the focus on its heading', async () => {
  const { user, world } = await openVault('inspector', ['/Volumes/OLD CARD'])
  await press(user, 'Import')
  await press(user, /^Local folder/)
  await waitFor(() => expect(screen.getByRole('button', { name: 'Scan source' })).toBeEnabled())
  await press(user, 'Scan source')
  await arrived('3 games ready to import')
  world.tick = 60
  await press(user, 'Start import')
  await arrived('Importing and checking')
  await press(user, 'Stop')
  await arrived('Copy stopped')
  world.tick = 5
  await press(user, 'Continue')
  await arrived('3 games imported and checked')
})

test('an answered line passes the focus on to the next one', async () => {
  const { user } = await openVault('inspector')
  app.go({ name: 'attention' })
  const problems = await screen.findByRole('region', { name: 'Problems' })
  const [first, second] = within(problems).getAllByRole('listitem')
  within(first!).getByRole('button', { name: 'Ignore' }).focus()
  await user.keyboard('{Enter}')
  await waitFor(() => expect(first).not.toBeInTheDocument())
  expect(second).toHaveFocus()
})

test('a click beside everything is left alone', async () => {
  const { user, world } = await openVault('inspector')
  await user.click(screen.getByRole('searchbox'))
  await user.click(screen.getByRole('main'))
  world.changed()
  await waitFor(() => expect(document.body).toHaveFocus())
})
