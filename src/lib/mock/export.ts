import type { Api } from '../api'
import type * as T from '../types'
import { launchersAt } from './collections'
import { MB, shown, systems, titleOf, type MockGame } from './games'
import { membersOf } from './game-lists'
import { startOperation } from './operations'
import { backUp } from './saves'
import { gamesNeeding, systemFileRows } from './system-files'
import { fail, mediaBytes, reference, total, type MockDestination, type World } from './world'

type ExportApi = Pick<
  Api,
  | 'drives'
  | 'inspectDestination'
  | 'exportTargets'
  | 'rememberedDestinations'
  | 'destinationsWaiting'
  | 'rememberDestination'
  | 'recogniseDestination'
  | 'moveDestinationHere'
  | 'moveDestinationToExport'
  | 'forgetDestination'
  | 'addDestinationApp'
  | 'exportFolders'
  | 'exportTotal'
  | 'planExport'
  | 'planUpdate'
  | 'plannedFiles'
  | 'warningGames'
  | 'startExport'
>

const target = (
  id: string,
  name: string,
  product: string,
  productName: string,
  runsOn: string,
  nameFromDatabase = false,
): T.ExportTarget => ({
  id,
  name,
  product,
  productName,
  runsOn: [runsOn],
  nameFromDatabase,
  tried: null,
})

const targets = [
  target('es-de-linux', 'ES-DE on Linux', 'es-de', 'ES-DE', 'linux'),
  target('es-de-windows', 'ES-DE on Windows', 'es-de', 'ES-DE', 'windows'),
  target('es-de-android', 'ES-DE on Android', 'es-de', 'ES-DE', 'android'),
  target('retroarch-linux', 'RetroArch on Linux', 'retroarch', 'RetroArch', 'linux'),
  target('minui', 'MinUI', 'minui', 'MinUI', 'card'),
  target('folders', 'Plain folders', 'folders', 'Plain folders', 'card'),
  target('retroframe', 'RetroFrame', 'retroframe', 'RetroFrame', 'android', true),
]
const all: T.MediaType[] = ['cover', 'physical_media', 'screenshot', 'video', 'manual']
const mediaOf: Record<string, T.MediaType[]> = {
  'es-de': all,
  retroarch: ['cover', 'screenshot'],
  minui: [],
  folders: all,
  retroframe: [],
}
/** What the engine says first when a launcher takes nothing but games. */
const onlyGames = 'Titles and artwork stay in your vault.'

/** Where a product keeps what it can also have in another folder. */
const partsOf: Record<string, T.LibraryFolders> = {
  'es-de': { games: 'ROMs', pictures: 'ES-DE/downloaded_media', lists: 'ES-DE/gamelists' },
  retroarch: { pictures: 'thumbnails', lists: 'playlists' },
}
const LOCAL_FREE = 86 * 1024 * MB

const ordered = 'ES-DE sorts the games of a collection by title, so the order of the list is lost.'
/** Where each product keeps a list, if it can. */
const listPlace: Record<string, (name: string) => string> = {
  'es-de': (name) => `ES-DE/collections/custom-${name}.cfg`,
  retroarch: (name) => `.config/retroarch/playlists/${name}.lpl`,
  minui: (name) => `Collections/${name}.txt`,
}

export function exportApi(world: World): ExportApi {
  /** Games already in a library, by file name. A place can hold one library per product. */
  const installed: Record<string, Set<string>> = {
    'es-de in /Volumes/RETRO': new Set(
      world.games.filter((game) => [1, 4, 15, 21, 27, 42].includes(game.id)).map((g) => g.base),
    ),
  }
  const driveOf = (path: string) => world.drives.find((drive) => path.startsWith(drive.path))
  const freeAt = (path: string) => {
    const drive = driveOf(path)
    return drive ? (drive.freeBytes ?? 0) : LOCAL_FREE
  }
  const plans = new Map<string, { plan: T.ExportPlan; added: MockGame[]; kept: MockGame[] }>()

  /** The ticked games. */
  function chosenFor({ scope }: T.ExportRequest) {
    const added = new Set(scope.added)
    const removed = new Set(scope.removed)
    return world.games.filter((game) =>
      scope.systems.includes(game.system) ? !removed.has(game.id) : added.has(game.id),
    )
  }

  function plan(request: T.ExportRequest): T.ExportPlan {
    const target =
      targets.find((target) => target.id === request.targetId) ??
      fail('invalid', `There is no target ${request.targetId}`)
    const chosen = chosenFor(request)
    const ready = chosen.filter((game) => game.status === 'verified')
    const isReady = new Set(ready)
    const there = installed[`${target.product} in ${request.path}`] ?? new Set()
    const fresh = ready.filter((game) => !there.has(game.base))
    const kept = ready.filter((game) => there.has(game.base))
    const supported = mediaOf[target.product]!
    const media = all.map((kind) => {
      const files = fresh.filter((game) => game.media.includes(kind)).length
      return { kind, files, bytes: files * mediaBytes(kind), supported: supported.includes(kind) }
    })
    const copied = media.filter((item) => item.supported && request.media.includes(item.kind))

    const needed = ['es-de', 'retroarch'].includes(target.product)
      ? systemFileRows(world).filter(
          (file) =>
            file.group === 'bios' && gamesNeeding(world, file.id).some((game) => isReady.has(game)),
        )
      : []
    const systemFiles = needed.filter((file) => file.condition === 'verified')
    const warnings: T.ExportWarning[] = needed
      .filter((file) => file.condition === 'missing')
      .map((file) => {
        const games = gamesNeeding(world, file.id).filter((game) => isReady.has(game))
        return {
          id: `system-file:${file.id}`,
          cause: 'system_file',
          text: `${file.name} is missing. These games may not start in Beetle PSX.`,
          games: games.length,
          examples: games.slice(0, 5).map(reference),
          locate: { kind: 'system_file', id: file.id },
          needsAnswer: true,
        }
      })
    const excluded = chosen.filter((game) => game.status !== 'verified')
    if (excluded.length) {
      warnings.push({
        id: 'excluded',
        cause: 'excluded',
        text: 'These games have a missing, changed or unknown file and are left out.',
        games: excluded.length,
        examples: excluded.slice(0, 5).map(reference),
        locate: null,
        needsAnswer: false,
      })
    }

    const conflicts: T.Conflict[] =
      request.path === '/Games/Library' && copied.some((item) => item.kind === 'cover')
        ? fresh
            .filter((game) => game.original.title === 'Bitstream')
            .map((game) => {
              const path = `ES-DE/downloaded_media/gba/covers/${game.base}.png`
              const answer = request.answers.find((answer) => answer.path === path)?.action ?? null
              const sizes = { vaultBytes: MB, destinationBytes: 420000 }
              const reason = 'Someone else wrote or changed this file.'
              const shown = { path, size: 420000, sha256: '' }
              const { pictures } = request.folders ?? {}
              const place = pictures ? `${pictures}/gba/covers/${game.base}.png` : path
              return { path, place, title: titleOf(game), ...sizes, reason, shown, answer }
            })
        : []

    const bytes =
      total(fresh) +
      copied.reduce((sum, item) => sum + item.bytes, 0) +
      (fresh.length ? systemFiles.length * 524288 : 0)
    const freeBytes = freeAt(request.path)
    const drives = [{ path: request.path, bytes, freeBytes }]
    const pictures = request.folders?.pictures
    if (pictures && driveOf(pictures) !== driveOf(request.path)) {
      const size = copied.reduce((sum, item) => sum + item.bytes, 0)
      drives[0]!.bytes -= size
      drives.push({ path: pictures, bytes: size, freeBytes: freeAt(pictures) })
    }

    const lists = world.gameLists.map((list): T.ExportList => {
      const { id, name } = list
      const isChosen = request.gameLists?.includes(id) ?? false
      const noLists = !listPlace[target.product]
      // ES-DE skips a list whose name has one of these.
      const bad = target.product === 'es-de' ? /[*",./:;<>\\|]/.exec(name)?.[0] : undefined
      const place = isChosen && !bad ? listPlace[target.product]?.(name) : undefined
      const why = !isChosen
        ? null
        : noLists
          ? 'A plain folder has no lists.'
          : bad
            ? `The launcher skips a list whose name has "${bad}". Rename the list to send it.`
            : null
      const members = world.some(membersOf(world, list))
      // An earlier export left some there, verified as they are in the vault.
      const isThere = (game: MockGame) =>
        isReady.has(game) || (game.status === 'verified' && there.has(game.base))
      return {
        id,
        name,
        chosen: isChosen,
        place: place ?? null,
        why,
        entries: place ? members.filter(isThere).length : 0,
        missing: (place ? members.filter((game) => !isThere(game)) : []).map((game) => ({
          id: game.id,
          title: titleOf(game),
          reason: chosen.includes(game) ? 'The vault misses a file of this game.' : null,
        })),
        order: place && target.product === 'es-de' ? ordered : null,
        noLists,
      }
    })
    const blockers: T.ExportBlocker[] = []
    // A list alone names the games that are there already.
    if (!ready.length && !lists.some((list) => list.place && list.entries)) {
      blockers.push({ cause: 'nothing_chosen' })
    }
    for (const { path, bytes, freeBytes } of drives) {
      const folder = drives.length > 1 ? path : undefined
      if (bytes > freeBytes) {
        blockers.push({ cause: 'space', missingBytes: bytes - freeBytes, folder })
      }
    }
    const open = conflicts.filter((conflict) => !conflict.answer).length
    if (open) blockers.push({ cause: 'conflicts', files: open })
    for (const warning of warnings) {
      if (warning.needsAnswer && !request.acceptedRisks.includes(warning.id)) {
        blockers.push({ cause: 'risk', id: warning.id })
      }
    }
    if (world.lastOperation?.state === 'running') blockers.push({ cause: 'busy' })
    const losses = lossesFor(target, ready, media)
    const named = lists.filter((list) => list.place).map((list) => list.name)
    const settings = 'ES-DE/settings/es_settings.xml'
    const switchLists =
      target.product === 'es-de' && named.length
        ? { place: settings, names: named, isThere: request.path !== '/Volumes/RETRO' }
        : null

    const update = request.update && updateOf(destinationOf(request.update.destination), request)

    const result: T.ExportPlan = {
      ...(update && { update }),
      id: `plan-${plans.size + 1}`,
      request,
      outcome: blockers.length
        ? 'blocked'
        : bytes === 0 && !lists.some((list) => list.place && list.entries)
          ? 'up_to_date'
          : warnings.length || losses.length
            ? 'warnings'
            : 'ready',
      blockers,
      notices: request.targetId === 'retroframe' ? [onlyGames] : [],
      target,
      games: ready.length,
      newGames: fresh.length,
      excludedGames: excluded.length,
      bytes,
      freeBytes,
      drives,
      systems: systems.map(({ id }) => {
        const own = world.games.filter((game) => game.system === id)
        const some = chosen.filter((game) => game.system === id)
        const counts = { chosen: some.length, total: own.length, bytes: total(some) }
        return { system: id, folder: id, ...counts, unsupported: null }
      }),
      media,
      systemFiles: systemFiles.map((file) => file.name),
      losses,
      warnings,
      files: {
        new: fresh.length + copied.reduce((sum, item) => sum + item.files, 0) - conflicts.length,
        identical: kept.length,
        updated: ready.length ? 1 : 0,
        excluded: excluded.length,
        conflicting: conflicts.length,
      },
      conflicts,
      covers: { total: 0, rows: [] },
      notKnown: [],
      arcadeList: chosen.some((game) => game.system === 'arcade') ? world.arcadeList : null,
      gameLists: lists,
      switch: switchLists,
    }
    plans.set(result.id, { plan: result, added: fresh, kept })
    return result
  }

  const find = (id: string) => plans.get(id) ?? fail('invalid', `There is no plan ${id}`)
  function destinationOf(id: number) {
    return (
      world.destinations.find((one) => one.id === id) ??
      fail('refused', 'This destination is no longer remembered.')
    )
  }
  const everySystem = (): T.ExportScope => ({
    systems: [...new Set(world.games.map((game) => game.system))],
    added: [],
    removed: [],
  })
  const scopeOf = (destination: MockDestination) => destination.scope ?? everySystem()
  const idsOf = (scope: T.ExportScope) => chosenFor({ scope } as T.ExportRequest).map((g) => g.id)
  /** What waits for a destination, from the vault alone. */
  function waiting(destination: MockDestination) {
    const chosen = idsOf(scopeOf(destination))
    const there = destination.there ?? chosen
    const changed = new Set(destination.changed)
    return {
      added: chosen.filter((id) => !there.includes(id)).length,
      gone: there.filter((id) => !chosen.includes(id)).length,
      changed: there.filter((id) => changed.has(id) && chosen.includes(id)).length,
    }
  }
  function cardOf(destination: MockDestination): T.Remembered['card'] {
    const { path, otherMark, noMark, blank, isTwin, mountedAt } = destination
    const drive = driveOf(path)
    if ((drive && !drive.online) || (!drive && !path.startsWith('/Games'))) return 'away'
    if (blank) return 'no_record'
    if (isTwin && !mountedAt) return 'other_drive'
    return otherMark ? 'other_mark' : noMark ? 'no_mark' : 'ready'
  }
  const hasWaiting = (destination: MockDestination) =>
    Object.values(waiting(destination)).some(Boolean)
  /** What the review of an update says, against what the destination had at its last export. */
  function updateOf(destination: MockDestination, request: T.ExportRequest): T.ExportUpdate {
    const chosen = idsOf(request.scope)
    const there = destination.there ?? idsOf(scopeOf(destination))
    const changed = new Set(destination.changed)
    const remove = request.update?.remove ?? []
    return {
      destination: destination.name,
      addedGames: chosen.filter((id) => !there.includes(id)).length,
      changedGames: there.filter((id) => changed.has(id) && chosen.includes(id)).length,
      leftOver: world.some(there.filter((id) => !chosen.includes(id))).map((game) => ({
        id: game.id,
        title: titleOf(game),
        system: game.system,
        chosen: false,
        files: 1 + game.media.length,
        changed: [],
        remove: remove.includes(game.id),
      })),
      changesBack: {
        favourites: 0,
        played: 0,
        questions: 0,
        cannot: [],
        unreadable: [],
        change: null,
      },
    }
  }

  return {
    drives: async () => [...world.drives],
    async inspectDestination(path) {
      const drive = world.drives.find((drive) => drive.path === path)
      const others = launchersAt(path, 'es-de')
      const prepared = path === '/Volumes/RETRO' || others.length > 0
      return {
        path,
        name: drive?.name ?? path.split('/').at(-1)!,
        fileSystem: drive ? drive.fileSystem : 'APFS',
        online: drive?.online ?? true,
        freeBytes: drive ? drive.freeBytes : LOCAL_FREE,
        detected: prepared
          ? {
              targetId: 'es-de-linux',
              product: 'es-de',
              name: 'ES-DE',
              version: '3.4.0',
              evidence: ['ES-DE/gamelists', 'ROMs'],
              others,
            }
          : null,
        problem: drive && !drive.online ? 'offline' : null,
      }
    },
    exportTargets: async () => targets,
    async rememberedDestinations() {
      return world.destinations.map((destination): T.Remembered => {
        const { id, name, path, apps, exportedAt } = destination
        const scope = scopeOf(destination)
        return {
          id,
          name,
          path,
          apps: [...apps],
          systems: [...scope.systems],
          singleGames: scope.added.length,
          exportedAt: exportedAt ?? '2026-12-20T18:40:00Z',
          card: cardOf(destination),
          waiting: waiting(destination),
        }
      })
    },
    destinationsWaiting: async () => world.destinations.filter(hasWaiting).length,
    async rememberDestination(operationId, typed) {
      const report = world.reports.find(({ operation }) => operation.id === operationId)
      const request = report?.request ?? fail('refused', 'only an export has a destination')
      const name = typed.trim() || fail('invalid', 'a destination needs a name')
      const other = world.destinations.find((one) => one.path === request.path)
      if (other) fail('refused', `this place is remembered already, as ${other.name}`)
      const id = Math.max(0, ...world.destinations.map((one) => one.id)) + 1
      world.destinations.push({
        id,
        name,
        path: request.path,
        apps: [request.targetId],
        otherMark: false,
        scope: structuredClone(request.scope),
        there: idsOf(request.scope),
        exportedAt: report!.operation.endedAt ?? undefined,
      })
      world.changed()
      return id
    },
    async recogniseDestination(path) {
      const moved = world.destinations.find((destination) => destination.mountedAt === path)
      const found = moved ?? world.destinations.find((destination) => destination.path === path)
      const mark = (found: MockDestination) => {
        if (found.isTwin) return 'twin'
        if (found === moved) return 'remembered'
        if (found.blank) return 'set_up_again'
        return found.otherMark || found.noMark ? 'copy' : 'remembered'
      }
      return {
        found: found ? mark(found) : ('new' as const),
        destinationId: found?.id ?? null,
        name: found?.name ?? null,
      }
    },
    async moveDestinationHere(id, path) {
      const found = destinationOf(id)
      const other = world.destinations.find((one) => one.path === path && one.id !== id)
      if (other) fail('refused', `this place is remembered already, as ${other.name}`)
      // Nothing says which games an older card or a blank one has.
      if (found.otherMark || found.blank) found.there = []
      Object.assign(found, {
        path,
        otherMark: false,
        blank: false,
        mountedAt: undefined,
        isTwin: false,
      })
      world.changed()
      return []
    },
    async moveDestinationToExport(id, operationId) {
      const found = destinationOf(id)
      const report = world.reports.find(({ operation }) => operation.id === operationId)
      const request = report?.request ?? fail('refused', 'only an export has a card')
      if (request.path !== found.path) {
        fail('refused', `this export went elsewhere than ${found.name}`)
      }
      Object.assign(found, { otherMark: false, noMark: false, blank: false })
      world.changed()
    },
    async forgetDestination(id) {
      const found = destinationOf(id)
      world.destinations = world.destinations.filter((one) => one !== found)
      world.changed()
    },
    async addDestinationApp(id, operationId) {
      const found = destinationOf(id)
      const report = world.reports.find(({ operation }) => operation.id === operationId)
      const request = report?.request ?? fail('refused', 'only an export has an app')
      if (request.path !== found.path) {
        fail('refused', `this export went to another place than ${found.name}`)
      }
      if (found.otherMark) {
        const message = `The mark on this card differs from the one of ${found.name}'s last export.`
        fail('other_card', message, { destinationId: id, path: found.path })
      }
      if (found.apps.includes(request.targetId))
        fail('refused', `${found.name} has this app already`)
      found.apps.push(request.targetId)
      world.changed()
    },
    async exportFolders(targetId, path, chosen) {
      const target = targets.find((target) => target.id === targetId)
      const parts = Object.entries(partsOf[target?.product ?? ''] ?? {})
      return parts.map(([name, usual]): T.ExportFolder => {
        const part = name as T.LibraryPart
        const picked = chosen?.[part]
        const online = !picked || (driveOf(picked)?.online ?? true)
        return {
          part,
          path: picked ?? `${path}/${usual}`,
          isApart: Boolean(picked),
          freeBytes: picked && online ? freeAt(picked) : null,
          problem: online ? null : 'offline',
        }
      })
    },
    async exportTotal(request) {
      const ready = chosenFor(request).filter((game) => game.status === 'verified')
      const supported = mediaOf[targets.find(({ id }) => id === request.targetId)!.product]!
      const kinds = request.media.filter((kind) => supported.includes(kind))
      const media = ready.flatMap((game) => kinds.filter((kind) => game.media.includes(kind)))
      const bytes = media.reduce((sum, kind) => sum + mediaBytes(kind), total(ready))
      return { games: ready.length, bytes }
    },
    planExport: async (request) => plan(request),
    async planUpdate(id) {
      const destination = destinationOf(id)
      const { name, path, apps } = destination
      const card = cardOf(destination)
      if (card === 'other_mark' || card === 'other_drive') {
        const message = `The mark on this card differs from the one of ${name}'s last export.`
        fail('other_card', message, { destinationId: id, path })
      }
      if (card === 'no_mark') {
        fail('refused', `This card carries no mark that proves it is ${name}. Export to it once.`)
      }
      if (card === 'away') fail('refused', `${name} is not connected.`)
      await world.work('update', async (step) => step({ done: 1, total: 1 }))
      const one = (targetId: string): T.ExportRequest => ({
        path,
        targetId,
        scope: structuredClone(scopeOf(destination)),
        media: [...all],
        answers: [],
        acceptedRisks: [],
        update: { destination: id, remove: [] },
      })
      const [first, ...others] = apps.map(one)
      const request = { ...first!, apps: others }
      const back = destination.back ?? updateOf(destination, request).changesBack!
      const came = back.favourites + back.played + back.questions > 0
      // What came back is the last change, until the next one.
      if (came) [world.undo, world.backChange] = [null, ++world.fills]
      const changesBack = { ...back, change: came ? world.backChange : null }
      const answer = plan(request)
      const played = world.games[0]
      const save = played && { id: played.id, title: titleOf(played), system: played.system }
      return {
        ...answer,
        update: { ...answer.update!, changesBack, saves: backUp(world, id, name, save) },
        ...(others.length && { apps: others.map((other) => plan(other)) }),
      }
    },
    async plannedFiles(id, state, offset, limit) {
      const { plan, added, kept } = find(id)
      const file = (game: MockGame, reason: string | null = null): T.PlannedFile => ({
        path: `ROMs/${game.system}/${game.base}.${game.extension}`,
        state,
        bytes: game.bytes,
        title: titleOf(game),
        reason,
        bytesBefore: null,
      })
      const list = (path: string): T.PlannedFile => ({
        path,
        state,
        bytes: 4096,
        title: null,
        reason: null,
        bytesBefore: null,
      })
      const rows: Record<T.PlannedFileState, T.PlannedFile[]> = {
        new: added.map((game) => file(game)),
        identical: kept.map((game) => file(game)),
        updated: [{ ...list('ES-DE/gamelists/snes/gamelist.xml'), bytesBefore: 3072 }],
        excluded: world.games
          .filter((game) => game.status !== 'verified')
          .map((game) => file(game, 'Its file is not verified.')),
        conflicting: plan.conflicts.map((conflict) => ({
          ...list(conflict.path),
          title: conflict.title,
          reason: 'A different file is already there.',
        })),
      }
      return { total: rows[state].length, rows: rows[state].slice(offset, offset + limit) }
    },
    async warningGames(id, warningId) {
      const { added, kept } = find(id)
      const needing = new Set(gamesNeeding(world, warningId.replace('system-file:', '')))
      return [...added, ...kept].filter((game) => needing.has(game)).map((game) => game.id)
    },
    async startExport(id) {
      const { plan, added } = find(id)
      if (plan.outcome === 'blocked') fail('refused', 'This export is not ready yet.')
      const { request, target, conflicts, losses, files } = plan
      const operation = startOperation(
        world,
        {
          kind: 'export',
          place: request.path.split('/').at(-1)!,
          productName: target.name,
          games: plan.games,
          totalBytes: plan.bytes,
        },
        {
          firstLine: request.targetId === 'retroframe' ? onlyGames : null,
          root: request.path,
          folders: request.folders ?? {},
          gamesAdded: added.length,
          filesWritten: files.new,
          filesIdentical: files.identical,
          filesUpdated: files.updated,
          skipped: conflicts
            .filter((conflict) => conflict.answer === 'keep')
            .map((conflict) => ({ name: conflict.path, detail: 'Kept the file that was there.' })),
          renamed: [],
          losses,
          saves: null,
          steps: [`Open ${target.productName} again to refresh its list.`],
          help: ['Check the game folder that is set in the software.'],
          request: { ...request, answers: [], acceptedRisks: [], update: undefined },
          updated: request.update?.destination ?? null,
        },
        () => {
          const there = (installed[`${target.product} in ${request.path}`] ??= new Set())
          for (const game of added) there.add(game.base)
          // A card without a mark has one now, which its destination doesn't know yet.
          for (const one of world.destinations) {
            if (one.path === request.path && one.noMark) {
              Object.assign(one, { noMark: false, otherMark: true })
            }
          }
          const updated = world.destinations.find((one) => one.id === request.update?.destination)
          if (updated) {
            Object.assign(updated, { there: idsOf(request.scope), changed: [], back: undefined })
            updated.exportedAt = '2026-12-30T10:26:00Z'
          }
        },
      )
      // The games ticked in the review of an update go there next time, too.
      const updated = world.destinations.find((one) => one.id === request.update?.destination)
      if (updated) updated.scope = structuredClone(request.scope)
      return operation
    },
  }
}

function lossesFor(target: T.ExportTarget, games: MockGame[], media: T.ExportMedia[]): T.Loss[] {
  const losses: T.Loss[] = []
  const edited = games.filter((game) => 'title' in game.edits)
  const [first] = edited
  if (first && ['minui', 'folders', 'retroframe'].includes(target.product)) {
    losses.push({
      kind: 'edit',
      field: 'title',
      mediaKind: null,
      games: edited.length,
      example: { title: titleOf(first), vault: shown(first, 'title')!, destination: first.base },
      detail: null,
    })
  }
  for (const item of media) {
    if (item.supported || !item.files) continue
    const base = { kind: 'media', field: null, example: null, detail: null } as const
    losses.push({ ...base, mediaKind: item.kind, games: item.files })
  }
  return losses
}
