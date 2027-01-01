import type { Api } from '../api'
import type * as T from '../types'
import { fail, wait, type World } from './world'

type OperationsApi = Pick<
  Api,
  | 'operations'
  | 'stopOperation'
  | 'continueOperation'
  | 'discardPreview'
  | 'discardOperation'
  | 'report'
  | 'saveReport'
>

/** What only an import has can be left out. */
type ImportOnly =
  | 'gamesUpdated'
  | 'filledDetails'
  | 'replaced'
  | 'later'
  | 'artworkLinked'
  | 'artworkLeftOut'
  | 'undo'
export type NewReport = Omit<T.Report, 'operation' | 'failed' | 'updated' | ImportOnly> &
  Partial<Pick<T.Report, 'updated' | ImportOnly>>

/** One export from yesterday, so that Activity isn't empty. */
export function earlierReport(): T.Report {
  return {
    operation: {
      id: 1,
      kind: 'export',
      state: 'done',
      place: 'Local folder',
      productName: 'ES-DE',
      startedAt: '2026-12-29T16:02:00Z',
      endedAt: '2026-12-29T16:08:00Z',
      games: 2,
      doneBytes: 5242880,
      totalBytes: 5242880,
      stage: null,
      system: null,
      lastFile: null,
      secondsLeft: null,
      stopped: null,
      systems: [],
    },
    firstLine: null,
    root: '/Games/Library',
    folders: {},
    gamesAdded: 0,
    filesWritten: 8,
    filesIdentical: 0,
    filesUpdated: 1,
    skipped: [],
    renamed: [],
    failed: [],
    losses: [],
    saves: null,
    steps: ['Open ES-DE again to refresh its catalog.'],
    help: ['Check that ES-DE uses this folder for its games.'],
    gamesUpdated: 0,
    filledDetails: 0,
    replaced: 0,
    later: 0,
    artworkLinked: 0,
    artworkLeftOut: 0,
    undo: null,
    updated: null,
    request: {
      path: '/Games/Library',
      targetId: 'es-de-linux',
      scope: { systems: ['snes'], added: [], removed: [] },
      media: ['cover', 'physical_media', 'screenshot', 'manual'],
      answers: [],
      acceptedRisks: [],
    },
  }
}

/** Runs a copy in twenty steps and files its report at the end. */
export function startOperation(
  world: World,
  about: Pick<T.Operation, 'kind' | 'place' | 'productName' | 'games' | 'totalBytes'> &
    Partial<Pick<T.Operation, 'systems'>>,
  report: NewReport,
  whenDone: () => void,
): T.Operation {
  if (world.lastOperation?.state === 'running') fail('refused', 'Another copy is still running.')
  const operation: T.Operation = {
    systems: [],
    ...about,
    id: Math.max(0, ...world.reports.map((report) => report.operation.id)) + 1,
    state: 'running',
    startedAt: '2026-12-30T10:20:00Z',
    endedAt: null,
    doneBytes: 0,
    stage: 'copying',
    system: 'snes',
    lastFile: null,
    secondsLeft: null,
    stopped: null,
  }
  const later = {
    gamesUpdated: 0,
    filledDetails: 0,
    replaced: 0,
    later: 0,
    artworkLinked: 0,
    artworkLeftOut: 0,
    undo: null,
    updated: null,
  }
  world.reports = [{ ...later, ...report, operation, failed: [] }, ...world.reports]
  finishers.set(operation, whenDone)
  world.emit('operation', { ...operation })
  void run(world, operation)
  return { ...operation }
}

const finishers = new WeakMap<T.Operation, () => void>()

async function run(world: World, operation: T.Operation) {
  const step = operation.totalBytes / 20
  while (operation.state === 'running') {
    await wait(world.tick)
    if (operation.state !== 'running') return
    operation.doneBytes = Math.min(operation.totalBytes, operation.doneBytes + step)
    operation.lastFile = 'games/snes/Sunward (USA).sfc'
    operation.secondsLeft = 40
    if (operation.doneBytes >= operation.totalBytes) {
      Object.assign(operation, { state: 'done', endedAt: '2026-12-30T10:26:00Z', stage: null })
      finishers.get(operation)?.()
      world.changed()
    }
    world.emit('operation', { ...operation })
  }
}

export function operationsApi(world: World): OperationsApi {
  const find = (id: number) =>
    world.reports.find((report) => report.operation.id === id) ??
    fail('invalid', `There is no import or export ${id}`)
  const set = (id: number, state: T.OperationState, stopped: T.Stopped | null = null) => {
    const { operation } = find(id)
    Object.assign(operation, { state, stopped })
    world.emit('operation', { ...operation })
    return operation
  }

  return {
    operations: async () => world.reports.map((report) => ({ ...report.operation })),
    async stopOperation(id) {
      set(id, 'interrupted', { reason: 'person', detail: '' })
    },
    async continueOperation(id) {
      const operation = set(id, 'running')
      void run(world, operation)
      return { ...operation }
    },
    async discardPreview(id) {
      return {
        files: 3,
        bytes: find(id).operation.doneBytes,
        places: [`${find(id).root}/.unfinished`],
        offline: false,
      }
    },
    async discardOperation(id) {
      set(id, 'discarded')
    },
    report: async (id) => structuredClone(find(id)),
    async saveReport(id) {
      find(id)
    },
  }
}
