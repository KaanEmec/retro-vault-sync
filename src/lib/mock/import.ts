import type { Api } from '../api'
import type * as T from '../types'
import { art } from './art'
import {
  bit,
  collectionAt,
  DETAILS,
  keyOf,
  KINDS,
  MEDIA,
  rnd,
  type Collection,
  type SourceGame,
} from './collections'
import { MB, mediaKinds, shown, type MockGame } from './games'
import { mediaId } from './library'
import { startOperation } from './operations'
import { fail, mediaBytes, reference, systemName, VAULT_PATH, vaultAt, type World } from './world'

type ImportApi = Pick<
  Api,
  | 'scanSource'
  | 'skyscraperCache'
  | 'planImport'
  | 'startImport'
  | 'chooseArcadeList'
  | 'importGames'
  | 'importMatches'
  | 'importQuestions'
  | 'sourcePictureUrl'
  | 'undoImportPreview'
  | 'undoImport'
>

const sizes: Record<string, number> = { psx: 330, gba: 8, snes: 2, megadrive: 1, gb: 0.5 }
/** Pictures of the collection are numbered by game and kind. */
const PICTURES = 32
const hex = (seed: number) => rnd(seed, 1).toString(16).padStart(8, '0').toUpperCase()

/** The usual answers, before the person has chosen anything. */
export const usualChoices = (groups: T.ImportGroupChoice[]): T.ImportChoices => ({
  groups,
  includeVideos: true,
  newVaultPath: null,
  route: 'everything',
  picked: null,
  leftOut: [],
  rule: 'fill',
  kinds: {},
  matched: {},
  notSame: {},
  answers: [],
  rest: {},
  limit: null,
  artwork: {},
  keepUnmatched: false,
})

/** How a game of the collection stands to the vault. */
interface Look {
  status: T.ImportGame['status']
  vault: MockGame | null
  verdict: T.MatchVerdict | null
}

/** Kinds that a game of the vault lacks, has otherwise, and has as the person's own edit. */
interface Facts {
  gap: number
  diff: number
  edit: number
}

export function importApi(world: World): ImportApi {
  let request: T.ScanRequest = { path: '', mediaPath: null }
  let collection: Collection = collectionAt('', false)
  /** The vault before each import, for undo. */
  const before = new Map<number, MockGame[]>()
  /** System files and settings that an import added, which Undo leaves. */
  const stays = new Map<number, number>()

  const gameBytes = (game: SourceGame, system: string) => game.bytes ?? (sizes[system] ?? 4) * MB
  const systemOf = (choices: T.ImportChoices, game: SourceGame): string | null => {
    const choice = choices.groups.find((group) => group.id === game.group)
    if (choice) return choice.included ? choice.system : null
    return collection.groups.find((group) => group.id === game.group)!.system
  }

  /** Without the game database a match by name is never right or wrong. */
  function judged(verdict: T.MatchVerdict, game: SourceGame, vault: MockGame): T.MatchVerdict {
    if (world.gameDatabase || (verdict !== 'another_edition' && verdict !== 'different_game')) {
      return verdict
    }
    return game.base === vault.base ? 'same_full_name' : 'title_only'
  }

  const vaultFiles = () =>
    new Map(world.games.map((game) => [`${game.system}/${game.base}.${game.extension}`, game]))

  function look(game: SourceGame, system: string | null, files: Map<string, MockGame>): Look {
    if (game.match) {
      const vault = world.games.find((other) => other.id === game.match!.vault) ?? null
      if (!vault) return { status: 'new', vault: null, verdict: null }
      const verdict = judged(game.match.verdict, game, vault)
      const familiar = verdict !== 'different_game' && verdict !== 'other_system'
      return { status: familiar ? 'familiar' : 'new', vault, verdict }
    }
    const vault = files.get(`${system}/${game.base}.${game.extension}`) ?? null
    return { status: vault ? 'in_vault' : 'new', vault, verdict: null }
  }

  function facts(game: SourceGame, vault: MockGame, edition: boolean): Facts {
    const out = { gap: 0, diff: 0, edit: 0 }
    const media = mediaKinds(vault)
    KINDS.forEach((kind, k) => {
      if (!(game.has & (1 << k))) return
      // Another edition gives only its media and description.
      if (edition && k >= MEDIA.length && kind !== 'description') return
      const there =
        k < MEDIA.length ? media.includes(kind as T.MediaType) : shown(vault, kind as T.Field)
      if (!there) out.gap |= 1 << k
      else if (rnd(game.id * 43 + vault.id, k + 60) % 100 < (kind === 'title' ? 9 : 45)) {
        out.diff |= 1 << k
        if (kind in vault.edits) out.edit |= 1 << k
      }
    })
    return out
  }

  function inLimit(choices: T.ImportChoices, system: string | null, found: Look) {
    const limit = choices.limit
    if (!limit) return true
    if ('system' in limit) return system === limit.system
    return found.vault !== null && limit.games.includes(found.vault.id)
  }

  /** Every game of the collection within the limit, with what the choices make of it. */
  function* walk(choices: T.ImportChoices) {
    const files = vaultFiles()
    const picked = choices.picked && new Set(choices.picked)
    for (const game of collection.games) {
      const system = systemOf(choices, game)
      const found = look(game, system, files)
      if (!inLimit(choices, system, found)) continue
      const key = keyOf(game)
      const wanted = !picked || picked.has(key)
      const accepted =
        found.status === 'in_vault' ||
        (found.status === 'familiar' && choices.matched[key] === found.vault!.id)
      const undecided = found.status === 'familiar' && !accepted && !(key in choices.notSame)
      yield { game, key, system, found, wanted, accepted, undecided }
    }
  }

  const ruleOf = (choices: T.ImportChoices, kind: T.ImportKind): T.KindRule =>
    choices.rule === 'per_kind' ? (choices.kinds[kind] ?? 'fill') : choices.rule
  const takes = (choices: T.ImportChoices, kind: T.ImportKind) =>
    !(kind === 'video' && !choices.includeVideos) && ruleOf(choices, kind) !== 'skip'

  function answerOf(choices: T.ImportChoices, game: string, kind: T.ImportKind, edited: boolean) {
    const given = choices.answers.find((answer) => answer.game === game && answer.kind === kind)
    return given?.answer ?? (edited ? undefined : choices.rest[kind])
  }

  function plan(choices: T.ImportChoices): T.ImportPlan {
    const vaultPath =
      choices.newVaultPath ?? (world.vault.state === 'open' ? world.vault.vault.path : '')
    const freeBytes = vaultPath.includes('USB') ? 4 * MB : 2048 * 1024 * MB
    const media = new Map<T.MediaType, { files: number; bytes: number }>()
    const copy = (kind: T.MediaType) => {
      const total = media.get(kind) ?? { files: 0, bytes: 0 }
      media.set(kind, { files: total.files + 1, bytes: total.bytes + mediaBytes(kind) })
      count(kind).planned++
      count(kind).bytes += mediaBytes(kind)
    }
    const kinds = new Map<T.ImportKind, T.KindPlan>()
    const count = (kind: T.ImportKind) => {
      const none = { differ: 0, planned: 0, bytes: 0, replaced: 0 }
      const found = kinds.get(kind) ?? { kind, ...none, kept: 0, questions: 0, unanswered: 0 }
      kinds.set(kind, found)
      return found
    }
    const n = {
      newGames: 0,
      existingGames: 0,
      leftOutGames: 0,
      gameBytes: 0,
      filledDetails: 0,
      replaced: 0,
      editsKept: 0,
      questions: 0,
      unanswered: 0,
      familiar: 0,
      notInVault: 0,
    }
    const along = new Set<string>()
    const taken = new Set<number>()
    let question = false
    const groups = new Map<
      string,
      { games: number; chosen: number; existing: number; bytes: number }
    >()

    for (const { game, key, system, found, wanted, accepted, undecided } of walk(choices)) {
      const group = groups.get(game.group) ?? { games: 0, chosen: 0, existing: 0, bytes: 0 }
      groups.set(game.group, group)
      group.games++
      if (wanted) {
        group.chosen++
        taken.add(game.id)
      }
      group.bytes += gameBytes(game, system ?? 'snes')
      if (accepted) group.existing++
      KINDS.forEach((kind, k) => {
        if (game.has & (1 << k)) count(kind)
      })
      if (system === null) {
        const choice = choices.groups.find((one) => one.id === game.group)
        if (choice?.included !== false && wanted && choices.route !== 'media') question = true
        else n.leftOutGames++
        continue
      }
      if (wanted && undecided) n.familiar++
      if (!accepted) {
        if (choices.route === 'media' || collection.noGameFiles) {
          if (found.status === 'new') n.notInVault++
          continue
        }
        if (!wanted) continue
        n.newGames++
        n.gameBytes += gameBytes(game, system)
        // An arcade set may need its parent and the arcade BIOS.
        if (system === 'arcade' && game.id % 3 === 0) {
          along.add('Arcade BIOS')
          along.add(`${game.title} (World)`)
        }
        KINDS.forEach((kind, k) => {
          if (!(game.has & (1 << k)) || !takes(choices, kind)) return
          if (k < MEDIA.length) copy(kind as T.MediaType)
          else count(kind).planned++
        })
        continue
      }
      if (!wanted) continue
      n.existingGames++
      const known = facts(game, found.vault!, found.verdict === 'another_edition')
      KINDS.forEach((kind, k) => {
        const picture = k < MEDIA.length
        const own = count(kind)
        if (known.diff & (1 << k)) own.differ++
        if (!takes(choices, kind)) return
        const bring = () => (picture ? copy(kind as T.MediaType) : void own.planned++)
        const replace = () => {
          n.replaced++
          own.replaced++
          bring()
        }
        if (known.gap & (1 << k)) {
          if (!picture) n.filledDetails++
          bring()
          return
        }
        if (!(known.diff & (1 << k))) return
        const edited = (known.edit & (1 << k)) !== 0
        const rule = ruleOf(choices, kind)
        if (rule === 'ask') {
          n.questions++
          own.questions++
          const answer = answerOf(choices, key, kind, edited)
          if (!answer) {
            n.unanswered++
            own.unanswered++
          } else if (answer === 'new') replace()
          else if (answer === 'both') bring()
        } else if (rule === 'overwrite') {
          if (!edited) return replace()
          n.editsKept++
          own.kept++
          // The chosen picture stays the main one, and the new one comes in beside it.
          if (picture) bring()
        } else if (rule === 'beside' && picture) bring()
      })
    }

    const totals = [...media].map(([kind, total]) => ({ kind, ...total }))
    // Half the saves are states of 4 KB, the others battery saves of 8 KB.
    const states = Math.floor(collection.saves / 2)
    const statesLeft = choices.leaveStates ? states : 0
    const saveBytes = (collection.saves - states) * 8192 + (states - statesLeft) * 4096
    const unmatched =
      choices.route === 'everything' && !choices.limit
        ? collection.unmatched
        : { files: 0, bytes: 0 }
    const keptBytes = choices.keepUnmatched ? unmatched.bytes : 0
    const pictureBytes = totals.reduce((sum, item) => sum + item.bytes, keptBytes)
    const neededBytes = n.gameBytes + pictureBytes + saveBytes
    // Only the copy finds out whether a save changed.
    const saves = choices.picked?.length === 0 ? 0 : collection.saves
    const work = n.newGames + totals.length + n.filledDetails + n.replaced + n.questions + saves
    const blockers: T.ImportBlocker[] = []
    if (question) blockers.push('question')
    else if (!work) blockers.push('nothing_new')
    if (!vaultPath) blockers.push('no_vault')
    if (neededBytes > freeBytes) blockers.push('space')
    if (world.lastOperation?.state === 'running') blockers.push('busy')
    const name = request.path.split('/').at(-1)!

    return {
      scanId: `scan-${request.path}`,
      source: { path: request.path, ...collection.source },
      choices,
      groups: collection.groups.map((group) => {
        const choice = choices.groups.find((one) => one.id === group.id)
        const system = choice ? choice.system : group.system
        const found = groups.get(group.id) ?? { games: 0, chosen: 0, existing: 0, bytes: 0 }
        const included = choice?.included ?? true
        const examples = collection.games.filter((game) => game.group === group.id).slice(0, 3)
        return {
          ...group,
          name: system ? systemName(system) : group.folder,
          system,
          included,
          games: found.games,
          chosen: found.chosen,
          question: !system && included && found.chosen > 0 && choices.route !== 'media',
          existingGames: found.existing,
          // The size isn't known before the question is answered.
          bytes: system ? found.bytes : 0,
          examples: examples.map((game) => `${game.base}.${game.extension}`),
        }
      }),
      newGames: n.newGames,
      existingGames: n.existingGames,
      leftOutGames: n.leftOutGames,
      restoredFiles: 0,
      media: totals,
      artwork: [],
      unmatched,
      systemFiles: [],
      settings: collection.settings,
      excluded: collection.excluded,
      saves: collection.saves
        ? {
            files: collection.saves,
            place: name,
            inVault: 0,
            states,
            statesLeft,
            bytes: saveBytes,
            leftOut: [],
          }
        : null,
      vaultPath,
      neededBytes,
      freeBytes,
      gameDatabase: world.gameDatabase,
      arcadeList: collection.groups.some((group) => group.id === 'arcade')
        ? world.arcadeList
        : null,
      blockers,
      filledDetails: n.filledDetails,
      replaced: n.replaced,
      editsKept: n.editsKept,
      questions: n.questions,
      unanswered: n.unanswered,
      familiarGames: n.familiar,
      notInVault: n.notInVault,
      along: [...along],
      lists: collection.lists.map((list) => ({
        id: list.id,
        name: list.name,
        games: list.games.length,
        chosen: list.games.filter((id) => taken.has(id)).length,
      })),
      kinds: [...kinds.values()],
    }
  }

  return {
    async scanSource(next) {
      const name = next.path.split('/').at(-1)!
      if (next.path === VAULT_PATH) fail('source_in_vault', 'This is the open vault.')
      if (name.startsWith('Private')) fail('source_unreadable', `${next.path} can't be read.`)
      if (name === 'Moved' && !next.folders) {
        const folder = {
          holds: 'artwork',
          configured: '/card/media',
          suggestion: null,
          linkTo: null,
          games: null,
        } as const
        throw { kind: 'source_folder_missing', message: 'Not here.', folder } satisfies T.ApiError
      }
      if ((name === 'Drive away' || name === 'Games moved') && !next.folders) {
        const folder = {
          holds: 'games',
          configured: 'E:\\',
          suggestion: null,
          linkTo: null,
          // The settings of ES-DE name one folder for all games, so nothing is left without it.
          games: name === 'Drive away' ? 124 : null,
        } as const
        throw { kind: 'source_folder_missing', message: 'Not here.', folder } satisfies T.ApiError
      }
      if (name === 'RetroArch' && !next.folders) {
        const folder = {
          holds: 'games',
          configured: 'D:\\Games',
          suggestion: 'D:\\Games',
          linkTo: 'E:\\Collection\\Games',
          games: 31,
        } as const
        throw { kind: 'source_folder_missing', message: 'Not chosen.', folder } satisfies T.ApiError
      }
      const found = collectionAt(next.path, next.mediaPath !== null, next.library?.product)
      const systems = found.groups.map((group) => group.system)
      const steps = Math.min(4, found.games.length)
      await world.work('scan', async (step) => {
        for (let done = 0; done <= steps; done++) {
          const games = Math.round((found.games.length * done) / steps)
          const seen = Math.ceil((systems.length * done) / steps)
          const game = found.games[Math.max(0, games - 1)]!
          await step({
            done,
            total: 0,
            current: `${game.group}/${game.title}`,
            systems: seen,
            games,
            system: systems[Math.max(0, seen - 1)] ?? null,
          })
        }
      })
      if (name.startsWith('Empty')) fail('source_empty', `${next.path} has no games.`)
      request = next
      collection = found
      return plan(
        usualChoices(
          found.groups.map((group) => ({ id: group.id, system: group.system, included: true })),
        ),
      )
    },
    skyscraperCache: async () => world.skyscraperCache,
    planImport: async (_scanId, choices) => plan(choices),
    async importGames(_scanId, groups) {
      const files = vaultFiles()
      const byId = new Map(collection.games.map((game) => [game.id, game]))
      return {
        games: collection.games.map((game) => {
          const group = collection.groups.find((one) => one.id === game.group)!
          const system = groups.find((one) => one.id === game.group)?.system ?? null
          const found = look(game, system, files)
          return {
            id: keyOf(game),
            group: game.group,
            title: game.title,
            region: game.region,
            file: `${game.base}.${game.extension}`,
            bytes: gameBytes(game, group.system ?? group.suggestion ?? 'snes'),
            status: found.status,
            vaultGame: found.vault?.id ?? null,
          }
        }),
        lists: collection.lists.map((list) => ({
          ...list,
          games: list.games.map((id) => keyOf(byId.get(id)!)),
        })),
        noGameFiles: collection.noGameFiles,
      }
    },
    async importMatches(_scanId, groups) {
      const files = vaultFiles()
      const matches: T.ImportMatch[] = []
      for (const game of collection.games) {
        const system = groups.find((one) => one.id === game.group)?.system
        if (!system) continue
        const found = look(game, system, files)
        if (!found.verdict || !found.vault) continue
        const vault = found.vault
        const known = world.gameDatabase ? game.match!.known : undefined
        const listed = collection.noGameFiles
        matches.push({
          game: keyOf(game),
          vaultGame: reference(vault),
          verdict: found.verdict,
          ours: {
            system: vault.system,
            region: vault.region,
            file: `${vault.base}.${vault.extension}`,
            bytes: vault.bytes,
            checksum: hex(vault.id),
            known: known?.[0] ?? null,
            cover: vault.media.includes('cover') ? mediaId(vault.id, 'cover') : null,
          },
          theirs: {
            system: game.group,
            region: game.region,
            file: listed ? null : `${game.base}.${game.extension}`,
            bytes: listed ? null : (game.bytes ?? MB),
            checksum: hex(1000 + game.id),
            known: known?.[1] ?? null,
            cover: game.has & bit('cover') ? game.id * PICTURES : null,
          },
        })
      }
      return matches
    },
    async importQuestions(_scanId, choices) {
      const questions: T.ImportQuestion[] = []
      for (const { game, key, found, wanted, accepted } of walk(choices)) {
        if (!accepted || !wanted) continue
        const vault = found.vault!
        const known = facts(game, vault, found.verdict === 'another_edition')
        KINDS.forEach((kind, k) => {
          if (!(known.diff & (1 << k)) || !takes(choices, kind)) return
          if (ruleOf(choices, kind) !== 'ask') return
          const picture = k < MEDIA.length
          const field = kind as T.Field
          questions.push({
            game: key,
            vaultGame: reference(vault),
            kind,
            mine: picture
              ? { text: null, picture: mediaId(vault.id, kind as T.MediaType) }
              : { text: shown(vault, field), picture: null },
            theirs: picture
              ? { text: null, picture: game.id * PICTURES + k }
              : { text: theirText(game, field), picture: null },
            edited: (known.edit & (1 << k)) !== 0,
          })
        })
      }
      return questions
    },
    sourcePictureUrl(_scanId, picture) {
      const game = collection.games[Math.floor(picture / PICTURES)]
      return art(picture + 3, game?.title ?? '', picture % PICTURES === 0)
    },
    async startImport(_scanId, choices) {
      const ready = plan(choices)
      if (ready.blockers.length) fail('refused', 'This import is not ready yet.')
      if (choices.newVaultPath) {
        world.games = []
        world.vault = { state: 'open', vault: vaultAt(choices.newVaultPath) }
        world.emit('vault', world.vault)
      }
      const added: MockGame[] = []
      const updated = new Map<number, T.MediaType[]>()
      const systems = new Set<string>()
      let id = Math.max(500, ...world.games.map((game) => game.id))
      for (const { game, system, found, wanted, accepted } of walk(choices)) {
        if (!system || !wanted) continue
        const brought = MEDIA.filter((kind, k) => game.has & (1 << k) && takes(choices, kind))
        if (accepted) {
          const known = facts(game, found.vault!, found.verdict === 'another_edition')
          const gaps = brought.filter((kind) => known.gap & bit(kind))
          if (gaps.length) updated.set(found.vault!.id, gaps)
          systems.add(system)
        } else if (choices.route !== 'media' && !collection.noGameFiles) {
          systems.add(system)
          added.push({
            id: ++id,
            system,
            base: game.base,
            extension: game.extension,
            bytes: gameBytes(game, system),
            region: game.region ?? 'Unknown',
            status: 'verified',
            missingDisc: null,
            media: brought,
            original: {
              title: game.title,
              ...(game.region && { region: game.region }),
              genre: 'Adventure',
              release_date: '1994',
              players: '1',
            },
            edits: {},
            tags: [],
            favorite: false,
            importId: 0,
          })
        }
      }
      const previous = world.games
      const operation = startOperation(
        world,
        {
          kind: 'import',
          place: ready.source.path.split('/').at(-1)!,
          productName: ready.source.productName,
          games: ready.newGames,
          totalBytes: ready.neededBytes,
          systems: [...systems],
        },
        {
          firstLine: null,
          root: ready.vaultPath,
          folders: {},
          gamesAdded: ready.newGames,
          filesWritten: added.reduce((sum, game) => sum + 1 + game.media.length, 0),
          filesIdentical: ready.existingGames,
          filesUpdated: 0,
          skipped: [],
          renamed: [],
          losses: [],
          saves: ready.saves && {
            ...ready.saves,
            inVault: ready.saves.files - ready.saves.statesLeft,
          },
          steps: [],
          help: [],
          request: null,
          gamesUpdated: updated.size,
          filledDetails: ready.filledDetails,
          replaced: ready.replaced,
          later: ready.unanswered + (choices.route === 'media' ? ready.familiarGames : 0),
          artworkLeftOut: choices.keepUnmatched ? 0 : ready.unmatched.files,
          undo: 'possible',
        },
        () => {
          const importId = operation.id
          world.games = [
            ...world.games.map((game) =>
              updated.has(game.id)
                ? { ...game, media: [...game.media, ...updated.get(game.id)!] }
                : game,
            ),
            ...added.map((game) => ({ ...game, importId })),
          ]
        },
      )
      before.set(operation.id, previous)
      const bringsSystemFiles = choices.route !== 'media' && !choices.limit
      stays.set(operation.id, bringsSystemFiles ? ready.settings.length : 0)
      // Only the last import can be undone.
      for (const report of world.reports.slice(1)) {
        if (report.operation.kind === 'import' && report.undo === 'possible') report.undo = null
      }
      return operation
    },
    async undoImportPreview(operationId) {
      const report = world.reports.find((one) => one.operation.id === operationId)
      if (report?.undo !== 'possible') fail('refused', 'This import can no longer be undone.')
      const edited = world.games.filter(
        (game) => game.importId === operationId && Object.keys(game.edits).length,
      )
      return {
        operation: operationId,
        gamesAdded: report.gamesAdded,
        gamesChanged: report.gamesUpdated,
        editedSince: edited.map((game) => reference(game).title),
        editedGames: edited.map((game) => game.id),
        leftWithout: [],
        systemFilesStay: stays.get(operationId) ?? 0,
      }
    },
    async undoImport(preview) {
      const operationId = preview.operation
      const report = world.reports.find((one) => one.operation.id === operationId)
      const old = before.get(operationId)
      if (report?.undo !== 'possible' || !old)
        fail('refused', 'This import can no longer be undone.')
      const edited = world.games.filter(
        (game) => game.importId === operationId && Object.keys(game.edits).length,
      )
      if (edited.some((game) => !preview.editedGames.includes(game.id)))
        fail('refused', 'Games were edited since Undo was shown. Look at it again.')
      world.games = old
      report.undo = 'undone'
      world.changed()
    },
    async chooseArcadeList(path) {
      if (path && !path.endsWith('.dat')) fail('invalid', `${path} is not a list of arcade sets.`)
      world.arcadeList = { path, readable: path !== null }
      if (world.vault.state === 'open') world.changed()
    },
  }
}

/** The collection's own text for a detail. */
function theirText(game: SourceGame, field: T.Field): string {
  const i = rnd(game.id, DETAILS.indexOf(field)) % 5
  const values: Partial<Record<T.Field, string>> = {
    title: `${game.title}: The Game`,
    description: `A long walk through ${game.title.toLowerCase()} country, with a hidden garden behind every gate.`,
    genre: ['Adventure', 'Puzzle', 'Racing', 'Platformer', 'Strategy'][i],
    series: ['Garden Tales', 'Quiet Roads', 'Tin Toys', 'Harbour', 'Lanterns'][i],
    developer: ['Vertex Works', 'Northstar Studio', 'Atlas Soft', 'Nimbus', 'Signal House'][i],
    publisher: ['Skyline', 'Maple Soft', 'Arcadia', 'Orion Games', 'Lotus'][i],
    players: ['1', '1-2', '1-4', '2', '1-8'][i],
    release_date: String(1989 + (rnd(game.id, 3) % 9)),
    rating: ['3 of 5', '4 of 5', '5 of 5', '2 of 5', '3.5 of 5'][i],
    favorite: 'Yes',
  }
  return values[field] ?? ''
}
