import { screen, waitFor, within } from '@testing-library/svelte'
import { openApp, railItem } from '../../open-app'
import { app } from '../../lib/app.svelte'
import { earlierReport } from '../../lib/mock/operations'
import type { Operation, OperationState } from '../../lib/types'

const operation = (id: number, state: OperationState): Operation => ({
  ...earlierReport().operation,
  id,
  state,
  place: `Place ${id}`,
  doneBytes: 2,
  totalBytes: 5,
  stopped: state === 'interrupted' ? { reason: 'disk_full', detail: '' } : null,
})

async function openActivity(operations?: Operation[]) {
  const opened = await openApp({
    arrange: (_, api) => {
      if (operations) api.operations = async () => operations
    },
  })
  await opened.user.click(railItem('Activity'))
  await screen.findByRole('heading', { name: 'Activity' })
  return opened
}

test('an earlier export is listed with date, place and games, and opens', async () => {
  const { user } = await openActivity()
  const row = await screen.findByRole('button', { name: /Local folder · ES-DE/ })
  expect(row).toHaveTextContent('2 games exported and checked')
  expect(row).toHaveTextContent('29 Dec 2026')
  await user.click(row)
  expect(app.place).toEqual({ name: 'operation', id: 1 })
})

test('without imports and exports the list says so', async () => {
  await openActivity([])
  expect(await screen.findByText('No imports or exports yet.')).toBeVisible()
})

test('running and stopped copies are apart from the reports', async () => {
  const states: OperationState[] = ['running', 'interrupted', 'partial', 'done', 'discarded']
  await openActivity(states.map((state, i) => operation(i + 1, state)))
  const current = await screen.findByRole('region', { name: 'In progress' })
  expect(within(current).getAllByRole('button')).toHaveLength(2)
  expect(current).toHaveTextContent('Exporting 2 games · 40% copied')
  expect(current).toHaveTextContent('Export stopped · 40% copied')
  expect(current).toHaveTextContent('drive full · Continue or discard')
  const reports = screen.getByRole('region', { name: 'Reports' })
  expect(reports).toHaveTextContent('Export partly finished')
  expect(reports).toHaveTextContent('2 games exported and checked')
  expect(reports).toHaveTextContent('Export discarded')
})

test('the progress of a copy asks for nothing again', async () => {
  const { user, api, world } = await openApp()
  world.tick = 10
  await user.click(railItem('Activity'))
  await screen.findByRole('region', { name: 'Reports' })
  const operations = vi.spyOn(api, 'operations')
  const plan = await api.scanSource({ path: '/Volumes/OLD CARD', mediaPath: null })
  await api.startImport(plan.scanId, plan.choices)
  await waitFor(() => expect(world.lastOperation?.state).toBe('done'))
  await waitFor(() => expect(screen.queryByRole('region', { name: 'In progress' })).toBeNull())
  expect(operations).toHaveBeenCalledOnce()
})
