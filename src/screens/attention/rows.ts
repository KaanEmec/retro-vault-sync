import { app } from '../../lib/app.svelte'
import { text } from '../../lib/text'
import type { Attention, Field, MediaType, Problem, Question, QuestionKind } from '../../lib/types'

export type RowType = Problem['kind'] | QuestionKind
export type SortKey = keyof typeof text.attention.sort

/** One line of the list: a file problem, a question, or all artwork of one unknown game. */
export interface Row {
  key: string
  type: RowType
  name: string
  system: string | null
  detail: string
  source: string
  shows: MediaType[]
  /** The detail that a better value is for. */
  field: Field | null
  ignored: boolean
  problem: Problem | null
  questions: Question[]
}

const t = text.attention

/** The order of the types: what can break an export first, and what can wait last. */
const TYPES: RowType[] = [
  'missing',
  'changed',
  'save',
  'file-name-match',
  'field',
  'better-detail',
  'media',
  'unmatched-media',
]

export const typeName = (type: RowType) =>
  type === 'missing' || type === 'changed' ? text.status[type] : t.groups[type].title

/** One line that says what a question is about. */
function difference({ current, incoming, shows }: Question): string {
  const what = incoming.field ? text.fields[incoming.field] : shows && text.media[shows]
  const change = current ? `${current.text} → ${incoming.text}` : incoming.text
  return what ? `${what}: ${change}` : change
}

function ofProblem(problem: Problem): Row {
  const [first] = problem.examples
  const games = first ? t.locateFew(problem.games, first.title) : ''
  return {
    key: problem.id,
    type: problem.kind,
    name: problem.name,
    system: problem.system,
    detail: [games, problem.consequence].filter(Boolean).join(' · '),
    source: '',
    shows: [],
    field: null,
    ignored: problem.ignored,
    problem,
    questions: [],
  }
}

const ofQuestion = (question: Question): Row => ({
  key: `question-${question.id}`,
  type: question.kind,
  name: question.game?.title ?? question.about ?? question.incoming.text,
  system: question.game?.system ?? null,
  detail: difference(question),
  source: question.incoming.source ?? '',
  shows: question.shows ? [question.shows] : [],
  field: question.kind === 'better-detail' ? question.incoming.field : null,
  ignored: question.ignored,
  problem: null,
  questions: [question],
})

/** The line with only the artwork of one kind, so that no answer touches what a filter hides. */
export function narrowed(row: Row, shows: MediaType | null): Row {
  if (shows === null || row.type !== 'unmatched-media') return row
  const questions = row.questions.filter((question) => question.shows === shows)
  return { ...row, questions, shows: [shows], detail: text.media[shows] }
}

export function rowsOf(data: Attention): Row[] {
  const rows = data.problems.map(ofProblem)
  const unknown = new Map<string, Row>()
  for (const question of data.questions.flatMap((group) => group.questions)) {
    const row = ofQuestion(question)
    if (question.kind === 'unmatched-media') {
      // The pictures of one unknown game are one line.
      const key = `${row.name.toLowerCase()} ${row.source} ${row.ignored}`
      const same = unknown.get(key)
      if (same) {
        same.questions.push(question)
        if (question.shows && !same.shows.includes(question.shows)) same.shows.push(question.shows)
        continue
      }
      unknown.set(key, row)
    }
    rows.push(row)
  }
  for (const row of unknown.values()) {
    if (row.shows.length) row.detail = row.shows.map((kind) => text.media[kind]).join(', ')
  }
  return rows
}

export const systemOf = (row: Row) => (row.system ? app.systemName(row.system) : '')

export const sortValue: Record<SortKey, (row: Row) => string> = {
  name: (row) => row.name,
  // Better values of one detail stand together.
  type: (row) => `${TYPES.indexOf(row.type)} ${row.field ? text.fields[row.field] : ''}`,
  system: systemOf,
  detail: (row) => row.detail,
  source: (row) => row.source,
}

/** How many problems and questions these lines stand for. */
export const itemsOf = (rows: Row[]) =>
  rows.reduce((sum, row) => sum + Math.max(1, row.questions.length), 0)
