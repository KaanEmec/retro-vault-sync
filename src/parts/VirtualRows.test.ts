import { render } from '@testing-library/svelte'
import { createRawSnippet, tick } from 'svelte'
import { expect, test } from 'vitest'
import VirtualRows from './VirtualRows.svelte'

// jsdom has no layout: the test says how high the list is, and when that changed.
let resized: (entries: { target: Element }[]) => void
window.ResizeObserver = class {
  constructor(callback: never) {
    resized = callback
  }
  observe() {}
  unobserve() {}
  disconnect() {}
} as never

async function list(current: number, scrollTop: number) {
  const row = createRawSnippet<[number]>((index) => ({ render: () => `<p>${index()}</p>` }))
  const { container } = render(VirtualRows, {
    total: 100,
    rowHeight: 50,
    scrollTop,
    current,
    onview: () => {},
    row,
  })
  const target = container.querySelector('.scroller')!
  const height = async (value: number) => {
    Object.defineProperty(target, 'clientHeight', { value, configurable: true })
    resized([{ target }])
    await tick()
  }
  await height(500)
  return { target, height }
}

test('the current row stays in view when the list gets shorter', async () => {
  const { target, height } = await list(9, 0)
  await height(440)
  expect(target.scrollTop).toBe(60)
  await height(500)
  expect(target.scrollTop).toBe(60)
})

test('a shorter list does not go back to a row that was scrolled away', async () => {
  const { target, height } = await list(9, 2000)
  await height(440)
  expect(target.scrollTop).toBe(2000)
})
