import { clearMocks, mockIPC } from '@tauri-apps/api/mocks'
import { api } from './api'

afterEach(() => clearMocks())

test('every method calls the command of the same name', async () => {
  const called: string[] = []
  mockIPC((command) => {
    called.push(command)
  })
  const methods = Object.entries(api).filter(
    ([name]) => !/^on[A-Z]/.test(name) && name !== 'pictureUrl',
  )
  for (const [, method] of methods) await (method as () => Promise<unknown>)()
  const snake = (name: string) => name.replace(/[A-Z]/g, (letter) => `_${letter.toLowerCase()}`)
  expect(called).toEqual(methods.map(([name]) => snake(name)))
})
