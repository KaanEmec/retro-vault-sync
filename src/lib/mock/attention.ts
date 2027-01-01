import type { Api } from '../api'
import type * as T from '../types'
import { titleOf, type MockGame } from './games'
import { systemFileRows, gamesNeeding } from './system-files'
import { fail, reference, type World } from './world'

type AttentionApi = Pick<
  Api,
  | 'attention'
  | 'answerProblems'
  | 'answerQuestions'
  | 'settleQuestions'
  | 'artworkPreview'
  | 'deleteArtwork'
  | 'undoAnswers'
  | 'checkFiles'
>

export function attentionApi(world: World): AttentionApi {
  /** Accepting settles a game. The catalog would do the same. */
  const settled = (key: string) => ['accept', 'reject'].includes(world.answers.get(key) ?? '')
  const ignored = (key: string) => world.answers.get(key) === 'ignore'

  const accept = (ids: number[]) => {
    world.games = world.games.map((game) =>
      ids.includes(game.id) ? { ...game, status: 'verified' as const } : game,
    )
  }

  function gameProblem(game: MockGame): T.Problem {
    const missing = game.status === 'missing'
    const name = `${game.base}${game.missingDisc ? ' (Disc 2)' : ''}.${game.extension}`
    const path = `games/${game.system}/${name}`
    const now = { path, bytes: game.bytes, sha256: '5e1f…c07a', changedAt: '2026-12-28T19:40:00Z' }
    return {
      id: `game-${game.id}`,
      kind: missing ? 'missing' : 'changed',
      name,
      system: game.system,
      games: 1,
      examples: [reference(game)],
      consequence: missing ? 'Left out of exports until it is found.' : 'Exports use the new file.',
      evidence: missing ? 'Not in its folder at the last check.' : 'Its contents changed.',
      expected: { path, bytes: game.bytes, sha256: 'a41c…9d22', changedAt: null },
      current: missing ? null : now,
      locate: { kind: 'game_file', gameId: game.id, name },
      ignored: ignored(`game-${game.id}`),
    }
  }

  function fileProblem(file: T.SystemFileRow): T.Problem {
    return {
      id: file.id,
      kind: 'missing',
      name: file.name,
      system: file.systems[0] ?? null,
      games: file.games,
      examples: gamesNeeding(world, file.id).slice(0, 12).map(reference),
      consequence: `May not start in ${file.usedBy.split(' · ')[0]}.`,
      evidence: `${file.usedBy} asks for it.`,
      expected: null,
      current: null,
      locate: { kind: 'system_file', id: file.id },
      ignored: ignored(file.id),
    }
  }

  const question = (game: MockGame): T.Question => ({
    id: game.id,
    kind: 'file-name-match',
    game: reference(game),
    shows: null,
    about: null,
    current: {
      text: `${titleOf(game).replaceAll(' ', '_').toUpperCase()}01.${game.extension}`,
      field: null,
      fileId: null,
      source: null,
    },
    incoming: { text: titleOf(game), field: 'title', fileId: null, source: 'Game database' },
    evidence: 'Suggested from the file name and region.',
    ignored: ignored(`question-${game.id}`),
  })

  return {
    async attention(includeIgnored) {
      const show = (item: { ignored: boolean }) => includeIgnored || !item.ignored
      const problems = [
        ...systemFileRows(world)
          .filter((file) => file.condition === 'missing' && !settled(file.id))
          .map(fileProblem),
        ...world.games
          .filter((game) => ['missing', 'changed'].includes(game.status))
          .map(gameProblem),
      ]
      const questions = [
        ...world.games.filter((game) => game.status === 'unknown').map(question),
        ...world.questions.map((item) => ({ ...item, ignored: ignored(`question-${item.id}`) })),
      ].filter((item) => !settled(`question-${item.id}`))
      const shown = questions.filter(show)
      const kinds = [...new Set(shown.map((item) => item.kind))]
      return {
        problems: problems.filter(show),
        questions: kinds.map((kind) => ({
          id: kind,
          kind,
          questions: shown.filter((item) => item.kind === kind),
        })),
        ignored: [...problems, ...questions].filter((item) => item.ignored).length,
        certain: questions.filter((item) => world.certain.has(item.id)).length,
        canUndo: world.undoAnswers !== null,
        lastCheck: world.lastCheck,
      }
    },
    async answerProblems(ids, answer) {
      world.answer(ids, answer)
      if (answer === 'accept') accept(ids.map((id) => Number(id.replace('game-', ''))))
      world.changed()
    },
    async settleQuestions() {
      const ids = [...world.certain].filter((id) => !settled(`question-${id}`))
      world.answer(
        ids.map((id) => `question-${id}`),
        'accept',
      )
      return ids.length
    },
    async artworkPreview(ids) {
      return { games: 0, files: ids.length, bytes: ids.length * 700_000, sharedFiles: 0 }
    },
    async deleteArtwork(ids) {
      world.questions = world.questions.filter((item) => !ids.includes(item.id))
      world.undoAnswers = null
      world.changed()
    },
    async answerQuestions(ids, answer, gameId) {
      const unmatched = world.questions.some(
        (item) => ids.includes(item.id) && item.kind === 'unmatched-media',
      )
      if (unmatched && answer === 'accept' && gameId === undefined) {
        fail('refused', 'Choose the game first.')
      }
      if (gameId !== undefined) world.game(gameId)
      const changes = world.databaseChanges
      const asked = changes.filter((change) => ids.includes(change.questionId))
      world.answer(
        ids.map((id) => `question-${id}`),
        answer,
      )
      if (asked.length) {
        // Questions after a database update, which Settings asks (D-103).
        world.undoAnswers = { ...world.undoAnswers!, databaseChanges: changes }
        world.databaseChanges = changes.filter((change) => !asked.includes(change))
        if (answer === 'accept') {
          world.games = world.games.map((game) => {
            const title = asked.find((change) => change.game.id === game.id)?.title
            return title ? { ...game, original: { ...game.original, title } } : game
          })
        }
      } else if (answer === 'accept') {
        accept(ids)
        const better = world.questions.filter(
          (item) => ids.includes(item.id) && item.kind === 'better-detail',
        )
        world.games = world.games.map((game) => {
          const mine = better.filter((item) => item.game?.id === game.id)
          if (!mine.length) return game
          const of = (side: (item: T.Question) => string | null) =>
            Object.fromEntries(mine.map((item) => [item.incoming.field!, side(item)]))
          return {
            ...game,
            edits: { ...game.edits, ...of((item) => item.incoming.text) },
            takenFrom: { ...game.takenFrom, ...of((item) => item.incoming.source) },
          }
        })
      }
      world.changed()
    },
    async undoAnswers() {
      if (world.undoAnswers) Object.assign(world, world.undoAnswers)
      world.undoAnswers = null
      world.changed()
    },
    async checkFiles() {
      const files = world.games.length * 4
      await world.work('check', async (step) => {
        for (let done = 0; done < files; done += Math.ceil(files / 4)) {
          await step({ done, total: files, current: 'games/psx' })
        }
      })
      const count = (status: T.FileStatus) =>
        world.games.filter((game) => game.status === status).length
      const missingFiles = systemFileRows(world).filter((file) => file.condition === 'missing')
      world.lastCheck = {
        finishedAt: '2026-12-30T10:30:00Z',
        files,
        missing: count('missing') + missingFiles.length,
        changed: count('changed'),
        unchecked: 0,
      }
      world.changed()
      return world.lastCheck
    },
  }
}
