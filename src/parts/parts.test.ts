import { render, screen } from '@testing-library/svelte'
import userEvent from '@testing-library/user-event'
import { createRawSnippet } from 'svelte'
import Dialog from './Dialog.svelte'
import Losses from './Losses.svelte'
import Progress from './Progress.svelte'
import Select from './Select.svelte'
import TextField from './TextField.svelte'
import Tick from './Tick.svelte'

const paragraph = createRawSnippet(() => ({ render: () => '<p>Inside</p>' }))

test('Escape closes only the innermost dialog', async () => {
  const outer = vi.fn()
  const inner = vi.fn()
  const window = vi.fn()
  document.addEventListener('keydown', window)
  render(Dialog, { title: 'Outer', onclose: outer, children: paragraph })
  render(Dialog, { title: 'Inner', onclose: inner, children: paragraph })
  await userEvent.keyboard('{Escape}')
  expect(inner).toHaveBeenCalledOnce()
  expect(outer).not.toHaveBeenCalled()
  expect(window).not.toHaveBeenCalled()
  document.removeEventListener('keydown', window)
})

test('a dialog is named by its title and closes with its button', async () => {
  const onclose = vi.fn()
  render(Dialog, { title: 'Edit tags', onclose, children: paragraph })
  expect(screen.getByRole('dialog', { name: 'Edit tags' })).toBeVisible()
  await userEvent.click(screen.getByRole('button', { name: 'Close' }))
  expect(onclose).toHaveBeenCalledOnce()
})

test('a choice gives its value back, also null and numbers', async () => {
  const onchoose = vi.fn()
  render(Select, {
    label: 'Tag',
    value: 2,
    options: [
      { value: null, label: 'All tags' },
      { value: 1, label: 'Starter' },
      { value: 2, label: 'Travel', group: 'Own' },
    ],
    onchoose,
  })
  const select = screen.getByLabelText('Tag')
  expect(select).toHaveDisplayValue('Travel')
  await userEvent.selectOptions(select, 'All tags')
  expect(onchoose).toHaveBeenLastCalledWith(null)
  await userEvent.selectOptions(select, 'Starter')
  expect(onchoose).toHaveBeenLastCalledWith(1)
})

test('a tick waits for its parent and says whether Shift was held', async () => {
  const ontick = vi.fn()
  render(Tick, { label: 'Super Nintendo', checked: false, partly: true, ontick })
  const box = screen.getByRole<HTMLInputElement>('checkbox', { name: 'Super Nintendo' })
  expect(box.indeterminate).toBe(true)
  const user = userEvent.setup()
  await user.keyboard('{Shift>}')
  await user.click(box)
  expect(ontick).toHaveBeenCalledWith(true, true)
  expect(box).not.toBeChecked()
})

test('a field is described by its error', () => {
  render(TextField, { label: 'Title', value: '', error: 'Enter a title' })
  const field = screen.getByRole('textbox', { name: 'Title' })
  expect(field).toBeInvalid()
  expect(field).toHaveAccessibleDescription('Enter a title')
})

test('progress without a known total has no percentage', () => {
  render(Progress, { label: 'Scanning', value: 3, total: 0 })
  expect(screen.getByRole('progressbar')).not.toHaveAttribute('aria-valuenow')
})

test('fields that only the old library knows are named once', () => {
  const none = { field: null, mediaKind: null, example: null }
  render(Losses, { losses: [{ ...none, kind: 'unknown', games: 3, detail: 'x-shelf, x-lent' }] })
  expect(screen.getByText('Fields that only the old library knows')).toBeVisible()
  expect(screen.getByText('x-shelf, x-lent')).toBeVisible()
})
