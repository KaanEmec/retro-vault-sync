import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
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

test('the window closes only when everyone who was asked agrees', async () => {
  let closed = 0
  mockWindows('main')
  mockIPC((command) => void (command === 'plugin:window|destroy' && closed++), {
    shouldMockEvents: true,
  })
  const close = async () => {
    await emit('tauri://close-requested')
    await new Promise((resolve) => setTimeout(resolve))
  }
  const stop = await api.onClose(() => false)
  await api.onClose(() => true)
  await close()
  expect(closed).toBe(0)
  stop()
  await close()
  expect(closed).toBe(1)
})
