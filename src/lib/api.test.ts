import { emit } from '@tauri-apps/api/event'
import { clearMocks, mockIPC, mockWindows } from '@tauri-apps/api/mocks'
import { api } from './api'
import { createMock } from './mock'
import { text } from './text'
import type { Alternative, ApiError, ImportChoices, ImportRule } from './types'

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

test('the invented vault chooses and removes alternatives, and Undo brings one back', async () => {
  const { api } = createMock()
  const cover = { of: 'media', name: 'cover' } as const
  const [own, cache] = (await api.alternatives(1, cover)) as [Alternative, Alternative]
  expect(own.current && !cache.current).toBe(true)
  expect(cache.madeSmaller).toBe(true)
  const chosen = await api.chooseAlternative(1, cover, cache.pick)
  expect(chosen.alternatives.map((alternative) => alternative.current)).toEqual([false, true])
  const left = await api.removeAlternative(1, cover, cache.pick)
  expect(left.alternatives).toEqual([{ ...own, current: true, chosen: false }])
  await expect(api.removeAlternative(1, cover, own.pick)).rejects.toMatchObject({
    kind: 'refused',
  })
  await expect(api.undoAlternative(chosen.change!)).rejects.toMatchObject({ kind: 'refused' })
  await api.undoAlternative(left.change!)
  expect((await api.alternatives(1, cover))[1]!.current).toBe(true)

  const genre = { of: 'detail', name: 'genre' } as const
  const inUse = (await api.alternatives(1, genre))[0]!
  await expect(api.removeAlternative(1, genre, inUse.pick)).rejects.toMatchObject({
    kind: 'refused',
  })
  await api.chooseAlternative(1, cover, own.pick)
  const preview = await api.previewChoice([1, 2], cover, { source: 2 })
  expect(preview.changes.map((game) => game.id)).toEqual([2])
  expect(preview.own).toBe(1)
  await api.applyChoice([1, 2], cover, { source: 2 })
  expect((await api.librarySummary()).lastChange).toEqual({ action: 'choices', games: 1 })
  expect((await api.alternatives(2, cover))[1]!.current).toBe(true)
  await api.undoChange()
  expect((await api.alternatives(2, cover))[0]!.current).toBe(true)
})

test('the invented import counts each kind as the engine does', async () => {
  const { api } = createMock()
  const scan = await api.scanSource({ path: '/Volumes/BIG CARD', mediaPath: null })
  const plan = (rule: ImportRule, rest: ImportChoices['rest'] = {}) =>
    api.planImport(scan.scanId, { ...scan.choices, rule, rest })
  for (const rule of ['fill', 'overwrite', 'ask'] as const) {
    const { kinds, ...all } = await plan(rule)
    const sum = (key: 'planned' | 'bytes' | 'replaced' | 'kept' | 'questions' | 'unanswered') =>
      kinds.reduce((total, kind) => total + kind[key], 0)
    const files = all.media.reduce((total, one) => total + one.files, 0)
    const details = kinds.filter((one) => !(one.kind in text.media))
    expect(sum('planned') - details.reduce((total, one) => total + one.planned, 0)).toBe(files)
    expect(sum('bytes')).toBe(all.media.reduce((total, one) => total + one.bytes, 0))
    expect([sum('replaced'), sum('kept')]).toEqual([all.replaced, all.editsKept])
    expect([sum('questions'), sum('unanswered')]).toEqual([all.questions, all.unanswered])
  }
  const cover = async (...given: Parameters<typeof plan>) =>
    (await plan(...given)).kinds.find((one) => one.kind === 'cover')!
  const asked = await cover('ask')
  const both = await cover('ask', { cover: 'both' })
  expect(asked.unanswered).toBeGreaterThan(0)
  // Keep both brings the new cover in and changes no main one.
  expect(both.planned).toBe(asked.planned + asked.unanswered - both.unanswered)
  expect(both.replaced).toBe(0)
})
