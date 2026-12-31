import { screen, waitFor, within } from '@testing-library/svelte'
import { app } from '../../lib/app.svelte'
import type { Report } from '../../lib/types'
import { openApp } from '../../open-app'
import { headline, openReview, startButton } from './open-export'

const tick = (name: string) => screen.getByRole('checkbox', { name })
const button = (name: string) => screen.getByRole('button', { name })

/** Opens the report of an earlier export. */
async function withReport(change: Partial<Report>, state: 'done' | 'partial' = 'done') {
  const opened = await openApp({
    arrange: (world) => {
      const [earlier] = world.reports as [Report]
      const operation = { ...earlier.operation, state }
      world.reports = [{ ...earlier, ...change, operation }]
    },
  })
  app.go({ name: 'operation', id: 1 })
  await screen.findByRole('button', { name: 'Export again' })
  return opened
}
const report = () => screen.getByRole('main')

test('a finished export says what was checked, and promises no more', async () => {
  await withReport({})
  expect(headline()).toHaveTextContent('2 games exported and checked')
  expect(report()).toHaveTextContent('Local folder · ES-DE')
  expect(report()).toHaveTextContent('/Games/Library')
  expect(report()).not.toHaveTextContent(/ready to play/i)
})

test('the steps and the help are those of the target, three steps at most', async () => {
  await withReport({ steps: ['One', 'Two', 'Three', 'Four'], help: ['Press SELECT in a list.'] })
  const steps = within(screen.getByText('After export').parentElement!)
  expect(steps.getAllByRole('listitem').map((step) => step.textContent)).toEqual([
    'One',
    'Two',
    'Three',
  ])
  expect(screen.getByText('Games not showing up?')).toBeVisible()
  expect(screen.getByText('Press SELECT in a list.')).toBeInTheDocument()
})

test('lost edits come first in the report, with both values', async () => {
  const example = { title: 'Bitstream', vault: 'Bitstream Deluxe', destination: 'Bitstream (USA)' }
  await withReport({
    losses: [
      { kind: 'media', field: null, mediaKind: 'video', games: 21, example: null, detail: null },
      { kind: 'edit', field: 'title', mediaKind: null, games: 23, example, detail: null },
    ],
  })
  expect(screen.getByText('Not shown at the destination · 2').parentElement).toHaveTextContent(
    /Your edit · Title 23 games Bitstream Deluxe → Bitstream \(USA\)\s*Video 21 games$/,
  )
})

test('what only changes or is one of several is not called lost', async () => {
  const loss = { field: null, mediaKind: null, games: 2, example: null, detail: null }
  await withReport({
    losses: [
      { ...loss, kind: 'alternate', mediaKind: 'cover' },
      { ...loss, kind: 'changed', field: 'rating', detail: 'Shown in five steps' },
      { ...loss, kind: 'changed', field: 'players' },
    ],
  })
  expect(screen.getByText(/^Not shown at the destination/).parentElement).toHaveTextContent(
    /only the main one shows.*Shown in five steps.*may look different/,
  )
})

test('a partial export names what failed and can be started again', async () => {
  const failed = [{ name: 'ROMs/snes/Tidepool (USA).sfc', detail: 'The card is full.' }]
  await withReport({ failed }, 'partial')
  expect(headline()).toHaveTextContent('Export only partly finished')
  expect(screen.getByText('1 file could not be copied')).toBeVisible()
  expect(screen.getByText('The card is full.')).toBeVisible()
  expect(button('Export again')).toBeVisible()
})

test('the report leads back to Export with the same choices', async () => {
  const { user } = await openReview('Plain folders')
  await user.click(tick('PlayStation'))
  await user.click(tick('Video'))
  await user.selectOptions(await screen.findByLabelText(/Bitstream/), 'Keep')
  await waitFor(() => expect(startButton()).toBeEnabled())
  await user.click(startButton())
  await user.click(await screen.findByRole('button', { name: 'Export again' }))
  await screen.findByRole('complementary')
  expect(screen.getByText('Plain folders → /Games/Library')).toBeVisible()
  expect(screen.getByText('Games · 32 selected')).toBeVisible()
  expect(tick('PlayStation')).not.toBeChecked()
  expect(headline()).toHaveTextContent('Already up to date')
})

test('after a restart the report leads to the same format, games and media', async () => {
  const { user } = await withReport({})
  await user.click(button('Export again'))
  await screen.findByRole('complementary')
  expect(screen.getByText('ES-DE on Linux → /Games/Library')).toBeVisible()
  expect(screen.getByText('Games · 8 selected')).toBeVisible()
  expect(tick('Super Nintendo')).toBeChecked()
  expect(tick('PlayStation')).not.toBeChecked()
  expect(tick('Video')).not.toBeChecked()
})

test('a report without its request leads to the same place', async () => {
  const { user } = await withReport({ request: null })
  await user.click(button('Export again'))
  expect(await screen.findByText('/Games/Library', { selector: 'b' })).toBeVisible()
  expect(screen.getByLabelText('Format')).toHaveDisplayValue('Choose')
})

test('an export into several folders names them and does the same again', async () => {
  const folders = { lists: '/Games/Lists' }
  const { user, api } = await openApp({
    arrange: (world) => {
      const [earlier] = world.reports as [Report]
      world.reports = [{ ...earlier, folders, request: { ...earlier.request!, folders } }]
    },
  })
  app.go({ name: 'operation', id: 1 })
  await screen.findByText(/Game lists → \/Games\/Lists/)
  const planned = vi.spyOn(api, 'planExport')
  await user.click(button('Export again'))
  await screen.findByRole('complementary')
  expect(planned.mock.lastCall![0].folders).toEqual(folders)
})

test('a launcher that takes only games says so before anything else', async () => {
  const firstLine = 'Titles and artwork stay in your vault.'
  await withReport({ firstLine, failed: [{ name: 'Bitstream', detail: 'The card is full.' }] })
  const line = screen.getByText(firstLine)
  const failed = screen.getByText('Bitstream')
  expect(line.compareDocumentPosition(failed)).toBe(Node.DOCUMENT_POSITION_FOLLOWING)
})
