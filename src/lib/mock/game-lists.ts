import type { Api } from '../api'
import type * as T from '../types'
import { matching, row } from './library'
import { fail, reference, type MockList, type World } from './world'

type GameListsApi = Pick<
  Api,
  | 'newGameList'
  | 'renameGameList'
  | 'deleteGameList'
  | 'addToGameList'
  | 'moveInGameList'
  | 'removeFromGameList'
  | 'gameListGames'
  | 'listOffers'
  | 'acceptListOffer'
  | 'declineListOffer'
>

/** The games of a list in its order. A list by rule is in title order, as in the engine. */
export function membersOf(world: World, list: MockList): number[] {
  if (!list.rule) return list.games
  const { tag, ...rule } = list.rule
  const id = world.tags.find((one) => one.name === tag)?.id
  if (tag !== null && id === undefined) return []
  const query = { ...rule, tag: id ?? null, importId: null, sort: 'title', descending: false }
  return matching(world, query as T.GameQuery).map((game) => game.id)
}

/** As the summary has them: by name. */
export function gameListsOf(world: World): T.GameList[] {
  return world.gameLists
    .map(({ id, name, rule, games }) => ({
      id,
      name,
      rule,
      games: rule ? null : games.length,
      broken: false,
    }))
    .sort((a, b) => a.name.localeCompare(b.name))
}

export function gameListsApi(world: World): GameListsApi {
  const find = (id: number) =>
    world.gameLists.find((list) => list.id === id) ?? fail('refused', 'this list is gone')

  /** Names are compared without case, as drives compare file names. */
  function nameOf(name: string, other?: number) {
    const wanted = name.trim()
    if (!wanted) fail('invalid', 'a list needs a name')
    const taken = world.gameLists.find(
      (list) => list.id !== other && list.name.toLowerCase() === wanted.toLowerCase(),
    )
    if (taken) fail('refused', `another list is called ${taken.name}`)
    return wanted
  }

  function byHand(id: number) {
    const list = find(id)
    if (list.rule) fail('refused', 'a list by rule finds its games itself')
    return list
  }

  /** Games of the vault, each once. */
  const usable = (ids: number[]) =>
    [...new Set(ids)].filter((id) => world.games.some((game) => game.id === id))

  function change(id: number, games: number[]) {
    world.gameLists = world.gameLists.map((list) => (list.id === id ? { ...list, games } : list))
    world.changed()
  }

  function add(name: string, rule: T.ListRule | null, games: number[]) {
    const id = Math.max(0, ...world.gameLists.map((list) => list.id)) + 1
    world.gameLists = [...world.gameLists, { id, name: nameOf(name), rule, games: usable(games) }]
    world.changed()
    return id
  }

  return {
    async newGameList(name, query, gameIds) {
      if (query?.importId) fail('invalid', "a rule can't name single games")
      const rule = query && {
        text: query.text,
        system: query.system,
        region: query.region,
        status: query.status,
        favorites: query.favorites,
        tag: world.tags.find((tag) => tag.id === query.tag)?.name ?? null,
        missingMedia: query.missingMedia,
        edited: query.edited,
      }
      return add(name, rule, rule ? [] : gameIds)
    },
    async renameGameList(id, name) {
      const wanted = nameOf(name, id)
      find(id)
      world.gameLists = world.gameLists.map((list) =>
        list.id === id ? { ...list, name: wanted } : list,
      )
      world.changed()
    },
    async deleteGameList(id) {
      find(id)
      world.gameLists = world.gameLists.filter((list) => list.id !== id)
      world.changed()
    },
    async addToGameList(id, gameIds) {
      const list = byHand(id)
      change(id, usable([...list.games, ...gameIds]))
    },
    async moveInGameList(id, gameId, to) {
      const games = byHand(id).games.filter((other) => other !== gameId)
      if (games.length === byHand(id).games.length) fail('refused', "the game isn't in this list")
      games.splice(to, 0, gameId)
      // As in the engine, no news: the number of games stays.
      world.gameLists = world.gameLists.map((list) => (list.id === id ? { ...list, games } : list))
    },
    async removeFromGameList(id, gameIds) {
      change(
        id,
        byHand(id).games.filter((other) => !gameIds.includes(other)),
      )
    },
    async gameListGames(id, offset, limit) {
      const order = membersOf(world, find(id))
      const games = world.some(order).sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id))
      return {
        total: games.length,
        bytes: games.reduce((sum, game) => sum + game.bytes, 0),
        rows: games.slice(offset, offset + limit).map((game) => row(world, game)),
      }
    },
    listOffers: async () =>
      world.listOffers.map((offer) => ({
        ...offer,
        games: world.some(offer.games).map(reference),
      })),
    async acceptListOffer(sourceId, name, listName) {
      const offer =
        world.listOffers.find((one) => one.sourceId === sourceId && one.name === name) ??
        fail('refused', 'the collection is no longer offered')
      const id = add(listName, null, offer.games)
      world.listOffers = world.listOffers.filter((one) => one !== offer)
      return id
    },
    async declineListOffer(sourceId, name) {
      world.listOffers = world.listOffers.filter(
        (one) => one.sourceId !== sourceId || one.name !== name,
      )
      world.changed()
    },
  }
}
