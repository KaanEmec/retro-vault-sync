import '@testing-library/jest-dom/vitest'
import { beforeEach } from 'vitest'

beforeEach(() => localStorage.clear())

// Parts of a browser that jsdom doesn't have.
window.matchMedia = (query) =>
  ({ matches: false, media: query, addEventListener() {}, removeEventListener() {} }) as never
window.ResizeObserver = class {
  observe() {}
  unobserve() {}
  disconnect() {}
}
Object.assign(HTMLDialogElement.prototype, {
  showModal(this: HTMLDialogElement) {
    this.open = true
    this.querySelector<HTMLElement>('button, input, select')?.focus()
  },
  close(this: HTMLDialogElement) {
    this.open = false
  },
})
