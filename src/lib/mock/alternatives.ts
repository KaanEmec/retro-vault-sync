// A game's alternatives: each picture kind and detail of an invented game has its library's own
// one in use and a Skyscraper cache's beside it.

import type { Api } from '../api'
import type * as T from '../types'
import { shown, titleOf } from './games'
import { fail, type World } from './world'

type AlternativesApi = Pick<
  Api,
  | 'alternatives'
  | 'valueCounts'
  | 'chooseAlternative'
  | 'removeAlternative'
  | 'undoAlternative'
  | 'choiceOptions'
  | 'previewChoice'
  | 'applyChoice'
>

const CARD = 'OLD CARD · ES-DE'
const CACHE = 'skyscraper · Skyscraper cache'
const SOURCES: T.ChoiceOption[] = [
  { among: { source: 1 }, name: CARD },
  { among: { source: 2 }, name: CACHE },
]

export function alternativesApi(world: World): AlternativesApi {
  /** By `<game>:<kind>`, made on first use. */
  let lists = new Map<string, T.Alternative[]>()
  /** What Undo puts back, by change: every removal, and the last choice. */
  const undos = new Map<number, { isRemoval: boolean; back: () => void }>()
  let changes = 0
  const key = (gameId: number, kind: T.AlternativeKind) => `${gameId}:${kind.of}:${kind.name}`

  function invented(gameId: number, kind: T.AlternativeKind): T.Alternative[] {
    const game = world.game(gameId)
    const base = {
      fileId: null,
      chosen: false,
      provided: null,
      region: null,
      size: null,
      madeSmaller: false,
    }
    if (kind.of === 'detail') {
      const value = shown(game, kind.name) ?? ''
      return [
        { ...base, pick: { value }, value, current: true, source: CARD },
        {
          ...base,
          pick: { value: `${value} (cache)` },
          value: `${value} (cache)`,
          current: false,
          source: CACHE,
          provided: { by: 'mobygames', at: '2026-01-15T12:00:00Z' },
        },
      ].filter((alternative) => alternative.value.trim() !== '(cache)')
    }
    // Covers and screenshots, with file ids that `pictureUrl` draws: the game's own and an added
    // one's.
    const own = ['cover', 'screenshot'].indexOf(kind.name) * 2
    if (own < 0 || !game.media.includes(kind.name)) return []
    const id = 90_000 + gameId * 100
    const fileId = gameId * 10 + own
    return [
      {
        ...base,
        pick: { media: id },
        value: `${game.base}.png`,
        fileId,
        current: true,
        source: CARD,
        region: game.region,
        size: [640, 480],
      },
      {
        ...base,
        pick: { media: id + 1 },
        value: `${game.base} (2).png`,
        fileId: 1e9 + fileId + 9,
        current: false,
        source: CACHE,
        provided: { by: 'thegamesdb' },
        size: [800, 600],
        madeSmaller: true,
      },
    ]
  }

  const list = (gameId: number, kind: T.AlternativeKind) => {
    const at = key(gameId, kind)
    if (!lists.has(at)) lists.set(at, invented(gameId, kind))
    return lists.get(at)!
  }
  const same = (a: T.Pick | T.Among, b: T.Pick | T.Among) => JSON.stringify(a) === JSON.stringify(b)
  const fits = (alternative: T.Alternative, among: T.Among) =>
    'region' in among
      ? alternative.region === among.region
      : alternative.source === SOURCES.find((source) => same(source.among, among))?.name

  /** Another change ends Undo of the last one, but not of a removal. */
  function forgetChoice() {
    world.undo = null
    for (const [change, { isRemoval }] of undos) if (!isRemoval) undos.delete(change)
  }

  function change(
    gameId: number,
    kind: T.AlternativeKind,
    next: T.Alternative[],
    gone?: T.Alternative,
  ): T.Chosen {
    const at = key(gameId, kind)
    const before = lists.get(at)!
    // A removed one comes back in its place, in use again unless another was chosen since.
    const restored = () => {
      const all = lists.get(at)!
      const isUsed = gone!.current && !all.some((one) => one.current && one.chosen)
      const others = isUsed ? all.map((one) => ({ ...one, current: false })) : all
      return others.toSpliced(before.indexOf(gone!), 0, { ...gone!, current: isUsed })
    }
    forgetChoice()
    undos.set(++changes, {
      isRemoval: !!gone,
      back: () => lists.set(at, gone ? restored() : before),
    })
    lists.set(at, next)
    world.changed()
    return { alternatives: next, change: changes }
  }

  function counts(gameIds: number[], kind: T.AlternativeKind, among: T.Among): T.ChoiceCounts {
    const result: T.ChoiceCounts = { changes: [], already: 0, own: 0, none: 0 }
    for (const id of gameIds) {
      const all = list(id, kind)
      const found = all.find((alternative) => fits(alternative, among))
      if (!found) result.none++
      else if (found.current) result.already++
      else if (all.some((alternative) => alternative.current && alternative.chosen)) result.own++
      else result.changes.push({ id, title: titleOf(world.game(id)) })
    }
    return result
  }

  return {
    alternatives: async (gameId, kind) => list(gameId, kind),
    async valueCounts(gameId) {
      const counts: Partial<Record<T.Field, number>> = {}
      for (const field of ['description', 'developer', 'genre', 'release_date'] as const) {
        const found = list(gameId, { of: 'detail', name: field }).length
        if (found > 1) counts[field] = found
      }
      return counts
    },
    async chooseAlternative(gameId, kind, pick) {
      const all = list(gameId, kind)
      if (!all.some((alternative) => same(alternative.pick, pick))) {
        fail('refused', 'This picture is no longer with this game.')
      }
      return change(
        gameId,
        kind,
        all.map((alternative) => {
          const current = same(alternative.pick, pick)
          return { ...alternative, current, chosen: current }
        }),
      )
    },
    async removeAlternative(gameId, kind, pick) {
      const all = list(gameId, kind)
      const gone = all.find((alternative) => same(alternative.pick, pick))
      if (!gone) fail('refused', 'This picture is no longer with this game.')
      if (kind.of === 'media' && all.length < 2) fail('refused', 'a game keeps its last picture')
      if (gone.current && kind.of === 'detail') {
        fail('refused', 'Choose another value before deleting this one.')
      }
      // The first one left takes the place of the one in use.
      const left = all.filter((alternative) => alternative !== gone)
      const next = gone.current ? left[0] : undefined
      const used = (alternative: T.Alternative) =>
        alternative === next ? { ...alternative, current: true, chosen: false } : alternative
      return change(gameId, kind, left.map(used), gone)
    },
    async undoAlternative(change) {
      const undo = undos.get(change)
      if (!undo) fail('refused', 'This change can no longer be undone.')
      undo.back()
      undos.delete(change)
      world.changed()
    },
    choiceOptions: async (gameIds, kind) => {
      const regions = new Set(
        gameIds.flatMap((id) => list(id, kind).map((alternative) => alternative.region)),
      )
      const byRegion = [...regions]
        .filter((region): region is string => !!region)
        .map((region) => ({ among: { region }, name: region }))
      return [...SOURCES, ...byRegion]
    },
    previewChoice: async (gameIds, kind, among) => counts(gameIds, kind, among),
    async applyChoice(gameIds, kind, among) {
      const result = counts(gameIds, kind, among)
      const before = new Map(lists)
      for (const { id } of result.changes) {
        const all = list(id, kind)
        const found = all.find((alternative) => fits(alternative, among))
        const used = (alternative: T.Alternative) => ({
          ...alternative,
          current: alternative === found,
          chosen: false,
        })
        lists.set(key(id, kind), all.map(used))
      }
      const games = result.changes.length
      if (!games) return
      forgetChoice()
      const back = () => (lists = before)
      world.undo = {
        change: { action: 'choices', games },
        games: world.games,
        tags: world.tags,
        back,
      }
      world.changed()
    },
  }
}
