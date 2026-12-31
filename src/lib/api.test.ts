import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { api } from './api'
import { createMock } from './mock'
import type { ApiError } from './types'

afterEach(() => clearMocks())

test('every method calls the command of the same name', async () => {
  const called: string[] = []
  mockIPC((command) => {
    called.push(command)
  })
  const methods = Object.entries(api).filter(([name]) => !/^on[A-Z]|[pP]ictureUrl$/.test(name))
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

test('an update refused for a card with another mark goes on once the person says it is the card', async () => {
  const { api, world } = createMock()
  const path = '/Volumes/RETRO'
  world.destinations.push({
    id: 7,
    name: 'Handheld',
    path,
    apps: ['es-de-linux'],
    otherMark: true,
  })
  const refused = (await api.planUpdate(7).catch((error) => error)) as ApiError
  expect(refused.kind).toBe('other_card')
  expect(refused.card).toEqual({ destinationId: 7, path })
  expect(await api.recogniseDestination(path)).toEqual({
    found: 'copy',
    destinationId: 7,
    name: 'Handheld',
  })

  expect(await api.moveDestinationHere(refused.card!.destinationId, refused.card!.path)).toEqual([])
  expect((await api.recogniseDestination(path)).found).toBe('remembered')
  const plan = await api.planUpdate(7)
  expect(plan.update?.destination).toBe('Handheld')
  expect(plan.request.update).toEqual({ destination: 7, remove: [] })
  expect((await api.recogniseDestination('/Volumes/OTHER')).found).toBe('new')
})

test('a remembered destination takes the app of an export at its place and can be forgotten', async () => {
  const { api, world } = createMock()
  const report = world.reports[0]!
  const path = report.request!.path
  world.destinations.push({ id: 3, name: 'Card', path, apps: ['batocera'], otherMark: false })
  await api.addDestinationApp(3, report.operation.id)
  expect(world.destinations[0]!.apps).toEqual(['batocera', report.request!.targetId])
  await expect(api.addDestinationApp(3, report.operation.id)).rejects.toMatchObject({
    kind: 'refused',
  })

  await api.forgetDestination(3)
  expect(world.destinations).toEqual([])
  expect((await api.recogniseDestination(path)).found).toBe('new')
  await expect(api.planUpdate(3)).rejects.toMatchObject({ kind: 'refused' })
})
