// Find artwork and details, against the invented vault. Nothing is asked online: each game's
// verdict follows from its id, unless a test sets `world.verdicts`.

import type { Api } from '../api'
import type * as T from '../types'
import { mediaKinds, shown, titleOf, type MockGame } from './games'
import { fail, wait, type World } from './world'

type FindApi = Pick<
  Api,
  | 'lookupSetup'
  | 'onlineSources'
  | 'answerOnlineSource'
  | 'startLookup'
  | 'lookupStatus'
  | 'stopLookup'
  | 'continueLookup'
  | 'lookupResults'
  | 'chooseFound'
  | 'undoLookup'
  | 'foundPictureUrl'
  | 'answerQuestions'
>

export interface MockLookup {
  request: T.LookupRequest
  state: 'running' | 'stopped' | 'finished' | 'undone'
  /** Whether it runs now. A `running` lookup that doesn't ran when the app closed. */
  running: boolean
  /** Games asked so far, in order. */
  asked: number
  thumbnails: boolean
  found: Map<number, T.FoundGame>
  /** The games before it, for Undo. */
  before: MockGame[]
  startedAt: string
}

const KINDS: T.FindKind[] = ['cover', 'screenshot', 'title_screen', 'logo']
const DETAILS: T.Field[] = ['genre', 'players', 'developer', 'publisher']
const SITE = 'libretro-thumbnails'
/** Found pictures are added files with their own range of ids. */
const FOUND = 2e9

const thumbnails: Omit<T.OnlineSource, 'allowed' | 'example' | 'waitsUntil'> = {
  id: SITE,
  name: 'libretro thumbnails',
  sends: ['game-names', 'consoles', 'app'],
  licence:
    'No licence stated. The pictures are scans of covers and screens, whose copyright stays with their owners.',
}

export function findApi(world: World, answer: Api['answerQuestions']): FindApi {
  const source = (example: string | null = null): T.OnlineSource => ({
    ...thumbnails,
    allowed: world.thumbnailsAllowed,
    example,
    waitsUntil: world.siteWait,
  })

  function lacks(game: MockGame): T.FindKind[] {
    const has = mediaKinds(game)
    const missing: T.FindKind[] = KINDS.filter((kind) => !has.includes(kind as T.MediaType))
    if (DETAILS.some((field) => shown(game, field) === null)) missing.push('details')
    return missing
  }

  const verdictOf = (game: MockGame): T.Verdict =>
    world.verdicts[game.id] ??
    (game.id % 10 === 3
      ? 'same_name'
      : game.id % 10 === 7
        ? 'title_only'
        : game.id % 13 === 0
          ? 'nothing'
          : 'same_file')

  function update(id: number, change: (game: MockGame) => MockGame) {
    world.games = world.games.map((game) => (game.id === id ? change(game) : game))
  }

  function placePicture(gameId: number, picture: T.FoundPicture, take: T.FoundPicture['placed']) {
    const media: T.MediaFile = {
      id: picture.fileId!,
      fileId: picture.fileId!,
      kind: picture.kind,
      name: picture.id.split('/').at(-1)!,
      bytes: 120_000,
      main: false,
      status: 'verified',
      region: null,
      language: null,
      disc: null,
      source: 'libretro thumbnails',
    }
    update(gameId, (game) => {
      const added = (game.added ?? []).filter((file) => file.id !== media.id)
      const main = { ...game.main }
      if (main[picture.kind] === media.id) delete main[picture.kind]
      if (take === 'main' && picture.beside) main[picture.kind] = media.id
      if (take === 'out' || take === 'refused') return { ...game, added, main }
      return { ...game, added: [...added, media], main }
    })
    picture.placed = take
  }

  /** What the sites find for one game, carried out as the engine does. */
  function look(game: MockGame, lookup: MockLookup): T.FoundGame {
    const { request } = lookup
    const verdict = verdictOf(game)
    const sure = verdict === 'same_file'
    const has = mediaKinds(game)
    const found: T.FoundGame = {
      id: game.id,
      title: titleOf(game),
      system: game.system,
      region: game.region,
      verdict,
      answer: null,
      questions: [],
      file: `${game.base}.${game.extension}`,
      fields: [],
      pictures: [],
      credits: [],
    }
    if (lookup.thumbnails && !['nothing', 'known'].includes(verdict)) {
      for (const kind of request.kinds) {
        const beside = has.includes(kind)
        if (beside && (kind !== 'cover' || !sure)) continue
        const how = verdict as T.FoundPicture['how']
        const picture: T.FoundPicture = {
          id: `Console/${kind}/${game.base}.png`,
          kind,
          how,
          site: SITE,
          placed: 'waiting',
          beside,
          fileId: FOUND + game.id * 10 + KINDS.indexOf(kind as T.FindKind),
          question: sure ? null : 50_000 + game.id,
          yours: beside ? game.id * 10 : null,
          chosen: game.main?.[kind] !== undefined,
        }
        found.pictures.push(picture)
        if (sure) placePicture(game.id, picture, beside ? 'beside' : 'main')
        else found.questions = [50_000 + game.id]
      }
    }
    if (request.details && (sure || verdict === 'known')) {
      for (const field of DETAILS.filter((field) => shown(game, field) === null)) {
        const value = { genre: 'Action', players: '1-2', developer: 'Invented Studio' }[
          field as string
        ]
        if (!value) continue
        found.fields.push({
          field,
          mine: null,
          found: value,
          edited: false,
          gap: true,
          taken: true,
          by: 'libretro-database',
        })
        update(game.id, (game) => ({ ...game, original: { ...game.original, [field]: value } }))
      }
      // The database names the game as the source did. Only an edit differs.
      const edited = game.edits.title
      if (edited && game.original.title && edited !== game.original.title) {
        found.fields.push({
          field: 'title',
          mine: edited,
          found: game.original.title,
          edited: true,
          gap: false,
          taken: false,
          by: 'no-intro',
        })
      }
    }
    const what = [
      ...found.fields.filter((field) => field.taken).map((field) => field.field as string),
      ...found.pictures.map((picture) => picture.kind as string),
    ]
    if (what.length) {
      found.credits.push({
        site: found.pictures.length ? SITE : 'databases',
        by: found.fields.map((field) => field.by),
        what,
        id: found.pictures[0]?.id ?? null,
        at: lookup.startedAt,
        licence: found.pictures.length ? thumbnails.licence : null,
      })
    }
    return found
  }

  function status(): T.LookupStatus | null {
    const lookup = world.lookup
    if (!lookup) return null
    const { request } = lookup
    const total = request.games.length
    const sites: T.SiteProgress[] = []
    if (request.details)
      sites.push({ id: 'databases', asked: lookup.asked, total, waitsUntil: null })
    if (lookup.thumbnails) {
      sites.push({ id: SITE, asked: lookup.asked, total, waitsUntil: world.siteWait })
    }
    const verdicts = [...lookup.found.values()].map((found) => found.verdict)
    const count = (wanted: T.Verdict[]) => verdicts.filter((v) => wanted.includes(v)).length
    const state =
      lookup.state === 'running'
        ? !lookup.running
          ? 'closed'
          : world.siteWait
            ? 'waiting'
            : 'running'
        : lookup.state
    return {
      state,
      scope: request.scope,
      games: total,
      kinds: request.kinds,
      details: request.details,
      startedAt: lookup.startedAt,
      sites,
      sameFile: count(['same_file']),
      toCheck: count(['same_name', 'title_only']),
      nothing: count(['nothing']),
      recognising: state === 'running' && request.details && world.recognising,
      open: [...lookup.found.values()].filter((found) => found.questions.length && !found.answer)
        .length,
      error: null,
    }
  }

  const send = () => {
    const now = status()
    if (now) world.emit('lookup', now)
  }

  async function go(lookup: MockLookup) {
    lookup.running = true
    lookup.state = 'running'
    send()
    while (lookup.asked < lookup.request.games.length) {
      await wait(world.tick)
      if (world.lookup !== lookup || !lookup.running) return
      // A site that asked to wait is left alone until then.
      if (world.siteWait) {
        send()
        continue
      }
      const game = world.games.find((one) => one.id === lookup.request.games[lookup.asked])
      if (game) lookup.found.set(game.id, look(game, lookup))
      lookup.asked++
      world.changed()
      send()
    }
    lookup.running = false
    lookup.state = 'finished'
    send()
  }

  const current = () =>
    world.lookup && world.lookup.state !== 'undone'
      ? world.lookup
      : fail('refused', 'This lookup can no longer be changed.')

  return {
    async lookupSetup(gameIds) {
      const games = world.some(gameIds).map((game) => ({
        id: game.id,
        title: titleOf(game),
        system: game.system,
        lacks: lacks(game),
      }))
      const kinds: T.FindKind[] = [...KINDS, 'details']
      const first = games[0]
      return {
        games,
        missing: kinds.map((kind) => [kind, games.filter((g) => g.lacks.includes(kind)).length]),
        sites: [
          source(
            first
              ? `https://thumbnails.libretro.com/${first.system}/Named_Boxarts/${first.title}.png`
              : null,
          ),
        ],
        databases: world.gameDatabase,
      }
    },
    onlineSources: async () => [source()],
    async answerOnlineSource(site, allow) {
      if (site !== SITE) fail('refused', 'The app asks no such site.')
      world.thumbnailsAllowed = allow
    },
    async startLookup(request) {
      if (!request.games.length || (!request.kinds.length && !request.details)) {
        fail('refused', 'Choose games and what to look for.')
      }
      if (world.lookup) world.lookup.running = false
      const lookup: MockLookup = {
        request: { ...request, details: request.details && world.gameDatabase },
        state: 'running',
        running: true,
        asked: 0,
        thumbnails: world.thumbnailsAllowed === true && request.kinds.length > 0,
        found: new Map(),
        before: world.games,
        startedAt: '2026-12-31T10:00:00Z',
      }
      world.lookup = lookup
      void go(lookup)
      return status()!
    },
    lookupStatus: async () => status(),
    async stopLookup() {
      const lookup = world.lookup
      if (!lookup || lookup.state !== 'running') return
      lookup.running = false
      lookup.state = 'stopped'
      send()
    },
    async continueLookup() {
      const lookup = world.lookup
      if (!lookup || !['running', 'stopped'].includes(lookup.state)) {
        return fail('refused', 'This lookup has ended.')
      }
      void go(lookup)
      return status()!
    },
    async lookupResults() {
      const lookup = world.lookup
      if (!lookup) return []
      return lookup.request.games.map((id) => {
        const game = world.game(id)
        const found = lookup.found.get(id)
        // Copies, as the app's answers are.
        if (found) return structuredClone({ ...found, title: titleOf(game) })
        const queued: T.FoundGame = {
          id,
          title: titleOf(game),
          system: game.system,
          region: game.region,
          verdict: 'queued',
          answer: null,
          questions: [],
          file: `${game.base}.${game.extension}`,
          fields: [],
          pictures: [],
          credits: [],
        }
        return queued
      })
    },
    async chooseFound(gameId, choice) {
      const found = current().found.get(gameId) ?? fail('invalid', 'Nothing was found for it.')
      if (choice.about === 'picture') {
        const picture = found.pictures.find((one) => one.id === choice.id)
        if (picture) placePicture(gameId, picture, choice.take === 'leave' ? 'out' : choice.take)
      } else {
        const value = found.fields.find((one) => one.field === choice.field)
        if (value && value.taken !== choice.take) {
          value.taken = choice.take
          const shownValue = choice.take ? value.found : value.mine
          update(gameId, (game) =>
            value.gap
              ? { ...game, original: { ...game.original, [value.field]: shownValue ?? undefined } }
              : { ...game, edits: { ...game.edits, [value.field]: shownValue } },
          )
        }
      }
      world.changed()
      send()
    },
    async undoLookup() {
      const lookup = current()
      lookup.running = false
      lookup.state = 'undone'
      world.games = lookup.before
      world.changed()
      send()
    },
    foundPictureUrl: (questionId) => `data:image/svg+xml,found-${questionId}`,
    async answerQuestions(ids, reply, gameId) {
      const found = [...(world.lookup?.found.values() ?? [])].filter((one) =>
        one.questions.some((id) => ids.includes(id)),
      )
      if (!found.length) return answer(ids, reply, gameId)
      for (const one of found) {
        one.answer = reply === 'accept' ? 'yes' : 'no'
        for (const picture of one.pictures) {
          placePicture(
            one.id,
            picture,
            reply === 'accept' ? (picture.beside ? 'beside' : 'main') : 'refused',
          )
        }
      }
      world.changed()
      send()
    },
  }
}
